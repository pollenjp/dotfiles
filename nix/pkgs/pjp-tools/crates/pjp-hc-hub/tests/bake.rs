//! `pjp hub bake` の結合のテスト (偽のホームの一時ディレクトリに herdr-app の home と panel.json を作る。手元の herdr-app の
//! home には触らない)。panel の図の雛形 (`assets/panel/` の act・route・compare と sections.json) を焼いた写しを、golden
//! (`tests/bake/*.svg`) と比べる。
//!
//! 雛形か焼き方を直して golden を作り直すときは、`PJP_BAKE_RECORD=1 cargo test -p pjp-hc-hub --test bake` で書き直し、
//! 中身を目で確かめて commit する。雛形の図の細かさ (根の width・height が viewBox の [`FINENESS`] 倍) と、panel-figures.md の
//! 「細かさ」の倍率も見る (claude-skills の Python の雛形の試験の、細かさの検査を写したもの。ほかの検査 (marks と箱の合い方・色) は
//! 写していない)。
//!
//! [`FINENESS`]: pjp_hc_hub::bake::FINENESS

mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{Sandbox, rel_path, stderr, stdout};

const NOW: &str = "2026-11-23T22:40:00+09:00";
const FIGURES: [&str; 3] = ["act.svg", "route.svg", "compare.svg"];
const MINIS: [&str; 3] = ["mini-flow.svg", "mini-before-after.svg", "mini-branch.svg"];

/// 図の雛形 (skill pjp-hc-hub の assets/panel。dotfiles の nix/files/claude/skills/pjp-hc-hub/assets/panel)
fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../files/claude/skills/pjp-hc-hub/assets/panel")
}

fn goldens() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("bake")
}

/// 改行を LF にそろえて読む (Windows の checkout で CRLF になっても同じ中身とみる)。
fn read(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .replace("\r\n", "\n")
}

struct T {
    sb: Sandbox,
    /// 図のフォルダ。正本の形は panel.json の隣の `fig/`、前の形は herdr-app の home の `<home>/pjp-hub-panel-media/TKT-n`。
    media: PathBuf,
    panel: PathBuf,
    out: PathBuf,
}

impl T {
    /// 正本の形: 雛形の図を panel.json の隣の `fig/` に、sections.json (src は `fig/<名前>.svg`) を panel.json に置く。偽のホームの
    /// `~/.config/herdr-app` が herdr-app の home。
    fn new(name: &str) -> T {
        let sb = Sandbox::new(name);
        let panel = rel_path(&sb.root, "scratch/hub-panel/panel.json");
        let media = rel_path(&sb.root, "scratch/hub-panel/fig");
        for f in FIGURES.iter().chain(&MINIS) {
            sb.write(&media.join(f), read(&assets().join(f)));
        }
        sb.write(&panel, read(&assets().join("sections.json")));
        let out = rel_path(&sb.root, "scratch/ticket-fig");
        T {
            sb,
            media,
            panel,
            out,
        }
    }

    /// 前の形: 雛形の図を herdr-app の home の `pjp-hub-panel-media/TKT-n` に置き、panel.json の src を `TKT-n/<名前>.svg` にする。
    fn old(name: &str) -> T {
        let sb = Sandbox::new(name);
        let media = rel_path(&sb.home, ".config/herdr-app/pjp-hub-panel-media/TKT-n");
        for f in FIGURES.iter().chain(&MINIS) {
            sb.write(&media.join(f), read(&assets().join(f)));
        }
        let panel = rel_path(&sb.root, "scratch/hub-panel/panel.json");
        sb.write(
            &panel,
            read(&assets().join("sections.json")).replace("fig/", "TKT-n/"),
        );
        let out = rel_path(&sb.root, "scratch/ticket-fig");
        T {
            sb,
            media,
            panel,
            out,
        }
    }

    /// `pjp-hub bake <panel.json> <ids>… --out <out>` に `extra` を足して打つ (PJP_NOW を決め、HERDR_APP_HOME は消す)。
    fn bake(&self, ids: &[&str], out: &Path, extra: &[&str]) -> Output {
        let panel = self.panel.to_string_lossy().into_owned();
        let out = out.to_string_lossy().into_owned();
        let mut args = vec!["bake", panel.as_str()];
        args.extend(ids);
        args.extend(["--out", out.as_str()]);
        args.extend(extra);
        let mut c = self.sb.hub(&args);
        c.env("PJP_NOW", NOW).env_remove("HERDR_APP_HOME");
        c.output().unwrap()
    }
}

/// golden を書き直すとき (`PJP_BAKE_RECORD` が空でない)。
fn recording() -> bool {
    std::env::var_os("PJP_BAKE_RECORD").is_some_and(|v| !v.is_empty())
}

fn ok(out: &Output) {
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {}\nstderr: {}",
        stdout(out),
        stderr(out)
    );
}

#[test]
fn templates_are_baked_like_the_goldens() {
    let t = T::new("goldens");
    let out = t.bake(&["act", "route", "compare"], &t.out, &[]);
    ok(&out);
    let so = stdout(&out);
    for f in FIGURES {
        let written = read(&t.out.join(f));
        let golden = goldens().join(f);
        if recording() {
            std::fs::create_dir_all(goldens()).unwrap();
            std::fs::write(&golden, &written).unwrap();
            continue;
        }
        assert_eq!(
            written,
            read(&golden),
            "{f} が golden と違う (焼き方を直したなら PJP_BAKE_RECORD=1 で書き直す)"
        );
        // panel に載せた図は書き換えない
        assert_eq!(read(&t.media.join(f)), read(&assets().join(f)), "{f}");
    }
    for want in [
        format!(
            "act: {} に書いた (flow 2・pulse 2 を焼いた)\n  caption: 2026/11/23 22:40 の panel の図: R1 手順の名前 (① ②) — 誰が何をして、何がどこへ行くか (1 行)\n",
            t.out.join("act.svg").display()
        ),
        format!(
            "route: {} に書いた (flow 2・pulse 1 を焼いた)\n",
            t.out.join("route.svg").display()
        ),
        format!(
            "compare: {} に書いた (marks なし。焼かずに写した)\n  caption: 2026/11/23 22:40 の panel の図: 案 A と案 B — どこが違い、どちらを推すか (1 行)\n",
            t.out.join("compare.svg").display()
        ),
    ] {
        assert!(so.contains(&want), "{want}\n---\n{so}");
    }
    assert!(!so.contains("!!"), "{so}");
    assert_eq!(stderr(&out), "");
}

#[test]
fn minis_are_copied_and_srcs_name_their_sections() {
    let t = T::new("minis");
    let out = t.bake(&["fig/mini-flow.svg", "fig/act.svg"], &t.out, &[]);
    ok(&out);
    // ミニ絵は焼かずに、根の width・height だけを表に出る大きさ (200x80) に戻して写す。image の節の src を渡すと、その節を焼く
    assert_eq!(
        read(&t.out.join("mini-flow.svg")),
        read(&assets().join("mini-flow.svg")).replacen(
            "width=\"800\" height=\"320\"",
            "width=\"200\" height=\"80\"",
            1
        )
    );
    if !recording() {
        assert_eq!(
            read(&t.out.join("act.svg")),
            read(&goldens().join("act.svg"))
        );
    }
    let so = stdout(&out);
    for want in [
        format!(
            "fig/mini-flow.svg: {} に写した (ミニ絵。marks は無いので焼かない)\n  caption: 2026/11/23 22:40 の panel のミニ絵: 見出しの項目 (流れ) — 流れの説明 (小窓に出る 1 行)\n",
            t.out.join("mini-flow.svg").display()
        ),
        format!(
            "fig/act.svg: {} に書いた (flow 2・pulse 2 を焼いた)\n",
            t.out.join("act.svg").display()
        ),
    ] {
        assert!(so.contains(&want), "{want}\n---\n{so}");
    }
    // 載っていない図のパスは断る
    let out = t.bake(&["fig/mini-nope.svg"], &t.out, &[]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("ミニ絵の行"), "{}", stderr(&out));
}

#[test]
fn sections_that_cannot_be_baked_fail_and_the_rest_are_written() {
    let t = T::new("partial");
    let out = t.bake(&["now", "act", "nope"], &t.out, &[]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    let se = stderr(&out);
    assert!(
        se.contains("pjp hub bake: now: image の節ではありません (type \"markdown\")"),
        "{se}"
    );
    assert!(
        se.contains("pjp hub bake: nope: panel.json の sections に、この id の節がありません"),
        "{se}"
    );
    assert!(t.out.join("act.svg").is_file());
    assert!(stdout(&out).contains("act: "));
}

#[test]
fn out_dir_must_be_outside_the_panel_folder() {
    let t = T::new("panel-dir");
    // panel.json のフォルダ・正本の図のフォルダ (同じ名前の写しで上書きしうる)・まだ無い下のフォルダも断る
    let dir = t.panel.parent().unwrap().to_path_buf();
    for out_dir in [
        dir.clone(),
        t.media.clone(),
        dir.join("herdr-app").join("new"),
    ] {
        let out = t.bake(&["act"], &out_dir, &[]);
        assert_eq!(out.status.code(), Some(2), "{}", stdout(&out));
        assert!(
            stderr(&out).contains("は panel.json のフォルダかその中です"),
            "{}",
            stderr(&out)
        );
    }
    assert!(!dir.join("act.svg").exists());
    assert_eq!(
        read(&t.media.join("act.svg")),
        read(&assets().join("act.svg"))
    );
}

#[test]
fn old_form_srcs_are_read_from_the_herdr_app_home() {
    let t = T::old("old-form");
    let out = t.bake(&["act", "TKT-n/mini-flow.svg"], &t.out, &[]);
    ok(&out);
    assert!(t.out.join("act.svg").is_file());
    assert!(t.out.join("mini-flow.svg").is_file());
    if !recording() {
        assert_eq!(
            read(&t.out.join("act.svg")),
            read(&goldens().join("act.svg"))
        );
    }
}

#[test]
fn out_dir_must_be_outside_the_herdr_app_home() {
    let t = T::old("media-dir");
    // 図のフォルダ (同じ名前は panel の図そのもの)・mod のフォルダ (書くと mod が読み直す)・まだ無い下のフォルダも断る
    let home = t.sb.home.join(".config").join("herdr-app");
    for dir in [
        t.media.clone(),
        rel_path(&home, "mods/pjp-hub-panel"),
        rel_path(&home, "pjp-hub-panel-media/TKT-other/new"),
    ] {
        let out = t.bake(&["act"], &dir, &[]);
        assert_eq!(out.status.code(), Some(2), "{}", stdout(&out));
        assert!(
            stderr(&out).contains("は herdr-app の home"),
            "{}",
            stderr(&out)
        );
        assert!(!dir.join("act.svg").exists() || dir == t.media);
    }
    assert_eq!(
        read(&t.media.join("act.svg")),
        read(&assets().join("act.svg"))
    );
}

#[test]
fn a_baked_copy_is_not_baked_again() {
    let t = T::new("twice");
    ok(&t.bake(&["act"], &t.out, &[]));
    let baked = read(&t.out.join("act.svg"));
    t.sb.write(&t.media.join("act.svg"), &baked);
    let other = rel_path(&t.sb.root, "scratch/ticket-fig-2");
    let out = t.bake(&["act"], &other, &[]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(
        stderr(&out).contains("もう焼いてある SVG です"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn a_missing_figure_is_reported() {
    let t = T::new("missing");
    std::fs::remove_file(t.media.join("route.svg")).unwrap();
    let out = t.bake(&["route"], &t.out, &[]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("route: 図 "), "{}", stderr(&out));
    assert!(stderr(&out).contains("を読めません"), "{}", stderr(&out));
}

#[test]
fn herdr_app_home_comes_from_the_option_then_the_env() {
    let t = T::old("home");
    // 偽のホームの既定 (~/.config/herdr-app) から図を外し、別の home にだけ置く
    let other = t.sb.root.join("app-home");
    let media = rel_path(&other, "pjp-hub-panel-media/TKT-n");
    t.sb.write(&media.join("act.svg"), read(&assets().join("act.svg")));
    std::fs::remove_file(t.media.join("act.svg")).unwrap();

    let home = other.to_string_lossy().into_owned();
    ok(&t.bake(&["act"], &t.out, &["--home", home.as_str()]));

    let panel = t.panel.to_string_lossy().into_owned();
    let out_dir = t.sb.root.join("scratch").join("ticket-fig-env");
    let out_s = out_dir.to_string_lossy().into_owned();
    let mut c =
        t.sb.hub(&["bake", panel.as_str(), "act", "--out", out_s.as_str()]);
    c.env("PJP_NOW", NOW).env("HERDR_APP_HOME", &other);
    ok(&c.output().unwrap());
    assert!(out_dir.join("act.svg").is_file());
}

#[test]
fn coarse_figures_and_small_texts_are_flagged() {
    let t = T::new("coarse");
    // 前の決まりの大きさ (根が表に出る大きさのまま) で、字を詰めたミニ絵
    t.sb.write(
        &t.media.join("mini-flow.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"80\" viewBox=\"0 0 200 80\"><rect width=\"200\" height=\"80\"/><text font-size=\"4\">詰めた字</text></svg>",
    );
    let out = t.bake(&["fig/mini-flow.svg"], &t.out, &[]);
    ok(&out);
    let so = stdout(&out);
    for want in [
        "  !! SVG の大きさ 200x80 はミニ絵の大きさ 200x80 の 1 倍で、panel で粗く出る (width・height を 800x320、viewBox を 0 0 200 80 にし、名前を替えて載せ直す。panel-figures.md の「細かさ」)\n",
        "  !! 字が小さい: 「詰めた字」は font-size 4 (10 px 以上にする。panel-figures.md の「大きさと字」)\n",
    ] {
        assert!(so.contains(want), "{want}\n---\n{so}");
    }
}

/// `<svg …>` の根の tag の属性 `name` の値。
fn root_attr<'a>(svg: &'a str, name: &str, file: &str) -> &'a str {
    let start = svg
        .find("<svg")
        .unwrap_or_else(|| panic!("{file}: <svg が無い"));
    let tag = &svg[start..start + svg[start..].find('>').unwrap()];
    let key = format!(" {name}=\"");
    let i = tag
        .find(&key)
        .unwrap_or_else(|| panic!("{file}: 根に {name} が無い"))
        + key.len();
    &tag[i..i + tag[i..].find('"').unwrap()]
}

#[test]
fn templates_are_drawn_at_the_fineness_of_the_figures_doc() {
    let fine = pjp_hc_hub::bake::FINENESS;
    for f in FIGURES.iter().chain(&MINIS) {
        let svg = read(&assets().join(f));
        let view: Vec<f64> = root_attr(&svg, "viewBox", f)
            .split_whitespace()
            .map(|v| v.parse().unwrap())
            .collect();
        assert_eq!(view.len(), 4, "{f}: viewBox は 0 0 <幅> <高さ>");
        assert_eq!(
            (view[0], view[1]),
            (0.0, 0.0),
            "{f}: viewBox は 0 0 <幅> <高さ>"
        );
        let size: (f64, f64) = (
            root_attr(&svg, "width", f).parse().unwrap(),
            root_attr(&svg, "height", f).parse().unwrap(),
        );
        assert_eq!(
            size,
            (view[2] * fine, view[3] * fine),
            "{f}: 根の width・height は viewBox の {fine} 倍 (panel-figures.md の「細かさ」)"
        );
    }
    let doc = read(&assets().join("../../references/panel-figures.md"));
    let want = format!("**{fine} 倍**");
    assert!(
        doc.contains(&want),
        "panel-figures.md の「細かさ」の倍率が bake.rs の FINENESS ({want}) と違う"
    );
}
