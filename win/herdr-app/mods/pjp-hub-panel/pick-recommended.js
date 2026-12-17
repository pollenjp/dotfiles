// pjp-hub-panel の問いの「全部推奨」ボタン (main.js の頭のコメントの「全部推奨」) の決まり。herdr にも gpui にも触らない計算だけを
// ここに分け、herdr-app の外 (node) で確かめる (win/herdr-app/pjp-hub-panel.test.mjs)。
//
// - 選びは、問いの id → 選択肢の位置 (options の何番目) の表 (main.js の picked)。問いのカードと答えの文と同じく、問いの id で引く
// - 推奨かの決まり (isRecommended) と問いの札の字 (questionTag) は、ここが正。変えると、「推奨」の札の付く選択肢と「全部推奨」が選ぶ
//   選択肢、問いのカードの札 (Q1…) とわけの行の札が一緒に変わる (札と選びをずらさないための 1 つの置き場)

// 選択肢が推奨か: recommended が真 (true でない真の値も、前から「推奨」の札を出していたので推奨とみる)。オブジェクトでない選択肢は推奨でない
export function isRecommended(option) {
  return !!option?.recommended;
}

// 問いのカードの札 (問いの順の 0 からの位置 qi → "Q1"…)
export function questionTag(qi) {
  return `Q${qi + 1}`;
}

// 問いの推奨の選択肢の位置 (2 つ以上あれば先頭)。options が配列でない・推奨が無ければ -1
export function recommendedIndex(question) {
  return Array.isArray(question?.options) ? question.options.findIndex(isRecommended) : -1;
}

// 推奨の選択肢を持つ問いの数 (questions が配列でなければ 0)
export function recommendedCount(questions) {
  return Array.isArray(questions) ? questions.filter((q) => recommendedIndex(q) >= 0).length : 0;
}

// 「全部推奨」を押したときの選び。推奨の選択肢を持つ問いはその選択肢 (2 つ以上あれば先頭) を選び (推奨でない選択肢を選んであっても替える)、
// 推奨の無い問いの選びは変えない (選んであれば、そのまま)。picked は書き替えずに写す。
// 返り: { picked: 新しい選び, chosen: 推奨を選んだ問いの数, rest: 推奨の無い問いの位置 (問いの順), note: わけの行に出す字 }
export function pickRecommended(questions, picked) {
  const next = { ...(picked ?? {}) };
  let chosen = 0;
  const rest = [];
  (Array.isArray(questions) ? questions : []).forEach((q, qi) => {
    const oi = recommendedIndex(q);
    if (oi < 0) {
      rest.push(qi);
      return;
    }
    next[q.id] = oi;
    chosen += 1;
  });
  return { picked: next, chosen, rest, note: pickNote(chosen, rest) };
}

// 押した後のわけの字: 選んだ数と、推奨の無い問いがあれば、その数と札
function pickNote(chosen, rest) {
  if (chosen === 0) return "推奨の選択肢が無い";
  const head = `推奨を ${chosen} 件選んだ`;
  return rest.length > 0 ? `${head}。推奨の無い問い ${rest.length} 件 (${rest.map(questionTag).join("・")}) はそのまま` : head;
}
