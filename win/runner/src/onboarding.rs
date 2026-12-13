//! Claude Code の初めての画面 (色の選択・注意書き) を済ませた印 `hasCompletedOnboarding` を、起こす前にアカウントの `.claude.json` へ入れる。
//!
//! 印は `CLAUDE_CONFIG_DIR` の `.claude.json` (アカウント × マシンごとの実体。Claude Code が書く) にあり、無いとそのアカウントをそのマシンで
//! 初めて起こしたとき、共有の settings.json に theme があっても色の選択から聞かれる。印だけを入れれば色の選択と注意書きは出ない
//! (`lastOnboardingVersion` は要らない。Claude Code 2.1.346 で、一時の `CLAUDE_CONFIG_DIR` で確かめた)。
//!
//! - 印が `true` (真偽値) なら何も書かない (起こすたびに 1 回読むだけ)
//! - 無ければ印だけの JSON を作り、あれば印を `true` にしてほかのキーと順を残す (順を保つ JSON の型 `crate::ojson`。2 字下げと末尾の改行)
//! - 同じ dir の一時ファイルに書いてから入れ替える (動いている会話も `.claude.json` を書き直すので、途中の形を読ませない)。入れ替える直前に
//!   元を読み直し、変わっていれば (ほかの会話が書いた) 入れ替えずに初めから読み直す ([`ATTEMPTS`] 回まで)。無いファイルは hard link で
//!   作る (先に誰かが作っていれば上書きしない)
//! - JSON の object 1 つとして読めない・リンク・ファイルでない・書けないなら触らない ([`Seed::Skipped`])
//!
//! 入力と結果は見本 `nix/tests/fixtures/claude-onboarding/cases.json` のとおり (見本は Linux の launcher の実装と共有する。振る舞いを変えるなら、
//! 見本と両方の実装を一緒に変える)。印はオンボーディングのログインの段も飛ばす (ログインしていないアカウントでは、案内のログインが出ずに
//! Not logged in の入力欄に落ちる) ので、印を入れてよいアカウントかはこの module では決めない。

use crate::fsutil;
use crate::ojson::OValue;
use std::path::Path;

/// 印のキー
pub const KEY: &str = "hasCompletedOnboarding";

/// `CLAUDE_CONFIG_DIR` の中の、印を持つファイルの名前
pub const FILE: &str = ".claude.json";

/// 入れ替える直前に元が変わっていたとき、初めから読み直す回数 (尽きたら触らない)
pub const ATTEMPTS: usize = 3;

/// 印を入れた結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seed {
    /// 印が `true` だった (書いていない)
    Done,
    /// ファイルが無かったので、印だけの JSON を作った
    Created,
    /// 印を `true` にした (ほかのキーと順は残した)
    Updated,
    /// 触らなかった。中身は知らせの文 (「<パス> が … ので」の形。呼ぶ側が頭と結びを付ける)
    Skipped(String),
}

/// `file` (`<CLAUDE_CONFIG_DIR>\.claude.json`) に印を入れる。
pub fn seed(file: &Path) -> Seed {
    seed_with(file, &mut || {})
}

/// [`seed`] の中身。`before_swap` は書いたものを入れ替える直前 (無いファイルを作る直前も) に呼ぶ (試験がほかの会話の書き込みを真似る)。
fn seed_with(file: &Path, before_swap: &mut dyn FnMut()) -> Seed {
    let shown = file.display();
    for _ in 0..ATTEMPTS {
        let meta = match std::fs::symlink_metadata(file) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                match create(file, before_swap) {
                    Ok(true) => return Seed::Created,
                    // 作る直前にほかの会話が作った: 上書きせずに読み直す
                    Ok(false) => continue,
                    Err(e) => return Seed::Skipped(format!("{shown} に書けない ({e})")),
                }
            }
            Err(e) => return Seed::Skipped(format!("{shown} を読めない ({e})")),
        };
        if meta.file_type().is_symlink() {
            // リンクの先は入れ替えない (先を書き換えるか、リンクを実体に替えるかを決められない)。先の印が true なら知らせることも無い
            return match std::fs::read(file).ok().and_then(|b| parse_object(&b)) {
                Some(v) if flag_is_true(&v) => Seed::Done,
                _ => Seed::Skipped(format!("{shown} がリンクになっている")),
            };
        }
        if !meta.is_file() {
            return Seed::Skipped(format!("{shown} がファイルでない"));
        }
        let before = match std::fs::read(file) {
            Ok(b) => b,
            // 見てから読むまでに消えた: 初めから
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Seed::Skipped(format!("{shown} を読めない ({e})")),
        };
        let Some(mut value) = parse_object(&before) else {
            return Seed::Skipped(format!("{shown} が JSON の object として読めない"));
        };
        if flag_is_true(&value) {
            return Seed::Done;
        }
        value.set(KEY, OValue::Bool(true));
        let tmp = match fsutil::write_temp_beside(file, value.to_pretty().as_bytes()) {
            Ok(t) => t,
            Err(e) => return Seed::Skipped(format!("{shown} に書けない ({e})")),
        };
        before_swap();
        // 入れ替える直前に元を読み直す。変わっていれば (ほかの会話が書いた) その中身を消さないよう、入れ替えずに初めから
        if std::fs::read(file).ok().as_deref() != Some(before.as_slice()) {
            let _ = std::fs::remove_file(&tmp);
            continue;
        }
        return match std::fs::rename(&tmp, file) {
            Ok(()) => Seed::Updated,
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                Seed::Skipped(format!("{shown} に書けない ({e})"))
            }
        };
    }
    Seed::Skipped(format!("{shown} が書き換わり続けている"))
}

/// 印だけの JSON を `file` に作る。作れたら true、作る直前にほかの会話が作っていたら false (上書きしない)。一時ファイルに書いてから hard link で
/// 置く (rename は在るファイルを上書きし、`create_new` で開いて書くと書き終わるまでの空のファイルを読ませる)
fn create(file: &Path, before_swap: &mut dyn FnMut()) -> std::io::Result<bool> {
    let value = OValue::Object(vec![(KEY.to_string(), OValue::Bool(true))]);
    let tmp = fsutil::write_temp_beside(file, value.to_pretty().as_bytes())?;
    before_swap();
    let made = std::fs::hard_link(&tmp, file);
    let _ = std::fs::remove_file(&tmp);
    match made {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

/// JSON の object 1 つとして読む (頭の BOM は読み飛ばす)。UTF-8 でない・壊れている・object でない・値が 2 つ以上・対の無いサロゲートは None
fn parse_object(bytes: &[u8]) -> Option<OValue> {
    let text = std::str::from_utf8(bytes).ok()?;
    match OValue::parse(text) {
        Ok(v @ OValue::Object(_)) => Some(v),
        _ => None,
    }
}

/// 印が真偽値の true か (文字列の "true" などは true でないとして書き直す)
fn flag_is_true(value: &OValue) -> bool {
    value.get(KEY) == Some(&OValue::Bool(true))
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 見本 (`nix/tests/fixtures/claude-onboarding/cases.json`) のどの場合も、結果と書いた後の中身 (バイト列) が見本どおり。done と skipped は
    //!   元のまま、skipped の知らせに見本の字が入る。どの場合も一時ファイルを残さない
    //! - リンクは、先の印が true なら Done、そうでなければ触らずに Skipped (リンクはリンクのまま、先も元のまま)。ファイルでない (dir) も Skipped
    //! - 入れ替える直前にほかの会話が書いたら、入れ替えずに読み直し、その中身に印を足す。無いファイルを作る直前にほかの会話が作ったら、
    //!   上書きせずに読み直して印を足す。書き換わり続けるなら [`ATTEMPTS`] 回で諦めて Skipped (ほかの会話の中身を残す)

    use super::*;
    use crate::testutil::TempDir;
    use std::path::PathBuf;

    /// 見本の 1 つ
    struct Case {
        name: String,
        before: Option<String>,
        result: String,
        after: Option<String>,
        note: Option<String>,
    }

    fn cases() -> Vec<Case> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("nix")
            .join("tests")
            .join("fixtures")
            .join("claude-onboarding")
            .join("cases.json");
        let text = std::fs::read_to_string(&path).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let s =
            |c: &serde_json::Value, k: &str| c.get(k).and_then(|x| x.as_str()).map(str::to_string);
        v["cases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| Case {
                name: s(c, "name").unwrap(),
                before: s(c, "before"),
                result: s(c, "result").unwrap(),
                after: s(c, "after"),
                note: s(c, "note"),
            })
            .collect()
    }

    /// dir の中の名前 (並べたもの)
    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    fn file_in(t: &TempDir) -> PathBuf {
        let dir = t.path().join("cfg");
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(FILE)
    }

    #[test]
    fn follows_the_shared_cases() {
        let all = cases();
        assert!(all.len() >= 10, "見本が読めていない");
        for c in all {
            let t = TempDir::new("onboarding-case");
            let file = file_in(&t);
            if let Some(b) = &c.before {
                std::fs::write(&file, b).unwrap();
            }
            let got = seed(&file);
            let name = &c.name;
            match c.result.as_str() {
                "created" => assert_eq!(got, Seed::Created, "{name}"),
                "updated" => assert_eq!(got, Seed::Updated, "{name}"),
                "done" => assert_eq!(got, Seed::Done, "{name}"),
                "skipped" => match &got {
                    Seed::Skipped(msg) => {
                        let note = c.note.as_deref().unwrap();
                        assert!(msg.contains(note), "{name}: {msg}");
                        assert!(msg.contains(&file.display().to_string()), "{name}: {msg}");
                    }
                    other => panic!("{name}: {other:?}"),
                },
                other => panic!("{name}: 見本の result が知らない値 ({other})"),
            }
            let want = match c.result.as_str() {
                "created" | "updated" => c.after.clone().unwrap(),
                _ => c.before.clone().unwrap(),
            };
            assert_eq!(std::fs::read_to_string(&file).unwrap(), want, "{name}");
            assert_eq!(names(file.parent().unwrap()), vec![FILE], "{name}");
        }
    }

    /// リンクは触らない (先の印が true なら Done)。dir も触らない
    #[test]
    fn leaves_links_and_dirs_alone() {
        let t = TempDir::new("onboarding-link");
        let file = file_in(&t);
        let target = t.write("elsewhere/real.json", "{\"a\":1}");
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(&target, &file);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(&target, &file);
        if made.is_ok() {
            match seed(&file) {
                Seed::Skipped(msg) => assert!(msg.ends_with(" がリンクになっている"), "{msg}"),
                other => panic!("{other:?}"),
            }
            assert!(
                std::fs::symlink_metadata(&file)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
            assert_eq!(std::fs::read_to_string(&target).unwrap(), "{\"a\":1}");
            std::fs::write(&target, "{\"hasCompletedOnboarding\":true}").unwrap();
            assert_eq!(seed(&file), Seed::Done);
            std::fs::remove_file(&file).unwrap();
        } else {
            eprintln!("ファイルの symlink を張る権限が無いので、リンクの場合は飛ばす");
        }
        std::fs::create_dir_all(&file).unwrap();
        match seed(&file) {
            Seed::Skipped(msg) => assert!(msg.contains("ファイルでない"), "{msg}"),
            other => panic!("{other:?}"),
        }
        assert!(file.is_dir());
    }

    /// 入れ替える直前にほかの会話が書いたら、その中身を読み直して印を足す
    #[test]
    fn rereads_when_another_session_writes_first() {
        let t = TempDir::new("onboarding-race");
        let file = file_in(&t);
        std::fs::write(&file, "{\"userID\":\"u1\"}").unwrap();
        let mut calls = 0;
        let got = seed_with(&file, &mut || {
            calls += 1;
            if calls == 1 {
                std::fs::write(&file, "{\"userID\":\"u1\",\"numStartups\":2}").unwrap();
            }
        });
        assert_eq!(got, Seed::Updated);
        assert_eq!(calls, 2);
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "{\n  \"userID\": \"u1\",\n  \"numStartups\": 2,\n  \"hasCompletedOnboarding\": true\n}\n"
        );
        assert_eq!(names(file.parent().unwrap()), vec![FILE]);
    }

    /// 無いファイルを作る直前にほかの会話が作ったら、上書きせずに読み直して印を足す
    #[test]
    fn does_not_overwrite_a_file_created_meanwhile() {
        let t = TempDir::new("onboarding-create-race");
        let file = file_in(&t);
        let mut calls = 0;
        let got = seed_with(&file, &mut || {
            calls += 1;
            if calls == 1 {
                std::fs::write(&file, "{\"userID\":\"u2\"}").unwrap();
            }
        });
        assert_eq!(got, Seed::Updated);
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "{\n  \"userID\": \"u2\",\n  \"hasCompletedOnboarding\": true\n}\n"
        );
        assert_eq!(names(file.parent().unwrap()), vec![FILE]);
    }

    /// 書き換わり続けるなら諦めて触らない (ほかの会話の中身が残る)
    #[test]
    fn gives_up_when_the_file_keeps_changing() {
        let t = TempDir::new("onboarding-busy");
        let file = file_in(&t);
        std::fs::write(&file, "{\"n\":0}").unwrap();
        let mut calls = 0;
        let got = seed_with(&file, &mut || {
            calls += 1;
            std::fs::write(&file, format!("{{\"n\":{calls}}}")).unwrap();
        });
        match got {
            Seed::Skipped(msg) => assert!(msg.contains("書き換わり続けている"), "{msg}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(calls, ATTEMPTS);
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            format!("{{\"n\":{ATTEMPTS}}}")
        );
        assert_eq!(names(file.parent().unwrap()), vec![FILE]);
    }
}
