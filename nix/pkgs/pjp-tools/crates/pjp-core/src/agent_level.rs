//! エージェントの性能レベル (`L1`〜`L4`) と CLI から、model と effort を引く対応表。
//!
//! 正本は埋め込みの `assets/agent-levels.toml`。1 台の PC だけの違いは、`hub.toml` の `[levels.<レベル>]` に同じ形で書いたマスを重ねる
//! ([`AgentLevels::from_hub`])。レベルは CLI によらないので、設定や引数にはレベルだけを持ち、CLI が決まった所で引く。

use std::path::Path;

use crate::hub_config::{HubCli, toml_text};
use crate::{Error, Result};

const TABLE: &str = include_str!("../assets/agent-levels.toml");

/// `hub.toml` の、対応表を上書きする頭の鍵。
const HUB_KEY: &str = "levels";

/// 1 マスに書く欄。
const CELL_KEYS: [&str; 2] = ["model", "effort"];
/// `agy` の model の名前で、水準の前に来る字。
const EFFORT_SEPARATORS: [char; 2] = ['-', ':'];
/// 弱い順の effort。
static EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// `cli` の対応表に書ける effort (弱い順)。`agy` と `codex` には `max` が無い。
fn efforts(cli: HubCli) -> &'static [&'static str] {
    match cli {
        HubCli::Claude => &EFFORTS,
        HubCli::Agy | HubCli::Codex => &EFFORTS[..4],
    }
}

/// エージェントの性能レベル (弱い順)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AgentLevel {
    L1,
    L2,
    L3,
    L4,
}

impl AgentLevel {
    pub const ALL: [Self; 4] = [Self::L1, Self::L2, Self::L3, Self::L4];
    /// 何も書いていないときのレベル。
    pub const DEFAULT: Self = Self::L2;

    // dotfiles-ref.LINT.IfChange(agent-level-names)
    pub fn name(self) -> &'static str {
        match self {
            Self::L1 => "L1",
            Self::L2 => "L2",
            Self::L3 => "L3",
            Self::L4 => "L4",
        }
    }
    // dotfiles-ref.LINT.ThenChange(nix/home/options.nix:agent-level-names, win/runner/src/host.rs:agent-level-names)

    /// 設定ファイルの字 (`L2`) から。
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.name() == name)
    }

    /// コマンドの引数から。`L2`・`l2`・`2` のどれでもよい。
    pub fn from_arg(arg: &str) -> Option<Self> {
        let digit = arg.strip_prefix(['L', 'l']).unwrap_or(arg);
        Self::ALL.into_iter().find(|l| &l.name()[1..] == digit)
    }

    /// 選べるレベルの名前を並べた字 (`L1・L2・L3・L4`)。
    pub fn names() -> String {
        Self::ALL.map(Self::name).join("・")
    }
}

/// 起動するときの model と effort の組。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strength {
    pub model: String,
    pub effort: String,
}

/// 対応表の 1 マス。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub strength: Strength,
    /// `hub.toml` で上書きしたマスの、埋め込みの組 (上書きしていなければ None)。
    pub builtin: Option<Strength>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    title: String,
    /// [`HubCli::ALL`] の順。
    cells: [Cell; 3],
}

/// 効いている対応表 (埋め込みの表に、この PC の上書きを重ねたもの)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentLevels {
    /// [`AgentLevel::ALL`] の順。
    rows: [Row; 4],
}

impl Default for AgentLevels {
    fn default() -> Self {
        Self::builtin()
    }
}

impl AgentLevels {
    /// 埋め込みの表。
    pub fn builtin() -> Self {
        let table: toml::Table = toml::from_str(TABLE).expect("埋め込みの対応表が TOML でない");
        let rows = AgentLevel::ALL.map(|level| {
            let row = &table[level.name()];
            let cells = HubCli::ALL.map(|cli| {
                let at = format!("埋め込みの対応表の [{}].{}", level.name(), cli.name());
                let strength =
                    read_cell(&row[cli.name()], cli, &at).unwrap_or_else(|e| panic!("{e}"));
                Cell {
                    strength,
                    builtin: None,
                }
            });
            let title = row["name"]
                .as_str()
                .expect("レベルの呼び名が無い")
                .to_owned();
            Row { title, cells }
        });
        Self { rows }
    }

    /// 埋め込みの表に、`hub.toml` (`table`。無ければ None) の `[levels]` を重ねる。`path` は、誤りの文に出すファイルの場所。
    pub fn from_hub(table: Option<&toml::Table>, path: &Path) -> Result<Self> {
        let mut out = Self::builtin();
        let Some(section) = table.and_then(|t| t.get(HUB_KEY)) else {
            return Ok(out);
        };
        let file = path.display();
        let bad = |what: String| Error::config(format!("{file} の {what}"));
        let levels = section
            .as_table()
            .ok_or_else(|| bad(format!("{HUB_KEY} は表 ([{HUB_KEY}.L3] の形) にする")))?;
        for (name, row) in levels {
            let level = AgentLevel::from_name(name).ok_or_else(|| {
                bad(format!(
                    "[{HUB_KEY}] の {name} は知らないレベルです ({} のどれか)",
                    AgentLevel::names()
                ))
            })?;
            let row = row
                .as_table()
                .ok_or_else(|| bad(format!("{HUB_KEY}.{name} は表 ([{HUB_KEY}.{name}]) にする")))?;
            for (cli_name, value) in row {
                if CELL_KEYS.contains(&cli_name.as_str()) {
                    return Err(bad(format!(
                        "[{HUB_KEY}.{name}] の {cli_name} は、CLI ごとに書く (claude = {{ model = \"…\", effort = \"…\" }} の形。model と effort の両方が要る)"
                    )));
                }
                let cli = HubCli::parse(cli_name).ok_or_else(|| {
                    bad(format!(
                        "[{HUB_KEY}.{name}] の {cli_name} は知らない CLI です ({} のどれか)",
                        HubCli::ALL.map(HubCli::name).join("・")
                    ))
                })?;
                let at = format!("{file} の {}", key(level, cli));
                let strength = read_cell(value, cli, &at)?;
                let cell = &mut out.rows[level as usize].cells[cli as usize];
                cell.builtin = Some(std::mem::replace(&mut cell.strength, strength));
            }
        }
        Ok(out)
    }

    /// レベルの呼び名 (`standard`)。
    pub fn title(&self, level: AgentLevel) -> &str {
        &self.rows[level as usize].title
    }

    /// 人に見せるレベルの名前 (`L2 (standard)`)。
    pub fn label(&self, level: AgentLevel) -> String {
        format!("{} ({})", level.name(), self.title(level))
    }

    pub fn get(&self, level: AgentLevel, cli: HubCli) -> &Cell {
        &self.rows[level as usize].cells[cli as usize]
    }

    /// `hub.toml` で上書きしたマスの、ファイルの中の場所 (`[levels.L3].claude`)。
    pub fn overrides(&self) -> Vec<String> {
        AgentLevel::ALL
            .into_iter()
            .flat_map(|l| HubCli::ALL.map(|c| (l, c)))
            .filter(|&(l, c)| self.get(l, c).builtin.is_some())
            .map(|(l, c)| key(l, c))
            .collect()
    }

    /// 組 `from` の effort を `effort` に替えて起こすときの組。
    ///
    /// `agy` の model は名前が effort を含むので、名前も同じ水準に替える。低い水準の model はどの系列にもあるが、高い水準は無い系列がある
    /// ので、上げるのは表にある名前になるときだけで、無ければ `from` のまま使う。
    pub fn fit(&self, cli: HubCli, from: &Strength, effort: &str) -> Strength {
        let model = match stem(cli, from) {
            None => from.model.clone(),
            Some(stem) => {
                let model = format!("{stem}{effort}");
                let known = || AgentLevel::ALL.map(|l| &self.get(l, cli).strength.model);
                if rank(effort) > rank(&from.effort) && !known().contains(&&model) {
                    return from.clone();
                }
                model
            }
        };
        Strength {
            model,
            effort: effort.to_owned(),
        }
    }

    /// 対応表を 1 行に 1 マスで並べる (`L3 (deep)  claude  claude-opus-5-6  max`)。上書きしたマスには、書いてある所と埋め込みの組を添える。
    pub fn lines(&self, levels: &[AgentLevel], clis: &[HubCli]) -> Vec<String> {
        let cells: Vec<(AgentLevel, HubCli, &Cell)> = levels
            .iter()
            .flat_map(|&l| clis.iter().map(move |&c| (l, c)))
            .map(|(l, c)| (l, c, self.get(l, c)))
            .collect();
        let width = cells.iter().map(|(_, _, c)| c.strength.model.len()).max();
        let width = width.unwrap_or_default();
        cells
            .into_iter()
            .map(|(level, cli, cell)| {
                let Strength { model, effort } = &cell.strength;
                let from = cell.builtin.as_ref().map_or_else(String::new, |b| {
                    let at = origin(level, cli);
                    format!("← {at} (埋め込みの表は {} / {})", b.model, b.effort)
                });
                let line = format!(
                    "{:<13}  {:<6}  {model:<width$}  {effort:<6}  {from}",
                    self.label(level),
                    cli.name()
                );
                line.trim_end().to_owned()
            })
            .collect()
    }
}

fn key(level: AgentLevel, cli: HubCli) -> String {
    format!("[{HUB_KEY}.{}].{}", level.name(), cli.name())
}

/// 上書きしたマスの、書いてある所の名前 (`hub.toml の [levels.L3].claude`)。
pub fn origin(level: AgentLevel, cli: HubCli) -> String {
    format!("hub.toml の {}", key(level, cli))
}

fn rank(effort: &str) -> Option<usize> {
    EFFORTS.iter().position(|e| *e == effort)
}

/// 名前が effort を含む model の、水準より前の字 (`gemini-4-neon-high` → `gemini-4-neon-`)。名前に含む決まりがあるのは `agy` だけ。
fn stem(cli: HubCli, s: &Strength) -> Option<&str> {
    if cli != HubCli::Agy {
        return None;
    }
    let stem = s.model.strip_suffix(s.effort.as_str())?;
    stem.ends_with(EFFORT_SEPARATORS).then_some(stem)
}

/// 1 マス (`{ model = "…", effort = "…" }`) を読む。`at` は、誤りの文に出す場所。
fn read_cell(value: &toml::Value, cli: HubCli, at: &str) -> Result<Strength> {
    let bad = |what: String| Error::config(format!("{at} {what}"));
    let table = value.as_table().ok_or_else(|| {
        bad(
            "は { model = \"…\", effort = \"…\" } の形にする (model と effort の両方が要る)"
                .to_owned(),
        )
    })?;
    if let Some(k) = table.keys().find(|k| !CELL_KEYS.contains(&k.as_str())) {
        return Err(bad(format!(
            "の {k} は知らない鍵です (書けるのは {})",
            CELL_KEYS.join("・")
        )));
    }
    let text = |k: &str| {
        let v = table.get(k).ok_or_else(|| {
            bad(format!(
                "に {k} がありません (model と effort の両方を書く)"
            ))
        })?;
        v.as_str()
            .ok_or_else(|| bad(format!("の {k} は文字列にする ({})", toml_text(v))))
    };
    let (model, effort) = (text("model")?, text("effort")?);
    if model.is_empty()
        || model.starts_with('-')
        || model.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(bad(format!(
            "の model に使えない名前です ({model:?}。空・- で始まる・空白や制御文字を含むものは不可)"
        )));
    }
    if model == "default" {
        return Err(bad(
            "の model に default は書けません (レベルごとに model を名指しする)".to_owned(),
        ));
    }
    if !efforts(cli).contains(&effort) {
        return Err(bad(format!(
            "の effort は {} のどれか ({effort})",
            efforts(cli).join("・")
        )));
    }
    let named = model
        .rsplit(EFFORT_SEPARATORS)
        .next()
        .filter(|e| rank(e).is_some());
    if cli == HubCli::Agy && named.is_some_and(|e| e != effort) {
        return Err(bad(format!(
            "の model ({model}) と effort ({effort}) の水準が違います (agy の model は名前が effort を含む)"
        )));
    }
    Ok(Strength {
        model: model.to_owned(),
        effort: effort.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 埋め込みの表は、4 段 × 3 CLI の全部のマスを持つ。`agy` は model の名前と effort が合っている
    //! - 既定の段の model は、agent-selector の既定の model と同じ (agent-selector は別の workspace なので、choice.rs を読んで比べる)
    //! - `hub.toml` の `[levels]` は、書いたマスだけを替える。使えない書き方は、ファイルと欄の場所を言って止める
    //! - effort を替えたときの組は、名前に effort を含む model (`agy`) でも食い違わない

    use std::path::Path;

    use super::*;
    use crate::exit::CONFIG;

    fn hub(text: &str) -> Result<AgentLevels> {
        let table: toml::Table = toml::from_str(text).unwrap();
        AgentLevels::from_hub(Some(&table), Path::new("/c/hub.toml"))
    }

    fn pair(model: &str, effort: &str) -> Strength {
        Strength {
            model: model.to_owned(),
            effort: effort.to_owned(),
        }
    }

    #[test]
    fn the_table_has_every_cell() {
        let t = AgentLevels::builtin();
        for (level, cli, model, effort) in [
            (AgentLevel::L2, HubCli::Claude, "claude-opus-5-6", "high"),
            (AgentLevel::L4, HubCli::Agy, "gemini-4-carbon-high", "high"),
            (AgentLevel::L1, HubCli::Agy, "gemini-helium-high", "high"),
            (AgentLevel::L1, HubCli::Codex, "gpt-6.2-sol", "medium"),
        ] {
            assert_eq!(t.get(level, cli).strength, pair(model, effort));
        }
        for level in AgentLevel::ALL {
            for cli in HubCli::ALL {
                let cell = t.get(level, cli);
                assert!(!cell.strength.model.is_empty(), "{level:?} {cli:?}");
                assert_eq!(cell.builtin, None);
            }
            let agy = &t.get(level, HubCli::Agy).strength;
            assert!(agy.model.ends_with(&format!("-{}", agy.effort)), "{agy:?}");
        }
        assert_eq!(t.label(AgentLevel::DEFAULT), "L2 (standard)");
        assert!(t.overrides().is_empty());
    }

    #[test]
    fn l2_is_the_selector_default() {
        let pkgs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let choice = std::fs::read_to_string(pkgs.join("agent-selector/src/choice.rs"))
            .expect("choice.rs が読めない (Nix の試験では pjp-tools の src に足してある)")
            .replace("\r\n", "\n");
        for cli in HubCli::ALL {
            let name = format!("{}_DEFAULT_MODEL", cli.name().to_ascii_uppercase());
            let (_, rest) = choice
                .split_once(&format!("\npub const {name}: &str = \""))
                .unwrap_or_else(|| panic!("{name} が無い"));
            let selector = rest.split_once('"').unwrap().0;
            assert_eq!(
                AgentLevels::builtin()
                    .get(AgentLevel::DEFAULT, cli)
                    .strength
                    .model,
                selector,
                "{name}"
            );
        }
    }

    #[test]
    fn names_and_arguments() {
        for level in AgentLevel::ALL {
            let n = level.name();
            assert_eq!(AgentLevel::from_name(n), Some(level));
            for arg in [n, &n.to_lowercase(), &n[1..]] {
                assert_eq!(AgentLevel::from_arg(arg), Some(level), "{arg}");
            }
        }
        for not_a_name in ["l2", "2", "L5", "0", "", "high"] {
            assert_eq!(AgentLevel::from_name(not_a_name), None, "{not_a_name}");
        }
        for bad in ["L5", "l0", "0", "5", "", "L", "high", "L22", "２"] {
            assert_eq!(AgentLevel::from_arg(bad), None, "{bad}");
        }
        assert!(AgentLevel::L1 < AgentLevel::L4);
    }

    #[test]
    fn hub_toml_overrides_one_cell() {
        let builtin = AgentLevels::builtin();
        let t = hub("[levels.L3]\nclaude = { model = \"claude-opus-5-6\", effort = \"xhigh\" }\n")
            .unwrap();
        assert_eq!(t.overrides(), ["[levels.L3].claude"]);
        for level in AgentLevel::ALL {
            for cli in HubCli::ALL {
                let (got, before) = (t.get(level, cli), builtin.get(level, cli));
                if (level, cli) == (AgentLevel::L3, HubCli::Claude) {
                    assert_eq!(got.strength, pair("claude-opus-5-6", "xhigh"));
                    assert_eq!(got.builtin, Some(before.strength.clone()));
                } else {
                    assert_eq!(got, before);
                }
            }
        }
        // 上書きの無い hub.toml・hub.toml が無いときは、埋め込みの表のまま
        assert_eq!(hub("[child]\nmax_effort = \"high\"\n").unwrap(), builtin);
        assert_eq!(hub("[levels]\n").unwrap(), builtin);
        assert_eq!(
            AgentLevels::from_hub(None, Path::new("/c/hub.toml")).unwrap(),
            builtin
        );
    }

    #[test]
    fn hub_toml_rejects_what_it_cannot_use() {
        let cell = |cli: &str, body: &str| format!("[levels.L3]\n{cli} = {{ {body} }}\n");
        for (text, wants) in [
            ("levels = 1\n".to_owned(), &["levels", "表"][..]),
            (
                "[levels.L5]\n".to_owned(),
                &["[levels] の L5", "L1・L2・L3・L4"],
            ),
            ("[levels]\nL3 = \"max\"\n".to_owned(), &["levels.L3", "表"]),
            (
                cell("gemini", "model = \"x\", effort = \"high\""),
                &["[levels.L3] の gemini", "claude・agy・codex"],
            ),
            // CLI を挟まずに書いた model と effort には、書く形を言う
            (
                "[levels.L3]\nmodel = \"claude-opus-5-6\"\n".to_owned(),
                &["[levels.L3] の model", "claude = { model", "両方"],
            ),
            (
                "[levels.L3]\neffort = \"max\"\n".to_owned(),
                &["[levels.L3] の effort", "claude = { model", "両方"],
            ),
            (
                "[levels.L3]\nclaude = \"claude-opus-5-6\"\n".to_owned(),
                &["[levels.L3].claude", "model と effort"],
            ),
            (
                cell("claude", "model = \"claude-opus-5-6\""),
                &["[levels.L3].claude に effort がありません", "両方"],
            ),
            (
                cell("claude", "effort = \"max\""),
                &["[levels.L3].claude に model がありません", "両方"],
            ),
            (
                cell("claude", "model = \"x\", effort = \"max\", account = \"a\""),
                &["[levels.L3].claude の account", "model・effort"],
            ),
            (
                cell("claude", "model = \"x\", effort = \"ultra\""),
                &[
                    "[levels.L3].claude の effort",
                    "low・medium・high・xhigh・max",
                ],
            ),
            (
                cell("agy", "model = \"gemini-x\", effort = \"max\""),
                &["[levels.L3].agy の effort", "low・medium・high・xhigh の"],
            ),
            (
                cell("codex", "model = \"gpt-x\", effort = \"max\""),
                &["[levels.L3].codex の effort", "low・medium・high・xhigh の"],
            ),
            (
                cell("claude", "model = 1, effort = \"max\""),
                &["[levels.L3].claude の model", "文字列"],
            ),
            (
                cell("claude", "model = \"\", effort = \"max\""),
                &["[levels.L3].claude の model"],
            ),
            (
                cell("claude", "model = \"-x\", effort = \"max\""),
                &["[levels.L3].claude の model", "-"],
            ),
            (
                cell("claude", "model = \"a b\", effort = \"max\""),
                &["[levels.L3].claude の model", "空白"],
            ),
            (
                cell("claude", "model = \"default\", effort = \"max\""),
                &["[levels.L3].claude の model", "default"],
            ),
            (
                cell("agy", "model = \"gemini-4-neon-high\", effort = \"medium\""),
                &["[levels.L3].agy", "gemini-4-neon-high", "medium"],
            ),
            (
                cell("agy", "model = \"gemini-4-neon:xhigh\", effort = \"low\""),
                &["[levels.L3].agy", "gemini-4-neon:xhigh", "low"],
            ),
        ] {
            let e = hub(&text).unwrap_err();
            assert_eq!(e.code(), CONFIG, "{text}");
            assert!(e.message().contains("/c/hub.toml"), "{text}: {e}");
            for want in wants {
                assert!(e.message().contains(want), "{text}: {want}: {e}");
            }
        }
        // 名前の末尾が effort の字でも、名前に effort を含む決まりの無い CLI では、組を縛らない
        hub(&cell("codex", "model = \"gpt-x-max\", effort = \"high\"")).unwrap();
        // agy でも、名前に effort を含まない model はそのまま使える
        hub(&cell("agy", "model = \"gemini-pro\", effort = \"high\"")).unwrap();
    }

    #[test]
    fn fit_keeps_the_name_and_the_effort_together() {
        let t = AgentLevels::builtin();
        for (cli, from, effort, want) in [
            // 下げる
            (
                HubCli::Agy,
                pair("gemini-4-neon-xhigh", "xhigh"),
                "high",
                pair("gemini-4-neon-high", "high"),
            ),
            (
                HubCli::Agy,
                pair("gemini-4-carbon-high", "high"),
                "medium",
                pair("gemini-4-carbon-medium", "medium"),
            ),
            (
                HubCli::Agy,
                pair("gemini-helium-high", "high"),
                "medium",
                pair("gemini-helium-medium", "medium"),
            ),
            (
                HubCli::Agy,
                pair("gemini-4-neon:xhigh", "xhigh"),
                "high",
                pair("gemini-4-neon:high", "high"),
            ),
            // 上げるのは、表にある名前だけ
            (
                HubCli::Agy,
                pair("gemini-4-neon-high", "high"),
                "xhigh",
                pair("gemini-4-neon-xhigh", "xhigh"),
            ),
            (
                HubCli::Agy,
                pair("gemini-4-carbon-high", "high"),
                "xhigh",
                pair("gemini-4-carbon-high", "high"),
            ),
            // 名前に effort を含まない model は、effort だけを替える
            (
                HubCli::Agy,
                pair("gemini-pro", "high"),
                "low",
                pair("gemini-pro", "low"),
            ),
            (
                HubCli::Claude,
                pair("claude-opus-5-6", "max"),
                "high",
                pair("claude-opus-5-6", "high"),
            ),
            (
                HubCli::Codex,
                pair("gpt-x-max", "medium"),
                "xhigh",
                pair("gpt-x-max", "xhigh"),
            ),
            // 同じなら何も変えない
            (
                HubCli::Agy,
                pair("gemini-4-neon-high", "high"),
                "high",
                pair("gemini-4-neon-high", "high"),
            ),
        ] {
            assert_eq!(t.fit(cli, &from, effort), want, "{cli:?} {from:?} {effort}");
        }
    }

    #[test]
    fn lines_show_one_cell_each_and_where_an_override_is() {
        let t = hub("[levels.L3]\nclaude = { model = \"claude-opus-5-6\", effort = \"xhigh\" }\n")
            .unwrap();
        let all = t.lines(&AgentLevel::ALL, &HubCli::ALL);
        assert_eq!(all.len(), 12);
        assert_eq!(
            all[0].split_whitespace().collect::<Vec<_>>(),
            ["L1", "(light)", "claude", "claude-opus-5-6", "medium"]
        );
        let marked: Vec<&String> = all.iter().filter(|l| l.contains("hub.toml")).collect();
        assert_eq!(marked.len(), 1, "{all:#?}");
        for want in [
            "L3 (deep)",
            "xhigh",
            "hub.toml の [levels.L3].claude",
            "claude-opus-5-6 / max",
        ] {
            assert!(marked[0].contains(want), "{want}: {}", marked[0]);
        }
        let one = t.lines(&[AgentLevel::L3], &[HubCli::Agy]);
        assert_eq!(one.len(), 1);
        assert!(one[0].contains("gemini-4-neon-xhigh"), "{one:?}");
        assert_eq!(one[0], one[0].trim_end(), "行末に空白を残さない");
    }
}
