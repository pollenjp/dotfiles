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
//! - `.claude/settings.json`: 公開の雛形は hook だけを持つ (herdr-app と hc のハブは guard と答え待ちの印の 2 つ、Orca のハブは guard と、
//!   ターンの終わりに cc-pages の panel を出し直す Stop の `pjp mark hook stop`、T3 Code のハブは guard だけ。答え待ちの印の `pjp mark` は
//!   hc の端末にだけ効く)。private な足し分の skill (`pjp-hc-hub-private`) が雛形の重ねのファイル
//!   (`~/.claude/skills/pjp-hc-hub-private/assets/hub/settings.overlay.json`、無ければ private skills クローン新旧パスの
//!   `skills/pjp-hc-hub-private/assets/hub/settings.overlay.json`。形は `{"skillOverrides": {"<skill>": "on", …}}`) を
//!   持っていれば、どちらの種類にもその `skillOverrides` を重ねる (dotfiles-private の ADR 124・128。公開の雛形に private な skill の
//!   名前を並べない)
//! - `.agents/hooks.json`: Antigravity の hook 設定 (`pjp hub guard`・`pjp mark hook prompt`・`pjp mark hook stop`。Orca と T3 Code の
//!   ハブは guard だけ)
//! - `.codex/hooks.json`: Codex CLI の hook 設定 (`pjp hub guard`・`pjp mark hook prompt`・`pjp mark hook stop`。Orca と T3 Code の
//!   ハブは guard だけ)
//! - `.gitignore`: そのまま (種類ごと。違うのは、書いた skill を名乗る頭の文だけ。規則の行は種類によらない)

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use pjp_core::{Error, Result, extras, paths};
use serde_json::{Map, Value};

use crate::flavor::Flavor;

/// 雛形の描き方。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Windows のハブの場所を置き換える (`AGENTS.md`)。
    Agents,
    /// skillOverrides を重ねる (`settings.json`)。
    Settings,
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
        kind: Kind::Settings,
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
        kind: Kind::Settings,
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
        kind: Kind::Settings,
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
/// 雛形の重ねのファイル (ホームからの相対。`/` 区切り)。
pub const OVERLAY_REL: &str = ".claude/skills/pjp-hc-hub-private/assets/hub/settings.overlay.json";
/// skill ディレクトリ内の重ねのファイル相対パス。
const SKILL_OVERLAY_REL: &str = "assets/hub/settings.overlay.json";
/// 重ねのファイルに書けるキー。
const OVERLAY_KEY: &str = "skillOverrides";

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
    /// 重ねる skillOverrides (重ねのファイルが無ければ None)。
    pub overlay: Option<Map<String, Value>>,
}

impl Context {
    /// このマシンの値で、herdr-app と hc の既定のハブ (`~/h`) を描く (ホームは Unix では `HOME`、Windows では `USERPROFILE`)。
    /// 重ねのファイルが壊れていれば Err (終了コード 2)。
    pub fn here() -> Result<Context> {
        Context::at_with_env(
            &paths::home_dir()?,
            cfg!(windows),
            std::env::var_os(extras::SKILLS_ENV).as_deref(),
        )
    }

    /// ホーム `home` の、herdr-app と hc の既定のハブ (`home` の下の `h`) を描く。
    pub fn at(home: &Path, windows: bool) -> Result<Context> {
        Context::at_with_env(home, windows, None)
    }

    /// ホーム `home` と `PJP_SKILLS_DIR` (`skills_env`) の値で、herdr-app と hc の既定のハブ (`home` の下の `h`) を描く。
    pub fn at_with_env(home: &Path, windows: bool, skills_env: Option<&OsStr>) -> Result<Context> {
        let hub = home.join(Flavor::Hc.dir_name());
        Context::for_hub(Flavor::Hc, &hub, home, windows, skills_env)
    }

    /// 種類 `flavor` のハブ `hub` (絶対パス) を、ホーム `home` と `PJP_SKILLS_DIR` (`skills_env`) の値で描く。`windows` なら
    /// AGENTS.md の Windows のハブの場所を `hub` の字にする (`pjp hub init --dir` に渡した場所。[`hub_text`])。
    pub fn for_hub(
        flavor: Flavor,
        hub: &Path,
        home: &Path,
        windows: bool,
        skills_env: Option<&OsStr>,
    ) -> Result<Context> {
        let windows_hub = if windows {
            hub_text(flavor, hub, home).to_string_lossy().into_owned()
        } else {
            windows_mark(flavor)
        };
        let overlay = match read_overlay(&overlay_path(home))? {
            Some(ov) => Some(ov),
            None => match clone_overlay_path(skills_env, home) {
                Some(p) => read_overlay(&p)?,
                None => None,
            },
        };
        Ok(Context {
            flavor,
            windows_hub,
            overlay,
        })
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

/// ホーム `home` の重ねのファイルのパス (既定: `~/.claude/skills/pjp-hc-hub-private/assets/hub/settings.overlay.json`)。
pub fn overlay_path(home: &Path) -> PathBuf {
    OVERLAY_REL
        .split('/')
        .fold(home.to_path_buf(), |p, c| p.join(c))
}

/// private skills クローン新旧パス内の重ねのファイル (存在すればそのパス)。
fn clone_overlay_path(skills_env: Option<&OsStr>, home: &Path) -> Option<PathBuf> {
    let clone = extras::skills_dir_in(skills_env, home).ok()?;
    let p = SKILL_OVERLAY_REL
        .split('/')
        .fold(clone.path.join("skills").join(extras::HUB_SKILL), |p, c| {
            p.join(c)
        });
    p.exists().then_some(p)
}

/// 重ねのファイルを読む。無ければ None。読めない・形が違えば、パスとわけを添えた Err (終了コード 2)。
pub fn read_overlay(path: &Path) -> Result<Option<Map<String, Value>>> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(Error::config(format!(
                "{}: 雛形の重ねのファイルを読めません ({e})",
                path.display()
            )));
        }
    };
    let bad = |why: String| {
        Error::config(format!(
            "{}: 雛形の重ねのファイルの形が違います ({why})。形は {{\"{OVERLAY_KEY}\": {{\"<skill>\": \"on\", …}}}}",
            path.display()
        ))
    };
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| bad(format!("JSON として読めない: {e}")))?;
    let Value::Object(top) = v else {
        return Err(bad("JSON の object でない".to_owned()));
    };
    let unknown: Vec<&str> = top
        .keys()
        .map(String::as_str)
        .filter(|k| *k != OVERLAY_KEY)
        .collect();
    if !unknown.is_empty() {
        return Err(bad(format!(
            "知らないキー: {} (書けるのは {OVERLAY_KEY} だけ)",
            unknown.join(", ")
        )));
    }
    let Some(over) = top.get(OVERLAY_KEY) else {
        return Err(bad(format!("{OVERLAY_KEY} が無い")));
    };
    let Value::Object(over) = over else {
        return Err(bad(format!("{OVERLAY_KEY} が object でない")));
    };
    if let Some((k, _)) = over.iter().find(|(_, v)| !v.is_string()) {
        return Err(bad(format!("{OVERLAY_KEY}.{k} が文字列でない")));
    }
    Ok(Some(over.clone()))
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
                Kind::Settings => settings(&text, ctx.overlay.as_ref()),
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

/// settings.json の雛形 `base` に skillOverrides を重ねた中身。重ねが無ければ `base` のまま (雛形は重ねたときと同じ形で書いて
/// ある: 2 字の字下げ・末尾の改行)。
fn settings(base: &str, overlay: Option<&Map<String, Value>>) -> String {
    let Some(overlay) = overlay else {
        return base.to_owned();
    };
    let mut v: Map<String, Value> =
        serde_json::from_str(base).expect("埋め込んだ settings.json の雛形は JSON の object");
    v.insert(OVERLAY_KEY.to_owned(), Value::Object(overlay.clone()));
    let mut out =
        serde_json::to_string_pretty(&Value::Object(v)).expect("JSON の値は文字列に書ける");
    out.push('\n');
    out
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
    //! - Orca と T3 Code のハブの hook は guard (と、Orca のハブの Claude Code だけ cc-pages の panel を出し直す Stop) で、答え待ちの印の
    //!   hook は無い。重ねはその settings.json にも同じ形で入る
    //! - Orca・T3 Code のハブの雛形は、書いた skill として pjp-orca-hub・pjp-t3-hub を名乗る (pjp-hc-hub は雛形の置き場の crate の
    //!   パスにだけ出る)。.gitignore の規則の行はどの種類でも同じ
    //! - herdr-app と hc のハブの AGENTS.md は T3 Code の会話を受けず (pjp-t3-hub の入口と T3 の worktree を書かない)、T3 Code の
    //!   ハブの AGENTS.md の入口は pjp-t3-hub だけ
    //! - settings.json: 重ねが無ければ hook だけ (skillOverrides の鍵が無い)。重ねれば skillOverrides が hook の後ろに書いた順で入り、
    //!   2 字の字下げと末尾の改行の形は雛形と同じ。重ねが無いときの雛形も、その形で書いてある
    //! - 重ねのファイルが無ければ None。JSON でない・object でない・知らないキー・skillOverrides が無い・object でない・値が文字列でない
    //!   ものは、パスを添えて止まる (終了コード 2)。頭の BOM は読み飛ばす
    //! - hook の command は shell によらず同じに読める形。答え待ちの印を外す hook はいつも 0 で終える

    use super::*;
    use serde_json::json;

    fn ctx(overlay: Option<Value>) -> Context {
        ctx_of(Flavor::Hc, overlay)
    }

    /// 種類 `flavor` のハブを、Windows でない OS の形で描く元 (AGENTS.md の場所は印のまま)。
    fn ctx_of(flavor: Flavor, overlay: Option<Value>) -> Context {
        Context {
            flavor,
            windows_hub: windows_mark(flavor),
            overlay: overlay.map(|v| v.as_object().unwrap().clone()),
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
            for t in files(&ctx_of(flavor, None)) {
                assert!(!t.content().contains('\r'), "{}", t.source);
            }
        }
        let rels = |raws: &[Raw]| raws.iter().map(|r| r.rel).collect::<Vec<_>>();
        assert_eq!(rels(&HC), rels(&ORCA));
        assert_eq!(rels(&HC), rels(&T3));
    }

    #[test]
    fn agents_md_names_the_windows_hub_of_this_machine() {
        let raw = file(&ctx(None), "AGENTS.template.md");
        assert!(
            raw.content().contains(r"`%USERPROFILE%\h`"),
            "{}",
            raw.content()
        );
        let home = Path::new("C:").join("Users").join("user");
        let win = Context::at(&home, true).unwrap();
        let text = file(&win, "AGENTS.template.md");
        let want = home.join("h").to_string_lossy().into_owned();
        assert!(
            text.content().contains(&format!("`{want}`")),
            "{}",
            text.content()
        );
        assert!(!text.content().contains(WINDOWS_HUB_MARK));
        assert_eq!(
            Context::at(&home, false).unwrap().windows_hub,
            WINDOWS_HUB_MARK
        );
    }

    /// `pjp hub init --dir` に渡した場所を、Windows では AGENTS.md に書く (前は種類も場所も見ず、いつもホームの下の h だった)
    #[test]
    fn agents_md_names_the_hub_given_by_dir() {
        let home = Path::new("C:").join("Users").join("user");
        for flavor in Flavor::ALL {
            let mark = windows_mark(flavor);
            let raw = at(&ctx_of(flavor, None), "AGENTS.md");
            assert!(raw.content().contains(&format!("`{mark}`")), "{flavor:?}");
            // 既定の場所 (ホームの下の h・o) と、ほかの場所 (解いた字で書く。この試験のマシンにある所で見る)
            let other_dir = Dir::new(&format!("given-{}", flavor.name()));
            for hub in [home.join(flavor.dir_name()), other_dir.0.join("try-hub")] {
                let win = Context::for_hub(flavor, &hub, &home, true, None).unwrap();
                let text = at(&win, "AGENTS.md");
                let want = hub_text(flavor, &hub, &home).to_string_lossy().into_owned();
                assert!(
                    text.content().contains(&format!("`{want}`")),
                    "{flavor:?}: {}",
                    text.content()
                );
                assert!(!text.content().contains(&mark), "{flavor:?}");
            }
            let other = Context::for_hub(flavor, &home.join("x"), &home, false, None).unwrap();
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
            let c = ctx_of(flavor, None);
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
            assert_eq!(rules(&ignore), rules(&at(&ctx(None), ".gitignore")));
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
            // Orca のハブの Claude Code だけ、ターンの終わりに cc-pages の panel を出し直す (pjp mark hook stop の Orca の形。
            // 控えの無い会話では何もせず、いつも 0 で終える)
            let want = if flavor == Flavor::Orca {
                json!({"hooks": {"PreToolUse": guard, "Stop": [{
                    "hooks": [{"type": "command", "command": "pjp mark hook stop; exit 0"}]
                }]}})
            } else {
                json!({"hooks": {"PreToolUse": guard}})
            };
            assert_eq!(v, want, "{flavor:?}");
            let mut again = serde_json::to_string_pretty(&v).unwrap();
            again.push('\n');
            assert_eq!(settings.content(), again);

            let agy = json(&at(&c, ".agents/hooks.json"));
            assert_eq!(
                agy,
                json!({flavor.skill(): {"PreToolUse": [{
                    "matcher": "write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content",
                    "hooks": [{"type": "command", "command": "pjp hub guard"}]
                }]}}),
                "{flavor:?}"
            );
            let codex = json(&at(&c, ".codex/hooks.json"));
            assert_eq!(
                codex,
                json!({"hooks": {"PreToolUse": [{
                    "matcher": ".*",
                    "hooks": [{"type": "command", "command": "pjp hub guard"}]
                }]}}),
                "{flavor:?}"
            );
            // 重ねはこの種類のハブにも同じ形で入る
            let over = at(
                &ctx_of(flavor, Some(json!({"pjp-b": "on"}))),
                ".claude/settings.json",
            );
            let keys: Vec<String> = json(&over).as_object().unwrap().keys().cloned().collect();
            assert_eq!(keys, ["hooks", "skillOverrides"], "{flavor:?}");
        }
    }

    #[test]
    fn guard_only_hub_templates_name_only_their_skill() {
        // Orca・T3 Code のハブの雛形は、書いた skill としてその skill を名乗り、pjp-hc-hub は雛形の置き場 (crate) のパスにだけ出る
        for flavor in [Flavor::Orca, Flavor::T3] {
            for t in files(&ctx_of(flavor, None)) {
                let text = t.content().replace("crates/pjp-hc-hub/", "crates/…/");
                assert!(!text.contains("pjp-hc-hub"), "{}: {}", t.rel, t.content());
            }
            for rel in ["AGENTS.md", ".gitignore"] {
                let t = at(&ctx_of(flavor, None), rel);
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
        let hc = at(&ctx(None), "AGENTS.md");
        assert!(hc.content().contains("pjp-hc-hub"), "{}", hc.content());
        assert!(
            !hc.content().contains(".t3/worktrees") && !hc.content().contains("T3CODE_THREAD_ID"),
            "{}",
            hc.content()
        );
        let t3 = at(&ctx_of(Flavor::T3, None), "AGENTS.md");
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
    fn settings_without_overlay_has_only_hooks() {
        let t = file(&ctx(None), "settings.json");
        let v: Value = serde_json::from_str(t.content()).unwrap();
        assert_eq!(v.as_object().unwrap().keys().collect::<Vec<_>>(), ["hooks"]);
        // 重ねたときと同じ形 (2 字の字下げ・末尾の改行) で書いてある
        let mut again = serde_json::to_string_pretty(&v).unwrap();
        again.push('\n');
        assert_eq!(t.content(), again);
    }

    #[test]
    fn overlay_adds_skill_overrides_after_the_hooks() {
        let t = file(
            &ctx(Some(json!({"pjp-b": "on", "pjp-a": "off"}))),
            "settings.json",
        );
        let v: Value = serde_json::from_str(t.content()).unwrap();
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["hooks", "skillOverrides"]);
        let skills: Vec<&String> = v["skillOverrides"].as_object().unwrap().keys().collect();
        assert_eq!(skills, ["pjp-b", "pjp-a"]);
        assert!(t.content().ends_with("}\n"), "{}", t.content());
        assert!(
            t.content()
                .contains("\n  \"skillOverrides\": {\n    \"pjp-b\": \"on\",\n"),
            "{}",
            t.content()
        );
    }

    #[test]
    fn overlay_file_is_read_or_refused_with_its_path() {
        let d = Dir::new("overlay");
        let p = overlay_path(&d.0);
        assert!(
            p.ends_with(
                Path::new(".claude")
                    .join("skills")
                    .join("pjp-hc-hub-private")
                    .join("assets")
                    .join("hub")
                    .join("settings.overlay.json")
            )
        );
        assert_eq!(read_overlay(&p).unwrap(), None);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "\u{feff}{\"skillOverrides\": {\"pjp-x\": \"on\"}}\n").unwrap();
        let got = read_overlay(&p).unwrap().unwrap();
        assert_eq!(Value::Object(got), json!({"pjp-x": "on"}));
        assert_eq!(
            Context::at(&d.0, false).unwrap().overlay,
            Some(json!({"pjp-x": "on"}).as_object().unwrap().clone())
        );
        for (text, why) in [
            ("{", "JSON として読めない"),
            ("[]", "object でない"),
            (
                "{\"skillOverrides\": {}, \"hooks\": {}}",
                "知らないキー: hooks",
            ),
            ("{}", "skillOverrides が無い"),
            (
                "{\"skillOverrides\": []}",
                "skillOverrides が object でない",
            ),
            (
                "{\"skillOverrides\": {\"pjp-x\": true}}",
                "skillOverrides.pjp-x が文字列でない",
            ),
        ] {
            std::fs::write(&p, text).unwrap();
            let e = read_overlay(&p).unwrap_err();
            assert_eq!(e.code(), pjp_core::exit::CONFIG, "{text}");
            assert!(e.message().contains(&p.display().to_string()), "{e}");
            assert!(e.message().contains(why), "{text}: {e}");
        }
    }

    #[test]
    fn same_as_ignores_crlf_only() {
        let t = file(&ctx(None), "CLAUDE.template.md");
        let crlf = t.content().replace('\n', "\r\n");
        assert!(t.same_as(crlf.as_bytes()));
        assert!(!t.same_as(b"# other\n"));
        assert_eq!(lf(b"a\r\nb\rc\r\n"), b"a\nb\rc\n");
    }

    #[test]
    fn path_in_uses_os_separators() {
        let hub = Path::new("hub");
        assert_eq!(
            file(&ctx(None), "settings.json").path_in(hub),
            hub.join(".claude").join("settings.json")
        );
    }

    #[test]
    fn hook_command_is_shell_neutral() {
        // PowerShell でも Git Bash でも同じに読める形 (~・$・引用符・; を使わない)
        let v: Value = serde_json::from_str(file(&ctx(None), "settings.json").content()).unwrap();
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
        let v: Value = serde_json::from_str(file(&ctx(None), "settings.json").content()).unwrap();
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
        let agents_md = file(&ctx(None), "AGENTS.template.md");
        assert_eq!(agents_md.rel, "AGENTS.md");
        assert!(
            agents_md.content().contains("Codex CLI"),
            "{}",
            agents_md.content()
        );

        let claude_md = file(&ctx(None), "CLAUDE.template.md");
        assert_eq!(claude_md.rel, "CLAUDE.md");
        assert_eq!(claude_md.content(), "@AGENTS.md\n");

        let hooks = file(&ctx(None), "agents-hooks.json");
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
        let codex = file(&ctx(None), "codex-hooks.json");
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

    #[test]
    fn overlay_falls_back_to_private_skills_clone() {
        let d = Dir::new("overlay-clone");
        let clone =
            d.0.join("ghq")
                .join("github.com")
                .join("pollenjp")
                .join("agent-skills-private");
        std::fs::create_dir_all(
            clone
                .join("skills")
                .join("pjp-hc-hub-private")
                .join("assets")
                .join("hub"),
        )
        .unwrap();
        std::fs::write(clone.join("Cargo.toml"), "[workspace]\n").unwrap();
        std::fs::write(clone.join("rust-toolchain.toml"), "[toolchain]\n").unwrap();
        std::fs::write(
            clone
                .join("skills")
                .join("pjp-hc-hub-private")
                .join("assets")
                .join("hub")
                .join("settings.overlay.json"),
            r#"{"skillOverrides": {"pjp-from-clone": "on"}}"#,
        )
        .unwrap();
        let got = Context::at(&d.0, false).unwrap().overlay.unwrap();
        assert_eq!(Value::Object(got), json!({"pjp-from-clone": "on"}));
    }
}
