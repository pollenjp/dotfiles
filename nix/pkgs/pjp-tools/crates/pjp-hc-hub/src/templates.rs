//! ハブの決まりのファイルの雛形 (`assets/hub/`。Orca のハブ ([`Flavor::Orca`]) で替えるものは `assets/hub/orca/`、T3 Code のハブ
//! ([`Flavor::T3`]) で替えるものは `assets/hub/t3/`)。exe に埋め込み、
//! 動くときにハブの種類とこのマシンの値で描く ([`files`])。改行は LF にそろえて書き・比べる (Windows の git の core.autocrlf で CRLF に
//! なっても、同じ中身とみる)。
//!
//! 指示書の雛形は assets の中で `AGENTS.template.md`・`CLAUDE.template.md` の名前で置く (`gitignore` と同じく、ハブでの名前のまま
//! 置くと、エージェント (Claude Code・Codex CLI・Antigravity) は階層ごとの `CLAUDE.md`・`AGENTS.md` を指示書として読むので、この repo で
//! 雛形を直すエージェントがハブの決まりを自分への指示と取る)。ハブには `AGENTS.md`・`CLAUDE.md` の名前で書く。
//!
//! - `AGENTS.md`: 本文正本 (種類ごと)。中の `%USERPROFILE%\h` (Orca のハブは `%USERPROFILE%\o`、T3 Code のハブは
//!   `%USERPROFILE%\t3-hub`。[`windows_mark`]) を、Windows では
//!   ハブの場所 ([`Context::windows_hub`]) にする (ほかの OS ではそのまま)
//! - `CLAUDE.md`: Claude Code が `AGENTS.md` を読むための参照 (`@AGENTS.md`。種類によらない)
//! - `.claude/settings.json`: hook だけを持つ (herdr-app と hc のハブは guard と答え待ちの印・mq 未読差し込みの 2 つ、Orca のハブは guard・
//!   mq 未読差し込みの `pjp mark hook prompt` と、ターンの終わりに cc-pages の panel を出し直す Stop の `pjp mark hook stop`、T3 Code のハブは guard だけ。
//!   答え待ちの印の `pjp mark` は hc の端末にだけ効く)。`skillOverrides` は持たない (話題ごとの skill は、ハブでも入口から名前で呼ぶ)
//! - `.agents/hooks.json`: Antigravity の hook 設定 (`pjp hub guard`・`pjp mark hook prompt`・`pjp mark hook stop`。Orca のハブは guard と
//!   `pjp mark hook prompt`、T3 Code のハブは guard だけ)
//! - `.codex/hooks.json`: Codex CLI の hook 設定 (`pjp hub guard`・`pjp mark hook prompt`・`pjp mark hook stop`。Orca のハブは guard と
//!   `pjp mark hook prompt`、T3 Code のハブは guard だけ)
//! - `.gitignore`: そのまま (種類ごと。違うのは、書いた skill を名乗る頭の文だけ。規則の行は種類によらない)

use std::path::{Path, PathBuf};

use pjp_core::paths;

use crate::flavor::Flavor;

/// 雛形の描き方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Windows のハブの場所を置き換える (`AGENTS.md`)。
    Agents,
    /// そのまま。
    Plain,
}

/// 埋め込んだ雛形の 1 つ (描く前)。
#[derive(Debug, Clone, Copy)]
struct Raw {
    rel: &'static str,
    source: &'static str,
    kind: Kind,
    text: &'static str,
}

const CLAUDE_MD: Raw = Raw {
    rel: "CLAUDE.md",
    source: "CLAUDE.template.md",
    kind: Kind::Plain,
    text: include_str!("../assets/hub/CLAUDE.template.md"),
};

/// gitignore は assets の中に `.gitignore` の名前で置くと、git がその場で効かせるので、別の名前で置く。
const GITIGNORE: Raw = Raw {
    rel: ".gitignore",
    source: "gitignore",
    kind: Kind::Plain,
    text: include_str!("../assets/hub/gitignore"),
};

/// herdr-app と hc のハブの決まりのファイル (この順に写して出す)。
const HC: [Raw; 6] = [
    Raw {
        rel: "AGENTS.md",
        source: "AGENTS.template.md",
        kind: Kind::Agents,
        text: include_str!("../assets/hub/AGENTS.template.md"),
    },
    CLAUDE_MD,
    Raw {
        rel: ".claude/settings.json",
        source: "settings.json",
        kind: Kind::Plain,
        text: include_str!("../assets/hub/settings.json"),
    },
    Raw {
        rel: ".agents/hooks.json",
        source: "agents-hooks.json",
        kind: Kind::Plain,
        text: include_str!("../assets/hub/agents-hooks.json"),
    },
    Raw {
        rel: ".codex/hooks.json",
        source: "codex-hooks.json",
        kind: Kind::Plain,
        text: include_str!("../assets/hub/codex-hooks.json"),
    },
    GITIGNORE,
];

/// Orca のハブの決まりのファイル (ハブの中のパスと並びは [`HC`] と同じ。init の「雛形の外のもの」の見分けもこの 6 つで見る)。
const ORCA: [Raw; 6] = [
    Raw {
        rel: "AGENTS.md",
        source: "orca/AGENTS.template.md",
        kind: Kind::Agents,
        text: include_str!("../assets/hub/orca/AGENTS.template.md"),
    },
    CLAUDE_MD,
    Raw {
        rel: ".claude/settings.json",
        source: "orca/settings.json",
        kind: Kind::Plain,
        text: include_str!("../assets/hub/orca/settings.json"),
    },
    Raw {
        rel: ".agents/hooks.json",
        source: "orca/agents-hooks.json",
        kind: Kind::Plain,
        text: include_str!("../assets/hub/orca/agents-hooks.json"),
    },
    Raw {
        rel: ".codex/hooks.json",
        source: "orca/codex-hooks.json",
        kind: Kind::Plain,
        text: include_str!("../assets/hub/orca/codex-hooks.json"),
    },
    // 頭の文だけが [`GITIGNORE`] と違う (Orca のハブの skill を名乗る)。規則の行は同じ (試験で見る)
    Raw {
        rel: ".gitignore",
        source: "orca/gitignore",
        kind: Kind::Plain,
        text: include_str!("../assets/hub/orca/gitignore"),
    },
];

/// T3 Code のハブの決まりのファイル (ハブの中のパスと並びは [`HC`] と同じ。hook は guard だけ: 答え待ちの印の `pjp mark` は hc の
/// 端末にだけ効き、T3 Code の会話は hc の端末の外。[`ORCA`] の Claude Code の Stop (cc-pages の panel) も持たない)。
const T3: [Raw; 6] = [
    Raw {
        rel: "AGENTS.md",
        source: "t3/AGENTS.template.md",
        kind: Kind::Agents,
        text: include_str!("../assets/hub/t3/AGENTS.template.md"),
    },
    CLAUDE_MD,
    Raw {
        rel: ".claude/settings.json",
        source: "t3/settings.json",
        kind: Kind::Plain,
        text: include_str!("../assets/hub/t3/settings.json"),
    },
    Raw {
        rel: ".agents/hooks.json",
        source: "t3/agents-hooks.json",
        kind: Kind::Plain,
        text: include_str!("../assets/hub/t3/agents-hooks.json"),
    },
    Raw {
        rel: ".codex/hooks.json",
        source: "t3/codex-hooks.json",
        kind: Kind::Plain,
        text: include_str!("../assets/hub/t3/codex-hooks.json"),
    },
    // 頭の文だけが [`GITIGNORE`] と違う (T3 Code のハブの skill を名乗る)。規則の行は同じ (試験で見る)
    Raw {
        rel: ".gitignore",
        source: "t3/gitignore",
        kind: Kind::Plain,
        text: include_str!("../assets/hub/t3/gitignore"),
    },
];

fn raws(flavor: Flavor) -> &'static [Raw; 6] {
    match flavor {
        Flavor::Hc => &HC,
        Flavor::Orca => &ORCA,
        Flavor::T3 => &T3,
    }
}

/// herdr-app と hc のハブの AGENTS.md の中で、Windows のハブの場所に置き換える字 ([`windows_mark`] の hc の値)。
pub const WINDOWS_HUB_MARK: &str = r"%USERPROFILE%\h";
/// 種類 `flavor` の AGENTS.md の中で、Windows のハブの場所に置き換える字 (`%USERPROFILE%\h`・`%USERPROFILE%\o`・`%USERPROFILE%\t3-hub`)。
pub fn windows_mark(flavor: Flavor) -> String {
    format!(r"%USERPROFILE%\{}", flavor.dir_name())
}

/// 描いた雛形の 1 つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    /// ハブの中のパス (`/` 区切り。git の pathspec にもそのまま使う)。
    pub rel: &'static str,
    /// `assets/hub/` の中の名前 (Orca・T3 Code のハブで替えるものは `orca/AGENTS.template.md`・`t3/AGENTS.template.md` の形)。
    pub source: &'static str,
    content: String,
}

/// 雛形を描く元 (ハブの種類とこのマシンの値)。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// ハブの種類 (描く雛形の組)。
    pub flavor: Flavor,
    /// AGENTS.md の [`windows_mark`] に置く字 (Windows ではハブの場所、ほかの OS では印のまま)。
    pub windows_hub: String,
}

impl Context {
    /// ホーム `home` の、herdr-app と hc の既定のハブ (`home` の下の `h`) を描く。
    pub fn at(home: &Path, windows: bool) -> Context {
        let hub = home.join(Flavor::Hc.dir_name());
        Context::for_hub(Flavor::Hc, &hub, home, windows)
    }

    /// 種類 `flavor` のハブ `hub` (絶対パス) を、ホーム `home` の値で描く。`windows` なら AGENTS.md の Windows のハブの場所を `hub` の字に
    /// する (`pjp hub init --dir` に渡した場所。[`hub_text`])。
    pub fn for_hub(flavor: Flavor, hub: &Path, home: &Path, windows: bool) -> Context {
        let windows_hub = if windows {
            hub_text(flavor, hub, home).to_string_lossy().into_owned()
        } else {
            windows_mark(flavor)
        };
        Context {
            flavor,
            windows_hub,
        }
    }
}

/// AGENTS.md に書くハブ `hub` の場所。種類の既定の場所 (`home` の下の `h`・`o`・`t3-hub`) と同じ場所なら、既定の字 (`home` と名前をつないだもの)、
/// ほかは symlink・junction・短い名前 (Windows の 8.3) を解いた字 ([`canonical`])。`pjp hub init --dir` の字 (大文字小文字・区切り・
/// link の違いがありうる) と、`pjp hub hello` が git から引く字 (解いた字) のどちらから描いても、同じ AGENTS.md になる。
pub fn hub_text(flavor: Flavor, hub: &Path, home: &Path) -> PathBuf {
    let default = home.join(flavor.dir_name());
    let same = paths::same_path_here(hub, &default)
        || matches!(
            (paths::real_path(hub), paths::real_path(&default)),
            (Ok(a), Ok(b)) if paths::same_path_here(&a, &b)
        );
    if same { default } else { canonical(hub) }
}

/// `p` の、いちばん近い既存の祖先を解いた字に、無い所の名前をつないだもの (まだ作っていないハブも、作った後に解く字と同じになる)。
/// どの祖先も解けなければ `p` のまま。
pub fn canonical(p: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut cur = p;
    loop {
        if let Ok(real) = paths::real_path(cur) {
            return rest.iter().rev().fold(real, |acc, name| acc.join(name));
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => {
                rest.push(name.to_os_string());
                cur = parent;
            }
            _ => return p.to_path_buf(),
        }
    }
}

/// ハブの種類とこのマシンの値 `ctx` で描いたハブの決まりのファイル (この順に写して出す)。
pub fn files(ctx: &Context) -> Vec<Template> {
    let mark = windows_mark(ctx.flavor);
    raws(ctx.flavor)
        .iter()
        .map(|r| {
            let text = r.text.replace("\r\n", "\n");
            let content = match r.kind {
                Kind::Agents => text.replace(&mark, &ctx.windows_hub),
                Kind::Plain => text,
            };
            Template {
                rel: r.rel,
                source: r.source,
                content,
            }
        })
        .collect()
}

impl Template {
    /// 中身 (改行は LF)。
    pub fn content(&self) -> &str {
        &self.content
    }

    /// `hub` の中のこのファイルのパス (区切りはその OS の形)。
    pub fn path_in(&self, hub: &Path) -> PathBuf {
        self.rel
            .split('/')
            .fold(hub.to_path_buf(), |p, c| p.join(c))
    }

    /// `bytes` (ファイルか blob の中身) が雛形と同じか (CRLF と LF の違いは見ない)。
    pub fn same_as(&self, bytes: &[u8]) -> bool {
        lf(bytes) == self.content.as_bytes()
    }
}

/// CRLF を LF にする。
pub fn lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
            out.push(b'\n');
            i += 2;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 埋めた雛形 (どの種類も) は assets/hub のファイルと同じ中身で、CR を持たない。どの種類のハブも、中のパスと並びは同じ
    //! - AGENTS.md の `%USERPROFILE%\h` (Orca のハブは `%USERPROFILE%\o`) は、Windows ではハブの場所 (既定はホームの下の h・o、
    //!   `--dir` を渡せばその場所) になり、ほかの OS ではそのまま
    //! - Orca のハブの hook は guard と発言時の `pjp mark hook prompt` (Claude Code だけ cc-pages の panel を出し直す Stop も)、
    //!   T3 Code のハブの hook は guard だけ
    //! - Orca・T3 Code のハブの雛形は、書いた skill として pjp-orca-hub・pjp-t3-hub を名乗る (pjp-hc-hub は雛形の置き場の crate の
    //!   パスにだけ出る)。.gitignore の規則の行はどの種類でも同じ
    //! - herdr-app と hc のハブの AGENTS.md は T3 Code の会話を受けず (pjp-t3-hub の入口と T3 の worktree を書かない)、T3 Code の
    //!   ハブの AGENTS.md の入口は pjp-t3-hub だけ
    //! - settings.json は、どの種類のハブでも hook だけを持つ
    //! - hook の command は shell によらず同じに読める形。答え待ちの印を外す hook はいつも 0 で終える

    use super::*;
    use serde_json::{Value, json};

    fn ctx() -> Context {
        ctx_of(Flavor::Hc)
    }

    /// 種類 `flavor` のハブを、Windows でない OS の形で描く元 (AGENTS.md の場所は印のまま)。
    fn ctx_of(flavor: Flavor) -> Context {
        Context {
            flavor,
            windows_hub: windows_mark(flavor),
        }
    }

    fn file(ctx: &Context, source: &str) -> Template {
        files(ctx).into_iter().find(|t| t.source == source).unwrap()
    }

    /// ハブの中のパス `rel` の雛形。
    fn at(ctx: &Context, rel: &str) -> Template {
        files(ctx).into_iter().find(|t| t.rel == rel).unwrap()
    }

    fn json(t: &Template) -> Value {
        serde_json::from_str(t.content()).unwrap()
    }

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!(
                "pjp-hc-hub-templates-{}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn templates_are_the_assets() {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("hub");
        for r in HC.iter().chain(ORCA.iter()).chain(T3.iter()) {
            let on_disk =
                std::fs::read(r.source.split('/').fold(assets.clone(), |p, c| p.join(c))).unwrap();
            assert_eq!(
                lf(&on_disk),
                r.text.replace("\r\n", "\n").as_bytes(),
                "{}",
                r.source
            );
        }
        for flavor in Flavor::ALL {
            for t in files(&ctx_of(flavor)) {
                assert!(!t.content().contains('\r'), "{}", t.source);
            }
        }
        let rels = |raws: &[Raw]| raws.iter().map(|r| r.rel).collect::<Vec<_>>();
        assert_eq!(rels(&HC), rels(&ORCA));
        assert_eq!(rels(&HC), rels(&T3));
    }

    #[test]
    fn agents_md_names_the_windows_hub_of_this_machine() {
        let raw = file(&ctx(), "AGENTS.template.md");
        assert!(
            raw.content().contains(r"`%USERPROFILE%\h`"),
            "{}",
            raw.content()
        );
        let home = Path::new("C:").join("Users").join("user");
        let win = Context::at(&home, true);
        let text = file(&win, "AGENTS.template.md");
        let want = home.join("h").to_string_lossy().into_owned();
        assert!(
            text.content().contains(&format!("`{want}`")),
            "{}",
            text.content()
        );
        assert!(!text.content().contains(WINDOWS_HUB_MARK));
        assert_eq!(Context::at(&home, false).windows_hub, WINDOWS_HUB_MARK);
    }

    /// `pjp hub init --dir` に渡した場所を、Windows では AGENTS.md に書く (前は種類も場所も見ず、いつもホームの下の h だった)
    #[test]
    fn agents_md_names_the_hub_given_by_dir() {
        let home = Path::new("C:").join("Users").join("user");
        for flavor in Flavor::ALL {
            let mark = windows_mark(flavor);
            let raw = at(&ctx_of(flavor), "AGENTS.md");
            assert!(raw.content().contains(&format!("`{mark}`")), "{flavor:?}");
            // 既定の場所 (ホームの下の h・o) と、ほかの場所 (解いた字で書く。この試験のマシンにある所で見る)
            let other_dir = Dir::new(&format!("given-{}", flavor.name()));
            for hub in [home.join(flavor.dir_name()), other_dir.0.join("try-hub")] {
                let win = Context::for_hub(flavor, &hub, &home, true);
                let text = at(&win, "AGENTS.md");
                let want = hub_text(flavor, &hub, &home).to_string_lossy().into_owned();
                assert!(
                    text.content().contains(&format!("`{want}`")),
                    "{flavor:?}: {}",
                    text.content()
                );
                assert!(!text.content().contains(&mark), "{flavor:?}");
            }
            let other = Context::for_hub(flavor, &home.join("x"), &home, false);
            assert_eq!(other.windows_hub, mark, "{flavor:?}");
        }
        assert_eq!(windows_mark(Flavor::Hc), WINDOWS_HUB_MARK);
    }

    /// 既定の場所と同じ場所 (字が同じ・symlink の先が同じ) なら既定の字、ほかは解いた字
    #[test]
    fn hub_text_keeps_the_default_spelling() {
        let d = Dir::new("hub-text");
        // 一時ディレクトリを解いた字 (Windows の CI は短い名前の RUNNER~1、macOS は /var が /private/var への link)
        let base = paths::real_path(&d.0).unwrap();
        let home = d.0.join("home");
        let o = home.join("o");
        std::fs::create_dir_all(&o).unwrap();
        // 既定の場所は、解かずに既定の字 (ホームと名前をつないだもの) のまま
        assert_eq!(hub_text(Flavor::Orca, &o, &home), o);
        // 既定でない場所は解いた字 (まだ無い場所も、いちばん近い既存の祖先を解いて名前をつなぐ)
        let other = d.0.join("try-o");
        assert_eq!(hub_text(Flavor::Orca, &other, &home), base.join("try-o"));
        // 種類の既定でない名前は、既定の場所とみない
        assert_eq!(hub_text(Flavor::Hc, &o, &home), base.join("home").join("o"));
        #[cfg(unix)]
        {
            let link = d.0.join("link-o");
            std::os::unix::fs::symlink(&o, &link).unwrap();
            assert_eq!(hub_text(Flavor::Orca, &link, &home), o);
            let real = d.0.join("real");
            std::fs::create_dir_all(&real).unwrap();
            let via = d.0.join("via");
            std::os::unix::fs::symlink(&real, &via).unwrap();
            assert_eq!(hub_text(Flavor::Orca, &via, &home), base.join("real"));
            assert_eq!(
                hub_text(Flavor::Orca, &via.join("new").join("o2"), &home),
                base.join("real").join("new").join("o2")
            );
        }
        assert_eq!(
            canonical(Path::new("no-such-root-xyz/a")),
            Path::new("no-such-root-xyz/a")
        );
    }

    /// Orca・T3 Code のハブは AGENTS.md の入口でその skill を読ませ、hook は guard (と、Orca のハブの Claude Code だけ panel の Stop)。
    /// 答え待ちの印の pjp mark は hc の端末にだけ効く
    #[test]
    fn guard_only_hubs_have_their_entry_and_only_the_guard() {
        for (flavor, env) in [
            (Flavor::Orca, "ORCA_WORKTREE_ID"),
            (Flavor::T3, "T3CODE_THREAD_ID"),
        ] {
            let c = ctx_of(flavor);
            let agents = at(&c, "AGENTS.md");
            for word in ["pjp hub hello", flavor.skill(), env, "pjp hub guard"] {
                assert!(
                    agents.content().contains(word),
                    "{flavor:?}: {word}: {}",
                    agents.content()
                );
            }
            assert!(
                !agents.content().contains("pjp child new"),
                "{flavor:?}: {}",
                agents.content()
            );
            assert_eq!(at(&c, "CLAUDE.md").content(), "@AGENTS.md\n");
            // .gitignore は、書いた skill を名乗る頭の文のほかは herdr-app と hc のハブと同じ規則
            let rules = |t: &Template| -> Vec<String> {
                t.content()
                    .lines()
                    .filter(|l| !l.is_empty() && !l.starts_with('#'))
                    .map(str::to_owned)
                    .collect()
            };
            let ignore = at(&c, ".gitignore");
            assert_eq!(rules(&ignore), rules(&at(&ctx(), ".gitignore")));
            assert!(
                rules(&ignore).contains(&".claude/settings.local.json".to_owned()),
                "{}",
                ignore.content()
            );
            assert!(
                ignore.content().starts_with(&format!(
                    "# {} の pjp hub init --flavor {} が書いた。",
                    flavor.skill(),
                    flavor.name()
                )),
                "{}",
                ignore.content()
            );

            let settings = at(&c, ".claude/settings.json");
            let v = json(&settings);
            let guard = json!([{
                "matcher": "Write|Edit|MultiEdit|NotebookEdit",
                "hooks": [{"type": "command", "command": "pjp hub guard"}]
            }]);
            // Orca のハブは発言時に pjp mq 未読を差し込む UserPromptSubmit と、Claude Code だけ cc-pages の panel を出し直す Stop を持つ
            let want = if flavor == Flavor::Orca {
                json!({"hooks": {
                    "PreToolUse": guard,
                    "UserPromptSubmit": [{
                        "hooks": [{"type": "command", "command": "pjp mark hook prompt; exit 0"}]
                    }],
                    "Stop": [{
                        "hooks": [{"type": "command", "command": "pjp mark hook stop; exit 0"}]
                    }]
                }})
            } else {
                json!({"hooks": {"PreToolUse": guard}})
            };
            assert_eq!(v, want, "{flavor:?}");
            let mut again = serde_json::to_string_pretty(&v).unwrap();
            again.push('\n');
            assert_eq!(settings.content(), again);

            let agy = json(&at(&c, ".agents/hooks.json"));
            let want_agy = if flavor == Flavor::Orca {
                json!({flavor.skill(): {
                    "PreToolUse": [{
                        "matcher": "write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content",
                        "hooks": [{"type": "command", "command": "pjp hub guard"}]
                    }],
                    "PreInvocation": [{
                        "type": "command",
                        "command": "pjp mark hook prompt"
                    }]
                }})
            } else {
                json!({flavor.skill(): {"PreToolUse": [{
                    "matcher": "write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content",
                    "hooks": [{"type": "command", "command": "pjp hub guard"}]
                }]}})
            };
            assert_eq!(agy, want_agy, "{flavor:?}");
            let codex = json(&at(&c, ".codex/hooks.json"));
            let want_codex = if flavor == Flavor::Orca {
                json!({"hooks": {
                    "PreToolUse": [{
                        "matcher": ".*",
                        "hooks": [{"type": "command", "command": "pjp hub guard"}]
                    }],
                    "UserPromptSubmit": [{
                        "hooks": [{"type": "command", "command": "pjp mark hook prompt"}]
                    }]
                }})
            } else {
                json!({"hooks": {"PreToolUse": [{
                    "matcher": ".*",
                    "hooks": [{"type": "command", "command": "pjp hub guard"}]
                }]}})
            };
            assert_eq!(codex, want_codex, "{flavor:?}");
        }
    }

    #[test]
    fn guard_only_hub_templates_name_only_their_skill() {
        // Orca・T3 Code のハブの雛形は、書いた skill としてその skill を名乗り、pjp-hc-hub は雛形の置き場 (crate) のパスにだけ出る
        for flavor in [Flavor::Orca, Flavor::T3] {
            for t in files(&ctx_of(flavor)) {
                let text = t.content().replace("crates/pjp-hc-hub/", "crates/…/");
                assert!(!text.contains("pjp-hc-hub"), "{}: {}", t.rel, t.content());
            }
            for rel in ["AGENTS.md", ".gitignore"] {
                let t = at(&ctx_of(flavor), rel);
                let want = format!(
                    "{} の pjp hub init --flavor {} が書いた",
                    flavor.skill(),
                    flavor.name()
                );
                assert!(
                    t.content().replace('`', "").contains(&want),
                    "{rel}: {}",
                    t.content()
                );
            }
        }
    }

    /// T3 Code の会話のハブは T3 Code のハブ (~/t3-hub) で、herdr-app と hc のハブの入口は pjp-hc-hub だけ。T3 Code のハブの入口は
    /// pjp-t3-hub だけで、T3 の worktree は T3 Code のハブの名前の下
    #[test]
    fn t3_code_conversations_have_their_own_hub() {
        let hc = at(&ctx(), "AGENTS.md");
        assert!(hc.content().contains("pjp-hc-hub"), "{}", hc.content());
        assert!(
            !hc.content().contains(".t3/worktrees") && !hc.content().contains("T3CODE_THREAD_ID"),
            "{}",
            hc.content()
        );
        let t3 = at(&ctx_of(Flavor::T3), "AGENTS.md");
        assert!(
            t3.content().contains("`~/.t3/worktrees/t3-hub/…`"),
            "{}",
            t3.content()
        );
        assert!(
            t3.content().contains(r"`%USERPROFILE%\t3-hub`"),
            "{}",
            t3.content()
        );
        assert!(
            !t3.content().contains("pjp-orca-hub") && !t3.content().contains("~/h"),
            "{}",
            t3.content()
        );
    }

    #[test]
    fn settings_have_only_hooks() {
        for flavor in Flavor::ALL {
            let t = at(&ctx_of(flavor), ".claude/settings.json");
            let v: Value = serde_json::from_str(t.content()).unwrap();
            let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
            assert_eq!(keys, ["hooks"], "{flavor:?}");
        }
    }

    #[test]
    fn same_as_ignores_crlf_only() {
        let t = file(&ctx(), "CLAUDE.template.md");
        let crlf = t.content().replace('\n', "\r\n");
        assert!(t.same_as(crlf.as_bytes()));
        assert!(!t.same_as(b"# other\n"));
        assert_eq!(lf(b"a\r\nb\rc\r\n"), b"a\nb\rc\n");
    }

    #[test]
    fn path_in_uses_os_separators() {
        let hub = Path::new("hub");
        assert_eq!(
            file(&ctx(), "settings.json").path_in(hub),
            hub.join(".claude").join("settings.json")
        );
    }

    #[test]
    fn hook_command_is_shell_neutral() {
        // PowerShell でも Git Bash でも同じに読める形 (~・$・引用符・; を使わない)
        let v: Value = serde_json::from_str(file(&ctx(), "settings.json").content()).unwrap();
        let cmd = v["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        assert_eq!(cmd, "pjp hub guard");
        assert!(
            cmd.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-')
        );
        assert_eq!(
            v["hooks"]["PreToolUse"][0]["matcher"],
            "Write|Edit|MultiEdit|NotebookEdit"
        );
    }

    /// 答え待ちの印を外す hook。どう落ちても発言を止めず、ターンの終わりで回り続けないよう、`; exit 0` でいつも 0 で終える
    /// (shell を通さない args の形にはしない)。
    #[test]
    fn asking_hooks_are_fail_open() {
        let v: Value = serde_json::from_str(file(&ctx(), "settings.json").content()).unwrap();
        for (event, cmd) in [
            ("UserPromptSubmit", "pjp mark hook prompt; exit 0"),
            ("Stop", "pjp mark hook stop; exit 0"),
        ] {
            let groups = v["hooks"][event].as_array().unwrap();
            assert_eq!(groups.len(), 1, "{event}");
            assert!(groups[0].get("matcher").is_none(), "{event}");
            assert_eq!(
                groups[0]["hooks"],
                json!([{"type": "command", "command": cmd}]),
                "{event}"
            );
        }
    }

    #[test]
    fn agents_md_is_canonical_and_claude_md_includes_it_with_codex_and_agy_hooks() {
        let agents_md = file(&ctx(), "AGENTS.template.md");
        assert_eq!(agents_md.rel, "AGENTS.md");
        assert!(
            agents_md.content().contains("Codex CLI"),
            "{}",
            agents_md.content()
        );

        let claude_md = file(&ctx(), "CLAUDE.template.md");
        assert_eq!(claude_md.rel, "CLAUDE.md");
        assert_eq!(claude_md.content(), "@AGENTS.md\n");

        let hooks = file(&ctx(), "agents-hooks.json");
        assert_eq!(hooks.rel, ".agents/hooks.json");
        let v: Value = serde_json::from_str(hooks.content()).unwrap();
        // トップレベルはフック名 ("pjp-hc-hub") で、Claude 用の "hooks" ラッパーではない
        assert_eq!(
            v.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["pjp-hc-hub"]
        );
        let root = &v["pjp-hc-hub"];
        // PreToolUse は Grouped (matcher + hooks)
        assert_eq!(
            root["PreToolUse"][0]["matcher"],
            "write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content"
        );
        let pre_cmd = root["PreToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        assert_eq!(pre_cmd, "pjp hub guard");
        // PreInvocation・Stop は Flat (matcher 無し、cmd.exe でも sh でも動く素のコマンド文字列)
        for (event, want) in [
            ("PreInvocation", "pjp mark hook prompt"),
            ("Stop", "pjp mark hook stop"),
        ] {
            let handlers = root[event].as_array().unwrap();
            assert_eq!(handlers.len(), 1, "{event}");
            assert!(handlers[0].get("matcher").is_none(), "{event}");
            assert_eq!(handlers[0]["type"], "command", "{event}");
            let cmd = handlers[0]["command"].as_str().unwrap();
            assert_eq!(cmd, want, "{event}");
            assert!(
                cmd.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-'),
                "{event}: {cmd}"
            );
        }

        // Codex CLI 用の .codex/hooks.json (トップレベル "hooks" + Grouped 配列、シェル中立コマンド)
        let codex = file(&ctx(), "codex-hooks.json");
        assert_eq!(codex.rel, ".codex/hooks.json");
        let cv: Value = serde_json::from_str(codex.content()).unwrap();
        assert_eq!(
            cv.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["hooks"]
        );
        assert_eq!(cv["hooks"]["PreToolUse"][0]["matcher"], ".*");
        assert_eq!(
            cv["hooks"]["PreToolUse"][0]["hooks"],
            json!([{"type": "command", "command": "pjp hub guard"}])
        );
        for (event, want) in [
            ("UserPromptSubmit", "pjp mark hook prompt"),
            ("Stop", "pjp mark hook stop"),
        ] {
            let groups = cv["hooks"][event].as_array().unwrap();
            assert_eq!(groups.len(), 1, "{event}");
            assert!(groups[0].get("matcher").is_none(), "{event}");
            assert_eq!(
                groups[0]["hooks"],
                json!([{"type": "command", "command": want}]),
                "{event}"
            );
        }
    }
}
