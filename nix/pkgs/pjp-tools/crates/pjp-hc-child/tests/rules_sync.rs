//! `pjp-child rules sync` を、本物の exe と本物の git で一通り流す (判定ごとの細部は `src/child/tests/sync.rs`)。

use std::path::{Path, PathBuf};
use std::process::Command;

struct Sandbox(PathBuf);

impl Sandbox {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("pjp-hc-child-it-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 差分の形を変えうる利用者の設定
        std::fs::write(
            dir.join("gitconfig"),
            "[color]\n\tui = always\n[diff]\n\texternal = no-such-command\n\tmnemonicPrefix = true\n",
        )
        .unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn local(&self) -> PathBuf {
        self.0.join("config").join("pjp").join("child-rules.md")
    }

    /// 正本を `repo` にして `pjp-child rules sync --source <正本> <extra>` を打ち、終了コードと stdout を返す。
    fn sync(&self, repo: &str, extra: &[&str]) -> (i32, String) {
        let source = self.0.join("repo.md");
        std::fs::write(&source, repo).unwrap();
        let o = Command::new(env!("CARGO_BIN_EXE_pjp-child"))
            .args(["rules", "sync", "--source"])
            .arg(&source)
            .args(extra)
            .env("HOME", self.path())
            .env("USERPROFILE", self.path())
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_STATE_HOME", self.0.join("state"))
            .env("GIT_CONFIG_GLOBAL", self.0.join("gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_COUNT", "0")
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(err.is_empty(), "{err}");
        (
            o.status.code().unwrap(),
            String::from_utf8(o.stdout).unwrap(),
        )
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn default_and_local_edits_through_the_real_exe_and_git() {
    let sb = Sandbox::new("flow");
    let rules = |line: &str| format!("# 既定\n\n- 前の行\n- {line}\n- 後の行\n");

    // 置く → 既定が変わる → 手で直していないので書き換わる
    let (code, out) = sb.sync(&rules("版 1"), &[]);
    assert!(
        code == 0 && out.contains("\nstate=missing\n"),
        "{code} {out}"
    );
    let (code, out) = sb.sync(&rules("版 2"), &[]);
    assert!(
        code == 0 && out.contains("\nstate=outdated\n"),
        "{code} {out}"
    );
    assert_eq!(std::fs::read_to_string(sb.local()).unwrap(), rules("版 2"));

    // ローカルだけを変える → 残る (NUL があっても、差分は字で出す)
    let mine = rules("版 2") + "- この PC の行\n- \0\n";
    std::fs::write(sb.local(), &mine).unwrap();
    let (code, out) = sb.sync(&rules("版 2"), &[]);
    assert!(
        code == 0 && out.contains("\nstate=kept-local\n"),
        "{code} {out}"
    );

    // 既定も変わる → 2 つの差分を出して止まる
    let (code, out) = sb.sync(&rules("版 3"), &[]);
    assert!(
        code == 3 && out.contains("\nstate=conflict\n"),
        "{code} {out}"
    );
    assert_eq!(std::fs::read_to_string(sb.local()).unwrap(), mine);
    let (repo_side, local_side) = out.split_once("ローカルの変更 (base → local)").expect(&out);
    for want in [
        "  --- base.md\n",
        "  +++ repo.md\n",
        "  -- 版 2\n",
        "  +- 版 3\n",
    ] {
        assert!(repo_side.contains(want), "{want:?}\n{out}");
    }
    assert!(!repo_side.contains("この PC の行"), "{out}");
    for want in ["  --- base.md\n", "  +++ local.md\n", "  +- この PC の行\n"] {
        assert!(local_side.contains(want), "{want:?}\n{out}");
    }
    assert!(!local_side.contains("版 3"), "{out}");
    assert!(!out.contains('\u{1b}'), "色を付けない: {out:?}");

    // ローカルを残すと決める → 次からは衝突しない
    let (code, out) = sb.sync(&rules("版 3"), &["--accept-local"]);
    assert_eq!(code, 0, "{out}");
    let (code, out) = sb.sync(&rules("版 3"), &[]);
    assert!(
        code == 0 && out.contains("\nstate=kept-local\n"),
        "{code} {out}"
    );
    assert_eq!(std::fs::read_to_string(sb.local()).unwrap(), mine);
}
