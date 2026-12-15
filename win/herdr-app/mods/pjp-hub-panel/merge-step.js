// pjp-hub-panel の「merge の段」の answer を作る決まり (main.js の頭のコメントの「merge の段」)。herdr にも gpui にも触らない計算だけを
// ここに分け、herdr-app の外 (node) で確かめる (win/herdr-app/pjp-hub-panel.test.mjs)。
//
// - 進み具合の木 (type "work") の行の段のうち、label が merge (前後の空白を除き、大文字小文字を問わない) で state が "active" (段の札と同じく
//   字のまま比べる) の段は、merge を待つ段。ハブが answer を書いていなければ、その行の下にある open の PR の id から answer を作る
// - 作る answer は「<PR の id>・<PR の id> -> merge して」(PR の id は行の id の前後の空白を除いたもの。木の順 (行そのもの、次に children を
//   深さ優先で上から) に並べ、同じ id は 1 つにする)。PR が 1 本も無ければ作らない (null。段は押せないまま)
// - 数える PR の行: kind が pr (大文字小文字を問わない) で、state が open (前後の空白を除き、大文字小文字を問わない) のもの。draft は数えない
//   (draft のままでは merge できない。ready にしてから merge を頼む)。id が無い・空白だけ・answer に入れられない字 (改行・制御文字と、ハブが
//   PowerShell の字に写すときに困る引用符・` ・$) を含む行も数えない
// - 行そのものが PR の行でも数える (ハブがふつう段を付けるのは子のチケットの行で、PR はその children)
//
// この決まりを変えたら、ハブが押した印を拾う手 (dotfiles の nix/files/claude/skills/pjp-hc-hub/references/panel.md の「段を押した印
// (panel.steps.json)」の PowerShell) も同じに変える (下の印の塊)。

// dotfiles-ref.LINT.IfChange(merge-answer)
export const MERGE_LABEL = "merge";
export const MERGE_VERB = "merge して";
const ID_SEP = "・";
// answer に入れない字: 改行・制御文字 (main.js の answerOf と同じ) と、ハブが PowerShell の字に写すときに困る引用符・` ・$ (panel.md の
// 「段の answer (押して送る)」の answer の決まり)
const BAD = /[\u0000-\u001f\u007f\u0085\u2028\u2029'"\u2018-\u201e`$]/;

const objOr = (v) => (v !== null && typeof v === "object" && !Array.isArray(v) ? v : {});
const listOf = (v) => (Array.isArray(v) ? v : []);
const strOf = (v) => (v == null ? "" : String(v));

// merge を待つ段か (label が merge・state が "active")。answer の有る無しは見ない
export function isMergeWait(step) {
  const s = objOr(step);
  return strOf(s.label).trim().toLowerCase() === MERGE_LABEL && s.state === "active";
}

// 行そのものと、その下 (深さを問わず) の open の PR の id (木の順・重なりなし)
export function openPrIds(row) {
  const ids = [];
  const walk = (v) => {
    const r = objOr(v);
    const kind = strOf(r.kind).trim().toLowerCase();
    const state = strOf(r.state).trim().toLowerCase();
    const id = strOf(r.id).trim();
    if (kind === "pr" && state === "open" && id !== "" && !BAD.test(id) && !ids.includes(id)) ids.push(id);
    listOf(r.children).forEach(walk);
  };
  walk(row);
  return ids;
}

// merge を待つ段に、mod が作る answer (作らないなら null)。ハブが書いた answer の有る無しは呼ぶ側で見る (書いた answer が先)
export function mergeAnswer(row, step) {
  if (!isMergeWait(step)) return null;
  const ids = openPrIds(row);
  return ids.length === 0 ? null : `${ids.join(ID_SEP)} -> ${MERGE_VERB}`;
}
// dotfiles-ref.LINT.ThenChange(nix/files/claude/skills/pjp-hc-hub/references/panel.md:merge-answer, win/README.md:merge-answer)
