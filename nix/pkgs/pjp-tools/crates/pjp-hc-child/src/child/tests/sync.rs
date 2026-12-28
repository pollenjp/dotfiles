//! 既定の `child-rules.md` の 3-way の配布 (`pjp child rules sync`) と、`--init` が置く既定のテスト。git は偽物 (本物の git と exe は
//! `tests/rules_sync.rs`)。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pjp_core::agent_level::{AgentLevel, AgentLevels};
use pjp_core::exit::{CONFIG, FAILURE, OK};
use pjp_core::hub_config::HubCli;
use pjp_core::text::sha256_hex;

use super::{Out, Sc, World, new_args, run, world};
use crate::testutil::{Fake, fail};

/// exe に埋めた正本 (Windows の checkout は CRLF にしうるので、LF にそろえる)。
fn default_text() -> String {
    include_str!("../../../assets/child-rules.md").replace("\r\n", "\n")
}
/// 衝突の終了コード (runner と setup の script が見る)。
const CONFLICT: u8 = 3;
/// 偽の git が出す差分の中身の行。
const DIFF_LINE: &str = "+偽の差分の行";

struct S {
    fake: Fake,
}

impl S {
    fn new() -> Self {
        Self::with(|f| f)
    }

    fn with(tweak: impl FnOnce(Fake) -> Fake) -> Self {
        let fake = tweak(Fake::new(|argv| {
            assert_eq!(argv[0], "git", "git のほかは打たない: {argv:?}");
            // git diff --no-index は、差があると 1 で終わる
            let mut o = fail(1, "");
            o.stdout = format!(
                "diff --git a b\nindex 111..222 100644\n--- a\n+++ b\n@@ -1 +1 @@\n{DIFF_LINE}\n"
            );
            o
        }));
        Self { fake }
    }

    fn target(&self) -> PathBuf {
        self.fake
            .base()
            .join("config")
            .join("pjp")
            .join("child-rules.md")
    }

    fn state(&self, name: &str) -> PathBuf {
        self.fake
            .base()
            .join("state")
            .join("pjp")
            .join("child-rules-sync")
            .join(name)
    }

    /// 正本 (`--source` に渡すファイル) を書き替え、そのパスを返す。
    fn source(&self, text: &str) -> String {
        let p = self.fake.base().join("repo").join("child-rules.md");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p.to_str().unwrap().to_owned()
    }

    fn edit(&self, text: &str) {
        std::fs::create_dir_all(self.target().parent().unwrap()).unwrap();
        std::fs::write(self.target(), text).unwrap();
    }

    fn local(&self) -> String {
        std::fs::read_to_string(self.target()).unwrap()
    }

    fn recorded(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.state("state.json")).ok()?;
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        Some(v["recorded_sha256"].as_str().unwrap().to_owned())
    }

    fn base(&self) -> Option<String> {
        std::fs::read_to_string(self.state("base.md")).ok()
    }

    /// `pjp child <args>`。
    fn child(&self, args: &[&str]) -> Out {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = super::main(&self.fake, &args, &mut out, &mut err);
        Out {
            code,
            out: String::from_utf8(out).unwrap(),
            err: String::from_utf8(err).unwrap(),
        }
    }

    /// 正本を `repo` にして `pjp child rules sync --source <正本> <extra>`。
    fn sync(&self, repo: &str, extra: &[&str]) -> Out {
        let source = self.source(repo);
        let mut args = vec!["rules", "sync", "--source", source.as_str()];
        args.extend(extra);
        self.child(&args)
    }

    /// `repo` を配って記録した状態にする。
    fn deployed(self, repo: &str) -> Self {
        let r = self.sync(repo, &[]);
        assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
        self
    }

    /// 設定と控えの全部のファイル (何も書いていないことを比べる)。
    fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for e in entries {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(&p, out);
                } else {
                    out.insert(p.clone(), std::fs::read(&p).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        for d in ["config", "state"] {
            walk(&self.fake.base().join(d), &mut out);
        }
        out
    }

    /// git diff に渡した 2 つのファイル (打った順)。
    fn diffed(&self) -> Vec<(String, String)> {
        self.fake
            .calls()
            .iter()
            .map(|c| (c[c.len() - 2].clone(), c[c.len() - 1].clone()))
            .collect()
    }

    /// 退避したファイル (名前と中身。名前の順)。
    fn backups(&self) -> Vec<(String, String)> {
        let mut v: Vec<_> = std::fs::read_dir(self.target().parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap())
            .filter(|e| e.file_name().to_string_lossy().contains(".dotfiles-bak-"))
            .map(|e| {
                (
                    e.file_name().to_string_lossy().into_owned(),
                    std::fs::read_to_string(e.path()).unwrap(),
                )
            })
            .collect();
        v.sort();
        v
    }
}

/// 出力の `state=` の値。
fn state_of(o: &Out) -> &str {
    let found: Vec<&str> = o
        .out
        .lines()
        .filter_map(|l| l.strip_prefix("state="))
        .collect();
    assert_eq!(found.len(), 1, "state= の行は 1 つ: {}\n{}", o.out, o.err);
    found[0]
}

fn assert_state(o: &Out, code: u8, state: &str) {
    assert_eq!(o.code, code, "{}\n{}", o.out, o.err);
    assert_eq!(state_of(o), state, "{}", o.out);
}

const V1: &str = "# 既定 1\n- ルール\n";
const V2: &str = "# 既定 2\n- 新しいルール\n";
const MINE: &str = "# 既定 1\n- この PC のルール\n";

// ---- 判定ごとの振る舞い

#[test]
fn places_the_default_and_records_it_when_missing() {
    let s = S::new();
    assert_state(&s.sync(V1, &[]), OK, "missing");
    assert_eq!(s.local(), V1);
    assert_eq!(s.recorded().unwrap(), sha256_hex(V1.as_bytes()));
    assert_eq!(s.base().unwrap(), V1);

    // 消したら、また置く
    std::fs::remove_file(s.target()).unwrap();
    assert_state(&s.sync(V1, &[]), OK, "missing");
    assert_eq!(s.local(), V1);
}

#[test]
fn without_source_the_embedded_default_is_used() {
    let s = S::new();
    assert_state(&s.child(&["rules", "sync"]), OK, "missing");
    assert_eq!(s.local(), default_text());
    assert_state(&s.child(&["rules", "sync"]), OK, "same");
}

#[test]
fn same_content_only_aligns_the_record() {
    let s = S::new();
    s.edit(V1);
    assert_state(&s.sync(V1, &[]), OK, "record");
    assert_eq!(s.recorded().unwrap(), sha256_hex(V1.as_bytes()));
    assert_eq!(s.base().unwrap(), V1);
    let before = s.snapshot();
    assert_state(&s.sync(V1, &[]), OK, "same");
    assert_eq!(s.snapshot(), before);

    // 手で正本と同じ中身にマージした: 記録が前の版のままでも衝突にせず、記録を進める
    s.edit(V2);
    assert_state(&s.sync(V2, &[]), OK, "record");
    assert_eq!(s.recorded().unwrap(), sha256_hex(V2.as_bytes()));
}

#[test]
fn updates_an_untouched_file_when_the_default_changes() {
    let s = S::new().deployed(V1);
    assert_state(&s.sync(V2, &[]), OK, "outdated");
    assert_eq!(s.local(), V2);
    assert_eq!(s.recorded().unwrap(), sha256_hex(V2.as_bytes()));
    assert_eq!(s.base().unwrap(), V2);
    assert!(s.backups().is_empty(), "手で直していないので退避しない");
}

#[test]
fn keeps_local_edits_while_the_default_is_unchanged() {
    let s = S::new().deployed(V1);
    s.edit(MINE);
    let before = s.snapshot();
    let r = s.sync(V1, &[]);
    assert_state(&r, OK, "kept-local");
    assert!(r.out.contains("ローカルの変更を維持"), "{}", r.out);
    assert_eq!(s.snapshot(), before);

    // 空にしてルールを止めた人のファイルも、既定が変わるまでそのまま
    s.edit("");
    assert_state(&s.sync(V1, &[]), OK, "kept-local");
    assert_eq!(s.local(), "");
}

#[test]
fn reports_a_conflict_without_writing_anything() {
    let s = S::new().deployed(V1);
    s.edit(MINE);
    let before = s.snapshot();
    let r = s.sync(V2, &[]);
    assert_state(&r, CONFLICT, "conflict");
    assert_eq!(s.snapshot(), before);
    let repo = r.out.find("repo 側の変更 (base → repo)").expect(&r.out);
    let local = r.out.find("ローカルの変更 (base → local)").expect(&r.out);
    assert!(repo < local, "{}", r.out);
    assert_eq!(r.out.matches(DIFF_LINE).count(), 2, "{}", r.out);
    assert!(
        !r.out.contains("diff --git"),
        "git の見出しは出さない: {}",
        r.out
    );
    assert!(r.out.contains("pjp child rules sync --force"), "{}", r.out);
    assert!(
        r.out.contains("pjp child rules sync --accept-local"),
        "{}",
        r.out
    );
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(
        s.diffed(),
        [pair("base.md", "repo.md"), pair("base.md", "local.md")]
    );
    // 利用者の git の設定や、本文の NUL に左右されない形で打つ
    for call in s.fake.calls() {
        for want in ["--no-index", "--no-color", "--no-ext-diff", "--text"] {
            assert!(call.iter().any(|a| a == want), "{call:?}");
        }
    }
    // 差分のための写しを残さない
    for dir in s.fake.cwds() {
        let dir = dir.expect("差分は一時ディレクトリで打つ");
        assert!(!dir.exists(), "{}", dir.display());
    }
}

#[test]
fn conflict_without_a_record_compares_local_with_the_default() {
    let s = S::new();
    s.edit(MINE);
    let r = s.sync(V1, &[]);
    assert_state(&r, CONFLICT, "conflict");
    assert!(
        r.out.contains("ローカルと repo の差分 (local → repo)"),
        "{}",
        r.out
    );
    assert!(!r.out.contains("base →"), "{}", r.out);
    assert_eq!(s.diffed(), [("local.md".to_owned(), "repo.md".to_owned())]);
    assert_eq!(s.local(), MINE);
    assert_eq!(s.recorded(), None);
}

#[test]
fn conflict_without_git_still_shows_how_to_resolve() {
    let s = S::with(|f| f.without("git"));
    s.edit(MINE);
    let r = s.sync(V1, &[]);
    assert_state(&r, CONFLICT, "conflict");
    assert!(r.out.contains("git が見つからない"), "{}", r.out);
    assert!(r.out.contains("pjp child rules sync --force"), "{}", r.out);
    assert!(s.fake.calls().is_empty(), "{:?}", s.fake.calls());
}

// ---- 取り込み方

#[test]
fn force_backs_up_local_edits_and_takes_the_default() {
    // 衝突
    let s = S::new().deployed(V1);
    s.edit(MINE);
    let r = s.sync(V2, &["--force"]);
    assert_state(&r, OK, "conflict");
    assert_eq!(s.local(), V2);
    assert_eq!(s.recorded().unwrap(), sha256_hex(V2.as_bytes()));
    assert_eq!(s.base().unwrap(), V2);
    // 偽の時計は 2026-11-16T10:05:00+09:00
    let name = "child-rules.md.dotfiles-bak-20261116-010500Z";
    assert_eq!(s.backups(), [(name.to_owned(), MINE.to_owned())]);
    assert!(r.out.contains(name), "{}", r.out);

    // 手元だけを変えた状態からも既定に戻す。同じ秒の退避は、前の退避を上書きしない
    s.edit("- 2 度目の変更\n");
    assert_state(&s.sync(V2, &["--force"]), OK, "kept-local");
    assert_eq!(s.local(), V2);
    assert_eq!(
        s.backups(),
        [
            (name.to_owned(), MINE.to_owned()),
            (format!("{name}-1"), "- 2 度目の変更\n".to_owned())
        ]
    );
    // 次の回は揃っている
    assert_state(&s.sync(V2, &[]), OK, "same");
}

#[test]
fn force_does_not_back_up_untouched_files() {
    let s = S::new();
    assert_state(&s.sync(V1, &["--force"]), OK, "missing");
    assert_state(&s.sync(V1, &["--force"]), OK, "same");
    assert_state(&s.sync(V2, &["--force"]), OK, "outdated");
    assert_eq!(s.local(), V2);
    assert!(s.backups().is_empty(), "{:?}", s.backups());
}

#[test]
fn accept_local_advances_the_record_and_keeps_the_file() {
    let s = S::new().deployed(V1);
    s.edit(MINE);
    assert_state(&s.sync(V2, &["--accept-local"]), OK, "conflict");
    assert_eq!(s.local(), MINE);
    assert_eq!(s.recorded().unwrap(), sha256_hex(V2.as_bytes()));
    assert_eq!(s.base().unwrap(), V2);
    assert!(s.backups().is_empty());

    // 反映済みなので、同じ正本では衝突しない。もう一度打っても変わらない
    let before = s.snapshot();
    assert_state(&s.sync(V2, &[]), OK, "kept-local");
    assert_state(&s.sync(V2, &["--accept-local"]), OK, "kept-local");
    assert_eq!(s.snapshot(), before);

    // 正本がさらに変わると、また衝突する
    assert_state(&s.sync("# 既定 3\n", &[]), CONFLICT, "conflict");

    // 手で直していなくても、前の版のまま留まれる
    let s = S::new().deployed(V1);
    assert_state(&s.sync(V2, &["--accept-local"]), OK, "outdated");
    assert_eq!(s.local(), V1);
    assert_state(&s.sync(V2, &[]), OK, "kept-local");
}

#[test]
fn accept_local_needs_a_file() {
    let s = S::new();
    let r = s.sync(V1, &["--accept-local"]);
    assert_eq!(r.code, FAILURE, "{}\n{}", r.out, r.err);
    assert!(r.err.contains("残すファイルがありません"), "{}", r.err);
    assert!(s.snapshot().is_empty(), "{:?}", s.snapshot().keys());
}

#[test]
fn resolution_commands_carry_the_source_only_when_it_differs_from_the_embedded_default() {
    // exe に埋めた正本と違う正本: --source を付けないと、打ったコマンドが別の版と比べてしまう
    let s = S::new();
    s.edit(MINE);
    let r = s.sync(V1, &[]);
    let source = s.source(V1);
    for cmd in ["--force", "--accept-local"] {
        let want = format!("pjp child rules sync {cmd} --source '{source}'");
        assert!(r.out.lines().any(|l| l.trim() == want), "{want}\n{}", r.out);
    }

    // 同じ中身 (改行の違いだけも) なら短い形
    for repo in [default_text(), default_text().replace('\n', "\r\n")] {
        let r = s.sync(&repo, &[]);
        assert_state(&r, CONFLICT, "conflict");
        for cmd in ["--force", "--accept-local"] {
            let want = format!("pjp child rules sync {cmd}");
            assert!(r.out.lines().any(|l| l.trim() == want), "{want}\n{}", r.out);
        }
    }
}

// ---- 書かない流し方と、引数・正本の誤り

#[test]
fn check_and_dry_run_write_nothing() {
    for (local, recorded, repo, code, state) in [
        (None, None, V1, OK, "missing"),
        (Some(V1), None, V1, OK, "record"),
        (Some(V1), Some(V1), V1, OK, "same"),
        (Some(V1), Some(V1), V2, OK, "outdated"),
        (Some(MINE), Some(V1), V1, OK, "kept-local"),
        (Some(MINE), Some(V1), V2, CONFLICT, "conflict"),
        (Some(MINE), None, V1, CONFLICT, "conflict"),
    ] {
        let s = match recorded {
            Some(r) => S::new().deployed(r),
            None => S::new(),
        };
        if let Some(l) = local {
            s.edit(l);
        }
        let before = s.snapshot();
        for mode in ["--check", "--dry-run"] {
            assert_state(&s.sync(repo, &[mode]), code, state);
            assert_eq!(s.snapshot(), before, "{mode} {state}");
        }
        // 予告は、打つときと同じく終わる
        assert_state(&s.sync(repo, &["--dry-run", "--force"]), OK, state);
        if local.is_some() {
            assert_state(&s.sync(repo, &["--dry-run", "--accept-local"]), OK, state);
        }
        assert_eq!(s.snapshot(), before, "{state}");
    }
}

#[test]
fn contradicting_options_are_config_errors() {
    let s = S::new().deployed(V1);
    s.edit(MINE);
    let before = s.snapshot();
    for extra in [
        &["--force", "--accept-local"][..],
        &["--check", "--dry-run"],
        &["--check", "--force"],
        &["--check", "--accept-local"],
        &["余分"],
        &["--init"],
    ] {
        let r = s.sync(V2, extra);
        assert_eq!(r.code, CONFIG, "{extra:?}: {}\n{}", r.out, r.err);
        assert_eq!(s.snapshot(), before, "{extra:?}");
    }
}

#[test]
fn unreadable_or_empty_source_changes_nothing() {
    let s = S::new().deployed(V1);
    let before = s.snapshot();
    let missing = s.fake.base().join("no-such.md");
    let r = s.child(&["rules", "sync", "--source", missing.to_str().unwrap()]);
    assert_eq!(r.code, FAILURE, "{}\n{}", r.out, r.err);
    // 壊れた checkout の空の正本で、手元のルールを空にしない (--force でも)
    for extra in [&[][..], &["--force"]] {
        let r = s.sync("  \n", extra);
        assert_eq!(r.code, FAILURE, "{}\n{}", r.out, r.err);
        assert!(r.err.contains("空"), "{}", r.err);
    }
    assert_eq!(s.snapshot(), before);
}

// ---- 中身の読み方・壊れた記録

#[test]
fn newlines_and_bom_are_not_edits() {
    let s = S::new().deployed(V1);
    let crlf = format!("\u{feff}{}", V1.replace('\n', "\r\n"));
    s.edit(&crlf);
    assert_state(&s.sync(V1, &[]), OK, "same");
    assert_eq!(s.local(), crlf, "同じ中身なら書き直さない");
    // 正本の側の改行も同じ
    assert_state(&s.sync(&crlf, &[]), OK, "same");
    assert_state(
        &s.sync(&format!("\u{feff}{}", V2.replace('\n', "\r\n")), &[]),
        OK,
        "outdated",
    );
    assert_eq!(s.local(), V2);
}

#[test]
fn a_local_file_that_is_not_utf8_is_kept_and_can_be_backed_up() {
    let s = S::new().deployed(V1);
    let bytes = b"- \x83\x8b\x81\x5b\x83\x8b\n";
    std::fs::write(s.target(), bytes).unwrap();
    assert_state(&s.sync(V1, &[]), OK, "kept-local");
    assert_state(&s.sync(V2, &[]), CONFLICT, "conflict");
    assert_eq!(std::fs::read(s.target()).unwrap(), bytes);
    assert_state(&s.sync(V2, &["--force"]), OK, "conflict");
    let bak = std::fs::read_dir(s.target().parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().contains(".dotfiles-bak-"))
        .unwrap();
    assert_eq!(std::fs::read(bak).unwrap(), bytes, "元のバイト列を退避する");
}

#[test]
fn a_broken_record_is_treated_as_missing() {
    for broken in [
        "",
        "{",
        "[]",
        "{\"version\": 1}",
        "{\"version\": 1, \"recorded_sha256\": 3}",
    ] {
        let s = S::new().deployed(V1);
        std::fs::write(s.state("state.json"), broken).unwrap();
        s.edit(MINE);
        let r = s.sync(V1, &[]);
        assert_state(&r, CONFLICT, "conflict");
        assert!(r.out.contains("記録を読めない"), "{broken:?}: {}", r.out);
        assert_eq!(s.local(), MINE);

        // 手元が正本と同じなら、記録を作り直す
        s.edit(V1);
        assert_state(&s.sync(V1, &[]), OK, "record");
        assert_eq!(s.recorded().unwrap(), sha256_hex(V1.as_bytes()));
    }
}

#[test]
fn a_base_that_does_not_match_the_record_is_not_used() {
    let s = S::new().deployed(V1);
    std::fs::write(s.state("base.md"), "# 別の版\n").unwrap();
    // 揃っているときは、記録を直す
    assert_state(&s.sync(V1, &["--check"]), OK, "record");
    s.edit(MINE);
    let r = s.sync(V2, &[]);
    assert_state(&r, CONFLICT, "conflict");
    assert!(
        r.out.contains("ローカルと repo の差分 (local → repo)"),
        "{}",
        r.out
    );
    s.edit(V1);
    assert_state(&s.sync(V1, &[]), OK, "record");
    assert_eq!(s.base().unwrap(), V1);
}

// ---- 書けない・読めない

/// 記録の置き場を作れないなら、ファイルにも触らない (`child-rules-sync` の名前にふつうのファイルがある)
#[test]
fn an_unwritable_record_leaves_the_file_alone() {
    let s = S::new();
    s.edit(MINE);
    let dir = s.state("x").parent().unwrap().to_path_buf();
    std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
    std::fs::write(&dir, "").unwrap();
    let r = s.sync(V1, &["--force"]);
    assert_eq!(r.code, FAILURE, "{}\n{}", r.out, r.err);
    assert_eq!(s.local(), MINE);
    assert!(s.backups().is_empty(), "{:?}", s.backups());
}

/// ファイルは書けて記録を書き終えられなかったら、書いたことと退避した先を出す (`state.json` の名前にディレクトリがある)
#[test]
fn a_half_finished_record_says_what_was_written() {
    let s = S::new();
    s.edit(MINE);
    std::fs::create_dir_all(s.state("state.json")).unwrap();
    let r = s.sync(V1, &["--force"]);
    assert_eq!(r.code, FAILURE, "{}\n{}", r.out, r.err);
    assert_eq!(s.local(), V1);
    assert_eq!(s.backups().len(), 1);
    assert!(r.out.contains(&s.backups()[0].0), "{}", r.out);
    assert!(r.err.contains("child-rules.md は書いた"), "{}", r.err);
}

/// `path` を読み書きできなくして `f` を流し、元に戻す。権限の効かない user (root) なら、流さずに None。
#[cfg(unix)]
fn with_mode<T>(path: &Path, mode: u32, f: impl FnOnce() -> T) -> Option<T> {
    use std::os::unix::fs::PermissionsExt;
    let before = std::fs::metadata(path).unwrap().permissions();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    let blocked = if path.is_dir() {
        std::fs::write(path.join("probe"), "").is_err()
    } else {
        std::fs::read(path).is_err()
    };
    let out = blocked.then(f);
    std::fs::set_permissions(path, before).unwrap();
    out
}

/// 配布先に書けなかったのに記録を進めると、次から「ローカルだけが変わった」と読まれ、新しい既定が二度と届かない
#[cfg(unix)]
#[test]
fn a_failed_write_does_not_advance_the_record() {
    let s = S::new().deployed(V1);
    let dir = s.target().parent().unwrap().to_path_buf();
    let Some(r) = with_mode(&dir, 0o555, || s.sync(V2, &[])) else {
        return;
    };
    assert_eq!(r.code, FAILURE, "{}\n{}", r.out, r.err);
    assert_eq!(s.recorded().unwrap(), sha256_hex(V1.as_bytes()));
    assert_state(&s.sync(V2, &[]), OK, "outdated");
    assert_eq!(s.local(), V2);
}

/// 読めないファイルを「無い」とみなして上書きしない
#[cfg(unix)]
#[test]
fn an_unreadable_file_is_not_treated_as_missing() {
    let s = S::new().deployed(V1);
    s.edit(MINE);
    for extra in [&[][..], &["--force"], &["--check"]] {
        let Some(r) = with_mode(&s.target(), 0o000, || s.sync(V2, extra)) else {
            return;
        };
        assert_eq!(r.code, FAILURE, "{extra:?}: {}\n{}", r.out, r.err);
        assert_eq!(s.local(), MINE, "{extra:?}");
    }
}

/// 指す先が無いリンク (まだ clone していない repo など) を、ふつうのファイルに替えない。戻ったときに、その人のルールが黙って使われなくなる
#[cfg(unix)]
#[test]
fn a_dangling_link_is_kept_and_reported() {
    let s = S::new();
    let gone = s.fake.base().join("not-cloned").join("rules.md");
    std::fs::create_dir_all(s.target().parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&gone, s.target()).unwrap();
    let source = s.source(V1);
    for args in [
        &["rules", "sync", "--source", source.as_str()][..],
        &["rules", "sync", "--source", source.as_str(), "--force"],
        &["rules", "sync", "--source", source.as_str(), "--check"],
        &["rules", "--init"],
    ] {
        let r = s.child(args);
        assert_eq!(r.code, FAILURE, "{args:?}: {}\n{}", r.out, r.err);
        assert!(
            r.err.contains(gone.to_str().unwrap()),
            "指す先を出す: {}",
            r.err
        );
        assert!(s.target().is_symlink(), "{args:?}");
        assert!(!gone.exists(), "{args:?}");
    }
    assert_eq!(s.recorded(), None);
}

#[cfg(unix)]
#[test]
fn a_linked_target_is_written_through() {
    let s = S::new().deployed(V1);
    let real = s.fake.base().join("mine").join("rules.md");
    std::fs::create_dir_all(real.parent().unwrap()).unwrap();
    std::fs::rename(s.target(), &real).unwrap();
    std::os::unix::fs::symlink(&real, s.target()).unwrap();
    assert_state(&s.sync(V2, &[]), OK, "outdated");
    assert!(s.target().is_symlink(), "リンクを残す");
    assert_eq!(std::fs::read_to_string(&real).unwrap(), V2);
}

// ---- --init と鮮度ガード

/// 既定レベル (`L2 (standard)`) の claude・agy の effort と、`--effort` を省いたときに道具が使う値が同じ
#[test]
fn the_tables_default_is_the_tools_default() {
    let text = default_text();
    assert_eq!(
        text.matches("| `L2 (standard)` (既定) |").count(),
        2,
        "作業分類表と CLI 別対応表の 2 表に L2 (standard) (既定) がある"
    );
    let row = text
        .lines()
        .find(|l| l.starts_with("| `L2 (standard)` (既定) |") && l.contains("claude-opus-5-6"))
        .expect("CLI 別対応表の L2 (standard) (既定) 行がある");
    let want = format!("/ `{}` |", super::super::new::DEFAULT_EFFORT);
    assert_eq!(row.matches(&want).count(), 2, "{row}");
}

/// 「CLI 別 `(model, effort)` 対応表」は、道具が引く表 (`pjp-core` の正本) の写し
#[test]
fn the_table_in_the_rules_is_the_embedded_one() {
    let text = default_text();
    let (_, table) = text
        .split_once("### 2. CLI 別 `(model, effort)` 対応表")
        .expect("対応表の見出しがある");
    let rows: Vec<Vec<&str>> = table
        .lines()
        .skip_while(|l| !l.starts_with('|'))
        .take_while(|l| l.starts_with('|'))
        .map(|l| l.trim_matches('|').split('|').map(str::trim).collect())
        .collect();
    let levels = AgentLevels::builtin();
    let header: Vec<String> = HubCli::ALL
        .iter()
        .map(|c| format!("`{}` (`--model` / `--effort`)", c.name()))
        .collect();
    assert_eq!(rows[0][1..], header[..]);
    assert_eq!(rows.len(), 2 + AgentLevel::ALL.len(), "{rows:#?}");
    for (level, row) in AgentLevel::ALL.into_iter().zip(&rows[2..]) {
        let default = if level == AgentLevel::DEFAULT {
            " (既定)"
        } else {
            ""
        };
        assert_eq!(row[0], format!("`{}`{default}", levels.label(level)));
        for (cli, cell) in HubCli::ALL.into_iter().zip(&row[1..]) {
            let want = &levels.get(level, cli).strength;
            assert_eq!(*cell, format!("`{}` / `{}`", want.model, want.effort));
        }
    }
}

#[test]
fn init_places_the_default_and_records_it() {
    let s = S::new();
    let r = s.child(&["rules", "--init"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(r.out.matches("作成した:").count(), 2, "{}", r.out);
    assert_eq!(s.local(), default_text());
    // 記録が無いと、次に正本が変わったとき、手で直していないのに衝突する
    assert_state(&s.sync(V2, &[]), OK, "outdated");
    assert_eq!(s.local(), V2);

    // 既存は書き換えず、記録も動かさない
    s.edit(MINE);
    let before = s.snapshot();
    let r = s.child(&["rules", "--init"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    assert_eq!(
        r.out.matches("既存 (上書きしない):").count(),
        2,
        "{}",
        r.out
    );
    assert_eq!(s.snapshot(), before);
}

#[test]
fn the_default_goes_through_the_freshness_guard_once() {
    let w: World = world(Sc::default());
    let r = run(&w, &["rules", "sync"]);
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
    // 手で直していない既定でも、読ませるために 1 回止まる
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, FAILURE, "{}\n{}", r.out, r.err);
    assert!(r.err.contains("| 任せる作業 |"), "{}", r.err);
    let r = run(&w, &new_args(&w, &[]));
    assert_eq!(r.code, OK, "{}\n{}", r.out, r.err);
}
