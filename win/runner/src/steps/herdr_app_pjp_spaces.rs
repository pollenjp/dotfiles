//! herdr-app-pjp-spaces (order 98): dotfiles の herdr-app の mod `pjp-spaces` を herdr-app の home の `mods\pjp-spaces\` へ置き、同梱の
//! layout `main` を写した自分の layout `pjp-main` の spaces の block を pjp-spaces に替える。pjp-spaces は herdr-app の spaces の mod を写し、
//! space の行の 2 行目にハブと子の印 (🌱・🌳[N]・🔄・👀・🗑️・↑ TKT-n) を足したもの (claude-skills の spec
//! `docs/superpowers/specs/2026-11-15-windows-herdr-app-hc-design.md` の §7.5・§9 の W2-4。dotfiles に移した経緯は dotfiles-private の ADR 124)。
//! あわせて、sidebar の spaces と agents を縦に並べる `sidebar-lists` を stack にし、dotfiles の mod `pjp-sidebar-tabs` のアイコンのタブで
//! Spaces と Agents を切り替える形にする。Linux の herdr-app には、同じ決まりを setup の手順 bootstrap-herdr-app
//! (`nix/scripts/bootstrap-herdr-app.sh`。`dotfiles.herdrApp.hub.enable` のホストだけ) が置く。ここを直したら、そちらも同じに直す (試験の
//! `matches_bash` が突き合わせる)。
//!
//! - mod の元は dotfiles の `win/herdr-app/mods/pjp-spaces/` (main.js・mod.json)。写した元の herdr-app の同梱の spaces は
//!   `win/herdr-app/upstream/spaces/` (herdr-app を上げたときに元との差を取り込む 3-way の元。runner は置かない)。claude-skills の clone は
//!   使わない (pjpPrivateRepos が off のハブのホストでも置く)。herdr-app-mods はこの mod を配らない (置くのはこの手順だけで、herdrHub のホストだけ)
//! - 置き方は herdr-app-mods と同じ記録つきのコピー (herdr-app が書くファイルと名前が `.` で始まるものは配らない。元から消えたファイルは記録
//!   どおりなら消す。mod.json を先に置く)。前の手順 (元は claude-skills の clone) が置いたものと記録 (置き先のパスと sha256) はそのまま引き継ぐ:
//!   置き先の中身が今の元と同じなら記録だけ、記録どおりの前の写しは上書き、手で直したものは衝突 (`--force` で上書き)
//! - repo に mod が無ければ (clone が壊れている) 何もしない。置いた後で repo から無くなったら、置いたものには触らずに知らせる (layout が mod を
//!   指しているので、片付けると sidebar が壊れる)
//! - mod.json の place が none でない mod は置かない (herdr-app は初めて見た mod を、place に従って表示中の layout へ差し込む)。同梱の main が
//!   無ければ (herdr-app をまだ起こしていない) mod も置かない
//! - layout は `layouts\pjp-main.json`。無く、作った記録も無いときだけ、apply が `herdr-app do layout.clone {"name":"main","as":"pjp-main"}` を
//!   打つ。clone は main と clicks (sidebar の幅など。`layouts\.state\`) を写して `cloned_from` を残し、表示を pjp-main に替える (画面が替わる)。
//!   続けて spaces を指す block を pjp-spaces に替えて書く。表示が main でなければ作らない (ユーザーの選んだ layout を替えない)
//! - spaces を指す block は、同梱の main の版で 2 つの形がある。herdr-app 0.1.18 までは content.mod が spaces で、mod の名前だけを替える
//!   (props などはそのまま)。0.1.19 からは mod sheet-side が sidebar を props.part ごとに描き (top・spaces・agents・foot)、content.mod が
//!   sheet-side で props.part が spaces (part が無くても sheet-side は spaces を描く) の block の mod を pjp-spaces に替え、props の part を
//!   外す。pjp-spaces は 0.1.18 の同梱の spaces の写しで (0.1.20 の同梱の spaces も同じ中身)、元の spaces は 0.1.19 からも自分の layout から
//!   使える mod として同梱に残る (0.1.20 の AGENTS.md)。sheet-side のほかの部分 (sidebar-top・agents・sidebar-footer) は main のまま
//! - 作った後は、今の main に同じ差し替えをした形 (cloned_from は今のファイルのまま) を持つ。main が変わったら (herdr-app を上げた) check が
//!   変わった node を出し、apply が書き直す。spaces を pjp-spaces に替えると今の形になるファイル (人が clone し直した・保存し直した) は、記録に
//!   よらず引き取る。ほかの違う中身 (手で直した) は衝突で残す (`--force` で上書き)。clicks には触らない
//! - 表示を替えるのは、初めて作るときの clone の 1 回だけ。作った pjp-main が無くなったら (逃げ道のキー ctrl-alt-shift-escape が退けた・手で
//!   外した)、mod も layout も置かない (外したままにする)。戻すのは人 (main を clone し直すか、退けたファイルの名前を戻す)。`--force` では戻さない
//!   (ほかの手順の衝突を解く `dotfiles apply --force` で、表示を替えない)
//! - layout を書かなかった実行で、herdr-app が layout を読めなかった理由のファイルがあれば ※ で添える
//! - herdr-app に打つのは `herdr-app do layout.clone` だけ (止めない・立て直さない)。表示中の layout は `shared.json` の `layout` で読む
//! - タブ: herdr-app の home に `mods\pjp-sidebar-tabs\` が置けている (main.js があり、mod.json の place が none) ときだけ、`sidebar-lists`
//!   (spaces と agents を子に持つ column) を stack にする (type を stack に、active は spaces、header は mod pjp-sidebar-tabs (props の stack に
//!   sidebar-lists)、子はそのまま)。置くのは herdr-app-mods (dotfiles の `win/herdr-app/mods/`。同じ order 98 で、名前の辞書順でこの手順より
//!   先に流れる)。置けていなければ column のまま ※ でわけを添える (layout から無い mod を指すと sidebar が壊れる)。前に作った pjp-main も、
//!   次の apply でタブにする・column に戻す (記録どおりなら書き直し、column の形のままのものは引き取る)。タブにするとき、main に sidebar-lists
//!   が無ければ (herdr-app の形が変わった) pjp-main は前のまま ⚠
//! - ConvTree: タブにするとき、herdr-app の home に `mods\pjp-convo-tree\` が置けていれば (main.js があり、mod.json の place が none。置くのは
//!   herdr-app-mods)、`sidebar-lists` の子の頭に ConvTree の block (id は convo、content.mod は pjp-convo-tree。大きさなどの欄は spaces の block を
//!   写す) を足し、active を convo にする (一番左の、既定で開くタブ)。置けていなければ ※ でわけを添える。前に作った pjp-main も、記録どおりなら次の
//!   apply で足す・外す (dotfiles-private の docs/adr/144_win_herdr_app_convo_tree_*)
//! - MQ サイドバー: タブにするとき、herdr-app の home に `mods\pjp-mq-sidebar\` が置けていれば (main.js があり、mod.json の place が none。置くのは
//!   herdr-app-mods)、`sidebar-lists` の `convo` の右 (`convo` が無ければ先頭) に MQ の block (id は mq、content.mod は pjp-mq-sidebar。大きさなどの
//!   欄は spaces の block を写す) を足す (`active` は変えない)。置けていなければ ※ でわけを添える (dotfiles-private の
//!   docs/adr/195_pjp_mq_worker_dir_and_herdr_mq_sidebar_*)
//! - 要判断トレイ: タブにするとき、herdr-app の home に `mods\pjp-attention-tray\` が置けていれば (main.js があり、mod.json の place が none。置くのは
//!   herdr-app-mods)、`sidebar` column の `sidebar-lists` 直下 (`sidebar-footer` 直上) に要判断トレイの block (id は `sidebar-attention`、
//!   初期 `hidden: true`、`size: { px: 68 }`、`content: { mod: "pjp-attention-tray" }`) を足す。0 件時は `pjp-sidebar-tabs` が `layout.hide` で
//!   縦幅 0px に保ち、1 件以上で `layout.show` + `layout.resize` で自動表示・伸縮する。置けていなければ ※ でわけを添える (dotfiles-private の
//!   docs/adr/196_*)
//! - 履歴ナビゲーション: タブの有無によらず、herdr-app の home に `mods\pjp-nav-history\` が置けていれば (main.js があり、mod.json の place が none。
//!   置くのは herdr-app-mods)、`work` 末尾の既存 8px 空行 `work-bottom` の子に透明・無枠の block (id は `nav-history`、`content: { mod: "pjp-nav-history" }`)
//!   を足す (旧版 main.json で `work-bottom` が無い場合は `work` column 末尾に `size: { px: 0 }` で足す)。サイドバーの外に常時マウントされるため、
//!   サイドバー完全非表示 (`Ctrl+Shift+B`) 時も見た目変化 0px のままマウスサイドボタン (back/forward) で Space 履歴を戻る・進むできる。
//!   置けていなければ ※ でわけを添える (dotfiles-private の docs/superpowers/specs/2026-12-30-herdr-nav-history-design.md)
//! - タブの選んだ子は herdr-app が clicks (`layouts\.state\`) に残す。runner はファイルの active をいつも同じ値 (ConvTree があれば convo、
//!   無ければ spaces) にし (子の並びが替わっても)、clicks に触らない。herdr-app はファイルの active が前と同じなら clicks の active を残すので、
//!   main が変わって書き直しても MQ タブを増減してもユーザーが選んだタブが残る (herdr-app 0.1.16 の src/layout_sync.rs の forget_edited)。ConvTree を
//!   足した・外した apply では active が替わるので、clicks の選んだ子は捨てられ、ファイルの active (ConvTree・Spaces) から始まる
//!
//! 記録は `%LOCALAPPDATA%\dotfiles\state\herdr-app-pjp-spaces.deployed.json` (mod のファイルと layout の sha256)。layout の記録は home の綴りの
//! 違い (`/` と `\`・Windows の大文字小文字) を見ずに引く。dotfiles-private の docs/adr/072_win_herdr_app_pjp_spaces_*。タブは
//! docs/adr/106_win_herdr_app_sidebar_tabs_*。0.1.19 からの main (sheet-side) の差し替えは docs/adr/162_win_herdr_app_sheet_side_spaces_*。

use super::herdr_app_mods::{Keep, MODS, app_home, copy_mod, list_mod, prune};
use super::linker::{Linker, Source};
use super::tool_skill::{HERDR_APP_OFFICIAL, locate};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok_with_record};
use crate::context::Ctx;
use crate::fsutil;
use crate::ojson::OValue;
use crate::process::CommandSpec;
use crate::record::Records;
use crate::report::Kind;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// mod の名前 (元 (dotfiles の `win/herdr-app/mods/` の下) と置き先のフォルダの名前。layout の content.mod)
pub const MOD: &str = "pjp-spaces";
/// mod の写した元の herdr-app の同梱の spaces (dotfiles の repo の中。`/` 区切り)。herdr-app を上げたときの 3-way の元で、runner は置かない
pub const UPSTREAM: &str = "win/herdr-app/upstream/spaces";
/// 写す元の同梱の layout
pub const BASE: &str = "main";
/// 差し替える同梱の mod (herdr-app 0.1.18 までの同梱の main の sidebar の Spaces)
pub const SHIPPED: &str = "spaces";
/// herdr-app 0.1.19 からの同梱の main の sidebar を描く mod。props.part で描く部分 (top・spaces・agents・foot) を受ける
pub const SIDE: &str = "sheet-side";
/// SIDE の部分のうち、pjp-spaces に替える部分 (props.part)。SIDE は part が無いときもこの部分を描く
pub const SIDE_PART: &str = "spaces";
/// 自分の layout の名前 (`layouts\<名前>.json`)
pub const LAYOUT: &str = "pjp-main";
/// 記録 (`%LOCALAPPDATA%\dotfiles\state\` の下)
pub const RECORD_FILE: &str = "herdr-app-pjp-spaces.deployed.json";
/// タブで切り替える node (同梱の main の sidebar の、spaces と agents を縦に並べる column)。stack にして header に TABS を置く
pub const LISTS: &str = "sidebar-lists";
/// sidebar-lists の上端に Spaces と Agents のタブを描く mod (dotfiles の `win/herdr-app/mods/pjp-sidebar-tabs/`。herdr-app-mods が置く)
pub const TABS: &str = "pjp-sidebar-tabs";
/// タブで切り替える子 (sidebar-lists の子の id)。ConvTree を足さないときは、最初の子を、ファイルに書く stack の active にする
pub const TAB_CHILDREN: [&str; 2] = ["spaces", "agents"];
/// ConvTree のタブの mod (dotfiles の `win/herdr-app/mods/pjp-convo-tree/`。herdr-app-mods が置く)。置けていれば sidebar-lists の一番左の子にして
/// active にする
pub const TREE: &str = "pjp-convo-tree";
/// ConvTree のタブの子の id (sidebar-lists の子)
pub const TREE_CHILD: &str = "convo";
/// MQ サイドバーのタブの mod (dotfiles の `win/herdr-app/mods/pjp-mq-sidebar/`。herdr-app-mods が置く)。置けていれば sidebar-lists の convo の右
/// (convo が無ければ先頭) に足す
pub const MQ: &str = "pjp-mq-sidebar";
/// MQ サイドバーのタブの子の id (sidebar-lists の子)
pub const MQ_CHILD: &str = "mq";
/// サイドバー全体の column の id (同梱の main の sidebar)。要判断トレイ (ATTENTION_NODE) を sidebar-lists の直下に挿入する親
pub const SIDEBAR: &str = "sidebar";
/// 全サイドバー共通「要判断」トレイの mod (dotfiles の `win/herdr-app/mods/pjp-attention-tray/`。herdr-app-mods が置く)。置けていれば
/// sidebar の sidebar-lists 直下 (sidebar-footer 直上) に初期 hidden: true で足す
pub const ATTENTION: &str = "pjp-attention-tray";
// dotfiles-ref.LINT.IfChange(attention-node-id)
/// 全サイドバー共通「要判断」トレイのブロック id (sidebar の子)
pub const ATTENTION_NODE: &str = "sidebar-attention";
// dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-herdr-app.sh:attention-node-id, win/herdr-app/mods/pjp-attention-tray/attention.js:attention-node-id, win/herdr-app/mods/pjp-sidebar-tabs/attention.js:attention-node-id)
/// 履歴ナビゲーション mod を差し込む既存の余白コンテナの id (同梱の main (0.1.19+) の work 末尾にある 8px 空行)
pub const WORK_BOTTOM: &str = "work-bottom";
/// 旧版 main (work-bottom 不在) で 0px フォールバックブロックを末尾に足す column の id
pub const WORK: &str = "work";
/// マウスサイドボタン (back/forward) の Space 履歴ナビゲーション mod (dotfiles の `win/herdr-app/mods/pjp-nav-history/`。
/// herdr-app-mods が置く)。置けていれば work-bottom (無ければ work 末尾に 0px) に常駐配置する
pub const NAV_HISTORY: &str = "pjp-nav-history";
// dotfiles-ref.LINT.IfChange(nav-history-node-id)
/// 履歴ナビゲーション mod のブロック id (work-bottom または work の子)
pub const NAV_HISTORY_NODE: &str = "nav-history";
// dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-herdr-app.sh:nav-history-node-id)
/// 要判断トレイの初期高さ (px。1 件表示時の高さ。ファイル上は hidden: true で 0px 非表示)
const ATTENTION_INITIAL_PX: u32 = 68;
/// タブの帯の高さ (px。herdr-app の header の既定は 30)
const TABS_HEIGHT: u32 = 36;
/// herdr-app do の待ちの上限
const DO_SECS: u64 = 60;
/// clone の後、herdr-app が layout のファイルを書き終えるのを待つ上限
const CLONE_WAIT: Duration = if cfg!(test) {
    Duration::from_millis(200)
} else {
    Duration::from_secs(10)
};

pub struct HerdrAppPjpSpaces;

impl Step for HerdrAppPjpSpaces {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "herdr-app-pjp-spaces",
            // herdr-app を入れる手順 (97) の後。dotfiles の mod を置く herdr-app-mods と並べる
            order: 98,
            title: "dotfiles の herdr-app の mod pjp-spaces を置き、main を写した layout pjp-main の spaces を pjp-spaces に替え、sidebar の Spaces と Agents をタブ (pjp-sidebar-tabs) で切り替える形にする",
            // 印はハブの道具 (pjp child・pjp mark) が付ける label を読む。ハブの手順 (hc-hub) と同じ switch (windowsHerdr だけのホストには置かない)
            gate: Gate::Tool("herdrHub"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let root = ctx.repo_path(MODS);
        let src = root.join(MOD);
        let (home, why) = app_home(ctx);
        ctx.say(format!("mod の元: {}", src.display()));
        ctx.say(format!("herdr-app の home: {} ({why})", home.display()));
        let record_path = ctx.state_dir.join(RECORD_FILE);
        let records = match Records::load(&record_path) {
            Ok(r) => r,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![
                    Outcome::new(Kind::Failed, "herdr-app-pjp-spaces の記録が壊れている").note(e),
                ];
            }
        };
        if !src.is_dir() {
            let placed = !records.keys().is_empty();
            return vec![missing_source(ctx, &src, placed)];
        }
        let layouts = home.join("layouts");
        let layout_path = layouts.join(format!("{LAYOUT}.json"));
        if record_key(&records, &layout_path).is_some() && !layout_path.exists() {
            return vec![say_out(
                ctx,
                Kind::Info,
                format!(
                    "layout {LAYOUT} は前に作ったが、今は無い (逃げ道のキー ctrl-alt-shift-escape が退けた・手で外した) ので、mod も layout も置かない (外したまま。--force でも戻さない) → 戻すなら herdr-app do layout.clone --name {BASE} --as {LAYOUT} | Out-String (表示が {LAYOUT} に替わる) の後で dotfiles apply --steps herdr-app-pjp-spaces。逃げ道のキーで退けたなら、layouts\\{LAYOUT}.json.reset-<時刻> の名前を {LAYOUT}.json に戻してもよい"
                ),
            )];
        }
        if let Err(why) = check_mod(&src) {
            return vec![say_out(ctx, Kind::Manual, why)];
        }
        let base_path = layouts.join(format!("{BASE}.json"));
        if !base_path.is_file() {
            return vec![say_out(
                ctx,
                Kind::Manual,
                format!(
                    "同梱の layout {BASE} が無い ({}。herdr-app をまだ起こしていない) → herdr-app を一度起こしてから dotfiles apply --steps herdr-app-pjp-spaces (それまで mod も置かない)",
                    base_path.display()
                ),
            )];
        }
        let m = match list_mod(&root, MOD) {
            Ok(m) => m,
            Err(why) => return vec![say_out(ctx, Kind::Failed, why)],
        };
        let mods_dir = home.join("mods");
        let source = Source {
            root,
            prev: None,
            foreign_suffix: None,
            kinds: &[],
            skip_skills: Vec::new(),
            select: None,
            origin: "clone",
            absorb: "dotfiles の win/herdr-app/mods/pjp-spaces",
            step: "herdr-app-pjp-spaces",
        };
        let mut w = Linker::new(source, mods_dir.clone(), mode, records);
        let mut keep = Keep::new();
        copy_mod(ctx, &mut w, &src, &m, &mods_dir, &mut keep);
        prune(ctx, &mut w, &mods_dir, &keep, &[]);
        let mod_ok = w.tally.errors == 0;
        let mod_records_dirty = w.records_dirty;
        w.records_dirty = false;
        let mut outcomes = w.finish(ctx, &record_path, None);
        if let Some(first) = outcomes.first_mut() {
            first.text = format!("mod {MOD}: {}", first.text);
        }
        ctx.say("");
        let mut layout = sync_layout(ctx, &mut w, &home, mod_ok);
        if mode.writes()
            && let Err(e) = w.records.save_if_changed()
        {
            let why = format!("記録を書けない: {} ({e})", record_path.display());
            layout = say_out(ctx, Kind::Failed, why);
        }
        outcomes.push(layout);
        if !mode.writes()
            && (w.records_dirty || mod_records_dirty)
            && outcomes.iter().all(|o| o.kind == Kind::Ok)
        {
            outcomes.push(super::record_update_outcome());
        }
        outcomes
    }

    fn apply_decision(&self, ctx: &Ctx, force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        skip_if_all_ok_with_record(force, check_outcomes, &ctx.state_dir.join(RECORD_FILE))
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["herdr-app", "herdr-app-mods"]
    }
}

/// 1 行出して、その行の結果にする (直すことのある行は頭に !!)。
fn say_out(ctx: &mut Ctx, kind: Kind, why: String) -> Outcome {
    if kind.needs_attention() {
        ctx.say(format!("!! {why}"));
    } else {
        ctx.say(&why);
    }
    Outcome::new(kind, why)
}

/// dotfiles の repo に mod が無いときの行 (clone が壊れている・取り出し方が違う)。置いた記録があれば、置いたものに触らないことも言う。
fn missing_source(ctx: &mut Ctx, src: &Path, placed: bool) -> Outcome {
    let keep = if placed {
        format!("。前に置いた mod と layout {LAYOUT} には触らない (layout が mod を指している)")
    } else {
        String::new()
    };
    say_out(
        ctx,
        Kind::Manual,
        format!(
            "dotfiles の clone に {MOD} が無い ({}){keep} → clone の branch と中身を確かめる (git status)。外すなら win/README.md の「herdr-app の印 (pjp-spaces)」の切り戻し",
            src.display()
        ),
    )
}

/// 置いてよい mod か: main.js があり、mod.json の place が none (herdr-app は初めて見た mod を、place に従って表示中の layout へ差し込む。
/// none なら layout が指す所にだけ出る)。
fn check_mod(src: &Path) -> Result<(), String> {
    if !src.join("main.js").is_file() {
        return Err(format!(
            "{MOD} に main.js が無い ({}) → 置かない。dotfiles の win/herdr-app/mods/{MOD} を確かめる",
            src.display()
        ));
    }
    let place = read_place(MOD, src).map_err(|why| format!("{why} → 置かない"))?;
    match place.as_deref() {
        Some("none") => Ok(()),
        other => Err(format!(
            "{MOD} の mod.json の place が none でない ({}) → 置かない (herdr-app は初めて見た mod を、place に従って表示中の layout へ差し込む)。dotfiles の win/herdr-app/mods/{MOD} を直す",
            other.unwrap_or("書いていない")
        )),
    }
}

/// mod のフォルダ `dir` の mod.json の place (書いていなければ None)。読めない・JSON でなければ、そのわけ。
fn read_place(name: &str, dir: &Path) -> Result<Option<String>, String> {
    let path = dir.join("mod.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("{name} の mod.json が読めない ({}: {e})", path.display()))?;
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{name} の mod.json が JSON として読めない ({e})"))?;
    Ok(v.get("place").and_then(|p| p.as_str()).map(str::to_string))
}

/// パスを比べる要素 (区切りの `/` と `\`・重なった区切りを見ない。Windows は大文字小文字も見ない)。
fn path_parts(p: &Path) -> Vec<String> {
    p.components()
        .map(|c| {
            let s = c.as_os_str().to_string_lossy();
            if cfg!(windows) {
                s.to_lowercase()
            } else {
                s.into_owned()
            }
        })
        .collect()
}

/// 記録の鍵のうち、`path` と同じ場所を指すもの (home を別の綴りで書いた記録も引く)。
fn record_key(records: &Records, path: &Path) -> Option<String> {
    let want = path_parts(path);
    records
        .keys()
        .into_iter()
        .find(|k| path_parts(Path::new(k)) == want)
}

/// layout の記録を今の綴りの鍵で書く (別の綴りの鍵は外す)。
fn set_record(w: &mut Linker, found: Option<&str>, key_now: &str, sha: &str) {
    if let Some(old) = found
        && old != key_now
    {
        w.records.remove(old);
    }
    w.records.set(key_now, sha);
}

/// layout `pjp-main` を揃え、その行を返す。`mod_ok` は mod を置けたか (置けなければ layout を作らない)。タブの mod (pjp-sidebar-tabs) を指して
/// よければ sidebar-lists をタブの stack にし、指せなければ column のまま ※ でわけを添える。
fn sync_layout(ctx: &mut Ctx, w: &mut Linker, home: &Path, mod_ok: bool) -> Outcome {
    let layouts = home.join("layouts");
    let base_path = layouts.join(format!("{BASE}.json"));
    let dest = layouts.join(format!("{LAYOUT}.json"));
    let label = format!("layouts/{LAYOUT}.json");
    let base = match std::fs::read_to_string(&base_path) {
        Ok(text) => match OValue::parse(&text) {
            Ok(v) => v,
            Err(e) => {
                return say_out(
                    ctx,
                    Kind::Failed,
                    format!(
                        "同梱の layout {BASE} が JSON として読めない ({}: {e})",
                        base_path.display()
                    ),
                );
            }
        },
        Err(e) => {
            return say_out(
                ctx,
                Kind::Failed,
                format!(
                    "同梱の layout {BASE} が読めない ({}: {e})",
                    base_path.display()
                ),
            );
        }
    };
    let mut wanted = base;
    if point_spaces(&mut wanted) == 0 {
        return say_out(
            ctx,
            Kind::Manual,
            format!(
                "同梱の layout {BASE} に {SHIPPED} を指す block (content.mod が {SHIPPED} か、{SIDE} で props.part が {SIDE_PART}) が無い (herdr-app の形が変わった) → {label} は前のまま。差し替える所を決め直す"
            ),
        );
    }
    let unfit = mod_unfit(home, TABS);
    let tabs = unfit.is_none();
    let tree_unfit = mod_unfit(home, TREE);
    let tree = tabs && tree_unfit.is_none();
    let mq_unfit = mod_unfit(home, MQ);
    let mq = tabs && mq_unfit.is_none();
    let attention_unfit = mod_unfit(home, ATTENTION);
    let attention = tabs && attention_unfit.is_none();
    let nav_unfit = mod_unfit(home, NAV_HISTORY);
    let nav_history = nav_unfit.is_none();
    if tabs && !stack_lists(&mut wanted, tree, mq) {
        return say_out(
            ctx,
            Kind::Manual,
            format!(
                "同梱の layout {BASE} に {LISTS} ({} を縦に並べる column) が無い (herdr-app の形が変わった) → {label} は前のまま。タブにする所を決め直す",
                TAB_CHILDREN.join(" と ")
            ),
        );
    }
    if attention && !attach_attention(&mut wanted) {
        return say_out(
            ctx,
            Kind::Manual,
            format!(
                "同梱の layout {BASE} に {SIDEBAR} ({LISTS} を子に持つ column) が無い (herdr-app の形が変わった) → {label} は前のまま。要判断トレイを置く所を決め直す"
            ),
        );
    }
    if nav_history && !attach_nav_history(&mut wanted) {
        return say_out(
            ctx,
            Kind::Manual,
            format!(
                "同梱の layout {BASE} に {WORK_BOTTOM} (または {WORK} の column) が無い (herdr-app の形が変わった) → {label} は前のまま。履歴ナビゲーション ({NAV_HISTORY_NODE}) を置く所を決め直す"
            ),
        );
    }
    let wanted = Wanted {
        layout: wanted,
        tabs,
        tree,
        mq,
        attention,
        nav_history,
    };
    let (o, stuck) = match std::fs::read(&dest) {
        Ok(bytes) => {
            let pointed = Stuck {
                tabs: points_to_tabs(&bytes),
                tree: points_to_tree(&bytes),
                mq: points_to_mq(&bytes),
                attention: points_to_attention(&bytes),
                nav_history: points_to_nav_history(&bytes),
            };
            match update_layout(ctx, w, &dest, &label, wanted, &bytes) {
                (o, _) if o.kind == Kind::Failed => (o, pointed),
                (o, wrote) => {
                    let kept = !wrote && o.kind == Kind::Manual;
                    (
                        annotate(home, o, wrote),
                        Stuck {
                            tabs: pointed.tabs && kept,
                            tree: pointed.tree && kept,
                            mq: pointed.mq && kept,
                            attention: pointed.attention && kept,
                            nav_history: pointed.nav_history && kept,
                        },
                    )
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (
            create_layout(ctx, w, home, &dest, &label, wanted, mod_ok),
            Stuck::default(),
        ),
        Err(e) => (
            say_out(ctx, Kind::Failed, format!("{label} が読めない ({e})")),
            Stuck::default(),
        ),
    };
    let o = tabs_note(o, unfit.as_deref(), stuck.tabs);
    // タブにしないときは、ConvTree・MQ・要判断トレイもタブの ※ に含まれる (stack にしない)
    let o = if tabs {
        let o = tree_note(o, tree_unfit.as_deref(), stuck.tree);
        let o = mq_note(o, mq_unfit.as_deref(), stuck.mq);
        attention_note(o, attention_unfit.as_deref(), stuck.attention)
    } else {
        o
    };
    // 履歴ナビゲーションはサイドバー外 (work-bottom) のためタブの有無によらず独立して案内する
    nav_history_note(o, nav_unfit.as_deref(), stuck.nav_history)
}

/// 衝突や書込失敗で今の layout を書き直せなかったとき、無い mod を指したまま残っているか。
#[derive(Default)]
struct Stuck {
    tabs: bool,
    tree: bool,
    mq: bool,
    attention: bool,
    nav_history: bool,
}

/// 書きたい layout (今の main に、この手順の差し替えをした形。cloned_from は除く) と、sidebar-lists をタブの stack にしたか・ConvTree・MQ・
/// 要判断トレイ (sidebar-attention)・履歴ナビゲーション (nav-history) を足したか。
struct Wanted {
    layout: OValue,
    tabs: bool,
    tree: bool,
    mq: bool,
    attention: bool,
    nav_history: bool,
}

/// layout が無いとき (初めて。前に作って外したものは run が先に止める): main を clone して表示を替え、spaces を指す block を pjp-spaces に
/// 替え (タブの mod を指せれば sidebar-lists をタブの stack にし) て書く。
fn create_layout(
    ctx: &mut Ctx,
    w: &mut Linker,
    home: &Path,
    dest: &Path,
    label: &str,
    wanted: Wanted,
    mod_ok: bool,
) -> Outcome {
    let shape = shape_label(
        wanted.tabs,
        wanted.tree,
        wanted.mq,
        wanted.attention,
        wanted.nav_history,
    );
    let mode = w.mode;
    match shown_layout(home) {
        Ok(name) if name == BASE => {}
        Ok(name) => {
            return say_out(
                ctx,
                Kind::Info,
                format!(
                    "表示している layout が {name} ({BASE} でない) ので、{label} は作らない ({LAYOUT} は {BASE} を写して作り、写すと表示が替わる) → 使うなら {BASE} に戻して (ctrl-shift-l か herdr-app do layout.switch --name {BASE} | Out-String) から dotfiles apply --steps herdr-app-pjp-spaces"
                ),
            );
        }
        Err(why) => {
            return say_out(
                ctx,
                Kind::Failed,
                format!("表示している layout が分からない ({why}) ので、{label} は作らない"),
            );
        }
    }
    let exe = match locate(ctx, "herdr-app", HERDR_APP_OFFICIAL) {
        Ok(p) => p,
        Err(official) => {
            return say_out(
                ctx,
                Kind::Manual,
                format!(
                    "herdr-app が見つからない (PATH と {}) → herdr-app の手順 (Install-HerdrApp.ps1) で入れてから、{label} を作る",
                    official.display()
                ),
            );
        }
    };
    let todo = format!(
        "{label} (herdr-app do layout.clone で {BASE} を写して表示を {LAYOUT} に替え、差し替える: {shape})"
    );
    match mode {
        Mode::Check => {
            ctx.say(format!("作る (apply で): {todo}"));
            return Outcome::new(
                Kind::Missing,
                format!(
                    "layout {LAYOUT} が無い → apply で {BASE} を写して作り、表示を {LAYOUT} に替える (画面が替わる)"
                ),
            );
        }
        Mode::DryRun { .. } => {
            ctx.say(format!("[dry-run] 作る: {todo}"));
            return Outcome::new(
                Kind::Missing,
                format!(
                    "[dry-run] layout {LAYOUT} を作り、表示を {LAYOUT} に替える (画面が替わる)"
                ),
            );
        }
        Mode::Apply { .. } => {}
    }
    if !mod_ok || !home.join("mods").join(MOD).join("main.js").is_file() {
        return say_out(
            ctx,
            Kind::Failed,
            format!("mod {MOD} を置けていないので、{label} は作らない (上の mod の行を見る)"),
        );
    }
    let effect = match (wanted.tabs, wanted.tree, wanted.mq) {
        (true, true, true) => format!(
            "画面の sidebar の spaces が {MOD} になり、ConvTree・MQ・Spaces・Agents が上端のタブで切り替わる (ConvTree から始まる)"
        ),
        (true, true, false) => format!(
            "画面の sidebar の spaces が {MOD} になり、ConvTree・Spaces・Agents が上端のタブで切り替わる (ConvTree から始まる)"
        ),
        (true, false, true) => format!(
            "画面の sidebar の spaces が {MOD} になり、MQ・Spaces・Agents が上端のタブで切り替わる (Spaces から始まる)"
        ),
        (true, false, false) => format!(
            "画面の sidebar の spaces が {MOD} になり、Spaces と Agents が上端のタブで切り替わる"
        ),
        (false, _, _) => format!("画面の sidebar の spaces が {MOD} になる"),
    };
    ctx.say(format!(
        "表示する layout を {BASE} から {LAYOUT} に替えます (herdr-app do layout.clone。{effect})"
    ));
    let args = format!("{{\"name\":\"{BASE}\",\"as\":\"{LAYOUT}\"}}");
    let r = ctx.sys.run(
        &CommandSpec::new(&exe)
            .arg("do")
            .arg("layout.clone")
            .arg(&args)
            .timeout(Duration::from_secs(DO_SECS)),
        &mut |_| {},
    );
    for l in &r.output {
        ctx.say(format!("  {l}"));
    }
    if r.code() != Some(0) {
        return say_out(
            ctx,
            Kind::Failed,
            format!(
                "herdr-app do layout.clone が落ちた ({:?}: {}) → herdr-app の窓が開いているか確かめて dotfiles apply --steps herdr-app-pjp-spaces",
                r.exit,
                r.output.join(" / ")
            ),
        );
    }
    let Some(cloned) = wait_for_layout(dest) else {
        return say_out(
            ctx,
            Kind::Failed,
            format!(
                "herdr-app do layout.clone の後に {label} ができない (表示は {LAYOUT} に替わったかもしれない) → herdr-app status | Out-String を見てから dotfiles apply --steps herdr-app-pjp-spaces"
            ),
        );
    };
    let desired = with_cloned_from(wanted.layout, &cloned).to_pretty();
    if let Err(e) = fsutil::write_atomic(dest, desired.as_bytes()) {
        return say_out(
            ctx,
            Kind::Failed,
            format!(
                "{label} を書けない ({e})。表示は {SHIPPED} のままの {LAYOUT} に替わった → dotfiles apply --steps herdr-app-pjp-spaces で書き直す"
            ),
        );
    }
    let found = record_key(&w.records, dest);
    set_record(
        w,
        found.as_deref(),
        &dest.to_string_lossy(),
        &fsutil::sha256_bytes(desired.as_bytes()),
    );
    ctx.say(format!(
        "作りました: {label} (表示を {LAYOUT} に替えた。戻すなら ctrl-shift-l か herdr-app do layout.switch --name {BASE} | Out-String)"
    ));
    Outcome::new(
        Kind::Ok,
        format!("layout {LAYOUT} を作り、表示を {LAYOUT} に替えた ({shape})"),
    )
}

/// layout があるとき: 今の main に同じ差し替えをした形 (cloned_from は今のファイルのまま) にそろえ、行と、書いたかを返す。runner が書いたまま
/// (記録どおり) なら書き直し (タブにする・やめるときも)、同じ差し替え (spaces → pjp-spaces と、タブにするなら sidebar-lists → stack) をすると
/// 今の形になるもの (clone の写し・前の runner が書いた column の形・保存し直したもの) は記録によらず引き取り、ほかは衝突 (`--force` で上書き)。
fn update_layout(
    ctx: &mut Ctx,
    w: &mut Linker,
    dest: &Path,
    label: &str,
    wanted: Wanted,
    bytes: &[u8],
) -> (Outcome, bool) {
    let mode = w.mode;
    let tabs = wanted.tabs;
    let tree = wanted.tree;
    let mq = wanted.mq;
    let attention = wanted.attention;
    let nav_history = wanted.nav_history;
    let key_now = dest.to_string_lossy().into_owned();
    let found = record_key(&w.records, dest);
    let have = fsutil::sha256_bytes(bytes);
    let recorded = found
        .as_deref()
        .and_then(|k| w.records.get(k))
        .map(str::to_string);
    let current = OValue::parse(&String::from_utf8_lossy(bytes)).ok();
    let desired_value = match &current {
        Some(c) => with_cloned_from(wanted.layout, c),
        None => wanted.layout,
    };
    let desired = desired_value.to_pretty();
    let want = fsutil::sha256_bytes(desired.as_bytes());
    if have == want {
        if recorded.as_deref() != Some(want.as_str()) || found.as_deref() != Some(key_now.as_str())
        {
            if mode.writes() {
                set_record(w, found.as_deref(), &key_now, &want);
            } else {
                w.records_dirty = true;
            }
        }
        let o = Outcome::new(
            Kind::Ok,
            format!(
                "layout {LAYOUT} は今の {BASE} と同じ形 ({})",
                shape_label(tabs, tree, mq, attention, nav_history)
            ),
        );
        return (o, false);
    }
    let reason = match &current {
        // runner が書いたまま: main か差し替え方 (タブにする・やめる) が変わった
        Some(c) if recorded.as_deref() == Some(have.as_str()) => Some(format!(
            "同梱の {BASE} から作り直す。{}",
            changed_nodes(c, &desired_value)
        )),
        // 差し替えると今の形になる: 人が clone し直した (逃げ道のキーの後など)・clone の後で書けなかった・保存し直した
        Some(c)
            if same(
                &shaped(c, tabs, tree, mq, attention, nav_history),
                &desired_value,
            ) =>
        {
            Some(if same(c, &desired_value) {
                "中身は同じで書き方だけが違う (保存し直された) ので、runner の形に書き直す"
                    .to_string()
            } else if same(&shaped(c, false, false, false, false, false), c) {
                // spaces はもう pjp-spaces: 前の runner が書いた形 (記録が消えた・別の綴りの home)
                format!(
                    "前に runner が書いた形 ({SHIPPED} → {MOD}) を引き取り、差し替える ({})",
                    shape_label(tabs, tree, mq, attention, nav_history)
                )
            } else {
                format!(
                    "{BASE} の写し (layout.clone) を引き取り、差し替える ({})",
                    shape_label(tabs, tree, mq, attention, nav_history)
                )
            })
        }
        _ if mode.force() => Some("--force で上書き (Windows 側の中身は残らない)".to_string()),
        _ => None,
    };
    let Some(reason) = reason else {
        let why = if recorded.is_some() {
            "Windows 側で変わった"
        } else {
            "置いた記録が無い"
        };
        let o = say_out(
            ctx,
            Kind::Manual,
            format!(
                "{label} の中身が違う ({why}) → 残すなら別の名前の layout に写して使い (herdr-app do layout.clone --name {LAYOUT} --as <名前> | Out-String)、{BASE} から作り直すなら dotfiles apply --steps herdr-app-pjp-spaces --force"
            ),
        );
        return (o, false);
    };
    match mode {
        Mode::Check => {
            ctx.say(format!("上書きする (apply で): {label} ({reason})"));
            let o = Outcome::new(Kind::Fix, format!("layout {LAYOUT} を書き直す ({reason})"));
            (o, false)
        }
        Mode::DryRun { .. } => {
            ctx.say(format!("[dry-run] 上書きする: {label} ({reason})"));
            let o = Outcome::new(
                Kind::Fix,
                format!("[dry-run] layout {LAYOUT} を書き直す ({reason})"),
            );
            (o, false)
        }
        Mode::Apply { .. } => match fsutil::write_atomic(dest, desired.as_bytes()) {
            Ok(()) => {
                set_record(w, found.as_deref(), &key_now, &want);
                ctx.say(format!("上書きしました: {label} ({reason})"));
                let o = Outcome::new(Kind::Ok, format!("layout {LAYOUT} を書き直した ({reason})"));
                (o, true)
            }
            Err(e) => (
                say_out(ctx, Kind::Failed, format!("{label} を書けない ({e})")),
                false,
            ),
        },
    }
}

/// layout の行に ※ を添える: 表示が pjp-main でなければ替え方 (runner は作るとき (clone) のほかは表示を替えない)。layout を書かなかった実行で
/// は、herdr-app が layout を読めなかった理由のファイルがあれば、その 1 行目 (書いた実行では前の中身のものなので見ない)。
fn annotate(home: &Path, mut o: Outcome, wrote: bool) -> Outcome {
    let shown = shown_layout(home).ok();
    if let Some(name) = shown.as_deref()
        && name != LAYOUT
    {
        o = o.note(format!(
            "表示している layout は {name}。{MOD} の印を出すなら ctrl-shift-l か herdr-app do layout.switch --name {LAYOUT} | Out-String"
        ));
    }
    if !wrote {
        for path in error_files(home, shown.as_deref() == Some(LAYOUT)) {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let first: String = text
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("")
                .chars()
                .take(200)
                .collect();
            o = o.note(format!(
                "herdr-app が layout を読めなかった ({}: {first}) → herdr-app status | Out-String で見る (herdr-app は前に読めた形のまま動く)",
                path.display()
            ));
        }
    }
    o
}

/// herdr-app が layout を読めなかったときに理由を書くファイル (AGENTS.md の「`<name>.error` (`layout.error`, …)」)。置き場所は確かめていない
/// ので、layout の隣の `pjp-main.error` と、pjp-main を表示しているときは home の `layout.error` を見る。
fn error_files(home: &Path, shown_is_ours: bool) -> Vec<PathBuf> {
    let mut files = vec![home.join("layouts").join(format!("{LAYOUT}.error"))];
    if shown_is_ours {
        files.push(home.join("layout.error"));
    }
    files
}

/// 表示している layout の名前 (herdr-app の home の shared.json の `layout`。ファイルかキーが無ければ既定の main)。
fn shown_layout(home: &Path) -> Result<String, String> {
    let path = home.join("shared.json");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BASE.to_string()),
        Err(e) => return Err(format!("{} が読めない ({e})", path.display())),
    };
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{} が JSON として読めない ({e})", path.display()))?;
    match v.get("layout") {
        None | Some(serde_json::Value::Null) => Ok(BASE.to_string()),
        Some(serde_json::Value::String(s)) => Ok(s.clone()),
        Some(other) => Err(format!(
            "{} の layout が文字列でない ({other})",
            path.display()
        )),
    }
}

/// herdr-app が clone で書いた layout を読む (JSON として読めるまで少し待つ)。
fn wait_for_layout(path: &Path) -> Option<OValue> {
    let start = Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(path)
            && let Ok(v) = OValue::parse(&text)
        {
            return Some(v);
        }
        if start.elapsed() >= CLONE_WAIT {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `wanted` に、今の layout の `cloned_from` (herdr-app が clone で残したもの) を写す。無ければ足さない。
fn with_cloned_from(mut wanted: OValue, current: &OValue) -> OValue {
    if let Some(cf) = current.get("cloned_from") {
        wanted.set("cloned_from", cf.clone());
    }
    wanted
}

/// `from` を指す block (`content` の `mod` が `from`) を `to` に替え、替えた数を返す (木のどこにあっても。props などはそのまま)。
fn point_to(v: &mut OValue, from: &str, to: &str) -> usize {
    match v {
        OValue::Object(entries) => {
            let mut n = 0;
            for (k, child) in entries.iter_mut() {
                if k == "content"
                    && let OValue::Object(content) = child
                {
                    for (ck, cv) in content.iter_mut() {
                        if ck == "mod" && matches!(cv, OValue::String(s) if s == from) {
                            *cv = OValue::String(to.to_string());
                            n += 1;
                        }
                    }
                }
                n += point_to(child, from, to);
            }
            n
        }
        OValue::Array(items) => items.iter_mut().map(|i| point_to(i, from, to)).sum(),
        _ => 0,
    }
}

/// 同梱の main の spaces を指す block を MOD に替え、替えた数を返す: herdr-app 0.1.18 までの形 (content.mod が SHIPPED) と、0.1.19 からの形
/// (SIDE の spaces の部分。point_side) の両方。
fn point_spaces(v: &mut OValue) -> usize {
    point_to(v, SHIPPED, MOD) + point_side(v)
}

/// SIDE の spaces の部分を指す `content` (side_spaces) を MOD に替え、替えた数を返す (木のどこにあっても)。mod の名前を替え、props の part を
/// 外す (MOD は part を読まない。ほかの props は残し、props が空になる・object でないなら props ごと外す)。
fn point_side(v: &mut OValue) -> usize {
    match v {
        OValue::Object(entries) => {
            let mut n = 0;
            for (k, child) in entries.iter_mut() {
                if k == "content" && side_spaces(child) {
                    child.set("mod", OValue::String(MOD.to_string()));
                    drop_part(child);
                    n += 1;
                }
                n += point_side(child);
            }
            n
        }
        OValue::Array(items) => items.iter_mut().map(point_side).sum(),
        _ => 0,
    }
}

/// block の `content` が SIDE の spaces の部分を指すか: mod が SIDE で、props.part が SIDE_PART か、無いか null (SIDE は
/// `props()?.part ?? "spaces"` で部分を決める)。props.menu が真なら SIDE が overlay に開くメニューなので数えない (SIDE は
/// `if (props()?.menu)` でメニューにする)。
fn side_spaces(content: &OValue) -> bool {
    if !matches!(content.get("mod"), Some(OValue::String(m)) if m == SIDE) {
        return false;
    }
    let props = content.get("props");
    if props.and_then(|p| p.get("menu")).is_some_and(truthy) {
        return false;
    }
    match props.and_then(|p| p.get("part")) {
        None | Some(OValue::Null) => true,
        Some(OValue::String(part)) => part == SIDE_PART,
        Some(_) => false,
    }
}

/// JavaScript の if で真になる値か (null・false・0・空の文字列は偽)。
fn truthy(v: &OValue) -> bool {
    match v {
        OValue::Null => false,
        OValue::Bool(b) => *b,
        OValue::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        OValue::String(s) => !s.is_empty(),
        OValue::Array(_) | OValue::Object(_) => true,
    }
}

/// `content` の props から part を外す。props が空になる・object でないなら props ごと外す。
fn drop_part(content: &mut OValue) {
    let OValue::Object(entries) = content else {
        return;
    };
    let Some(at) = entries.iter().position(|(k, _)| k == "props") else {
        return;
    };
    let empty = match &mut entries[at].1 {
        OValue::Object(props) => {
            props.retain(|(k, _)| k != "part");
            props.is_empty()
        }
        _ => true,
    };
    if empty {
        entries.remove(at);
    }
}

/// `v` の sidebar-lists (spaces と agents を子に持つ column) を、タブで切り替える stack にする: type を stack に替え、その後ろに active と
/// header (mod pjp-sidebar-tabs) を入れる。`tree` なら、子の頭に ConvTree の block (id は convo、mod は pjp-convo-tree。大きさなどの欄は spaces の
/// block を写す) を足し、active を convo にする。`mq` なら、`convo` の右 (`tree` が false なら先頭) に MQ の block (id は mq、mod は
/// pjp-mq-sidebar。大きさなどの欄は spaces の block を写す) を足す (active は変えない)。ほかの子とキーはそのまま。替えたら true。無い・column で
/// ない・子が揃わないなら何もせずに false。
///
/// active は、ファイルに書く値をいつも同じにする (ConvTree があれば convo、無ければ spaces。子の並びが替わっても)。herdr-app はファイルの active
/// が前と同じなら、ユーザーが選んだ子 (clicks の active) を残し、替わったら捨てる (0.1.16 の src/layout_sync.rs の forget_edited)。なので ConvTree を
/// 足した apply の後は、前に Spaces・Agents を選んでいた人も ConvTree から始まり、その後に選んだ子は MQ タブ増減をまたいでも残る。header の mod は
/// layout に書いた props しか受けないので、props の stack でどの stack の header かを渡す。
fn stack_lists(v: &mut OValue, tree: bool, mq: bool) -> bool {
    let Some(OValue::Object(entries)) = find_node_mut(v, LISTS) else {
        return false;
    };
    let get = |key: &str| entries.iter().find(|(k, _)| k == key).map(|(_, v)| v);
    if !matches!(get("type"), Some(OValue::String(t)) if t == "column") {
        return false;
    }
    let ids: Vec<&str> = match get("children") {
        Some(OValue::Array(items)) => items
            .iter()
            .filter_map(|c| match c.get("id") {
                Some(OValue::String(id)) => Some(id.as_str()),
                _ => None,
            })
            .collect(),
        _ => return false,
    };
    if !TAB_CHILDREN.iter().all(|want| ids.contains(want)) {
        return false;
    }
    if (tree && ids.contains(&TREE_CHILD)) || (mq && ids.contains(&MQ_CHILD)) {
        return false;
    }
    let clone_spaces_as = |child_id: &str, mod_name: &str| -> Option<OValue> {
        let Some(OValue::Array(items)) = get("children") else {
            return None;
        };
        let mut block = items
            .iter()
            .find(|c| matches!(c.get("id"), Some(OValue::String(id)) if id == TAB_CHILDREN[0]))?
            .clone();
        block.set("id", OValue::String(child_id.to_string()));
        block.set(
            "content",
            OValue::parse(&format!(r#"{{"mod":"{mod_name}"}}"#)).expect("content の JSON"),
        );
        Some(block)
    };
    let tree_block = if tree {
        let Some(b) = clone_spaces_as(TREE_CHILD, TREE) else {
            return false;
        };
        Some(b)
    } else {
        None
    };
    let mq_block = if mq {
        let Some(b) = clone_spaces_as(MQ_CHILD, MQ) else {
            return false;
        };
        Some(b)
    } else {
        None
    };
    // column には無い欄だが、あれば二重にしない
    entries.retain(|(k, _)| k != "active" && k != "header");
    let Some(at) = entries.iter().position(|(k, _)| k == "type") else {
        return false;
    };
    entries[at].1 = OValue::String("stack".to_string());
    let header = OValue::parse(&format!(
        r#"{{"content":{{"mod":"{TABS}","props":{{"stack":"{LISTS}"}}}},"height":{TABS_HEIGHT}}}"#
    ))
    .expect("header の JSON");
    let active = if tree { TREE_CHILD } else { TAB_CHILDREN[0] };
    entries.insert(
        at + 1,
        ("active".to_string(), OValue::String(active.to_string())),
    );
    entries.insert(at + 2, ("header".to_string(), header));
    if let Some((_, OValue::Array(items))) = entries.iter_mut().find(|(k, _)| k == "children") {
        let mut pos = 0;
        if let Some(block) = tree_block {
            items.insert(pos, block);
            pos += 1;
        }
        if let Some(block) = mq_block {
            items.insert(pos, block);
        }
    }
    true
}

/// layout の木 (`children` をたどる) の、id が `id` の node。
fn find_node_mut<'a>(v: &'a mut OValue, id: &str) -> Option<&'a mut OValue> {
    if matches!(v.get("id"), Some(OValue::String(s)) if s == id) {
        return Some(v);
    }
    let OValue::Object(entries) = v else {
        return None;
    };
    for (k, child) in entries.iter_mut() {
        if k == "children"
            && let OValue::Array(items) = child
        {
            for item in items.iter_mut() {
                if let Some(found) = find_node_mut(item, id) {
                    return Some(found);
                }
            }
        }
    }
    None
}

/// `v` の sidebar (`type: "column"`・子に `sidebar-lists` を持つ) の `sidebar-lists` 直下 (`sidebar-footer` 直上) に、
/// 要判断トレイ (`sidebar-attention`・`content: { mod: "pjp-attention-tray" }`・初期 `hidden: true`) を挿入する。
/// 既に `sidebar-attention` がある・`sidebar` が column でない・子に `sidebar-lists` が無いなら何もせず false。
fn attach_attention(v: &mut OValue) -> bool {
    let Some(OValue::Object(entries)) = find_node_mut(v, SIDEBAR) else {
        return false;
    };
    let is_column = entries
        .iter()
        .find(|(k, _)| k == "type")
        .is_some_and(|(_, t)| matches!(t, OValue::String(s) if s == "column"));
    if !is_column {
        return false;
    }
    let Some((_, OValue::Array(items))) = entries.iter_mut().find(|(k, _)| k == "children") else {
        return false;
    };
    if items
        .iter()
        .any(|c| matches!(c.get("id"), Some(OValue::String(id)) if id == ATTENTION_NODE))
    {
        return false;
    }
    let Some(lists_pos) = items
        .iter()
        .position(|c| matches!(c.get("id"), Some(OValue::String(id)) if id == LISTS))
    else {
        return false;
    };
    let block = OValue::parse(&format!(
        r#"{{"id":"{ATTENTION_NODE}","type":"block","size":{{"px":{ATTENTION_INITIAL_PX}}},"hidden":true,"content":{{"mod":"{ATTENTION}"}}}}"#
    ))
    .expect("attention block の JSON");
    items.insert(lists_pos + 1, block);
    true
}

/// `v` の `work-bottom` (既存 8px 空行の row/column) の子に履歴ナビゲーション mod (`nav-history`・
/// `content: { mod: "pjp-nav-history" }`) を足す。`work-bottom` が無い旧版 main.json では `work` (`type: "column"`) の末尾に
/// `size: { px: 0 }` でフォールバック挿入する。既に `nav-history` がある・`work-bottom` と `work` のどちらも適さないなら何もせず false。
fn attach_nav_history(v: &mut OValue) -> bool {
    if find_node_mut(v, NAV_HISTORY_NODE).is_some() {
        return false;
    }
    if let Some(OValue::Object(entries)) = find_node_mut(v, WORK_BOTTOM) {
        let is_container = entries
            .iter()
            .find(|(k, _)| k == "type")
            .is_some_and(|(_, t)| matches!(t, OValue::String(s) if s == "row" || s == "column"));
        if !is_container {
            return false;
        }
        let Some((_, OValue::Array(items))) = entries.iter_mut().find(|(k, _)| k == "children")
        else {
            return false;
        };
        let block = OValue::parse(&format!(
            r#"{{"id":"{NAV_HISTORY_NODE}","type":"block","content":{{"mod":"{NAV_HISTORY}"}}}}"#
        ))
        .expect("nav-history block の JSON");
        items.push(block);
        return true;
    }
    let Some(OValue::Object(entries)) = find_node_mut(v, WORK) else {
        return false;
    };
    let is_column = entries
        .iter()
        .find(|(k, _)| k == "type")
        .is_some_and(|(_, t)| matches!(t, OValue::String(s) if s == "column"));
    if !is_column {
        return false;
    }
    let Some((_, OValue::Array(items))) = entries.iter_mut().find(|(k, _)| k == "children") else {
        return false;
    };
    let block = OValue::parse(&format!(
        r#"{{"id":"{NAV_HISTORY_NODE}","type":"block","size":{{"px":0}},"content":{{"mod":"{NAV_HISTORY}"}}}}"#
    ))
    .expect("nav-history fallback block の JSON");
    items.push(block);
    true
}

/// 同梱の main の写しに、この手順の差し替えをした写し: spaces を指す block を pjp-spaces に替え (point_spaces)、`tabs` なら sidebar-lists を
/// タブの stack にする (`tree` なら ConvTree、`mq` なら MQ のタブも足す)。`attention` なら sidebar の sidebar-lists 直下に要判断トレイを足す。
/// `nav_history` ならタブの有無によらず work-bottom (無ければ work 末尾に 0px) へ履歴ナビゲーション mod を足す。
fn shaped(
    v: &OValue,
    tabs: bool,
    tree: bool,
    mq: bool,
    attention: bool,
    nav_history: bool,
) -> OValue {
    let mut p = v.clone();
    point_spaces(&mut p);
    if tabs {
        stack_lists(&mut p, tree, mq);
        if attention {
            attach_attention(&mut p);
        }
    }
    if nav_history {
        attach_nav_history(&mut p);
    }
    p
}

/// 差し替えの中身 (行に出す)。
fn shape_label(tabs: bool, tree: bool, mq: bool, attention: bool, nav_history: bool) -> String {
    let mut out = match (tabs, tree, mq) {
        (true, true, true) => format!(
            "{SHIPPED} → {MOD}・{LISTS} → {TABS} のタブ (左から {TREE} の ConvTree・{MQ} の MQ)"
        ),
        (true, true, false) => {
            format!("{SHIPPED} → {MOD}・{LISTS} → {TABS} のタブ (一番左に {TREE} の ConvTree)")
        }
        (true, false, true) => {
            format!("{SHIPPED} → {MOD}・{LISTS} → {TABS} のタブ (一番左に {MQ} の MQ)")
        }
        (true, false, false) => format!("{SHIPPED} → {MOD}・{LISTS} → {TABS} のタブ"),
        (false, _, _) => format!("{SHIPPED} → {MOD}"),
    };
    if tabs && attention {
        out.push_str(&format!("・{ATTENTION_NODE} ({ATTENTION})"));
    }
    if nav_history {
        out.push_str(&format!("・{NAV_HISTORY_NODE} ({NAV_HISTORY})"));
    }
    out
}

/// herdr-app-mods が置く mod (タブの pjp-sidebar-tabs・ConvTree の pjp-convo-tree・MQ の pjp-mq-sidebar) を layout から指してよいか:
/// herdr-app の home に置けていて (main.js がある)、mod.json の place が none。置くのは herdr-app-mods (同じ order 98 で、名前の辞書順で
/// この手順より先に流れる)。指せなければ、そのわけ。
fn mod_unfit(home: &Path, name: &str) -> Option<String> {
    let dir = home.join("mods").join(name);
    if !dir.join("main.js").is_file() {
        return Some(format!(
            "{name} が herdr-app の home に無い ({})",
            dir.display()
        ));
    }
    match read_place(name, &dir) {
        Ok(Some(place)) if place == "none" => None,
        Ok(other) => Some(format!(
            "置いた {name} の mod.json の place が none でない ({})",
            other.as_deref().unwrap_or("書いていない")
        )),
        Err(why) => Some(why),
    }
}

/// タブにしなかった行に、わけと戻し方を ※ で添える。`stuck` は、書かなかった (衝突・書けない) ので、今のファイルが header に無い mod を
/// 指したままのとき。
fn tabs_note(o: Outcome, unfit: Option<&str>, stuck: bool) -> Outcome {
    match unfit {
        Some(why) if stuck => o.note(format!(
            "layouts/{LAYOUT}.json は {LISTS} の header に今も {TABS} を指したまま ({why}。上の行のとおり書かなかった) → {TABS} を置き直すか (dotfiles apply --steps herdr-app-mods)、dotfiles apply --steps herdr-app-pjp-spaces --force で column に戻す"
        )),
        Some(why) => o.note(format!(
            "{LISTS} をタブにしない ({why}。layout から無い mod を header に指すと sidebar が壊れるので column にする) → herdr-app-mods (windowsHerdr) が {TABS} を置けば、同じ dotfiles apply の続きでタブにする (check と dry-run は、今の置き先で出す)"
        )),
        None => o,
    }
}

/// タブにしたが ConvTree を足さなかった行に、わけと戻し方を ※ で添える。`stuck` は、書かなかった (衝突・書けない) ので、今のファイルが無い mod の
/// ConvTree を指したままのとき。
fn tree_note(o: Outcome, unfit: Option<&str>, stuck: bool) -> Outcome {
    match unfit {
        Some(why) if stuck => o.note(format!(
            "layouts/{LAYOUT}.json は {LISTS} の子 {TREE_CHILD} に今も {TREE} を指したまま ({why}。上の行のとおり書かなかった) → {TREE} を置き直すか (dotfiles apply --steps herdr-app-mods)、dotfiles apply --steps herdr-app-pjp-spaces --force で ConvTree を外す"
        )),
        Some(why) => o.note(format!(
            "{LISTS} に ConvTree のタブを足さない ({why}。layout から無い mod を指すと sidebar が壊れる) → herdr-app-mods (windowsHerdr) が {TREE} を置けば、同じ dotfiles apply の続きで一番左に足す"
        )),
        None => o,
    }
}

/// タブにしたが MQ を足さなかった行に、わけと戻し方を ※ で添える。`stuck` は、書かなかった (衝突・書けない) ので、今のファイルが無い mod の
/// MQ を指したままのとき。
fn mq_note(o: Outcome, unfit: Option<&str>, stuck: bool) -> Outcome {
    match unfit {
        Some(why) if stuck => o.note(format!(
            "layouts/{LAYOUT}.json は {LISTS} の子 {MQ_CHILD} に今も {MQ} を指したまま ({why}。上の行のとおり書かなかった) → {MQ} を置き直すか (dotfiles apply --steps herdr-app-mods)、dotfiles apply --steps herdr-app-pjp-spaces --force で MQ を外す"
        )),
        Some(why) => o.note(format!(
            "{LISTS} に MQ のタブを足さない ({why}。layout から無い mod を指すと sidebar が壊れる) → herdr-app-mods (windowsHerdr) が {MQ} を置けば、同じ dotfiles apply の続きで足す"
        )),
        None => o,
    }
}

/// タブにしたが要判断トレイ (`sidebar-attention`) を足さなかった行に、わけと戻し方を ※ で添える。
fn attention_note(o: Outcome, unfit: Option<&str>, stuck: bool) -> Outcome {
    match unfit {
        Some(why) if stuck => o.note(format!(
            "layouts/{LAYOUT}.json は {ATTENTION_NODE} に今も {ATTENTION} を指したまま ({why}。上の行のとおり書かなかった) → {ATTENTION} を置き直すか (dotfiles apply --steps herdr-app-mods)、dotfiles apply --steps herdr-app-pjp-spaces --force で要判断トレイを外す"
        )),
        Some(why) => o.note(format!(
            "{SIDEBAR} に要判断トレイ ({ATTENTION_NODE}) を足さない ({why}。layout から無い mod を指すと sidebar が壊れる) → herdr-app-mods (windowsHerdr) が {ATTENTION} を置けば、同じ dotfiles apply の続きで足す"
        )),
        None => o,
    }
}

/// 履歴ナビゲーション (`nav-history`) を足さなかった行に、わけと戻し方を ※ で添える。
fn nav_history_note(o: Outcome, unfit: Option<&str>, stuck: bool) -> Outcome {
    match unfit {
        Some(why) if stuck => o.note(format!(
            "layouts/{LAYOUT}.json は {NAV_HISTORY_NODE} に今も {NAV_HISTORY} を指したまま ({why}。上の行のとおり書かなかった) → {NAV_HISTORY} を置き直すか (dotfiles apply --steps herdr-app-mods)、dotfiles apply --steps herdr-app-pjp-spaces --force で履歴ナビゲーションを外す"
        )),
        Some(why) => o.note(format!(
            "{WORK_BOTTOM} に履歴ナビゲーション ({NAV_HISTORY_NODE}) を足さない ({why}。layout から無い mod を指すと画面が壊れる) → herdr-app-mods (windowsHerdr) が {NAV_HISTORY} を置けば、同じ dotfiles apply の続きで足す"
        )),
        None => o,
    }
}

/// layout のファイルの中身が、nav-history に NAV_HISTORY を指しているか。
fn points_to_nav_history(bytes: &[u8]) -> bool {
    let Ok(v) = OValue::parse(&String::from_utf8_lossy(bytes)) else {
        return false;
    };
    let node = nodes(&v).remove(NAV_HISTORY_NODE);
    let mod_name = node
        .as_ref()
        .and_then(|n| n.get("content"))
        .and_then(|c| c.get("mod"));
    matches!(mod_name, Some(OValue::String(m)) if m == NAV_HISTORY)
}

/// layout のファイルの中身が、sidebar-attention に ATTENTION を指しているか。
fn points_to_attention(bytes: &[u8]) -> bool {
    let Ok(v) = OValue::parse(&String::from_utf8_lossy(bytes)) else {
        return false;
    };
    let node = nodes(&v).remove(ATTENTION_NODE);
    let mod_name = node
        .as_ref()
        .and_then(|n| n.get("content"))
        .and_then(|c| c.get("mod"));
    matches!(mod_name, Some(OValue::String(m)) if m == ATTENTION)
}

/// layout のファイルの中身が、sidebar-lists の子に指定した mod を指しているか。
fn points_to_child_mod(bytes: &[u8], mod_name: &str) -> bool {
    let Ok(mut v) = OValue::parse(&String::from_utf8_lossy(bytes)) else {
        return false;
    };
    let Some(OValue::Object(entries)) = find_node_mut(&mut v, LISTS) else {
        return false;
    };
    let Some((_, OValue::Array(items))) = entries.iter().find(|(k, _)| k == "children") else {
        return false;
    };
    items.iter().any(|c| {
        matches!(c.get("content").and_then(|ct| ct.get("mod")), Some(OValue::String(m)) if m == mod_name)
    })
}

/// layout のファイルの中身が、sidebar-lists の子に ConvTree (TREE) を指しているか。
fn points_to_tree(bytes: &[u8]) -> bool {
    points_to_child_mod(bytes, TREE)
}

/// layout のファイルの中身が、sidebar-lists の子に MQ (MQ) を指しているか。
fn points_to_mq(bytes: &[u8]) -> bool {
    points_to_child_mod(bytes, MQ)
}

/// layout のファイルの中身が、sidebar-lists の header に TABS を指しているか。
fn points_to_tabs(bytes: &[u8]) -> bool {
    let Ok(v) = OValue::parse(&String::from_utf8_lossy(bytes)) else {
        return false;
    };
    let lists = nodes(&v).remove(LISTS);
    let header_mod = lists
        .as_ref()
        .and_then(|n| n.get("header"))
        .and_then(|h| h.get("content"))
        .and_then(|c| c.get("mod"));
    matches!(header_mod, Some(OValue::String(m)) if m == TABS)
}

/// JSON の値が同じか (object はキーの順を見ない。数は値で比べ、herdr-app が書く `268.0` と main の `268` を同じにする)。
fn same(a: &OValue, b: &OValue) -> bool {
    match (a, b) {
        (OValue::Number(x), OValue::Number(y)) => {
            x == y || matches!((x.as_f64(), y.as_f64()), (Some(p), Some(q)) if p == q)
        }
        (OValue::Array(x), OValue::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q))
        }
        (OValue::Object(x), OValue::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

/// 2 つの layout の node (id を持つ object) の違いを 1 行で (変わった・増えた・消えた id)。
fn changed_nodes(old: &OValue, new: &OValue) -> String {
    let (a, b) = (nodes(old), nodes(new));
    let changed: Vec<&str> = b
        .iter()
        .filter(|(id, v)| a.get(*id).is_some_and(|w| !same(v, w)))
        .map(|(id, _)| id.as_str())
        .collect();
    let added: Vec<&str> = b
        .keys()
        .filter(|id| !a.contains_key(*id))
        .map(String::as_str)
        .collect();
    let removed: Vec<&str> = a
        .keys()
        .filter(|id| !b.contains_key(*id))
        .map(String::as_str)
        .collect();
    let mut parts = Vec::new();
    for (what, ids) in [
        ("変わった", changed),
        ("増えた", added),
        ("消えた", removed),
    ] {
        if !ids.is_empty() {
            parts.push(format!("{what} node: {}", ids.join("・")));
        }
    }
    if parts.is_empty() {
        "node の中身は同じ (書き方だけ)".to_string()
    } else {
        parts.join(" / ")
    }
}

/// layout の木の node を、id → 子 (`children`・`floating`) を除いた中身で集める。
fn nodes(v: &OValue) -> BTreeMap<String, OValue> {
    fn walk(v: &OValue, out: &mut BTreeMap<String, OValue>) {
        match v {
            OValue::Object(entries) => {
                if let Some(OValue::String(id)) = v.get("id") {
                    let own = entries
                        .iter()
                        .filter(|(k, _)| k != "children" && k != "floating")
                        .cloned()
                        .collect();
                    out.insert(id.clone(), OValue::Object(own));
                }
                for (k, child) in entries {
                    if k == "children" || k == "floating" {
                        walk(child, out);
                    }
                }
            }
            OValue::Array(items) => items.iter().for_each(|i| walk(i, out)),
            _ => {}
        }
    }
    let mut out = BTreeMap::new();
    walk(v, &mut out);
    out
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 初めて: check と dry-run は mod も layout も「無い」(3 の種類) で何も書かず、herdr-app も打たない。apply は mod を記録つきで置き、
    //!   `herdr-app do layout.clone {"name":"main","as":"pjp-main"}` を 1 回だけ打ち、clone の写しを「main の spaces を pjp-spaces に替えた形 +
    //!   cloned_from」で書き直して記録する。2 回目は揃っていて、herdr-app を打たない。herdr-app が書くファイルは配らない
    //! - mod の元は dotfiles の win/herdr-app/mods/pjp-spaces/ (claude-skills の clone を使わない)。repo に無ければ ⚠ で何も書かない。置いた後で
    //!   無くなったら、置いたものに触らずに ⚠
    //! - 前の手順 (元は claude-skills の clone) が置いた mod と記録を引き継ぐ: 置き先の中身が今の元と同じなら記録だけ (書かない)、記録どおりの
    //!   前の写しは上書きし、手で直したものは衝突 (--force で上書き)
    //! - mod.json の place が none でない・main.js が無い mod は置かない (⚠)
    //! - 表示が main でなければ layout を作らない (·)。herdr-app が無い・同梱の main が無い・main に spaces の block が無いときは ⚠ で、
    //!   herdr-app を打たない。clone が落ちたら ⚠ で、記録を作らない (次の apply で作り直せる)
    //! - main が変わったら check が変わった node を出し、apply が書き直す (clone し直さない・cloned_from は残す)
    //! - 手で直した layout は衝突で残し、--force で上書きする。main の写し (人が clone した・し直した) と、書き方だけ違うもの (CRLF で保存し
    //!   直した) は、記録によらず引き取って差し替える
    //! - 作った layout が無くなったら (逃げ道のキー・手で外した) mod も layout も置かない (·)。--force でも戻さず、herdr-app を打たない。人が
    //!   clone し直すか、退けたファイルの名前を戻せば揃う。同梱の main が無ければ mod も置かない
    //! - 表示が pjp-main でなければ ※ で替え方を添える。書かなかった実行では、herdr-app が layout を読めなかった理由のファイルも ※ で添える。
    //!   元から消えたファイルは記録どおりなら消す。mod.json を先に置く
    //! - layout の記録は home の綴りの違いを見ずに引く (作り直さない・外したままも保つ。記録の鍵は今の綴りに寄る)
    //! - 差し替え (point_to) と node の違い (changed_nodes)・数を値で比べる (same)
    //! - herdr-app 0.1.19 からの main (sheet-side): spaces の部分 (props.part が spaces か無い) だけを pjp-spaces に替えて props の part を外し、
    //!   Agents (sheet-side の agents)・sidebar の上と下・options は main のまま。メニュー (props.menu) とほかの部分は替えない。0.1.18 までの main
    //!   から作った pjp-main は、main が sheet-side の形になると clone し直さずに作り直す (cloned_from と clicks は残す)。人が clone したものも
    //!   引き取る。spaces の部分が無ければ ⚠ で前のまま
    //! - dotfiles の repo の pjp-spaces: 置いてよい形 (main.js と place が none の mod.json)・写した元の同梱の spaces (win/herdr-app/upstream/spaces/)
    //!   がある。herdr-app-mods は配らない (この手順だけが herdrHub のホストに置く)
    //! - gate は herdrHub (windowsHerdr だけのホストには置かない)
    //! - タブ: herdr-app の home に pjp-sidebar-tabs が置けていれば (herdr-app-mods が先に置く)、sidebar-lists を stack (active は spaces、
    //!   header は mod pjp-sidebar-tabs、子はそのまま) にする。置けていない・place が none でなければ column のまま ※ で知らせ、前に作った
    //!   pjp-main も次の apply で揃う (column ⇄ stack。herdr-app を打たない・cloned_from は残す)。main に sidebar-lists (spaces と agents を
    //!   持つ column) が無ければ、タブにするときだけ pjp-main を前のままにして ⚠
    //! - ユーザーが選んだタブ (clicks) を壊さない: main が変わって書き直しても (子の並びが替わっても) ファイルの active は spaces のまま、
    //!   layouts\.state\ に触らない
    //! - sidebar-lists をタブにする所 (stack_lists) は、spaces と agents を子に持つ column だけを替える
    //! - 手で直した pjp-main (衝突で書かない) がタブの mod を失ったら、※ は「header が無い mod を指したまま」と言い、--force で column に戻る。
    //!   記録が消えた前の column の形は「前に runner が書いた形」として引き取ってタブにする
    //! - herdr-app-mods (タブの mod を置く) が、手順の並びでこの手順より先に流れる
    //! - dotfiles の repo の pjp-sidebar-tabs: main.js・place が none の mod.json・main.js が使うアイコンがあり、既定の stack が LISTS
    //! - Linux の bash の版 (nix/scripts/bootstrap-herdr-app.sh のハブの段) と同じに置く: 本物の repo の pjp-spaces と、0.1.18 までの main
    //!   (タブだけ)・0.1.19 からの main (タブと ConvTree・MQ・要判断トレイ) で、置いた mod・作った pjp-main (並びも)・記録の鍵と mod の sha256 が同じ。2 回目と、main が
    //!   変わったときの書き直しも同じ (bash と jq がある Linux。偽の herdr-app の layout.clone で)

    use super::*;
    use crate::context::join_segments;
    use crate::hooks::parity;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
    use crate::steps::herdr_app_mods::bash_version;
    use crate::testutil::{FakeSys, TempDir};

    const MAIN_JS: &str = "// pjp-spaces\n";
    const MOD_JSON: &str = "{ \"place\": \"none\", \"title\": \"Spaces\" }\n";
    /// herdr-app-mods が herdr-app の home に置いた pjp-sidebar-tabs (中身は見ない)
    const TABS_MAIN_JS: &str = "// pjp-sidebar-tabs\n";
    const TABS_MOD_JSON: &str = "{ \"place\": \"none\" }\n";
    /// 同梱の main (0.1.16) を縮めたもの (sidebar の brand と、spaces・agents を縦に並べる sidebar-lists と、pane の header の mod)
    const BASE_JSON: &str = r#"{
  "id": "root",
  "type": "row",
  "titlebar": "none",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "size": { "px": 268 },
      "children": [
        { "id": "brand", "type": "block", "size": { "px": 46 }, "content": { "mod": "workspace-chrome" } },
        {
          "id": "sidebar-lists",
          "type": "column",
          "children": [
            { "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "spaces" } },
            { "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "agents" } }
          ]
        }
      ]
    },
    {
      "id": "main",
      "type": "block",
      "content": { "tab": "active", "pane": { "header": { "content": { "mod": "pane" } } } }
    }
  ]
}
"#;
    /// BASE_JSON に、この手順の差し替え (spaces → pjp-spaces、sidebar-lists → タブの stack) をした形 (手で書いた期待値。cloned_from は除く)
    const TABBED_JSON: &str = r#"{
  "id": "root",
  "type": "row",
  "titlebar": "none",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "size": { "px": 268 },
      "children": [
        { "id": "brand", "type": "block", "size": { "px": 46 }, "content": { "mod": "workspace-chrome" } },
        {
          "id": "sidebar-lists",
          "type": "stack",
          "active": "spaces",
          "header": { "content": { "mod": "pjp-sidebar-tabs", "props": { "stack": "sidebar-lists" } }, "height": 36 },
          "children": [
            { "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-spaces" } },
            { "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "agents" } }
          ]
        }
      ]
    },
    {
      "id": "main",
      "type": "block",
      "content": { "tab": "active", "pane": { "header": { "content": { "mod": "pane" } } } }
    }
  ]
}
"#;
    /// ConvTree の mod (pjp-convo-tree) も置けているときの形: タブの stack の子の頭に ConvTree (大きさなどの欄は spaces の block の写し)、active は
    /// convo (手で書いた期待値。cloned_from は除く)
    const TREE_JSON: &str = r#"{
  "id": "root",
  "type": "row",
  "titlebar": "none",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "size": { "px": 268 },
      "children": [
        { "id": "brand", "type": "block", "size": { "px": 46 }, "content": { "mod": "workspace-chrome" } },
        {
          "id": "sidebar-lists",
          "type": "stack",
          "active": "convo",
          "header": { "content": { "mod": "pjp-sidebar-tabs", "props": { "stack": "sidebar-lists" } }, "height": 36 },
          "children": [
            { "id": "convo", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-convo-tree" } },
            { "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-spaces" } },
            { "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "agents" } }
          ]
        }
      ]
    },
    {
      "id": "main",
      "type": "block",
      "content": { "tab": "active", "pane": { "header": { "content": { "mod": "pane" } } } }
    }
  ]
}
"#;
    /// ConvTree と MQ の両方 (pjp-convo-tree・pjp-mq-sidebar) が置けているときの 4 タブの形: convo の右に mq、active は convo のまま
    const TREE_MQ_JSON: &str = r#"{
  "id": "root",
  "type": "row",
  "titlebar": "none",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "size": { "px": 268 },
      "children": [
        { "id": "brand", "type": "block", "size": { "px": 46 }, "content": { "mod": "workspace-chrome" } },
        {
          "id": "sidebar-lists",
          "type": "stack",
          "active": "convo",
          "header": { "content": { "mod": "pjp-sidebar-tabs", "props": { "stack": "sidebar-lists" } }, "height": 36 },
          "children": [
            { "id": "convo", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-convo-tree" } },
            { "id": "mq", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-mq-sidebar" } },
            { "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-spaces" } },
            { "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "agents" } }
          ]
        }
      ]
    },
    {
      "id": "main",
      "type": "block",
      "content": { "tab": "active", "pane": { "header": { "content": { "mod": "pane" } } } }
    }
  ]
}
"#;
    /// タブにしないとき (pjp-sidebar-tabs が置けていない) の形: spaces → pjp-spaces だけ (手で書いた期待値。cloned_from は除く)
    const COLUMN_JSON: &str = r#"{
  "id": "root",
  "type": "row",
  "titlebar": "none",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "size": { "px": 268 },
      "children": [
        { "id": "brand", "type": "block", "size": { "px": 46 }, "content": { "mod": "workspace-chrome" } },
        {
          "id": "sidebar-lists",
          "type": "column",
          "children": [
            { "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-spaces" } },
            { "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "agents" } }
          ]
        }
      ]
    },
    {
      "id": "main",
      "type": "block",
      "content": { "tab": "active", "pane": { "header": { "content": { "mod": "pane" } } } }
    }
  ]
}
"#;
    /// 同梱の main (0.1.19・0.1.20) を縮めたもの: sidebar を mod sheet-side が props.part ごとに描き (top・spaces・agents・foot)、spaces と
    /// agents を縦に並べる sidebar-lists は column のまま (divider が付く)。root に Settings › Look の options を持つ
    const SIDE_JSON: &str = r#"{
  "id": "root",
  "type": "row",
  "options": {
    "space_marks": { "kind": "choice", "label": "Space marks", "default": "color", "choices": [ { "value": "color", "label": "Color" }, { "value": "letter", "label": "Letter" } ] }
  },
  "titlebar": "none",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "size": { "px": 268 },
      "children": [
        { "id": "sidebar-top", "type": "block", "size": { "px": 46 }, "content": { "mod": "sheet-side", "props": { "part": "top" } } },
        {
          "id": "sidebar-lists",
          "type": "column",
          "divider": { "width": 1, "color": "border", "hover": "accent", "active": "accent" },
          "children": [
            { "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "sheet-side", "props": { "part": "spaces" } } },
            { "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "sheet-side", "props": { "part": "agents" } } }
          ]
        },
        { "id": "sidebar-footer", "type": "block", "size": { "px": 32 }, "content": { "mod": "sheet-side", "props": { "part": "foot" } } }
      ]
    },
    {
      "id": "main",
      "type": "block",
      "content": { "tab": "active", "pane": { "header": { "content": { "mod": "sheet-pane" } } } }
    }
  ]
}
"#;
    /// SIDE_JSON に、この手順の差し替えをした形 (ConvTree の mod も置けているとき。手で書いた期待値。cloned_from は除く): sheet-side の spaces の
    /// 部分だけを pjp-spaces に替え (props の part を外す)、sidebar-lists をタブの stack にして一番左に ConvTree。agents・top・foot は sheet-side
    /// のまま、options も divider もそのまま
    const SIDE_TREE_JSON: &str = r#"{
  "id": "root",
  "type": "row",
  "options": {
    "space_marks": { "kind": "choice", "label": "Space marks", "default": "color", "choices": [ { "value": "color", "label": "Color" }, { "value": "letter", "label": "Letter" } ] }
  },
  "titlebar": "none",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "size": { "px": 268 },
      "children": [
        { "id": "sidebar-top", "type": "block", "size": { "px": 46 }, "content": { "mod": "sheet-side", "props": { "part": "top" } } },
        {
          "id": "sidebar-lists",
          "type": "stack",
          "active": "convo",
          "header": { "content": { "mod": "pjp-sidebar-tabs", "props": { "stack": "sidebar-lists" } }, "height": 36 },
          "divider": { "width": 1, "color": "border", "hover": "accent", "active": "accent" },
          "children": [
            { "id": "convo", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-convo-tree" } },
            { "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-spaces" } },
            { "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "sheet-side", "props": { "part": "agents" } } }
          ]
        },
        { "id": "sidebar-footer", "type": "block", "size": { "px": 32 }, "content": { "mod": "sheet-side", "props": { "part": "foot" } } }
      ]
    },
    {
      "id": "main",
      "type": "block",
      "content": { "tab": "active", "pane": { "header": { "content": { "mod": "sheet-pane" } } } }
    }
  ]
}
"#;
    /// SIDE_JSON に 4 タブ (ConvTree・MQ・Spaces・Agents) を入れた形
    const SIDE_TREE_MQ_JSON: &str = r#"{
  "id": "root",
  "type": "row",
  "options": {
    "space_marks": { "kind": "choice", "label": "Space marks", "default": "color", "choices": [ { "value": "color", "label": "Color" }, { "value": "letter", "label": "Letter" } ] }
  },
  "titlebar": "none",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "size": { "px": 268 },
      "children": [
        { "id": "sidebar-top", "type": "block", "size": { "px": 46 }, "content": { "mod": "sheet-side", "props": { "part": "top" } } },
        {
          "id": "sidebar-lists",
          "type": "stack",
          "active": "convo",
          "header": { "content": { "mod": "pjp-sidebar-tabs", "props": { "stack": "sidebar-lists" } }, "height": 36 },
          "divider": { "width": 1, "color": "border", "hover": "accent", "active": "accent" },
          "children": [
            { "id": "convo", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-convo-tree" } },
            { "id": "mq", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-mq-sidebar" } },
            { "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-spaces" } },
            { "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "sheet-side", "props": { "part": "agents" } } }
          ]
        },
        { "id": "sidebar-footer", "type": "block", "size": { "px": 32 }, "content": { "mod": "sheet-side", "props": { "part": "foot" } } }
      ]
    },
    {
      "id": "main",
      "type": "block",
      "content": { "tab": "active", "pane": { "header": { "content": { "mod": "sheet-pane" } } } }
    }
  ]
}
"#;
    /// SIDE_JSON に 4 タブ + 要判断トレイ (sidebar-attention) を入れた形
    const SIDE_TREE_MQ_ATTENTION_JSON: &str = r#"{
  "id": "root",
  "type": "row",
  "options": {
    "space_marks": { "kind": "choice", "label": "Space marks", "default": "color", "choices": [ { "value": "color", "label": "Color" }, { "value": "letter", "label": "Letter" } ] }
  },
  "titlebar": "none",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "size": { "px": 268 },
      "children": [
        { "id": "sidebar-top", "type": "block", "size": { "px": 46 }, "content": { "mod": "sheet-side", "props": { "part": "top" } } },
        {
          "id": "sidebar-lists",
          "type": "stack",
          "active": "convo",
          "header": { "content": { "mod": "pjp-sidebar-tabs", "props": { "stack": "sidebar-lists" } }, "height": 36 },
          "divider": { "width": 1, "color": "border", "hover": "accent", "active": "accent" },
          "children": [
            { "id": "convo", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-convo-tree" } },
            { "id": "mq", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-mq-sidebar" } },
            { "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-spaces" } },
            { "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "sheet-side", "props": { "part": "agents" } } }
          ]
        },
        { "id": "sidebar-attention", "type": "block", "size": { "px": 68 }, "hidden": true, "content": { "mod": "pjp-attention-tray" } },
        { "id": "sidebar-footer", "type": "block", "size": { "px": 32 }, "content": { "mod": "sheet-side", "props": { "part": "foot" } } }
      ]
    },
    {
      "id": "main",
      "type": "block",
      "content": { "tab": "active", "pane": { "header": { "content": { "mod": "sheet-pane" } } } }
    }
  ]
}
"#;
    /// 同梱の main (0.1.19・0.1.20) で work と末尾 8px 余白 work-bottom を含む形
    const SIDE_WORK_JSON: &str = r#"{
  "id": "root",
  "type": "row",
  "options": {
    "space_marks": { "kind": "choice", "label": "Space marks", "default": "color", "choices": [ { "value": "color", "label": "Color" }, { "value": "letter", "label": "Letter" } ] }
  },
  "titlebar": "none",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "size": { "px": 268 },
      "children": [
        { "id": "sidebar-top", "type": "block", "size": { "px": 46 }, "content": { "mod": "sheet-side", "props": { "part": "top" } } },
        {
          "id": "sidebar-lists",
          "type": "column",
          "divider": { "width": 1, "color": "border", "hover": "accent", "active": "accent" },
          "children": [
            { "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "sheet-side", "props": { "part": "spaces" } } },
            { "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "sheet-side", "props": { "part": "agents" } } }
          ]
        },
        { "id": "sidebar-footer", "type": "block", "size": { "px": 32 }, "content": { "mod": "sheet-side", "props": { "part": "foot" } } }
      ]
    },
    {
      "id": "work",
      "type": "column",
      "resizable": false,
      "children": [
        { "id": "main", "type": "block", "content": { "tab": "active", "pane": { "header": { "content": { "mod": "sheet-pane" } } } } },
        { "id": "work-bottom", "type": "row", "size": { "px": 8 }, "children": [] }
      ]
    }
  ]
}
"#;
    /// SIDE_WORK_JSON に 4 タブ + 要判断トレイ + work-bottom 内 nav-history を入れた形
    const SIDE_WORK_ALL_JSON: &str = r#"{
  "id": "root",
  "type": "row",
  "options": {
    "space_marks": { "kind": "choice", "label": "Space marks", "default": "color", "choices": [ { "value": "color", "label": "Color" }, { "value": "letter", "label": "Letter" } ] }
  },
  "titlebar": "none",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "size": { "px": 268 },
      "children": [
        { "id": "sidebar-top", "type": "block", "size": { "px": 46 }, "content": { "mod": "sheet-side", "props": { "part": "top" } } },
        {
          "id": "sidebar-lists",
          "type": "stack",
          "active": "convo",
          "header": { "content": { "mod": "pjp-sidebar-tabs", "props": { "stack": "sidebar-lists" } }, "height": 36 },
          "divider": { "width": 1, "color": "border", "hover": "accent", "active": "accent" },
          "children": [
            { "id": "convo", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-convo-tree" } },
            { "id": "mq", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-mq-sidebar" } },
            { "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "pjp-spaces" } },
            { "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "sheet-side", "props": { "part": "agents" } } }
          ]
        },
        { "id": "sidebar-attention", "type": "block", "size": { "px": 68 }, "hidden": true, "content": { "mod": "pjp-attention-tray" } },
        { "id": "sidebar-footer", "type": "block", "size": { "px": 32 }, "content": { "mod": "sheet-side", "props": { "part": "foot" } } }
      ]
    },
    {
      "id": "work",
      "type": "column",
      "resizable": false,
      "children": [
        { "id": "main", "type": "block", "content": { "tab": "active", "pane": { "header": { "content": { "mod": "sheet-pane" } } } } },
        {
          "id": "work-bottom",
          "type": "row",
          "size": { "px": 8 },
          "children": [
            { "id": "nav-history", "type": "block", "content": { "mod": "pjp-nav-history" } }
          ]
        }
      ]
    }
  ]
}
"#;
    /// 旧版 main (0.1.18。work-bottom が無く work column のみ) の縮約形
    const WORK_FALLBACK_JSON: &str = r#"{
  "id": "root",
  "type": "row",
  "titlebar": "none",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "size": { "px": 268 },
      "children": [
        {
          "id": "sidebar-lists",
          "type": "column",
          "children": [
            { "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "spaces" } },
            { "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "agents" } }
          ]
        }
      ]
    },
    {
      "id": "work",
      "type": "column",
      "resizable": false,
      "children": [
        { "id": "main", "type": "block", "content": { "tab": "active" } },
        { "id": "status", "type": "block", "size": { "px": 28 }, "content": { "mod": "workspace-status" } }
      ]
    }
  ]
}
"#;
    const CLONED_FROM: &str = r#"{"name":"main","version":"0.1.15"}"#;
    const CLONE_ARGS: &str = "do layout.clone {\"name\":\"main\",\"as\":\"pjp-main\"}";
    /// mod の元 (dotfiles の repo の中)
    const SRC: &str = "dotfiles/win/herdr-app/mods/pjp-spaces";

    struct Env {
        t: TempDir,
    }

    impl Env {
        fn new() -> Self {
            let t = TempDir::new("herdr-app-pjp-spaces");
            t.write("dotfiles/README.md", "dotfiles\n");
            t.write(&format!("{SRC}/main.js"), MAIN_JS);
            t.write(&format!("{SRC}/mod.json"), MOD_JSON);
            t.write("home/.config/herdr-app/layouts/main.json", BASE_JSON);
            let e = Env { t };
            e.show("main");
            // herdr-app-mods (同じ order 98 で先に流れる) が dotfiles の pjp-sidebar-tabs を置いた後
            e.place_tabs(TABS_MOD_JSON);
            e
        }

        /// herdr-app の home に pjp-sidebar-tabs を置く (herdr-app-mods の代わり)
        fn place_tabs(&self, mod_json: &str) {
            self.t.write(
                "home/.config/herdr-app/mods/pjp-sidebar-tabs/main.js",
                TABS_MAIN_JS,
            );
            self.t.write(
                "home/.config/herdr-app/mods/pjp-sidebar-tabs/mod.json",
                mod_json,
            );
        }

        /// herdr-app の home に pjp-convo-tree を置く (herdr-app-mods の代わり)
        fn place_tree(&self, mod_json: &str) {
            self.t.write(
                "home/.config/herdr-app/mods/pjp-convo-tree/main.js",
                "// pjp-convo-tree\n",
            );
            self.t.write(
                "home/.config/herdr-app/mods/pjp-convo-tree/mod.json",
                mod_json,
            );
        }

        /// herdr-app の home から pjp-convo-tree を外す
        fn remove_tree(&self) {
            std::fs::remove_dir_all(self.home("mods/pjp-convo-tree")).unwrap();
        }

        /// herdr-app の home に pjp-mq-sidebar を置く (herdr-app-mods の代わり)
        fn place_mq(&self, mod_json: &str) {
            self.t.write(
                "home/.config/herdr-app/mods/pjp-mq-sidebar/main.js",
                "// pjp-mq-sidebar\n",
            );
            self.t.write(
                "home/.config/herdr-app/mods/pjp-mq-sidebar/mod.json",
                mod_json,
            );
        }

        /// herdr-app の home から pjp-mq-sidebar を外す
        fn remove_mq(&self) {
            std::fs::remove_dir_all(self.home("mods/pjp-mq-sidebar")).unwrap();
        }

        /// herdr-app の home に pjp-attention-tray を置く (herdr-app-mods の代わり)
        fn place_attention(&self, mod_json: &str) {
            self.t.write(
                "home/.config/herdr-app/mods/pjp-attention-tray/main.js",
                "// pjp-attention-tray\n",
            );
            self.t.write(
                "home/.config/herdr-app/mods/pjp-attention-tray/mod.json",
                mod_json,
            );
        }

        /// herdr-app の home から pjp-attention-tray を外す
        fn remove_attention(&self) {
            std::fs::remove_dir_all(self.home("mods/pjp-attention-tray")).unwrap();
        }

        /// herdr-app の home に pjp-nav-history を置く (herdr-app-mods の代わり)
        fn place_nav_history(&self, mod_json: &str) {
            self.t.write(
                "home/.config/herdr-app/mods/pjp-nav-history/main.js",
                "// pjp-nav-history\n",
            );
            self.t.write(
                "home/.config/herdr-app/mods/pjp-nav-history/mod.json",
                mod_json,
            );
        }

        /// herdr-app の home から pjp-nav-history を外す
        fn remove_nav_history(&self) {
            std::fs::remove_dir_all(self.home("mods/pjp-nav-history")).unwrap();
        }

        /// herdr-app の home から pjp-sidebar-tabs を外す (herdr-app-mods が流れていない・repo から消えた)
        fn remove_tabs(&self) {
            std::fs::remove_dir_all(self.home("mods/pjp-sidebar-tabs")).unwrap();
        }

        /// 既定の home の下のパス
        fn home(&self, rel: &str) -> PathBuf {
            join_segments(
                &self.t.path().join("home"),
                &format!(".config/herdr-app/{rel}"),
            )
        }

        fn read(&self, rel: &str) -> String {
            std::fs::read_to_string(self.home(rel)).unwrap()
        }

        fn layout(&self) -> OValue {
            OValue::parse(&self.read("layouts/pjp-main.json")).unwrap()
        }

        /// 表示している layout (shared.json の layout) を替える (herdr-app の ctrl-shift-l の代わり)
        fn show(&self, name: &str) {
            self.t.write(
                "home/.config/herdr-app/shared.json",
                &format!("{{\"layout\":\"{name}\",\"space.colors\":{{}}}}\n"),
            );
        }

        fn record(&self) -> serde_json::Map<String, serde_json::Value> {
            let text =
                std::fs::read_to_string(self.t.path().join("state").join(RECORD_FILE)).unwrap();
            match serde_json::from_str(&text).unwrap() {
                serde_json::Value::Object(m) => m,
                other => panic!("{other:?}"),
            }
        }

        fn layout_key(&self) -> String {
            self.home("layouts/pjp-main.json")
                .to_string_lossy()
                .into_owned()
        }

        /// herdr-app の layout.clone を真似る偽の口 (herdr-app は PATH にある)
        fn sys(&self) -> FakeSys {
            let home = self.home("");
            FakeSys::new(move |c| fake_clone(&home, c)).with_program("herdr-app", "herdr-app")
        }

        fn run_with(&self, mode: Mode, sys: &FakeSys) -> (Vec<Outcome>, String) {
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: self.t.path().join("dotfiles"),
                    roots: Roots::from_home(&self.t.path().join("home")),
                    state_dir: self.t.path().join("state"),
                    host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                    sys,
                    out: &mut out,
                };
                HerdrAppPjpSpaces.run(&mut ctx, mode)
            };
            (o, String::from_utf8(out).unwrap())
        }

        /// 流して、結果・出力・打ったコマンドを返す
        fn run(&self, mode: Mode) -> (Vec<Outcome>, String, Vec<String>) {
            let sys = self.sys();
            let (o, out) = self.run_with(mode, &sys);
            (o, out, sys.call_args())
        }
    }

    /// herdr-app の `do layout.clone` の偽物: main の写しに cloned_from を足して書き (数は herdr-app が書くように小数、改行は CRLF)、
    /// 表示を pjp-main に替える。ほかのコマンドは打たない約束なので落とす
    fn fake_clone(home: &Path, c: &CommandSpec) -> RunResult {
        assert_eq!(
            c.args_lossy().join(" "),
            CLONE_ARGS,
            "打つのは layout.clone だけ"
        );
        let base = std::fs::read_to_string(home.join("layouts").join("main.json")).unwrap();
        let mut v = OValue::parse(&base).unwrap();
        floats(&mut v);
        v.set(
            "cloned_from",
            OValue::parse(r#"{"name":"main","version":"0.1.15"}"#).unwrap(),
        );
        std::fs::write(
            home.join("layouts").join("pjp-main.json"),
            v.to_pretty().replace('\n', "\r\n"),
        )
        .unwrap();
        std::fs::write(home.join("shared.json"), "{\"layout\":\"pjp-main\"}\n").unwrap();
        RunResult {
            exit: Exit::Code(0),
            output: vec!["{}".to_string()],
        }
    }

    /// 人が打つ `herdr-app do layout.clone` (偽の口に直に渡す)
    fn clone_spec() -> CommandSpec {
        CommandSpec::new("herdr-app")
            .arg("do")
            .arg("layout.clone")
            .arg("{\"name\":\"main\",\"as\":\"pjp-main\"}")
    }

    fn floats(v: &mut OValue) {
        match v {
            OValue::Number(n) => {
                if let Some(f) = n.as_f64().and_then(serde_json::Number::from_f64) {
                    *n = f;
                }
            }
            OValue::Array(items) => items.iter_mut().for_each(floats),
            OValue::Object(entries) => entries.iter_mut().for_each(|(_, v)| floats(v)),
            _ => {}
        }
    }

    fn kinds(o: &[Outcome]) -> Vec<Kind> {
        o.iter().map(|x| x.kind).collect()
    }

    /// 手で書いた期待値の layout に、偽の clone が残す cloned_from を足したもの (runner は cloned_from を末尾に残す)
    fn expected(json: &str) -> OValue {
        let mut v = OValue::parse(json).unwrap();
        v.set("cloned_from", OValue::parse(CLONED_FROM).unwrap());
        v
    }

    /// layout の中の、ある id の node (子も含めて)
    fn node(layout: &OValue, id: &str) -> Option<OValue> {
        if matches!(layout.get("id"), Some(OValue::String(s)) if s == id) {
            return Some(layout.clone());
        }
        match layout.get("children") {
            Some(OValue::Array(items)) => items.iter().find_map(|c| node(c, id)),
            _ => None,
        }
    }

    /// layout の中の、ある id の node の content.mod
    fn mod_of(layout: &OValue, id: &str) -> Option<String> {
        let found = nodes(layout).remove(id)?;
        match found.get("content")?.get("mod")? {
            OValue::String(s) => Some(s.clone()),
            _ => None,
        }
    }

    const APPLY: Mode = Mode::Apply { force: false };
    const FORCE: Mode = Mode::Apply { force: true };

    #[test]
    fn installs_the_mod_and_clones_the_layout_once() {
        let e = Env::new();
        // herdr-app が mod のフォルダに書くファイルは、元にあっても配らない
        e.t.write(&format!("{SRC}/gpui-kit.d.ts"), "declare module;\n");
        for mode in [Mode::Check, Mode::DryRun { force: false }] {
            let (o, out, calls) = e.run(mode);
            assert_eq!(
                kinds(&o),
                vec![Kind::Missing, Kind::Missing],
                "{mode:?} {o:?}\n{out}"
            );
            assert!(
                calls.is_empty(),
                "{mode:?} は herdr-app を打たない: {calls:?}"
            );
            assert!(!e.home("mods/pjp-spaces").exists(), "{mode:?} は書かない");
            assert!(!e.home("layouts/pjp-main.json").exists());
            assert!(o[1].text.contains("画面が替わる"), "{o:?}");
        }
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(
            o[0].text
                .starts_with("mod pjp-spaces: 追加 2 / 更新 0 / 削除 0 / 同じ 0 / 飛ばした 0"),
            "{o:?}"
        );
        assert_eq!(calls, vec![CLONE_ARGS.to_string()]);
        assert!(
            out.contains("表示する layout を main から pjp-main に替えます"),
            "{out}"
        );
        let at = |s: &str| out.find(s).unwrap_or_else(|| panic!("{s} が無い\n{out}"));
        assert!(
            at("コピーしました: mods/pjp-spaces/mod.json")
                < at("コピーしました: mods/pjp-spaces/main.js"),
            "mod.json を先に置く"
        );
        assert_eq!(e.read("mods/pjp-spaces/main.js"), MAIN_JS);
        assert_eq!(e.read("mods/pjp-spaces/mod.json"), MOD_JSON);
        assert!(!e.home("mods/pjp-spaces/gpui-kit.d.ts").exists());
        // clone の写しを、main の spaces を pjp-spaces に替え、sidebar-lists をタブの stack にした形 + cloned_from に書き直す (数は main のまま)
        let layout = e.layout();
        assert_eq!(mod_of(&layout, "spaces").as_deref(), Some("pjp-spaces"));
        assert_eq!(mod_of(&layout, "agents").as_deref(), Some("agents"));
        let want = expected(TABBED_JSON);
        assert_eq!(layout, want);
        assert_eq!(e.read("layouts/pjp-main.json"), want.to_pretty());
        assert_eq!(
            e.read("layouts/main.json"),
            BASE_JSON,
            "同梱の main は直さない"
        );
        let rec = e.record();
        assert_eq!(rec.len(), 3, "{rec:?}");
        assert_eq!(
            rec.get(&e.layout_key()).and_then(|v| v.as_str()),
            Some(fsutil::sha256_bytes(want.to_pretty().as_bytes()).as_str())
        );
        // 2 回目は揃っていて、herdr-app を打たない
        for mode in [Mode::Check, APPLY] {
            let (o, out, calls) = e.run(mode);
            assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{mode:?} {o:?}\n{out}");
            assert!(calls.is_empty(), "{calls:?}");
            assert!(
                o[1].notes
                    .iter()
                    .all(|n| n.contains("ConvTree のタブを足さない")
                        || n.contains("MQ のタブを足さない")
                        || n.contains("要判断トレイ (sidebar-attention) を足さない")
                        || n.contains("履歴ナビゲーション (nav-history) を足さない")),
                "表示は pjp-main (ConvTree・MQ・要判断トレイ・履歴ナビゲーションの mod は置いていない): {o:?}"
            );
        }
    }

    /// mod の元は dotfiles の repo の中 (claude-skills の clone は無くてよい)。repo に無ければ ⚠ で何も書かない
    #[test]
    fn takes_the_mod_from_the_dotfiles_repo() {
        let e = Env::new();
        assert!(!e.t.path().join("claude-skills").exists());
        let (o, out, _) = e.run(Mode::Check);
        assert!(
            out.contains(&format!(
                "mod の元: {}",
                join_segments(e.t.path(), SRC).display()
            )),
            "{out}"
        );
        assert_eq!(
            kinds(&o),
            vec![Kind::Missing, Kind::Missing],
            "{o:?}\n{out}"
        );
        std::fs::remove_dir_all(e.t.path().join(SRC)).unwrap();
        for mode in [Mode::Check, APPLY] {
            let (o, out, calls) = e.run(mode);
            assert_eq!(kinds(&o), vec![Kind::Manual], "{mode:?} {o:?}\n{out}");
            assert!(
                o[0].text.contains("dotfiles の clone に pjp-spaces が無い"),
                "{o:?}"
            );
            assert!(calls.is_empty());
        }
        assert!(!e.home("mods/pjp-spaces").exists());
        assert!(!e.t.path().join("state").join(RECORD_FILE).exists());
    }

    /// 前の手順 (元は claude-skills の clone) が置いた mod と記録 (置き先のパスと sha256。元は持たない) を引き継ぐ: 置き先の中身が今の元と同じなら
    /// 記録だけ (書かない)・記録どおりの前の写しは上書き・手で直したものは衝突 (--force で上書き)
    #[test]
    fn inherits_what_the_earlier_step_placed() {
        /// 前の手順が置いた形: 置き先の中身と、前の手順が書いた記録の sha256 の中身
        fn earlier(e: &Env, placed_js: &str, recorded_js: &str) {
            e.t.write("home/.config/herdr-app/mods/pjp-spaces/main.js", placed_js);
            e.t.write("home/.config/herdr-app/mods/pjp-spaces/mod.json", MOD_JSON);
            let mut r = Records::load(&e.t.path().join("state").join(RECORD_FILE)).unwrap();
            r.set(
                &e.home("mods/pjp-spaces/main.js").to_string_lossy(),
                &fsutil::sha256_bytes(recorded_js.as_bytes()),
            );
            r.set(
                &e.home("mods/pjp-spaces/mod.json").to_string_lossy(),
                &fsutil::sha256_bytes(MOD_JSON.as_bytes()),
            );
            r.save_if_changed().unwrap();
        }
        let old_js = "// pjp-spaces (前の手順の元)\n";

        // 同じ中身: 記録だけ (書かない)
        let e = Env::new();
        earlier(&e, MAIN_JS, MAIN_JS);
        for mode in [Mode::Check, APPLY] {
            let (o, out, _) = e.run(mode);
            assert_eq!(o[0].kind, Kind::Ok, "{mode:?} {o:?}\n{out}");
            assert!(
                o[0].text
                    .starts_with("mod pjp-spaces: 追加 0 / 更新 0 / 削除 0 / 同じ 2 / 飛ばした 0"),
                "{mode:?} {o:?}"
            );
        }
        assert_eq!(e.read("mods/pjp-spaces/main.js"), MAIN_JS);

        // 記録どおりの前の写し: 今の元で上書きする
        let e = Env::new();
        earlier(&e, old_js, old_js);
        let (o, out, _) = e.run(Mode::Check);
        assert_eq!(o[0].kind, Kind::Fix, "{o:?}\n{out}");
        assert!(
            out.contains("上書きする (apply で): mods/pjp-spaces/main.js"),
            "{out}"
        );
        let (o, out, _) = e.run(APPLY);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert!(o[0].text.contains("更新 1"), "{o:?}");
        assert_eq!(e.read("mods/pjp-spaces/main.js"), MAIN_JS);
        assert_eq!(
            e.record()
                .get(&*e.home("mods/pjp-spaces/main.js").to_string_lossy())
                .and_then(|v| v.as_str()),
            Some(fsutil::sha256_bytes(MAIN_JS.as_bytes()).as_str())
        );

        // 前の写しを手で直した: 衝突 (--force で上書き)
        let e = Env::new();
        earlier(&e, "// 手で直した\n", old_js);
        let (o, out, _) = e.run(APPLY);
        assert_eq!(o[1].kind, Kind::Manual, "{o:?}\n{out}");
        assert!(
            o[1].notes.iter().any(|n| n
                .starts_with("mods/pjp-spaces/main.js (中身が違う。Windows 側で変わった")
                && n.contains("dotfiles の win/herdr-app/mods/pjp-spaces へ取り込む")),
            "{o:?}"
        );
        assert_eq!(e.read("mods/pjp-spaces/main.js"), "// 手で直した\n");
        let (o, out, _) = e.run(FORCE);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}\n{out}");
        assert_eq!(e.read("mods/pjp-spaces/main.js"), MAIN_JS);
    }

    #[test]
    fn keeps_placed_files_when_the_mod_leaves_the_repo() {
        let e = Env::new();
        e.run(APPLY);
        std::fs::remove_dir_all(e.t.path().join(SRC)).unwrap();
        for mode in [Mode::Check, FORCE] {
            let (o, out, calls) = e.run(mode);
            assert_eq!(kinds(&o), vec![Kind::Manual], "{mode:?} {o:?}\n{out}");
            assert!(o[0].text.contains("前に置いた mod と layout"), "{o:?}");
            assert!(calls.is_empty());
        }
        assert_eq!(e.read("mods/pjp-spaces/main.js"), MAIN_JS);
        assert!(e.home("layouts/pjp-main.json").is_file());
    }

    #[test]
    fn refuses_mods_that_would_dock_or_cannot_load() {
        let e = Env::new();
        e.t.write(&format!("{SRC}/mod.json"), "{ \"place\": \"left\" }\n");
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Manual], "{o:?}\n{out}");
        assert!(o[0].text.contains("place が none でない (left)"), "{o:?}");
        assert!(calls.is_empty());
        assert!(!e.home("mods/pjp-spaces").exists());
        e.t.write(&format!("{SRC}/mod.json"), MOD_JSON);
        std::fs::remove_file(e.t.path().join(SRC).join("main.js")).unwrap();
        let (o, _, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Manual], "{o:?}");
        assert!(o[0].text.contains("main.js が無い"), "{o:?}");
        assert!(!e.home("mods/pjp-spaces").exists());
    }

    #[test]
    fn does_not_switch_away_from_another_layout() {
        let e = Env::new();
        e.show("win98");
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Info], "{o:?}\n{out}");
        assert!(o[1].text.contains("表示している layout が win98"), "{o:?}");
        assert!(calls.is_empty(), "{calls:?}");
        assert!(!e.home("layouts/pjp-main.json").exists());
        assert_eq!(e.read("mods/pjp-spaces/main.js"), MAIN_JS, "mod は置く");
        // main に戻せば次の apply で作る
        e.show("main");
        let (o, _, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
        assert_eq!(calls, vec![CLONE_ARGS.to_string()]);
    }

    #[test]
    fn needs_herdr_app_and_its_main_layout() {
        let e = Env::new();
        // herdr-app が PATH にも公式の置き場所にも無い
        let sys = FakeSys::new(|_| unreachable!("打たない"));
        let (o, out) = e.run_with(APPLY, &sys);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}\n{out}");
        assert!(o[1].text.contains("herdr-app が見つからない"), "{o:?}");
        // 同梱の main に spaces の block が無い (形が変わった)
        e.t.write(
            "home/.config/herdr-app/layouts/main.json",
            &BASE_JSON.replace("\"spaces\" }", "\"other\" }"),
        );
        let (o, _, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}");
        assert!(o[1].text.contains("spaces を指す block"), "{o:?}");
        assert!(calls.is_empty());
        // 0.1.19 からの形 (sheet-side) でも、spaces の部分が無ければ同じ
        e.t.write(
            "home/.config/herdr-app/layouts/main.json",
            &SIDE_JSON.replace("\"part\": \"spaces\"", "\"part\": \"other\""),
        );
        let (o, _, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}");
        assert!(
            o[1].text
                .contains("spaces を指す block (content.mod が spaces か、sheet-side で props.part が spaces) が無い"),
            "{o:?}"
        );
        assert!(calls.is_empty());
        // 同梱の main が無い (herdr-app をまだ起こしていない): mod も置かない
        let e = Env::new();
        std::fs::remove_file(e.home("layouts/main.json")).unwrap();
        for mode in [Mode::Check, APPLY] {
            let (o, out, calls) = e.run(mode);
            assert_eq!(kinds(&o), vec![Kind::Manual], "{mode:?} {o:?}\n{out}");
            assert!(o[0].text.contains("同梱の layout main が無い"), "{o:?}");
            assert!(calls.is_empty());
        }
        assert!(
            !e.home("mods/pjp-spaces").exists(),
            "herdr-app の home に mod を作らない"
        );
        assert!(!e.home("layouts/pjp-main.json").exists());
    }

    #[test]
    fn failed_clone_leaves_no_layout_record() {
        let e = Env::new();
        let sys = FakeSys::new(|_| RunResult {
            exit: Exit::Code(1),
            output: vec!["{ \"error\": \"Herdr isn't running\" }".to_string()],
        })
        .with_program("herdr-app", "herdr-app");
        let (o, out) = e.run_with(APPLY, &sys);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Failed], "{o:?}\n{out}");
        assert!(o[1].text.contains("Herdr isn't running"), "{o:?}");
        assert!(!e.record().contains_key(&e.layout_key()));
        // 窓を開いて流し直せば作る (前に作った記録が無いので)
        let (o, _, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
        assert_eq!(calls, vec![CLONE_ARGS.to_string()]);
    }

    #[test]
    fn follows_a_changed_main_layout() {
        let e = Env::new();
        e.run(APPLY);
        // herdr-app を上げて main が変わった: sidebar の幅と、新しい block
        let changed = BASE_JSON.replace("\"px\": 268", "\"px\": 300").replace(
            "{ \"id\": \"agents\"",
            "{ \"id\": \"hint\", \"type\": \"block\" },\n        { \"id\": \"agents\"",
        );
        e.t.write("home/.config/herdr-app/layouts/main.json", &changed);
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Fix], "{o:?}\n{out}");
        assert!(
            o[1].text
                .contains("変わった node: sidebar / 増えた node: hint"),
            "{o:?}"
        );
        assert!(calls.is_empty());
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty(), "clone し直さない: {calls:?}");
        let layout = e.layout();
        assert!(nodes(&layout).contains_key("hint"));
        assert_eq!(mod_of(&layout, "spaces").as_deref(), Some("pjp-spaces"));
        assert_eq!(
            layout.get("cloned_from"),
            Some(&OValue::parse(r#"{"name":"main","version":"0.1.15"}"#).unwrap()),
            "cloned_from は残す"
        );
        let (o, _, _) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
    }

    #[test]
    fn hand_edited_layout_conflicts_until_forced() {
        let e = Env::new();
        e.run(APPLY);
        let mut edited = e.layout();
        edited.set("theme", OValue::String("graphite".into()));
        std::fs::write(e.home("layouts/pjp-main.json"), edited.to_pretty()).unwrap();
        for mode in [Mode::Check, APPLY] {
            let (o, out, _) = e.run(mode);
            assert_eq!(
                kinds(&o),
                vec![Kind::Ok, Kind::Manual],
                "{mode:?} {o:?}\n{out}"
            );
            assert!(
                o[1].text.contains("中身が違う (Windows 側で変わった)")
                    && o[1].text.contains("--force"),
                "{o:?}"
            );
        }
        assert_eq!(e.layout(), edited, "衝突したら書かない");
        let (o, out, calls) = e.run(FORCE);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty());
        assert_eq!(e.layout().get("theme"), None);
    }

    #[test]
    fn adopts_clones_and_resaves_of_main() {
        let e = Env::new();
        // 指揮役が手で layout.clone した (spaces のまま。記録が無い)
        fake_clone(&e.home(""), &clone_spec());
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Missing, Kind::Fix], "{o:?}\n{out}");
        assert!(
            o[1].text.contains("main の写し (layout.clone) を引き取り"),
            "{o:?}"
        );
        assert!(calls.is_empty());
        let (o, _, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
        assert!(calls.is_empty());
        assert_eq!(mod_of(&e.layout(), "spaces").as_deref(), Some("pjp-spaces"));
        assert!(e.record().contains_key(&e.layout_key()));
        // 記録があっても、中身が同じで書き方だけ違う (CRLF で保存し直した) なら書き直す
        let text = e.read("layouts/pjp-main.json");
        std::fs::write(e.home("layouts/pjp-main.json"), text.replace('\n', "\r\n")).unwrap();
        let (o, out, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(o[1].text.contains("書き方だけが違う"), "{o:?}");
        assert_eq!(e.read("layouts/pjp-main.json"), text);
        // 記録があっても、人が clone し直した (spaces のまま) なら引き取る
        fake_clone(&e.home(""), &clone_spec());
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(o[1].text.contains("引き取り"), "{o:?}");
        assert!(calls.is_empty());
        assert_eq!(e.read("layouts/pjp-main.json"), text);
    }

    #[test]
    fn removed_layout_stays_removed_even_with_force() {
        let e = Env::new();
        e.run(APPLY);
        // 切り戻し: 表示を main に戻し、配ったファイルを外す
        e.show("main");
        std::fs::remove_file(e.home("layouts/pjp-main.json")).unwrap();
        std::fs::remove_dir_all(e.home("mods/pjp-spaces")).unwrap();
        for mode in [Mode::Check, APPLY, FORCE] {
            let (o, out, calls) = e.run(mode);
            assert_eq!(kinds(&o), vec![Kind::Info], "{mode:?} {o:?}\n{out}");
            assert!(
                o[0].text.contains("mod も layout も置かない")
                    && o[0].text.contains("--force でも戻さない"),
                "{o:?}"
            );
            assert!(calls.is_empty(), "{mode:?} は表示を替えない: {calls:?}");
        }
        assert!(!e.home("layouts/pjp-main.json").exists());
        assert!(!e.home("mods/pjp-spaces").exists(), "外したままにする");
        // 戻す: 人が main を clone し直し (表示が替わる)、apply が mod を置いて差し替える (runner は clone を打たない)
        fake_clone(&e.home(""), &clone_spec());
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(o[0].text.contains("追加 2"), "{o:?}");
        assert!(
            o[1].text.contains("main の写し (layout.clone) を引き取り"),
            "{o:?}"
        );
        assert!(calls.is_empty(), "{calls:?}");
        assert_eq!(mod_of(&e.layout(), "spaces").as_deref(), Some("pjp-spaces"));
    }

    #[test]
    fn escape_hatch_file_can_be_renamed_back() {
        let e = Env::new();
        e.run(APPLY);
        // 逃げ道のキー: 表示中の layout を退けて main に戻す
        let reset = e.home("layouts/pjp-main.json.reset-20261117T2300");
        std::fs::rename(e.home("layouts/pjp-main.json"), &reset).unwrap();
        e.show("main");
        let (o, _, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Info], "{o:?}");
        assert!(calls.is_empty());
        // 名前を戻せば、記録どおりの中身として揃う (表示は替えない。※ で替え方を添える)
        std::fs::rename(&reset, e.home("layouts/pjp-main.json")).unwrap();
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty());
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.starts_with("表示している layout は main。")),
            "{o:?}"
        );
    }

    /// 同じ home を別の綴りで書いても (HERDR_APP_HOME を / で書いた Windows など)、layout の記録を引く (作り直さず、外したままも保つ)
    #[test]
    fn layout_record_follows_the_home_spelling() {
        let e = Env::new();
        let plain = e.home("").to_string_lossy().into_owned();
        let other = if cfg!(windows) {
            plain.replace('\\', "/")
        } else {
            plain.replacen("/home/", "//home/", 1)
        };
        assert_ne!(plain, other);
        let sys = |h: &str| {
            let home = e.home("");
            FakeSys::new(move |c| fake_clone(&home, c))
                .with_program("herdr-app", "herdr-app")
                .with_env("HERDR_APP_HOME", h)
        };
        let (o, out) = e.run_with(APPLY, &sys(&plain));
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        let s = sys(&other);
        let (o, out) = e.run_with(APPLY, &s);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(s.call_args().is_empty(), "作り直さない");
        let rec = e.record();
        let layouts: Vec<&String> = rec
            .keys()
            .filter(|k| k.ends_with("pjp-main.json"))
            .collect();
        assert_eq!(layouts.len(), 1, "{rec:?}");
        assert!(
            layouts[0].starts_with(&other),
            "記録の鍵は今の綴りに寄る: {rec:?}"
        );
        // 外した後も、別の綴りで外したままと分かる
        std::fs::remove_file(e.home("layouts/pjp-main.json")).unwrap();
        e.show("main");
        let s = sys(&plain);
        let (o, out) = e.run_with(APPLY, &s);
        assert_eq!(kinds(&o), vec![Kind::Info], "{o:?}\n{out}");
        assert!(s.call_args().is_empty());
    }

    #[test]
    fn notes_layout_errors_only_when_not_written() {
        let e = Env::new();
        e.run(APPLY);
        e.t.write(
            "home/.config/herdr-app/layouts/pjp-main.error",
            "\nunknown mod: pjp-spaces\n",
        );
        let (o, out, _) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.contains("pjp-main.error: unknown mod: pjp-spaces")),
            "{o:?}"
        );
        // 書いた実行では見ない (前の中身のもの)
        e.t.write(
            "home/.config/herdr-app/layouts/main.json",
            &BASE_JSON.replace("\"px\": 268", "\"px\": 300"),
        );
        let (o, out, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(
            o[1].notes
                .iter()
                .all(|n| n.contains("ConvTree のタブを足さない")
                    || n.contains("MQ のタブを足さない")
                    || n.contains("要判断トレイ (sidebar-attention) を足さない")
                    || n.contains("履歴ナビゲーション (nav-history) を足さない")),
            "{o:?}"
        );
        // pjp-main を表示している間は、home の layout.error も見る
        std::fs::remove_file(e.home("layouts/pjp-main.error")).unwrap();
        e.t.write("home/.config/herdr-app/layout.error", "bad node\n");
        let (o, _, _) = e.run(Mode::Check);
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.contains("layout.error: bad node")),
            "{o:?}"
        );
        e.show("win98");
        let (o, _, _) = e.run(Mode::Check);
        assert!(
            !o[1].notes.iter().any(|n| n.contains("layout.error")),
            "表示が pjp-main でなければ見ない: {o:?}"
        );
    }

    #[test]
    fn notes_how_to_show_the_layout_and_prunes_removed_files() {
        let e = Env::new();
        e.t.write(&format!("{SRC}/dot.svg"), "<svg/>\n");
        e.run(APPLY);
        // ユーザーが ctrl-shift-l で main に戻した: 替え直さず、替え方を ※ で添える
        e.show("main");
        std::fs::remove_file(e.t.path().join(SRC).join("dot.svg")).unwrap();
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty());
        assert!(o[0].text.contains("削除 1"), "{o:?}");
        assert!(!e.home("mods/pjp-spaces/dot.svg").exists());
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.starts_with("表示している layout は main。")
                    && n.contains("layout.switch --name pjp-main")),
            "{o:?}"
        );
    }

    #[test]
    fn point_to_and_changed_nodes() {
        let mut v = OValue::parse(BASE_JSON).unwrap();
        let before = v.clone();
        assert_eq!(point_to(&mut v, "spaces", "pjp-spaces"), 1);
        assert_eq!(point_to(&mut v, "spaces", "pjp-spaces"), 0);
        assert_eq!(changed_nodes(&before, &v), "変わった node: spaces");
        assert_eq!(changed_nodes(&v, &v), "node の中身は同じ (書き方だけ)");
        // 数は値で比べる (herdr-app の写しの 268.0 と main の 268)
        let mut f = before.clone();
        floats(&mut f);
        assert_ne!(f, before);
        assert!(same(&f, &before));
        assert_eq!(changed_nodes(&f, &before), "node の中身は同じ (書き方だけ)");
        let gone = OValue::parse(r#"{"id":"root","children":[]}"#).unwrap();
        assert_eq!(
            changed_nodes(&before, &gone),
            "変わった node: root / 消えた node: agents・brand・main・sidebar・sidebar-lists・spaces"
        );
    }

    /// spaces を指す block は、0.1.18 までの形 (content.mod が spaces。mod の名前だけを替える) と、0.1.19 からの形 (sheet-side の spaces の
    /// 部分。mod の名前を替えて props の part を外す) の両方を替える。sheet-side のほかの部分・メニューは替えない
    #[test]
    fn point_spaces_takes_both_forms() {
        let content = |v: &OValue, id: &str| node(v, id).and_then(|n| n.get("content").cloned());
        let json = |s: &str| OValue::parse(s).unwrap();
        // 0.1.18 までの形
        let mut v = json(BASE_JSON);
        assert_eq!(point_spaces(&mut v), 1);
        assert_eq!(content(&v, "spaces"), Some(json(r#"{"mod":"pjp-spaces"}"#)));
        // 0.1.19 からの形: spaces の部分だけ。2 度目は替えるものが無い
        let mut v = json(SIDE_JSON);
        let before = v.clone();
        assert_eq!(point_spaces(&mut v), 1);
        assert_eq!(content(&v, "spaces"), Some(json(r#"{"mod":"pjp-spaces"}"#)));
        assert_eq!(changed_nodes(&before, &v), "変わった node: spaces");
        assert_eq!(point_spaces(&mut v), 0);
        // part が無い・null の sheet-side は spaces を描く。ほかの props は残し、object でない props は外す
        for (from, to) in [
            (r#"{"mod":"sheet-side"}"#, r#"{"mod":"pjp-spaces"}"#),
            (
                r#"{"mod":"sheet-side","props":{"part":null}}"#,
                r#"{"mod":"pjp-spaces"}"#,
            ),
            (
                r#"{"mod":"sheet-side","props":{"part":"spaces","x":1}}"#,
                r#"{"mod":"pjp-spaces","props":{"x":1}}"#,
            ),
            (
                r#"{"mod":"sheet-side","props":7}"#,
                r#"{"mod":"pjp-spaces"}"#,
            ),
            (
                r#"{"mod":"sheet-side","props":{"part":"spaces","menu":false}}"#,
                r#"{"mod":"pjp-spaces","props":{"menu":false}}"#,
            ),
        ] {
            let mut v = json(&format!(
                r#"{{"id":"spaces","type":"block","content":{from}}}"#
            ));
            assert_eq!(point_spaces(&mut v), 1, "{from}");
            assert_eq!(v.get("content"), Some(&json(to)), "{from}");
        }
        // ほかの部分・数でも文字でもない part・overlay のメニューは替えない
        for from in [
            r#"{"mod":"sheet-side","props":{"part":"agents"}}"#,
            r#"{"mod":"sheet-side","props":{"part":"top"}}"#,
            r#"{"mod":"sheet-side","props":{"part":1}}"#,
            r#"{"mod":"sheet-side","props":{"menu":"space","space":"s1"}}"#,
            r#"{"mod":"sheet-tabs"}"#,
        ] {
            let mut v = json(&format!(r#"{{"id":"x","type":"block","content":{from}}}"#));
            let before = v.clone();
            assert_eq!(point_spaces(&mut v), 0, "{from}");
            assert_eq!(v, before, "{from}");
        }
    }

    /// herdr-app 0.1.19 からの main (sheet-side) から初めて作る pjp-main (新しい PC): sheet-side の spaces の部分だけを pjp-spaces に替え、
    /// sidebar-lists をタブの stack にして ConvTree と MQ を足し、sidebar-lists 直下に要判断トレイ (sidebar-attention) を足す。
    /// Agents (sheet-side の agents)・sidebar の上 (top) と下 (foot)・options は main のまま。タブの mod が無ければ column のまま spaces の部分だけを替える
    #[test]
    fn replaces_the_sheet_side_spaces_part() {
        let e = Env::new();
        e.t.write("home/.config/herdr-app/layouts/main.json", SIDE_JSON);
        e.place_tree(TABS_MOD_JSON);
        e.place_mq(TABS_MOD_JSON);
        e.place_attention(TABS_MOD_JSON);
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert_eq!(calls, vec![CLONE_ARGS.to_string()]);
        assert_eq!(e.layout(), expected(SIDE_TREE_MQ_ATTENTION_JSON));
        assert_eq!(mod_of(&e.layout(), "agents").as_deref(), Some(SIDE));
        assert_eq!(
            mod_of(&e.layout(), "sidebar-attention").as_deref(),
            Some("pjp-attention-tray")
        );
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty());
        assert!(
            o[1].notes
                .iter()
                .all(|n| n.contains("履歴ナビゲーション (nav-history) を足さない")),
            "{o:?}"
        );
        let e = Env::new();
        e.t.write("home/.config/herdr-app/layouts/main.json", SIDE_JSON);
        e.remove_tabs();
        let (o, out, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        let layout = e.layout();
        assert_eq!(mod_of(&layout, "spaces").as_deref(), Some("pjp-spaces"));
        assert_eq!(mod_of(&layout, "agents").as_deref(), Some(SIDE));
        assert_eq!(
            node(&layout, "sidebar-lists").and_then(|n| n.get("type").cloned()),
            Some(OValue::String("column".into()))
        );
    }

    /// 今の PC: 0.1.18 までの main から作った pjp-main (記録どおり) は、herdr-app を上げて main が sheet-side の形になると、check が変わった
    /// node を出し、apply が clone し直さずに新しい main から作り直す (cloned_from と clicks は残す。ファイルの active は convo のままなので、
    /// herdr-app は選んだタブを残す)
    #[test]
    fn rewrites_the_layout_when_main_turns_sheet_side() {
        let e = Env::new();
        e.place_tree(TABS_MOD_JSON);
        e.run(APPLY);
        assert_eq!(e.layout(), expected(TREE_JSON));
        let clicks = "{\"nodes\":{\"sidebar-lists\":{\"active\":\"spaces\"},\"sidebar\":{\"size\":{\"px\":406}}}}\n";
        e.t.write(
            "home/.config/herdr-app/layouts/.state/pjp-main.json",
            clicks,
        );
        e.t.write("home/.config/herdr-app/layouts/main.json", SIDE_JSON);
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Fix], "{o:?}\n{out}");
        assert!(
            o[1].text.contains(
                "同梱の main から作り直す。変わった node: agents・main・root・sidebar-lists / 増えた node: sidebar-footer・sidebar-top / 消えた node: brand"
            ),
            "{o:?}"
        );
        assert!(calls.is_empty());
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty(), "clone し直さない: {calls:?}");
        assert_eq!(e.layout(), expected(SIDE_TREE_JSON), "cloned_from は残す");
        assert_eq!(
            e.read("layouts/.state/pjp-main.json"),
            clicks,
            "clicks は herdr-app のもの"
        );
        let (o, _, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
        assert!(calls.is_empty());
    }

    /// 人が 0.1.19 からの main を layout.clone した pjp-main (記録が無い。sheet-side の spaces のまま) も、main の写しとして引き取って差し替える
    #[test]
    fn adopts_a_clone_of_the_sheet_side_main() {
        let e = Env::new();
        e.t.write("home/.config/herdr-app/layouts/main.json", SIDE_JSON);
        e.place_tree(TABS_MOD_JSON);
        fake_clone(&e.home(""), &clone_spec());
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Missing, Kind::Fix], "{o:?}\n{out}");
        assert!(
            o[1].text.contains("main の写し (layout.clone) を引き取り"),
            "{o:?}"
        );
        assert!(calls.is_empty());
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty());
        assert_eq!(e.layout(), expected(SIDE_TREE_JSON));
    }

    /// herdr-app-mods が pjp-sidebar-tabs を置くまでは column のまま ※ で知らせ、置いた後の apply で前に作った pjp-main もタブにする
    #[test]
    fn tabs_wait_for_the_placed_mod() {
        let e = Env::new();
        e.remove_tabs();
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert_eq!(calls, vec![CLONE_ARGS.to_string()]);
        assert_eq!(
            e.layout(),
            expected(COLUMN_JSON),
            "タブの mod が無ければ column のまま"
        );
        assert!(
            o[1].notes.iter().any(
                |n| n.contains("pjp-sidebar-tabs が herdr-app の home に無い")
                    && n.contains("sidebar-lists をタブにしない")
                    && n.contains("同じ dotfiles apply の続きでタブにする")
            ),
            "{o:?}"
        );
        // herdr-app-mods が置いた: check は変わる node を出し、apply がタブにする (clone し直さない・cloned_from は残る)
        e.place_tabs(TABS_MOD_JSON);
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Fix], "{o:?}\n{out}");
        assert!(o[1].text.contains("変わった node: sidebar-lists"), "{o:?}");
        assert!(calls.is_empty());
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty(), "{calls:?}");
        assert_eq!(e.layout(), expected(TABBED_JSON));
        assert!(
            o[1].notes
                .iter()
                .all(|n| n.contains("ConvTree のタブを足さない")
                    || n.contains("MQ のタブを足さない")
                    || n.contains("要判断トレイ (sidebar-attention) を足さない")
                    || n.contains("履歴ナビゲーション (nav-history) を足さない")),
            "{o:?}"
        );
        let (o, _, _) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
        assert!(
            o[1].text
                .contains("sidebar-lists → pjp-sidebar-tabs のタブ"),
            "{o:?}"
        );
    }

    /// タブの mod が無くなった・place が none でないなら、layout から指さない (column に戻す)。置き直せばタブに戻る
    #[test]
    fn goes_back_to_a_column_without_a_fit_tabs_mod() {
        let e = Env::new();
        e.run(APPLY);
        assert_eq!(e.layout(), expected(TABBED_JSON));
        e.remove_tabs();
        let (o, out, _) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Fix], "{o:?}\n{out}");
        assert!(o[1].text.contains("変わった node: sidebar-lists"), "{o:?}");
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty());
        assert_eq!(e.layout(), expected(COLUMN_JSON));
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.contains("pjp-sidebar-tabs が herdr-app の home に無い")),
            "{o:?}"
        );
        // place が none でない mod は指さない (herdr-app は初めて見た mod を place に従って表示中の layout へ差し込む)
        e.place_tabs("{ \"place\": \"left\" }\n");
        let (o, out, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert_eq!(e.layout(), expected(COLUMN_JSON));
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.contains("place が none でない (left)")),
            "{o:?}"
        );
        e.place_tabs(TABS_MOD_JSON);
        e.run(APPLY);
        assert_eq!(e.layout(), expected(TABBED_JSON));
    }

    /// 手で直した pjp-main は書かない (衝突) ので、タブの mod が無くなっても header は無い mod を指したまま。※ はそう言い (column にしたとは
    /// 言わない)、--force で column に戻す
    #[test]
    fn notes_a_header_left_pointing_at_a_missing_mod() {
        let e = Env::new();
        e.run(APPLY);
        let mut edited = e.layout();
        edited.set("theme", OValue::String("graphite".into()));
        std::fs::write(e.home("layouts/pjp-main.json"), edited.to_pretty()).unwrap();
        e.remove_tabs();
        let (o, out, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}\n{out}");
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.contains("pjp-sidebar-tabs を指したまま") && n.contains("--force")),
            "{o:?}"
        );
        assert!(
            !o[1].notes.iter().any(|n| n.contains("column にする")),
            "{o:?}"
        );
        assert_eq!(e.layout(), edited, "衝突したら書かない");
        let (o, out, _) = e.run(FORCE);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert_eq!(e.layout(), expected(COLUMN_JSON));
    }

    /// 記録が消えても、前の runner が書いた column の形 (spaces → pjp-spaces だけ) は引き取ってタブにする (main の写しとは分けて言う)
    #[test]
    fn adopts_the_earlier_column_layout_without_a_record() {
        let e = Env::new();
        e.remove_tabs();
        e.run(APPLY);
        std::fs::remove_file(e.t.path().join("state").join(RECORD_FILE)).unwrap();
        e.place_tabs(TABS_MOD_JSON);
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Fix], "{o:?}\n{out}");
        assert!(
            o[1].text
                .contains("前に runner が書いた形 (spaces → pjp-spaces) を引き取り"),
            "{o:?}"
        );
        assert!(calls.is_empty());
        let (o, out, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert_eq!(e.layout(), expected(TABBED_JSON));
    }

    /// 置き先の pjp-sidebar-tabs は herdr-app-mods が置くので、手順の並びでこの手順より先に流れる (同じ apply の続きでタブにするため)
    #[test]
    fn runs_after_herdr_app_mods() {
        let ids: Vec<&str> = crate::steps::all().iter().map(|s| s.info().id).collect();
        let at = |id: &str| ids.iter().position(|x| *x == id).unwrap();
        assert!(at("herdr-app-mods") < at("herdr-app-pjp-spaces"), "{ids:?}");
    }

    /// main が変わって書き直しても (子の並びが替わっても)、ファイルの active は spaces のまま、clicks (layouts\.state\) に触らない。herdr-app
    /// はファイルの active が前と同じなら、ユーザーが選んだタブ (clicks の active) を残す
    #[test]
    fn keeps_the_tab_the_person_chose() {
        let e = Env::new();
        e.run(APPLY);
        let clicks = "{\"nodes\":{\"sidebar-lists\":{\"active\":\"agents\"},\"sidebar\":{\"size\":{\"px\":406}}}}\n";
        e.t.write(
            "home/.config/herdr-app/layouts/.state/pjp-main.json",
            clicks,
        );
        let spaces = r#"{ "id": "spaces", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "spaces" } }"#;
        let agents = r#"{ "id": "agents", "type": "block", "size": { "weight": 1 }, "min": 90, "content": { "mod": "agents" } }"#;
        let pair = format!("{spaces},\n            {agents}");
        assert!(BASE_JSON.contains(&pair));
        let changed = BASE_JSON
            .replace(&pair, &format!("{agents},\n            {spaces}"))
            .replace("\"px\": 268", "\"px\": 300");
        e.t.write("home/.config/herdr-app/layouts/main.json", &changed);
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(o[1].text.contains("書き直した"), "{o:?}");
        assert!(calls.is_empty());
        let lists = node(&e.layout(), "sidebar-lists").unwrap();
        assert_eq!(lists.get("active"), Some(&OValue::String("spaces".into())));
        let ids: Vec<OValue> = match lists.get("children") {
            Some(OValue::Array(items)) => {
                items.iter().filter_map(|c| c.get("id").cloned()).collect()
            }
            other => panic!("{other:?}"),
        };
        assert_eq!(
            ids,
            vec![
                OValue::String("agents".into()),
                OValue::String("spaces".into())
            ],
            "子の並びは main に合わせる"
        );
        assert_eq!(
            e.read("layouts/.state/pjp-main.json"),
            clicks,
            "clicks は herdr-app のもの"
        );
    }

    /// タブにするとき、main に sidebar-lists (spaces と agents を持つ column) が無ければ、pjp-main は前のまま ⚠ (作るときも作らない)。タブの
    /// mod が無ければ、タブにしないので今までどおり main から作る
    #[test]
    fn keeps_the_layout_when_main_has_no_lists_column() {
        let e = Env::new();
        e.run(APPLY);
        for (from, to) in [
            ("\"id\": \"sidebar-lists\"", "\"id\": \"lists\""),
            ("\"id\": \"agents\"", "\"id\": \"agents2\""),
            (
                "\"id\": \"sidebar-lists\",\n          \"type\": \"column\"",
                "\"id\": \"sidebar-lists\",\n          \"type\": \"row\"",
            ),
        ] {
            assert!(BASE_JSON.contains(from), "{from}");
            e.t.write(
                "home/.config/herdr-app/layouts/main.json",
                &BASE_JSON.replace(from, to),
            );
            for mode in [Mode::Check, APPLY] {
                let (o, out, calls) = e.run(mode);
                assert_eq!(
                    kinds(&o),
                    vec![Kind::Ok, Kind::Manual],
                    "{to} {mode:?} {o:?}\n{out}"
                );
                assert!(
                    o[1].text.contains("sidebar-lists") && o[1].text.contains("前のまま"),
                    "{o:?}"
                );
                assert!(calls.is_empty());
            }
            assert_eq!(e.layout(), expected(TABBED_JSON), "{to}");
        }
        // 初めて作るときも作らない
        let lone = BASE_JSON.replace("\"id\": \"sidebar-lists\"", "\"id\": \"lists\"");
        let e = Env::new();
        e.t.write("home/.config/herdr-app/layouts/main.json", &lone);
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}\n{out}");
        assert!(calls.is_empty());
        assert!(!e.home("layouts/pjp-main.json").exists());
        // タブの mod が無ければタブにしないので作る
        e.remove_tabs();
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert_eq!(calls, vec![CLONE_ARGS.to_string()]);
        assert_eq!(mod_of(&e.layout(), "spaces").as_deref(), Some("pjp-spaces"));
    }

    /// ConvTree の mod が置けていれば、初めて作る pjp-main の sidebar-lists の一番左に ConvTree を足し、active (既定で開くタブ) にする
    #[test]
    fn tree_tab_goes_first_and_opens_by_default() {
        let e = Env::new();
        e.place_tree(TABS_MOD_JSON);
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert_eq!(calls, vec![CLONE_ARGS.to_string()]);
        assert_eq!(e.layout(), expected(TREE_JSON));
        assert_eq!(
            mod_of(&e.layout(), "convo").as_deref(),
            Some("pjp-convo-tree")
        );
        assert!(
            out.contains("ConvTree・Spaces・Agents が上端のタブで切り替わる"),
            "{out}"
        );
        assert!(
            o[1].notes.iter().all(|n| n.contains("MQ のタブを足さない")
                || n.contains("要判断トレイ (sidebar-attention) を足さない")
                || n.contains("履歴ナビゲーション (nav-history) を足さない")),
            "{o:?}"
        );
        let (o, _, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
        assert!(calls.is_empty());
        assert!(
            o[1].text.contains("一番左に pjp-convo-tree の ConvTree"),
            "{o:?}"
        );
    }

    /// 前に作った pjp-main (Spaces と Agents の 2 つのタブ) にも、ConvTree の mod を置いた後の apply で足す (clone し直さない)。mod が無くなれば
    /// 外して 2 つのタブに戻し、※ でわけを添える
    #[test]
    fn adds_and_drops_the_tree_tab_on_later_applies() {
        let e = Env::new();
        e.run(APPLY);
        assert_eq!(e.layout(), expected(TABBED_JSON));
        e.place_tree(TABS_MOD_JSON);
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Fix], "{o:?}\n{out}");
        assert!(
            o[1].text.contains("変わった node: sidebar-lists")
                && o[1].text.contains("増えた node: convo"),
            "{o:?}"
        );
        assert!(calls.is_empty());
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty(), "{calls:?}");
        assert_eq!(e.layout(), expected(TREE_JSON));
        // place が none でない ConvTree は指さない
        e.place_tree("{ \"place\": \"left\" }\n");
        let (o, out, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert_eq!(e.layout(), expected(TABBED_JSON));
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.contains("ConvTree のタブを足さない")
                    && n.contains("place が none でない (left)")),
            "{o:?}"
        );
        e.remove_tree();
        let (o, _, _) = e.run(APPLY);
        assert_eq!(e.layout(), expected(TABBED_JSON));
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.contains("pjp-convo-tree が herdr-app の home に無い")),
            "{o:?}"
        );
    }

    /// ConvTree・MQ・要判断トレイはタブ構成の付属なので、タブの mod が無ければ (column のまま) 足さず、※ はタブのわけだけ
    #[test]
    fn tree_tab_needs_the_tabs() {
        let e = Env::new();
        e.remove_tabs();
        e.place_tree(TABS_MOD_JSON);
        e.place_mq(TABS_MOD_JSON);
        e.place_attention(TABS_MOD_JSON);
        let (o, out, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert_eq!(e.layout(), expected(COLUMN_JSON));
        assert!(
            !o[1]
                .notes
                .iter()
                .any(|n| n.contains("ConvTree") || n.contains("MQ") || n.contains("要判断トレイ")),
            "{o:?}"
        );
    }

    /// 手で直した pjp-main は書かないので、ConvTree の mod が無くなっても子は無い mod を指したまま。※ はそう言い、--force で外す
    #[test]
    fn notes_a_tree_tab_left_pointing_at_a_missing_mod() {
        let e = Env::new();
        e.place_tree(TABS_MOD_JSON);
        e.run(APPLY);
        let mut edited = e.layout();
        edited.set("theme", OValue::String("graphite".into()));
        std::fs::write(e.home("layouts/pjp-main.json"), edited.to_pretty()).unwrap();
        e.remove_tree();
        let (o, out, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}\n{out}");
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.contains("pjp-convo-tree を指したまま") && n.contains("--force")),
            "{o:?}"
        );
        assert_eq!(e.layout(), edited, "衝突したら書かない");
        let (o, out, _) = e.run(FORCE);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert_eq!(e.layout(), expected(TABBED_JSON));
    }

    /// MQ の mod が置けていれば、convo の右に mq を足し、active は convo のまま保つ (clicks を壊さない)。外せば 3 タブに戻る
    #[test]
    fn adds_and_drops_the_mq_tab_keeping_active() {
        let e = Env::new();
        e.place_tree(TABS_MOD_JSON);
        e.run(APPLY);
        assert_eq!(e.layout(), expected(TREE_JSON));
        e.place_mq(TABS_MOD_JSON);
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Fix], "{o:?}\n{out}");
        assert!(o[1].text.contains("増えた node: mq"), "{o:?}");
        assert!(calls.is_empty());
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty());
        assert_eq!(e.layout(), expected(TREE_MQ_JSON));
        assert!(
            o[1].notes.iter().all(
                |n| n.contains("要判断トレイ (sidebar-attention) を足さない")
                    || n.contains("履歴ナビゲーション (nav-history) を足さない")
            ),
            "{o:?}"
        );
        assert_eq!(mod_of(&e.layout(), "mq").as_deref(), Some("pjp-mq-sidebar"));
        // place が none でない MQ は指さない
        e.place_mq("{ \"place\": \"left\" }\n");
        let (o, _, _) = e.run(APPLY);
        assert_eq!(e.layout(), expected(TREE_JSON));
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.contains("MQ のタブを足さない")
                    && n.contains("place が none でない (left)")),
            "{o:?}"
        );
        // 手で直した pjp-main で MQ を失うと stuck 警告が出て、--force で外す
        e.place_mq(TABS_MOD_JSON);
        e.run(APPLY);
        let mut edited = e.layout();
        edited.set("theme", OValue::String("graphite".into()));
        std::fs::write(e.home("layouts/pjp-main.json"), edited.to_pretty()).unwrap();
        e.remove_mq();
        let (o, _, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}");
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.contains("pjp-mq-sidebar を指したまま") && n.contains("--force")),
            "{o:?}"
        );
        let (o, _, _) = e.run(FORCE);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
        assert_eq!(e.layout(), expected(TREE_JSON));
    }

    /// 要判断トレイ (pjp-attention-tray) が置けていれば、sidebar の sidebar-lists 直下 (sidebar-footer 直上) に初期 hidden: true で
    /// sidebar-attention を足す。外せば取り除き、記録の消えた前の 4 タブ形も引き取って足す。place != none・衝突・sidebar 不在も安全に扱う
    #[test]
    fn adds_and_drops_the_attention_tray() {
        let e = Env::new();
        e.t.write("home/.config/herdr-app/layouts/main.json", SIDE_JSON);
        e.place_tree(TABS_MOD_JSON);
        e.place_mq(TABS_MOD_JSON);
        e.run(APPLY);
        assert_eq!(e.layout(), expected(SIDE_TREE_MQ_JSON));

        // 既存 4 タブ環境へ後から pjp-attention-tray が置かれた場合: clone せず sidebar-attention を挿入
        e.place_attention(TABS_MOD_JSON);
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Fix], "{o:?}\n{out}");
        assert!(
            o[1].text.contains("増えた node: sidebar-attention"),
            "{o:?}"
        );
        assert!(calls.is_empty());
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty());
        assert_eq!(e.layout(), expected(SIDE_TREE_MQ_ATTENTION_JSON));
        assert!(
            o[1].notes
                .iter()
                .all(|n| n.contains("履歴ナビゲーション (nav-history) を足さない")),
            "{o:?}"
        );
        let sb = node(&e.layout(), "sidebar").unwrap();
        let sb_ids: Vec<&str> = match sb.get("children") {
            Some(OValue::Array(items)) => items
                .iter()
                .filter_map(|c| match c.get("id") {
                    Some(OValue::String(s)) => Some(s.as_str()),
                    _ => None,
                })
                .collect(),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            sb_ids,
            vec![
                "sidebar-top",
                "sidebar-lists",
                "sidebar-attention",
                "sidebar-footer"
            ]
        );

        // place が none でない pjp-attention-tray は指さない
        e.place_attention("{ \"place\": \"left\" }\n");
        let (o, _, _) = e.run(APPLY);
        assert_eq!(e.layout(), expected(SIDE_TREE_MQ_JSON));
        assert!(
            o[1].notes.iter().any(
                |n| n.contains("要判断トレイ (sidebar-attention) を足さない")
                    && n.contains("place が none でない (left)")
            ),
            "{o:?}"
        );

        // 手で直した pjp-main で要判断トレイを失うと stuck 警告が出て、--force で外す
        e.place_attention(TABS_MOD_JSON);
        e.run(APPLY);
        let mut edited = e.layout();
        edited.set("theme", OValue::String("graphite".into()));
        std::fs::write(e.home("layouts/pjp-main.json"), edited.to_pretty()).unwrap();
        e.remove_attention();
        let (o, _, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}");
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.contains("pjp-attention-tray を指したまま") && n.contains("--force")),
            "{o:?}"
        );
        let (o, _, _) = e.run(FORCE);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
        assert_eq!(e.layout(), expected(SIDE_TREE_MQ_JSON));

        // 記録が消えた前の 4 タブ形 (sidebar-attention 無し) も引き取って sidebar-attention を足す
        std::fs::remove_file(e.t.path().join("state").join(RECORD_FILE)).unwrap();
        e.place_attention(TABS_MOD_JSON);
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Fix], "{o:?}\n{out}");
        assert!(
            o[1].text
                .contains("前に runner が書いた形 (spaces → pjp-spaces) を引き取り"),
            "{o:?}"
        );
        assert!(calls.is_empty());
        let (o, _, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
        assert_eq!(e.layout(), expected(SIDE_TREE_MQ_ATTENTION_JSON));

        // main に sidebar (column) が無くなったら前のまま Manual 警告
        let no_sidebar = SIDE_JSON.replace("\"id\": \"sidebar\"", "\"id\": \"side-renamed\"");
        e.t.write("home/.config/herdr-app/layouts/main.json", &no_sidebar);
        let (o, _, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}");
        assert!(
            o[1].text.contains("sidebar") && o[1].text.contains("前のまま"),
            "{o:?}"
        );
        assert!(calls.is_empty());
        assert_eq!(e.layout(), expected(SIDE_TREE_MQ_ATTENTION_JSON));
    }

    #[test]
    fn attach_attention_inserts_only_after_lists_in_sidebar_column() {
        let mut v = OValue::parse(
            r#"{"id":"root","children":[{"id":"sidebar","type":"column","children":[{"id":"sidebar-top"},{"id":"sidebar-lists"},{"id":"sidebar-footer"}]}]}"#,
        )
        .unwrap();
        assert!(attach_attention(&mut v));
        assert_eq!(
            v,
            OValue::parse(
                r#"{"id":"root","children":[{"id":"sidebar","type":"column","children":[{"id":"sidebar-top"},{"id":"sidebar-lists"},{"id":"sidebar-attention","type":"block","size":{"px":68},"hidden":true,"content":{"mod":"pjp-attention-tray"}},{"id":"sidebar-footer"}]}]}"#,
            )
            .unwrap()
        );
        // 二重挿入しない
        let once = v.clone();
        assert!(!attach_attention(&mut v));
        assert_eq!(v, once);
        for json in [
            r#"{"id":"root","children":[{"id":"other","type":"column","children":[{"id":"sidebar-lists"}]}]}"#,
            r#"{"id":"root","children":[{"id":"sidebar","type":"row","children":[{"id":"sidebar-lists"}]}]}"#,
            r#"{"id":"root","children":[{"id":"sidebar","type":"column","children":[{"id":"sidebar-top"}]}]}"#,
        ] {
            let mut v = OValue::parse(json).unwrap();
            let before = v.clone();
            assert!(!attach_attention(&mut v), "{json}");
            assert_eq!(v, before, "{json}");
        }
    }

    /// 履歴ナビゲーション (pjp-nav-history) が置けていれば、work-bottom の子として nav-history を差し込む。
    /// 旧版 main (work-bottom 無し) は work column 末尾へ size: {px: 0} でフォールバック挿入し、タブ無し環境でも独立して動作する。
    /// place != none・衝突時の stuck 警告・記録なし前形からの引き取り・work-bottom/work 両方不在の Manual 警告も安全に扱う
    #[test]
    fn adds_and_drops_the_nav_history() {
        let e = Env::new();
        e.t.write("home/.config/herdr-app/layouts/main.json", SIDE_WORK_JSON);
        e.place_tree(TABS_MOD_JSON);
        e.place_mq(TABS_MOD_JSON);
        e.place_attention(TABS_MOD_JSON);
        e.run(APPLY);
        assert!(mod_of(&e.layout(), "nav-history").is_none());

        // 後から pjp-nav-history が置かれた場合: clone せず work-bottom に nav-history を差し込む
        e.place_nav_history(TABS_MOD_JSON);
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Fix], "{o:?}\n{out}");
        assert!(o[1].text.contains("増えた node: nav-history"), "{o:?}");
        assert!(calls.is_empty());
        let (o, out, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        assert!(calls.is_empty());
        assert_eq!(e.layout(), expected(SIDE_WORK_ALL_JSON));
        assert!(o[1].notes.is_empty(), "{o:?}");
        assert_eq!(
            mod_of(&e.layout(), "nav-history").as_deref(),
            Some("pjp-nav-history")
        );

        // 2 回目は揃っていて、note も空
        let (o, _, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
        assert!(calls.is_empty());
        assert!(o[1].notes.is_empty(), "{o:?}");
        assert!(o[1].text.contains("nav-history (pjp-nav-history)"), "{o:?}");

        // place が none でない pjp-nav-history は指さない
        e.place_nav_history("{ \"place\": \"left\" }\n");
        let (o, _, _) = e.run(APPLY);
        assert!(mod_of(&e.layout(), "nav-history").is_none());
        assert!(
            o[1].notes.iter().any(
                |n| n.contains("履歴ナビゲーション (nav-history) を足さない")
                    && n.contains("place が none でない (left)")
            ),
            "{o:?}"
        );

        // 手で直した pjp-main で pjp-nav-history を失うと stuck 警告が出て、--force で外す
        e.place_nav_history(TABS_MOD_JSON);
        e.run(APPLY);
        let mut edited = e.layout();
        edited.set("theme", OValue::String("graphite".into()));
        std::fs::write(e.home("layouts/pjp-main.json"), edited.to_pretty()).unwrap();
        e.remove_nav_history();
        let (o, _, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}");
        assert!(
            o[1].notes
                .iter()
                .any(|n| n.contains("pjp-nav-history を指したまま") && n.contains("--force")),
            "{o:?}"
        );
        let (o, _, _) = e.run(FORCE);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
        assert!(mod_of(&e.layout(), "nav-history").is_none());

        // 記録が消えた前の形も引き取って nav-history を足す
        std::fs::remove_file(e.t.path().join("state").join(RECORD_FILE)).unwrap();
        e.place_nav_history(TABS_MOD_JSON);
        let (o, out, calls) = e.run(Mode::Check);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Fix], "{o:?}\n{out}");
        assert!(
            o[1].text
                .contains("前に runner が書いた形 (spaces → pjp-spaces) を引き取り"),
            "{o:?}"
        );
        assert!(calls.is_empty());
        let (o, _, _) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}");
        assert_eq!(e.layout(), expected(SIDE_WORK_ALL_JSON));

        // main に work-bottom も work も無くなったら前のまま Manual 警告
        e.t.write("home/.config/herdr-app/layouts/main.json", SIDE_JSON);
        let (o, _, calls) = e.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Manual], "{o:?}");
        assert!(
            o[1].text.contains("work-bottom") && o[1].text.contains("前のまま"),
            "{o:?}"
        );
        assert!(calls.is_empty());
        assert_eq!(e.layout(), expected(SIDE_WORK_ALL_JSON));

        // 旧版 main (work-bottom 無し・work のみ) かつタブ無し (column) でも work 末尾に 0px でフォールバック挿入する
        let e2 = Env::new();
        e2.t.write(
            "home/.config/herdr-app/layouts/main.json",
            WORK_FALLBACK_JSON,
        );
        e2.remove_tabs();
        e2.place_nav_history(TABS_MOD_JSON);
        let (o, out, _) = e2.run(APPLY);
        assert_eq!(kinds(&o), vec![Kind::Ok, Kind::Ok], "{o:?}\n{out}");
        let nav = node(&e2.layout(), "nav-history").expect("nav-history がある");
        assert_eq!(
            nav,
            OValue::parse(
                r#"{"id":"nav-history","type":"block","size":{"px":0},"content":{"mod":"pjp-nav-history"}}"#
            )
            .unwrap()
        );
    }

    #[test]
    fn attach_nav_history_inserts_into_work_bottom_or_falls_back_to_work() {
        // 1. work-bottom あり: work-bottom の children 末尾へ挿入 (size なし)
        let mut v = OValue::parse(
            r#"{"id":"root","children":[{"id":"work","type":"column","children":[{"id":"main"},{"id":"work-bottom","type":"row","size":{"px":8},"children":[]}]}]}"#,
        )
        .unwrap();
        assert!(attach_nav_history(&mut v));
        assert_eq!(
            v,
            OValue::parse(
                r#"{"id":"root","children":[{"id":"work","type":"column","children":[{"id":"main"},{"id":"work-bottom","type":"row","size":{"px":8},"children":[{"id":"nav-history","type":"block","content":{"mod":"pjp-nav-history"}}]}]}]}"#,
            )
            .unwrap()
        );
        // 二重挿入しない
        let once = v.clone();
        assert!(!attach_nav_history(&mut v));
        assert_eq!(v, once);

        // 2. work-bottom 無し・work (column) あり: work の children 末尾へ size: {px: 0} でフォールバック挿入
        let mut v = OValue::parse(
            r#"{"id":"root","children":[{"id":"work","type":"column","children":[{"id":"main"},{"id":"status"}]}]}"#,
        )
        .unwrap();
        assert!(attach_nav_history(&mut v));
        assert_eq!(
            v,
            OValue::parse(
                r#"{"id":"root","children":[{"id":"work","type":"column","children":[{"id":"main"},{"id":"status"},{"id":"nav-history","type":"block","size":{"px":0},"content":{"mod":"pjp-nav-history"}}]}]}"#,
            )
            .unwrap()
        );
        assert!(!attach_nav_history(&mut v));

        // 3. work-bottom が block に変わった・work が row に変わった・どちらも無い → false
        for json in [
            r#"{"id":"root","children":[{"id":"work","type":"column","children":[{"id":"work-bottom","type":"block"}]}]}"#,
            r#"{"id":"root","children":[{"id":"work","type":"row","children":[{"id":"main"}]}]}"#,
            r#"{"id":"root","children":[{"id":"main","type":"block"}]}"#,
        ] {
            let mut v = OValue::parse(json).unwrap();
            let before = v.clone();
            assert!(!attach_nav_history(&mut v), "{json}");
            assert_eq!(v, before, "{json}");
        }
    }

    #[test]
    fn stack_lists_puts_the_tree_and_mq_first() {
        let mut v = OValue::parse(
            r#"{"id":"sidebar-lists","type":"column","children":[{"id":"spaces","type":"block","size":{"weight":1},"min":90,"content":{"mod":"pjp-spaces","props":{"x":1}}},{"id":"agents"}]}"#,
        )
        .unwrap();
        assert!(stack_lists(&mut v, true, true));
        assert_eq!(
            v,
            OValue::parse(
                r#"{"id":"sidebar-lists","type":"stack","active":"convo","header":{"content":{"mod":"pjp-sidebar-tabs","props":{"stack":"sidebar-lists"}},"height":36},"children":[{"id":"convo","type":"block","size":{"weight":1},"min":90,"content":{"mod":"pjp-convo-tree"}},{"id":"mq","type":"block","size":{"weight":1},"min":90,"content":{"mod":"pjp-mq-sidebar"}},{"id":"spaces","type":"block","size":{"weight":1},"min":90,"content":{"mod":"pjp-spaces","props":{"x":1}}},{"id":"agents"}]}"#,
            )
            .unwrap()
        );
        // convo・mq の子がもうある column は替えない (二重にしない)
        for (json, t, m) in [
            (
                r#"{"id":"sidebar-lists","type":"column","children":[{"id":"convo"},{"id":"spaces"},{"id":"agents"}]}"#,
                true,
                false,
            ),
            (
                r#"{"id":"sidebar-lists","type":"column","children":[{"id":"mq"},{"id":"spaces"},{"id":"agents"}]}"#,
                false,
                true,
            ),
        ] {
            let mut v = OValue::parse(json).unwrap();
            assert!(!stack_lists(&mut v, t, m));
            assert_eq!(v, OValue::parse(json).unwrap());
        }
    }

    #[test]
    fn stack_lists_turns_only_the_lists_column() {
        let mut v = OValue::parse(
            r#"{"id":"root","children":[{"id":"sidebar-lists","type":"column","size":{"weight":1},"children":[{"id":"spaces"},{"id":"agents"}]}]}"#,
        )
        .unwrap();
        assert!(stack_lists(&mut v, false, false));
        assert_eq!(
            v,
            OValue::parse(
                r#"{"id":"root","children":[{"id":"sidebar-lists","type":"stack","active":"spaces","header":{"content":{"mod":"pjp-sidebar-tabs","props":{"stack":"sidebar-lists"}},"height":36},"size":{"weight":1},"children":[{"id":"spaces"},{"id":"agents"}]}]}"#,
            )
            .unwrap()
        );
        let once = v.clone();
        assert!(!stack_lists(&mut v, false, false), "もう stack");
        assert_eq!(v, once);
        // column に active・header の欄があっても二重にしない
        let mut v = OValue::parse(
            r#"{"id":"sidebar-lists","type":"column","active":"agents","header":"tabs","children":[{"id":"spaces"},{"id":"agents"}]}"#,
        )
        .unwrap();
        assert!(stack_lists(&mut v, false, false));
        assert_eq!(
            v,
            OValue::parse(
                r#"{"id":"sidebar-lists","type":"stack","active":"spaces","header":{"content":{"mod":"pjp-sidebar-tabs","props":{"stack":"sidebar-lists"}},"height":36},"children":[{"id":"spaces"},{"id":"agents"}]}"#,
            )
            .unwrap()
        );
        for json in [
            r#"{"id":"root","children":[{"id":"lists","type":"column","children":[{"id":"spaces"},{"id":"agents"}]}]}"#,
            r#"{"id":"root","children":[{"id":"sidebar-lists","type":"row","children":[{"id":"spaces"},{"id":"agents"}]}]}"#,
            r#"{"id":"root","children":[{"id":"sidebar-lists","type":"column","children":[{"id":"spaces"}]}]}"#,
            r#"{"id":"root","children":[{"id":"sidebar-lists","type":"column"}]}"#,
        ] {
            let mut v = OValue::parse(json).unwrap();
            let before = v.clone();
            assert!(!stack_lists(&mut v, false, false), "{json}");
            assert_eq!(v, before, "{json}");
        }
    }

    /// dotfiles の repo の pjp-spaces: 置いてよい形 (main.js と place が none の mod.json)・main.js が読む印の計算 (marks.js)。写した元の同梱の
    /// spaces (herdr-app を上げたときに元との差を取り込む 3-way の元) が win/herdr-app/upstream/spaces/ にある
    #[test]
    fn real_repo_carries_the_mod() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let src = join_segments(&repo, crate::steps::herdr_app_mods::MODS).join(MOD);
        assert_eq!(check_mod(&src), Ok(()));
        let m = list_mod(src.parent().unwrap(), MOD).unwrap();
        assert_eq!(
            m.files,
            vec![
                "main.js".to_string(),
                "marks.js".to_string(),
                "mod.json".to_string()
            ]
        );
        let upstream = join_segments(&repo, UPSTREAM);
        for f in ["main.js", "mod.json"] {
            assert!(upstream.join(f).is_file(), "{f} が {UPSTREAM} に無い");
        }
        assert_eq!(
            read_place(SHIPPED, &upstream).unwrap().as_deref(),
            Some("none")
        );
    }

    /// dotfiles の repo の pjp-sidebar-tabs (herdr-app-mods が置く): layout から指せる形 (main.js と place が none の mod.json)・main.js が
    /// 使うアイコンが mod のフォルダにある・props の stack が無いときに切り替える stack が、runner が header を置く LISTS
    #[test]
    fn real_repo_carries_the_tabs_mod() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let dir = join_segments(&repo, crate::steps::herdr_app_mods::MODS).join(TABS);
        let main = std::fs::read_to_string(dir.join("main.js")).expect("main.js がある");
        let place = read_place(TABS, &dir).unwrap();
        assert_eq!(place.as_deref(), Some("none"));
        let head = format!("\"mods/{TABS}/");
        let mut icons = 0;
        for (at, _) in main.match_indices(&head) {
            let rest = &main[at + head.len()..];
            let file = &rest[..rest.find('"').expect("閉じる \" がある")];
            assert!(dir.join(file).is_file(), "main.js が使う {file} が無い");
            icons += 1;
        }
        assert!(
            icons >= 4,
            "ConvTree・MQ・Spaces・Agents のアイコン: {icons}"
        );
        assert!(
            main.contains(&format!("  {TREE_CHILD}: {{ label:")),
            "main.js の TABS に ConvTree の子 {TREE_CHILD} が無い"
        );
        assert!(
            main.contains(&format!("  {MQ_CHILD}: {{ label:")),
            "main.js の TABS に MQ の子 {MQ_CHILD} が無い"
        );
        assert!(
            main.contains(&format!("const STACK = \"{LISTS}\";")),
            "main.js の既定の stack が {LISTS} でない"
        );
    }

    /// dotfiles の repo の pjp-mq-sidebar (herdr-app-mods が置く): layout から指せる形 (main.js と place が none の mod.json)
    #[test]
    fn real_repo_carries_the_mq_mod() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let dir = join_segments(&repo, crate::steps::herdr_app_mods::MODS).join(MQ);
        assert!(dir.join("main.js").is_file());
        assert_eq!(read_place(MQ, &dir).unwrap().as_deref(), Some("none"));
    }

    /// dotfiles の repo の pjp-attention-tray (herdr-app-mods が置く): layout から指せる形 (main.js と place が none の mod.json)・
    /// 共通ロジック (attention.js) が pjp-sidebar-tabs の attention.js と同じ中身
    #[test]
    fn real_repo_carries_the_attention_mod() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let mods = join_segments(&repo, crate::steps::herdr_app_mods::MODS);
        let dir = mods.join(ATTENTION);
        assert!(dir.join("main.js").is_file());
        assert_eq!(
            read_place(ATTENTION, &dir).unwrap().as_deref(),
            Some("none")
        );
        assert_eq!(
            std::fs::read(dir.join("attention.js")).expect("pjp-attention-tray の attention.js"),
            std::fs::read(mods.join(TABS).join("attention.js"))
                .expect("pjp-sidebar-tabs の attention.js"),
            "pjp-sidebar-tabs/attention.js が pjp-attention-tray/attention.js の写しでない"
        );
    }

    /// dotfiles の repo の pjp-nav-history (herdr-app-mods が置く): layout から指せる形 (main.js・history.js と place が none の mod.json)
    #[test]
    fn real_repo_carries_the_nav_history_mod() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let dir = join_segments(&repo, crate::steps::herdr_app_mods::MODS).join(NAV_HISTORY);
        assert!(dir.join("main.js").is_file());
        assert!(dir.join("history.js").is_file());
        assert_eq!(
            read_place(NAV_HISTORY, &dir).unwrap().as_deref(),
            Some("none")
        );
    }

    /// dotfiles の repo の pjp-convo-tree (herdr-app-mods が置く): layout から指せる形 (main.js と place が none の mod.json)・印の計算 (marks.js)
    /// が pjp-spaces の marks.js と同じ中身 (herdr-app は mod のフォルダの外を import させないので写しを置く)
    #[test]
    fn real_repo_carries_the_tree_mod() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let mods = join_segments(&repo, crate::steps::herdr_app_mods::MODS);
        let dir = mods.join(TREE);
        assert!(dir.join("main.js").is_file());
        assert_eq!(read_place(TREE, &dir).unwrap().as_deref(), Some("none"));
        assert_eq!(
            std::fs::read(dir.join("marks.js")).expect("pjp-convo-tree の marks.js"),
            std::fs::read(mods.join(MOD).join("marks.js")).expect("pjp-spaces の marks.js"),
            "pjp-convo-tree/marks.js が pjp-spaces/marks.js の写しでない"
        );
    }

    #[test]
    fn matches_bash() {
        if !parity::available() {
            return;
        }
        for (base, tabs, tree, mq, attention, nav_history) in [
            (BASE_JSON, true, false, false, false, false),
            (SIDE_JSON, true, true, false, false, false),
            (SIDE_JSON, true, true, true, false, false),
            (SIDE_JSON, true, true, true, true, false),
            (SIDE_WORK_JSON, true, true, true, true, true),
            (WORK_FALLBACK_JSON, false, false, false, false, true),
        ] {
            let e = Env::new();
            if !tabs {
                e.remove_tabs();
            }
            if tree {
                e.place_tree(TABS_MOD_JSON);
            }
            if mq {
                e.place_mq(TABS_MOD_JSON);
            }
            if attention {
                e.place_attention(TABS_MOD_JSON);
            }
            if nav_history {
                e.place_nav_history(TABS_MOD_JSON);
            }
            let dotfiles = e.t.path().join("dotfiles");
            bash_version::copy_tree(
                &parity::repo_file(&format!("{MODS}/{MOD}")),
                &e.t.path().join(SRC),
            );
            let bash_home = e.t.path().join("bash-home");
            let bash_app = e.t.path().join("bash-app");
            // bash の版の herdr-app の home も同じ形 (同梱の main・表示は main・herdr-app-mods が置いたタブと ConvTree・MQ・要判断トレイ・履歴移動の mod)
            e.t.write("home/.config/herdr-app/layouts/main.json", base);
            bash_version::copy_tree(&e.home("mods"), &bash_app.join("mods"));
            std::fs::create_dir_all(bash_app.join("layouts")).unwrap();
            std::fs::write(bash_app.join("layouts").join("main.json"), base).unwrap();
            std::fs::write(bash_app.join("shared.json"), "{\"layout\":\"main\"}\n").unwrap();
            // bash の版の偽の herdr-app: fake_clone と同じく main を写して cloned_from を足し、表示を pjp-main に替える
            let bin = e.t.path().join("bin");
            bash_version::write_executable(
                &bin.join("herdr-app"),
                &format!(
                    "#!/bin/sh\n[ \"$1 $2\" = \"do layout.clone\" ] || exit 3\njq '. + {{cloned_from: {CLONED_FROM}}}' \"$HERDR_APP_HOME/layouts/main.json\" >\"$HERDR_APP_HOME/layouts/pjp-main.json\"\nprintf '{{\"layout\":\"pjp-main\"}}\\n' >\"$HERDR_APP_HOME/shared.json\"\necho '{{}}'\n"
                ),
            );
            for round in 0..3 {
                if round == 2 {
                    // herdr-app を上げて main が変わった
                    let changed = base.replace("\"px\": 268", "\"px\": 300");
                    e.t.write("home/.config/herdr-app/layouts/main.json", &changed);
                    std::fs::write(bash_app.join("layouts").join("main.json"), &changed).unwrap();
                }
                bash_version::run(
                    &dotfiles,
                    &bash_home,
                    &bash_app,
                    (false, true),
                    Some(&bin),
                    &[],
                );
                let (o, out, _) = e.run(APPLY);
                assert!(o.iter().all(|x| x.kind == Kind::Ok), "{o:?}\n{out}");
                let bash_layout = OValue::parse(
                    &std::fs::read_to_string(bash_app.join("layouts").join("pjp-main.json"))
                        .unwrap(),
                )
                .unwrap();
                assert_eq!(
                    e.layout(),
                    bash_layout,
                    "pjp-main (tabs={tabs} tree={tree} mq={mq} attention={attention} nav={nav_history} {round} 回目)"
                );
                assert_eq!(
                    bash_version::tree(&e.home("mods").join(MOD)),
                    bash_version::tree(&bash_app.join("mods").join(MOD)),
                    "pjp-spaces (tabs={tabs} tree={tree} mq={mq} attention={attention} nav={nav_history} {round} 回目)"
                );
                let bash_record = match bash_version::record(&bash_home, RECORD_FILE) {
                    serde_json::Value::Object(m) => m,
                    other => panic!("{other:?}"),
                };
                // layout の sha256 は書き方 (2 字下げの形) で違うので、鍵と mod のファイルの sha256 を比べる
                let mods_only = |r: BTreeMap<String, serde_json::Value>| -> BTreeMap<String, Option<serde_json::Value>> {
                    r.into_iter()
                        .map(|(k, v)| {
                            let v = (!k.starts_with("layouts/")).then_some(v);
                            (k, v)
                        })
                        .collect()
                };
                assert_eq!(
                    mods_only(bash_version::relative(&e.record(), &e.home(""))),
                    mods_only(bash_version::relative(&bash_record, &bash_app)),
                    "記録 (tabs={tabs} tree={tree} mq={mq} attention={attention} nav={nav_history} {round} 回目)"
                );
            }
        }
    }

    #[test]
    fn step_info() {
        let i = HerdrAppPjpSpaces.info();
        assert_eq!(
            (i.id, i.order, i.gate),
            ("herdr-app-pjp-spaces", 98, Gate::Tool("herdrHub"))
        );
        assert!(i.ported);
        // windowsHerdr だけのホストには置かない
        let host = |text: &str| {
            crate::host::parse(text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap()
        };
        let herdr = host("[tools]\nwindowsHerdr = true\n");
        assert!(i.gate.off_reason(&herdr).is_some());
        let hub = host("[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\n");
        assert_eq!(i.gate.off_reason(&hub), None);
    }
}
