//! agy-browser (order 50): Antigravity (`agy`) の `/browser` 機能がローカルの Google Chrome へ接続する前提として、
//! `%LOCALAPPDATA%\Google\Chrome\User Data\Local State` の `devtools.remote_debugging.user-enabled` が `true` かを確認する。
//!
//! `Local State` は Chrome 自身が管理するファイルであり、リモートデバッグの有効化はユーザーの同意操作を伴うため、
//! runner はファイルを一切書き換えず、`Mode::Check`・`Mode::DryRun`・`Mode::Apply` のいずれでも同じ確認と案内を返す。

use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::report::Kind;
use std::path::PathBuf;

/// リモートデバッグが無効・未設定・読めないときに添える ※ の行 (人が Chrome の画面で ON にする。段 3)
pub const NOTE_ENABLE: &str = "[段 3: 人] Google Chrome で chrome://inspect/#remote-debugging にアクセスし、リモートデバッグを ON にする";

/// Local State が見つからないときに添える ※ の行 (Chrome を一度起動してからアクセスする。段 3)
pub const NOTE_LAUNCH_AND_ENABLE: &str = "[段 3: 人] Google Chrome を一度起動してから chrome://inspect/#remote-debugging にアクセスし、リモートデバッグを ON にする";

/// Chrome の `Local State` の置き場
pub fn path(ctx: &Ctx) -> PathBuf {
    ctx.roots
        .local_app_data
        .join("Google")
        .join("Chrome")
        .join("User Data")
        .join("Local State")
}

pub struct AgyBrowser;

impl Step for AgyBrowser {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "agy-browser",
            order: 50,
            title: "Google Chrome のリモートデバッグ有効化 (agy の /browser 用) を確認する",
            gate: Gate::Tool("windowsAgy"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, _mode: Mode) -> Vec<Outcome> {
        let p = path(ctx);
        let shown = p.display().to_string();
        let text = match std::fs::read_to_string(&p) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                ctx.say(format!(
                    "見つかりません: {shown} (Chrome 未起動または未導入)"
                ));
                return vec![
                    Outcome::new(
                        Kind::Manual,
                        "Chrome の Local State が見つからない (agy の /browser を使うには Chrome の起動と設定が要る)",
                    )
                    .note(NOTE_LAUNCH_AND_ENABLE),
                ];
            }
            Err(e) => {
                ctx.say(format!("!! {shown} が読めない ({e})"));
                return vec![
                    Outcome::new(
                        Kind::Manual,
                        format!("Chrome の Local State が読めない ({e})"),
                    )
                    .note(NOTE_ENABLE),
                ];
            }
        };

        let parsed: serde_json::Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                ctx.say(format!("!! {shown} が JSON として読めない ({e})"));
                return vec![
                    Outcome::new(
                        Kind::Manual,
                        format!("Chrome の Local State が JSON として読めない ({e})"),
                    )
                    .note(NOTE_ENABLE),
                ];
            }
        };

        let enabled = parsed
            .get("devtools")
            .and_then(|v| v.get("remote_debugging"))
            .and_then(|v| v.get("user-enabled"))
            .and_then(serde_json::Value::as_bool);

        match enabled {
            Some(true) => {
                ctx.say(format!(
                    "有効です: {shown} の devtools.remote_debugging.user-enabled = true"
                ));
                vec![Outcome::new(
                    Kind::Ok,
                    "Chrome のリモートデバッグは有効 (agy の /browser で接続できる)",
                )]
            }
            Some(false) => {
                ctx.say(format!(
                    "無効です: {shown} の devtools.remote_debugging.user-enabled = false"
                ));
                vec![
                    Outcome::new(
                        Kind::Manual,
                        "Chrome のリモートデバッグが無効 (agy の /browser を使うには手動で有効化が要る)",
                    )
                    .note(NOTE_ENABLE),
                ]
            }
            None => {
                ctx.say(format!(
                    "未設定です: {shown} に devtools.remote_debugging.user-enabled = true が無い"
                ));
                vec![
                    Outcome::new(
                        Kind::Manual,
                        "Chrome のリモートデバッグ設定が未有効 (agy の /browser を使うには手動で有効化が要る)",
                    )
                    .note(NOTE_ENABLE),
                ]
            }
        }
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - `devtools.remote_debugging.user-enabled` が `true` のときは Check・DryRun・Apply のいずれでも Ok を返す
    //! - `false`・キー無し・非 bool 値のときは Manual (⚠) を返し、`[段 3: 人]` と `chrome://inspect/#remote-debugging` の案内を添え、ファイルを書き換えない
    //! - `Local State` ファイル不在時は Manual (⚠) を返し、Chrome を一度起動してから `chrome://inspect/#remote-debugging` へアクセスする案内を添え、ファイルを作らない
    //! - 壊れた JSON のときは Manual (⚠) を返し、`[段 3: 人]` と `chrome://inspect/#remote-debugging` の案内を添え、ファイルを書き換えない
    //! - StepInfo の id・order・gate・ported が規約どおり

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::report::note_tier;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    const MODES: [Mode; 3] = [
        Mode::Check,
        Mode::DryRun { force: false },
        Mode::Apply { force: false },
    ];

    fn run_in(t: &TempDir, mode: Mode) -> Outcome {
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
        let mut outcomes = AgyBrowser.run(&mut ctx, mode);
        assert_eq!(outcomes.len(), 1);
        outcomes.remove(0)
    }

    #[test]
    fn step_info_matches_agy_conventions() {
        let info = AgyBrowser.info();
        assert_eq!(info.id, "agy-browser");
        assert_eq!(info.order, 50);
        assert_eq!(info.gate, Gate::Tool("windowsAgy"));
        assert!(info.ported);
    }

    #[test]
    fn returns_ok_when_remote_debugging_is_enabled() {
        let t = TempDir::new("agy-browser-ok");
        let raw = r#"{"devtools":{"remote_debugging":{"user-enabled":true}}}"#;
        let p = t.write(
            "home/AppData/Local/Google/Chrome/User Data/Local State",
            raw,
        );
        for mode in MODES {
            let o = run_in(&t, mode);
            assert_eq!(o.kind, Kind::Ok, "{mode:?}");
            assert!(o.notes.is_empty(), "{mode:?}: {:?}", o.notes);
            assert_eq!(std::fs::read_to_string(&p).unwrap(), raw);
        }
    }

    #[test]
    fn returns_manual_when_remote_debugging_is_disabled() {
        let t = TempDir::new("agy-browser-false");
        let raw = r#"{"devtools":{"remote_debugging":{"user-enabled":false}}}"#;
        let p = t.write(
            "home/AppData/Local/Google/Chrome/User Data/Local State",
            raw,
        );
        for mode in MODES {
            let o = run_in(&t, mode);
            assert_eq!(o.kind, Kind::Manual, "{mode:?}");
            assert_eq!(o.notes, vec![NOTE_ENABLE.to_string()], "{mode:?}");
            assert_eq!(note_tier(&o.notes[0]), Some(3));
            assert!(o.notes[0].contains("chrome://inspect/#remote-debugging"));
            assert_eq!(std::fs::read_to_string(&p).unwrap(), raw);
        }
    }

    #[test]
    fn returns_manual_when_key_is_missing_or_not_bool() {
        for (idx, raw) in [
            "{}",
            r#"{"devtools":{}}"#,
            r#"{"devtools":{"remote_debugging":{}}}"#,
            r#"{"devtools":{"remote_debugging":{"user-enabled":"true"}}}"#,
        ]
        .into_iter()
        .enumerate()
        {
            let t = TempDir::new(&format!("agy-browser-missing-key-{idx}"));
            let p = t.write(
                "home/AppData/Local/Google/Chrome/User Data/Local State",
                raw,
            );
            for mode in MODES {
                let o = run_in(&t, mode);
                assert_eq!(o.kind, Kind::Manual, "{idx} {mode:?}");
                assert_eq!(o.notes, vec![NOTE_ENABLE.to_string()], "{idx} {mode:?}");
                assert_eq!(note_tier(&o.notes[0]), Some(3));
                assert!(o.notes[0].contains("chrome://inspect/#remote-debugging"));
                assert_eq!(std::fs::read_to_string(&p).unwrap(), raw);
            }
        }
    }

    #[test]
    fn returns_manual_when_local_state_is_missing() {
        let t = TempDir::new("agy-browser-missing-file");
        let p = t
            .path()
            .join("home/AppData/Local/Google/Chrome/User Data/Local State");
        for mode in MODES {
            let o = run_in(&t, mode);
            assert_eq!(o.kind, Kind::Manual, "{mode:?}");
            assert_eq!(
                o.notes,
                vec![NOTE_LAUNCH_AND_ENABLE.to_string()],
                "{mode:?}"
            );
            assert_eq!(note_tier(&o.notes[0]), Some(3));
            assert!(o.notes[0].contains("一度起動"));
            assert!(o.notes[0].contains("chrome://inspect/#remote-debugging"));
            assert!(!p.exists(), "{mode:?}");
        }
    }

    #[test]
    fn returns_manual_when_local_state_is_corrupted_json() {
        let t = TempDir::new("agy-browser-broken-json");
        let raw = "{ broken json";
        let p = t.write(
            "home/AppData/Local/Google/Chrome/User Data/Local State",
            raw,
        );
        for mode in MODES {
            let o = run_in(&t, mode);
            assert_eq!(o.kind, Kind::Manual, "{mode:?}");
            assert_eq!(o.notes, vec![NOTE_ENABLE.to_string()], "{mode:?}");
            assert_eq!(note_tier(&o.notes[0]), Some(3));
            assert!(o.notes[0].contains("chrome://inspect/#remote-debugging"));
            assert_eq!(std::fs::read_to_string(&p).unwrap(), raw);
        }
    }
}
