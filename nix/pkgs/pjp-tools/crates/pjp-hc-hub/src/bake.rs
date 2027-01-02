//! `pjp hub bake`: panel (herdr-app の mod `pjp-hub-panel`) に載せた図 (panel.json の image の節) の marks を、SVG の中の
//! CSS の動き (`@keyframes`) に焼き込んだ写しを作る。ハブの会話が、panel に載せた図を panel の外 (足し分があれば会話のチケット
//! (Notion) など) にも上げる・見せるときに使う。panel の SVG には動きが無く (marks は panel.json の節にあり、mod が図の上に重ねて
//! 描く)、SVG をそのまま上げると図から動きが落ちる。
//!
//! 写しは `--out` のディレクトリに、panel の図と同じ名前で書く。panel に載せた SVG は書き換えず、写しは panel に載せない
//! (panel の image は SVG の中の動きを描かない)。標準出力には、節ごとに書いた写しのパス・焼いた marks の数・チケットの図の
//! キャプション (載せた日時の入った 1 行) を出す。ミニ絵 (markdown の節と Q&A の答えの絵の行 `![説明](<パス>)`) は marks を
//! 持たないので、図のパスを渡すと焼かずに写し、付けた項目の見出しと説明からキャプションを作る。
//!
//! panel の図は、根の width・height を表に出る大きさ (image の節の width・height・ミニ絵の 200×80) の [`FINENESS`] 倍にし、
//! viewBox を表に出る大きさにして描く (`references/panel-figures.md` の「細かさ」)。写しは根の width・height を
//! 表に出る大きさに戻して書く (panel の外では今までどおりの大きさで出る)。写すときに、粗い図 (根がその倍率より小さい)・縦横の比の違い・
//! 表に出る図で 10 px より小さい字・形の多すぎるミニ絵・図の箱と線からずれた marks を `!!` の行で知らせる (描いた往復で気づくため)。
//!
//! marks の形と既定値は mod (dotfiles の `win/herdr-app/mods/pjp-hub-panel/main.js` の `mark()`) に合わせる:
//! - flow: x1,y1 → x2,y2 の向きに speed px/s (既定 40) で流れる点。点は半径 4 で、間は 2π·292/45 px (mod の ring.svg の、
//!   半径 292 の円に並べた 45 個の点)。線の外接矩形 (線と直角の向きにだけ 5 px 広げる) で切り抜き、点は mod と同じく線の端で
//!   切れる。mod の点は半径 292 の弧を走るが、写しでは線の上をまっすぐ走る (長い線でも欠けない)
//! - pulse: x,y,w,h の矩形の内側の 2 px の枠 (角の丸みは radius。既定 8)。opacity が 0.15 と 1 の間を period ms (既定 1600)
//!   で 1 往復する
//! - dot: x1,y1 と x2,y2 を行き来する点 (直径 size。既定 9)。period ms (既定 2200) で 1 往復する
//! - pulse・dot の period は、mod と同じく 100 ms より短ければ 100、86400000 ms (24 時間) より長ければ 86400000 にし、`!!` の行で知らせる
//!   (herdr-app の `loop()` はこの外の period で投げ、panel の描き直し全体が落ちる。秒のつもりで書いた `1.6` に気づくため)
//! - label: x,y を字の左上にした字 (size は既定 12 で、9 より小さくしない)。焼いた時点の字を SVG の text にする (動かない)
//!
//! mod の `loop` (pulse・dot) の period は 1 往復 (herdr-app の `gpui-kit.d.ts` の `LoopPolicy` の period: Milliseconds for there and
//! back)。動きを減らす設定
//! (`prefers-reduced-motion: reduce`) では動きを止め、点と枠を素の位置 (flow は線のまん中に点が 1 つ来る並び・pulse は濃い
//! 枠・dot は x1,y1) に出す。動きを描かない道具 (resvg など) も素の位置を描く。SMIL でなく CSS で焼くのは、pjp-diagram-motion の README の動く SVG (`references/readme-svg.md`) と同じわけ
//! (動きを減らす設定で止められる・時刻を止めてコマを撮れる)。Notion に上げた写しが img で動くことは、Chrome で確かめた。

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use pjp_core::exit;
use pjp_core::time::JstDateTime;
use pjp_core::{Error, Result};
use pjp_panel_schema::figures;
use serde_json::{Map, Value};

/// panel の図の置き場所 (herdr-app の home の下。mod の `MEDIA`)。前の形の図 (src が `<会話の名前>/x.svg`) はここから読む。
pub const MEDIA: &str = pjp_core::herdr::PANEL_MEDIA;
/// 焼いた marks を入れる g の id。これがある SVG は焼いた写しなので、もう焼かない。
pub const GROUP_ID: &str = "pjp-marks";
/// flow の点の半径 (mod の ring.svg の点の r)。
const DOT_RADIUS: f64 = 4.0;
/// flow の切り抜きを、線と直角の向きに広げる幅 (mod の `pad` = 点の半径 + 1)。
const CLIP_PAD: f64 = 5.0;
/// mod の ring.svg の、点を並べた円の半径と点の数。
const RING_RADIUS: f64 = 292.0;
const RING_DOTS: f64 = 45.0;
/// panel の図の細かさ: SVG の根の width・height を、表に出る大きさ (image の節の width・height・ミニ絵の [`MINI_SIZE`]) の何倍に
/// するか (わけは `references/panel-figures.md` の「細かさ」)。これより粗い図に `!!` を出す。
pub const FINENESS: f64 = 4.0;
/// ミニ絵の表に出る大きさ (mod の `MINI`。panel の文字の倍率はこの上に掛かる)。
pub const MINI_SIZE: (f64, f64) = (200.0, 80.0);
/// 字の大きさの下限 (表に出る図の px。`references/panel-figures.md` の「大きさと字」)。
const MIN_FONT: f64 = 10.0;
/// ミニ絵の形の上限 (`references/panel-figures.md` の「ミニ絵」): 箱 (地の rect を除く rect) と字の行 (text) の数。
const MINI_MAX_BOXES: usize = 3;
const MINI_MAX_TEXTS: usize = 6;
/// label の字体 (panel の図の雛形と同じ。`references/panel-figures.md` の「大きさと字」)。
const LABEL_FONT: &str = "'Yu Gothic UI', 'Meiryo UI', Meiryo, 'Segoe UI', sans-serif";
/// theme の名前で書かれた color を置き換える色 (`references/panel-figures.md` の「色」の暗い theme の色)。
const THEME: &[(&str, &str)] = &[
    ("accent", "#61afef"),
    ("ok", "#98c379"),
    ("warn", "#e5c07b"),
    ("blocked", "#e06c75"),
    ("fg", "#d7dae0"),
    ("muted", "#9aa2ae"),
    ("dim", "#7f8794"),
    ("border", "#5c6370"),
];

/// `pjp hub bake` の引数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// panel.json のパス。
    pub panel: PathBuf,
    /// 写すもの (1 つ以上): 焼く image の節の id (panel.json の sections の id) か、`.svg` で終わる図のパス (image の節の src。
    /// ミニ絵の行の図のパスなら、焼かずに写す)。
    pub ids: Vec<String>,
    /// 写しを書くディレクトリ (scratchpad の、panel のフォルダの外)。
    pub out: PathBuf,
    /// herdr-app の home。省くと [`herdr_app_home`]。
    pub home: Option<PathBuf>,
}

/// herdr-app の home: `HERDR_APP_HOME` → `<XDG_CONFIG_HOME>/herdr-app` → `~/.config/herdr-app` (`references/panel.md` の
/// 「欄」と同じ順。[`pjp_core::herdr::app_home`])。
pub fn herdr_app_home() -> Result<PathBuf> {
    pjp_core::herdr::app_home()
}

/// 焼いた結果。
#[derive(Debug, Clone, PartialEq)]
pub struct Baked {
    /// 書く SVG の中身。根の width・height は表に出る大きさ (節の width・height) にする。焼く mark が 1 つも無ければ、
    /// ほかは元の中身のまま。
    pub svg: String,
    /// 節の marks の数 (焼けなかったものも)。
    pub tried: usize,
    /// 焼いた mark の種類ごとの数 (出てきた順)。
    pub counts: Vec<(&'static str, usize)>,
    /// 直すべき合図 (焼けなかった mark・theme の名前で書いた色・節と SVG の縦横の比の違い・粗い図・小さい字)。報告の `!!` の行。
    /// panel の図でもずれている・読みにくい。
    pub warnings: Vec<String>,
    /// 知らせ (label を焼いた時点の字)。報告の `note:` の行。直すものは無い。
    pub notes: Vec<String>,
}

impl Baked {
    /// 標準出力に出す、焼いたものの 1 句。
    pub fn summary(&self) -> String {
        if self.counts.is_empty() {
            return if self.tried == 0 {
                "marks なし。焼かずに写した".to_owned()
            } else {
                "marks を 1 つも焼けなかった (!! の行)。焼かずに写した".to_owned()
            };
        }
        let parts: Vec<String> = self
            .counts
            .iter()
            .map(|(k, n)| format!("{k} {n}"))
            .collect();
        format!("{} を焼いた", parts.join("・"))
    }
}

/// `pjp hub bake` を打つ。節ごとに写しを書いて報告を出し、焼けなかった節があれば終了コード 1。
pub fn run(opts: &Options) -> Result<u8> {
    let panel_text = read_text(&opts.panel)?;
    let panel: Value = serde_json::from_str(&panel_text).map_err(|e| {
        Error::failure(format!(
            "{} を JSON として読めません: {e}",
            opts.panel.display()
        ))
    })?;
    let sections = panel
        .get("sections")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            Error::failure(format!(
                "{} に sections の配列がありません",
                opts.panel.display()
            ))
        })?;
    let home = match &opts.home {
        Some(h) => h.clone(),
        None => herdr_app_home()?,
    };
    let out_dir = std::path::absolute(&opts.out)
        .map_err(|e| Error::io(format!("{} を絶対パスにできません", opts.out.display()), &e))?;
    check_out_dir(&out_dir, &opts.panel, &home)?;
    let now = pjp_core::time::now()?.to_jst();

    let mut failed = false;
    let mut names = HashSet::new();
    let panel_dir = std::path::absolute(&opts.panel)
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let to = Target {
        panel_dir: &panel_dir,
        home: &home,
        out_dir: &out_dir,
        now: &now,
    };
    for id in &opts.ids {
        match bake_target(id, sections, &to, &mut names) {
            Ok(report) => print!("{report}"),
            Err(message) => {
                eprintln!("pjp hub bake: {id}: {message}");
                failed = true;
            }
        }
    }
    Ok(if failed { exit::FAILURE } else { exit::OK })
}

/// 写しの読み書きの場所と、キャプションの日時。
struct Target<'a> {
    /// panel.json のフォルダ (図の src を、まずここから読む)。
    panel_dir: &'a Path,
    home: &'a Path,
    out_dir: &'a Path,
    now: &'a JstDateTime,
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path)
        .map_err(|e| Error::io(format!("{} を読めません", path.display()), &e))?;
    Ok(pjp_core::text::decode_text(&bytes))
}

/// 写しを書かない所: panel.json のフォルダとその中 (前の形の panel はそのフォルダを見張り、何か変わると読み直す。正本の図の `fig/` は
/// 同じ名前の写しで上書きしうる。写しの `herdr-app/` は mod が見張る) と、herdr-app の home の中 (図のフォルダの同じ名前は panel の図
/// そのもの。mod のフォルダは書き換えると mod ごと読み直す)。
fn check_out_dir(out_dir: &Path, panel: &Path, home: &Path) -> Result<()> {
    let out = resolved(out_dir);
    let panel_dir = std::path::absolute(panel)
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    if let Some(dir) = panel_dir
        && inside(&out, &resolved(&dir))
    {
        return Err(Error::config(format!(
            "--out の {} は panel.json のフォルダかその中です (panel が読み直す・正本の図を上書きしうる)。scratchpad の別のフォルダ (例 <scratchpad>\\ticket-fig) を渡す",
            out_dir.display()
        )));
    }
    if inside(&out, &resolved(home)) {
        return Err(Error::config(format!(
            "--out の {} は herdr-app の home ({}) の中です (panel の図を上書きしうる・mod が読み直す)。scratchpad のフォルダ (例 <scratchpad>\\ticket-fig) を渡す",
            out_dir.display(),
            home.display()
        )));
    }
    Ok(())
}

/// symlink を解いたパス。無いパスは、あるところまで解いて残りを足す (まだ無い --out も、解いた home と比べられるように)。
fn resolved(path: &Path) -> PathBuf {
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    let mut cur = abs.as_path();
    loop {
        if let Ok(real) = pjp_core::paths::real_path(cur) {
            return rest.iter().rev().fold(real, |p, c| p.join(c));
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                cur = parent;
            }
            _ => return abs,
        }
    }
}

/// `child` が `parent` と同じか、その下か (このマシンの決まりで比べる。Windows は大文字小文字と `\`・`/` を見ない)。
fn inside(child: &Path, parent: &Path) -> bool {
    let windows = cfg!(windows);
    let c = pjp_core::paths::normalize_for_compare(&child.to_string_lossy(), windows);
    let p = pjp_core::paths::normalize_for_compare(&parent.to_string_lossy(), windows);
    !p.is_empty() && (c == p || c.starts_with(&format!("{p}/")))
}

/// 引数 1 つを写しにし、報告の文を返す。写せなければ、そのわけ。引数は image の節の id か、`.svg` で終わる図のパス
/// (image の節の src なら、その節を焼く。ほかは markdown の節・Q&A の答えのミニ絵の行 `![説明](<パス>)` の図を、焼かずに写す)。
fn bake_target(
    arg: &str,
    sections: &[Value],
    to: &Target<'_>,
    names: &mut HashSet<String>,
) -> std::result::Result<String, String> {
    let image = |s: &&Value| s.get("type").and_then(Value::as_str) == Some("image");
    if arg.ends_with(".svg") {
        let by_src = sections
            .iter()
            .filter(image)
            .find(|s| s.get("src").and_then(Value::as_str).map(str::trim) == Some(arg));
        if let Some(section) = by_src {
            return bake_image(arg, section, to, names);
        }
        let (heading, alt) = find_mini(sections, arg).ok_or(
            "panel.json に、この図の image の節 (src) もミニ絵の行 (![説明](<パス>)) もありません",
        )?;
        let source = figure_path(to.panel_dir, to.home, arg)?;
        let svg = read_figure(&source)?;
        let (copy, warnings) = copy_mini(&svg)?;
        let out = write_copy(arg, &source, &copy, to.out_dir, names)?;
        let mut report = String::new();
        let _ = writeln!(
            report,
            "{arg}: {} に写した (ミニ絵。marks は無いので焼かない)",
            out.display()
        );
        let _ = writeln!(
            report,
            "  caption: {}",
            mini_caption(heading.as_deref(), &alt, to.now)
        );
        for w in &warnings {
            let _ = writeln!(report, "  !! {w}");
        }
        return Ok(report);
    }
    let section = sections
        .iter()
        .find(|s| s.get("id").and_then(Value::as_str) == Some(arg))
        .ok_or("panel.json の sections に、この id の節がありません")?;
    if !image(&section) {
        let kind = section.get("type").and_then(Value::as_str).unwrap_or("");
        return Err(format!(
            "image の節ではありません (type {kind:?})。ミニ絵は、絵の行の図のパス (fig/mini-<名前>.svg) を渡す"
        ));
    }
    bake_image(arg, section, to, names)
}

/// image の節の図を焼いて写しを書き、報告の文を返す。
fn bake_image(
    label: &str,
    section: &Value,
    to: &Target<'_>,
    names: &mut HashSet<String>,
) -> std::result::Result<String, String> {
    let src = section
        .get("src")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let source = figure_path(to.panel_dir, to.home, src)?;
    let svg = read_figure(&source)?;
    let baked = bake(&svg, section)?;
    let out = write_copy(src, &source, &baked.svg, to.out_dir, names)?;
    let mut report = String::new();
    let _ = writeln!(
        report,
        "{label}: {} に書いた ({})",
        out.display(),
        baked.summary()
    );
    let _ = writeln!(report, "  caption: {}", caption(section, src, to.now));
    for n in &baked.notes {
        let _ = writeln!(report, "  note: {n}");
    }
    for w in &baked.warnings {
        let _ = writeln!(report, "  !! {w}");
    }
    Ok(report)
}

fn read_figure(source: &Path) -> std::result::Result<String, String> {
    let bytes =
        std::fs::read(source).map_err(|e| format!("図 {} を読めません: {e}", source.display()))?;
    Ok(pjp_core::text::decode_text(&bytes))
}

/// 写しを `out_dir` に、図と同じ名前で書く。書いたパスを返す。panel の図そのものと、1 回の中で同じ名前の 2 つめは書かない。
fn write_copy(
    src: &str,
    source: &Path,
    text: &str,
    out_dir: &Path,
    names: &mut HashSet<String>,
) -> std::result::Result<PathBuf, String> {
    let name = file_name(src).ok_or_else(|| format!("src {src:?} にファイルの名前がありません"))?;
    if !names.insert(name.clone()) {
        return Err(format!(
            "同じ名前の図 {name} を 1 回で 2 つ書けません (打ち分ける)"
        ));
    }
    let out = out_dir.join(&name);
    if let (Ok(a), Ok(b)) = (
        pjp_core::paths::real_path(&out),
        pjp_core::paths::real_path(source),
    ) && pjp_core::paths::same_path_here(&a, &b)
    {
        return Err(format!(
            "写しの {} が panel の図そのものです (上書きしない)。--out に scratchpad のフォルダを渡す",
            out.display()
        ));
    }
    pjp_core::text::write_atomic(&out, text).map_err(|e| e.to_string())?;
    Ok(out)
}

fn collect_memo_details<'a>(items: &'a [Value], out: &mut Vec<&'a str>) {
    for it in items {
        out.extend(it.get("detail").and_then(Value::as_str));
        if let Some(children) = it.get("children").and_then(Value::as_array) {
            collect_memo_details(children, out);
        }
    }
}

/// markdown の節の text・Q&A の答え (items の a)・メモの詳細 (items および children の detail) から、図が `path` のミニ絵の行を探し、
/// (付けた項目の見出しの字, 説明) を返す。
/// 見出しは、その行より上で一番近い、字下げの無い太字の見出しの項目 (`- **見出し**`。字下げした詳細の太字は見出しにしない)。
/// 無ければ None。絵の行とコードの囲みの見分け方は mod (`MINI_LINE`・`FENCE`) と同じ。
pub fn find_mini(sections: &[Value], path: &str) -> Option<(Option<String>, String)> {
    let mut texts: Vec<&str> = Vec::new();
    for s in sections {
        match s.get("type").and_then(Value::as_str) {
            Some("markdown") => texts.extend(s.get("text").and_then(Value::as_str)),
            Some("qa") => {
                for it in s
                    .get("items")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    texts.extend(it.get("a").and_then(Value::as_str));
                }
            }
            Some("memo") => {
                if let Some(items) = s.get("items").and_then(Value::as_array) {
                    collect_memo_details(items, &mut texts);
                }
            }
            _ => {}
        }
    }
    for text in texts {
        let mut heading: Option<String> = None;
        let mut fence: Option<(char, usize)> = None;
        for line in text.lines() {
            let f = figures::fence_marker(line);
            if let Some((ch, len)) = fence {
                // 閉じるのは、同じ字で同じ長さ以上の囲み
                if f.is_some_and(|(c, n)| c == ch && n >= len) {
                    fence = None;
                }
                continue;
            }
            if f.is_some() {
                fence = f;
                continue;
            }
            if let Some(h) = heading_item(line) {
                heading = Some(h);
                continue;
            }
            if let Some((alt, p)) = figures::mini_line(line)
                && p == path
            {
                return Some((heading, alt.to_owned()));
            }
        }
    }
    None
}

/// コードの囲みの行 (前の空白 3 つまでの、3 つ以上の ``` か ~~~。mod の `FENCE`) の (字, 長さ)。
/// 字下げの無い、太字の見出しの項目 (`- **見出し**`。記号は `-`・`*`・`+`) の見出しの字 (`**` を除く)。
fn heading_item(line: &str) -> Option<String> {
    let rest = line.strip_prefix(['-', '*', '+'])?.strip_prefix(' ')?;
    let (h, _) = rest
        .trim_start_matches(' ')
        .strip_prefix("**")?
        .split_once("**")?;
    let h = h.trim();
    (!h.is_empty()).then(|| h.to_owned())
}

/// ミニ絵のキャプション: `<YYYY/MM/DD hh:mm> の panel のミニ絵: <付けた項目の見出し> — <説明>` (見出しが無ければ説明だけ)。
pub fn mini_caption(heading: Option<&str>, alt: &str, now: &JstDateTime) -> String {
    let alt = alt.trim();
    let body = match heading.map(str::trim).filter(|h| !h.is_empty()) {
        Some(h) if !alt.is_empty() => format!("{h} — {alt}"),
        Some(h) => h.to_owned(),
        None => alt.to_owned(),
    };
    format!("{} の panel のミニ絵: {}", stamp(now), quote_safe(&body))
}

/// キャプションの頭の日時 (`YYYY/MM/DD hh:mm`。日本時間)。
fn stamp(now: &JstDateTime) -> String {
    format!(
        "{:04}/{:02}/{:02} {:02}:{:02}",
        now.year, now.month, now.day, now.hour, now.minute
    )
}

/// 節の src (とミニ絵のパス) を図のパスにする。正本の形 (panel.json のフォルダからの相対パス。`fig/x.svg`) のファイルが panel.json の
/// フォルダにあればそれ、無ければ前の形 (mod の `imagePath` と同じく `pjp-hub-panel-media/` からの相対パス。`mods/` で始まれば home から)。
/// 絶対パス・`..`・URL は断る。
pub fn figure_path(
    panel_dir: &Path,
    home: &Path,
    src: &str,
) -> std::result::Result<PathBuf, String> {
    if src.is_empty() {
        return Err("src が空です".to_owned());
    }
    let parts: Vec<&str> = src.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    let absolute = src.starts_with(['/', '\\']) || src.as_bytes().get(1) == Some(&b':');
    if absolute || src.contains("://") || parts.contains(&"..") {
        return Err(format!(
            "src {src:?} は panel.json のフォルダからの相対パス (fig/<名前>.svg) にする (絶対パス・..・URL は決まりの外)"
        ));
    }
    let local = parts.iter().fold(panel_dir.to_path_buf(), |p, c| p.join(c));
    if !panel_dir.as_os_str().is_empty() && local.is_file() {
        return Ok(local);
    }
    Ok(media_path(home, &parts, src.starts_with("mods/")))
}

/// 前の形の図のパス (mod の `imagePath` と同じ: `pjp-hub-panel-media/` から。`mods/` で始まれば home から)。
fn media_path(home: &Path, parts: &[&str], mods: bool) -> PathBuf {
    let base = if mods {
        home.to_path_buf()
    } else {
        home.join(MEDIA)
    };
    parts.iter().fold(base, |p, c| p.join(c))
}

fn file_name(src: &str) -> Option<String> {
    src.rsplit(['/', '\\'])
        .next()
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
}

/// チケットの図のキャプション: `<YYYY/MM/DD hh:mm> の panel の図: <title> — <caption>` (日時は日本時間。題が無ければ図の名前)。
/// `--caption` に渡すとき、PowerShell の一重引用符と sh の引用符 (`'…'`・`"…"`) の中にそのまま書けるよう、引用符・`` ` ``・`$`・`\` を
/// 置き換える ([`quote_safe`])。
pub fn caption(section: &Value, src: &str, now: &JstDateTime) -> String {
    let text = |k: &str| {
        section
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned()
    };
    let title = text("title");
    let note = text("caption");
    let name = if title.is_empty() {
        let n = file_name(src).unwrap_or_default();
        n.strip_suffix(".svg").map(str::to_owned).unwrap_or(n)
    } else {
        title
    };
    let body = if note.is_empty() {
        name
    } else {
        format!("{name} — {note}")
    };
    format!("{} の panel の図: {}", stamp(now), quote_safe(&body))
}

/// 引用符の中に書けない字を置き換える: 一重引用符 (`'` と、PowerShell が一重引用符として読む `‘` `’` `‚` `‛`) → `＇`、
/// 二重引用符 (`"` と、PowerShell が二重引用符として読む `“` `”` `„`) → `＂`、`$` → `＄`、`\` → `＼`、`` ` `` は外す (Notion の
/// inline code は諦める)、改行とタブは空白にする。PowerShell 7.6 で、`'x’y'` と `"x”y"` が文字列の終わりを見失って読めず、
/// `＇`・`＂` は字のまま通ると確かめた。
pub fn quote_safe(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' => out.push('＇'),
            '"' | '\u{201c}' | '\u{201d}' | '\u{201e}' => out.push('＂'),
            '$' => out.push('＄'),
            '\\' => out.push('＼'),
            '`' => {}
            '\n' | '\r' | '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// SVG の中身と panel.json の image の節から、marks を焼いた SVG を作る (ファイルには触らない)。
pub fn bake(svg: &str, section: &Value) -> std::result::Result<Baked, String> {
    if svg.contains(&format!("id=\"{GROUP_ID}\"")) {
        return Err(format!(
            "もう焼いてある SVG です (g#{GROUP_ID} がある)。panel に載せた SVG を渡す"
        ));
    }
    let root = svg_root(svg).ok_or("SVG の <svg> の始まりがありません")?;
    let width = size_or(section.get("width"), 520.0);
    let height = size_or(section.get("height"), 300.0);
    let mut warnings = Vec::new();
    let mut notes = Vec::new();
    let fit = fit(&root, width, height, "節", &mut warnings);
    warnings.extend(small_texts(svg, fit.unit));
    // 写しの根は表に出る大きさにする (panel の外では今までどおりの大きさで出る。SVG なので粗くならない)
    let svg = &match fit.resize {
        Some(size) => resized(svg, &root, size),
        None => svg.to_owned(),
    };
    let close = svg
        .rfind("</svg")
        .filter(|&i| svg[i + "</svg".len()..].trim_start().starts_with('>'))
        .ok_or("SVG の </svg> がありません")?;
    let transform = fit.transform;
    let marks: &[Value] = match section.get("marks") {
        None | Some(Value::Null) => &[],
        Some(Value::Array(a)) => a,
        Some(_) => {
            warnings.push("marks が配列ではないので焼かない".to_owned());
            &[]
        }
    };

    if let Some(origin) = fit.origin {
        let (wrong, unsure) = misplaced(svg, marks, origin, fit.unit);
        warnings.extend(wrong);
        notes.extend(unsure);
    }

    let mut parts = Parts::default();
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    for (i, m) in marks.iter().enumerate() {
        match mark(i, m, &mut parts) {
            Ok((kind, warns, infos)) => {
                match counts.iter_mut().find(|(k, _)| *k == kind) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((kind, 1)),
                }
                warnings.extend(
                    warns
                        .into_iter()
                        .map(|w| format!("marks[{i}] ({kind}): {w}")),
                );
                notes.extend(infos.into_iter().map(|n| format!("marks[{i}]: {n}")));
            }
            Err(why) => warnings.push(format!("marks[{i}]: {why}")),
        }
    }
    if counts.is_empty() {
        return Ok(Baked {
            svg: svg.to_owned(),
            tried: marks.len(),
            counts,
            warnings,
            notes,
        });
    }

    let head = &svg[..close];
    let mut text = String::with_capacity(svg.len() + parts.len() + 512);
    text.push_str(head);
    if !head.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&parts.assemble(transform.as_deref()));
    text.push_str(&svg[close..]);
    Ok(Baked {
        svg: text,
        tried: marks.len(),
        counts,
        warnings,
        notes,
    })
}

/// 焼いた marks の部品 (CSS・切り抜き・図形)。
#[derive(Default)]
struct Parts {
    style: Vec<String>,
    defs: Vec<String>,
    body: Vec<String>,
}

impl Parts {
    fn len(&self) -> usize {
        [&self.style, &self.defs, &self.body]
            .iter()
            .flat_map(|v| v.iter())
            .map(String::len)
            .sum()
    }

    /// `</svg>` の前に入れる g。
    fn assemble(&self, transform: Option<&str>) -> String {
        let mut s = String::new();
        let attr = transform.map_or(String::new(), |t| format!(" transform=\"{t}\""));
        let _ = writeln!(s, "  <g id=\"{GROUP_ID}\"{attr}>");
        let _ = writeln!(
            s,
            "    <!-- pjp hub bake: panel.json の節の marks を CSS の動きに焼いた写し (panel の外に出す写し。panel には載せない) -->"
        );
        if !self.style.is_empty() {
            s.push_str("    <style>\n");
            for line in &self.style {
                let _ = writeln!(s, "      {line}");
            }
            s.push_str(
                "      @media (prefers-reduced-motion: reduce) { .pjp-mk { animation: none !important } }\n",
            );
            s.push_str("    </style>\n");
        }
        if !self.defs.is_empty() {
            s.push_str("    <defs>\n");
            for line in &self.defs {
                let _ = writeln!(s, "      {line}");
            }
            s.push_str("    </defs>\n");
        }
        for line in &self.body {
            let _ = writeln!(s, "    {line}");
        }
        s.push_str("  </g>\n");
        s
    }
}

/// 1 つの mark を焼いたもの: 種類・直すべき合図 (`!!`)・知らせ (`note:`)。
type Marked = (&'static str, Vec<String>, Vec<String>);

/// 1 つの mark を焼く。焼かないなら、そのわけ。
///
/// 見た目の値 (塗り・線・字体) は、属性でなく要素の `style` に書く。元の SVG の `<style>` の要素の規則 (`line { stroke-width: 2 }`
/// など) は属性より強く、属性で書くと焼いた marks の見た目を上書きする (要素の style は規則より強い)。動き (`animation`) は
/// `<style>` の class の規則に書き、keyframes の値は要素の style より強い (動きを減らす設定では style の素の値に戻る)。
fn mark(i: usize, m: &Value, parts: &mut Parts) -> std::result::Result<Marked, String> {
    let o = m.as_object().ok_or("オブジェクトではないので焼かない")?;
    let kind = o.get("kind").and_then(Value::as_str).unwrap_or("");
    let class = format!("pjp-mk-{i}");
    let mut warns = Vec::new();
    let mut notes = Vec::new();
    match kind {
        "flow" => {
            let [x1, y1, x2, y2] = coords(o, ["x1", "y1", "x2", "y2"])?;
            let len = (x2 - x1).hypot(y2 - y1);
            if len < 1e-9 {
                return Err("長さ 0 の flow は焼かない".to_owned());
            }
            let speed = positive(o, "speed", 40.0, &mut warns);
            let color = color_of(o, MARK_COLOR, &mut warns);
            let gap = 2.0 * std::f64::consts::PI * RING_RADIUS / RING_DOTS;
            // 素の位置 (動きを減らす設定・静止画にする道具) で、点の 1 つが線のまん中に来る位相。点は dashoffset を d とした
            // とき、線の始めから p (p + d が gap の倍数) の所に出る。d を gap だけ減らすと、点が線の向きに 1 間進む
            let phase = (gap - (len / 2.0) % gap) % gap;
            let (ux, uy) = ((x2 - x1) / len, (y2 - y1) / len);
            let (pad_x, pad_y) = (CLIP_PAD * uy.abs(), CLIP_PAD * ux.abs());
            parts.style.push(format!(
                "@keyframes {class} {{ 0% {{ stroke-dashoffset: {}px }} 100% {{ stroke-dashoffset: {}px }} }}",
                num(phase + gap),
                num(phase)
            ));
            parts.style.push(format!(
                ".{class} {{ animation: {class} {}s linear infinite }}",
                num(gap / speed)
            ));
            parts.defs.push(format!(
                "<clipPath id=\"{class}-clip\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath>",
                num(x1.min(x2) - pad_x),
                num(y1.min(y2) - pad_y),
                num((x2 - x1).abs() + 2.0 * pad_x),
                num((y2 - y1).abs() + 2.0 * pad_y)
            ));
            parts.body.push(format!(
                "<line class=\"pjp-mk {class}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" style=\"fill: none; stroke: {color}; stroke-width: {}px; stroke-linecap: round; stroke-dasharray: 0 {}px; stroke-dashoffset: {}px; clip-path: url(#{class}-clip); opacity: 1\"/>",
                num(x1),
                num(y1),
                num(x2),
                num(y2),
                num(2.0 * DOT_RADIUS),
                num(gap),
                num(phase)
            ));
            Ok(("flow", warns, notes))
        }
        "pulse" => {
            let [x, y, w, h] = coords(o, ["x", "y", "w", "h"])?;
            if w <= 2.0 || h <= 2.0 {
                return Err(format!(
                    "幅 {}・高さ {} の pulse は小さすぎるので焼かない",
                    num(w),
                    num(h)
                ));
            }
            let radius = non_negative(o, "radius", 8.0, &mut warns);
            let period = loop_period(o, 1600.0, &mut warns);
            let color = color_of(o, MARK_COLOR, &mut warns);
            parts.style.push(format!(
                "@keyframes {class} {{ 0%, 100% {{ opacity: 0.15 }} 50% {{ opacity: 1 }} }}"
            ));
            parts.style.push(format!(
                ".{class} {{ animation: {class} {}s ease-in-out infinite }}",
                num(period / 1000.0)
            ));
            // mod の枠は矩形の内側に描く 2 px の border。SVG の線は輪郭の両側に出るので、1 px 内へ寄せる
            parts.body.push(format!(
                "<rect class=\"pjp-mk {class}\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" style=\"fill: none; stroke: {color}; stroke-width: 2px; opacity: 1\"/>",
                num(x + 1.0),
                num(y + 1.0),
                num(w - 2.0),
                num(h - 2.0),
                num((radius - 1.0).max(0.0))
            ));
            Ok(("pulse", warns, notes))
        }
        "dot" => {
            let [x1, y1, x2, y2] = coords(o, ["x1", "y1", "x2", "y2"])?;
            let size = positive(o, "size", 9.0, &mut warns);
            let period = loop_period(o, 2200.0, &mut warns);
            let color = color_of(o, MARK_COLOR, &mut warns);
            let (dx, dy) = (x2 - x1, y2 - y1);
            if dx != 0.0 || dy != 0.0 {
                parts.style.push(format!(
                    "@keyframes {class} {{ 0%, 100% {{ transform: translate(0px, 0px) }} 50% {{ transform: translate({}px, {}px) }} }}",
                    num(dx),
                    num(dy)
                ));
                parts.style.push(format!(
                    ".{class} {{ animation: {class} {}s linear infinite }}",
                    num(period / 1000.0)
                ));
            }
            parts.body.push(format!(
                "<circle class=\"pjp-mk {class}\" cx=\"{}\" cy=\"{}\" r=\"{}\" style=\"fill: {color}; stroke: none; opacity: 1\"/>",
                num(x1),
                num(y1),
                num(size / 2.0)
            ));
            Ok(("dot", warns, notes))
        }
        "label" => {
            let [x, y] = coords(o, ["x", "y"])?;
            let text = match o.get("text") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Number(n)) => n.to_string(),
                Some(Value::Bool(b)) => b.to_string(),
                _ => String::new(),
            };
            if text.trim().is_empty() {
                return Err("字の無い label は焼かない".to_owned());
            }
            let size = positive(o, "size", 12.0, &mut warns).max(9.0);
            let color = color_of(o, "#d7dae0", &mut warns);
            // mod の label は x,y を左上にした字。SVG の text の y は字の下の線なので、字の大きさだけ下げる。字体は panel の図の
            // 雛形と同じ (元の SVG が字体を要素ごとに書いていても、焼いた字が既定の字体に落ちない)
            let mut lines = text.split('\n');
            let mut el = format!(
                "<text class=\"pjp-mk {class}\" x=\"{}\" y=\"{}\" style=\"fill: {color}; stroke: none; font-family: {LABEL_FONT}; font-size: {}px; font-weight: normal; font-style: normal; opacity: 1\">{}",
                num(x),
                num(y + size),
                num(size),
                xml_text(lines.next().unwrap_or(""))
            );
            for line in lines {
                let _ = write!(
                    el,
                    "<tspan x=\"{}\" dy=\"1.25em\">{}</tspan>",
                    num(x),
                    xml_text(line)
                );
            }
            el.push_str("</text>");
            parts.body.push(el);
            notes.push(format!(
                "label の字は焼いた時点の {text:?} (panel で替えても、上げた写しは替わらない)"
            ));
            Ok(("label", warns, notes))
        }
        "" => Err("kind が無いので焼かない".to_owned()),
        other => Err(format!(
            "知らない kind {other:?} は焼かない (mod も描かない)"
        )),
    }
}

/// 座標の数 (mod と同じく、数の字も数とみる)。1 つでも無ければ、そのわけ。
fn coords<const N: usize>(
    o: &Map<String, Value>,
    keys: [&str; N],
) -> std::result::Result<[f64; N], String> {
    let mut out = [0.0; N];
    for (slot, key) in out.iter_mut().zip(keys) {
        *slot = number(o.get(key)).ok_or_else(|| format!("{key} が数でないので焼かない"))?;
    }
    Ok(out)
}

// dotfiles-ref.LINT.IfChange(marks-period)
fn number(v: Option<&Value>) -> Option<f64> {
    let n = match v? {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    n.is_finite().then_some(n)
}

/// 0 より大きい数。無ければ既定、決まりの外 (0 以下・数でない) なら既定にして注意を足す。
fn positive(o: &Map<String, Value>, key: &str, default: f64, notes: &mut Vec<String>) -> f64 {
    match o.get(key) {
        None | Some(Value::Null) => default,
        v => match number(v) {
            Some(n) if n > 0.0 => n,
            _ => {
                notes.push(format!(
                    "{key} が 0 より大きい数でないので {} にした",
                    num(default)
                ));
                default
            }
        },
    }
}

/// pulse・dot の period の下限と上限 (ms。上限は 24 時間)。herdr-app の `loop()` はこの外の period で投げ、panel の描き直し全体が落ちる
/// ので、mod の `mark()` は period をこの中に収める (mod の `main.js` の頭のコメントの「marks の period」)。
const MIN_PERIOD: f64 = 100.0;
const MAX_PERIOD: f64 = 86_400_000.0;

/// pulse・dot の period (1 往復のミリ秒)。0 より大きい数でなければ既定 ([`positive`])。[`MIN_PERIOD`]〜[`MAX_PERIOD`] の外なら、mod の
/// `mark()` と同じく近い端にして注意を足す (秒のつもりで書いた `1.6` などに気づくため)。
fn loop_period(o: &Map<String, Value>, default: f64, notes: &mut Vec<String>) -> f64 {
    let period = positive(o, "period", default, notes);
    if period < MIN_PERIOD {
        notes.push(format!(
            "period {} は {} より短いので {} にした (period はミリ秒。秒で書いていないか)",
            num(period),
            num(MIN_PERIOD),
            num(MIN_PERIOD)
        ));
        return MIN_PERIOD;
    }
    if period > MAX_PERIOD {
        notes.push(format!(
            "period {} は {} より長いので {} にした (period はミリ秒で、24 時間まで)",
            num(period),
            num(MAX_PERIOD),
            num(MAX_PERIOD)
        ));
        return MAX_PERIOD;
    }
    period
}
// dotfiles-ref.LINT.ThenChange(win/herdr-app/mods/pjp-hub-panel/main.js:marks-period)

fn non_negative(o: &Map<String, Value>, key: &str, default: f64, notes: &mut Vec<String>) -> f64 {
    match o.get(key) {
        None | Some(Value::Null) => default,
        v => match number(v) {
            Some(n) if n >= 0.0 => n,
            _ => {
                notes.push(format!(
                    "{key} が 0 以上の数でないので {} にした",
                    num(default)
                ));
                default
            }
        },
    }
}

/// mark の color を SVG に書く色にする。`#` で始まる 16 進の色はそのまま、theme の名前は暗い theme の色 (注意を足す)、
/// 無ければ既定、ほかは既定にして注意を足す。
fn color_of(o: &Map<String, Value>, default: &str, notes: &mut Vec<String>) -> String {
    let Some(v) = o.get("color").filter(|v| !v.is_null()) else {
        return default.to_owned();
    };
    let s = v.as_str().unwrap_or("").trim();
    if s.is_empty() {
        return default.to_owned();
    }
    // dotfiles-ref.LINT.IfChange(marks-color)
    if let Some(hex) = s.strip_prefix('#')
        && matches!(hex.len(), 3 | 4 | 6 | 8)
        && hex.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return s.to_owned();
    }
    // dotfiles-ref.LINT.ThenChange(win/herdr-app/mods/pjp-hub-panel/main.js:marks-color)
    if let Some((_, c)) = THEME.iter().find(|(name, _)| *name == s) {
        notes.push(format!(
            "color {s:?} は theme の名前なので {c} で焼いた (marks の color は #rrggbb で書く)"
        ));
        return (*c).to_owned();
    }
    notes.push(format!(
        "color {s:?} を色として読めないので {default} にした"
    ));
    default.to_owned()
}

/// 節の width・height (mod の `sizeOr` と同じく、JSON の数で 0 より大きいときだけ。数の字・0 以下なら 520・300)。
fn size_or(v: Option<&Value>, default: f64) -> f64 {
    v.and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n > 0.0)
        .unwrap_or(default)
}

/// SVG の大きさと viewBox。
#[derive(Debug, Clone, Copy, PartialEq)]
struct Root {
    width: Option<f64>,
    height: Option<f64>,
    view_box: Option<[f64; 4]>,
}

/// `<svg …>` の始まりの tag の範囲 (`<svg` から `>` の手前まで)。
fn root_span(svg: &str) -> Option<(usize, usize)> {
    let mut from = 0;
    let start = loop {
        let i = from + svg[from..].find("<svg")?;
        let next = svg[i + 4..].chars().next()?;
        if next.is_whitespace() || next == '>' || next == '/' {
            break i;
        }
        from = i + 4;
    };
    let end = start + svg[start..].find('>')?;
    Some((start, end))
}

/// `<svg …>` の始まりの tag から、width・height・viewBox を読む。
fn svg_root(svg: &str) -> Option<Root> {
    let (start, end) = root_span(svg)?;
    let tag = &svg[start..end];
    let length = |name: &str| {
        attr(tag, name)
            .map(|v| v.trim().trim_end_matches("px").trim())
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|n| n.is_finite() && *n > 0.0)
    };
    let view_box = attr(tag, "viewBox").and_then(|v| {
        let n: Vec<f64> = v
            .split([' ', ',', '\t', '\n', '\r'])
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse::<f64>().ok())
            .collect();
        (n.len() == 4 && n[2] > 0.0 && n[3] > 0.0).then(|| [n[0], n[1], n[2], n[3]])
    });
    Some(Root {
        width: length("width"),
        height: length("height"),
        view_box,
    })
}

/// tag の中の属性 `name="…"` か `name='…'` の値。
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    attr_span(tag, name).map(|(a, b)| &tag[a..b])
}

/// tag の中の属性 `name="…"` か `name='…'` の値の範囲 (引用符の内側)。
fn attr_span(tag: &str, name: &str) -> Option<(usize, usize)> {
    let mut from = 0;
    while let Some(off) = tag[from..].find(name) {
        let i = from + off;
        from = i + name.len();
        let before = tag[..i].chars().next_back();
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let after = &tag[i + name.len()..];
        let rest = after.trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        let quote = rest.chars().next()?;
        if quote != '"' && quote != '\'' {
            continue;
        }
        let start = tag.len() - rest.len() + 1;
        return tag[start..].find(quote).map(|j| (start, start + j));
    }
    None
}

/// 図の大きさの見立て ([`fit`])。
#[derive(Debug, Clone, PartialEq)]
struct Fit {
    /// marks の座標 (表に出る大きさの px) を SVG の座標 (viewBox) に写す transform。同じ空間なら None。
    transform: Option<String>,
    /// 写しの根に書く width・height (表に出る大きさ)。根の大きさがそれと同じか、縦横の比が違うなら None (書き換えない)。
    resize: Option<(f64, f64)>,
    /// viewBox の 1 単位が、表に出る図で何 px か (字の大きさ・箱と線の座標を表の px にする)。
    unit: f64,
    /// 表に出る図の左上に来る viewBox の座標。縦横の比が違う (箱と線の座標を表の px にできない) なら None。
    origin: Option<(f64, f64)>,
}

/// 根の大きさ (width・height。無ければ viewBox の幅と高さ) を、表に出る大きさ `width`×`height` (image の節の width・height。
/// ミニ絵は [`MINI_SIZE`]) と比べる。`what` は報告の文で表に出る大きさを指す語 (`節`・`ミニ絵`)。
///
/// herdr-app は SVG を根の width・height の 2 倍で 1 回だけ絵にして引き伸ばすので、根は表に出る大きさの [`FINENESS`] 倍にし、
/// viewBox を表に出る大きさにする (`references/panel-figures.md` の「細かさ」)。根の大きさが表に出る大きさの何倍かは問わず
/// (縦横で同じなら panel は同じ所に描く)、[`FINENESS`] 倍より粗いとき・縦横の比が違うときだけ注意を足す。viewBox の大きさだけが違う
/// 図は、marks を写せば panel と同じ所に出るので黙って写す (比が違えば知らせる)。
fn fit(root: &Root, width: f64, height: f64, what: &str, warnings: &mut Vec<String>) -> Fit {
    let fine = FINENESS;
    let size = match (root.width, root.height, root.view_box) {
        (Some(w), Some(h), _) => Some((w, h)),
        (_, _, Some(vb)) => Some((vb[2], vb[3])),
        _ => None,
    };
    let same = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let mut resize = None;
    let mut skewed = false;
    if let Some((w, h)) = size {
        let (kw, kh) = (w / width, h / height);
        if !same(kw, kh) {
            skewed = true;
            warnings.push(format!(
                "{what}の大きさ {}x{} と SVG の大きさ {}x{} の縦横の比が違う (marks は SVG に合わせて焼いた。SVG の viewBox は {what}と同じ 0 0 {} {}、width・height は {}x{} にする。panel-figures.md の「細かさ」)",
                num(width),
                num(height),
                num(w),
                num(h),
                num(width),
                num(height),
                num(width * fine),
                num(height * fine)
            ));
        } else {
            if kw < fine - 1e-9 {
                warnings.push(format!(
                    "SVG の大きさ {}x{} は{what}の大きさ {}x{} の {} 倍で、panel で粗く出る (width・height を {}x{}、viewBox を 0 0 {} {} にして載せ直す。panel-figures.md の「細かさ」)",
                    num(w),
                    num(h),
                    num(width),
                    num(height),
                    num(kw),
                    num(width * fine),
                    num(height * fine),
                    num(width),
                    num(height)
                ));
            }
            if !same(kw, 1.0) {
                resize = Some((width, height));
            }
        }
    }
    let vb = root
        .view_box
        .or_else(|| size.map(|(w, h)| [0.0, 0.0, w, h]));
    let Some(vb) = vb else {
        return Fit {
            transform: None,
            resize,
            unit: 1.0,
            origin: None,
        };
    };
    let unit = width / vb[2];
    if !skewed && !same(vb[2] / width, vb[3] / height) {
        skewed = true;
        warnings.push(format!(
            "SVG の viewBox の大きさ {}x{} と{what}の大きさ {}x{} の縦横の比が違う (viewBox を 0 0 {} {} にして、その単位で描く。panel-figures.md の「細かさ」)",
            num(vb[2]),
            num(vb[3]),
            num(width),
            num(height),
            num(width),
            num(height)
        ));
    }
    let transform =
        if same(vb[0], 0.0) && same(vb[1], 0.0) && same(vb[2], width) && same(vb[3], height) {
            None
        } else {
            Some(format!(
                "translate({} {}) scale({} {})",
                num(vb[0]),
                num(vb[1]),
                num(vb[2] / width),
                num(vb[3] / height)
            ))
        };
    Fit {
        transform,
        resize,
        unit,
        origin: (!skewed).then_some((vb[0], vb[1])),
    }
}

/// 根の width・height を `w`×`h` にした SVG。viewBox が無ければ、元の大きさの viewBox を足す (中身の座標はそのまま)。
fn resized(svg: &str, root: &Root, (w, h): (f64, f64)) -> String {
    let Some((start, end)) = root_span(svg) else {
        return svg.to_owned();
    };
    let tag = &svg[start..end];
    // 置き換え (範囲・字) を後ろから当てる。無い属性は `<svg` の直後に足す
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut insert = String::new();
    if root.view_box.is_none()
        && let (Some(ow), Some(oh)) = (root.width, root.height)
    {
        let _ = write!(insert, " viewBox=\"0 0 {} {}\"", num(ow), num(oh));
    }
    for (name, v) in [("width", w), ("height", h)] {
        match attr_span(tag, name) {
            Some((a, b)) => edits.push((a, b, num(v))),
            None => {
                let _ = write!(insert, " {name}=\"{}\"", num(v));
            }
        }
    }
    if !insert.is_empty() {
        edits.push((4, 4, insert));
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut t = tag.to_owned();
    for (a, b, text) in edits {
        t.replace_range(a..b, &text);
    }
    format!("{}{t}{}", &svg[..start], &svg[end..])
}

/// SVG の始まりの tag を順に (名前, tag の中身 (`<` から `>` の手前まで), `>` の次の位置)。コメント・CDATA・処理命令・閉じる tag は
/// 飛ばす。
fn start_tags(svg: &str) -> Vec<(&str, &str, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(off) = svg[i..].find('<') {
        let s = i + off;
        let rest = &svg[s..];
        let skip_to = |close: &str| rest.find(close).map_or(svg.len(), |e| s + e + close.len());
        if rest.starts_with("<!--") {
            i = skip_to("-->");
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            i = skip_to("]]>");
            continue;
        }
        let Some(e) = rest.find('>') else { break };
        let tag = &rest[..e];
        i = s + e + 1;
        let name_end = tag[1..]
            .find(|c: char| c.is_whitespace() || c == '/')
            .map_or(tag.len(), |n| n + 1);
        let name = &tag[1..name_end];
        if name.is_empty() || name.starts_with(['/', '!', '?']) {
            continue;
        }
        out.push((name, tag, i));
    }
    out
}

/// marks の線の長さの目安 (px。これより長いと、流れる点が中ほどにしか出ない。短いと、1 つも見えない間ができる)。
const FLOW_LEN: (f64, f64) = (40.0, 60.0);

/// 色を書かない mark の色 (mod の `c.accent`)。
const MARK_COLOR: &str = "#61afef";

/// marks が図の箱と線に重なっているか: 点滅する枠 (pulse) は同じ位置と大きさの rect (角の丸みと枠の色も) に、流れる点 (flow) は 1 本の
/// line の上に、横か縦で [`FLOW_LEN`] に収まるように置く (`references/panel-figures.md` の「動きの置き方 (marks)」)。marks の座標は節の
/// 大きさの px なので、箱と線の座標 (viewBox) を `origin` と `unit` で同じ px にして比べる ([`Fit`])。
///
/// (直すもの, 確かめられないもの)。transform の掛かった箱と線・path と polyline で描いた線は、属性の座標だけでは比べられないので、それらの
/// ある図で合う箱や線が見つからない印は、確かめられないものに入れる。
fn misplaced(
    svg: &str,
    marks: &[Value],
    origin: (f64, f64),
    unit: f64,
) -> (Vec<String>, Vec<String>) {
    let tags = start_tags(svg);
    let n = |tag: &str, k: &str| {
        let v = attr(tag, k)?.trim().parse::<f64>().ok()?;
        Some(match k {
            "x" | "x1" | "x2" => (v - origin.0) * unit,
            "y" | "y1" | "y2" => (v - origin.1) * unit,
            _ => v * unit,
        })
    };
    let moved = tags.iter().any(|(name, tag, _)| {
        matches!(*name, "g" | "rect" | "line" | "use") && attr(tag, "transform").is_some()
    });
    // 塗らない path と polyline (塗ったものは矢じりや箱の形)
    let drawn = tags.iter().any(|(name, tag, _)| {
        matches!(*name, "path" | "polyline")
            && attr(tag, "fill").is_some_and(|f| f.trim() == "none")
    });
    let same = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let (mut wrong, mut unsure) = (Vec::new(), Vec::new());
    for (i, m) in marks.iter().enumerate() {
        let get = |k: &str| m.get(k).and_then(Value::as_f64);
        // (わけ, 確かめられないものか)
        let why = match m["kind"].as_str() {
            Some("pulse") => {
                let (Some(x), Some(y), Some(w), Some(h)) = (get("x"), get("y"), get("w"), get("h"))
                else {
                    continue;
                };
                let radius = get("radius").unwrap_or(8.0);
                let given = m["color"].as_str().map(str::trim).filter(|c| !c.is_empty());
                let color = m
                    .as_object()
                    .map(|o| color_of(o, MARK_COLOR, &mut Vec::new()))
                    .unwrap_or_default();
                // 同じ位置と大きさの箱ごとの、合わないわけ (合えば None)。箱は重なりうる (影と枠など)
                let mut hits = tags
                    .iter()
                    .filter(|(name, tag, _)| {
                        *name == "rect"
                            && [("x", x), ("y", y), ("width", w), ("height", h)]
                                .iter()
                                .all(|(k, v)| same(n(tag, k).unwrap_or(0.0), *v))
                    })
                    .map(|(_, tag, _)| {
                        let rx = n(tag, "rx").unwrap_or(0.0);
                        if !same(rx, radius) {
                            return Some(format!(
                                "radius ({}) が rect の rx ({}) と違う",
                                num(radius),
                                num(rx)
                            ));
                        }
                        // 枠の色を rect 自身に書いていなければ (親の g や style にある)、色は比べない
                        let stroke = attr(tag, "stroke")?.trim();
                        (!stroke.eq_ignore_ascii_case(&color)).then(|| {
                            let said =
                                given.map_or_else(|| format!("既定の {color}"), str::to_owned);
                            format!("color ({said}) が rect の枠の色 ({stroke}) と違う")
                        })
                    })
                    .collect::<Vec<_>>();
                if hits.is_empty() {
                    Some((
                        format!(
                            "{},{} {}x{} と同じ位置と大きさの rect が無い (図の箱に合わせる)",
                            num(x),
                            num(y),
                            num(w),
                            num(h)
                        ),
                        moved,
                    ))
                } else if hits.iter().any(Option::is_none) {
                    None
                } else {
                    hits.swap_remove(0).map(|w| (w, false))
                }
            }
            Some("flow") => {
                let (Some(x1), Some(y1), Some(x2), Some(y2)) =
                    (get("x1"), get("y1"), get("x2"), get("y2"))
                else {
                    continue;
                };
                let len = (x2 - x1).hypot(y2 - y1).round();
                let on_line = tags.iter().any(|(name, tag, _)| {
                    let (Some(ax), Some(ay), Some(bx), Some(by)) =
                        (n(tag, "x1"), n(tag, "y1"), n(tag, "x2"), n(tag, "y2"))
                    else {
                        return false;
                    };
                    *name == "line"
                        && on_segment((x1, y1), (ax, ay), (bx, by))
                        && on_segment((x2, y2), (ax, ay), (bx, by))
                });
                if !on_line {
                    Some((
                        format!(
                            "{},{} -> {},{} が図の線の上に無い",
                            num(x1),
                            num(y1),
                            num(x2),
                            num(y2)
                        ),
                        moved || drawn,
                    ))
                } else if x1 != x2 && y1 != y2 {
                    Some(("斜め (横と縦の線に分ける)".to_owned(), false))
                } else if len > FLOW_LEN.1 {
                    Some((
                        format!(
                            "{} px ({} px までに割って並べる)",
                            num(len),
                            num(FLOW_LEN.1)
                        ),
                        false,
                    ))
                } else if len < FLOW_LEN.0 {
                    Some((
                        format!(
                            "{} px (箱の間を {} px 以上にする)",
                            num(len),
                            num(FLOW_LEN.0)
                        ),
                        false,
                    ))
                } else {
                    None
                }
            }
            _ => None,
        };
        let Some((w, cannot_tell)) = why else {
            continue;
        };
        let head = format!(
            "marks[{i}] ({}): {w}",
            m["kind"].as_str().unwrap_or_default()
        );
        if cannot_tell {
            unsure.push(format!(
                "{head}。図に transform か path の線があるので、合っているかもしれない (見た目で確かめる)"
            ));
        } else {
            wrong.push(head);
        }
    }
    (wrong, unsure)
}

/// 点 `p` が線分 `a`-`b` の上 (0.5 px まで) にあるか。
fn on_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let dd = dx * dx + dy * dy;
    if dd == 0.0 {
        return false;
    }
    let t = ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / dd;
    (-0.001..=1.001).contains(&t) && (dx * (p.1 - a.1) - dy * (p.0 - a.0)).abs() / dd.sqrt() <= 0.5
}

/// tag の字の大きさ (font-size の属性か style の font-size。単位が無いか px のものだけ)。
fn font_size(tag: &str) -> Option<f64> {
    let from_style = attr(tag, "style").and_then(|st| {
        st.split(';').find_map(|d| {
            let (k, v) = d.split_once(':')?;
            (k.trim() == "font-size").then(|| v.trim())
        })
    });
    let v = from_style.or_else(|| attr(tag, "font-size"))?;
    let v = v.trim();
    let v = v.strip_suffix("px").unwrap_or(v).trim();
    v.parse::<f64>().ok().filter(|n| n.is_finite() && *n > 0.0)
}

/// 表に出る図で [`MIN_FONT`] px より小さい字 (font-size を書いた text・tspan・g など) を知らせる文。`unit` は viewBox の
/// 1 単位が表で何 px か ([`Fit::unit`])。3 つまで字を挙げ、残りは数だけ。
fn small_texts(svg: &str, unit: f64) -> Vec<String> {
    let mut found: Vec<(f64, f64, String)> = Vec::new();
    for (name, tag, after) in start_tags(svg) {
        let Some(size) = font_size(tag) else { continue };
        let px = size * unit;
        if px >= MIN_FONT - 1e-9 {
            continue;
        }
        let what = if name == "text" || name == "tspan" {
            let body = &svg[after..];
            let body = &body[..body.find(&format!("</{name}")).unwrap_or(body.len())];
            let mut plain = String::new();
            let mut in_tag = false;
            for c in body.chars() {
                match c {
                    '<' => in_tag = true,
                    '>' => in_tag = false,
                    c if !in_tag => plain.push(c),
                    _ => {}
                }
            }
            let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
            let short: String = plain.chars().take(12).collect();
            let more = if plain.chars().count() > 12 {
                "…"
            } else {
                ""
            };
            format!("「{short}{more}」は")
        } else {
            format!("<{name}> の")
        };
        found.push((size, px, what));
    }
    let mut out: Vec<String> = found
        .iter()
        .take(3)
        .map(|(size, px, what)| {
            let shown = if (unit - 1.0).abs() < 1e-9 {
                String::new()
            } else {
                format!("。表に出る図で {} px", num(*px))
            };
            format!(
                "字が小さい: {what} font-size {}{shown} ({} px 以上にする。panel-figures.md の「大きさと字」)",
                num(*size),
                num(MIN_FONT)
            )
        })
        .collect();
    if found.len() > 3 {
        out.push(format!(
            "字が小さい: ほかにも {} か所 ({} px 以上にする)",
            found.len() - 3,
            num(MIN_FONT)
        ));
    }
    out
}

/// ミニ絵の形が多すぎないか (箱 = 地の rect を除く rect が [`MINI_MAX_BOXES`] まで、字 = text が [`MINI_MAX_TEXTS`] まで。
/// `references/panel-figures.md` の「ミニ絵」)。`view` は viewBox の幅と高さ (地の rect を見分ける)。
fn mini_shape(svg: &str, view: (f64, f64)) -> Vec<String> {
    let tags = start_tags(svg);
    let full = |tag: &str| {
        let n = |k: &str| attr(tag, k).and_then(|v| v.trim().parse::<f64>().ok());
        n("width") == Some(view.0) && n("height") == Some(view.1)
    };
    let boxes = tags
        .iter()
        .filter(|(name, tag, _)| *name == "rect" && !full(tag))
        .count();
    let texts = tags.iter().filter(|(name, _, _)| *name == "text").count();
    let mut out = Vec::new();
    if boxes > MINI_MAX_BOXES {
        out.push(format!(
            "箱 (rect) が {boxes} つ (ミニ絵は {MINI_MAX_BOXES} つと矢印まで。多ければ image の節の図にする。panel-figures.md の「ミニ絵」)"
        ));
    }
    if texts > MINI_MAX_TEXTS {
        out.push(format!(
            "字の行 (text) が {texts} 行 (ミニ絵は {MINI_MAX_TEXTS} 行まで。箱ごとに 2 行まで。panel-figures.md の「ミニ絵」)"
        ));
    }
    out
}

/// ミニ絵の写し: 根の大きさを [`MINI_SIZE`] にした SVG と、直すべき合図 (`!!`。粗い・縦横の比・小さい字・形が多い)。
pub fn copy_mini(svg: &str) -> std::result::Result<(String, Vec<String>), String> {
    let root = svg_root(svg).ok_or("SVG の <svg> の始まりがありません")?;
    let (w, h) = MINI_SIZE;
    let mut warnings = Vec::new();
    let fit = fit(&root, w, h, "ミニ絵", &mut warnings);
    warnings.extend(small_texts(svg, fit.unit));
    let view = root.view_box.map_or_else(
        || (root.width.unwrap_or(w), root.height.unwrap_or(h)),
        |vb| (vb[2], vb[3]),
    );
    warnings.extend(mini_shape(svg, view));
    let text = match fit.resize {
        Some(size) => resized(svg, &root, size),
        None => svg.to_owned(),
    };
    Ok((text, warnings))
}

/// 数を短く書く (小数は 3 桁まで、末尾の 0 と点を落とす。-0 は 0)。
pub fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    };
    if s == "-0" { "0".to_owned() } else { s }
}

/// XML の文 (要素の中身) に書ける形にする。`&`・`<`・`>` を逃がし、XML 1.0 に書けない制御文字を外す。
fn xml_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn template(name: &str) -> String {
        // 図の雛形 (skill pjp-hc-hub の assets/panel。dotfiles の nix/files/claude/skills/pjp-hc-hub/assets/panel)
        let p = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../files/claude/skills/pjp-hc-hub/assets/panel")
            .join(name);
        std::fs::read_to_string(&p)
            .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
            .replace("\r\n", "\n")
    }

    fn template_section(id: &str) -> Value {
        let v: Value = serde_json::from_str(&template("sections.json")).unwrap();
        v["sections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == id)
            .unwrap()
            .clone()
    }

    /// 雛形の根の width・height (表に出る大きさの `fine` 倍) を、表に出る大きさに戻したもの (写しの根)。
    fn at_shown_size(svg: &str, (w, h): (u32, u32), fine: u32) -> String {
        let from = format!("width=\"{}\" height=\"{}\"", w * fine, h * fine);
        assert!(svg.contains(&from), "{from}");
        svg.replacen(&from, &format!("width=\"{w}\" height=\"{h}\""), 1)
    }

    fn svg460x300() -> String {
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"460\" height=\"300\" viewBox=\"0 0 460 300\">\n  <rect width=\"460\" height=\"300\" fill=\"#1e2228\"/>\n</svg>\n".to_owned()
    }

    fn section(marks: Value) -> Value {
        json!({ "type": "image", "id": "x", "src": "ABC-1/x.svg", "width": 460, "height": 300, "marks": marks })
    }

    fn jst() -> JstDateTime {
        pjp_core::time::parse_time("2026-11-23T22:40:00+09:00")
            .unwrap()
            .to_jst()
    }

    #[test]
    fn numbers_are_short() {
        assert_eq!(num(460.0), "460");
        assert_eq!(num(40.771_681), "40.772");
        assert_eq!(num(1.274_115), "1.274");
        assert_eq!(num(0.15), "0.15");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(-5.5), "-5.5");
    }

    #[test]
    fn act_template_is_baked_on_top_and_keeps_the_figure() {
        let baked = bake(&template("act.svg"), &template_section("act")).unwrap();
        assert_eq!(baked.counts, vec![("flow", 2), ("pulse", 2)]);
        assert!(baked.warnings.is_empty(), "{:?}", baked.warnings);
        // 根の width・height だけ表に出る大きさ (節の 460x300) に戻す
        let svg = at_shown_size(&template("act.svg"), (460, 300), 4);
        let close = svg.rfind("</svg>").unwrap();
        // 元の図はそのまま。焼いた g は </svg> の前 (図の上) に入る
        assert!(baked.svg.starts_with(&svg[..close]));
        assert!(baked.svg.ends_with(&svg[close..]));
        let block = &baked.svg[close..baked.svg.len() - (svg.len() - close)];
        assert!(block.starts_with("  <g id=\"pjp-marks\">\n"), "{block}");
        // 点の間は 2π·292/45 = 40.7709 px。speed 32 で 1 間を 1.274 秒。42 px の線では、素の位置で点が 21 px の所に来る
        // 位相 40.771 - 21 = 19.771 から、1 間ぶん進める
        assert!(block.contains("@keyframes pjp-mk-0 { 0% { stroke-dashoffset: 60.542px } 100% { stroke-dashoffset: 19.771px } }"));
        assert!(block.contains(".pjp-mk-0 { animation: pjp-mk-0 1.274s linear infinite }"));
        assert!(block.contains("<clipPath id=\"pjp-mk-0-clip\"><rect x=\"128\" y=\"147\" width=\"42\" height=\"10\"/></clipPath>"));
        assert!(block.contains("<line class=\"pjp-mk pjp-mk-1\" x1=\"290\" y1=\"152\" x2=\"332\" y2=\"152\" style=\"fill: none; stroke: #61afef; stroke-width: 8px; stroke-linecap: round; stroke-dasharray: 0 40.771px; stroke-dashoffset: 19.771px; clip-path: url(#pjp-mk-1-clip); opacity: 1\"/>"));
        // pulse は雛形の黄の箱 (140,14 180x70 rx 8) の内側の 2 px の枠
        assert!(block.contains("<rect class=\"pjp-mk pjp-mk-2\" x=\"141\" y=\"15\" width=\"178\" height=\"68\" rx=\"7\" style=\"fill: none; stroke: #e5c07b; stroke-width: 2px; opacity: 1\"/>"));
        assert!(block.contains(".pjp-mk-3 { animation: pjp-mk-3 1.6s ease-in-out infinite }"));
        assert!(block.contains("prefers-reduced-motion: reduce"));
        assert!(baked.notes.is_empty(), "{:?}", baked.notes);
    }

    #[test]
    fn looks_are_in_the_element_style_so_the_figures_own_rules_do_not_win() {
        // 元の SVG の <style> の要素の規則は属性より強い。焼いた marks の見た目は要素の style に書き、属性では書かない
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"460\" height=\"300\"><style>line{stroke-width:2;stroke-dasharray:4 3} rect{fill:#2c323c} text{font-family:serif}</style><rect width=\"460\" height=\"300\"/></svg>";
        let baked = bake(
            svg,
            &section(json!([
                { "kind": "flow", "x1": 10, "y1": 10, "x2": 60, "y2": 10 },
                { "kind": "pulse", "x": 10, "y": 30, "w": 50, "h": 30 },
                { "kind": "dot", "x1": 10, "y1": 80, "x2": 60, "y2": 80 },
                { "kind": "label", "x": 10, "y": 100, "text": "3 件" }
            ])),
        )
        .unwrap();
        let block = &baked.svg[baked.svg.find("<g id=\"pjp-marks\"").unwrap()..];
        for el in ["<line ", "<rect class", "<circle ", "<text "] {
            let start = block.find(el).unwrap_or_else(|| panic!("{el}"));
            let tag = &block[start..start + block[start..].find('>').unwrap()];
            assert!(tag.contains(" style=\""), "{tag}");
            for presentation in [
                " fill=",
                " stroke=",
                " stroke-width=",
                " font-size=",
                " font-family=",
            ] {
                assert!(!tag.contains(presentation), "{presentation} in {tag}");
            }
        }
        assert!(block.contains("font-family: 'Yu Gothic UI', 'Meiryo UI', Meiryo, 'Segoe UI', sans-serif; font-size: 12px"));
    }

    #[test]
    fn vertical_flow_is_clipped_sideways() {
        let baked = bake(&template("route.svg"), &template_section("route")).unwrap();
        assert_eq!(baked.counts, vec![("flow", 2), ("pulse", 1)]);
        assert!(baked.svg.contains("<clipPath id=\"pjp-mk-0-clip\"><rect x=\"108\" y=\"64\" width=\"10\" height=\"40\"/></clipPath>"));
    }

    #[test]
    fn figure_without_marks_is_copied_as_is() {
        let baked = bake(&template("compare.svg"), &template_section("compare")).unwrap();
        assert_eq!(
            baked.svg,
            at_shown_size(&template("compare.svg"), (460, 240), 4)
        );
        assert!(baked.counts.is_empty());
        assert!(baked.warnings.is_empty(), "{:?}", baked.warnings);
        assert_eq!(baked.summary(), "marks なし。焼かずに写した");
        // 節の大きさの無い節は 520x300 とみる。460x300 の図は縦横の比が違うので、根を書き換えない
        let none = bake(&svg460x300(), &json!({ "type": "image", "src": "a/b.svg" })).unwrap();
        assert_eq!(none.svg, svg460x300());
    }

    #[test]
    fn baked_svg_is_not_baked_again() {
        let svg = template("act.svg");
        let once = bake(&svg, &template_section("act")).unwrap();
        let err = bake(&once.svg, &template_section("act")).unwrap_err();
        assert!(err.contains("もう焼いてある"), "{err}");
    }

    #[test]
    fn dot_label_and_theme_colors() {
        let baked = bake(
            &svg460x300(),
            &section(json!([
                { "kind": "dot", "x1": 100, "y1": 50, "x2": 140, "y2": 50, "color": "ok" },
                { "kind": "label", "x": 20, "y": 30, "text": "3 件 <済> & 次", "size": 8 },
                { "kind": "label", "x": 20, "y": 60, "text": "1 行目\n2 行目", "color": "#e5c07b" },
                { "kind": "dot", "x1": "10", "y1": "10", "x2": "10", "y2": "10", "period": 0 }
            ])),
        )
        .unwrap();
        assert_eq!(baked.counts, vec![("dot", 2), ("label", 2)]);
        let s = &baked.svg;
        assert!(s.contains(
            "<circle class=\"pjp-mk pjp-mk-0\" cx=\"100\" cy=\"50\" r=\"4.5\" style=\"fill: #98c379; stroke: none; opacity: 1\"/>"
        ));
        assert!(s.contains("50% { transform: translate(40px, 0px) }"));
        assert!(s.contains(".pjp-mk-0 { animation: pjp-mk-0 2.2s linear infinite }"));
        // label の字は小さくても 9 px。逃がした字で書く
        assert!(s.contains("<text class=\"pjp-mk pjp-mk-1\" x=\"20\" y=\"39\" style=\"fill: #d7dae0; stroke: none; font-family: 'Yu Gothic UI', 'Meiryo UI', Meiryo, 'Segoe UI', sans-serif; font-size: 9px; font-weight: normal; font-style: normal; opacity: 1\">3 件 &lt;済&gt; &amp; 次</text>"));
        assert!(s.contains(">1 行目<tspan x=\"20\" dy=\"1.25em\">2 行目</tspan></text>"));
        // 動かない dot には動きを付けない
        assert!(!s.contains("@keyframes pjp-mk-3"));
        let w = baked.warnings.join("\n");
        assert!(
            w.contains("color \"ok\" は theme の名前なので #98c379 で焼いた"),
            "{w}"
        );
        assert!(
            w.contains("period が 0 より大きい数でないので 2200 にした"),
            "{w}"
        );
        // label の字は直すものでないので、!! でなく note
        assert!(!w.contains("label の字"), "{w}");
        assert_eq!(
            baked.notes,
            vec![
                "marks[1]: label の字は焼いた時点の \"3 件 <済> & 次\" (panel で替えても、上げた写しは替わらない)".to_owned(),
                "marks[2]: label の字は焼いた時点の \"1 行目\\n2 行目\" (panel で替えても、上げた写しは替わらない)".to_owned(),
            ]
        );
    }

    #[test]
    fn periods_shorter_than_the_loop_floor_become_100_ms_and_are_reported() {
        // herdr-app の loop() は 100 ms より短い period で投げ、panel の描き直し全体が落ちる。mod の mark() はそれを 100 にするので、
        // 写しも 100 にし、秒のつもりで書いた period (1.6) を !! の行で知らせる
        let baked = bake(
            &svg460x300(),
            &section(json!([
                { "kind": "pulse", "x": 10, "y": 10, "w": 50, "h": 30, "period": 1.6 },
                { "kind": "dot", "x1": 10, "y1": 80, "x2": 60, "y2": 80, "period": "50" },
                { "kind": "pulse", "x": 10, "y": 40, "w": 50, "h": 30, "period": 100 }
            ])),
        )
        .unwrap();
        let s = &baked.svg;
        assert!(
            s.contains(".pjp-mk-0 { animation: pjp-mk-0 0.1s ease-in-out infinite }"),
            "{s}"
        );
        assert!(
            s.contains(".pjp-mk-1 { animation: pjp-mk-1 0.1s linear infinite }"),
            "{s}"
        );
        assert!(
            s.contains(".pjp-mk-2 { animation: pjp-mk-2 0.1s ease-in-out infinite }"),
            "{s}"
        );
        let w = baked.warnings.join("\n");
        assert!(
            w.contains("marks[0] (pulse): period 1.6 は 100 より短いので 100 にした"),
            "{w}"
        );
        assert!(
            w.contains("marks[1] (dot): period 50 は 100 より短いので 100 にした"),
            "{w}"
        );
        // ちょうど 100 は下限の中なので知らせない
        assert!(!w.contains("marks[2] (pulse): period"), "{w}");
    }

    #[test]
    fn periods_longer_than_a_day_become_86400000_ms_and_are_reported() {
        // herdr-app の loop() は 86400000 ms (24 時間) より長い period でも投げる。mod の mark() はそれを 86400000 にするので、写しも合わせる
        let baked = bake(
            &svg460x300(),
            &section(json!([
                { "kind": "pulse", "x": 10, "y": 10, "w": 50, "h": 30, "period": 1e9 },
                { "kind": "dot", "x1": 10, "y1": 80, "x2": 60, "y2": 80, "period": 86_400_000 }
            ])),
        )
        .unwrap();
        let s = &baked.svg;
        assert!(
            s.contains(".pjp-mk-0 { animation: pjp-mk-0 86400s ease-in-out infinite }"),
            "{s}"
        );
        assert!(
            s.contains(".pjp-mk-1 { animation: pjp-mk-1 86400s linear infinite }"),
            "{s}"
        );
        let w = baked.warnings.join("\n");
        assert!(
            w.contains(
                "marks[0] (pulse): period 1000000000 は 86400000 より長いので 86400000 にした"
            ),
            "{w}"
        );
        // ちょうど 86400000 は上限の中なので知らせない
        assert!(!w.contains("marks[1]"), "{w}");
    }

    #[test]
    fn marks_that_cannot_be_baked_are_reported() {
        let baked = bake(
            &svg460x300(),
            &section(json!([
                { "kind": "spin", "x": 1 },
                { "kind": "flow", "x1": 10, "y1": 10, "x2": 10, "y2": 10 },
                { "kind": "flow", "x1": 10, "y1": 10, "x2": 60 },
                { "kind": "pulse", "x": 0, "y": 0, "w": 2, "h": 30 },
                { "kind": "label", "x": 0, "y": 0, "text": "  " },
                "flow",
                { "kind": "flow", "x1": 10, "y1": 10, "x2": 60, "y2": 10, "color": "red" }
            ])),
        )
        .unwrap();
        assert_eq!(baked.counts, vec![("flow", 1)]);
        let w = baked.warnings.join("\n");
        for want in [
            "marks[0]: 知らない kind \"spin\"",
            "marks[1]: 長さ 0 の flow",
            "marks[2]: y2 が数でない",
            "marks[3]: 幅 2・高さ 30 の pulse は小さすぎる",
            "marks[4]: 字の無い label",
            "marks[5]: オブジェクトではない",
            "marks[6] (flow): color \"red\" を色として読めないので #61afef にした",
        ] {
            assert!(w.contains(want), "{want}\n---\n{w}");
        }
        // 1 つも焼けなければ、そのまま写したと「焼けなかった」で知らせる
        let none = bake(&svg460x300(), &section(json!([{ "kind": "spin" }]))).unwrap();
        assert_eq!(none.svg, svg460x300());
        assert_eq!(
            none.summary(),
            "marks を 1 つも焼けなかった (!! の行)。焼かずに写した"
        );
    }

    #[test]
    fn size_and_fineness() {
        // 箱と線の位置は見ない dot にする (図は大きさだけの見本で、箱を描いていない)
        let dot = section(json!([{ "kind": "dot", "x1": 10, "y1": 10, "x2": 50, "y2": 10 }]));
        let coarse = |w: &str, h: &str| {
            format!(
                "SVG の大きさ {w}x{h} は節の大きさ 460x300 の {} 倍で、panel で粗く出る (width・height を 1840x1200、viewBox を 0 0 460 300 にして載せ直す。panel-figures.md の「細かさ」)",
                num(w.parse::<f64>().unwrap() / 460.0)
            )
        };
        // 決まりの形 (根が 4 倍・viewBox が節と同じ): 注意なし・marks は写さず・写しの根は節の大きさ
        let fine = bake(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1840\" height=\"1200\" viewBox=\"0 0 460 300\"><rect width=\"460\" height=\"300\"/></svg>",
            &dot,
        )
        .unwrap();
        assert!(fine.warnings.is_empty(), "{:?}", fine.warnings);
        assert!(fine.svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"460\" height=\"300\" viewBox=\"0 0 460 300\">"), "{}", fine.svg);
        assert!(fine.svg.contains("<g id=\"pjp-marks\">"));
        // 4 倍より細かくてもよい (整数倍でなくても、縦横で同じなら)
        let finer = bake(
            "<svg width=\"2300\" height=\"1500\" viewBox=\"0 0 460 300\"><rect/></svg>",
            &dot,
        )
        .unwrap();
        assert!(finer.warnings.is_empty(), "{:?}", finer.warnings);
        assert!(
            finer
                .svg
                .starts_with("<svg width=\"460\" height=\"300\" viewBox=\"0 0 460 300\">"),
            "{}",
            finer.svg
        );

        // 2 倍の大きさで viewBox も 2 倍: marks は viewBox に写し、粗いと知らせる
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"920\" height=\"600\" viewBox=\"0 0 920 600\"><rect width=\"920\" height=\"600\"/></svg>";
        let baked = bake(svg, &dot).unwrap();
        assert!(
            baked
                .svg
                .contains("<g id=\"pjp-marks\" transform=\"translate(0 0) scale(2 2)\">")
        );
        assert_eq!(baked.warnings, vec![coarse("920", "600")]);
        assert!(baked.svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"460\" height=\"300\" viewBox=\"0 0 920 600\">"));
        // </svg> が同じ行にあっても、改行を挟んで入れる
        assert!(baked.svg.contains("/>\n  <g id=\"pjp-marks\""));
        assert!(baked.svg.ends_with("  </g>\n</svg>"));
        // 根が節と同じ (前の決まりの図): 粗いと知らせ、根は書き換えない
        let plain = bake("<svg width=\"460px\" height=\"300\"><rect/></svg>", &dot).unwrap();
        assert_eq!(plain.warnings, vec![coarse("460", "300")]);
        assert!(
            plain
                .svg
                .starts_with("<svg width=\"460px\" height=\"300\">")
        );
        assert!(plain.svg.contains("<g id=\"pjp-marks\">"));
        // 大きさは節の 4 倍で viewBox だけ違う図は、黙って viewBox に写す (誤った注意を出さない)
        let half = bake(
            "<svg width=\"1840\" height=\"1200\" viewBox=\"0 0 230 150\"><rect/></svg>",
            &dot,
        )
        .unwrap();
        assert!(half.warnings.is_empty(), "{:?}", half.warnings);
        assert!(
            half.svg
                .contains("<g id=\"pjp-marks\" transform=\"translate(0 0) scale(0.5 0.5)\">")
        );
        // width・height が無ければ viewBox の大きさで比べる (1 倍なので粗い)。写しは根に width・height を足す
        let vb_only = bake("<svg viewBox=\"0 0 460 300\"><rect/></svg>", &dot).unwrap();
        assert_eq!(vb_only.warnings, vec![coarse("460", "300")]);
        // width・height だけ (viewBox が無い) 4 倍の図は、写しに元の大きさの viewBox を足して中身の座標を保つ
        let no_vb = bake("<svg width=\"1840\" height=\"1200\"><rect/></svg>", &dot).unwrap();
        assert!(no_vb.warnings.is_empty(), "{:?}", no_vb.warnings);
        assert!(
            no_vb
                .svg
                .starts_with("<svg viewBox=\"0 0 1840 1200\" width=\"460\" height=\"300\">"),
            "{}",
            no_vb.svg
        );
        assert!(
            no_vb
                .svg
                .contains("transform=\"translate(0 0) scale(4 4)\"")
        );
        // 縦横の比が違う
        let skew = bake(
            "<svg width=\"1840\" height=\"600\" viewBox=\"0 0 460 300\"><rect/></svg>",
            &dot,
        )
        .unwrap();
        assert_eq!(skew.warnings.len(), 1, "{:?}", skew.warnings);
        assert!(
            skew.warnings[0]
                .starts_with("節の大きさ 460x300 と SVG の大きさ 1840x600 の縦横の比が違う"),
            "{:?}",
            skew.warnings
        );
        assert!(skew.svg.starts_with("<svg width=\"1840\" height=\"600\""));
        // 節の width・height は JSON の数だけを読む (mod の sizeOr と同じく、数の字は 520x300 とみる)
        let text_size = json!({ "type": "image", "width": "460", "height": "300", "marks": [{ "kind": "pulse", "x": 10, "y": 10, "w": 50, "h": 30 }] });
        let by_text = bake(&svg460x300(), &text_size).unwrap();
        assert!(
            by_text.warnings[0]
                .contains("節の大きさ 520x300 と SVG の大きさ 460x300 の縦横の比が違う"),
            "{:?}",
            by_text.warnings
        );
    }

    #[test]
    fn small_texts_are_reported_in_shown_px() {
        let sec = section(json!([]));
        let svg = "<svg width=\"1840\" height=\"1200\" viewBox=\"0 0 460 300\"><!-- <text font-size=\"2\">コメントの中</text> --><g font-size=\"8\"><text x=\"1\" y=\"2\">親の字</text></g><text font-size=\"10\">ちょうど</text><text style=\"fill: #fff; font-size: 5.2px\">とても小さい字で書いた長い行の字</text><text font-size=\"9\">a<tspan font-weight=\"700\">b</tspan>c</text><text font-size=\"1em\">em は見ない</text></svg>";
        let w = bake(svg, &sec).unwrap().warnings;
        assert_eq!(
            w,
            vec![
                "字が小さい: <g> の font-size 8 (10 px 以上にする。panel-figures.md の「大きさと字」)".to_owned(),
                "字が小さい: 「とても小さい字で書いた長…」は font-size 5.2 (10 px 以上にする。panel-figures.md の「大きさと字」)".to_owned(),
                "字が小さい: 「abc」は font-size 9 (10 px 以上にする。panel-figures.md の「大きさと字」)".to_owned(),
            ]
        );
        // viewBox が表に出る大きさより大きい図は、表に出る px に直して比べる (font-size 16 が 8 px)
        let w = bake(
            "<svg width=\"1840\" height=\"1200\" viewBox=\"0 0 920 600\"><text font-size=\"16\">a</text><text font-size=\"20\">b</text><text font-size=\"1\">c</text><text font-size=\"2\">d</text><text font-size=\"3\">e</text></svg>",
            &sec,
        )
        .unwrap()
        .warnings;
        assert_eq!(w.len(), 4, "{w:?}");
        assert_eq!(
            w[0],
            "字が小さい: 「a」は font-size 16。表に出る図で 8 px (10 px 以上にする。panel-figures.md の「大きさと字」)"
        );
        assert_eq!(w[3], "字が小さい: ほかにも 1 か所 (10 px 以上にする)");
        // 雛形はどれも 10 px 以上
        for name in [
            "act.svg",
            "route.svg",
            "compare.svg",
            "mini-flow.svg",
            "mini-before-after.svg",
            "mini-branch.svg",
        ] {
            assert!(small_texts(&template(name), 1.0).is_empty(), "{name}");
        }
    }

    /// marks は図の箱と線に重ねる: 点滅の枠は同じ箱の rect に、流れる点は 1 本の線の上に、横か縦で 40〜60 px に置く。
    #[test]
    fn marks_off_the_figure_are_reported() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="1840" height="1200" viewBox="0 0 460 300">
  <rect x="0" y="0" width="460" height="300" fill="#1e2228"/>
  <rect x="140" y="14" width="180" height="70" rx="8" stroke="#e5c07b"/>
  <line x1="128" y1="152" x2="332" y2="152" stroke="#5c6370"/>
  <line x1="10" y1="10" x2="60" y2="60" stroke="#5c6370"/>
</svg>"##;
        let at = |marks: Value| -> Vec<String> {
            let b = bake(
                svg,
                &json!({"type": "image", "width": 460, "height": 300, "marks": marks}),
            )
            .unwrap();
            b.warnings
        };
        let pulse = |x: f64, radius: Value, color: &str| json!([{"kind": "pulse", "x": x, "y": 14, "w": 180, "h": 70, "radius": radius, "color": color}]);
        assert!(at(pulse(140.0, json!(8), "#e5c07b")).is_empty());
        // radius を省けば mod は 8
        assert!(at(pulse(140.0, Value::Null, "#e5c07b")).is_empty());
        assert_eq!(
            at(pulse(141.0, json!(8), "#e5c07b")),
            ["marks[0] (pulse): 141,14 180x70 と同じ位置と大きさの rect が無い (図の箱に合わせる)"]
        );
        assert_eq!(
            at(pulse(140.0, json!(6), "#e5c07b")),
            ["marks[0] (pulse): radius (6) が rect の rx (8) と違う"]
        );
        assert_eq!(
            at(pulse(140.0, json!(8), "#61afef")),
            ["marks[0] (pulse): color (#61afef) が rect の枠の色 (#e5c07b) と違う"]
        );
        let flow = |x1: f64, y1: f64, x2: f64, y2: f64| json!([{"kind": "flow", "x1": x1, "y1": y1, "x2": x2, "y2": y2, "speed": 32, "color": "#61afef"}]);
        assert!(at(flow(128.0, 152.0, 170.0, 152.0)).is_empty());
        assert_eq!(
            at(flow(128.0, 150.0, 170.0, 150.0)),
            ["marks[0] (flow): 128,150 -> 170,150 が図の線の上に無い"]
        );
        assert_eq!(
            at(flow(128.0, 152.0, 228.0, 152.0)),
            ["marks[0] (flow): 100 px (60 px までに割って並べる)"]
        );
        assert_eq!(
            at(flow(128.0, 152.0, 158.0, 152.0)),
            ["marks[0] (flow): 30 px (箱の間を 40 px 以上にする)"]
        );
        assert_eq!(
            at(flow(10.0, 10.0, 45.0, 45.0)),
            ["marks[0] (flow): 斜め (横と縦の線に分ける)"]
        );
        // color を書かない印は、mod が描く既定の色で比べる
        assert_eq!(
            at(json!([{"kind": "pulse", "x": 140, "y": 14, "w": 180, "h": 70}])),
            ["marks[0] (pulse): color (既定の #61afef) が rect の枠の色 (#e5c07b) と違う"]
        );
    }

    /// 重なった箱はどれかに合えばよく、枠の色を rect 自身に書いていない箱は色を比べない。座標を読めない形 (transform・path の線) のある図では、
    /// 合わない印を誤り (warnings) と言い切らず、note にする。
    #[test]
    fn marks_that_cannot_be_compared_are_only_noted() {
        let at = |body: &str, marks: Value| -> (Vec<String>, Vec<String>) {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="1840" height="1200" viewBox="0 0 460 300">{body}</svg>"##
            );
            let section = json!({"type": "image", "width": 460, "height": 300, "marks": marks});
            let b = bake(&svg, &section).unwrap();
            (b.warnings, b.notes)
        };
        let pulse = json!([{"kind": "pulse", "x": 140, "y": 14, "w": 180, "h": 70, "radius": 8, "color": "#e5c07b"}]);
        let flow = json!([{"kind": "flow", "x1": 128, "y1": 152, "x2": 170, "y2": 152, "speed": 32, "color": "#61afef"}]);
        let quiet = |(w, n): (Vec<String>, Vec<String>)| w.is_empty() && n.is_empty();
        // 影の rect と枠の rect が重なる
        assert!(quiet(at(
            r##"<rect x="140" y="14" width="180" height="70" rx="8" stroke="none"/><rect x="140" y="14" width="180" height="70" rx="8" stroke="#e5c07b"/>"##,
            pulse.clone()
        )));
        // 枠の色は親の g にある
        assert!(quiet(at(
            r##"<g stroke="#e5c07b"><rect x="140" y="14" width="180" height="70" rx="8"/></g>"##,
            pulse.clone()
        )));
        for (body, marks) in [
            (
                r##"<g transform="translate(140 14)"><rect x="0" y="0" width="180" height="70" rx="8" stroke="#e5c07b"/></g>"##,
                pulse,
            ),
            (
                r##"<path d="M128 152 H332" fill="none" stroke="#5c6370"/>"##,
                flow.clone(),
            ),
        ] {
            let (w, n) = at(body, marks);
            assert!(w.is_empty(), "{body}: {w:?}");
            assert!(
                n.len() == 1 && n[0].contains("見た目で確かめる"),
                "{body}: {n:?}"
            );
        }
        // 矢じり (塗った path) は線とみない
        let (w, _) = at(
            r##"<defs><marker id="a"><path d="M0 0 L8 4 L0 8 z" fill="#5c6370"/></marker></defs><line x1="10" y1="10" x2="60" y2="10"/>"##,
            flow,
        );
        assert_eq!(
            w,
            ["marks[0] (flow): 128,152 -> 170,152 が図の線の上に無い"]
        );
    }

    /// viewBox が節と違う大きさの図でも、marks (節の大きさの px) を viewBox に写して比べる。
    #[test]
    fn marks_are_compared_in_the_units_of_the_section() {
        let bake_at = |view_box: &str, marks: Value| -> Vec<String> {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="1840" height="1200" viewBox="{view_box}">
  <rect x="70" y="7" width="90" height="35" rx="4" stroke="#e5c07b"/>
  <line x1="64" y1="76" x2="166" y2="76" stroke="#5c6370"/>
</svg>"##
            );
            let section = json!({"type": "image", "width": 460, "height": 300, "marks": marks});
            bake(&svg, &section).unwrap().warnings
        };
        let on = json!([
            {"kind": "pulse", "x": 140, "y": 14, "w": 180, "h": 70, "radius": 8, "color": "#e5c07b"},
            {"kind": "flow", "x1": 128, "y1": 152, "x2": 170, "y2": 152, "speed": 32, "color": "#61afef"}
        ]);
        assert!(bake_at("0 0 230 150", on.clone()).is_empty());
        // viewBox の数のまま書いた marks は、panel では半分の所に出る
        assert_eq!(
            bake_at(
                "0 0 230 150",
                json!([{"kind": "pulse", "x": 70, "y": 7, "w": 90, "h": 35, "radius": 4, "color": "#e5c07b"}])
            ),
            ["marks[0] (pulse): 70,7 90x35 と同じ位置と大きさの rect が無い (図の箱に合わせる)"]
        );
        // 縦横の比が節と違う viewBox は、それだけを知らせる (marks の位置は比べられない)
        assert_eq!(
            bake_at("0 0 230 100", on),
            [
                "SVG の viewBox の大きさ 230x100 と節の大きさ 460x300 の縦横の比が違う (viewBox を 0 0 460 300 にして、その単位で描く。panel-figures.md の「細かさ」)"
            ]
        );
    }

    #[test]
    fn minis_are_checked_and_copied_at_the_shown_size() {
        for name in ["mini-flow.svg", "mini-before-after.svg", "mini-branch.svg"] {
            let (copy, warnings) = copy_mini(&template(name)).unwrap();
            assert!(warnings.is_empty(), "{name}: {warnings:?}");
            assert_eq!(copy, at_shown_size(&template(name), (200, 80), 4), "{name}");
        }
        // 前の決まり (200x80 の根) で、字が小さく、箱と字を詰めたミニ絵
        let mut crowded = String::from(
            "<svg width=\"200\" height=\"80\" viewBox=\"0 0 200 80\"><rect width=\"200\" height=\"80\"/>",
        );
        for i in 0..4 {
            let _ = write!(
                crowded,
                "<rect x=\"{}\" y=\"4\" width=\"40\" height=\"30\"/><text font-size=\"4.5\">a{i}</text><text font-size=\"10\">b{i}</text>",
                i * 48
            );
        }
        crowded.push_str("</svg>");
        let (copy, w) = copy_mini(&crowded).unwrap();
        assert_eq!(copy, crowded, "根が表に出る大きさと同じなら書き換えない");
        assert_eq!(w.len(), 7, "{w:?}");
        assert_eq!(
            w[0],
            "SVG の大きさ 200x80 はミニ絵の大きさ 200x80 の 1 倍で、panel で粗く出る (width・height を 800x320、viewBox を 0 0 200 80 にして載せ直す。panel-figures.md の「細かさ」)"
        );
        assert!(
            w[1].starts_with("字が小さい: 「a0」は font-size 4.5 ("),
            "{w:?}"
        );
        assert_eq!(w[4], "字が小さい: ほかにも 1 か所 (10 px 以上にする)");
        assert_eq!(
            w[5],
            "箱 (rect) が 4 つ (ミニ絵は 3 つと矢印まで。多ければ image の節の図にする。panel-figures.md の「ミニ絵」)"
        );
        assert_eq!(
            w[6],
            "字の行 (text) が 8 行 (ミニ絵は 6 行まで。箱ごとに 2 行まで。panel-figures.md の「ミニ絵」)"
        );
        // 根を 4 倍にした写し (ハブの当座の -x4) は通る。それより小さい (2 倍) と粗いと知らせる
        let x4 = "<svg width=\"800\" height=\"320\" viewBox=\"0 0 200 80\"><rect width=\"200\" height=\"80\"/><text font-size=\"11\">a</text></svg>";
        let (copy, w) = copy_mini(x4).unwrap();
        assert!(w.is_empty(), "{w:?}");
        assert!(copy.starts_with("<svg width=\"200\" height=\"80\" viewBox=\"0 0 200 80\">"));
        let (_, w) = copy_mini(&x4.replace(
            "width=\"800\" height=\"320\"",
            "width=\"400\" height=\"160\"",
        ))
        .unwrap();
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(
            w[0].starts_with(
                "SVG の大きさ 400x160 はミニ絵の大きさ 200x80 の 2 倍で、panel で粗く出る"
            ),
            "{w:?}"
        );
        assert!(copy_mini("<html/>").unwrap_err().contains("<svg>"));
    }

    #[test]
    fn broken_svg_is_refused() {
        let s = section(json!([]));
        assert!(bake("<html></html>", &s).unwrap_err().contains("<svg>"));
        assert!(
            bake("<svg width=\"1\">", &s)
                .unwrap_err()
                .contains("</svg>")
        );
        // <svgfoo は svg の始まりではない
        assert!(bake("<svgfoo></svg>", &s).is_err());
    }

    #[test]
    fn root_attributes() {
        let r = svg_root("<?xml version=\"1.0\"?>\n<svg xmlns='http://www.w3.org/2000/svg'\n  data-width=\"9\" width = '460' height=\"300px\" viewBox=\"0,0 460 300\">").unwrap();
        assert_eq!(
            r,
            Root {
                width: Some(460.0),
                height: Some(300.0),
                view_box: Some([0.0, 0.0, 460.0, 300.0])
            }
        );
        assert_eq!(svg_root("<svg>").unwrap().width, None);
    }

    #[test]
    fn caption_has_the_time_and_is_safe_in_quotes() {
        let now = jst();
        let s = json!({ "title": "R1 中継を通して承認する (① ②)", "caption": "私が端末 A から `ssh` を打つ \"$HOME\" 'x' C:\\a" });
        assert_eq!(
            caption(&s, "ABC-1/r1.svg", &now),
            "2026/11/23 22:40 の panel の図: R1 中継を通して承認する (① ②) — 私が端末 A から ssh を打つ ＂＄HOME＂ ＇x＇ C:＼a"
        );
        // PowerShell が引用符として読む字 (‘ ’ ‚ ‛ と “ ” „) も全角の引用符にする
        assert_eq!(
            quote_safe("Claude’s ‘plan’ ‚x‛ “a” „b"),
            "Claude＇s ＇plan＇ ＇x＇ ＂a＂ ＂b"
        );
        assert_eq!(
            caption(&json!({ "caption": "" }), "ABC-1/r1-approve.svg", &now),
            "2026/11/23 22:40 の panel の図: r1-approve"
        );
    }

    #[test]
    fn src_is_read_from_the_panel_folder_then_the_media_folder() {
        let dir = std::env::temp_dir().join(format!("pjp-bake-src-{}", std::process::id()));
        let panel_dir = dir.join("hub-panel");
        std::fs::create_dir_all(panel_dir.join("fig")).unwrap();
        std::fs::write(panel_dir.join("fig").join("x.svg"), "<svg/>").unwrap();
        let home = Path::new("/h");
        // 正本の形 (panel.json のフォルダからの相対パス)
        assert_eq!(
            figure_path(&panel_dir, home, "fig/x.svg").unwrap(),
            panel_dir.join("fig").join("x.svg")
        );
        // 前の形 (pjp-hub-panel-media/ から。mods/ は home から)
        assert_eq!(
            figure_path(&panel_dir, home, "ABC-1/x.svg").unwrap(),
            Path::new("/h").join(MEDIA).join("ABC-1").join("x.svg")
        );
        assert_eq!(
            figure_path(&panel_dir, home, "mods/pjp-hub-panel/ring.svg").unwrap(),
            Path::new("/h")
                .join("mods")
                .join("pjp-hub-panel")
                .join("ring.svg")
        );
        for bad in [
            "",
            "/abs/x.svg",
            r"C:\x.svg",
            "../x.svg",
            "a/../../x.svg",
            "https://e.com/x.svg",
        ] {
            assert!(figure_path(&panel_dir, home, bad).is_err(), "{bad}");
        }
        assert_eq!(file_name("ABC-1/x.svg").as_deref(), Some("x.svg"));
        assert_eq!(file_name("ABC-1/"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mini_lines_are_found_with_their_heading() {
        let sections: Vec<Value> = serde_json::from_str::<Value>(&template("sections.json"))
            .unwrap()["sections"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(
            find_mini(&sections, "fig/mini-before-after.svg"),
            Some((
                Some("見出しの項目 (前と後)".to_owned()),
                "前と後の説明".to_owned()
            ))
        );
        assert_eq!(find_mini(&sections, "fig/mini-none.svg"), None);
        // Q&A の答えの中のミニ絵と、見出しの無い絵・コードの中の絵の行。字下げした詳細の太字は見出しにしない
        let qa = vec![json!({ "type": "qa", "id": "qa", "items": [
            { "id": "qa-1", "a": "```\n![コード](T/mini-a.svg)\n```\n![見出しなし](T/mini-b.svg)\n- **畳み方**\n  - **詳細の太字**\n  ![畳む前と後](T/mini-a.svg)" }
        ] })];
        assert_eq!(
            find_mini(&qa, "T/mini-a.svg"),
            Some((Some("畳み方".to_owned()), "畳む前と後".to_owned()))
        );
        assert_eq!(
            find_mini(&qa, "T/mini-b.svg"),
            Some((None, "見出しなし".to_owned()))
        );
        // メモの詳細の中のミニ絵 (ネストされた children の detail も含む)
        let memo = vec![json!({ "type": "memo", "id": "memo", "items": [
            {
                "id": "memo-1",
                "label": "x",
                "detail": "- **置き場所**\n  ![置き場所の図](T/mini-a.svg)",
                "children": [
                    {
                        "id": "memo-1-1",
                        "label": "手順 1",
                        "detail": "- **手順の図**\n  ![子メモの図](T/mini-child.svg)"
                    }
                ]
            }
        ] })];
        assert_eq!(
            find_mini(&memo, "T/mini-a.svg"),
            Some((Some("置き場所".to_owned()), "置き場所の図".to_owned()))
        );
        assert_eq!(
            find_mini(&memo, "T/mini-child.svg"),
            Some((Some("手順の図".to_owned()), "子メモの図".to_owned()))
        );
        // コードの囲みは mod の FENCE と同じ: 閉じは同じ字で同じ長さ以上、4 つ以上字下げした ``` は囲みでない
        let fenced = vec![json!({ "type": "markdown", "id": "m", "text":
            "````\n```\n![中](T/mini-in.svg)\n~~~\n````\n    ```\n- **後**\n  ![外](T/mini-out.svg)" })];
        assert_eq!(find_mini(&fenced, "T/mini-in.svg"), None);
        assert_eq!(
            find_mini(&fenced, "T/mini-out.svg"),
            Some((Some("後".to_owned()), "外".to_owned()))
        );
        // 後ろに字が続く行・パスに空白のある行は絵の行でない。説明は空でもよい (mod の MINI_LINE)
        assert_eq!(figures::mini_line("![a](T/x.svg) 続き"), None);
        assert_eq!(figures::mini_line("![a](T/x y.svg)"), None);
        assert_eq!(figures::mini_line("\t![](T/x.svg) "), Some(("", "T/x.svg")));
        assert_eq!(
            heading_item("* **見出し** の続き").as_deref(),
            Some("見出し")
        );
        assert_eq!(heading_item("  - **詳細**"), None);
        assert_eq!(heading_item("- 太字でない"), None);
    }

    #[test]
    fn out_dirs_inside_a_dir_are_found() {
        let p = Path::new("/a/b");
        assert!(inside(Path::new("/a/b"), p));
        assert!(inside(Path::new("/a/b/c/d"), p));
        assert!(!inside(Path::new("/a/bc"), p));
        assert!(!inside(Path::new("/a"), p));
    }

    #[test]
    fn mini_caption_has_the_heading_and_the_description() {
        let now = jst();
        assert_eq!(
            mini_caption(Some("畳み方"), "畳む前と後 `x`", &now),
            "2026/11/23 22:40 の panel のミニ絵: 畳み方 — 畳む前と後 x"
        );
        assert_eq!(
            mini_caption(None, "流れ", &now),
            "2026/11/23 22:40 の panel のミニ絵: 流れ"
        );
        assert_eq!(
            mini_caption(Some("畳み方"), "", &now),
            "2026/11/23 22:40 の panel のミニ絵: 畳み方"
        );
    }
}
