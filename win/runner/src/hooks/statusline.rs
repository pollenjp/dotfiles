//! status line (`dotfiles-win claude-statusline`): 1 行を stdout へ出す。Linux の `nix/files/claude/statusline-command.sh` の写しで、並び・色・文字は
//! bash の版と同じ。
//!
//! ```text
//! 📄top · <model> · <dir の名前> · <git の branch>[*] · <context の残り>% left
//! ```
//!
//! 📄top (cc-pages の会話のトップページへのリンク) は、session_id が英数字と - だけで、cc-pages が PATH にあり、CC_PAGES_DISABLE が空のときだけ
//! (cc-pages は runner の手順 cc-pages が `%LOCALAPPDATA%\dotfiles\bin` に置く)。port は口の引数 `--cc-pages-port <port>` (ホストの値の
//! `[ccPages] port` を書いたホストだけ、claude-statusline・agy-settings の手順が statusLine の command に足す。`port_arg`)。無ければ Linux で
//! `dotfiles.ccPages.port` が null のときと同じ cc-pages の既定の 7777。

use crate::fsutil;
use crate::hooks;
use crate::process::{CommandSpec, Sys};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// cc-pages の port の既定 (Linux の home/modules/claude.nix が @ccPagesPort@ を埋める値の既定。ホストの値の `[ccPages] port` を書かないとき)
pub const CC_PAGES_PORT: u16 = 7777;

/// 口の引数で port を渡す option (`claude-statusline --cc-pages-port <port>`・`agy-statusline --cc-pages-port <port>`)
pub const PORT_OPTION: &str = "--cc-pages-port";

/// statusLine の command に足す引数 (port を書いたホストだけ。書かなければ空で、command を前のまま変えない)
pub fn port_arg(port: Option<u16>) -> String {
    port.map(|p| format!(" {PORT_OPTION} {p}"))
        .unwrap_or_default()
}

/// 口の引数 (コマンドの名前の後ろ) から port を読む。`--cc-pages-port <1〜65535>` が無い・読めないときは既定の 7777 (status line は落とさない)
pub fn port_from_args(args: &[String]) -> u16 {
    args.windows(2)
        .find(|w| w[0] == PORT_OPTION)
        .and_then(|w| w[1].parse::<u16>().ok())
        .filter(|p| *p != 0)
        .unwrap_or(CC_PAGES_PORT)
}

const RESET: &str = "\x1b[0m";
const C_MODEL: &str = "\x1b[2m";
const C_DIR: &str = "\x1b[2;36m";
const C_BRANCH: &str = "\x1b[2;33m";
const C_CTX: &str = "\x1b[2;32m";
const C_SEP: &str = "\x1b[2;90m";
const C_LINK: &str = "\x1b[4m";

/// jq の `tostring | gsub("[[:cntrl:]]"; " ")` (制御文字を空白に)。
fn clean(v: Option<&Value>) -> String {
    let s = match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// 入力の 4 つの値 (model・cwd・残り・session_id)。入力が壊れている・途中が object でない (jq が落ちる) なら、全部が空。
fn fields(input: &str) -> [String; 4] {
    let empty = || [String::new(), String::new(), String::new(), String::new()];
    let Ok(Value::Object(top)) = serde_json::from_str::<Value>(input) else {
        return empty();
    };
    // `.a.b` は a が object でも null でもなければ jq が落ちる
    let sub = |key: &str, inner: &str| -> Result<Option<Value>, ()> {
        match top.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Object(m)) => Ok(m.get(inner).cloned()),
            Some(_) => Err(()),
        }
    };
    let alt = |v: Option<Value>| v.filter(|x| !matches!(x, Value::Null | Value::Bool(false)));
    let (Ok(model), Ok(dir), Ok(remaining)) = (
        sub("model", "display_name"),
        sub("workspace", "current_dir"),
        sub("context_window", "remaining_percentage"),
    ) else {
        return empty();
    };
    let cwd = alt(dir).or_else(|| alt(top.get("cwd").cloned()));
    [
        clean(alt(model).as_ref()),
        clean(cwd.as_ref()),
        clean(alt(remaining).as_ref()),
        clean(alt(top.get("session_id").cloned()).as_ref()),
    ]
}

/// coreutils の basename (末尾の区切りを落とした最後の要素。区切りだけなら `/`)。Windows は `\` も区切り。
fn basename(p: &str) -> String {
    let is_sep = |c: char| c == '/' || (cfg!(windows) && c == '\\');
    let t = p.trim_end_matches(is_sep);
    if t.is_empty() {
        return if p.is_empty() {
            String::new()
        } else {
            "/".to_string()
        };
    }
    t.rsplit(is_sep).next().unwrap_or(t).to_string()
}

/// `^[0-9]+(\.[0-9]+)?$`
fn is_decimal(s: &str) -> bool {
    let (int, frac) = match s.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (s, None),
    };
    !int.is_empty()
        && int.bytes().all(|b| b.is_ascii_digit())
        && frac.is_none_or(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()))
}

/// status line の 1 行 (改行なし)。`port` は 📄top のリンクの cc-pages の port。
pub fn line(input: &str, sys: &dyn Sys, port: u16) -> String {
    let [model, cwd, remaining, session_id] = fields(input);
    let dir_name = if cwd.is_empty() {
        String::new()
    } else {
        basename(&cwd)
    };

    let mut branch = String::new();
    if !cwd.is_empty()
        && let Some(git) = sys.which("git")
    {
        let run = |args: &[&str]| -> (bool, Vec<String>) {
            let mut spec = CommandSpec::new(git.clone())
                .arg("-C")
                .arg(&cwd)
                .arg("--no-optional-locks")
                .stdout_only()
                .timeout(Duration::from_secs(10));
            for a in args {
                spec = spec.arg(a);
            }
            let r = sys.run(&spec, &mut |_| {});
            (r.code() == Some(0), r.output)
        };
        let text = |lines: Vec<String>| lines.join("\n").trim_end_matches('\n').to_string();
        if run(&["rev-parse", "--is-inside-work-tree"]).0 {
            branch = text(run(&["branch", "--show-current"]).1);
            if branch.is_empty() {
                branch = text(run(&["rev-parse", "--short", "HEAD"]).1);
            }
            if !branch.is_empty() && !text(run(&["status", "--porcelain"]).1).is_empty() {
                branch.push('*');
            }
        }
    }

    // 数でないときは出さない (bash の printf がエラーを吐かないよう、確かめてから整形するのと同じ)
    let ctx = if is_decimal(&remaining) {
        remaining
            .parse::<f64>()
            .map(|r| format!("{r:.0}% left"))
            .unwrap_or_default()
    } else {
        String::new()
    };

    let top = if !session_id.is_empty()
        && session_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && sys.env("CC_PAGES_DISABLE").unwrap_or_default().is_empty()
        && sys.which("cc-pages").is_some()
    {
        format!(
            "\x1b]8;;http://localhost:{port}/s/{session_id}/\x07{C_LINK}📄top{RESET}\x1b]8;;\x07"
        )
    } else {
        String::new()
    };

    let mut segments: Vec<String> = Vec::new();
    if !top.is_empty() {
        segments.push(top);
    }
    if !model.is_empty() {
        segments.push(format!("{C_MODEL}{model}{RESET}"));
    }
    if !dir_name.is_empty() {
        segments.push(format!("{C_DIR}{dir_name}{RESET}"));
    }
    if !branch.is_empty() {
        segments.push(format!("{C_BRANCH}{branch}{RESET}"));
    }
    if !ctx.is_empty() {
        segments.push(format!("{C_CTX}{ctx}{RESET}"));
    }
    segments.join(&format!("{C_SEP} · {RESET}"))
}

/// 残量キャッシュの掃除間隔 (1 時間)
const CACHE_GC_INTERVAL_SECS: u64 = 3600;
/// 残量キャッシュの保持期間 (7 日)
const CACHE_RETENTION_SECS: u64 = 7 * 86_400;
/// 残った一時ファイルの保持期間 (1 時間)
const CACHE_TMP_RETENTION_SECS: u64 = 3600;

/// `<XDG_STATE_HOME or ~/.local/state>/pjp/agy-context` (`pjp_core::paths::pjp_state_dir` と同じ規約)。
fn agy_context_dir(sys: &dyn Sys) -> Option<PathBuf> {
    let state_root = sys
        .env("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(hooks::home(sys)?.join(".local").join("state")))?;
    Some(state_root.join("pjp").join("agy-context"))
}

/// Antigravity (`agy-statusline`) の入力から `session_id` と `context_window.remaining_percentage` を
/// `<state>/pjp/agy-context/<session_id>.json` へ原子的に控える。失敗はすべて黙って無視する (fail-open)。
pub fn record_context(input: &str, sys: &dyn Sys) {
    let [_, _, remaining, session_id] = fields(input);
    if session_id.is_empty()
        || !session_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || !is_decimal(&remaining)
    {
        return;
    }
    let Ok(pct) = remaining.parse::<f64>() else {
        return;
    };
    if !pct.is_finite() {
        return;
    }
    let Some(dir) = agy_context_dir(sys) else {
        return;
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if now == 0 {
        return;
    }
    // dotfiles-ref.LINT.IfChange(agy-context-cache)
    let payload = format!(
        "{}\n",
        json!({
            "session_id": session_id,
            "remaining_percentage": pct,
            "updated_at": now,
        })
    );
    let path = dir.join(format!("{session_id}.json"));
    // dotfiles-ref.LINT.ThenChange(nix/files/claude/statusline-command.sh:agy-context-cache, nix/pkgs/pjp-tools/crates/pjp-hc-hub/src/compact_guard/mod.rs:agy-context-cache)
    let _ = fsutil::write_atomic(&path, payload.as_bytes());
    gc_agy_context_dir(&dir, now);
}

/// `.last-gc` マーカーで 1 時間ごとに古い残量キャッシュ (7 日超) と一時ファイル (1 時間超) を掃除する。
fn gc_agy_context_dir(dir: &Path, now_secs: u64) {
    let marker = dir.join(".last-gc");
    let last_gc = std::fs::read_to_string(&marker)
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);
    if now_secs.saturating_sub(last_gc) < CACHE_GC_INTERVAL_SECS {
        return;
    }
    let _ = fsutil::write_atomic(&marker, format!("{now_secs}\n").as_bytes());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let max_age = if name.ends_with(".json") && !name.starts_with('.') {
            CACHE_RETENTION_SECS
        } else if name.starts_with(".tmp-") || name.contains(".dotfiles-tmp.") {
            CACHE_TMP_RETENTION_SECS
        } else {
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Ok(modified) = meta.modified() else {
            continue;
        };
        let mod_secs = modified
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if now_secs.saturating_sub(mod_secs) > max_age {
            let _ = std::fs::remove_file(&p);
        }
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - model・dir の名前・branch (変更があれば *)・残りを並べる。値の無い欄は飛ばす。数でない残りは出さない
    //! - 📄top は session_id の形・cc-pages の有無・CC_PAGES_DISABLE で出し分ける
    //! - 残りの丸めは bash の printf の %.0f と同じ (ちょうど半分は偶数へ)
    //! - bash の版 (nix/files/claude/statusline-command.sh の @ccPagesPort@ を 7777 にしたもの) と同じ入力で同じ 1 行 (bash と jq と git が
    //!   ある Linux)

    use super::*;
    use crate::hooks::parity;
    use crate::process::{Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir};
    use serde_json::json;
    use std::path::Path;
    use std::process::Command;

    fn no_git() -> FakeSys {
        FakeSys::new(|_| unreachable!())
    }

    #[test]
    fn joins_the_segments() {
        let sys = FakeSys::new(|c| {
            let args = c.args_lossy();
            let out = match args[3].as_str() {
                "rev-parse" if args[4] == "--is-inside-work-tree" => vec!["true".to_string()],
                "branch" => vec!["main".to_string()],
                "status" => vec![" M x".to_string()],
                _ => vec![],
            };
            RunResult {
                exit: Exit::Code(0),
                output: out,
            }
        })
        .with_program("git", "git");
        let input = json!({"model": {"display_name": "Opus"}, "workspace": {"current_dir": "/w/proj"}, "context_window": {"remaining_percentage": 42.5}, "session_id": "s-1"});
        let l = line(&input.to_string(), &sys, CC_PAGES_PORT);
        assert_eq!(
            l,
            format!(
                "{C_MODEL}Opus{RESET}{C_SEP} · {RESET}{C_DIR}proj{RESET}{C_SEP} · {RESET}{C_BRANCH}main*{RESET}{C_SEP} · {RESET}{C_CTX}42% left{RESET}"
            )
        );
        assert_eq!(line("{}", &no_git(), CC_PAGES_PORT), "");
        assert_eq!(line("not json", &no_git(), CC_PAGES_PORT), "");
        let l = line(
            &json!({"model": "x", "cwd": "/w/a"}).to_string(),
            &no_git(),
            CC_PAGES_PORT,
        );
        assert_eq!(l, "", "model が object でなければ jq が落ちて全部が空");
        let l = line(
            &json!({"cwd": "/w/a/", "context_window": {"remaining_percentage": "n/a"}}).to_string(),
            &no_git(),
            CC_PAGES_PORT,
        );
        assert_eq!(l, format!("{C_DIR}a{RESET}"));
    }

    #[test]
    fn top_link_needs_cc_pages_and_a_plain_session_id() {
        let with = FakeSys::new(|_| unreachable!()).with_program("cc-pages", "/bin/cc-pages");
        let l = line(
            &json!({"session_id": "abc-1"}).to_string(),
            &with,
            CC_PAGES_PORT,
        );
        assert_eq!(
            l,
            format!("\x1b]8;;http://localhost:7777/s/abc-1/\x07{C_LINK}📄top{RESET}\x1b]8;;\x07")
        );
        assert_eq!(
            line(
                &json!({"session_id": "a/b"}).to_string(),
                &with,
                CC_PAGES_PORT
            ),
            ""
        );
        assert_eq!(
            line(
                &json!({"session_id": "abc"}).to_string(),
                &no_git(),
                CC_PAGES_PORT
            ),
            ""
        );
        let off = FakeSys::new(|_| unreachable!())
            .with_program("cc-pages", "/bin/cc-pages")
            .with_env("CC_PAGES_DISABLE", "1");
        assert_eq!(
            line(
                &json!({"session_id": "abc"}).to_string(),
                &off,
                CC_PAGES_PORT
            ),
            ""
        );
    }

    #[test]
    fn top_link_uses_the_given_port() {
        let with = FakeSys::new(|_| unreachable!()).with_program("cc-pages", "/bin/cc-pages");
        assert_eq!(
            line(&json!({"session_id": "abc-1"}).to_string(), &with, 7790),
            format!("\x1b]8;;http://localhost:7790/s/abc-1/\x07{C_LINK}📄top{RESET}\x1b]8;;\x07")
        );
    }

    #[test]
    fn port_comes_from_the_entry_args() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // 引数が無ければ既定の 7777 (port を書かないホストの command は前のまま)
        assert_eq!(port_from_args(&args(&["claude-statusline"])), 7777);
        assert_eq!(
            port_from_args(&args(&["claude-statusline", "--cc-pages-port", "7790"])),
            7790
        );
        assert_eq!(
            port_from_args(&args(&["agy-statusline", "--cc-pages-port", "1"])),
            1
        );
        // 読めない値・0・値の無い option は既定 (status line は落とさない)
        for bad in [
            &["claude-statusline", "--cc-pages-port"][..],
            &["claude-statusline", "--cc-pages-port", "0"],
            &["claude-statusline", "--cc-pages-port", "65536"],
            &["claude-statusline", "--cc-pages-port", "x"],
            &["claude-statusline", "--port", "7790"],
        ] {
            assert_eq!(port_from_args(&args(bad)), 7777, "{bad:?}");
        }
        assert_eq!(port_arg(None), "");
        assert_eq!(port_arg(Some(7790)), " --cc-pages-port 7790");
        // 足した引数を読み戻すと同じ port
        let cmd = format!("claude-statusline{}", port_arg(Some(7790)));
        let back: Vec<String> = cmd.split(' ').map(str::to_string).collect();
        assert_eq!(port_from_args(&back), 7790);
    }

    #[test]
    fn rounds_like_printf() {
        for (v, want) in [
            (0.5, "0"),
            (1.5, "2"),
            (2.5, "2"),
            (99.4, "99"),
            (12.0, "12"),
        ] {
            assert_eq!(format!("{v:.0}"), want, "{v}");
        }
        assert!(is_decimal("42") && is_decimal("42.5"));
        assert!(!is_decimal("42.") && !is_decimal(".5") && !is_decimal("-1") && !is_decimal(""));
        assert_eq!(basename("/a/b/"), "b");
        assert_eq!(basename("/"), "/");
        assert_eq!(basename("rel"), "rel");
    }

    #[test]
    fn record_context_writes_atomically_and_gcs_stale_files() {
        let t = TempDir::new("statusline-context-cache");
        let state = t.path().join("state");
        let cache_dir = state.join("pjp").join("agy-context");
        std::fs::create_dir_all(&cache_dir).unwrap();
        let stale = cache_dir.join("old-session.json");
        std::fs::write(&stale, "{}\n").unwrap();
        // 8 日前の mtime にして掃除対象にする
        let old_time = SystemTime::now() - Duration::from_secs(8 * 86_400);
        std::fs::File::options()
            .write(true)
            .open(&stale)
            .unwrap()
            .set_modified(old_time)
            .unwrap();

        let sys =
            FakeSys::new(|_| unreachable!()).with_env("XDG_STATE_HOME", &state.to_string_lossy());
        let input = json!({
            "session_id": "conv-123",
            "context_window": { "remaining_percentage": 23.5 }
        })
        .to_string();
        record_context(&input, &sys);

        let file = cache_dir.join("conv-123.json");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(v["session_id"], "conv-123");
        assert_eq!(v["remaining_percentage"], 23.5);
        assert!(v["updated_at"].as_u64().unwrap() > 0);
        assert!(!stale.exists(), "7 日超の古いキャッシュは掃除される");

        // 不正な session_id や数値でない残量は書かない
        for bad in [
            json!({"session_id": "../escape", "context_window": {"remaining_percentage": 10}}),
            json!({"session_id": "ok-1", "context_window": {"remaining_percentage": "n/a"}}),
            json!({"context_window": {"remaining_percentage": 10}}),
        ] {
            record_context(&bad.to_string(), &sys);
        }
        assert!(!state.join("pjp").join("escape.json").exists());
        assert!(!cache_dir.join("ok-1.json").exists());
    }

    fn git(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.com")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.com")
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }

    #[test]
    fn matches_bash() {
        if !parity::available() || Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let t = TempDir::new("statusline-parity");
        // bash の版の @ccPagesPort@ を 7777 にした写し (Linux の home-manager が埋めるのと同じ)
        let src =
            std::fs::read_to_string(parity::repo_file("nix/files/claude/statusline-command.sh"))
                .unwrap();
        let script = t.write(
            "statusline.sh",
            &src.replace("@ccPagesPort@", &CC_PAGES_PORT.to_string()),
        );
        let repo = t.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "feat/x"]);
        let detached = t.path().join("detached");
        std::fs::create_dir_all(&detached).unwrap();
        git(&detached, &["init", "-q"]);
        git(&detached, &["commit", "-q", "--allow-empty", "-m", "c"]);
        git(&detached, &["checkout", "-q", "--detach"]);
        // cc-pages の偽物 (PATH の先頭)
        let bin = t.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let fake = t.write("bin/cc-pages", "#!/bin/sh\nexit 0\n");
        std::process::Command::new("chmod")
            .arg("+x")
            .arg(&fake)
            .status()
            .unwrap();
        let path_with = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let r = repo.to_string_lossy().into_owned();
        let d = detached.to_string_lossy().into_owned();
        let cases = [
            json!({"model": {"display_name": "Opus 5.5"}, "workspace": {"current_dir": r}, "context_window": {"remaining_percentage": 42.5}, "session_id": "abc-1"}),
            json!({"model": {"display_name": "M\tx"}, "cwd": r, "context_window": {"remaining_percentage": "7"}, "session_id": "a/b"}),
            json!({"workspace": {"current_dir": d}, "context_window": {"remaining_percentage": 99.5}}),
            json!({"workspace": {"current_dir": "/no/such/dir"}, "context_window": {}}),
            json!({"model": "x"}),
            json!({}),
        ];
        let xdg_state = t.path().join("xdg-state").to_string_lossy().into_owned();
        // 変更のある work tree (status の *)
        std::fs::write(repo.join("f"), "x").unwrap();
        for case in &cases {
            for (path, disable) in [(path_with.as_str(), None), (path_with.as_str(), Some("1"))] {
                let text = case.to_string();
                let envs = [
                    ("PATH", Some(path)),
                    ("CC_PAGES_DISABLE", disable),
                    ("XDG_STATE_HOME", Some(xdg_state.as_str())),
                    ("GIT_CONFIG_GLOBAL", Some("/dev/null")),
                    ("GIT_CONFIG_NOSYSTEM", Some("1")),
                ];
                let bash = parity::run_bash(&script, &text, &envs, None);
                let sys = FakeSysEnv::new(&envs);
                let ours = line(&text, &sys, CC_PAGES_PORT);
                assert_eq!(ours, bash, "入力: {text} CC_PAGES_DISABLE={disable:?}");
            }
        }
    }

    /// 本物のコマンドを打ち、環境変数と PATH だけを差し替える口 (突き合わせ用)
    struct FakeSysEnv {
        envs: Vec<(String, Option<String>)>,
    }

    impl FakeSysEnv {
        fn new(envs: &[(&str, Option<&str>)]) -> Self {
            FakeSysEnv {
                envs: envs
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.map(str::to_string)))
                    .collect(),
            }
        }
    }

    impl Sys for FakeSysEnv {
        fn run(&self, spec: &CommandSpec, on_line: &mut dyn FnMut(&str)) -> RunResult {
            let mut spec = spec.clone();
            for (k, v) in &self.envs {
                spec = match v {
                    Some(v) => spec.env(k, v),
                    None => spec.env_remove(k),
                };
            }
            crate::process::RealSys.run(&spec, on_line)
        }

        fn which(&self, name: &str) -> Option<std::path::PathBuf> {
            let path = self.env("PATH")?;
            std::env::split_paths(&path)
                .map(|d| d.join(name))
                .find(|p| p.is_file())
        }

        fn env(&self, name: &str) -> Option<String> {
            match self.envs.iter().find(|(k, _)| k == name) {
                Some((_, v)) => v.clone(),
                None => std::env::var(name).ok(),
            }
        }
    }
}
