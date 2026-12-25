// marks.js: 会話の印の計算 (space の行の 2 行目と 3 行目からの解説動画の行の文字)。herdr-app の外のもの (gpui-kit・herdr) を import しない
// 素の関数だけを置く。
//
// 同じ中身のファイルが 2 つある: mod pjp-spaces (win/herdr-app/mods/pjp-spaces/marks.js。元) と mod pjp-convo-tree
// (win/herdr-app/mods/pjp-convo-tree/marks.js。写し)。herdr-app 0.1.16 は mod が自分のフォルダの外のファイルを import することを
// 許さない (gpui-kit の shell の module の resolver が「resolves outside the application directory」で断る) ので、写しを置く。直すときは
// 元を直して写しに写す (cp mods/pjp-spaces/marks.js mods/pjp-convo-tree/marks.js)。2 つが同じかは win/herdr-app/pjp-convo-tree.test.mjs
// が確かめる (CI の pjp-spaces)。
//
// pjp-spaces: ここから会話の印 (claude-skills の docs/superpowers/specs/2026-11-15-windows-herdr-app-hc-design.md の §7.5)。
//
// 会話は、label pjp.role が hub か child の生きている端末 (pjp mark name・pjp child new が付ける) と、生きている子のいる端末
// (pjp mark name より先に子を立てた会話も入れる) と、解説動画の印 (label pjp.video.<id>) のある生きている端末 (pjp mark name を
// 打っていない Linux の会話でも、作った動画の印が出る。会話の手伝いの端末は除き、印は親の行に出す)。子は、parent がその端末で
// pjp.role が child の生きている端末。会話の端末が
// いる space は行を 2 行にし、2 行目に会話ごとに、頭に会話の端末の hc の address (hc send の <hc from="…"> と同じ形。このマシンの
// 端末は素の ID、ほかのマシンの端末は <machine>/<ID>)、その後ろに印を旧 herdr の sidebar の stat・parent と同じ並び (頭に ❓) で出す。
// 例: 子の space に `<machine>/t10d 🌱 ↑ TKT-n`、ハブの space に `t53 🌳[1]🔄`、印の無い会話の space に `t53` (address は必ず出す)
//
//   ❓       ユーザーの答え・対応を待っている: その端末の status が blocked (確認の画面) か error (エラーで止まっている) か、
//            label pjp.asking がある (文で問いを出している間。pjp mark asking が付け、answered が外す。status は問わない)。
//            印の先頭 (🌱 より前) に出す (2 行目は右から切れるので、狭い sidebar でも見える)。親の行へは伝えない
//   🌱       その端末に親がいる (parent が空でない)
//   🌳[N]    生きている子が N 人
//   🔄       子か孫 (子をたどる) のどれかが working。🌳[N] の直後に出す
//   👀       裏の作業が動いている: 記録 (records) に working がある (subagent) か、自分が立てた手伝いの端末 (pjp.role の無い
//            生きている端末。hc run --bg) が working。会話の状態は問わない。子孫の 👀 も上の親へ伝える
//   🚦/🚀/⚠️ pjp mq のキュー状態 (label pjp.mq の JSON: {"state":"waiting"|"running"|"action","count":N,"text":"…"})。
//            ⚠️ (action: 要対応) は ❓ の直後に、🚀 (running: 実行中)・🚦 (waiting: 待機中) は 👀 の後ろに出す
//   🗑️       pjp.finished があり、子が 0 人で、working でもなく、❓ でも 👀 でも pjp.mq でもなく、作っている解説動画 (🎬⏳) も無い
//   ↑ TKT-n  親の端末の pjp.ticket (無ければ親の space の名前。チケットの ID で始まる名前なら ID だけ)
//
// 3 行目から、解説動画を 1 本 1 行で出す (claude-skills の docs/superpowers/specs/2026-11-21-spaces-video-mark-design.md の §11):
//
//   🎬⏳:<名前>  解説動画を 1 本作っている (作り始めから、書き出して Notion に載せ終えるまで)
//   🎬✅:<名前>  解説動画を 1 本作り終えて載せたが、ユーザーがまだ見ていない。見たら (pjp mark video watched) 消える
//
//   どちらも label pjp.video.<作り始めた日時> (値は JSON。pjp mark video が付け外しする) で、名前はその name。会話の端末・その
//   手伝いの端末・子をたどった子孫とその手伝いの端末の動画を集め (👀 と同じ範囲)、⏳ を先、✅ を後に、それぞれ作り始めた順に
//   並べる。行の高さは動画の本数だけ増やす (1 行の高さと間は 2 行目と同じ)。space に会話が 2 つ以上いれば、会話ごとに集めた
//   動画をまとめて同じ順に並べる (同じ動画は 1 本。どの会話のものかはホバーで見る)
//
// - ❓ は status の done だけでは出さない: 文で問いを書いてターンを終えた会話も、子の報告や merge を待つ会話も done で、
//   見分けられない。文の問いは、ハブが問いを出してターンを終える直前に pjp mark asking で知らせる。子の ❓ は親の行へ伝えない
//   (子の行に出るし、子の blocked・error は hc が親に知らせる)
// - 手伝いの端末は 🌳[N] にも 🔄 にも数えない (会話の子ではない)
// - 1 つの space に会話が 2 つ以上いれば、会話ごとに address の後ろへ名札 (pjp.ticket・英字・名前の順に、あるもの。どれも無ければ
//   address だけで、二重に出さない) を付け、「 │ 」で区切る (例 `t53 TKT-n 🌳[2] │ t5k TKT-m 🌳[1]🔄`)。印の無い会話も
//   address と名札を出す。会話の並びは tab の順、同じ tab なら作った順 (address の順)
// - Claude Code が records に載せるのは動いている subagent だけ (裏の Bash・Monitor は載せない)。subagent が動いている間は、
//   ターンを終えても会話の status は working のまま (2026-11-17・18 に Claude Code 2.1.325 と Windows の 2.1.318 で見た) なので、
//   旧 herdr のように「止まった会話」に絞ると 👀 が出ない。会話の状態を問わず、裏の作業が動いていれば出す
// - terminals() の parent と address は、このマシンの端末なら素の ID、ほかのマシンなら <machine>/<ID>。label の herdr.space・
//   herdr.tab はそのマシンの中の id なので、ほかのマシンの端末では頭に <machine>/ を足して spaces() の id と比べる。label の
//   無い端末は、映っているペイン (panes()) から space を引く
// making・made は動画の行の頭 (後ろに「:<名前>」)
export const MARKS = {
  ask: "❓",
  child: "🌱",
  parent: "🌳",
  busy: "🔄",
  watch: "👀",
  mqWait: "🚦",
  mqRun: "🚀",
  mqAct: "⚠️",
  making: "🎬⏳",
  made: "🎬✅",
  trash: "🗑\uFE0F",
  up: "↑",
};
export const ROLES = new Set(["hub", "child"]);
const TICKET = /^([A-Z][A-Z0-9]*(?:-[A-Z][A-Z0-9]*)*-[0-9]+)(?: |$)/;
const SEPARATOR = " │ ";
// pjp-spaces: ホバーに出す問いの要旨 (pjp.asking) と解説動画の名前の字数。pjp mark asking・video も、これより長いものには note を出す
const ASK_MAX = 60;
// pjp-spaces: 解説動画の印の label の名前の頭 (後ろは作り始めた日時。pjp mark video の LABEL_PREFIX)
const VIDEO_PREFIX = "pjp.video.";
// dotfiles-ref.LINT.IfChange(mq-label)
// pjp-spaces: pjp mq のキュー状態の label ({"state":"waiting"|"running"|"action","count":N,"text":"…"})
const MQ_LABEL = "pjp.mq";
const MQ_STATES = new Set(["waiting", "running", "action"]);
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/src/labels.rs:mq-label)
// pjp-spaces: 2 行の行 (会話の端末がいる space) の高さ。1 行の行は元の rowHeight のまま
export const rowHeight2 = ({ tree }) => (tree ? 42 : 44);
// pjp-spaces: 3 行目からの動画の行 1 本ぶんの高さ (2 行目と同じ、行の高さ 16 と行の間 1)。2 行の行に本数ぶん足す
export const VIDEO_LINE = 17;
// pjp-spaces: 名前の幅を測る物差し (props の debug のときだけ出す)。半角は 10 字ごとに A・B…、全角は 10 字ごとに十・廿・卅・卌
export const RULERS = [
  "123456789A123456789B123456789C123456789D123456789E123456789F123456789G",
  "一二三四五六七八九十一二三四五六七八九廿一二三四五六七八九卅一二三四五六七八九卌",
];

export const isLive = (x) => (x?.state ?? "live") === "live";
// 平らな語 (working・blocked・done・idle・error)。報告そのもの ({ state, … }) の形で来ても読む
export const wordOf = (x) => (typeof x?.status === "string" ? x.status : (x?.status?.state ?? x?.report?.state ?? null));
export const labelsOf = (x) => x?.labels ?? {};
export const machineOf = (address) => {
  const at = String(address ?? "").lastIndexOf("/");
  return at < 0 ? null : String(address).slice(0, at);
};
// 報告のほかの記録 (hc の records は id → 記録)
const recordsOf = (x) => {
  const r = x?.records ?? x?.report?.records ?? null;
  return Array.isArray(r) ? r : Object.values(r ?? {});
};
// pjp-spaces: 解説動画の並び。作っているもの (⏳) を先、済んだもの (✅) を後に、それぞれ作り始めた順 (pjp mark video と同じ)
const byVideo = (a, b) =>
  (a.state === b.state ? 0 : a.state === "making" ? -1 : 1) ||
  (a.started < b.started ? -1 : a.started > b.started ? 1 : 0) ||
  (a.key < b.key ? -1 : a.key > b.key ? 1 : 0);

/**
 * pjp-spaces: 端末の解説動画の印 (label pjp.video.<id> の JSON の値)。読めない値 (JSON の object でない・state が making・done で
 * ない) は除く。名前・日時の改行と続く空白は 1 つの空白にする (ホバーは 1 本 1 行)。
 * @param {any} x terminals() の 1 件
 * @returns {{ key: string, name: string, state: "making" | "done", started: string, ended: string | null, from: string | null }[]}
 */
export function videosOf(x) {
  const out = [];
  for (const [key, raw] of Object.entries(labelsOf(x))) {
    if (!key.startsWith(VIDEO_PREFIX) || key.length === VIDEO_PREFIX.length || typeof raw !== "string") continue;
    let v;
    try {
      v = JSON.parse(raw);
    } catch {
      continue;
    }
    if (!v || typeof v !== "object" || Array.isArray(v) || (v.state !== "making" && v.state !== "done")) continue;
    const text = (k) => (typeof v[k] === "string" ? v[k].replace(/\s+/g, " ").trim() : "");
    out.push({ key, name: text("name") || key.slice(VIDEO_PREFIX.length), state: v.state, started: text("started"), ended: text("ended") || null, from: text("from") || null });
  }
  return out.sort(byVideo);
}
const hasVideoLabel = (x) => Object.keys(labelsOf(x)).some((k) => k.startsWith(VIDEO_PREFIX));

/**
 * pjp-spaces: 端末の pjp.mq label ({"state":"waiting"|"running"|"action","count":N,"text":"…"}) を安全に読む。
 * 不正 JSON・空文字・知らない state は null を返す。
 * @param {any} x terminals() の 1 件
 * @returns {{ state: "waiting" | "running" | "action", count: number, text: string } | null}
 */
export function mqOf(x) {
  const raw = labelsOf(x)[MQ_LABEL];
  if (typeof raw !== "string" || raw.trim() === "") return null;
  let v;
  try {
    v = JSON.parse(raw);
  } catch {
    return null;
  }
  if (!v || typeof v !== "object" || Array.isArray(v) || !MQ_STATES.has(v.state)) return null;
  const count = typeof v.count === "number" && Number.isFinite(v.count) && v.count > 0 ? Math.floor(v.count) : 0;
  const text = typeof v.text === "string" ? v.text.replace(/\s+/g, " ").trim() : "";
  return { state: v.state, count, text };
}
// 3 行目からの動画の行の文字 (🎬⏳:<名前>・🎬✅:<名前>。ユーザーが書いた形のまま、「:」の後ろに空白を置かない)
export const videoText = (v) => `${v.state === "making" ? MARKS.making : MARKS.made}:${v.name}`;
// 同じ動画 (名前・作り始めた日時・状態が同じ) を 1 本にする。先に来たものを残す (videoOf で items の 1 件から動画を引く)
const once = (items, videoOf) => {
  const seen = new Set();
  return items.filter((item) => {
    const v = videoOf(item);
    const k = JSON.stringify([v.name, v.started, v.state]);
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
};
// 2026-11-21T13:05:12+09:00 → 11/21 13:05 (読めなければそのまま。pjp mark video の short_time と同じ)
const shortTime = (iso) => {
  const m = /^\d{4}-(\d{2})-(\d{2})T(\d{2}:\d{2})/.exec(iso ?? "");
  return m ? `${Number(m[1])}/${Number(m[2])} ${m[3]}` : String(iso ?? "");
};

// 作った順。hc の address は t の後ろが 36 進の数 (t9・ta・t10) なので、桁の数、次に字の順で比べる
export const byAddress = (a, b) => {
  const id = (x) => x.address.slice(x.address.lastIndexOf("/") + 1);
  const [p, q] = [id(a), id(b)];
  if (p.length !== q.length) return p.length - q.length;
  return p < q ? -1 : p > q ? 1 : a.address < b.address ? -1 : a.address > b.address ? 1 : 0;
};

/**
 * pjp-spaces: 会話の端末がいる space ごとの印。
 * @param {any[]} ts terminals()
 * @param {any[]} sp spaces()
 * @param {any[]} ps panes()
 * @returns {Map<string, { text: string, tip: string, count: number, videos: { state: "making" | "done", text: string, tip: string }[] }>}
 *   会話の端末がいる space だけ (印が 1 つも無くても入る)。text は 2 行目の文字 (会話ごとに頭へ端末の address)、tip は 2 行目の
 *   ホバーで出す会話ごとの説明 (1 会話 1 行。解説動画があれば、その下に字下げして 1 本 1 行)、count は会話の数、videos は 3 行目からの
 *   動画の行 (1 本 1 行。text はその行の文字 `🎬⏳:<名前>`、tip はその行のホバーで出すその動画の説明)
 */
export function spaceMarks(ts, sp, ps) {
  const all = (Array.isArray(ts) ? ts : []).filter((x) => x && typeof x.address === "string");
  const terminal = new Map(all.map((x) => [x.address, x]));
  const spaceById = new Map();
  const tabSpace = new Map();
  const tabIndex = new Map();
  for (const s of Array.isArray(sp) ? sp : []) {
    spaceById.set(s.id, s);
    for (const tab of s.tabs ?? []) {
      tabSpace.set(tab.id, s.id);
      tabIndex.set(tab.id, tab.index ?? 0);
    }
  }
  const paneAt = new Map();
  for (const p of Array.isArray(ps) ? ps : []) {
    if (p?.terminal && tabSpace.has(p.tab)) paneAt.set(p.terminal, { space: tabSpace.get(p.tab), tab: p.tab });
  }
  const placeOf = (x) => {
    const l = labelsOf(x);
    const m = machineOf(x.address);
    const qualify = (id) => (id && m && !String(id).startsWith(`${m}/`) ? `${m}/${id}` : id || null);
    if (l["herdr.space"]) return { space: qualify(l["herdr.space"]), tab: qualify(l["herdr.tab"]) };
    return paneAt.get(x.address) ?? null;
  };

  // 親ごとの、生きている子 (pjp.role が child) と、手伝いの端末 (pjp.role の無い生きている端末。hc run --bg で立てたもの)
  const kidsOf = new Map();
  const helpersOf = new Map();
  const push = (m, k, v) => (m.has(k) ? m.get(k).push(v) : m.set(k, [v]));
  for (const x of all) {
    if (!isLive(x) || !x.parent) continue;
    const role = labelsOf(x)["pjp.role"];
    if (role === "child") push(kidsOf, x.parent, x);
    else if (!ROLES.has(role)) push(helpersOf, x.parent, x);
  }
  const kids = (x) => kidsOf.get(x.address) ?? [];
  // 子孫 (子をたどる) のどれかが test に合うか。同じ端末は 2 度たどらない (親子が輪になっていても止まる)
  const someBelow = (x, test) => {
    const seen = new Set([x.address]);
    const todo = [...kids(x)];
    while (todo.length) {
      const k = todo.shift();
      if (seen.has(k.address)) continue;
      seen.add(k.address);
      if (test(k)) return true;
      todo.push(...kids(k));
    }
    return false;
  };
  // 裏の作業: 動いている subagent (records) と、working の手伝いの端末
  const working = (x) => recordsOf(x).filter((r) => r?.state === "working").length;
  const helping = (x) => (helpersOf.get(x.address) ?? []).filter((h) => wordOf(h) === "working").length;
  const backstage = (x) => working(x) + helping(x) > 0;
  // 端末ごとの解説動画の印 (label の JSON は描くたびに 1 端末 1 回だけ読む)
  const videoMemo = new Map();
  const videosAt = (x) => {
    if (!videoMemo.has(x.address)) videoMemo.set(x.address, videosOf(x));
    return videoMemo.get(x.address);
  };
  // 解説動画: 会話の端末・その手伝いの端末・子をたどった子孫とその手伝いの端末の印 (👀 と同じ範囲。同じ端末は 2 度数えない)
  const videosBelow = (x) => {
    const out = [];
    const seen = new Set();
    const take = (n) => {
      if (seen.has(n.address)) return;
      seen.add(n.address);
      for (const v of videosAt(n)) out.push({ ...v, holder: n });
    };
    const todo = [x];
    while (todo.length) {
      const n = todo.shift();
      if (seen.has(n.address)) continue;
      take(n);
      for (const h of helpersOf.get(n.address) ?? []) take(h);
      todo.push(...kids(n));
    }
    // 同じ動画の写し (名前・作り始めた日時・状態が同じ。片付けで親へ移した後に子を終えられなかったとき) は 1 本に数える
    return once(out.sort(byVideo), (v) => v);
  };
  const ticketOf = (x) => labelsOf(x)["pjp.ticket"] || null;
  const letterOf = (x) => labelsOf(x)["pjp.letter"] || null;
  // 文の問いの要旨 (pjp.asking)。説明は 1 会話 1 行なので、改行と続く空白は 1 つの空白にし、空白だけなら無いとみなす
  const askingOf = (x) => String(labelsOf(x)["pjp.asking"] ?? "").replace(/\s+/g, " ").trim();
  // ホバーに出す要旨は ASK_MAX 字まで (長い要旨で説明の行が伸びないように)
  const clip = (s) => ([...s].length > ASK_MAX ? `${[...s].slice(0, ASK_MAX).join("")}…` : s);
  // 動画の印がどの端末のものか (この会話・子 A <machine>/t92・TKT-n <machine>/t40・手伝いの端末 t60)
  const holderOf = (v, x) => {
    if (v.holder === x) return "この会話";
    const h = v.holder;
    const tag = letterOf(h) ? `子 ${letterOf(h)}` : (ticketOf(h) ?? (ROLES.has(labelsOf(h)["pjp.role"]) ? null : "手伝いの端末"));
    return [tag, h.address].filter(Boolean).join(" ");
  };
  // 1 本 1 行の説明 (pjp mark video の describe と同じ形。頭は動画の行と同じ 🎬⏳:<名前>)
  const videoLine = (v, x) => {
    const parts = [holderOf(v, x), v.state === "making" ? `${shortTime(v.started)} から作っている` : `${shortTime(v.ended || v.started)} に載せた・見ていない`];
    if (v.from) parts.push(`片付けた${v.from} から移した`);
    return `${videoText({ ...v, name: clip(v.name) })} (${parts.join("・")})`;
  };
  // 会話の名札と端末 (ホバーの会話の行の頭。TKT-n · t1m · 子 A)
  const whoOf = (x) => [ticketOf(x) ?? "チケットなし", x.address, letterOf(x) ? `子 ${letterOf(x)}` : null].filter(Boolean).join(" · ");
  const parentOf = (x) => (x.parent ? (terminal.get(x.parent) ?? null) : null);
  const upOf = (x) => {
    const p = parentOf(x);
    if (!p) return "";
    if (ticketOf(p)) return `${MARKS.up} ${ticketOf(p)}`;
    const name = String(spaceById.get(placeOf(p)?.space)?.name ?? "").trim();
    return name ? `${MARKS.up} ${name.match(TICKET)?.[1] ?? name}` : "";
  };

  // 会話のもと: pjp.role が hub か child、か生きている子がいる。会話の手伝いの端末 (pjp.role の無い、そういう端末を親に持つ端末) は、
  // 動画の印を持っていても自分の会話にしない (印は親の行に出る。同じ space に映っても二重に数えない)
  const convoBase = (x) => ROLES.has(labelsOf(x)["pjp.role"]) || kids(x).length > 0;
  const helperOfConvo = (x) => {
    if (ROLES.has(labelsOf(x)["pjp.role"]) || !x.parent) return false;
    const p = terminal.get(x.parent);
    return Boolean(p && isLive(p) && convoBase(p));
  };
  const convos = new Map();
  for (const x of all) {
    if (!isLive(x) || !(convoBase(x) || ((videosAt(x).length > 0 || mqOf(x) !== null) && !helperOfConvo(x)))) continue;
    const at = placeOf(x);
    if (!at?.space || !spaceById.has(at.space)) continue;
    if (!convos.has(at.space)) convos.set(at.space, []);
    convos.get(at.space).push({ x, tab: at.tab });
  }

  const out = new Map();
  for (const [id, list] of convos) {
    list.sort((a, b) => (tabIndex.get(a.tab) ?? 0) - (tabIndex.get(b.tab) ?? 0) || byAddress(a.x, b.x));
    const many = list.length > 1;
    const texts = [];
    const tips = [];
    const found = []; // 動画の行のもと: 会話ごとに集めた動画と、集めた会話
    for (const { x } of list) {
      const n = kids(x).length;
      const word = wordOf(x);
      // ❓ で待っているもの (この端末だけを見る。子孫の分は親へ伝えない)
      const asking = askingOf(x);
      const waits = [word === "blocked" && "確認の画面", word === "error" && "エラーで止まっている", asking && `問い: ${clip(asking)}`].filter(Boolean);
      const busy = n > 0 && someBelow(x, (k) => wordOf(k) === "working");
      const self = backstage(x);
      const watched = self || someBelow(x, backstage);
      // 解説動画 (3 行目からの行に出す。2 行目には出さない)。作っているもの (⏳) が 1 つでもあれば 🗑️ を出さない (作っている
      // 間に閉じると止まる)
      const videos = videosBelow(x);
      const makingN = videos.filter((v) => v.state === "making").length;
      const madeN = videos.length - makingN;
      const mq = mqOf(x);
      const finished = Boolean(labelsOf(x)["pjp.finished"]) && n === 0 && word !== "working" && waits.length === 0 && !watched && makingN === 0 && !mq;
      const stat =
        (waits.length > 0 ? MARKS.ask : "") +
        (mq?.state === "action" ? MARKS.mqAct : "") +
        (x.parent ? MARKS.child : "") +
        (n > 0 ? `${MARKS.parent}[${n}]${busy ? MARKS.busy : ""}` : "") +
        (watched ? MARKS.watch : "") +
        (mq?.state === "running" ? MARKS.mqRun : mq?.state === "waiting" ? MARKS.mqWait : "") +
        (finished ? MARKS.trash : "");
      const own = [stat, upOf(x)].filter(Boolean).join(" ");
      // 頭に会話の端末の address (印の有無を問わない)。会話が 2 つ以上なら、その後ろに名札 (address しか無ければ二重に出さない)
      const tag = many ? ticketOf(x) || letterOf(x) || x.name || null : null;
      texts.push([x.address, tag !== x.address && tag, own].filter(Boolean).join(" "));

      const p = parentOf(x);
      const facts = [];
      if (waits.length > 0) facts.push(`待っている (${waits.join("・")})`);
      if (x.parent) facts.push(`親 ${p ? (ticketOf(p) ?? p.address) : x.parent}`);
      if (n > 0) facts.push(`子 ${n} 人 (${kids(x).map((k) => letterOf(k) || k.address).join(" ")})`);
      if (busy) facts.push("動いている子孫がいる");
      if (self) {
        const parts = [working(x) ? `subagent ${working(x)}` : null, helping(x) ? `手伝いの端末 ${helping(x)}` : null];
        facts.push(`裏の作業が動いている (${parts.filter(Boolean).join("・")})`);
      } else if (watched) facts.push("裏の作業が動いている子孫がいる");
      if (videos.length > 0) facts.push(`解説動画 (${[makingN ? `作っている ${makingN}` : null, madeN ? `見ていない ${madeN}` : null].filter(Boolean).join("・")})`);
      if (mq) {
        const label = mq.state === "action" ? "MQ 要対応" : mq.state === "running" ? "MQ 実行中" : "MQ 待機中";
        const detail = [mq.count > 0 ? `${mq.count} 件` : null, mq.text ? clip(mq.text) : null].filter(Boolean).join("・");
        facts.push(detail ? `${label} (${detail})` : label);
      }
      if (finished) facts.push(`済んだ (${labelsOf(x)["pjp.finished"]})`);
      tips.push(`${whoOf(x)}: ${facts.length ? facts.join("、") : "印なし"}`);
      // 動画ごとの行 (状態・名前・どの端末か・時刻)。会話の行の下に字下げして 1 本 1 行
      for (const v of videos) {
        tips.push(`  ${videoLine(v, x)}`);
        found.push({ v, x });
      }
    }
    // 3 行目からの動画の行: space の会話の動画をまとめて、⏳ を先、✅ を後に、それぞれ作り始めた順 (会話が 2 つ以上でも 1 つの
    // 並び。同じ順なら会話の順)。同じ space の親子の会話から 2 度集まった動画と写しは 1 本。会話が 2 つ以上なら、行のホバーの
    // 頭にどの会話のものかを書く
    const videos = once(found.sort((a, b) => byVideo(a.v, b.v)), (f) => f.v).map(({ v, x }) => ({
      state: v.state,
      text: videoText(v),
      tip: many ? `${whoOf(x)}: ${videoLine(v, x)}` : videoLine(v, x),
    }));
    out.set(id, { text: texts.join(SEPARATOR), tip: tips.join("\n"), count: list.length, videos });
  }
  return out;
}

/**
 * pjp-spaces: 確かめ用 (props の debug): terminals() と spaces() のうち、印に使う値を 1 つ 1 行で。
 * @param {any[]} ts terminals()
 * @param {any[]} sp spaces()
 * @returns {string[]}
 */
export function debugLines(ts, sp) {
  const all = Array.isArray(ts) ? ts : [];
  const lines = [`terminals: ${all.length} (live ${all.filter(isLive).length}) keys: ${Object.keys(all[0] ?? {}).join(", ")}`];
  for (const s of Array.isArray(sp) ? sp : []) {
    lines.push(`space ${s.id} machine=${s.machine ?? "-"} name=${s.name} tabs=${(s.tabs ?? []).map((tab) => tab.id).join(",")}`);
  }
  // 会話 (pjp.role が hub か child の端末と、pjp.role が child の端末の親) と、解説動画の印 (pjp.video.<id>) のある端末
  const parents = new Set(all.filter((x) => labelsOf(x)["pjp.role"] === "child" && x.parent).map((x) => x.parent));
  for (const x of all) {
    const l = labelsOf(x);
    if (!ROLES.has(l["pjp.role"]) && !parents.has(x.address) && !hasVideoLabel(x) && !l[MQ_LABEL]) continue;
    lines.push(JSON.stringify({ address: x.address, state: x.state, parent: x.parent ?? null, status: x.status ?? null, report: x.report ?? null, records: x.records ?? null, labels: l }));
    // 読んだ動画 (読めない値の label は上の labels にだけ出る)
    for (const v of videosOf(x)) lines.push(`video ${x.address} ${v.key}: ${v.state} ${v.started}${v.ended ? `〜${v.ended}` : ""}${v.from ? ` from ${v.from}` : ""} ${v.name}`);
  }
  return lines;
}
