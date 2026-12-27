// pjp-convo-tree: 左のサイドパネルの「ConvTree」タブ。Spaces (space の一覧) と Agents (agent と sub-agent の木) を合わせ、ハブの会話の space から、
// その space のペイン、agent の端末が立てた子の space とそのペイン (孫も同じ) を、1 本の木に描く。layout pjp-main の stack `sidebar-lists` の
// 一番左の子 (既定で開くタブ)。layout に置くのは dotfiles の runner の herdr-app-pjp-spaces、mod を配るのは herdr-app-mods。
//
//   ~/h                                       ← 根の群 (このマシンのハブ。ほかのマシンのハブは「<machine> · ~/h」の群)
//   ▾ (A) <space の名前>                       ← 会話の space の行 (根。背景を accent で薄く塗る)。2 行目と 3 行目からは mod pjp-spaces と同じ (marks.js)
//         t11 🌳[2]                 <branch>
//     ├ ▾ [agent のアイコン] Claude Code    ●   ← agent の端末のペイン。状態の印は同梱の agents と同じ
//         ├ ▾ (B) <子の space の名前>          ← その端末を parent に持つ端末のいる space (子の space)
//         │     <machine>/t28 🌱
//         │   └ [agent のアイコン] …       ○
//         └ ▸ (C) <子の space の名前>          ← 畳んだ行
//     └ ▭ 問い                                 ← 問いのペインの行 (mod pjp-hub-panel のペイン。panel (まとめ) のペインは出さない)
//   ▸ その他 5                                 ← どの ConvTree にも入らない space (既定で畳む。MQ 専用ワーカーの space は除く)
//
// 木の決まり (herdr-app 0.1.16 の herdr.d.ts と、同梱の agents・spaces の mod で確かめた):
// - 根 (会話) は、生きている親のいない生きている端末のうち、label pjp.role が hub のもの (pjp mark name が付ける) と、pjp.role の無い親の無い
//   端末で pjp.role が child の生きている子を持つもの (pjp mark name の前に子を立てた旧い形のハブ) に加え、それらの木に入っていない space のうち、
//   folder が ~/h の worktree (既定 ~/.herdr/worktrees/h/<名前>、または settings.json の worktrees.directory 配下の h/<名前>) で、生きている端末が
//   1 つ以上あるもの (worktree を作った直後、pjp mark name を打つ前の初期状態から載せる。本体の ~/h や他 repo の worktree・端末がすべて exited の
//   space は除く)。生きている親のいる hub は親の下に入れ子にする。根の端末のいる space・該当する worktree の space を会話の space の行にする。根は
//   マシンごとの群に分け (address の頭の <machine>/ や space.machine。このマシンは素の ID)、このマシンの群を先、ほかはマシンの名前の順。群の中は spaces() の順
// - 端末のいる space は映っているペイン (panes()) の space、無ければ label herdr.space (ほかのマシンの端末は頭に <machine>/ を足す)。pjp-spaces
//   (label が先) と逆なのは、ペインを動かした後の古い label で、木の行がペインと違う space に付かないようにするため
// - space の行の下に、その space のペインを tab の順・panes() の順に並べる。agent の端末のペインの下に、その端末を parent に持つ生きている端末を、
//   作った順 (address の順) に入れ子にする: 別の space にいれば、その space の行 (子の space。その下にまたペイン)、ペインの無い端末 (hc run --bg・
//   ペインの無い sub-agent) なら端末の行。同じ space にペインのある子は、その space のペインの行に出ているので二重に出さない。1 つの space は
//   木に 1 回だけ出す (先に辿った所)。ペインに映っていない生きている端末のうち、その space にいて親が同じ space にいないものは、space の行の末尾に
//   端末の行で出す
// - mod のペインは panes() に mod の名前しか出ない (props は出ない)。mod pjp-hub-panel (と写しの pjp-hub-panel-<何か>) のペインは、同じ tab で
//   端末のペインより前 (panes() の順) なら panel (まとめ) とみて木に出さず、後ろなら「問い」の行で出す (ハブはまとめを端末の左、問いを右に
//   開く。問いは答えを待つ間だけ開くので、答え待ちの印になる)。ほかの mod は名前
// - 字と行の大きさは BASE の px に SCALE の倍率を掛ける (木の一番上の段は top、一段下より下は below、行間は lead)。アイコン・状態の印・
//   2 行目からの印も字と同じ倍率。木の線の段の幅・群の見出し・rail は倍率を掛けない。根 (会話の群の一番上の段の space) の行は、背景を theme の
//   accent を薄くした色にし (#rrggbb でない theme では raised)、名前を太くする
// - 選んでいる行 (今出している space (spaces() の active) の行と、キーボードのあるペイン (focused() の pane) の行) は、theme の blocked
//   (赤。無ければ ansi1) の 1.5px の枠で囲む (rail の印も)。根の行の accent の背景と重なっても、枠の色で見分ける
// - 親の無い space を寄せる (herdr-app do space.new で立てた端末には hc の parent が付かず、hc には後から付ける手も無いため):
//   - 明示の親: hc の parent の無い端末に label pjp.parent=<住所> があり、その住所の端末が生きていれば、hc の parent と同じに扱う (根の見分け・
//     入れ子・同じ space の親の見分けのどれも)。住所は hc の parent と同じ形 (このマシンの端末は t42、ほかは u24/t10)。hc の parent があれば
//     そちらが先 (親が終わっていても label は見ない)。後から hc label u24/t10 pjp.parent=t42 と打てば寄る
//   - チケット ID: 上の木づくりの後にもどの木にも入らない space のうち、生きている端末が 1 つ以上あり、チケット ID を持つもの (space の名前の頭の
//     ID。pjp mark name と同じ形で TKT-n・WRK-TKT-n と空白。無ければ space の中の生きている端末の label pjp.ticket で、1 種類のときだけ) を、
//     その ID の pjp.ticket を持つ生きている pjp.role=hub の端末がちょうど 1 つで、木に出ていれば、その端末のペインの行 (ペインが無ければ端末の
//     行) の子の末尾に子の space として足す (spaces() の順)。0 個・2 個以上・その会話自身の space なら寄せない
//   - 寄せた space の行は、中が空の端末だけで子の行が無くても出し、名前のホバー (rail では印のホバーの末尾) に寄せ方と寄せた先の端末を出す
//     (adoptedTip)。2 行目の印 (marks.js。pjp-spaces と同じ計算) は hc の parent だけを見るので、pjp.parent で寄せた子に 🌱・↑ は付かない
// - どの ConvTree にも入らない space は、木の下の 1 つの節「その他 N」(既定で畳む) に spaces() の順で出す (その中でも子の space は入れ子)。
//   ただし生きている端末が pjp.role=mq-worker のみ (と space.new 既定の空 shell) の MQ 専用ワーカー space は MQ タブ (pjp-mq-sidebar) 専任とし、
//   「その他」とチケット ID 寄せの対象から除外する (pjp-spaces の全 space 一覧にはそのまま残る)
// - 押すと: space の行は space.select、ペインの行は pane.focus、ペインの無い端末の行は terminal.peek。行の頭の ▾ / ▸ で畳む (畳んだ行は
//   この mod の localStorage に残す。消えた行の分は、次に畳むときに捨てる)
// - sidebar が 160px 未満 (rail。同梱の spaces・agents と同じ見分け方) では、木の線と字を出さず、space を色の印、agent のペインを状態の印で
//   縦に並べる (名前と会話の印はホバー)。群の見出しは出さず、その他の節も畳まずに並べる (rail では開け閉めできないため。行の畳みは効く)
//
// - 見出し「ConvTree」の右端の「− <今の %> +」で、見る人ごとに木の字・アイコン・状態の印・行の高さを 10% ずつ (50%〜200%) 上げ下げし、% で
//   100% に戻す (SCALE の top・below・lead にまとめて掛ける。localStorage の zoom に残す。壊れた値・範囲の外は 100%)。rail では出さない
// - 空の端末 (前面が shell だけで、agent も最後の agent の控えも木に出す子も無い端末。emptyTerm) の行は出さない。hc run --bg の常駐の端末
//   (program が shell でない)・shell の中で shell でないコマンドが前面にいる端末・program の分からない端末は出す
// - 選び (今の space・キーボードのあるペイン) が替わったら、その行 (ペインの行、無ければ space の行) が見える所まで木をスクロールする
//   (ScrollHandle.scroll_to_item。見えていれば動かさず、外れていれば最小だけ)。選びが替わらない間は動かさない (手のスクロールを引き戻さない)
// - キーボード上下移動: layout:pjp-main の Ctrl+Alt+↑↓ / Alt+↑↓ は pjp-sidebar-tabs が受け、ConvTree タブ表示中だけこの mod の nextCommand() へ
//   "root-prev" / "root-next" / "item-prev" / "item-next" を委譲する。root 移動は開いている群 (rail 時は全群、「その他」は開いているときのみ) の
//   最上位 space の間を上下端ループで移り (子孫 space にいるときは上=親 root、下=次の root)、space.select を打つ。item 移動は表示中のペイン行
//   (rail 時は agent のみ) と配下に表示対象ペイン子行が無い space 行 (畳み・空・sub のみ) の間を上下端ループで移り、pane.focus / space.select を打つ
//   (展開中で表示ペインを持つ space 行は Alt+↑ での行き詰まりを防ぐため対象外、sub 行は terminal.peek が勝手に開くためスキップ)
//
// 最後の agent: 端末で agent が動いている (terminals() の program.agent が true) 間に、その端末の hc の label `pjp.agent.last` へ、agent の
// program (key・name・icon・tint の 1 行の JSON) を控える (hc label。ほかのマシンの端末にも <machine>/<ID> で付ける)。agent を抜けて shell などに
// 戻った端末 (hc ls の agent が shell に戻り、何の agent だったかが hc に残らない) のペインの行には、控えた agent のアイコンと名前を半透明で出し、
// 後ろに今のプログラムを「今は <名前>」で添える。控えるのは 2 秒ごとの timer で (描き直しの外)、同じ端末に同じ値を 30 秒のうちに 2 度打たない。
// `herdr-app check` の間 (checking()) は打たない。herdr-app は mod の copy を、その slot を初めて出したときに起こし、layout に置かれている間は
// 出していなくても生かす (AGENTS.md)。なので控えるのは、herdr-app を起こしてから (layout を替えてから) ConvTree のタブを一度出した後だけ。
// 一度も出さない間に agent を抜けた端末には控えが無い (ConvTree のタブは既定で開くので、選び替えて上げ直したときだけ当たる)。
//
// space の行の 2 行目 (会話の端末の address と ❓・🌱・🌳[N]・🔄・👀・🗑️・↑ 親の名札) と 3 行目からの解説動画の行は、mod pjp-spaces と同じ計算
// (隣の marks.js。pjp-spaces の marks.js の写しで、同じ中身かは win/herdr-app/pjp-convo-tree.test.mjs が確かめる)。2 行目の右の branch は
// spaces() の branch (space が最初に出す端末の branch) を、pjp-spaces と同じく main・master と名前と同じものを除いて出す (ahead/behind と repo の
// 名前は出さない。pjp-spaces のように space ごとに git を打たない)。
//
// 経緯は dotfiles-private の ADR 144 (docs/adr/144_win_herdr_app_convo_tree_*)。win/README.md の「ConvTree (pjp-convo-tree)」。

import { View, div, image, svg } from "gpui-kit";
import { v_flex, h_flex, ScrollHandle } from "gpui-base";
import { spaces, panes, terminals, focused, run, hc, theme, shared, layout, checking, appHome, home, readTextFile, nextCommand } from "herdr";
import { byAddress, isLive, labelsOf, machineOf, spaceMarks, wordOf } from "./marks.js";

// 最後の agent を控える hc の label
export const LAST = "pjp.agent.last";
// 控える間隔 (ms) と、同じ端末に同じ値を打ち直すまでの間 (ms)
const LAST_EVERY = 2000;
const LAST_RETRY = 30000;
// 問いとまとめのペインを開く mod (写しは pjp-hub-panel-<何か>)
const PANEL_MOD = "pjp-hub-panel";
// 根の群の名前 (ハブの置き場所)
const HUB_LABEL = "~/h";
// 既定の worktree の置き場所 (herdr-app の settings.json の worktrees.directory が未設定のとき)
export const DEFAULT_WORKTREE_DIR = "~/.herdr/worktrees";
// その他の節の key (既定で畳む)
export const OTHER = "group:other";
// 字と行の大きさの倍率 (ここ 1 か所で変える)。BASE の px に掛ける。
// - top: 木の一番上の段 (根の会話の space の行と、その他の節の直下の space の行) の字・アイコン・状態の印・行の中の横の間
// - below: 一段下より下の行 (ペイン・子の space・孫・ペインの無い端末) の字・アイコン・状態の印・行の中の横の間
// - lead: 行間 (行の高さのうち字の外の上下の空き、会話の印のある space の行の上下の空き、根の行の上の間)
export const SCALE = { top: 0.8, below: 0.6, lead: 0.3 };
// 倍率を掛ける前の px (同梱の Agents・pjp-spaces より一回り詰めた値)
const BASE = {
  // 字: space の名前・2 行目からの印と動画・ペインの行・ペインの無い端末の行・「今は …」
  text: { space: 12, mark: 10.5, pane: 11.5, sub: 11, detail: 10 },
  // 1 行の行の高さ (字の大きさ + 上下の空き)
  row: { space: 22, pane: 20, sub: 18 },
  // 会話の印のある space の行: 名前の行・印と動画の行 (1 行ずつ) の高さと、上下の空き
  line: { name: 16, mark: 13, pad: 2 },
  // 畳む印・avatar・ペインの行のアイコン・端末の行のアイコン・回る印 (点と札も同じ倍率)
  icon: { chevron: 10, avatar: 14, pane: 12, sub: 11, status: 11 },
  // 行の中の横の間
  gap: 5,
  // 根の行の上の間
  top: 2,
};
// 群の見出しの字 (倍率を掛けない)
const GROUP_TEXT = 10.5;
// 木の 1 段の幅 (px) と、線の x (段の頭から)。横の幅なので倍率を掛けない
const GUIDE = 12;
const GUIDE_X = 5;

// 見る人ごとの字の大きさ (%)。見出しの「− % +」で 10% ずつ、50%〜200%。SCALE の top・below・lead にまとめて掛ける (localStorage の zoom)
export const ZOOM = { min: 50, max: 200, step: 10, def: 100 };
// localStorage の値を % に読む (数でない・範囲の外は既定の 100%)
export function readZoom(raw) {
  const n = Number(raw);
  return raw !== null && raw !== "" && Number.isFinite(n) && n >= ZOOM.min && n <= ZOOM.max ? Math.round(n) : ZOOM.def;
}

// 行の大きさ (px)。top: 木の一番上の段の行か。zoom: 見る人ごとの % (見出しの「− % +」)。
// 行の高さは「倍率を掛けた字 + 前の字の外の空き × lead」(倍率と lead に zoom / 100 を掛ける)
export function sizes(top, zoom = ZOOM.def) {
  const k = zoom / 100;
  const f = (top ? SCALE.top : SCALE.below) * k;
  const l = SCALE.lead * k;
  const fit = (h, text) => text * f + (h - text) * l;
  const tx = BASE.text;
  return {
    f,
    text: { space: tx.space * f, mark: tx.mark * f, pane: tx.pane * f, sub: tx.sub * f, detail: tx.detail * f },
    row: { space: fit(BASE.row.space, tx.space), pane: fit(BASE.row.pane, tx.pane), sub: fit(BASE.row.sub, tx.sub) },
    line: { name: fit(BASE.line.name, tx.space), mark: fit(BASE.line.mark, tx.mark), pad: BASE.line.pad * l },
    icon: Object.fromEntries(Object.entries(BASE.icon).map(([k, v]) => [k, v * f])),
    gap: BASE.gap * f,
    top: BASE.top * l,
  };
}
// rail のときの 1 つの印の幅 (同梱の spaces と同じ)
const RAIL_CELL = 32;
// 同梱の spaces の avatar の色 (shared の space.colors の名前 → 色)
const MARK = { ansi6: "#22a99a", ansi3: "#e3814f", ansi4: "#5b8def", ansi5: "#8b7cf6", ansi2: "#3fae6a", ansi1: "#d9649a" };

// 根 (会話の space) の行の背景: theme の accent を薄く (#rrggbb のときだけ。ほかの書き方の theme では raised)
function tint(t, alpha) {
  const c = t.accent;
  return typeof c === "string" && /^#[0-9a-f]{6}$/i.test(c) ? c + alpha : t.raised;
}

// 選んでいる行 (今出している space の行と、キーボードのあるペインの行) を囲む赤 (theme の blocked。無ければ ansi1) と枠の太さ (px)
const PICKED = 1.5;
function picked(t) {
  return t.blocked ?? t.ansi1 ?? "#e06c75";
}

function find(node, id) {
  if (node?.id === id) return node;
  for (const child of node?.children ?? []) {
    const found = find(child, id);
    if (found) return found;
  }
  return null;
}

// 同梱の spaces・agents と同じ: sidebar の幅が 160px 未満なら rail
const narrow = () => (find(layout(), "sidebar")?.size?.px ?? Infinity) < 160;

/**
 * label pjp.agent.last の値を読む。読めない値 (JSON の object でない・key が無い) は null。
 * @param {unknown} raw
 * @returns {{ key: string, name: string, icon: string | null, tint: boolean } | null}
 */
export function parseLast(raw) {
  if (typeof raw !== "string" || !raw) return null;
  let v;
  try {
    v = JSON.parse(raw);
  } catch {
    return null;
  }
  if (!v || typeof v !== "object" || Array.isArray(v) || typeof v.key !== "string" || !v.key) return null;
  const text = (k) => (typeof v[k] === "string" && v[k] ? v[k] : null);
  return { key: v.key, name: text("name") ?? v.key, icon: text("icon"), tint: v.tint === true };
}

/**
 * agent の program から、label pjp.agent.last に書く 1 行の JSON。
 * @param {{ key: string, name?: string, icon?: string | null, tint?: boolean }} program
 */
export function lastValue(program) {
  return JSON.stringify({ key: program.key, name: program.name || program.key, icon: program.icon || null, tint: Boolean(program.tint) });
}

/**
 * label pjp.agent.last を書く端末と値: 生きている端末で agent が動いていて (program.agent)、label が今の agent と違うもの。
 * @param {any[]} ts terminals()
 * @returns {[string, string][]} [address, 値]
 */
export function lastToWrite(ts) {
  const out = [];
  for (const x of Array.isArray(ts) ? ts : []) {
    if (!x || typeof x.address !== "string" || !isLive(x)) continue;
    const p = x.program;
    if (!p?.agent || typeof p.key !== "string" || !p.key) continue;
    const want = lastValue(p);
    if (labelsOf(x)[LAST] !== want) out.push([x.address, want]);
  }
  return out;
}

// パスを比べる形: \ を / に、連続する / を 1 つに (先頭の UNC // は残す)、末尾の / を外す
const normPath = (p) => {
  const s = String(p ?? "").replace(/\\/g, "/");
  const unc = s.startsWith("//");
  const collapsed = (unc ? s.slice(2) : s).replace(/\/+/g, "/").replace(/\/+$/, "");
  return unc ? `//${collapsed}` : collapsed;
};
const isWinPath = (p) => /^[A-Za-z]:(\/|$)/.test(p);

/**
 * herdr-app の settings.json から worktrees.directory を読む。読めない・未設定なら null。
 * @param {unknown} raw
 * @returns {string | null}
 */
export function parseWorktreeDir(raw) {
  if (typeof raw !== "string" || !raw.trim()) return null;
  let v;
  try {
    v = JSON.parse(raw);
  } catch {
    return null;
  }
  const d = v?.worktrees?.directory;
  return typeof d === "string" && d.trim() ? d.trim() : null;
}

// folder が base 配下の h/<単一フォルダ名> に一致するか
function matchesWorktreeBase(folder, base, userHome) {
  const f = normPath(folder);
  const b = normPath(base);
  if (!f || !b) return false;
  const ci = isWinPath(f) || isWinPath(b);
  const fold = (s) => (ci ? s.toLowerCase() : s);
  const matchTail = (rest) => {
    const r = fold(rest);
    if (!r.startsWith("h/")) return false;
    const name = rest.slice(2);
    return name.length > 0 && name !== "." && name !== ".." && !name.includes("/");
  };

  if (b.startsWith("~/")) {
    const rel = b.slice(2);
    if (!rel) return false;
    const prefix = `${fold(rel)}/`;
    if (f.startsWith("~/")) {
      const rest = f.slice(2);
      if (fold(rest).startsWith(prefix)) return matchTail(rest.slice(rel.length + 1));
      return false;
    }
    const h = normPath(userHome);
    if (h) {
      const hp = `${fold(h)}/${prefix}`;
      if (fold(f).startsWith(hp)) return matchTail(f.slice(h.length + 1 + rel.length + 1));
    }
    // リモートマシンのホームや userHome が未指定のときにも効かせる
    const m = isWinPath(f)
      ? /^[a-z]:\/users\/[^/]+\/(.+)$/i.exec(f)
      : /^\/(?:home\/[^/]+|Users\/[^/]+|root)\/(.+)$/.exec(f);
    if (m) {
      const rest = m[1];
      if (fold(rest).startsWith(prefix)) return matchTail(rest.slice(rel.length + 1));
    }
    return false;
  }

  if (isWinPath(b) || b.startsWith("/")) {
    const prefix = `${fold(b)}/`;
    if (fold(f).startsWith(prefix)) return matchTail(f.slice(b.length + 1));
  }
  return false;
}

/**
 * space.folder が ~/h の worktree (既定 ~/.herdr/worktrees/h/<名前>、または worktreeDir 配下の h/<名前>) か。
 * 本体の ~/h や他 repo の worktree (dotfiles など) は false。
 * @param {unknown} folder
 * @param {{ worktreeDir?: string | null, home?: string | null }} [opts]
 * @returns {boolean}
 */
export function isHubWorktreeFolder(folder, opts) {
  if (typeof folder !== "string" || !folder) return false;
  const worktreeDir = opts?.worktreeDir ?? null;
  const userHome = opts?.home ?? null;
  if (worktreeDir && matchesWorktreeBase(folder, worktreeDir, userHome)) return true;
  return matchesWorktreeBase(folder, DEFAULT_WORKTREE_DIR, userHome);
}

// 端末の明示の親の label (hc の parent が無い端末だけに効く。値は hc の parent と同じ形の住所: このマシンの端末は t42、ほかは u24/t10)
export const PARENT_LABEL = "pjp.parent";
// MQ release 専用ワーカーの role (pjp mq が起動する。MQ タブ専任とし、ConvTree の「その他」には出さない)
export const MQ_WORKER_ROLE = "mq-worker";
// space の名前の頭のチケット ID (pjp mark name の ticket_of・marks.js の TICKET と同じ形: TKT-n・WRK-TKT-n)
const TICKET_HEAD = /^([A-Z][A-Z0-9]*(?:-[A-Z][A-Z0-9]*)*-[0-9]+)(?:\s|$)/;

/**
 * 親の無い space を寄せるチケット ID: space の名前の頭の ID、無ければ space の中の生きている端末の label pjp.ticket (1 種類のときだけ)。
 * @param {any} s space
 * @param {any[]} inside その space にいる生きている端末
 * @returns {string | null}
 */
export function ticketOfSpace(s, inside) {
  const head = String(s?.name ?? "").trim().match(TICKET_HEAD)?.[1];
  if (head) return head;
  const ids = new Set();
  for (const x of inside ?? []) {
    const id = labelsOf(x)["pjp.ticket"];
    if (typeof id === "string" && id.trim()) ids.add(id.trim());
  }
  return ids.size === 1 ? [...ids][0] : null;
}

/**
 * ConvTree。
 * @param {any[]} ts terminals()
 * @param {any[]} sp spaces()
 * @param {any[]} ps panes()
 * @param {{ worktreeDir?: string | null, home?: string | null }} [opts]
 * @returns {{ groups: Group[], other: Group }} groups は根の群 (マシンごと)、other はどの ConvTree にも入らない space の節
 *
 * @typedef {{ kind: "group", key: string, label: string, machine: string | null, children: Space[] }} Group
 * @typedef {{ kind: "space", key: string, space: any, children: (Pane | Sub)[],
 *   adopted?: { by: "parent" | "ticket", parent: string, ticket?: string } }} Space adopted は hc の parent でなく寄せて入れた space (寄せ方と寄せた先の端末)
 * @typedef {{ kind: "pane", key: string, pane: any, term: any, program: any, role: "agent" | "last" | "terminal" | "panel" | "question" | "mod",
 *   last: { key: string, name: string, icon: string | null, tint: boolean } | null, children: (Space | Sub)[] }} Pane
 * @typedef {{ kind: "sub", key: string, term: any, children: (Space | Sub)[] }} Sub
 */
export function convoTree(ts, sp, ps, opts) {
  const worktreeOpts = opts && typeof opts === "object" ? opts : {};
  const all = (Array.isArray(ts) ? ts : []).filter((x) => x && typeof x.address === "string");
  const live = all.filter(isLive);
  const terminal = new Map(all.map((x) => [x.address, x]));
  const spaceList = Array.isArray(sp) ? sp : [];
  const spaceById = new Map(spaceList.map((s) => [s.id, s]));
  const spaceIndex = new Map(spaceList.map((s, i) => [s.id, i]));
  const tabSpace = new Map();
  for (const s of spaceList) for (const tab of s.tabs ?? []) tabSpace.set(tab.id, s.id);
  const paneList = (Array.isArray(ps) ? ps : []).filter((p) => p && tabSpace.has(p.tab));
  const paneOf = new Map();
  for (const p of paneList) if (p.terminal && !paneOf.has(p.terminal)) paneOf.set(p.terminal, p);
  // 端末のいる space: 映っているペインの space、無ければ label herdr.space (ペインを動かした後の古い label より、今のペインを信じる)
  const spaceOf = (x) => {
    const p = paneOf.get(x.address);
    if (p) return tabSpace.get(p.tab);
    const m = machineOf(x.address);
    const qualify = (id) => (id && m && !String(id).startsWith(`${m}/`) ? `${m}/${id}` : id || null);
    const labeled = qualify(labelsOf(x)["herdr.space"]);
    return labeled && spaceById.has(labeled) ? labeled : null;
  };
  // 端末の親: hc の parent、無ければ label pjp.parent (明示の親。その住所の端末が生きているときだけ。herdr-app do space.new で立てた端末には
  // hc の parent が付かず、hc には後から付ける手が無いので、hc label <端末> pjp.parent=<親の住所> で付ける)
  const parentOf = (x) => {
    if (x.parent) return x.parent;
    const want = labelsOf(x)[PARENT_LABEL];
    if (typeof want !== "string" || !want.trim() || want.trim() === x.address) return null;
    const p = terminal.get(want.trim());
    return p && isLive(p) ? p.address : null;
  };
  const kidsOf = new Map();
  for (const x of live) {
    const up = parentOf(x);
    if (!up) continue;
    if (!kidsOf.has(up)) kidsOf.set(up, []);
    kidsOf.get(up).push(x);
  }
  for (const list of kidsOf.values()) list.sort(byAddress);
  const kids = (x) => kidsOf.get(x.address) ?? [];
  const role = (x) => labelsOf(x)["pjp.role"];
  const liveParent = (x) => {
    const up = parentOf(x);
    const p = up ? terminal.get(up) : null;
    return Boolean(p && isLive(p));
  };
  // 生きている親のいる端末は根にしない (pjp.role=hub でも、親の下に入れ子にする)
  const isRoot = (x) => !liveParent(x) && (role(x) === "hub" || (!parentOf(x) && !role(x) && kids(x).some((k) => role(k) === "child")));

  const used = new Set(); // 木に出した space
  const seen = new Set(); // 木に出した端末

  // 端末の下: 別の space にいる子はその space の行、ペインの無い子は端末の行 (同じ space にペインのある子は、そのペインの行に出る)
  const below = (x, here) => {
    const out = [];
    for (const k of kids(x)) {
      if (seen.has(k.address)) continue;
      const at = spaceOf(k);
      if (at && at !== here) {
        const n = spaceNode(at);
        // hc の parent でなく label pjp.parent でつないだ子の space には、寄せた印を付ける (ホバーの文)
        if (n && !k.parent) n.adopted = { by: "parent", parent: x.address };
        if (n) out.push(n);
        continue;
      }
      if (paneOf.has(k.address)) continue;
      seen.add(k.address);
      const n = { kind: "sub", key: `term:${k.address}`, term: k, children: below(k, here) };
      if (!emptyTerm(n)) out.push(n);
    }
    return out;
  };

  // ペインの行。before: 同じ tab で、まだ端末のペインが出ていない (panel のまとめと問いを見分ける)
  const paneNode = (p, here, before) => {
    if (!p.terminal) {
      const mod = String(p.mod ?? p.title ?? "");
      const r = mod === PANEL_MOD || mod.startsWith(`${PANEL_MOD}-`) ? (before ? "panel" : "question") : "mod";
      return { kind: "pane", key: `pane:${p.pane}`, pane: p, term: null, program: null, role: r, last: null, children: [] };
    }
    const x = terminal.get(p.terminal) ?? null;
    if (x) seen.add(x.address);
    const program = p.program ?? x?.program ?? null;
    const agent = Boolean(program?.agent);
    const last = agent || !x ? null : parseLast(labelsOf(x)[LAST]);
    return {
      kind: "pane",
      key: `pane:${p.pane}`,
      pane: p,
      term: x,
      program,
      role: agent ? "agent" : last ? "last" : "terminal",
      last,
      children: x ? below(x, here) : [],
    };
  };

  const spaceNode = (id) => {
    if (!id || used.has(id) || !spaceById.has(id)) return null;
    used.add(id);
    const s = spaceById.get(id);
    const children = [];
    const tabs = [...(s.tabs ?? [])].sort((a, b) => (a.index ?? 0) - (b.index ?? 0));
    for (const tab of tabs) {
      let before = true;
      for (const p of paneList) {
        if (p.tab !== tab.id) continue;
        const n = paneNode(p, id, before);
        if (p.terminal) before = false;
        // panel (まとめ) のペインは木に出さない (問いのペインは答え待ちの印として出す)
        if (n.role !== "panel" && !emptyTerm(n)) children.push(n);
      }
    }
    // ペインに映っていない端末のうち、この space にいて親が同じ space にいないもの
    for (const x of live) {
      if (seen.has(x.address) || paneOf.has(x.address) || spaceOf(x) !== id) continue;
      const up = parentOf(x);
      const parent = up ? terminal.get(up) : null;
      if (parent && isLive(parent) && spaceOf(parent) === id) continue;
      seen.add(x.address);
      const n = { kind: "sub", key: `term:${x.address}`, term: x, children: below(x, id) };
      if (!emptyTerm(n)) children.push(n);
    }
    return { kind: "space", key: `space:${id}`, space: s, children };
  };

  const order = (x) => spaceIndex.get(spaceOf(x)) ?? Number.MAX_SAFE_INTEGER;
  const roots = live.filter(isRoot).sort((a, b) => order(a) - order(b) || byAddress(a, b));
  const groups = [];
  const groupFor = (machine) => {
    const key = `hub:${machine ?? ""}`;
    let g = groups.find((it) => it.key === key);
    if (!g) {
      g = { kind: "group", key, label: machine ? `${machine} · ${HUB_LABEL}` : HUB_LABEL, machine, children: [] };
      groups.push(g);
    }
    return g;
  };
  for (const x of roots) {
    const g = groupFor(machineOf(x.address));
    const n = spaceNode(spaceOf(x));
    if (n) g.children.push(n);
  }
  // 生きている端末がある ~/h の worktree の space は、pjp.role=hub 付与前の初期状態でも根に足す (既に別の木に入っているものは除く)
  const liveSpaces = new Set();
  for (const x of live) {
    const id = spaceOf(x);
    if (id) liveSpaces.add(id);
  }
  for (const s of spaceList) {
    if (!s || used.has(s.id) || !liveSpaces.has(s.id)) continue;
    if (!isHubWorktreeFolder(s.folder, worktreeOpts)) continue;
    const n = spaceNode(s.id);
    if (n) groupFor(s.machine || machineOf(s.id)).children.push(n);
  }
  // まだどの木にも入らない space を、チケット ID で同じ ID の会話 (pjp.role=hub で pjp.ticket が同じ生きている端末) の下に寄せる。ID は space の名前の
  // 頭 (pjp mark name と同じ形)、無ければ space の中の生きている端末の pjp.ticket (1 種類のときだけ)。会話がちょうど 1 つのときだけ寄せ、0 個・
  // 2 個以上なら寄せない (その他に残す)。寄せる先は会話の端末のペインの行 (ペインが無ければ端末の行) の子の末尾
  const hubsOf = new Map();
  for (const x of live) {
    const id = labelsOf(x)["pjp.ticket"];
    if (role(x) !== "hub" || typeof id !== "string" || !id) continue;
    if (!hubsOf.has(id)) hubsOf.set(id, []);
    hubsOf.get(id).push(x);
  }
  // MQ release 専用ワーカー (pjp.role=mq-worker) のみ (と space.new 既定の空 shell) がいる space か。
  // ユーザーが開いた非 shell コマンド・別 role・別 agent・子を持つ shell が同居する space は ConvTree に残す。
  const isMqWorkerOnlySpace = (spaceId) => {
    const inside = live.filter((x) => spaceOf(x) === spaceId);
    if (inside.length === 0) return false;
    let hasWorker = false;
    for (const x of inside) {
      const r = role(x);
      if (r === MQ_WORKER_ROLE) {
        hasWorker = true;
        continue;
      }
      if (r) return false;
      const p = paneOf.get(x.address);
      const prog = p?.program ?? x.program ?? null;
      const isEmptyShell = prog?.shell === true && !prog.agent && !parseLast(labelsOf(x)[LAST]) && kids(x).length === 0;
      if (!isEmptyShell) return false;
    }
    return hasWorker;
  };
  const placed = new Map(); // 端末の address → 木の中のその端末の行 (ペインの行か端末の行)
  const walk = (n) => {
    if ((n.kind === "pane" || n.kind === "sub") && n.term && !placed.has(n.term.address)) placed.set(n.term.address, n);
    n.children.forEach(walk);
  };
  groups.forEach(walk);
  for (const s of spaceList) {
    if (!s || used.has(s.id) || !liveSpaces.has(s.id) || isMqWorkerOnlySpace(s.id)) continue;
    const id = ticketOfSpace(s, live.filter((x) => spaceOf(x) === s.id));
    const hubs = id ? (hubsOf.get(id) ?? []) : [];
    if (hubs.length !== 1 || spaceOf(hubs[0]) === s.id) continue;
    const at = placed.get(hubs[0].address);
    if (!at) continue;
    const n = spaceNode(s.id);
    if (!n) continue;
    n.adopted = { by: "ticket", ticket: id, parent: hubs[0].address };
    at.children.push(n);
    walk(n);
  }
  for (const g of groups) {
    g.children.sort((a, b) => (spaceIndex.get(a.space.id) ?? Number.MAX_SAFE_INTEGER) - (spaceIndex.get(b.space.id) ?? Number.MAX_SAFE_INTEGER));
  }
  groups.sort((a, b) => (a.machine === null ? -1 : b.machine === null ? 1 : a.machine < b.machine ? -1 : a.machine > b.machine ? 1 : 0));
  const other = {
    kind: "group",
    key: OTHER,
    label: "その他",
    machine: null,
    children: spaceList
      .filter((s) => !isMqWorkerOnlySpace(s.id))
      .map((s) => spaceNode(s.id))
      .filter(Boolean),
  };
  return { groups: groups.filter((g) => g.children.length > 0), other };
}

// 寄せた space の行のホバーの文 (hc の parent でつながった space は空)
export function adoptedTip(n) {
  const a = n?.adopted;
  if (!a) return "";
  if (a.by === "ticket") return `チケット ID ${a.ticket} で ${a.parent} の会話の下に寄せた (hc の親が無い space)`;
  return `label ${PARENT_LABEL} で ${a.parent} の下に寄せた (hc の親が無い端末)`;
}

/**
 * 木を描く行に並べる (開いている行の子だけ)。guides は行の頭の段ごとの線: "│" (上の段の続き)・"├" (兄弟が後ろにいる)・"└" (最後の子)・"" (空き)。
 * 群の直下 (depth 0) の行は線を持たない。
 * @param {any[]} nodes
 * @param {(node: any) => boolean} isOpen
 * @returns {{ node: any, guides: string[], open: boolean }[]}
 */
// 空の端末の行 (出さない): 前面のプログラムが shell (terminals()・panes() の program.shell) だけで、agent が動いておらず、最後の agent の
// 控え (label pjp.agent.last) も、木に出す子 (子の space・子の端末) も無い端末。shell の中で shell でないコマンドが前面にいる端末・hc run --bg
// の常駐の端末 (program が shell でない)・program の分からない端末は出す
export function emptyTerm(n) {
  if (n.kind === "pane") return n.role === "terminal" && n.program?.shell === true && n.children.length === 0;
  if (n.kind === "sub") {
    const prog = n.term?.program;
    return prog?.shell === true && !prog.agent && !parseLast(labelsOf(n.term)[LAST]) && n.children.length === 0;
  }
  return false;
}

export function flatten(nodes, isOpen, lead = [], depth = 0, out = []) {
  nodes.forEach((n, i) => {
    const last = i === nodes.length - 1;
    const guides = depth === 0 ? [] : [...lead, last ? "└" : "├"];
    const open = n.children.length > 0 && isOpen(n);
    out.push({ node: n, guides, open });
    if (open) flatten(n.children, isOpen, depth === 0 ? [] : [...lead, last ? "" : "│"], depth + 1, out);
  });
  return out;
}

// 木のすべての行の key (畳んで描かなかった行も。畳んだ行の控えから、消えた行を捨てるのに使う)
export function allKeys(tree) {
  const keys = new Set();
  const walk = (n) => {
    keys.add(n.key);
    n.children.forEach(walk);
  };
  [...tree.groups, tree.other].forEach(walk);
  return keys;
}

// 2 行目の右に出す branch (pjp-spaces と同じく main・master と、名前と同じものは出さない)
export function branchOf(s) {
  const b = s?.branch ?? "";
  if (!b || b === "main" || b === "master" || b.toLowerCase() === String(s?.name ?? "").toLowerCase()) return "";
  return b;
}

// node 配下 (自身を含む) に spaceId を持つ space 行があるか
function containsSpace(node, spaceId) {
  if (node.kind === "space" && node.space.id === spaceId) return true;
  return node.children.some((c) => containsSpace(c, spaceId));
}

/**
 * 表示中の群 (rail 時はすべて、それ以外は開いている群。「その他」は開いているときのみ) の最上位 space を表示順に集める。
 * @param {{ groups: Group[], other: Group }} tree
 * @param {(key: string) => boolean} isOpenKey
 * @param {boolean} collapsed
 * @returns {Space[]}
 */
export function visibleRoots(tree, isOpenKey, collapsed = false) {
  const out = [];
  for (const g of [...tree.groups, tree.other]) {
    if (g.children.length === 0) continue;
    if (!collapsed && !isOpenKey(g.key)) continue;
    out.push(...g.children);
  }
  return out;
}

/**
 * root 上下移動 (dir: -1 = root-prev / +1 = root-next) の移動先 space id。移動しないときは null。
 * @param {{ groups: Group[], other: Group }} tree
 * @param {{ isOpenKey: (key: string) => boolean, collapsed?: boolean, activeSpaceId: string | null }} state
 * @param {-1 | 1} dir
 * @returns {string | null}
 */
export function stepRoot(tree, { isOpenKey, collapsed = false, activeSpaceId }, dir) {
  if (dir !== -1 && dir !== 1) return null;
  const roots = visibleRoots(tree, isOpenKey, collapsed);
  const len = roots.length;
  if (len === 0) return null;
  if (activeSpaceId != null) {
    const exact = roots.findIndex((r) => r.space.id === activeSpaceId);
    if (exact >= 0) {
      if (len <= 1) return null;
      return roots[(exact + dir + len) % len].space.id;
    }
    const ancestor = roots.findIndex((r) => containsSpace(r, activeSpaceId));
    if (ancestor >= 0) {
      const idx = dir > 0 ? (ancestor + 1) % len : ancestor;
      return roots[idx].space.id;
    }
  }
  return (dir > 0 ? roots[0] : roots[len - 1]).space.id;
}

/**
 * item 上下移動の対象 (表示中の pane 行と、配下に表示対象 pane 子行が無い space 行。sub 行はスキップ) を表示順に集める。
 * @param {{ groups: Group[], other: Group }} tree
 * @param {(key: string) => boolean} isOpenKey
 * @param {boolean} collapsed
 * @returns {({ kind: "pane", paneId: string, spaceId: string | null } | { kind: "space", spaceId: string })[]}
 */
export function itemTargets(tree, isOpenKey, collapsed = false) {
  const isOpen = (n) => isOpenKey(n.key);
  const isVisiblePane = (n) => n.kind === "pane" && (!collapsed || n.role === "agent");
  const paneSpace = new Map();
  const mapSpaces = (nodes, spaceId) => {
    for (const n of nodes) {
      const here = n.kind === "space" ? n.space.id : spaceId;
      if (n.kind === "pane" && here != null) paneSpace.set(n.key, here);
      mapSpaces(n.children, here);
    }
  };
  const targets = [];
  for (const g of [...tree.groups, tree.other]) {
    if (g.children.length === 0) continue;
    if (!collapsed && !isOpenKey(g.key)) continue;
    mapSpaces(g.children, null);
    for (const r of flatten(g.children, isOpen)) {
      const n = r.node;
      if (isVisiblePane(n)) {
        targets.push({ kind: "pane", paneId: n.pane.pane, spaceId: paneSpace.get(n.key) ?? null });
      } else if (n.kind === "space" && (!r.open || !n.children.some(isVisiblePane))) {
        targets.push({ kind: "space", spaceId: n.space.id });
      }
    }
  }
  return targets;
}

/**
 * item 上下移動 (dir: -1 = item-prev / +1 = item-next) の移動先。移動しないときは null。
 * @param {{ groups: Group[], other: Group }} tree
 * @param {{ isOpenKey: (key: string) => boolean, collapsed?: boolean, activeSpaceId: string | null, focusedPaneId: string | null }} state
 * @param {-1 | 1} dir
 * @returns {{ kind: "pane", paneId: string, spaceId: string | null } | { kind: "space", spaceId: string } | null}
 */
export function stepItem(tree, { isOpenKey, collapsed = false, activeSpaceId, focusedPaneId }, dir) {
  if (dir !== -1 && dir !== 1) return null;
  const targets = itemTargets(tree, isOpenKey, collapsed);
  const len = targets.length;
  if (len === 0) return null;
  if (len === 1) {
    const only = targets[0];
    if (only.kind === "pane" ? only.paneId === focusedPaneId : only.spaceId === activeSpaceId) return null;
    return only;
  }
  let idx = focusedPaneId != null ? targets.findIndex((t) => t.kind === "pane" && t.paneId === focusedPaneId) : -1;
  if (idx < 0 && activeSpaceId != null) idx = targets.findIndex((t) => t.kind === "space" && t.spaceId === activeSpaceId);
  if (idx < 0 && activeSpaceId != null) idx = targets.findIndex((t) => t.kind === "pane" && t.spaceId === activeSpaceId);
  if (idx >= 0) return targets[(idx + dir + len) % len];
  return dir > 0 ? targets[0] : targets[len - 1];
}

// ペインの無い端末の状態 (同梱の agents の kidStatus と同じ: error は blocked、done は idle)
const kidStatus = (k) => {
  const s = wordOf(k);
  return s === "error" ? "blocked" : s === "done" ? "idle" : s;
};

// program のアイコン (同梱の agents と同じ: tint なら字の色の svg、ほかは image)
function progIcon(p, size, color) {
  if (!p?.icon) return null;
  return p.tint ? svg(p.icon).size(size).flex_none().text_color(color) : image(p.icon).w(size).h(size).flex_none();
}

export default class ConvoTree extends View {
  init(_props, cx) {
    // 行ごとに開いているか (key → true / false)。既定 (開く。その他の節だけ畳む) と違うものを、localStorage の opened に残す
    try {
      this.opened = JSON.parse(localStorage.getItem("opened") ?? "{}");
    } catch {
      this.opened = {};
    }
    if (!this.opened || typeof this.opened !== "object" || Array.isArray(this.opened)) this.opened = {};
    this.keys = new Set(); // 最後に描いた木のすべての行の key (opened の控えから、消えた行を捨てる)
    this.pending = new Map(); // address -> { value, at }: 打った label (返るまで打ち直さない)
    // 木のスクロール。選び (今の space・キーボードのあるペイン) が替わったときだけ、その行が見える所まで最小だけ動かす
    this.scroll = ScrollHandle.new();
    this.lastPick = null;
    // 見る人ごとの字の大きさ (%)。上げ直しても残す
    try {
      this.zoom = readZoom(localStorage.getItem("zoom"));
    } catch {
      this.zoom = ZOOM.def;
    }
    // settings.json の worktrees.directory (非同期で読む。既定 ~/.herdr/worktrees は初回描画から同期的に効く)
    this.worktreeDir = null;
    try {
      const h = home();
      this.userHome = typeof h === "string" && h ? h : null;
    } catch {
      this.userHome = null;
    }
    if (checking()) return;
    cx.timer.every(LAST_EVERY, (cx) => this.recordLast(cx));
    this.loadWorktreeDir(cx);
    cx.spawn(async (cx) => {
      for (;;) {
        const command = await nextCommand();
        this.handleCommand(command);
        cx.notify();
      }
    });
  }

  // settings.json の worktrees.directory を非同期に読む (checking() の間は呼ばない)
  loadWorktreeDir(cx) {
    let base;
    try {
      base = appHome();
    } catch {
      return;
    }
    if (typeof base !== "string" || !base) return;
    const file = `${base.replace(/[\\/]+$/, "")}/settings.json`;
    cx.spawn(async (cx) => {
      try {
        const text = await readTextFile(file);
        const dir = parseWorktreeDir(text);
        if (dir && dir !== this.worktreeDir) {
          this.worktreeDir = dir;
          cx?.notify?.();
        }
      } catch {
        // settings.json が無い・読めないときは既定 (~/.herdr/worktrees) のまま
      }
    });
  }

  // 最後の agent を label pjp.agent.last に控える (頭のコメント)
  recordLast(cx) {
    const now = Date.now();
    const writes = lastToWrite(terminals());
    // 書き終えた (label が返った)・消えた端末の控えは捨てる
    const want = new Set(writes.map(([address]) => address));
    for (const address of [...this.pending.keys()]) if (!want.has(address)) this.pending.delete(address);
    for (const [address, value] of writes) {
      const p = this.pending.get(address);
      if (p && p.value === value && now - p.at < LAST_RETRY) continue;
      this.pending.set(address, { value, at: now });
      cx.spawn(async () => {
        try {
          await hc(["label", address, `${LAST}=${value}`]);
        } catch {
          // hc を起こせない。落ちても (終了コードが 0 でなくても) label が返らなければ、LAST_RETRY の後で打ち直す
        }
      });
    }
  }

  isOpen(key) {
    return this.opened[key] ?? key !== OTHER;
  }

  toggle(key, open) {
    const kept = {};
    for (const [k, v] of Object.entries(this.opened)) if (this.keys.has(k)) kept[k] = v;
    kept[key] = !open;
    this.opened = kept;
    try {
      localStorage.setItem("opened", JSON.stringify(kept));
    } catch {
      // 残せなくても今の表示は替える
    }
  }

  render() {
    const t = theme();
    const sp = spaces();
    const ps = panes();
    const ts = terminals();
    const tree = convoTree(ts, sp, ps, { worktreeDir: this.worktreeDir, home: this.userHome });
    const marks = spaceMarks(ts, sp, ps);
    const collapsed = narrow();
    // キーボードのあるペイン (panes() の focused は tab ごとに立ちうるので、focused() で 1 つに決める)
    this.focusedPane = focused()?.pane ?? null;
    const isOpen = (n) => this.isOpen(n.key);
    this.keys = allKeys(tree);
    const items = [];
    // 選んでいる行の items の中の位置 (キーボードのあるペインの行、無ければ今の space の行)
    let pickPane = null;
    let pickSpace = null;
    const note = (r) => {
      const n = r.node;
      if (n.kind === "pane" && n.pane.pane === this.focusedPane) pickPane = items.length;
      if (n.kind === "space" && n.space.active && pickSpace === null) pickSpace = items.length;
    };
    for (const g of [...tree.groups, tree.other]) {
      if (g.children.length === 0) continue;
      // rail は群の見出しを描かない (開け閉めできない) ので、群の畳みを見ずに並べる
      const open = collapsed || this.isOpen(g.key);
      const rows = open ? flatten(g.children, isOpen) : [];
      if (collapsed) {
        for (const r of rows) {
          const el = this.railRow(r, t, marks);
          if (!el) continue;
          note(r);
          items.push(el);
        }
        continue;
      }
      items.push(this.groupRow(g, open, t));
      // 根 (会話の space) の行: 会話の群の一番上の段。その他の節の space は根にしない
      for (const r of rows) {
        note(r);
        items.push(this.row(r, t, marks, g.key !== OTHER && r.guides.length === 0));
      }
    }
    // 選びが替わったら (キーで space・ペインを移った・押した・ほかの手で移った)、その行が見える所まで動かす。手でスクロールしている間は
    // 選びが替わらないので引き戻さない。scroll_to_item は見えている行なら動かさず、外れていれば最小だけ動かす
    const pick = `${sp.find((s) => s.active)?.id ?? ""}|${this.focusedPane ?? ""}`;
    const target = pickPane ?? pickSpace;
    if (pick !== this.lastPick) {
      this.lastPick = pick;
      if (target !== null) this.scroll.scroll_to_item(target);
    }
    return v_flex()
      .id("pjp-convo-tree")
      .size_full()
      .min_h(0)
      .bg(t.chrome)
      .text_size(BASE.text.pane)
      .when(!collapsed, (el) =>
        el.child(
          h_flex()
            .h(26)
            .flex_none()
            .pl(14)
            .pr(8)
            .items_center()
            .justify_between()
            .text_size(11)
            .text_color(t.dim)
            .child("ConvTree")
            .child(this.zoomControls(t)),
        ),
      )
      .when(!collapsed && tree.groups.length === 0, (el) =>
        el.child(div().px(14).pb(6).text_size(BASE.text.sub).text_color(t.dim).child("会話 (~/h の worktree や label pjp.role=hub の端末) がまだ無い")),
      )
      .child(
        v_flex()
          .id("convo-list")
          .flex_1()
          .min_h(0)
          .px(collapsed ? 0 : 6)
          .pb(12)
          .overflow_y_scrollbar()
          .mode("always")
          .track_scroll(this.scroll)
          .children(items),
      );
  }

  // 見る人ごとの字の大きさを替える
  setZoom(v, cx) {
    this.zoom = Math.min(ZOOM.max, Math.max(ZOOM.min, v));
    try {
      localStorage.setItem("zoom", String(this.zoom));
    } catch {
      // 残せなくても今の表示は替える
    }
    cx?.notify?.();
  }

  // 見出しの右端の「− <今の %> +」(pjp-hub-panel の上の行の組に寄せる)。押すと木の字・アイコン・状態の印・行の高さを 10% ずつ上げ下げし、% で
  // 100% に戻す。組そのものの大きさは % に従わない (押してもボタンがポインタの下から動かない)
  zoomControls(t) {
    const z = this.zoom;
    const seg = (id, label, tip, enabled, onClick, color, offColor = t.dim) =>
      h_flex()
        .id(id)
        .flex_none()
        .h(18)
        .min_w(18)
        .px(4)
        .justify_center()
        .items_center()
        .rounded(4)
        .text_size(11)
        .text_color(enabled ? color : offColor)
        .tooltip(tip)
        .when(enabled, (el) => el.cursor_pointer().hover((s) => s.bg(t.raised)).on_click(onClick))
        .child(label);
    const changed = z !== ZOOM.def;
    const step = (dir) => (_e, cx) => this.setZoom(this.zoom + dir * ZOOM.step, cx);
    return h_flex()
      .id("convo-zoom")
      .flex_none()
      .gap(1)
      .p(1)
      .items_center()
      .rounded(5)
      .border_1()
      .border_color(t.border)
      .child(seg("convo-zoom-out", "−", `木の字を小さく (${ZOOM.min}% まで)`, z > ZOOM.min, step(-1), t.foreground))
      .child(
        seg(
          "convo-zoom-reset",
          `${z}%`,
          changed ? `既定 (${ZOOM.def}%) に戻す` : `木の字の大きさ (既定 ${ZOOM.def}%)`,
          changed,
          (_e, cx) => this.setZoom(ZOOM.def, cx),
          t.accent,
          t.muted,
        ).min_w(38),
      )
      .child(seg("convo-zoom-in", "+", `木の字を大きく (${ZOOM.max}% まで)`, z < ZOOM.max, step(1), t.foreground));
  }

  // 群の見出し (押すと畳む)。その他の節は space の数も出す
  groupRow(g, open, t) {
    return h_flex()
      .id(g.key)
      .px(6)
      .pt(4)
      .h(22)
      .flex_none()
      .gap(5)
      .items_center()
      .text_size(GROUP_TEXT)
      .font_medium()
      .text_color(t.dim)
      .cursor_pointer()
      .hover((s) => s.text_color(t.foreground))
      .on_click((_e, cx) => {
        this.toggle(g.key, open);
        cx.notify();
      })
      .child(svg(`mods/workspace-chrome/chevron-${open ? "down" : "right"}.svg`).size(BASE.icon.chevron).flex_none())
      .child(div().truncate().child(g.label))
      .when(g.key === OTHER, (el) => el.child(div().flex_none().child(String(g.children.length))));
  }

  row(r, t, marks, root) {
    if (r.node.kind === "space") return this.spaceRow(r, t, marks, root);
    if (r.node.kind === "pane") return this.paneRow(r, t);
    return this.subRow(r, t);
  }

  // 行の枠: 頭に木の線 (段ごとに GUIDE の幅)、後ろに中身。mid は線の横棒の y (中身の 1 行目の真ん中)
  frame(r, id, h, mid, t, content) {
    return h_flex()
      .id(id)
      .h(h)
      .flex_none()
      .px(4)
      .rounded(5)
      .items_center()
      .children(r.guides.map((g) => this.guide(g, h, mid, t)))
      .child(content);
  }

  guide(g, h, mid, t) {
    const cell = div().relative().w(GUIDE).h(h).flex_none();
    if (!g) return cell;
    const color = t.input;
    return cell
      .child(div().absolute().left(GUIDE_X).top(0).w(1).h(g === "└" ? mid : h).bg(color))
      .when(g !== "│", (el) => el.child(div().absolute().left(GUIDE_X).top(mid).w(GUIDE - GUIDE_X - 1).h(1).bg(color)));
  }

  // 畳む印 (子が無ければ同じ幅の空き)
  chevron(r, t, z) {
    const w = z.icon.chevron;
    if (r.node.children.length === 0) return div().w(w).flex_none();
    return div()
      .id(`fold-${r.node.key}`)
      .w(w)
      .h(w * 1.4)
      .flex_none()
      .flex()
      .items_center()
      .justify_center()
      .rounded(3)
      .text_color(t.dim)
      .cursor_pointer()
      .hover((s) => s.bg(t.hover).text_color(t.foreground))
      .on_click((_e, cx) => {
        cx.stop_propagation();
        this.toggle(r.node.key, r.open);
        cx.notify();
      })
      .child(svg(`mods/workspace-chrome/chevron-${r.open ? "down" : "right"}.svg`).size(w).flex_none());
  }

  avatar(s, size, t) {
    const color = (shared("space.colors") ?? {})[s.id] ?? "ansi6";
    const fill = color.startsWith("#") ? color : (MARK[color] ?? t[color] ?? t.accent);
    return h_flex()
      .size(size)
      .flex_none()
      .rounded(4)
      .bg(fill)
      .items_center()
      .justify_center()
      .text_size(size * 0.58)
      .font_bold()
      .text_color("#ffffff")
      .child([...String(s.name ?? "")][0]?.toUpperCase() ?? "?");
  }

  // space の行: 1 行目に名前、会話の端末がいれば 2 行目に会話の印と branch、3 行目から解説動画 (pjp-spaces と同じ計算)。
  // root: 根 (会話の space) の行。背景を accent で薄く塗り、名前を太くして子の行と見分ける
  spaceRow(r, t, marks, root = false) {
    const s = r.node.space;
    const m = marks.get(s.id) ?? null;
    const videos = m?.videos ?? [];
    const z = sizes(r.guides.length === 0, this.zoom);
    const L = z.line;
    const h = m ? L.pad * 2 + L.name + L.mark * (1 + videos.length) : z.row.space;
    const mid = m ? L.pad + L.name / 2 : h / 2;
    const gap = z.gap * 0.8;
    const indent = z.icon.chevron + gap + z.icon.avatar + 2 * z.f + gap; // 畳む印・間・avatar・間 (2 行目からを名前の頭にそろえる)
    const branch = branchOf(s);
    const line = (el) => el.h(L.mark).line_height(`${L.mark}px`).pl(indent).items_center().text_size(z.text.mark);
    const content = v_flex()
      .flex_1()
      .min_w(0)
      .justify_center()
      .child(
        h_flex()
          .h(L.name)
          .line_height(`${L.name}px`)
          .gap(gap)
          .items_center()
          .text_size(z.text.space)
          .child(this.chevron(r, t, z))
          .child(div().mr(2 * z.f).child(this.avatar(s, z.icon.avatar, t)))
          .child(
            div()
              .flex_1()
              .min_w(0)
              .truncate()
              .text_color(t.foreground)
              .when(root, (e) => e.font_semibold())
              .when(Boolean(adoptedTip(r.node)), (e) => e.tooltip(`${s.name}\n${adoptedTip(r.node)}`))
              .child(s.name),
          ),
      )
      .when(Boolean(m), (el) =>
        el
          .child(
            line(h_flex())
              .gap(z.gap * 1.6)
              .child(div().flex_shrink(1).min_w(0).truncate().text_color(t.muted).when(Boolean(m.text), (e) => e.tooltip(m.tip)).child(m.text))
              .child(h_flex().flex_1().min_w(0).justify_end().text_color(t.dim).when(Boolean(branch), (e) => e.child(div().min_w(0).truncate().child(branch)))),
          )
          .children(
            videos.map((v) =>
              line(h_flex()).child(div().flex_1().min_w(0).truncate().text_color(v.state === "making" ? t.ansi3 : t.ansi2).tooltip(v.tip).child(v.text)),
            ),
          ),
      );
    const rest = root ? tint(t, "1f") : null;
    const hover = root ? tint(t, "33") : t.hover;
    return this.frame(r, `space-${s.id}`, h, mid, t, content)
      .cursor_pointer()
      .when(Boolean(root), (el) => el.mt(z.top))
      .when(s.active, (el) => el.bg(t.selected).border(PICKED).border_color(picked(t)))
      .when(!s.active && Boolean(rest), (el) => el.bg(rest))
      .when(!s.active, (el) => el.hover((st) => st.bg(hover)))
      .on_click(() => run("space.select", { id: s.id }));
  }

  // ペインの行の見せ方 (アイコン・名前・添え字・ホバー)
  paneLook(n, t, z = sizes(false)) {
    const p = n.pane;
    const x = n.term;
    const prog = n.program;
    const fallback = (name) => svg(`mods/workspace-chrome/${name}.svg`).size(z.icon.pane).flex_none().text_color(t.dim);
    switch (n.role) {
      case "agent":
        return { icon: progIcon(prog, z.icon.pane, t.foreground) ?? fallback("terminal"), name: x?.name || prog?.name || p.title || "agent", dim: false };
      case "last":
        return { icon: progIcon(n.last, z.icon.pane, t.foreground) ?? fallback("terminal"), name: n.last.name, dim: true, detail: `今は ${prog?.name || "shell"}` };
      case "terminal":
        return { icon: fallback("terminal"), name: x?.name || prog?.name || p.title || "terminal", dim: false };
      case "question":
        return { icon: fallback("panel-right"), name: "問い", dim: false };
      default:
        return { icon: fallback("square"), name: String(p.mod || p.title || "mod"), dim: false };
    }
  }

  paneRow(r, t) {
    const n = r.node;
    const p = n.pane;
    const z = sizes(r.guides.length === 0, this.zoom);
    const look = this.paneLook(n, t, z);
    const h = z.row.pane;
    const tip = [look.name, n.term?.address, n.program?.name, n.role === "last" ? `前に開いていた agent: ${n.last.name}` : null, p.cwd]
      .filter(Boolean)
      .join(" · ");
    const content = h_flex()
      .flex_1()
      .min_w(0)
      .h(h)
      .gap(z.gap)
      .items_center()
      .text_size(z.text.pane)
      .child(this.chevron(r, t, z))
      .child(div().flex_none().when(look.dim, (el) => el.opacity(0.45)).child(look.icon))
      .child(
        div()
          .flex_shrink(1)
          .min_w(0)
          .truncate()
          .text_color(p.focused ? t.foreground : t.muted)
          .when(look.dim, (el) => el.opacity(0.55))
          .child(look.name),
      )
      .when(Boolean(look.detail), (el) => el.child(div().flex_shrink(1).min_w(0).truncate().text_size(z.text.detail).text_color(t.dim).child(look.detail)))
      .child(div().flex_1())
      .when(n.role === "agent", (el) => el.child(this.status(t, p.status ?? wordOf(n.term) ?? "idle", false, z.f)));
    return this.frame(r, `pane-${p.pane}`, h, h / 2, t, content)
      .cursor_pointer()
      .when(Boolean(p.focused), (el) => el.bg(t.raised))
      .when(p.pane === this.focusedPane, (el) => el.border(PICKED).border_color(picked(t)))
      .hover((st) => st.bg(t.hover))
      .tooltip(tip)
      .on_click(() => run("pane.focus", { pane: p.pane }));
  }

  // ペインの無い端末の行 (hc run --bg・ペインの無い sub-agent)。押すと terminal.peek
  subRow(r, t) {
    const k = r.node.term;
    const z = sizes(r.guides.length === 0, this.zoom);
    const h = z.row.sub;
    const st = kidStatus(k);
    const content = h_flex()
      .flex_1()
      .min_w(0)
      .h(h)
      .gap(z.gap)
      .items_center()
      .text_size(z.text.sub)
      .child(this.chevron(r, t, z))
      .child(progIcon(k.program, z.icon.sub, t.foreground) ?? svg("mods/workspace-chrome/terminal.svg").size(z.icon.sub).flex_none().text_color(t.dim))
      .child(div().flex_1().min_w(0).truncate().text_color(t.muted).child(k.name || k.template || k.program?.name || k.address))
      .when(Boolean(st) && Boolean(k.program?.agent || st !== "idle"), (el) => el.child(this.status(t, st, false, z.f)));
    return this.frame(r, `term-${k.address}`, h, h / 2, t, content)
      .cursor_pointer()
      .hover((s) => s.bg(t.hover))
      .tooltip([k.name, k.address, k.program?.name].filter(Boolean).join(" · "))
      .on_click(() => run("terminal.peek", { terminal: k.address }));
  }

  // rail: space は色の印 (ホバーで名前と会話の印)、agent のペインは状態の印。ほかの行は出さない
  railRow(r, t, marks) {
    const cell = (el) => h_flex().flex_none().justify_center().child(el);
    const n = r.node;
    if (n.kind === "space") {
      const s = n.space;
      const m = marks.get(s.id);
      const tip = [s.name, m?.text, ...(m?.videos ?? []).map((v) => v.text), adoptedTip(n)].filter(Boolean).join("\n");
      return cell(
        h_flex()
          .id(`space-${s.id}`)
          .w(RAIL_CELL)
          .h(26)
          .rounded(6)
          .items_center()
          .justify_center()
          .cursor_pointer()
          .when(s.active, (el) => el.bg(t.selected).border(PICKED).border_color(picked(t)))
          .when(!s.active, (el) => el.hover((st) => st.bg(t.hover)))
          .tooltip(tip)
          .on_click(() => run("space.select", { id: s.id }))
          .child(this.avatar(s, 16, t)),
      );
    }
    if (n.kind !== "pane" || n.role !== "agent") return null;
    const p = n.pane;
    const look = this.paneLook(n, t, sizes(true));
    return cell(
      h_flex()
        .id(`pane-${p.pane}`)
        .w(RAIL_CELL)
        .h(22)
        .rounded(6)
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(Boolean(p.focused), (el) => el.bg(t.raised))
        .when(p.pane === this.focusedPane, (el) => el.border(PICKED).border_color(picked(t)))
        .hover((st) => st.bg(t.hover))
        .tooltip(look.name)
        .on_click(() => run("pane.focus", { pane: p.pane }))
        .child(this.status(t, p.status ?? "idle", true)),
    );
  }

  // 状態の印 (同梱の agents の status と同じ。compact: blocked を ! にする (rail)。f: 大きさの倍率 (行の字の倍率。rail は 1))
  status(t, word, compact = false, f = 1) {
    const color = t[word] ?? t.dim;
    if (word === "working")
      return svg("mods/workspace-chrome/spinner.svg").size(BASE.icon.status * f).mx(f).flex_none().text_color(t.working).spin(900);
    if (word === "blocked" && compact)
      return div().size(14).flex_none().rounded(4).bg(t.blocked + "26").text_size(10.5).font_bold().text_color(t.blocked).flex().items_center().justify_center().child("!");
    if (word === "blocked")
      return div().flex_none().px(5 * f).h(15 * f).rounded(4 * f).bg(t.blocked + "26").text_size(9.5 * f).font_semibold().text_color(t.blocked).flex().items_center().child("Needs you");
    if (word === "idle") return div().size(7 * f).mx(3 * f).flex_none().rounded(4 * f).border(1.5 * f).border_color(t.idle ?? t.dim);
    return div().size(7 * f).mx(3 * f).flex_none().rounded(4 * f).bg(word === "done" ? color : t.dim + "00");
  }

  // キーの命令 ("root-prev" / "root-next" / "item-prev" / "item-next")。pjp-sidebar-tabs が ConvTree タブ表示中だけ委譲してくる
  handleCommand(command) {
    const dir = command === "root-prev" || command === "item-prev" ? -1 : command === "root-next" || command === "item-next" ? 1 : 0;
    if (!dir) return;
    const sp = spaces() ?? [];
    const tree = convoTree(terminals(), sp, panes(), { worktreeDir: this.worktreeDir, home: this.userHome });
    const activeSpaceId = sp.find((s) => s.active)?.id ?? null;
    const collapsed = narrow();
    const isOpenKey = (key) => this.isOpen(key);
    if (command.startsWith("root-")) {
      const id = stepRoot(tree, { isOpenKey, collapsed, activeSpaceId }, dir);
      if (id) run("space.select", { id });
      return;
    }
    const focusedPaneId = focused()?.pane ?? null;
    const target = stepItem(tree, { isOpenKey, collapsed, activeSpaceId, focusedPaneId }, dir);
    if (!target) return;
    if (target.kind === "pane") run("pane.focus", { pane: target.paneId });
    else run("space.select", { id: target.spaceId });
  }
}
