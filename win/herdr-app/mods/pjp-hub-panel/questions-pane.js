// pjp-hub-panel の「問いを開く」ボタンの決まり (main.js の頭のコメントの「問いを開くボタン」)。herdr にも gpui にも触らない計算だけを
// ここに分け、herdr-app の外 (node) で確かめる (win/herdr-app/pjp-hub-panel.test.mjs)。
//
// - 問いのペインがあるかは、ハブの端末 (props.terminal) のペインと同じ tab にある、この mod (名前が同じ。写しは数えない) のペインの数で
//   見る。panes() は mod のペインの props も role も返さないので、まとめのペイン 1 つに加えて 2 つ目があれば、問いのペインがあるとみる
//   (まとめのペインがハブの端末と同じ tab にある並び ([まとめ | 端末]・[まとめ | 端末 | 問い]) を当てにする)
// - ボタンを出すのは、panel.json の questions が 1 つ以上あり、問いのペインが無いときだけ。自動では開かない

// 問いの件数 (questions が配列でなければ 0)
export function questionCount(data) {
  return Array.isArray(data?.questions) ? data.questions.length : 0;
}

// まとめのペインの頭に出すもの。
//   paneList: panes() の結果。terminal: props.terminal。name: この mod の名前。count: 問いの件数
// 返り: { kind: "none" } (出さない) | { kind: "button", count, terminalPane, tab } (押せるボタン) | { kind: "blocked", count, why } (わけだけ)
export function openButtonPlan(paneList, terminal, name, count) {
  if (!(count > 0)) return { kind: "none" };
  const list = Array.isArray(paneList) ? paneList.filter((p) => p && typeof p === "object") : [];
  if (typeof terminal !== "string" || terminal === "") return { kind: "blocked", count, why: "props.terminal が無い" };
  const term = list.find((p) => p.terminal === terminal);
  if (!term || typeof term.pane !== "string" || term.pane === "") {
    return { kind: "blocked", count, why: `ハブの端末 ${terminal} のペインが見つからない` };
  }
  if (ownPanesIn(list, term.tab, name).length >= 2) return { kind: "none" };
  return { kind: "button", count, terminalPane: term.pane, tab: term.tab };
}

// tab の中の、この mod のペイン (端末を持たず、mod の名前が name と同じもの) の ID
export function ownPanesIn(paneList, tab, name) {
  const list = Array.isArray(paneList) ? paneList : [];
  return list.filter((p) => p && p.tab === tab && p.terminal == null && p.mod === name && typeof p.pane === "string").map((p) => p.pane);
}

// 割った後に増えた、この mod のペイン (tab の中で、割る前の ID に無いもの)。ちょうど 1 つのときだけ、その ID (ほかは null)
export function newPaneAfter(beforeIds, paneList, tab, name) {
  const seen = new Set(beforeIds ?? []);
  const fresh = ownPanesIn(paneList, tab, name).filter((id) => !seen.has(id));
  return fresh.length === 1 ? fresh[0] : null;
}

// pane.split に渡す引数 (ハブの「端末を割って開く」と同じ並び: 端末の右に、role questions で開く)
export function splitArgs(terminalPane, name, file, terminal) {
  return { direction: "right", pane: terminalPane, mod: name, props: { file, terminal, role: "questions" } };
}

// 割った後に、キーボードを前のペインへ戻すか。割る前のキーボードの先 (prev) があり、割った後のキーボードの先が新しいペインのときだけ
export function shouldRefocus(prev, now, created) {
  return typeof prev === "string" && prev !== "" && typeof created === "string" && now === created && prev !== created;
}
