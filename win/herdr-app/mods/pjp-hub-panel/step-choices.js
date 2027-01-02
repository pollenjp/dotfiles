// pjp-hub-panel の「段の answer」と「段の選択肢」(main.js の頭のコメント) の、段の値を読む決まり。herdr にも gpui にも触らない計算だけを
// ここに分け、herdr-app の外 (node) で確かめる (win/herdr-app/pjp-hub-panel.test.mjs)。
//
// - answer: 空白だけでなく、改行と制御文字を含まない 1 行の字ならその字のまま、ほかは null (押せない段)
// - choices: 配列の要素のうち、label と answer がどちらも上の answer と同じ形の 1 行の字 (label は前後の空白を除いた字が空でない) のものを、
//   並びのまま { label, answer } にする (label は前後の空白を除き、formatChoiceLabel で補完する。answer は字のまま)。同じ answer の 2 つ目からは捨てる。残りが 1 つも
//   無い・配列でないなら null (選択肢の無い段)
// - formatChoiceLabel: label (前後の空白を除く) が素の "apply-single" で、answer が "/pjp-dotfiles-apply-single <target>" (対象マシン 1 引数。- で始まらない) の形なら
//   "apply-single (<target>)" に補完する。既に対象が付いている label や引数なしコマンド・他コマンドは変えない
// - 押した印の鍵の answer の所: 選択肢のある段は、選んだ answer でなく選択肢の answer の並び (choiceSig)。頭の \u0001 で、answer の段の鍵
//   (answer に制御文字は入らない) と重ならない。選択肢が替わると鍵が替わり、前の印は外れる

// 改行・制御文字 (C0・DEL・NEL) と、行と段落の区切り (U+2028・U+2029)
const CTRL = new RegExp(`[\x00-\x1f\x7f\x85${String.fromCharCode(0x2028, 0x2029)}]`);
const SIG = "\u0001";
// 対象マシン 1 引数を持つ /pjp-dotfiles-apply-single コマンド (- で始まるオプションは対象とみなさない)
const APPLY_SINGLE_CMD = /^\s*\/pjp-dotfiles-apply-single\s+([^\s-]\S*)\s*$/;

const objOr = (v) => (v !== null && typeof v === "object" && !Array.isArray(v) ? v : {});

// 段の answer (押せる 1 行の字か null)
export const answerOf = (v) => (typeof v === "string" && v.trim() !== "" && !CTRL.test(v) ? v : null);

// 選択肢のボタン表示ラベル。素の "apply-single" かつ answer に対象マシン引数があるときだけ "apply-single (<target>)" に補完する
export function formatChoiceLabel(label, answer) {
  const trimmed = typeof label === "string" ? label.trim() : "";
  if (trimmed !== "apply-single" || typeof answer !== "string") return trimmed;
  const m = APPLY_SINGLE_CMD.exec(answer);
  return m ? `apply-single (${m[1]})` : trimmed;
}

// 段の choices ([{ label, answer }] か null)
export function choicesOf(v) {
  if (!Array.isArray(v)) return null;
  const out = [];
  for (const c of v) {
    const o = objOr(c);
    const answer = answerOf(o.answer);
    const label = answerOf(o.label);
    if (answer == null || label == null || out.some((x) => x.answer === answer)) continue;
    out.push({ label: formatChoiceLabel(label, answer), answer });
  }
  return out.length === 0 ? null : out;
}

// 押した印の鍵に入れる、選択肢の並びの字 (answer の並び)。answers は字の配列
export const choiceSig = (answers) => `${SIG}${answers.join(SIG)}`;

// 押した印のファイルの choices (answer の字の配列) を読む。1 つ以上の押せる字で、同じ字が無いときだけ配列、ほかは null
export function markChoices(v) {
  if (!Array.isArray(v) || v.length === 0) return null;
  if (!v.every((a) => answerOf(a) != null)) return null;
  return new Set(v).size === v.length ? [...v] : null;
}

// 押した印のファイルの、選択肢の段の印 (choices のある印) の中身を読む。choices は選択肢の answer の並び (markChoices)、answer は送った answer
// (choices のどれか) か、選んで送る前の空の字。sent は true で answer が空でないときだけ true、choice は送った選択肢の label (sent のときだけ)。
// 形の違う印は null (印の無いものとみる)
export function readChoiceMark(e) {
  const o = objOr(e);
  const choices = markChoices(o.choices);
  if (!choices) return null;
  const answer = o.answer;
  if (answer !== "" && !(answerOf(answer) != null && choices.includes(answer))) return null;
  const sent = o.sent === true && answer !== "";
  return { answer: sent ? answer : "", choices, choice: sent && typeof o.choice === "string" ? o.choice : "", sent };
}
