//! op-reason の手順 (ps1 の手順の型。`ps1::SPECS` の op-reason) を、本物の Install-OpReason.ps1 で流す試験。
//!
//! ## 確かめること
//!
//! 本物の Install-OpReason.ps1 で (PATH に pwsh があれば。Windows の CI でも流れる):
//! - 置き場所 (`%LOCALAPPDATA%\Programs\op-reason`。一時ディレクトリに向ける) が無ければ missing、表のどの版とも合わない中身なら fix (runner が本物の
//!   状態の表の見出しと終了コードを読める)。check と dry-run だけを流す (落とさない。置き場所に書かない)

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
    SPECS.iter().find(|s| s.id == "op-reason").unwrap()
}

/// ホストの値 (受け持ちは runner。apply も流す)
fn host(one_password: bool) -> String {
    format!("[tools]\nonePassword = {one_password}\n\n[runner]\nenable = true\n")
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

/// 文の中の「終了コード <数>」の数
fn code_in(s: &str) -> Option<i32> {
    let rest = s.split("終了コード ").nth(1)?;
    rest.chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()
}

/// `-Check` の後に進む道 (runner の check と dry-run が出すもの)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Planned {
    Skipped,
    Ok,
    Install,
    Sync,
    CheckFailed(i32),
}

/// runner の check・dry-run の行から
fn runner_planned(rows: &[Row]) -> Planned {
    assert_eq!(rows.len(), 1, "{rows:?}");
    let r = &rows[0];
    let t = r.text.as_str();
    match r.kind {
        Kind::Off => Planned::Skipped,
        Kind::Ok if t == "揃っている" => Planned::Ok,
        Kind::Missing if t == "入っていない → apply で入れる (Install-OpReason.ps1)" => {
            Planned::Install
        }
        Kind::Fix if t == "固定した版と揃っていない → apply で揃える (Install-OpReason.ps1)" => {
            Planned::Sync
        }
        Kind::Failed
            if t.starts_with("Install-OpReason.ps1 -Check で確かめられなかった (終了コード ") =>
        {
            Planned::CheckFailed(code_in(t).unwrap())
        }
        _ => panic!("知らない行: {r:?}"),
    }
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

/// 本物の Install-OpReason.ps1 の `-Check` を、置き場所を一時ディレクトリに向けて流す (PATH に pwsh が無ければ飛ばす。GitHub Actions の
/// ubuntu と windows の image にはある)。置き場所が無ければ missing、表のどの版とも合わない中身なら fix。落とさない・置き場所に書かない
#[test]
fn reads_the_state_table_of_the_real_ps1() {
    let Some(pwsh) = real_pwsh() else {
        return;
    };
    let t = TempDir::new("op-reason-real");
    let root = t.path().to_path_buf();
    let local = root.join("local");
    std::fs::create_dir_all(&local).unwrap();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let sys = TestSys {
        pwsh: Some(pwsh),
        envs: vec![
            ("LOCALAPPDATA".into(), local.display().to_string()),
            ("HOME".into(), root.join("home").display().to_string()),
        ],
    };
    let (rows, out) = run_runner(&repo, &root, &sys, &host(true), Mode::Check);
    assert_eq!(runner_planned(&rows), Planned::Install, "{out:?}");
    assert_eq!(
        (rows[0].order, rows[0].id.as_str()),
        (Some(90), "op-reason")
    );
    assert!(!local.join("Programs").exists(), "置き場所を作った");

    // 表のどの版とも合わない中身 (入っている版が不明): 入れ替える道
    let dir = local.join("Programs").join("op-reason");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("README.txt"), "作り物\n").unwrap();
    let (rows, out) = run_runner(
        &repo,
        &root,
        &sys,
        &host(true),
        Mode::DryRun { force: false },
    );
    assert_eq!(runner_planned(&rows), Planned::Sync, "{out:?}");
    assert!(
        out.iter()
            .any(|l| l == "[dry-run] Install-OpReason.ps1 を流す (揃える)"),
        "{out:?}"
    );
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["README.txt"], "置き場所を変えた");
}
