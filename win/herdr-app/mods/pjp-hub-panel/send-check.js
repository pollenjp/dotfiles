// pjp-hub-panel の「送信」と段の answer の「送る」(main.js の頭のコメントの「答えの送り方」) で、hc send で送った後に、送った文がハブの端末の
// 入力欄に残っていないかを確かめ、残っていれば Enter だけを入れ直す決まり。herdr にも gpui にも触らず (hc を打つ口と待つ口は呼ぶ側が渡す)、
// herdr-app の外 (node) で確かめる (win/herdr-app/pjp-hub-panel.test.mjs)。
//
// hc send は文を貼ってから Enter を押す。Windows の Codex は、速く続けて届いた打鍵を貼り付けとみる判定が、続いて届く Enter を改行として飲み込み、
// 文が入力欄に残ることがある (長い文で毎回)。hc send の返りの started は、作業中の相手へ送ると文が残っても true になるので、見分けに使えない。
//
// - 見分け (composerHolds) は、pjp child send・report (dotfiles の nix/pkgs/pjp-tools/crates/pjp-hc-child/src/deliver.rs の composer) と同じ
//   決まり。決まりの正は見本 (nix/pkgs/pjp-tools/crates/pjp-hc-child/src/deliver/composer.json) で、2 つの実装の試験がどちらもそれに合わせる:
//   - 入力欄は、画面の最後のプロンプトの行から画面の終わりまで。プロンプトの行は、行の頭の空白と罫線を除いた頭が › (Codex)・❯ (Claude Code)・
//     > (agy ほか) で、その後ろが空白か行の終わりの行。受け取られた文は画面の上の履歴に出て、入力欄は空になる
//   - 残っているとみるのは、その範囲に送った文の末尾 (空白と罫線・ブロック要素を除いた最後の TAIL_CHARS 字。文の中に > で始まる引用などの
//     プロンプトの行の形の行があれば、最後のその行から下の字だけで作る) があるとき。長い文 (LONG_CHARS 字以上か 2 行以上) は、貼り付けの
//     置き字 ([Pasted Content N chars] (Codex)・[Pasted text #N +M lines] (Claude Code)) があるときも
//   - 空白は Rust の char::is_whitespace と同じ字 (Unicode の White_Space)、字数は code point で数える
// - 確かめ (confirmSent): SETTLE_MS 待ち、hc get で端末を見て (無い・終わった・確認の画面 (blocked) なら Enter を押さずに止める)、
//   hc read --lines 0 で画面だけを読み、残っていれば hc keys enter を押す。押すのは MAX_ENTERS 回までで、押すたびに AFTER_ENTER_MS 待って
//   見直す。文は送り直さない (入力欄に二重に入る)。Enter は入力欄の中身を送るだけで、空の入力欄では Codex・Claude Code・agy のどれも何もしない

export const TAIL_CHARS = 16;
export const LONG_CHARS = 200;
export const MAX_ENTERS = 2;
export const SETTLE_MS = 1000;
export const AFTER_ENTER_MS = 1000;

const PROMPTS = ["›", "❯", ">"];
// Rust の char::is_whitespace と同じ字 (Unicode の White_Space)
const WS = /[\t\n\v\f\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]/;
const isWs = (c) => WS.test(c);
// 罫線とブロック要素 (U+2500〜U+259F。入力欄の枠と区切りの線)
const isFrame = (c) => {
  const p = c.codePointAt(0);
  return p >= 0x2500 && p <= 0x259f;
};
const kept = (c) => !isWs(c) && !isFrame(c);
const linesOf = (s) => String(s).split("\n");
const charsOf = (s) => [...String(s)];

// プロンプトの行か (頭の空白と罫線を除いた頭が PROMPTS の字で、その後ろが空白か行の終わり)
function promptLine(line) {
  const cs = charsOf(line);
  let i = 0;
  while (i < cs.length && (isWs(cs[i]) || isFrame(cs[i]))) i++;
  if (i >= cs.length || !PROMPTS.includes(cs[i])) return false;
  return i + 1 >= cs.length || isWs(cs[i + 1]);
}

// 行の並びのうち、最後のプロンプトの行の位置 (無ければ -1)
function lastPrompt(lines) {
  for (let i = lines.length - 1; i >= 0; i--) if (promptLine(lines[i])) return i;
  return -1;
}

// 行の並びを、比べる字だけにしてつなぐ
const squeeze = (lines) => lines.map((l) => charsOf(l).filter(kept).join("")).join("");

// 前後の空白 (WS の字) を除く
function trimWs(s) {
  const cs = charsOf(s);
  let a = 0;
  let b = cs.length;
  while (a < b && isWs(cs[a])) a++;
  while (b > a && isWs(cs[b - 1])) b--;
  return cs.slice(a, b).join("");
}

// 貼り付けの置き字も見る長い文か
const isLong = (text) => charsOf(text).length >= LONG_CHARS || linesOf(trimWs(text)).length >= 2;

// 送った文の末尾 (比べる字だけで TAIL_CHARS 字まで)
function tailOf(text) {
  const lines = linesOf(text);
  const from = Math.max(0, lastPrompt(lines));
  const body = charsOf(squeeze(lines.slice(from)));
  return body.slice(Math.max(0, body.length - TAIL_CHARS)).join("");
}

// 画面 (hc read --lines 0 の文) の入力欄に、送った文 text が残っているか: "holds" (残っている)・"clear" (無い)・"missing" (入力欄が見つからない)
export function composerHolds(screen, text) {
  const lines = linesOf(screen);
  const start = lastPrompt(lines);
  if (start < 0) return "missing";
  const field = squeeze(lines.slice(start));
  const tail = tailOf(text);
  if ((tail !== "" && field.includes(tail)) || (isLong(text) && field.includes("[Pasted"))) return "holds";
  return "clear";
}

// 断った hc の結果 ({ code, stdout, stderr }) のわけ (hc は {error: {kind, message}} を stderr に出す)
function failure(r) {
  const text = String(r?.stderr ?? "").trim();
  try {
    const e = JSON.parse(text)?.error;
    if (e && typeof e === "object") return { kind: typeof e.kind === "string" ? e.kind : null, why: String(e.message ?? "").trim() || text };
  } catch {
    // JSON でない
  }
  return { kind: null, why: text || `終了コード ${r?.code}` };
}

const parse = (s) => {
  try {
    return JSON.parse(s);
  } catch {
    return undefined;
  }
};

// 1 回の見直し: 端末の状態と画面を読み、{ kind: "holds" | "taken" | "blocked" | "unknown", why }
async function look(term, text, hcRun, renew) {
  renew();
  const g = await hcRun(["get", term, "--json"]);
  if (g?.code !== 0) {
    const f = failure(g);
    return { kind: "unknown", why: g?.code === 3 || f.kind === "not_found" ? "端末が無くなった" : `hc get が落ちた: ${f.why}` };
  }
  const t = parse(g.stdout);
  if (typeof t?.state === "string" && t.state !== "live") return { kind: "unknown", why: "端末が終わった" };
  if ((typeof t?.status === "string" ? t.status : t?.status?.state) === "blocked") return { kind: "blocked", why: "" };
  renew();
  const r = await hcRun(["read", term, "--lines", "0", "--json"]);
  if (r?.code !== 0) return { kind: "unknown", why: `hc read が落ちた: ${failure(r).why}` };
  const screen = parse(r.stdout)?.text;
  if (typeof screen !== "string") return { kind: "unknown", why: "hc read の答えを読めない" };
  const k = composerHolds(screen, text);
  if (k === "missing") return { kind: "unknown", why: "画面に入力欄 (› ❯ > で始まる行) が見つからない" };
  return { kind: k === "holds" ? "holds" : "taken", why: "" };
}

// hc send で送った後の確かめ (頭のコメントの「確かめ」)。hcRun は hc の引数の配列を受けて { code, stdout, stderr } を返す口 (herdr の hc())、
// sleep は ms だけ待つ口 (cx.sleep)、renew は hc を打つ前に呼ぶ口 (送っている印を延ばす)。投げない (hcRun・sleep が投げたら、そのまま投げる)。
// 返すのは { after, enters, why }: after は "taken" (入力欄に残っていない)・"stuck" (MAX_ENTERS 回入れ直しても残っている)・"blocked" (確認の
// 画面で止まっている。Enter は押さない)・"unknown" (確かめられない。why にわけ)、enters は入れ直した Enter の数
export async function confirmSent({ term, text, hcRun, sleep, renew = () => {} }) {
  let enters = 0;
  for (;;) {
    await sleep(enters === 0 ? SETTLE_MS : AFTER_ENTER_MS);
    const l = await look(term, text, hcRun, renew);
    if (l.kind !== "holds") return { after: l.kind, enters, why: l.why };
    if (enters >= MAX_ENTERS) return { after: "stuck", enters, why: "" };
    renew();
    const k = await hcRun(["keys", "--json", term, "enter"]);
    if (k?.code !== 0) return { after: "unknown", enters, why: `Enter を押せない: ${failure(k).why}` };
    enters++;
  }
}

// hc send の返り (stdout の JSON) の started (true・false、読めなければ null)
export const startedOf = (stdout) => {
  const v = parse(stdout)?.started;
  return typeof v === "boolean" ? v : null;
};
