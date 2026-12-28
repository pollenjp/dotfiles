//! `pjp agent`: エージェントを起こす強さの決まり (性能レベルの対応表) を引く。

use std::io::Write;

use pjp_core::agent_level::{AgentLevel, AgentLevels, Strength, origin};
use pjp_core::exit::{self, CONFIG};
use pjp_core::hub_config::HubCli;
use pjp_core::{Error, Result};
use serde_json::{Value, json};

use crate::args::{self, Spec};
use crate::child::rules::load_hub_child;
use crate::hc::Runner;

const USAGE: &str = "\
pjp agent — エージェント (claude・agy・codex) を起こす強さの決まりを引く

使い方:
  pjp agent level [<レベル>] [--cli claude|agy|codex] [--json]

level    性能レベルと CLI から、model と effort を引く (pjp child new --level と、pjp mq の [release.worker] の level が引くのと同じ表)。
         レベルは弱い順に L1・L2・L3・L4 (L2 でも 2 でもよい。既定は L2)。省くと全部のレベル、--cli を省くと全部の CLI。
         1 行に 1 組を、レベル・CLI・model・effort の順に出す。この PC の ~/.config/pjp/hub.toml で上書きした組には、書いてある所と
         埋め込みの組を添える。--json は、1 組でも同じ形 (levels の配列) で出す。
         hub.toml の max_effort の上限は、起こすときに掛かる (ここでは掛けない。掛かった値は pjp child new --dry-run・pjp mq doctor に出る)

この PC だけ表を替えるには、~/.config/pjp/hub.toml に、替える組だけを model と effort の両方で書く:
  [levels.L3]
  claude = { model = \"claude-opus-5-6\", effort = \"xhigh\" }
";

/// `pjp agent …` (args は道具の名前を除いたもの)。終了コードを返す。
pub fn main(r: &dyn Runner, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let result = run(r, args, out, err);
    exit::report("pjp agent", result, err)
}

fn run(r: &dyn Runner, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<u8> {
    let Some((sub, rest)) = args.split_first() else {
        let _ = write!(err, "{USAGE}");
        return Ok(CONFIG);
    };
    match sub.as_str() {
        "-h" | "--help" => {
            let _ = write!(out, "{USAGE}");
            Ok(exit::OK)
        }
        "level" => level(r, rest, out),
        _ => Err(Error::config(format!(
            "知らないサブコマンドです: {sub} (level。pjp agent --help)"
        ))),
    }
}

fn level(r: &dyn Runner, args: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = args::parse(
        args,
        &Spec {
            flags: &["--json"],
            values: &["--cli"],
        },
    )?;
    if p.help() {
        let _ = write!(out, "{USAGE}");
        return Ok(exit::OK);
    }
    let levels = match p.positionals.as_slice() {
        [] => AgentLevel::ALL.to_vec(),
        [one] => vec![parse_level(one, "レベル")?],
        [_, rest @ ..] => {
            return Err(Error::config(format!("余分な引数です: {}", rest.join(" "))));
        }
    };
    let clis = match p.value("--cli")? {
        None => HubCli::ALL.to_vec(),
        Some(v) => vec![HubCli::parse(v).ok_or_else(|| {
            Error::config(format!(
                "--cli は {} のどれかにする ({v} は受けない)",
                HubCli::ALL.map(HubCli::name).join("・")
            ))
        })?],
    };
    let table = load_hub_child(r)?.2.levels;
    if p.flag("--json") {
        let _ = writeln!(out, "{}", to_json(&table, &levels, &clis));
    } else {
        for line in table.lines(&levels, &clis) {
            let _ = writeln!(out, "{line}");
        }
    }
    Ok(exit::OK)
}

/// 引数のレベルを読む。`what` は、誤りの文に出す引数の名前。
pub(crate) fn parse_level(v: &str, what: &str) -> Result<AgentLevel> {
    AgentLevel::from_arg(v).ok_or_else(|| {
        Error::config(format!(
            "{what} は {} のどれかにする ({v:?} は受けない)",
            AgentLevel::names()
        ))
    })
}

fn to_json(table: &AgentLevels, levels: &[AgentLevel], clis: &[HubCli]) -> Value {
    let pair = |s: &Strength| json!({"model": s.model, "effort": s.effort});
    let cells: Vec<Value> = levels
        .iter()
        .flat_map(|&l| clis.iter().map(move |&c| (l, c)))
        .map(|(l, c)| {
            let cell = table.get(l, c);
            let mut v = json!({
                "level": l.name(),
                "name": table.title(l),
                "cli": c.name(),
                "model": cell.strength.model,
                "effort": cell.strength.effort,
                "overridden": cell.builtin.is_some(),
            });
            if let Some(b) = &cell.builtin {
                v["origin"] = json!(origin(l, c));
                v["builtin"] = pair(b);
            }
            v
        })
        .collect();
    json!({"default": AgentLevel::DEFAULT.name(), "levels": cells})
}

#[cfg(test)]
mod tests {
    use pjp_core::exit::{CONFIG, OK};
    use serde_json::{Value, json};

    use super::main;
    use crate::testutil::{Fake, ok};

    /// `hub` を hub.toml に書いた (空なら置かない) マシンで打ち、(終了コード, stdout, stderr) を返す。
    fn pjp_agent(hub: &str, args: &[&str]) -> (u8, String, String) {
        let f = Fake::new(|argv| {
            assert!(argv.is_empty(), "外のコマンドを打たない: {argv:?}");
            ok("")
        });
        if !hub.is_empty() {
            let dir = f.base().join("config").join("pjp");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("hub.toml"), hub).unwrap();
        }
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = main(&f, &args, &mut out, &mut err);
        let text = |b| String::from_utf8(b).unwrap();
        (code, text(out), text(err))
    }

    fn words(line: &str) -> Vec<&str> {
        line.split_whitespace().collect()
    }

    const OVERRIDE: &str =
        "[levels.L3]\nclaude = { model = \"claude-opus-5-6\", effort = \"xhigh\" }\n";

    #[test]
    fn level_prints_one_line_per_cell() {
        let (code, out, err) = pjp_agent("", &["level"]);
        assert_eq!((code, err.as_str()), (OK, ""));
        assert_eq!(out.lines().count(), 12, "{out}");
        assert_eq!(
            words(out.lines().next().unwrap()),
            ["L1", "(light)", "claude", "claude-opus-5-6", "medium"]
        );

        for level in ["L3", "l3", "3"] {
            let (code, out, _) = pjp_agent("", &["level", level, "--cli", "agy"]);
            assert_eq!(code, OK);
            assert_eq!(out.lines().count(), 1, "{out}");
            assert_eq!(
                words(&out),
                ["L3", "(deep)", "agy", "gemini-4-neon-xhigh", "xhigh"]
            );
        }
        let (_, out, _) = pjp_agent("", &["level", "4"]);
        let clis: Vec<&str> = out.lines().map(|l| words(l)[2]).collect();
        assert_eq!(clis, ["claude", "agy", "codex"]);
        let (_, out, _) = pjp_agent("", &["level", "--cli", "codex"]);
        let rows: Vec<(&str, &str)> = out.lines().map(|l| (words(l)[0], words(l)[2])).collect();
        assert_eq!(rows, ["L1", "L2", "L3", "L4"].map(|l| (l, "codex")));
    }

    #[test]
    fn level_marks_overrides() {
        let (code, out, _) = pjp_agent(OVERRIDE, &["level"]);
        assert_eq!(code, OK);
        let marked: Vec<&str> = out.lines().filter(|l| l.contains("hub.toml")).collect();
        assert_eq!(marked.len(), 1, "{out}");
        assert!(
            marked[0].starts_with("L3 (deep)")
                && marked[0].contains("xhigh")
                && marked[0].contains(
                    "hub.toml の [levels.L3].claude (埋め込みの表は claude-opus-5-6 / max)"
                ),
            "{out}"
        );
    }

    #[test]
    fn level_json_has_one_shape() {
        let read = |hub: &str, args: &[&str]| -> Value {
            let (code, out, err) = pjp_agent(hub, args);
            assert_eq!(code, OK, "{err}");
            serde_json::from_str(&out).unwrap()
        };
        let all = read("", &["level", "--json"]);
        assert_eq!(all["default"], "L2");
        assert_eq!(all["levels"].as_array().unwrap().len(), 12);
        assert_eq!(
            read("", &["level", "2", "--cli", "codex", "--json"]),
            json!({"default": "L2", "levels": [
                {"level": "L2", "name": "standard", "cli": "codex", "model": "gpt-6.3-astra", "effort": "medium", "overridden": false},
            ]})
        );
        assert_eq!(
            read(OVERRIDE, &["level", "L3", "--cli", "claude", "--json"])["levels"][0],
            json!({
                "level": "L3", "name": "deep", "cli": "claude",
                "model": "claude-opus-5-6", "effort": "xhigh", "overridden": true,
                "origin": "hub.toml の [levels.L3].claude",
                "builtin": {"model": "claude-opus-5-6", "effort": "max"},
            })
        );
    }

    #[test]
    fn level_rejects_bad_arguments() {
        for (hub, args, want) in [
            ("", &["level", "L5"][..], "L1・L2・L3・L4"),
            ("", &["level", ""], "L1・L2・L3・L4"),
            ("", &["level", "--cli", "gemini"], "claude・agy・codex"),
            ("", &["level", "L1", "L2"], "余分な引数"),
            ("", &["level", "--effort", "high"], "知らない option"),
            ("", &["levels"], "知らないサブコマンド"),
            ("[levels.L9]\n", &["level"], "知らないレベル"),
            ("[child\n", &["level"], "TOML として読めません"),
        ] {
            let (code, out, err) = pjp_agent(hub, args);
            assert_eq!((code, out.as_str()), (CONFIG, ""), "{args:?}: {err}");
            assert!(err.contains(want), "{args:?}: {want}: {err}");
        }
    }

    #[test]
    fn help_shows_the_usage() {
        for args in [&["--help"][..], &["level", "-h"]] {
            let (code, out, _) = pjp_agent("[child\n", args);
            assert_eq!(code, OK);
            assert!(out.contains("pjp agent level [<レベル>]"), "{out}");
        }
        let (code, out, err) = pjp_agent("", &[]);
        assert_eq!((code, out.as_str()), (CONFIG, ""));
        assert!(err.contains("pjp agent level [<レベル>]"), "{err}");
    }
}
