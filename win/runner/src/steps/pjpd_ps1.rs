//! pJPD の手順 (ps1 の手順の型。`ps1::SPECS` の pjpd) を、本物の Install-Pjpd.ps1 で流す試験。
//!
//! ## 確かめること
//!
//! 本物の Install-Pjpd.ps1 で (PATH に pwsh があれば。Windows の CI でも流れる):
//! - 置き場所 (`%LOCALAPPDATA%\Programs\pJPD`。一時ディレクトリに向ける) が無ければ missing、表のどの版とも合わない中身なら
//!   fix (runner が本物の状態の表の見出しと終了コードを読める)。check と dry-run だけを流す (落とさない。置き場所に書かない)
//! - ホストの値の `[pjpd]` (`installMethod = "zip"`・`jsonDispatcher = false`) の引数を受けても同じ
//! - switch (`windowsPjpd`) が off のホストでは流れない

use super::ps1::{Ps1Spec, Ps1Step, SPECS};
use super::{Mode, Step};
use crate::context::Ctx;
use crate::host::{Groups, parse};
use crate::manifest::Roots;
use crate::process::{CommandSpec, RealSys, RunResult, Sys};
use crate::report::{Kind, Row};
use crate::testutil::TempDir;
use std::path::{Path, PathBuf};

fn spec() -> &'static Ps1Spec {
    SPECS.iter().find(|s| s.id == "pjpd").unwrap()
}

/// runner の外のコマンドの口: 本物の口で打ち、env を足す。`which` は pwsh だけを答える (Windows PowerShell へは落とさない)
struct TestSys {
    pwsh: Option<PathBuf>,
    envs: Vec<(String, String)>,
}

impl Sys for TestSys {
    fn run(&self, spec: &CommandSpec, on_line: &mut dyn FnMut(&str)) -> RunResult {
        let mut s = spec.clone();
        for (k, v) in &self.envs {
            s = s.env(k, v);
        }
        RealSys.run(&s, on_line)
    }

    fn which(&self, name: &str) -> Option<PathBuf> {
        if name == "pwsh" {
            self.pwsh.clone()
        } else {
            None
        }
    }

    fn env(&self, _name: &str) -> Option<String> {
        None
    }
}

/// runner の手順を流し (骨組みの execute で。on/off も見る)、締めの表の行と出力の行を返す。記録を書かないことも確かめる
fn run_runner(
    repo: &Path,
    root: &Path,
    sys: &TestSys,
    host: &str,
    mode: Mode,
) -> (Vec<Row>, Vec<String>) {
    let state = root.join("state");
    let mut out = Vec::new();
    let rows = {
        let mut ctx = Ctx {
            repo: repo.to_path_buf(),
            roots: Roots::from_home(&root.join("win-home")),
            state_dir: state.clone(),
            host: parse(host, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
            sys,
            out: &mut out,
        };
        let steps: Vec<Box<dyn Step>> = vec![Box::new(Ps1Step(spec()))];
        crate::runner::execute(&mut ctx, mode, &steps)
    };
    assert!(!state.exists(), "runner が記録を書いた");
    let lines = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    (rows, lines)
}

/// PATH の本物の pwsh (PowerShell 7)。無ければ None (試験を飛ばす)。WSL で流しても /mnt の下 (本物の Windows の pwsh) は探さない
fn real_pwsh() -> Option<PathBuf> {
    if cfg!(windows) {
        return RealSys.which("pwsh");
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|d| !d.starts_with("/mnt"))
        .map(|d| d.join("pwsh"))
        .find(|p| p.is_file())
}

/// 本物の Install-Pjpd.ps1 の `-Check` を、置き場所を一時ディレクトリに向けて流す (PATH に pwsh が無ければ飛ばす)。
/// 置き場所が無ければ missing、表のどの版とも合わない中身なら fix。落とさない・置き場所に書かない
#[test]
fn reads_the_state_table_of_the_real_ps1() {
    let Some(pwsh) = real_pwsh() else {
        return;
    };
    let t = TempDir::new("pjpd-real");
    let root = t.path().to_path_buf();
    let local = root.join("local");
    let roaming = root.join("roaming");
    std::fs::create_dir_all(&local).unwrap();
    std::fs::create_dir_all(&roaming).unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let sys = TestSys {
        pwsh: Some(pwsh),
        envs: vec![
            ("LOCALAPPDATA".into(), local.display().to_string()),
            ("APPDATA".into(), roaming.display().to_string()),
            ("HOME".into(), root.join("home").display().to_string()),
        ],
    };
    let on = "[tools]\nwindowsPjpd = true\n";
    let zip =
        "[tools]\nwindowsPjpd = true\n[pjpd]\ninstallMethod = \"zip\"\njsonDispatcher = false\n";

    // switch が off のホストでは流れない
    let (rows, _) = run_runner(&repo, &root, &sys, "", Mode::Check);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].kind, Kind::Off, "{rows:?}");

    for host in [on, zip] {
        let (rows, out) = run_runner(&repo, &root, &sys, host, Mode::Check);
        assert_eq!(rows.len(), 1, "{host}: {rows:?}");
        assert_eq!(
            (rows[0].kind, rows[0].text.as_str()),
            (
                Kind::Missing,
                "入っていない → apply で入れる (Install-Pjpd.ps1)"
            ),
            "{host}: {out:?}"
        );
        assert_eq!((rows[0].order, rows[0].id.as_str()), (Some(97), "pjpd"));
    }
    assert!(!local.join("Programs").exists(), "置き場所を作った");

    // 表のどの版とも合わない中身 (入っている版が不明): 入れ替える道
    let dir = local.join("Programs").join("pJPD");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("README.md"), "作り物\n").unwrap();
    let (rows, out) = run_runner(&repo, &root, &sys, on, Mode::DryRun { force: false });
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (rows[0].kind, rows[0].text.as_str()),
        (
            Kind::Fix,
            "固定した版と揃っていない → apply で揃える (Install-Pjpd.ps1)"
        ),
        "{out:?}"
    );
    assert!(
        out.iter()
            .any(|l| l == "[dry-run] Install-Pjpd.ps1 を流す (揃える)"),
        "{out:?}"
    );
    assert!(
        out.iter()
            .any(|l| l.contains("入っている版     : 不明 (中身が表のどの版とも合わない)")),
        "{out:?}"
    );
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["README.md"], "置き場所を変えた");
}
