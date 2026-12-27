//! agy-settings (order 50): Windows の Antigravity (`agy`) の `%USERPROFILE%\.gemini\antigravity-cli\settings.json` の
//! `statusLine` (`dotfiles-agy.exe agy-statusline`) と `trustedWorkspaces` (`pjp mq` 専用ワーカーディレクトリ 1 件のみ追記) を部分管理する。
//! Linux の `nix/scripts/bootstrap-agy-settings.sh` に当たる。
//!
//! `settings.json` は agy 自身がモデル選択やユーザーの信頼済みワークスペースを書き込むため、既存の他キー・既存 `trustedWorkspaces` エントリ・
//! 順序を `ojson` で保持し、不要な既定キーは書き足さない。変更があるときだけ `%LOCALAPPDATA%\dotfiles\state\agy-settings\backup\` へ退避する。
//! `trustedWorkspaces` が配列以外や JSON 破損時は上書きせず `Failed` で保護する。
//!
//! ホストの値の `[ccPages] port` を書いたホストだけ、command の後ろに `--cc-pages-port <port>` を足す (status line の 📄top が指す cc-pages の
//! port。claude-statusline と同じ。数字だけなので cmd /c でもそのまま読める)。

use super::agy_files::{hook_exe, is_safe_unquoted_cmd_path, resolve_cmd_exe};
use super::mq_config::mq_worker_dir_native_string;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::fsutil;
use crate::hooks::statusline::port_arg;
use crate::ojson::OValue;
use crate::report::Kind;
use std::path::{Path, PathBuf};

/// バックアップの保持数
const BACKUPS: usize = 10;

/// settings.json の置き場
pub fn path(ctx: &Ctx) -> PathBuf {
    ctx.roots
        .user_profile
        .join(".gemini")
        .join("antigravity-cli")
        .join("settings.json")
}

/// `statusLine.command` の文字列 (Go 製 `agy` の `exec.Command("cmd", "/c", command)` 向け)。
/// Go の `syscall.EscapeArg` は `"` を `\"` へエスケープして `cmd.exe` がコマンドを認識できなくなるため、
/// 二重引用符を付けずに組み立てる。空白や cmd 特殊文字を含むパスはそのまま書かず `Err` を返す。`port` はホストの値の `[ccPages] port`
/// (書いたホストだけ `--cc-pages-port <port>` を足す)。
pub fn statusline_command(exe: &Path, port: Option<u16>) -> Result<String, String> {
    if !is_safe_unquoted_cmd_path(exe) {
        return Err(format!(
            "statusLine.command に空白や cmd 特殊文字を含むパスはそのまま書けない: {}",
            exe.display()
        ));
    }
    Ok(format!(
        "{} agy-statusline{}",
        exe.display(),
        port_arg(port)
    ))
}

fn load(p: &Path) -> Result<(OValue, bool), String> {
    let shown = p.display();
    match std::fs::read_to_string(p) {
        Ok(text) => match OValue::parse(&text) {
            Ok(v @ OValue::Object(_)) => Ok((v, true)),
            Ok(_) => Err(format!(
                "{shown} が object でない (中身が {{…}} でない) → 手で直す"
            )),
            Err(e) => Err(format!("{shown} が JSON として壊れている → 手で直す ({e})")),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok((OValue::Object(Vec::new()), false))
        }
        Err(e) => Err(format!("{shown} が読めない ({e})")),
    }
}

fn append_trusted_workspace(obj: &mut OValue, worker_dir: &str, shown: &str) -> Result<(), String> {
    match obj.get_mut("trustedWorkspaces") {
        None => {
            obj.set(
                "trustedWorkspaces",
                OValue::Array(vec![OValue::String(worker_dir.to_string())]),
            );
            Ok(())
        }
        Some(OValue::Array(items)) => {
            if !items
                .iter()
                .any(|v| matches!(v, OValue::String(s) if s == worker_dir))
            {
                items.push(OValue::String(worker_dir.to_string()));
            }
            Ok(())
        }
        Some(_) => Err(format!(
            "{shown} の trustedWorkspaces が配列でない → 手で直す"
        )),
    }
}

pub struct AgySettings;

impl Step for AgySettings {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "agy-settings",
            order: 50,
            title: "Antigravity (agy) の settings.json の statusLine と pjp mq 専用ワーカーの trustedWorkspaces を部分管理する",
            gate: Gate::Tool("windowsAgy"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let p = path(ctx);
        let shown = p.display().to_string();
        let (before, existed) = match load(&p) {
            Ok(v) => v,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![Outcome::new(Kind::Failed, e)];
            }
        };
        let exe = hook_exe(ctx);
        let resolved_exe = match resolve_cmd_exe(&exe, ctx.sys) {
            Ok(p) => p,
            Err(e) => {
                ctx.say(format!("!! {shown}: {e}"));
                return vec![Outcome::new(Kind::Failed, format!("{shown}: {e}"))];
            }
        };
        let want_cmd = match statusline_command(&resolved_exe, ctx.host.cc_pages_port) {
            Ok(c) => c,
            Err(e) => {
                ctx.say(format!("!! {shown}: {e}"));
                return vec![Outcome::new(Kind::Failed, format!("{shown}: {e}"))];
            }
        };
        let worker_dir = mq_worker_dir_native_string(ctx);
        let mut after = before.clone();
        after.set(
            "statusLine",
            OValue::Object(vec![
                ("type".to_string(), OValue::String("command".to_string())),
                ("command".to_string(), OValue::String(want_cmd)),
            ]),
        );
        if let Err(e) = append_trusted_workspace(&mut after, &worker_dir, &shown) {
            ctx.say(format!("!! {e}"));
            return vec![Outcome::new(Kind::Failed, e)];
        }

        let mut o = if existed && before.to_value() == after.to_value() {
            ctx.say(format!(
                "登録済みです: {shown} の statusLine・trustedWorkspaces"
            ));
            Outcome::new(
                Kind::Ok,
                "agy settings.json の statusLine・trustedWorkspaces は登録済み",
            )
        } else {
            let kind = if existed { Kind::Fix } else { Kind::Missing };
            match mode {
                Mode::Check => {
                    ctx.say(format!(
                        "statusLine・trustedWorkspaces を書く (apply で): {shown}"
                    ));
                    Outcome::new(
                        kind,
                        "agy settings.json の statusLine・trustedWorkspaces が無い・違う → apply で書く",
                    )
                }
                Mode::DryRun { .. } => {
                    ctx.say(format!(
                        "[dry-run] statusLine・trustedWorkspaces を書く: {shown}"
                    ));
                    Outcome::new(
                        kind,
                        "[dry-run] agy settings.json の statusLine・trustedWorkspaces を書く",
                    )
                }
                Mode::Apply { .. } => {
                    if existed {
                        let dir = ctx.state_dir.join("agy-settings").join("backup");
                        match fsutil::backup_copy(&p, &dir, "settings", BACKUPS) {
                            Ok(copied) => {
                                ctx.say(format!("前の中身を写しました: {}", copied.display()));
                            }
                            Err(e) => {
                                return vec![Outcome::new(
                                    Kind::Failed,
                                    format!("{shown} を控えに写せないので書かない ({e})"),
                                )];
                            }
                        }
                    }
                    match fsutil::write_atomic(&p, after.to_pretty().as_bytes()) {
                        Ok(()) => {
                            ctx.say(format!(
                                "登録しました: {shown} の statusLine・trustedWorkspaces"
                            ));
                            Outcome::new(
                                Kind::Ok,
                                "agy settings.json の statusLine・trustedWorkspaces を書いた",
                            )
                        }
                        Err(e) => Outcome::new(Kind::Failed, format!("{shown} を書けない ({e})")),
                    }
                }
            }
        };
        if !exe.is_file() {
            o = o.note(format!(
                "hook の口 {} が無い。agy-files の手順が写す (dotfiles apply)",
                exe.display()
            ));
        }
        vec![o]
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["agy-files"]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 新規作成で statusLine (二重引用符なし形式) と trustedWorkspaces (pjp mq 専用ワーカーディレクトリ) が書かれ、不要な既定キーは足されない
    //! - 既存の他キー (model 等)・既存 trustedWorkspaces エントリ・順序を保持して更新し (旧引用符付き形式や enabled: false も置き換える)、変更時にバックアップを作成する。既に登録済みなら冪等 (バックアップ無し)
    //! - 既存の trustedWorkspaces が配列でない場合や壊れた JSON は上書きせず Failed になる
    //! - XDG_STATE_HOME が絶対パスならそちら、相対パスなら既定 (~/.local/state/pjp/mq/worker) が trustedWorkspaces に入る
    //! - 空白入りホームは 8.3 短縮パスで解決し、8.3 取得不可時は壊れたコマンドを書かずに Failed になる
    //! - Windows 上で Go の exec.Command("cmd", "/c", cmd) 相当 (引数エスケープ付き) で statusLine コマンドが正常に実行でき、旧二重引用符形式が失敗することを再現できる

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir};

    #[test]
    fn formats_unquoted_statusline_command_and_rejects_unsafe_paths() {
        let exe = Path::new(r"C:\Users\polle\.gemini\config\hooks\dotfiles-agy.exe");
        let cmd = statusline_command(exe, None).unwrap();
        assert_eq!(
            cmd,
            r"C:\Users\polle\.gemini\config\hooks\dotfiles-agy.exe agy-statusline"
        );
        assert!(!cmd.contains('"'));
        // ホストの値の [ccPages] port を書いたホストは --cc-pages-port を足す
        assert_eq!(
            statusline_command(exe, Some(7790)).unwrap(),
            r"C:\Users\polle\.gemini\config\hooks\dotfiles-agy.exe agy-statusline --cc-pages-port 7790"
        );
        assert!(
            statusline_command(
                Path::new(r"C:\Users\John Doe\.gemini\config\hooks\dotfiles-agy.exe"),
                None
            )
            .is_err()
        );
        assert!(statusline_command(Path::new(r"C:\Users\a&b\dotfiles-agy.exe"), None).is_err());
    }

    #[test]
    fn updates_only_status_line_and_preserves_order() {
        let t = TempDir::new("agy-settings");
        let run = |mode: Mode| {
            let sys = FakeSys::new(|_| unreachable!());
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys: &sys,
                out: &mut out,
            };
            AgySettings.run(&mut ctx, mode).remove(0)
        };

        let p = t.write(
            "home/.gemini/antigravity-cli/settings.json",
            "{\n  \"zKey\": \"keep\",\n  \"model\": \"Gemini 4 Carbon (High)\"\n}\n",
        );
        assert_eq!(run(Mode::Check).kind, Kind::Fix);
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.find("\"zKey\"").unwrap() < text.find("\"model\"").unwrap());
        assert!(text.find("\"model\"").unwrap() < text.find("\"statusLine\"").unwrap());
        let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
        let cmd = parsed["statusLine"]["command"].as_str().unwrap();
        assert!(cmd.ends_with("dotfiles-agy.exe agy-statusline"), "{text}");
        assert!(!cmd.contains('"'), "{text}");
        let want_worker = super::super::mq_config::format_native_path(
            &t.path().join("home/.local/state/pjp/mq/worker"),
        );
        assert_eq!(
            parsed["trustedWorkspaces"],
            serde_json::json!([want_worker])
        );
        assert_eq!(
            std::fs::read_dir(t.path().join("state/agy-settings/backup"))
                .unwrap()
                .count(),
            1
        );
        assert_eq!(run(Mode::Check).kind, Kind::Ok);
        // 2 回目の Apply は冪等でバックアップが増えない
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        assert_eq!(
            std::fs::read_dir(t.path().join("state/agy-settings/backup"))
                .unwrap()
                .count(),
            1
        );

        // 既存の trustedWorkspaces を保持しつつ末尾へ追記し、重複しないこと
        std::fs::write(
            &p,
            format!(
                "{{\n  \"trustedWorkspaces\": [\n    \"C:\\\\Users\\\\alice\\\\repo\"\n  ],\n  \"statusLine\": {{\n    \"type\": \"command\",\n    \"command\": {}\n  }}\n}}\n",
                serde_json::to_string(cmd).unwrap()
            ),
        )
        .unwrap();
        assert_eq!(run(Mode::Check).kind, Kind::Fix);
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        let merged: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(
            merged["trustedWorkspaces"],
            serde_json::json!([r"C:\Users\alice\repo", want_worker])
        );
        assert_eq!(run(Mode::Check).kind, Kind::Ok);

        // trustedWorkspaces が配列以外 (文字列・object・null) は上書きせず Failed
        for bad_tw in [
            "{\"trustedWorkspaces\":\"not-array\"}",
            "{\"trustedWorkspaces\":{}}",
            "{\"trustedWorkspaces\":null}",
        ] {
            std::fs::write(&p, bad_tw).unwrap();
            assert_eq!(run(Mode::Check).kind, Kind::Failed, "{bad_tw}");
            assert_eq!(
                run(Mode::Apply { force: false }).kind,
                Kind::Failed,
                "{bad_tw}"
            );
            assert_eq!(std::fs::read_to_string(&p).unwrap(), bad_tw);
        }

        // 旧形式 (二重引用符付き) かつ 30 回失敗後に agy が書いた enabled: false も Check で Fix になり、Apply で外れる
        std::fs::write(
            &p,
            "{\n  \"model\": \"Gemini 4 Carbon (High)\",\n  \"statusLine\": {\n    \"type\": \"command\",\n    \"command\": \"\\\"C:\\\\Users\\\\polle\\\\.gemini\\\\config\\\\hooks\\\\dotfiles-agy.exe\\\" agy-statusline\",\n    \"enabled\": false\n  }\n}\n",
        )
        .unwrap();
        assert_eq!(run(Mode::Check).kind, Kind::Fix);
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        let upgraded: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert!(upgraded["statusLine"].get("enabled").is_none());
        assert!(
            !upgraded["statusLine"]["command"]
                .as_str()
                .unwrap()
                .contains('"')
        );

        // 壊れた JSON は失敗
        std::fs::write(&p, "not json").unwrap();
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Failed);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "not json");
    }

    #[test]
    fn trusted_workspaces_uses_xdg_state_home_or_default() {
        let t = TempDir::new("agy-settings-xdg");
        let xdg = t.path().join("state-custom");
        let xdg_s = xdg.to_string_lossy().into_owned();
        let run_with = |envs: &[(&str, &str)]| {
            let mut sys = FakeSys::new(|_| unreachable!());
            for &(k, v) in envs {
                sys = sys.with_env(k, v);
            }
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys: &sys,
                out: &mut out,
            };
            AgySettings
                .run(&mut ctx, Mode::Apply { force: false })
                .remove(0)
        };
        assert_eq!(run_with(&[("XDG_STATE_HOME", &xdg_s)]).kind, Kind::Ok);
        let p = t.path().join("home/.gemini/antigravity-cli/settings.json");
        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let want_xdg = super::super::mq_config::format_native_path(&xdg.join("pjp/mq/worker"));
        assert_eq!(parsed["trustedWorkspaces"], serde_json::json!([want_xdg]));

        // 相対パスは既定へフォールバック (既存エントリは残しつつ既定パスを末尾に追記)
        assert_eq!(run_with(&[("XDG_STATE_HOME", "rel/state")]).kind, Kind::Ok);
        let parsed2: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let want_def = super::super::mq_config::format_native_path(
            &t.path().join("home/.local/state/pjp/mq/worker"),
        );
        assert_eq!(
            parsed2["trustedWorkspaces"],
            serde_json::json!([want_xdg, want_def])
        );
    }

    #[test]
    fn resolves_spaced_home_via_short_path_or_fails_cleanly() {
        let t = TempDir::new("agy-settings-spaced");
        let spaced_home = t.path().join("John Doe");
        std::fs::create_dir_all(&spaced_home).unwrap();

        // 8.3 短縮パスが取れる場合は短縮パスで書き込む
        let sys_ok = FakeSys::new(|_| RunResult {
            exit: Exit::Code(0),
            output: vec![r"C:\Users\JOHNDO~1".to_string()],
        })
        .with_program("pwsh", "pwsh");
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("dotfiles"),
            roots: Roots::from_home(&spaced_home),
            state_dir: t.path().join("state"),
            host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            sys: &sys_ok,
            out: &mut out,
        };
        assert_eq!(
            AgySettings
                .run(&mut ctx, Mode::Apply { force: false })
                .remove(0)
                .kind,
            Kind::Ok
        );
        let p = spaced_home.join(".gemini/antigravity-cli/settings.json");
        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let cmd = parsed["statusLine"]["command"].as_str().unwrap();
        assert!(cmd.starts_with(r"C:\Users\JOHNDO~1"), "{cmd}");
        assert!(cmd.ends_with("dotfiles-agy.exe agy-statusline"), "{cmd}");
        assert!(!cmd.contains('"'), "{cmd}");

        // 8.3 が取れない場合は壊れた設定を書かずに Failed
        let sys_ng = FakeSys::new(|_| RunResult {
            exit: Exit::Code(1),
            output: vec![],
        })
        .with_program("pwsh", "pwsh");
        let mut out2 = Vec::new();
        let mut ctx2 = Ctx {
            repo: t.path().join("dotfiles"),
            roots: Roots::from_home(&spaced_home),
            state_dir: t.path().join("state"),
            host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            sys: &sys_ng,
            out: &mut out2,
        };
        assert_eq!(
            AgySettings
                .run(&mut ctx2, Mode::Apply { force: false })
                .remove(0)
                .kind,
            Kind::Failed
        );
    }

    /// Windows 上で Go の `exec.Command("cmd", "/c", command)` 相当 (引数エスケープあり) を実 `cmd` で検証する:
    /// - 旧二重引用符形式は `\"` へエスケープされて失敗する (障害再現)
    /// - 新形式は `Command::args(["/d", "/c", &cmd])` と Go `EscapeArg` 厳密再現の両方で成功する
    /// - 空白入りパスは 8.3 短縮パスが取れるボリュームで成功する
    #[cfg(windows)]
    #[test]
    fn cmd_c_executes_statusline_command_with_go_escape() {
        use super::super::agy_files::go_escape_arg;
        use crate::process::RealSys;
        use std::os::windows::process::CommandExt;

        let t = TempDir::new("agy-settings-cmd-c");
        let plain_dir = t.path().join("plain");
        std::fs::create_dir_all(&plain_dir).unwrap();
        let bat = plain_dir.join("dotfiles-agy.cmd");
        std::fs::write(&bat, "@echo off\r\necho %1\r\n").unwrap();

        // 障害再現: 二重引用符付き旧形式は Go の syscall.EscapeArg で \" に化けて失敗する
        let legacy = format!("\"{}\" agy-statusline", bat.display());
        let legacy_out = std::process::Command::new("cmd")
            .raw_arg(format!("/d /c {}", go_escape_arg(&legacy)))
            .output()
            .unwrap();
        assert!(
            !legacy_out.status.success(),
            "旧引用符形式が Go EscapeArg 経由で失敗するはず: {legacy_out:?}"
        );

        // 修正後: 通常の引数エスケープ付き args 渡しと Go EscapeArg 厳密再現の両方で成功する
        let resolved = resolve_cmd_exe(&bat, &RealSys).unwrap();
        let cmd_str = statusline_command(&resolved, None).unwrap();
        for out in [
            std::process::Command::new("cmd")
                .args(["/d", "/c", &cmd_str])
                .output()
                .unwrap(),
            std::process::Command::new("cmd")
                .raw_arg(format!("/d /c {}", go_escape_arg(&cmd_str)))
                .output()
                .unwrap(),
        ] {
            assert!(out.status.success(), "{cmd_str} -> {out:?}");
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).trim(),
                "agy-statusline"
            );
        }

        // 空白入りディレクトリ: 8.3 短縮パスが有効なボリュームなら短縮パスで成功する
        let spaced_dir = t.path().join("dir with space");
        std::fs::create_dir_all(&spaced_dir).unwrap();
        let spaced_bat = spaced_dir.join("dotfiles-agy.cmd");
        std::fs::write(&spaced_bat, "@echo off\r\necho %1\r\n").unwrap();
        if let Ok(short) = resolve_cmd_exe(&spaced_bat, &RealSys) {
            let short_cmd = statusline_command(&short, None).unwrap();
            for out in [
                std::process::Command::new("cmd")
                    .args(["/d", "/c", &short_cmd])
                    .output()
                    .unwrap(),
                std::process::Command::new("cmd")
                    .raw_arg(format!("/d /c {}", go_escape_arg(&short_cmd)))
                    .output()
                    .unwrap(),
            ] {
                assert!(out.status.success(), "{short_cmd} -> {out:?}");
                assert_eq!(
                    String::from_utf8_lossy(&out.stdout).trim(),
                    "agy-statusline"
                );
            }
        }
    }
}
