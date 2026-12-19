// pjp-hub-panel の「インラインコードの回避」(main.js の頭のコメントの「インラインコードの回避」)。markdown の文を TextView に渡す前に、
// herdr-app を落とすインラインコードを書き換える。herdr にも gpui にも触らない計算だけをここに分け、herdr-app の外 (node) で確かめる
// (win/herdr-app/pjp-hub-panel.test.mjs)。
//
// 落ちるわけ (herdr-app 0.1.20 が積む gpui-base 0.12.0 の text/inline_flow.rs): TextView は段落の字を 1 つの流れにし、インラインコード
// (等幅の字体の囲み) を、折り返しで割らない 1 つの塊 (element) にして折り返しの位置を決める。行の末には、次の行の頭の約物 (HANG_MARKS の
// 2 字まで) と、その後ろの空白 (U+0020) をぶら下げる (hanging_len)。行がインラインコードの頭で折り返り、塊の中身が約物と空白で始まる
// (`! gh auth refresh` など) か空白で始まると、ぶら下げが塊の途中で止まり、次の行の頭が塊の中になる。次の行の折り返しの位置は塊の頭から
// 数えるので、ぶら下げた字数だけ後ろへずれ、ずれた位置が日本語などの 2 バイト以上の字の途中に当たると、字を切ろうとして panic する
// (herdr-app は窓ごと落ちる)。太字・斜体・リンク・\ の escape は塊にならず (塊になるのはインラインコードだけ)、ぶら下げで位置がずれない。
// gpui-base 0.13.0 で直った (gpui-kit の PR 4307・4309。ぶら下げを塊の手前で止める)。
//
// 書き換え: 中身がぶら下げで塊の途中まで進む形のインラインコードだけを、頭の約物だけの囲み・空白 (囲みの外)・残りの囲みに分ける
// (`! gh auth refresh` → `!` `gh auth refresh`)。分けた後は、どの塊の頭でぶら下げても塊の終わりか外で止まる。中身が空白で始まるものは、
// 空白を囲みの外の前に出す (行の中身の頭なら出さない。箇条書きの記号の後ろの空白が増えると、項目の中身の字下げがずれて入れ子が変わる)。
// 字と並びは変えない (選んで写した字は同じ)。囲みの中の改行 (段落の中の改行。字は空白) は、外に出す空白の中なら空白 1 つにし (外の改行の前の
// 空白 2 つは改行になるため)、残りの囲みの中ならそのまま残す。
// - 変えないもの: ``` と ~~~ の囲みのコード (ブロック。字下げしたコードのブロックは見分けない)、\ で escape した ` 、閉じない ` 、約物の後ろが
//   空白でないもの (`.bashrc`・`!x`)、約物と空白だけのもの (`! `)、U+0020 でない空白 (tab・U+00A0 など) で始まるもの (ぶら下げない)
// - インラインコードの見分けは CommonMark の決まり (同じ長さの ` の並びで閉じる。段落をまたがない)。段落の区切りは、空の行・囲みのコード・
//   箇条書きの記号・> ・# ・| で始まる行と、見出し・横線の行の後ろとみる (近い形で見る。HTML や自動リンクの中の ` も数える)

// 行の末にぶら下げる約物 (gpui-base 0.12.0 の hanging_len の字。2 字まで)
export const HANG_MARKS = new Set([".", ",", ";", ":", "!", "?", ")", "]", "}", "\u201D", "\u2019"]);
// ぶら下げで数える空白。描く字では U+0020 だけだが、囲みの中の改行も空白 1 つになって描かれる
const HANG_SPACE = new Set([" ", "\n", "\r"]);
// Rust の char::is_whitespace (Unicode の White_Space)。ぶら下げは、約物の後ろがこれのときだけ続く
const WS = /^[\t\n\v\f\r \u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]$/;
const isWs = (ch) => ch !== undefined && WS.test(ch);
// \ で escape できる字 (ASCII の約物)
const PUNCT = /^[!-/:-@[-`{-~]$/;

// インラインコードの中身 c (囲みの ` と、両端の空白 1 つずつを除いたもの) を、ぶら下げが塊の途中で止まるなら分ける。
// 返すのは { marks: 頭の約物, ws: 約物の後ろの空白 (U+0020 でない空白も), rest: 残り }。分けなくてよいなら null
export function hangSplit(c) {
  const s = typeof c === "string" ? c : "";
  let m = 0;
  while (m < 2 && m < s.length && HANG_MARKS.has(s[m])) m++;
  // 約物の後ろが字の終わり (ぶら下げは塊の外まで続く) か、空白でない (ぶら下げない)
  if (m >= s.length || !isWs(s[m])) return null;
  let h = m;
  while (h < s.length && HANG_SPACE.has(s[h])) h++;
  // ぶら下げが無い (U+0020 でない空白で始まる) か、塊の終わりまで届く
  if (h === 0 || h >= s.length) return null;
  let w = m;
  while (w < s.length && isWs(s[w])) w++;
  return { marks: s.slice(0, m), ws: s.slice(m, w), rest: s.slice(w) };
}

// 文 s のインラインコード (CommonMark の code span) を前から拾う。返すのは { start, contentStart, contentEnd, end } (s の中の位置。
// start..contentStart が開く ` の並び、contentEnd..end が閉じる ` の並び)。\ で escape した ` は字のまま (囲みの外だけ。囲みの中の \ は字)
export function codeSpans(s) {
  const out = [];
  const n = s.length;
  let i = 0;
  while (i < n) {
    const ch = s[i];
    if (ch === "\\") {
      i += PUNCT.test(s[i + 1] ?? "") ? 2 : 1;
      continue;
    }
    if (ch !== "`") {
      i++;
      continue;
    }
    let j = i;
    while (j < n && s[j] === "`") j++;
    const len = j - i;
    let k = j;
    let close = -1;
    while (k < n) {
      if (s[k] !== "`") {
        k++;
        continue;
      }
      let e = k;
      while (e < n && s[e] === "`") e++;
      if (e - k === len) {
        close = k;
        break;
      }
      k = e;
    }
    // 同じ長さの並びで閉じなければ、開く並びは字のまま
    if (close < 0) {
      i = j;
      continue;
    }
    out.push({ start: i, contentStart: j, contentEnd: close, end: close + len });
    i = close + len;
  }
  return out;
}

// 囲みのコード (``` と ~~~) の開き・閉じ
const FENCE_OPEN = /^[ \t]*(`{3,}|~{3,})(.*)$/;
const FENCE_CLOSE = /^[ \t]*(`+|~+)[ \t]*$/;
// 段落を始める行 (箇条書きの記号・> ・見出しの #・表の |)
const BLOCK_START = /^[ \t]*(?:[-+*](?:[ \t]|$)|\d{1,9}[.)](?:[ \t]|$)|>|#{1,6}(?:[ \t]|$)|\|)/;
// 後ろの行を続けない行 (見出しと、横線・見出しの下線)
const ATX = /^[ \t]*#{1,6}(?:[ \t]|$)/;
const RULE = /^[ \t]*([-*_=])(?:[ \t]*\1)*[ \t]*$/;

// 囲みのコードの外の、段落とみる行の組の範囲 [start, end) を前から並べる (end は最後の行の改行の手前)
function proseBlocks(text) {
  const out = [];
  let fence = null;
  let bs = -1;
  let be = -1;
  let alone = false;
  let pos = 0;
  for (;;) {
    let eol = text.indexOf("\n", pos);
    if (eol < 0) eol = text.length;
    const lineEnd = eol > pos && text[eol - 1] === "\r" ? eol - 1 : eol;
    const line = text.slice(pos, lineEnd);
    const flush = () => {
      if (bs >= 0) out.push([bs, be]);
      bs = -1;
    };
    if (fence) {
      const m = FENCE_CLOSE.exec(line);
      if (m && m[1][0] === fence.ch && m[1].length >= fence.len) fence = null;
    } else {
      const f = FENCE_OPEN.exec(line);
      // ``` の後ろ (info string) に ` があれば囲みのコードでない (インラインコードの ` の並び)
      if (f && !(f[1][0] === "`" && f[2].includes("`"))) {
        flush();
        fence = { ch: f[1][0], len: f[1].length };
      } else if (/^[ \t]*$/.test(line)) {
        flush();
      } else {
        if (bs >= 0 && (alone || BLOCK_START.test(line) || RULE.test(line))) flush();
        if (bs < 0) bs = pos;
        be = lineEnd;
        alone = ATX.test(line) || RULE.test(line);
      }
    }
    if (eol >= text.length) break;
    pos = eol + 1;
  }
  if (bs >= 0) out.push([bs, be]);
  return out;
}

// x を中身にするインラインコード: 中の ` の並びより 1 つ長い ` で囲み、x が ` で始まるか終わるなら両端に空白を 1 つずつ足す (CommonMark が
// 両端の空白を 1 つずつ除くので、中身は x のまま)
function codeSpanOf(x) {
  let longest = 0;
  let run = 0;
  for (const ch of x) {
    run = ch === "`" ? run + 1 : 0;
    if (run > longest) longest = run;
  }
  const fence = "`".repeat(longest + 1);
  const pad = x.startsWith("`") || x.endsWith("`") ? " " : "";
  return `${fence}${pad}${x}${pad}${fence}`;
}

// at が行の中身の頭か (前に空白・箇条書きの記号・> しか無い)
function atContentStart(text, at) {
  const lineStart = text.lastIndexOf("\n", at - 1) + 1;
  return /^[ \t]*(?:(?:>[ \t]*)|(?:(?:[-+*]|\d{1,9}[.)])[ \t]+))*$/.test(text.slice(lineStart, at));
}

// text の中のインラインコード 1 つ (text の中の位置) を書き換えた字。書き換えなくてよいなら null
function rewriteSpan(text, sp) {
  const raw = text.slice(sp.contentStart, sp.contentEnd);
  // CommonMark: 改行は空白とみて、両端が空白で、空白だけでないなら、両端の空白を 1 つずつ除く (描く字に無い)
  let a = 0;
  let z = raw.length;
  if (raw.length > 0 && HANG_SPACE.has(raw[0]) && HANG_SPACE.has(raw[raw.length - 1]) && /[^ \r\n]/.test(raw)) {
    a = raw.startsWith("\r\n") ? 2 : 1;
    z -= raw.endsWith("\r\n") ? 2 : 1;
  }
  let c = raw.slice(a, z);
  const parts = [];
  let changed = false;
  for (let cut = hangSplit(c); cut; cut = hangSplit(c)) {
    if (cut.marks !== "") parts.push(codeSpanOf(cut.marks));
    // 頭の空白は、行の中身の頭なら出さない (箇条書きの記号の後ろの空白が増えると、中身の字下げがずれる)
    if (changed || cut.marks !== "" || !atContentStart(text, sp.start)) parts.push(cut.ws.replace(/[ \t]*(?:\r\n|\n|\r)[ \t]*/g, " "));
    changed = true;
    c = cut.rest;
  }
  if (!changed) return null;
  if (c !== "") parts.push(codeSpanOf(c));
  return parts.join("");
}

// markdown の文 md の、herdr-app を落とす形のインラインコードを書き換えた文 (ほかは変えない)。字でない値は字にする (null と undefined は空)
export function guardInlineCode(md) {
  const text = md == null ? "" : typeof md === "string" ? md : String(md);
  if (!text.includes("`")) return text;
  let out = "";
  let at = 0;
  for (const [bs, be] of proseBlocks(text)) {
    const block = text.slice(bs, be);
    if (!block.includes("`")) continue;
    for (const sp of codeSpans(block)) {
      const abs = { start: bs + sp.start, contentStart: bs + sp.contentStart, contentEnd: bs + sp.contentEnd, end: bs + sp.end };
      const repl = rewriteSpan(text, abs);
      if (repl === null) continue;
      out += text.slice(at, abs.start) + repl;
      at = abs.end;
    }
  }
  return at === 0 ? text : out + text.slice(at);
}
