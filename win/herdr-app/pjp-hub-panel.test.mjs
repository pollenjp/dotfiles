// pjp-hub-panel (herdr-app の mod。隣の mods/pjp-hub-panel/) の「問いを開くボタン」(main.js の頭のコメントの「問いを開くボタン」) の
// 決まりと、押したときに打つ command、図の marks が herdr-app に渡す値 (loop()・spin() の period・色・字。頭のコメントの「marks の period」)、
// 字を選んで写す決まり (題を字のまま TextView に渡す形・写す字と知らせ・ドラッグで開け閉めしない。頭のコメントの「字を選んで写す」)、
// 木の段の merge の answer と選択肢 (merge-step.js・step-choices.js と、札・箱・送り方。頭のコメントの「merge の段」「段の選択肢」)、
// 送った後に送った文が入力欄に残っていないかの確かめ (send-check.js と sendToTerminal。頭のコメントの「答えの送り方」の「送った後の確かめ」)、
// 外部タスク管理アイテム (work-task.js と workTree。頭のコメントの「外部タスク」)、
// 木の行の箱 (箱の入れ子と余白・行の高さと題の貼り付けの位置・貼り付けた写しの帯・最後の子の線・箱の地と hover の色。頭のコメントの「チケット・進み具合・PR の木」の「箱」)、
// 問いの「全部推奨」(pick-recommended.js と、答えの欄のボタン・押したときの選び。頭のコメントの「全部推奨」)、
// 会話メモ節 (memo-item.js と memoBody/memoItem/openLocalPath。頭のコメントの「メモ」)、
// herdr-app を落とす形のインラインコードの書き換え (inline-code.js と、markdown の文・図の説明に通すこと。頭のコメントの「インラインコードの回避」) を、
// herdr-app の外 (node) で確かめる。入力欄の見分けは、pjp child send・report (nix/pkgs/pjp-tools/crates/pjp-hc-child/src/deliver.rs) の試験と
// 同じ見本 (deliver/composer.json) を読む。
//
//   node --test win/herdr-app/pjp-hub-panel.test.mjs
//
// 欄の検査 (panel-check.js・panel-schema.js。頭のコメントの「欄の検査」) は、写しが Rust の crate pjp-panel-schema の決まり (panel.schema.json) と同じか・
// 同じ見本 (tests/cases.json) で同じ行を出すか・頭のコメントの欄の名前が決まりと合うかも確かめる。
// CI の workflow pjp-spaces が流す。計算は questions-pane.js・merge-step.js・step-choices.js・send-check.js・work-task.js・memo-item.js・pick-recommended.js・inline-code.js・panel-check.js をそのまま読む。押したときの動き (openQuestions・openBar) と図の marks (mark()・
// figure()) は、pjp-spaces.test.mjs と同じく一時ディレクトリの node_modules に gpui-kit・gpui-base・herdr の偽物を置き、main.js を写した
// main.mjs を読んで確かめる。偽の要素は呼ばれた builder を控えるだけで、見た目と、mod から pane.split で mod のペインを開けるか・キーボードの
// 先・点滅や動く点の見え方は herdr-app で確かめる。

import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, copyFileSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { inspect } from "node:util";

const here = dirname(fileURLToPath(import.meta.url));
const modDir = join(here, "mods", "pjp-hub-panel");
const qp = await import(pathToFileURL(join(modDir, "questions-pane.js")).href);

const NAME = "pjp-hub-panel";

// panes() の 1 件
const term = (pane, terminal, tab = "s1-tab1", focused = false) => ({ pane, terminal, tab, title: "pwsh", name: null, focused, zoomed: false });
const modPane = (pane, tab = "s1-tab1", mod = NAME, focused = false) => ({ pane, terminal: null, mod, tab, title: mod, name: null, focused, zoomed: false });

// ---- questions-pane.js -------------------------------------------------------------------------------------------

test("questionCount: 配列でなければ 0", () => {
  assert.equal(qp.questionCount(null), 0);
  assert.equal(qp.questionCount({}), 0);
  assert.equal(qp.questionCount({ questions: "x" }), 0);
  assert.equal(qp.questionCount({ questions: [{}, {}] }), 2);
});

test("openButtonPlan: 問いが無ければ出さない", () => {
  assert.deepEqual(qp.openButtonPlan([term("p1", "t1"), modPane("p2")], "t1", NAME, 0), { kind: "none" });
});

test("openButtonPlan: 問いがあり、端末の tab にまとめだけなら、端末のペインを割るボタン", () => {
  const plan = qp.openButtonPlan([modPane("p2"), term("p1", "t1")], "t1", NAME, 2);
  assert.deepEqual(plan, { kind: "button", count: 2, terminalPane: "p1", tab: "s1-tab1" });
});

test("openButtonPlan: 端末の tab にこの mod のペインが 2 つ (まとめと問い) あれば出さない", () => {
  const list = [modPane("p2"), term("p1", "t1"), modPane("p3")];
  assert.deepEqual(qp.openButtonPlan(list, "t1", NAME, 1), { kind: "none" });
});

test("openButtonPlan: 別の tab・写しの mod・端末のペインは数えない", () => {
  const list = [modPane("p2"), term("p1", "t1"), modPane("p9", "s2-tab1"), modPane("p8", "s1-tab1", `${NAME}-try`), term("p7", "t2")];
  assert.equal(qp.openButtonPlan(list, "t1", NAME, 1).kind, "button");
});

test("openButtonPlan: ハブの端末のペインが無い・props.terminal が無いと、わけだけ", () => {
  assert.deepEqual(qp.openButtonPlan([modPane("p2")], "t1", NAME, 1), { kind: "blocked", count: 1, why: "ハブの端末 t1 のペインが見つからない" });
  assert.deepEqual(qp.openButtonPlan([modPane("p2")], undefined, NAME, 1), { kind: "blocked", count: 1, why: "props.terminal が無い" });
  assert.equal(qp.openButtonPlan(null, "t1", NAME, 1).kind, "blocked");
  assert.equal(qp.openButtonPlan([null, 3, modPane("p2")], "t1", NAME, 1).kind, "blocked");
});

test("newPaneAfter: 増えたこの mod のペインがちょうど 1 つのときだけ", () => {
  const before = ["p2"];
  assert.equal(qp.newPaneAfter(before, [modPane("p2"), term("p1", "t1"), modPane("p3")], "s1-tab1", NAME), "p3");
  assert.equal(qp.newPaneAfter(before, [modPane("p2"), term("p1", "t1")], "s1-tab1", NAME), null);
  assert.equal(qp.newPaneAfter(before, [modPane("p2"), modPane("p3"), modPane("p4")], "s1-tab1", NAME), null);
  assert.equal(qp.newPaneAfter(before, [modPane("p2"), modPane("p3", "s2-tab1")], "s1-tab1", NAME), null);
});

test("splitArgs: ハブの「端末を割って開く」と同じ形", () => {
  assert.deepEqual(qp.splitArgs("p1", NAME, "C:\\x\\panel.json", "t1"), {
    direction: "right",
    pane: "p1",
    mod: NAME,
    props: { file: "C:\\x\\panel.json", terminal: "t1", role: "questions" },
  });
});

test("shouldRefocus: 割った後にキーボードが新しいペインへ動いたときだけ戻す", () => {
  assert.equal(qp.shouldRefocus("p2", "p3", "p3"), true);
  assert.equal(qp.shouldRefocus("p2", "p2", "p3"), false);
  assert.equal(qp.shouldRefocus(null, "p3", "p3"), false);
  assert.equal(qp.shouldRefocus("p3", "p3", "p3"), false);
  assert.equal(qp.shouldRefocus("p2", "p3", null), false);
});

// ---- main.js (偽の herdr で) ----------------------------------------------------------------------------------------

// 偽の要素は、herdr-app の要素の検めのうち mod の図が当たりうるものを、herdr-app と同じく投げる (herdr-app の
// crates/herdr-shell/src/engine/quickjs/mod.rs の PRELUDE の loop・spin・finiteDuration・childId): loop()・spin() は period が数でない・有限でない・
// 100 ms より短い・86400000 ms より長いと、child()・children() は要素・字・数・真偽でないと投げる。投げると、herdr-app では panel の描き直し全体が落ちる
const FAKE_UI = `
const duration = (value, name) => {
  if (typeof value !== "number" || !Number.isFinite(value) || value < 0) throw new TypeError(name + " must be a finite non-negative number");
  if (value > 86400000) throw new RangeError(name + " must not exceed 86400000 milliseconds");
  return value;
};
const isChild = (c) => c?.__node !== undefined || ["string", "number", "boolean"].includes(typeof c);
const checks = {
  loop(property, policy) {
    const p = policy ?? {};
    if (typeof p.from !== "number" || typeof p.to !== "number") throw new TypeError("loop(property, policy) needs numbers for from and to");
    if (duration(p.period ?? 1000, "loop period") < 100) throw new RangeError("loop period must be at least 100 milliseconds");
  },
  spin(ms) {
    if (duration(ms ?? 1000, "spin period") < 100) throw new RangeError("spin period must be at least 100 milliseconds");
  },
  child(c) {
    if (!isChild(c)) throw new TypeError("child(value) expects an element, a string, or an entity from cx.new(Class, props)");
  },
  children(list) {
    for (const c of list) checks.child(c);
  },
};
export function el(kind, arg) {
  const node = { kind, arg, calls: [], kids: [] };
  const proxy = new Proxy(node, {
    get(target, prop) {
      if (prop === "__node") return target;
      if (typeof prop === "symbol" || prop === "then") return undefined;
      return (...args) => {
        if (Object.hasOwn(checks, prop)) checks[prop](...args);
        target.calls.push([prop, ...args]);
        if (prop === "when") return args[0] ? args[1](proxy) : proxy;
        if (prop === "child") target.kids.push(args[0]);
        else if (prop === "children") target.kids.push(...(args[0] ?? []));
        return proxy;
      };
    },
  });
  return proxy;
}
`;

const FAKE_HERDR = `
const S = () => globalThis.__herdr;
export const panes = () => S().panes();
export const focused = () => S().focused();
export const run = (name, args) => { S().ran.push([name, args]); S().onRun?.(name, args); return null; };
export const props = () => S().props;
// 試験が世界に hc・exec・readTextFile・writeTextFile を置けば、その答え (打った引数を控える)
export const hc = async (args) => (S()?.hc ? S().hc(args) : { code: 1, stdout: "", stderr: "" });
export const exec = async (cmd, args, opts) => (S()?.exec ? S().exec(cmd, args, opts) : { code: 0, stdout: "", stderr: "" });
// 試験が世界に theme を置けば、その色 (無ければ空。colors() は既定の色を使う)
export const theme = () => S()?.theme ?? {};
export const readTextFile = async (p) => (S()?.readTextFile ? S().readTextFile(p) : null);
export const writeTextFile = async (p, text, expected) => (S()?.writeTextFile ? S().writeTextFile(p, text, expected) : null);
export const watchFolder = () => Object.assign(new Promise(() => {}), { cancel() {} });
export const nextCommand = () => new Promise(() => {});
export const shared = () => undefined;
export const setShared = () => null;
export const settings = () => ({});
export const openOverlay = () => "overlay";
export const closeOverlay = () => null;
// 試験が世界に appHome を置けば、その home (Linux の panel の試験)。既定は Windows の home
export const appHome = () => S()?.appHome ?? "C:/home/.config/herdr-app";
`;

let work;
let HubPanel;

before(async () => {
  work = mkdtempSync(join(tmpdir(), "pjp-hub-panel-test-"));
  const pkg = (name, body) => {
    const dir = join(work, "node_modules", name);
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "package.json"), JSON.stringify({ name, type: "module", main: "index.js" }));
    writeFileSync(join(dir, "index.js"), body);
  };
  pkg("fake-ui", FAKE_UI);
  pkg("gpui-kit", `import { el } from "fake-ui"; export class View {} export const div = () => el("div"); export const svg = (p) => el("svg", p); export const image = (p) => el("image", p);`);
  pkg("gpui-base", `import { el } from "fake-ui"; export const v_flex = () => el("v_flex"); export const h_flex = () => el("h_flex"); export const TextView = { markdown: (id, text) => el("text", { id, text }) };`);
  pkg("herdr", FAKE_HERDR);
  copyFileSync(join(modDir, "main.js"), join(work, "main.mjs"));
  copyFileSync(join(modDir, "questions-pane.js"), join(work, "questions-pane.js"));
  copyFileSync(join(modDir, "merge-step.js"), join(work, "merge-step.js"));
  copyFileSync(join(modDir, "step-choices.js"), join(work, "step-choices.js"));
  copyFileSync(join(modDir, "send-check.js"), join(work, "send-check.js"));
  copyFileSync(join(modDir, "work-task.js"), join(work, "work-task.js"));
  copyFileSync(join(modDir, "memo-item.js"), join(work, "memo-item.js"));
  copyFileSync(join(modDir, "pick-recommended.js"), join(work, "pick-recommended.js"));
  copyFileSync(join(modDir, "panel-schema.js"), join(work, "panel-schema.js"));
  copyFileSync(join(modDir, "panel-check.js"), join(work, "panel-check.js"));
  copyFileSync(join(modDir, "inline-code.js"), join(work, "inline-code.js"));
  writeFileSync(join(work, "package.json"), JSON.stringify({ type: "module" }));
  HubPanel = (await import(pathToFileURL(join(work, "main.mjs")).href)).default;
});

after(() => {
  if (work) rmSync(work, { recursive: true, force: true });
});

// 偽の cx: spawn の仕事を後で流して (押した中で仕事が終わる前に、もう一度押された場面も見る) 待てるようにし、sleep はすぐ返す (sleep のたびに
// onSleep を呼ぶ)
function fakeCx(onSleep) {
  const tasks = [];
  const cx = {
    notified: 0,
    notify() {
      cx.notified++;
    },
    sleep: async () => {
      onSleep?.();
    },
    spawn(fn) {
      tasks.push(Promise.resolve().then(() => fn(cx)));
    },
    done: () => Promise.all(tasks),
  };
  return cx;
}

// panel の写し (init は通さず、openQuestions が読む欄だけを置く)
function panel(data) {
  const v = Object.create(HubPanel.prototype);
  Object.assign(v, { data, status: "", opening: false, closed: false, error: null, k: 1.2 });
  return v;
}

// 偽の herdr。split を受けると、after の panes にし、キーボードを新しいペインへ動かす (ユーザーが見ている tab で割ったとき)
function world({ list, after: afterList, focus = "p2", moveFocusTo = "p3", appearAfterSleeps = 0 }) {
  const w = { ran: [], props: { file: "C:/s/hub-panel/panel.json", terminal: "t1", role: "summary" }, cur: list, focus, split: false, sleeps: 0 };
  w.panes = () => w.cur;
  w.focused = () => ({ pane: w.focus, tab: "s1-tab1" });
  w.onRun = (name) => {
    if (name === "pane.split") {
      w.split = true;
      if (appearAfterSleeps === 0) w.cur = afterList;
      if (moveFocusTo) w.focus = moveFocusTo;
    }
  };
  w.onSleep = () => {
    w.sleeps++;
    if (w.split && w.sleeps >= appearAfterSleeps) w.cur = afterList;
  };
  globalThis.__herdr = w;
  return w;
}

test("openQuestions: 端末のペインを割って問いのペインを開き、動いたキーボードをまとめへ戻す", async () => {
  const w = world({ list: [modPane("p2"), term("p1", "t1")], after: [modPane("p2"), term("p1", "t1"), modPane("p3")] });
  const v = panel({ questions: [{ id: "q1" }] });
  const plan = v.openPlan();
  assert.equal(plan.kind, "button");
  const cx = fakeCx(w.onSleep);
  v.openQuestions(cx, plan);
  assert.equal(v.opening, true);
  await cx.done();
  assert.deepEqual(w.ran, [
    ["pane.split", { direction: "right", pane: "p1", mod: NAME, props: { file: "C:/s/hub-panel/panel.json", terminal: "t1", role: "questions" } }],
    ["pane.focus", { pane: "p2" }],
  ]);
  assert.equal(v.opening, false);
  assert.equal(v.status, "問いのペインを開いた (p3)");
});

test("openQuestions: キーボードが動かなければ戻さない・ペインが遅れて出ても拾う", async () => {
  const w = world({
    list: [modPane("p2"), term("p1", "t1")],
    after: [modPane("p2"), term("p1", "t1"), modPane("p3")],
    moveFocusTo: null,
    appearAfterSleeps: 3,
  });
  const v = panel({ questions: [{ id: "q1" }] });
  const cx = fakeCx(w.onSleep);
  v.openQuestions(cx, v.openPlan());
  await cx.done();
  assert.deepEqual(
    w.ran.map(([n]) => n),
    ["pane.split"],
  );
  assert.equal(v.status, "問いのペインを開いた (p3)");
});

test("openQuestions: 新しいペインが出なければ、確かめられないとわけを出す", async () => {
  const w = world({ list: [modPane("p2"), term("p1", "t1")], after: [modPane("p2"), term("p1", "t1")], appearAfterSleeps: 0 });
  const v = panel({ questions: [{ id: "q1" }] });
  const cx = fakeCx(w.onSleep);
  v.openQuestions(cx, v.openPlan());
  await cx.done();
  assert.match(v.status, /問いのペインが開いたか確かめられない/);
  assert.equal(w.ran.filter(([n]) => n === "pane.focus").length, 0);
  assert.equal(v.opening, false);
});

test("openQuestions: 開いている間に押しても、もう一度割らない", async () => {
  const w = world({ list: [modPane("p2"), term("p1", "t1")], after: [modPane("p2"), term("p1", "t1"), modPane("p3")] });
  const v = panel({ questions: [{ id: "q1" }] });
  const plan = v.openPlan();
  const cx = fakeCx(w.onSleep);
  v.openQuestions(cx, plan);
  v.openQuestions(cx, plan);
  await cx.done();
  assert.equal(w.ran.filter(([n]) => n === "pane.split").length, 1);
});

test("openBar: 問いのペインがあれば出さず、無ければ「開く」のボタンを出す", () => {
  world({ list: [modPane("p2"), term("p1", "t1"), modPane("p3")], after: [] });
  const v = panel({ questions: [{ id: "q1" }, { id: "q2" }] });
  const c = { accent: "#a", dim: "#d", border: "#b", solid: "#s", raised: "#r", fg: "#f", solidFg: "#g" };
  assert.equal(v.openBar(c), null);
  world({ list: [modPane("p2"), term("p1", "t1")], after: [] });
  const bar = v.openBar(c).__node;
  const texts = JSON.stringify(bar, (_k, val) => (val && val.__node ? val.__node : val));
  assert.match(texts, /問い 2 件/);
  assert.match(texts, /開く/);
  assert.match(texts, /hp-open-questions/);
});

test("openBar: ハブの端末のペインが無ければ、わけだけを薄く出す", () => {
  world({ list: [modPane("p2")], after: [] });
  const v = panel({ questions: [{ id: "q1" }] });
  const c = { accent: "#a", dim: "#d", border: "#b", solid: "#s", raised: "#r", fg: "#f", solidFg: "#g" };
  const texts = JSON.stringify(v.openBar(c).__node, (_k, val) => (val && val.__node ? val.__node : val));
  assert.match(texts, /開けない: ハブの端末 t1 のペインが見つからない/);
  assert.doesNotMatch(texts, /hp-open-questions/);
});

// ---- 図の marks (main.js の mark()・figure()。頭のコメントの「marks の period」) ------------------------------------------
// herdr-app の loop()・spin() は、100 ms より短い・数でない・有限でない period で投げ、panel の描き直し全体が落ちる (「This view could not
// be re-rendered」と出て、前に描けた版のまま)。mark() が渡す period を、偽の要素の loop・spin の呼び出しから拾って見る。

// paint が読む欄だけの色
const MARK_C = { accent: "#61afef", fg: "#d7dae0", t: {} };

// 要素の木から、herdr-app に渡す動きを拾う: loop は [動かす性質, policy の period]、spin は ["spin", ms]
function motions(el) {
  const out = [];
  const walk = (x) => {
    const node = x?.__node;
    if (!node) return;
    for (const [name, ...args] of node.calls) {
      if (name === "loop") out.push([args[0], args[1]?.period]);
      else if (name === "spin") out.push(["spin", args[0]]);
    }
    node.kids.forEach(walk);
  };
  walk(el);
  return out;
}

const pulseMark = (period) => ({ kind: "pulse", x: 10, y: 10, w: 50, h: 30, period, color: "#e5c07b" });
// 横に行き来する点 (loop は left だけ)
const dotMark = (period) => ({ kind: "dot", x1: 10, y1: 80, x2: 60, y2: 80, period });
const flowMark = (speed) => ({ kind: "flow", x1: 128, y1: 152, x2: 170, y2: 152, speed, color: "#61afef" });
// 倍率 1 で描いた mark の動き
const motionOf = (m) => motions(panel({}).mark(m, "x-0", 1, MARK_C));

test("mark: pulse・dot の period は 1 往復の ms のまま loop に渡し、無ければ既定 (pulse 1600・dot 2200)", () => {
  assert.deepEqual(motionOf(pulseMark(800)), [["opacity", 800]]);
  assert.deepEqual(motionOf(pulseMark(undefined)), [["opacity", 1600]]);
  assert.deepEqual(motionOf(dotMark(1200)), [["left", 1200]]);
  assert.deepEqual(motionOf({ kind: "dot", x1: 10, y1: 10, x2: 60, y2: 50 }), [
    ["left", 2200],
    ["top", 2200],
  ]);
});

test("mark: pulse・dot の period が 100 ms より短い (秒のつもりの 1.6 など) と、loop に 100 を渡す", () => {
  assert.deepEqual(motionOf(pulseMark(1.6)), [["opacity", 100]]);
  assert.deepEqual(motionOf(pulseMark(99)), [["opacity", 100]]);
  assert.deepEqual(motionOf(pulseMark(100)), [["opacity", 100]]);
  assert.deepEqual(motionOf(dotMark(50)), [["left", 100]]);
});

test("mark: pulse・dot の period が数でない・有限でない・0 以下なら既定にする", () => {
  for (const bad of [null, "abc", "", "  ", NaN, Infinity, -Infinity, 0, -5, true, {}, []]) {
    assert.deepEqual(motionOf(pulseMark(bad)), [["opacity", 1600]], `pulse の period ${inspect(bad)}`);
    assert.deepEqual(motionOf(dotMark(bad)), [["left", 2200]], `dot の period ${inspect(bad)}`);
  }
});

test("mark: period と speed の数の字は数として読む (pjp hub bake と同じ)", () => {
  assert.deepEqual(motionOf(pulseMark("800")), [["opacity", 800]]);
  assert.deepEqual(motionOf(dotMark(" 1.6 ")), [["left", 100]]);
  assert.deepEqual(motionOf(flowMark("32")), [["spin", 57334]]);
});

test("mark: flow は輪が 1 回りする ms を spin に渡す (speed は px/s で既定 40。速すぎれば下限の 100)", () => {
  // 倍率 1 の輪の点の通り道は半径 292。1 回りは 2π·292 px なので、40 px/s で 45867 ms、32 px/s で 57334 ms
  assert.deepEqual(motionOf(flowMark(undefined)), [["spin", 45867]]);
  assert.deepEqual(motionOf(flowMark(32)), [["spin", 57334]]);
  assert.deepEqual(motionOf(flowMark(1e9)), [["spin", 100]]);
});

test("mark: flow の speed が 0・負・数でない・有限でないと、既定の 40 px/s で回す", () => {
  for (const bad of [0, -40, "abc", NaN, Infinity, null, true]) {
    assert.deepEqual(motionOf(flowMark(bad)), [["spin", 45867]], `flow の speed ${inspect(bad)}`);
  }
  // 遅すぎて 1 回りの ms が有限でなくなる speed も、既定の速さで回す
  assert.deepEqual(motionOf(flowMark(Number.MIN_VALUE)), [["spin", 45867]]);
});

test("figure: オブジェクトでない mark・字でない色・配列でない marks で投げず、ほかの mark を描く", () => {
  const v = panel({});
  const figureOf = (marks) => v.figure({ src: "T/x.svg", marks }, "x", 460, 300, 1, MARK_C).__node;
  const drawn = figureOf([null, 3, "pulse", { kind: "pulse", x: 1, y: 1, w: 20, h: 20, color: 5 }, dotMark(800)]);
  // 子の頭は図の絵 (image)。その後ろが描いた mark
  const ids = drawn.kids.slice(1).map((k) => k.__node.calls.find(([name]) => name === "id")?.[1]);
  assert.deepEqual(ids, ["hp-mk-x-3", "hp-mk-x-4"]);
  // 字でない色は既定の色 (accent) で描く
  assert.deepEqual(
    drawn.kids[1].__node.calls.find(([name]) => name === "border_color"),
    ["border_color", "#61afef"],
  );
  for (const bad of [{ kind: "pulse" }, "pulse", 3]) {
    assert.equal(figureOf(bad).kids.length, 1, `marks ${inspect(bad)}`);
  }
  // 字でない src でも投げない (図は出ない)
  for (const src of [5, true, {}, ["x.svg"], null]) {
    assert.doesNotThrow(() => v.figure({ src, marks: [dotMark(800)] }, "x", 460, 300, 1, MARK_C), `src ${inspect(src)}`);
  }
});

test("mark: period が 86400000 ms (24 時間) より長いと 86400000 にする (遅すぎる flow の輪も)", () => {
  assert.deepEqual(motionOf(pulseMark(1e9)), [["opacity", 86400000]]);
  assert.deepEqual(motionOf(pulseMark(86400000)), [["opacity", 86400000]]);
  assert.deepEqual(motionOf(dotMark(86400001)), [["left", 86400000]]);
  // 0.01 px/s の輪は、1 回り (2π·292 px) に約 51 時間かかる
  assert.deepEqual(motionOf(flowMark(0.01)), [["spin", 86400000]]);
});

test("mark: どの倍率でも、どんな period・speed でも、herdr-app の loop・spin が投げない", () => {
  const values = [undefined, null, true, false, "", " ", "abc", "1e3", " 1.6 ", "1600", [], {}, NaN, Infinity, -Infinity, -0, 0, -5];
  values.push(1e-320, Number.MIN_VALUE, 0.01, 1.6, 99.9999, 100, 1600, 86400000, 86400001, 1e15, Number.MAX_VALUE);
  for (const k of [0.1, 0.6, 1, 2, 4]) {
    for (const v of values) {
      const marks = [pulseMark(v), dotMark(v), flowMark(v), { kind: "dot", x1: 10, y1: 10, x2: 60, y2: 50, period: v }];
      for (const m of marks) {
        assert.doesNotThrow(() => panel({}).mark(m, "x-0", k, MARK_C), `${m.kind} の period・speed ${inspect(v)}・倍率 ${k}`);
      }
    }
  }
});

test("paint: herdr-app が受ける色の形 (#rgb・#rrggbb・#rrggbbaa) だけを渡し、#rgba は広げ、ほかは既定の色にする", () => {
  // herdr-app の bg・border_color・text_color は、ほかの形の色 (#rgba・桁の違う #…) で投げる
  const v = panel({});
  const paint = (name) => v.paint(MARK_C, name, "#000000");
  assert.equal(paint("#e5c07b"), "#e5c07b");
  assert.equal(paint("#E5C07B80"), "#E5C07B80");
  assert.equal(paint("#abc"), "#abc");
  assert.equal(paint("#abcd"), "#aabbccdd");
  for (const bad of ["#e5c07", "#12345", "#", "#zzzzzz", "#e5c07b8", 5, null, true]) {
    assert.equal(paint(bad), "#000000", `色 ${inspect(bad)}`);
  }
  assert.equal(paint("accent"), "#61afef");
  assert.equal(paint("nope"), "#000000");
  // theme の名前で引いて色の字にならないもの (theme そのもの・Object の名前) も既定の色
  for (const name of ["t", "constructor", "toString", "__proto__"]) assert.equal(paint(name), "#000000", `名前 ${name}`);
  // mark の枠の色も、打ち間違えた色なら既定の色 (accent) で描く
  const border = panel({}).mark({ ...pulseMark(800), color: "#e5c07" }, "x-0", 1, MARK_C).__node.calls.find(([name]) => name === "border_color");
  assert.deepEqual(border, ["border_color", "#61afef"]);
});

test("mark: label の text は字・数・真偽を字にし、ほか (オブジェクトなど) は空の字にする", () => {
  const textOf = (text) => panel({}).mark({ kind: "label", x: 1, y: 1, text }, "x-0", 1, MARK_C).__node.calls.find(([name]) => name === "child")[1];
  assert.equal(textOf("3 件"), "3 件");
  assert.equal(textOf(3), "3");
  assert.equal(textOf(true), "true");
  for (const bad of [undefined, null, {}, ["3 件"]]) assert.equal(textOf(bad), "", `text ${inspect(bad)}`);
});

// ---- 字を選んで写す (main.js の plainText・pickCopy・dragWatch。頭のコメントの「字を選んで写す」) ----------------------------------------
// 選べるか・選んだ字が TextView から来るか・題の上のクリックが欄の on_click に届くかは herdr-app で確かめる。ここでは、TextView に渡す字と、
// 選んだ字が来たときにクリップボードへ入れる字・わけの行・ドラッグの見分けを見る。

// 偽の要素の calls から、名前の呼び出しの引数を拾う
const callOf = (el, name) => el.__node.calls.find(([n]) => n === name)?.slice(1);

// pickCopy に渡す cx: 入れた字を控え、spawn の仕事は done() で流す (sleep はすぐ返す)
function clipCx() {
  const cx = fakeCx();
  cx.clip = [];
  cx.write_to_clipboard = (t) => cx.clip.push(t);
  return cx;
}

test("plainText: 題の字を markdown として読ませず、ASCII の約物を全部 \\ で escape して選べる TextView に渡す", () => {
  const v = panel({});
  const tv = v.plainText("hp-tt-x", "Q. a*b_c `x` [l](u) <b> #1 a|b ~s~ &amp; https://example.com");
  assert.deepEqual(tv.__node.arg, {
    id: "hp-tt-x",
    text: "Q\\. a\\*b\\_c \\`x\\` \\[l\\]\\(u\\) \\<b\\> \\#1 a\\|b \\~s\\~ \\&amp\\; https\\:\\/\\/example\\.com",
  });
  assert.deepEqual(callOf(tv, "selectable"), [true]);
  assert.equal(typeof callOf(tv, "on_selection_change")?.[0], "function");
  // 行の頭の空白は除き (箇条書き・コードにしない)、空白だけの行を詰めて、hard break でつなぐ。字でない値は字にする
  assert.equal(v.plainText("a", "  - item\r\n\r\n    code").__node.arg.text, "\\- item\\\ncode");
  assert.equal(v.plainText("a", "1. 日本語の題 (3)").__node.arg.text, "1\\. 日本語の題 \\(3\\)");
  assert.equal(v.plainText("a", null).__node.arg.text, "");
  assert.equal(v.plainText("a", 3).__node.arg.text, "3");
});

test("md: markdown の文も、選んだら写す", () => {
  const tv = panel({}).md("hp-x", "**a**");
  assert.deepEqual(tv.__node.arg, { id: "hp-x", text: "**a**" });
  assert.equal(typeof callOf(tv, "on_selection_change")?.[0], "function");
});

test("pickCopy: 選んだ字を入れ、わけの行に「写した (N 字)」を出して、時間が過ぎたら前のわけに戻す", async () => {
  const v = panel({});
  v.status = "t1 に送った";
  const cx = clipCx();
  v.pickCopy({ text: "日本語 🎉" }, cx);
  assert.deepEqual(cx.clip, ["日本語 🎉"]);
  assert.equal(v.status, "写した (5 字)");
  await cx.done();
  assert.equal(v.status, "t1 に送った");
});

test("pickCopy: 続けて写すと、最後の知らせを出し、時間が過ぎたら最初の前のわけに戻す", async () => {
  const v = panel({});
  v.status = "前のわけ";
  const cx = clipCx();
  v.pickCopy({ text: "ab" }, cx);
  v.pickCopy({ text: "abc" }, cx);
  assert.equal(v.status, "写した (3 字)");
  await cx.done();
  assert.equal(v.status, "前のわけ");
});

test("pickCopy: 知らせの間にほかのわけが出たら、それを残す", async () => {
  const v = panel({});
  const cx = clipCx();
  v.pickCopy({ text: "ab" }, cx);
  v.status = "止まった: x";
  await cx.done();
  assert.equal(v.status, "止まった: x");
});

test("pickCopy: 選択が消えた (null)・空の字では何もしない", async () => {
  const v = panel({});
  v.status = "前のわけ";
  const cx = clipCx();
  for (const sel of [null, undefined, {}, { text: "" }, { text: 3 }]) v.pickCopy(sel, cx);
  await cx.done();
  assert.deepEqual(cx.clip, []);
  assert.equal(v.status, "前のわけ");
  assert.equal(cx.notified, 0);
});

test("pickCopy: panel のペインが送っている間は入れず、わけを出す", async () => {
  const v = panel({});
  v.busy = true;
  const cx = clipCx();
  v.pickCopy({ text: "ab" }, cx);
  assert.deepEqual(cx.clip, []);
  assert.match(v.status, /写さなかった/);
  await cx.done();
  assert.equal(v.status, "");
});

test("pickCopy: write_to_clipboard が投げたら、わけを出す", () => {
  const v = panel({});
  const cx = clipCx();
  cx.write_to_clipboard = () => {
    throw new Error("boom");
  };
  v.pickCopy({ text: "ab" }, cx);
  assert.equal(v.status, "選んだ字を写せない: Error: boom");
});

test("dragWatch: 押してから DRAG_PX (4 px) より動いて離したときだけ dragged が真 (控えは引くと消える)", () => {
  const v = panel({});
  const el = v.dragWatch(el0());
  const [btn, down] = callOf(el, "on_mouse_down");
  const [move] = callOf(el, "on_mouse_move");
  assert.equal(btn, "left");
  // 動かさずに離した (ただのクリック)
  down({ position: { x: 10, y: 10 } });
  move({ position: { x: 12, y: 12 } });
  assert.equal(v.dragged(), false);
  // ドラッグで選んだ
  down({ position: { x: 10, y: 10 } });
  move({ position: { x: 30, y: 10 } });
  move({ position: { x: 11, y: 10 } }); // 戻ってきても、動いた印は残す
  assert.equal(v.dragged(), true);
  assert.equal(v.dragged(), false);
  // 押していないときの動き (欄の外で離した後など) は数えない
  move({ position: { x: 99, y: 99 } });
  assert.equal(v.dragged(), false);
});

// 偽の要素を 1 つ作る (dragWatch に渡す欄)
function el0() {
  return panel({}).plainText("hp-el0", "");
}

// 要素の木から、TextView (偽の要素の kind "text") の id と字を拾う
function texts(el) {
  const out = [];
  const walk = (x) => {
    const node = x?.__node;
    if (!node) return;
    if (node.kind === "text") out.push(node.arg);
    node.kids.forEach(walk);
  };
  walk(el);
  return out;
}

const C = { accent: "#61afef", fg: "#d7dae0", muted: "#888888", dim: "#666666", border: "#333333", solid: "#111111", solidFg: "#eeeeee", raised: "#222222", surface: "#1a1a1a", warn: "#e5c07b", ok: "#98c379", blocked: "#e06c75", working: "#61afef", t: {} };

test("題: 問いの題・節の題・Q&A の項目の題を、字のまま選べる TextView で出す", () => {
  const v = panel({ sections: [] });
  Object.assign(v, { picked: {}, view: { toggles: new Map() }, tiny: false, marked: new Map() });
  assert.deepEqual(texts(v.questionCard({ id: "q1", title: "a*b", options: [] }, 0, C)), [{ id: "hp-tt-q-q1", text: "a\\*b" }]);
  const o = { open: false, key: "k", mkey: null, marked: false, q: "x_y", S: 12, gap: 6 };
  v.newMark = () => null;
  assert.deepEqual(texts(v.qaHeadRow({}, {}, 0, "s1", C, o, null)), [{ id: "hp-tt-qa-s1-0", text: "Q\\. x\\_y" }]);
  v.hasKids = () => false;
  assert.deepEqual(texts(v.sectionHeadRow({ title: "[t]" }, "s1", false, C, false, false, null, "k", { y: 0, at: 0 })), [
    { id: "hp-tt-s-s1-pin", text: "\\[t\\]" },
  ]);
});

test("題: 木の行の題は url が無いときだけ選べる TextView で出す (url のある題と、畳んだ済んだ行の 1 行の題は今までの字)", () => {
  const v = panel({ sections: [] });
  Object.assign(v, { tiny: false, newMark: () => null, hasKids: () => false });
  const g = { S: 12, gap: 6, x0: 6, I: 18 };
  const o = { foldable: false, open: true, key: "k", tick: null, tail: false, summary: "", faint: false, small: false };
  assert.deepEqual(texts(v.workTop({ title: "a <b>" }, "item", "0", "w", g, C, o)), [{ id: "hp-tt-w-w-0", text: "a \\<b\\>" }]);
  assert.deepEqual(texts(v.workTop({ title: "a", url: "https://example.com/x" }, "item", "0", "w", g, C, o)), []);
  const brief = { ...o, foldable: true, open: false, faint: true };
  assert.deepEqual(texts(v.workTop({ title: "a", steps: [{ state: "done" }] }, "item", "0", "w", g, C, brief)), []);
});

// ---- インラインコードの回避 (inline-code.js と、md()・図の説明。頭のコメントの「インラインコードの回避」) --------------------------------
// 落ちるかは herdr-app の中 (gpui-base の折り返し) で決まるので、ここでは書き換えの決まりを見る。落ちる形と、書き換えた形が落ちないことは、
// herdr-app と同じ gpui-base 0.12.0 の TextView を herdr-app の外で描いて確かめた。

const ic = await import(pathToFileURL(join(modDir, "inline-code.js")).href);
// 落ちた panel.json の行 (日本語の文の中の、`! ` で始まるインラインコード。入れ子の箇条書きの子の項目)
const REPORTED =
  "- 親の項目\n  - この PC の gh の認証が切れた (token が無効・HTTP 401)。この端末で `! gh auth refresh -h github.com` を打って入れ直す (済んだら木の段「入れ直す」を押して送るか、端末で言う)";

// インラインコードの描く字 (CommonMark: 改行は空白、両端が空白で空白だけでなければ 1 つずつ除く)
function spanContent(md, sp) {
  const s = md.slice(sp.contentStart, sp.contentEnd).replace(/\r\n|\r|\n/g, " ");
  return s.length >= 2 && s.startsWith(" ") && s.endsWith(" ") && /[^ ]/.test(s) ? s.slice(1, -1) : s;
}
// 1 行の段落の見える字: インラインコードを描く字に替えた字
function visible(md) {
  let out = "";
  let at = 0;
  for (const sp of ic.codeSpans(md)) {
    out += md.slice(at, sp.start) + spanContent(md, sp);
    at = sp.end;
  }
  return out + md.slice(at);
}

test("guardInlineCode: 落ちた行は、頭の約物だけの囲みと残りの囲みに分け、見える字は変えない", () => {
  const g = ic.guardInlineCode(REPORTED);
  assert.equal(g, REPORTED.replace("`! gh auth", "`!` `gh auth"));
  assert.equal(visible(g), visible(REPORTED));
  assert.equal(ic.guardInlineCode(g), g);
});

test("hangSplit: 約物 (2 字まで) と空白、か空白で始まり、後ろに字が続く中身だけを分ける", () => {
  assert.deepEqual(ic.hangSplit("! gh auth"), { marks: "!", ws: " ", rest: "gh auth" });
  for (const m of [".", ",", ";", ":", "!", "?", ")", "]", "}", "”", "’"]) {
    assert.deepEqual(ic.hangSplit(`${m} x`), { marks: m, ws: " ", rest: "x" }, m);
  }
  assert.deepEqual(ic.hangSplit("?! x"), { marks: "?!", ws: " ", rest: "x" });
  assert.deepEqual(ic.hangSplit(" x"), { marks: "", ws: " ", rest: "x" });
  assert.deepEqual(ic.hangSplit("  x y"), { marks: "", ws: "  ", rest: "x y" });
  // 約物の後ろが U+0020 でない空白でも、ぶら下げは約物までで塊の途中に止まる。外に出す空白は空白の並び全部
  assert.deepEqual(ic.hangSplit("!\u00A0x"), { marks: "!", ws: "\u00A0", rest: "x" });
  assert.deepEqual(ic.hangSplit("! \u00A0\tx"), { marks: "!", ws: " \u00A0\t", rest: "x" });
  assert.deepEqual(ic.hangSplit("!\n  x"), { marks: "!", ws: "\n  ", rest: "x" });
  assert.deepEqual(ic.hangSplit("! \t"), { marks: "!", ws: " \t", rest: "" });
  // 分けなくてよいもの: 約物でない字で始まる・約物の後ろが空白でない・3 字目の約物・約物と空白だけ・U+0020 でない空白で始まる
  for (const c of ["gh", "!x", ".bashrc", "-h x", "x ! y", "!!! x", "!", "!!", "! ", "!  ", " ", "", "\u00A0x", "\tx", "\u3000x", "「! x」", "(x) y"]) {
    assert.equal(ic.hangSplit(c), null, JSON.stringify(c));
  }
  assert.equal(ic.hangSplit(undefined), null);
});

test("codeSpans: 同じ長さの ` の並びで閉じ、\\ で escape した ` は字のまま (囲みの中の \\ は字)", () => {
  const spans = (s) => ic.codeSpans(s).map((sp) => s.slice(sp.start, sp.end));
  assert.deepEqual(spans("a `x` b ``y`z`` c"), ["`x`", "``y`z``"]);
  assert.deepEqual(spans("\\`x` `y`"), ["` `"]);
  assert.deepEqual(spans("\\\\`x`"), ["`x`"]);
  assert.deepEqual(spans("`x\\` y`"), ["`x\\`"]);
  assert.deepEqual(spans("``x` y"), []);
  assert.deepEqual(spans("`x"), []);
});

test("guardInlineCode: 落ちない形と、囲みのコードの中は変えない", () => {
  for (const md of [
    "`.bashrc` と `!x` と `! ` と `!!! x` と `gh auth` と `\tx` と `\u00A0x`",
    "```\n`! x`\n```",
    "~~~ js\n`! x`\n~~~",
    "- 項目\n  ```\n  `! x`\n  ```",
    "````\n```\n`! x`\n````",
    "\\`! x\\`",
    "`! x",
    "``! x`",
    "a `! x\n- b` c",
    "**! x** と *! x* と [! x](https://example.com/) と \\! x",
    "字だけの文",
    "",
  ]) {
    assert.equal(ic.guardInlineCode(md), md, JSON.stringify(md));
  }
  // 囲みのコードの後ろからは、また書き換える
  assert.equal(ic.guardInlineCode("```\n`! x`\n```\nafter `! y`"), "```\n`! x`\n```\nafter `!` `y`");
  // ``` の後ろに ` がある行は囲みのコードでない (インラインコードの ` の並び)。"``` `! x` ```" は中身が ` で始まる 1 つのインラインコード
  assert.equal(ic.guardInlineCode("``` x `! y`"), "``` x `!` `y`");
  assert.equal(ic.guardInlineCode("``` `! x` ```"), "``` `! x` ```");
  // 字でない値は字にする
  assert.equal(ic.guardInlineCode(null), "");
  assert.equal(ic.guardInlineCode(undefined), "");
  assert.equal(ic.guardInlineCode(3), "3");
});

test("guardInlineCode: 空白で始まる中身は、空白を囲みの外の前に出し、行の中身の頭なら出さない", () => {
  assert.equal(ic.guardInlineCode("a ` x` b"), "a  `x` b");
  assert.equal(ic.guardInlineCode("` x` b"), "`x` b");
  // 箇条書きの記号の後ろの空白を増やすと、中身の字下げがずれて、次の行の入れ子が変わる
  assert.equal(ic.guardInlineCode("- ` x` b\n  - c"), "- `x` b\n  - c");
  assert.equal(ic.guardInlineCode("  - ` x`"), "  - `x`");
  assert.equal(ic.guardInlineCode("1. ` x`"), "1. `x`");
  assert.equal(ic.guardInlineCode("> ` x`"), "> `x`");
  assert.equal(ic.guardInlineCode("> - ` x`"), "> - `x`");
  // 空白の後ろが約物と空白なら、続けて分ける
  assert.equal(ic.guardInlineCode("a ` ! x` b"), "a  `!` `x` b");
});

test("guardInlineCode: 約物の後ろの U+0020 でない空白・2 字の約物・続く約物も分ける", () => {
  assert.equal(ic.guardInlineCode("a `!\u00A0x` b"), "a `!`\u00A0`x` b");
  assert.equal(ic.guardInlineCode("a `!! x` b"), "a `!!` `x` b");
  assert.equal(ic.guardInlineCode("a `! ! x` b"), "a `!` `!` `x` b");
  assert.equal(ic.guardInlineCode("a `! !x` b"), "a `!` `!x` b");
  assert.equal(ic.guardInlineCode("`! a` と `! b`"), "`!` `a` と `!` `b`");
  assert.equal(ic.guardInlineCode("| `! x` | b |"), "| `!` `x` | b |");
  assert.equal(ic.guardInlineCode("## `! x` の見出し"), "## `!` `x` の見出し");
});

test("guardInlineCode: ` を含む中身・両端の空白・改行は CommonMark のとおりに読み、描く字を変えない", () => {
  assert.equal(ic.guardInlineCode("a `` ! b`c `` d"), "a `!` ``b`c`` d");
  assert.equal(ic.guardInlineCode("a `` ! `b `` d"), "a `!` `` `b `` d");
  assert.equal(ic.guardInlineCode("a `` ! b` `` d"), "a `!` `` b` `` d");
  assert.equal(ic.guardInlineCode("a ` ! x ` b"), "a `!` `x` b");
  assert.equal(ic.guardInlineCode("a ` ! x  ` b"), "a `!` `x ` b");
  // 段落の中で改行をまたぐインラインコード: 外に出す空白の中の改行は空白 1 つにし、残りの囲みの中の改行はそのまま
  assert.equal(ic.guardInlineCode("x `!\n  y z\n  w` q"), "x `!` `y z\n  w` q");
  assert.equal(ic.guardInlineCode("x `!\r\n  y` q"), "x `!` `y` q");
  assert.equal(ic.guardInlineCode("- `\n  x`"), "- `x`");
  // 外の改行の前の空白 2 つ (改行になる) を作らない
  assert.equal(ic.guardInlineCode("x `!  \ny` q"), "x `!` `y` q");
  // (\u6539\u884C\u3092\u307E\u305F\u3050\u3082\u306E\u306F\u3001\u7D9A\u304D\u306E\u884C\u306E\u982D\u306E\u7A7A\u767D\u3092 CommonMark \u304C\u9664\u304F\u306E\u3067\u3001visible \u3067\u6BD4\u3079\u306A\u3044)
  for (const md of ["a `` ! b`c `` d", "a ` ! x  ` b", "a `!\u00A0x` b"]) {
    assert.equal(visible(ic.guardInlineCode(md)), visible(md), JSON.stringify(md));
  }
});

test("guardInlineCode: どの中身も、書き換えた後は分けなくてよい形になり、見える字は変わらず、もう一度通しても変わらない", () => {
  // 小さな乱数 (同じ並びを毎回出す)
  let seed = 7;
  const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
  const parts = ["!", ".", ")", "?", "”", " ", "  ", "\u00A0", "\t", "x", "ab", "日本", "`", "``", "-h", "\\"];
  for (let n = 0; n < 3000; n++) {
    let c = "";
    const len = 1 + Math.floor(rnd() * 7);
    for (let k = 0; k < len; k++) c += parts[Math.floor(rnd() * parts.length)];
    // c を中身にするインラインコード (中の ` の並びより長い ` で囲み、` で始まるか終わるなら両端に空白)
    const longest = Math.max(0, ...(c.match(/`+/g) ?? []).map((r) => r.length));
    const fence = "`".repeat(longest + 1);
    const pad = c.startsWith("`") || c.endsWith("`") ? " " : "";
    const md = `前の字 ${fence}${pad}${c}${pad}${fence} 後ろの字`;
    const g = ic.guardInlineCode(md);
    for (const sp of ic.codeSpans(g)) assert.equal(ic.hangSplit(spanContent(g, sp)), null, `${JSON.stringify(md)} -> ${JSON.stringify(g)}`);
    assert.equal(visible(g), visible(md), `${JSON.stringify(md)} -> ${JSON.stringify(g)}`);
    assert.equal(ic.guardInlineCode(g), g, JSON.stringify(md));
  }
});

test("md: 落ちる形のインラインコードを書き換えて TextView に渡し、ほかの文はそのまま渡す", () => {
  const tv = panel({}).md("hp-x", REPORTED);
  assert.deepEqual(tv.__node.arg, { id: "hp-x", text: ic.guardInlineCode(REPORTED) });
  assert.equal(panel({}).md("hp-y", "`pjp ticket` と **a**").__node.arg.text, "`pjp ticket` と **a**");
  assert.equal(panel({}).md("hp-z", null).__node.arg.text, "");
});

test("結合: ぶら下げる約物の字を、main.js の頭のコメントに全部書いている", () => {
  const head = readFileSync(join(modDir, "main.js"), "utf8").split(/^import /m, 2)[0];
  const sec = head.slice(head.indexOf("// インラインコードの回避:"), head.indexOf("// ミニ絵:"));
  // 「約物 (. , ; … ’ の 2 字まで)」の字を空白で分けたもの
  const a = sec.indexOf("約物 (");
  const inMain = sec.slice(a + "約物 (".length, sec.indexOf(" の 2 字まで)", a)).split(" ");
  assert.deepEqual(new Set(inMain), ic.HANG_MARKS);
});

test("図の説明: panel の図の下の説明と、大きく見る小窓の説明も書き換えて渡す", () => {
  const s = { type: "image", id: "f1", title: "図", src: "TKT-1/x.svg", width: 200, height: 80, caption: "この端末で `! gh auth status` を打つ" };
  const want = "この端末で `!` `gh auth status` を打つ";
  const v = panel({ sections: [s] });
  assert.deepEqual(texts(v.picture(s, "f1", C)).find((t) => t.id === "hp-cap-f1"), { id: "hp-cap-f1", text: want });
  v.big = s;
  assert.deepEqual(texts(v.renderBig(C)).find((t) => t.id === "hp-big-cap"), { id: "hp-big-cap", text: want });
});

// ---- merge の段 (merge-step.js と、木の段の札。頭のコメントの「merge の段」) ------------------------------------------------

const ms = await import(pathToFileURL(join(modDir, "merge-step.js")).href);
const pr = (id, state = "open", extra = {}) => ({ kind: "pr", id, state, ...extra });
const MERGE = { label: "merge", state: "active" };

test("mergeAnswer: active の merge の段に、下の open の PR の id から「<id> -> merge して」を作る", () => {
  assert.equal(ms.mergeAnswer({ id: "E", children: [pr("dotfiles#12")] }, MERGE), "dotfiles#12 -> merge して");
});

test("mergeAnswer: label は前後の空白を除き大文字小文字を問わず、state は active (字のまま) だけ", () => {
  const row = { children: [pr("dotfiles#12")] };
  assert.equal(ms.mergeAnswer(row, { label: " Merge ", state: "active" }), "dotfiles#12 -> merge して");
  assert.equal(ms.mergeAnswer(row, { label: "MERGE", state: "active" }), "dotfiles#12 -> merge して");
  assert.equal(ms.mergeAnswer(row, { label: "merge", state: "todo" }), null);
  assert.equal(ms.mergeAnswer(row, { label: "merge", state: "done" }), null);
  assert.equal(ms.mergeAnswer(row, { label: "merge", state: "Active" }), null);
  assert.equal(ms.mergeAnswer(row, { label: "merge する", state: "active" }), null);
  assert.equal(ms.mergeAnswer(row, { label: "PR", state: "active" }), null);
  assert.equal(ms.mergeAnswer(row, null), null);
});

test("mergeAnswer: PR が 2 本以上なら木の順に・で並べ、同じ id は 1 つ。深さを問わず、行そのものの PR も数える", () => {
  const row = {
    kind: "pr",
    id: "dotfiles#10",
    state: "OPEN",
    children: [pr(" dotfiles#12 "), { kind: "item", children: [pr("dotfiles-private#3"), pr("dotfiles#12")] }, { kind: "ticket", children: [pr("dotfiles#13", "Open")] }],
  };
  assert.equal(ms.mergeAnswer(row, MERGE), "dotfiles#10・dotfiles#12・dotfiles-private#3・dotfiles#13 -> merge して");
});

test("mergeAnswer: draft・merged・closed・state の無い PR と、PR でない行は数えない。数える PR が無ければ null", () => {
  const row = { children: [pr("a#1", "draft"), pr("a#2", "merged"), pr("a#3", "closed"), { kind: "pr", id: "a#4" }, { kind: "ticket", id: "TKT-1", state: "open" }, { id: "a#5", state: "open" }] };
  assert.equal(ms.mergeAnswer(row, MERGE), null);
  assert.equal(ms.mergeAnswer({}, MERGE), null);
  assert.equal(ms.mergeAnswer({ children: "x" }, MERGE), null);
  assert.equal(ms.mergeAnswer(null, MERGE), null);
});

test("mergeAnswer: id が無い・空白だけ・answer に入れられない字 (改行・制御文字・引用符・` ・$) の PR は数えない", () => {
  const bad = ["", "  ", "a#1\nb", "a#\u00012", "a'1", 'a"1', "a\u20191", "a`1", "a$1", "a\u20281"];
  const row = { children: [{ kind: "pr", state: "open" }, ...bad.map((id) => pr(id)), pr("ok#7")] };
  assert.equal(ms.mergeAnswer(row, MERGE), "ok#7 -> merge して");
  assert.equal(ms.mergeAnswer({ children: bad.map((id) => pr(id)) }, MERGE), null);
  // 数の id は字にする
  assert.equal(ms.mergeAnswer({ children: [pr(12)] }, MERGE), "12 -> merge して");
});

// 送らずに置いた印をハブが拾う道具 (pjp hub panel marks の pending。Rust の crate pjp-panel-schema の marks.rs) の試験と同じ見本。片方の決まりだけを
// 変えると、押した印がその段に当たらず、merge の頼みが落ちる
const MERGE_ANSWERS = join(here, "..", "..", "nix", "pkgs", "pjp-tools", "crates", "pjp-panel-schema", "tests", "merge-answer.json");

test("mergeAnswer: 見本 (pjp-panel-schema の tests/merge-answer.json) のどの段も、Rust の step_answer と同じ answer", () => {
  const { cases } = JSON.parse(readFileSync(MERGE_ANSWERS, "utf8"));
  assert.ok(cases.length >= 8, `見本が少ない: ${cases.length}`);
  for (const c of cases) assert.equal(ms.mergeAnswer(c.row, c.step), c.want, c.name);
});

// 要素の木から、tooltip の字を拾う
function tooltips(el) {
  const out = [];
  const walk = (x) => {
    const node = x?.__node;
    if (!node) return;
    for (const [name, arg] of node.calls) if (name === "tooltip") out.push(arg);
    node.kids.forEach(walk);
  };
  walk(el);
  return out;
}

// 木の節を描く panel の写し (init は通さず、workTree が読む欄だけを置く)
function treePanel(data) {
  world({ list: [] });
  const v = panel(data);
  Object.assign(v, {
    tiny: false,
    newMark: () => null,
    hasKids: () => false,
    hs: {},
    ws: {},
    vw: { cur: new Map() },
    sp: { cur: new Map() },
    stepMsg: {},
    sending: null,
    treeCache: null,
  });
  return v;
}

test("木: answer の無い active の merge の段は、作った answer で押せる札になる。ハブが書いた answer はそのまま", () => {
  const sec = {
    type: "work",
    id: "work",
    rows: [
      {
        title: "ハブ",
        children: [
          { id: "E", title: "e", steps: [{ label: "PR", state: "done" }, { label: "merge", state: "active" }], children: [pr("dotfiles#12"), pr("dotfiles#13", "draft")] },
          { id: "F", title: "f", steps: [{ label: "merge", state: "active", answer: "F の PR -> merge する" }], children: [pr("dotfiles#14")] },
          { id: "G", title: "g", steps: [{ label: "merge", state: "active" }], children: [pr("dotfiles#15", "draft")] },
          { id: "H", title: "h", steps: [{ label: "merge", state: "todo" }], children: [pr("dotfiles#16")] },
        ],
      },
    ],
  };
  const v = treePanel({ sections: [sec] });
  const tips = tooltips(v.workTree(sec, "work", C));
  assert.deepEqual(tips.filter((t) => t.startsWith("押すと")), [
    "押すと「dotfiles#12 -> merge して」をハブに送る (送る前に確かめる)",
    "押すと「F の PR -> merge する」をハブに送る (送る前に確かめる)",
  ]);
});

test("木: 作った answer で押した印があれば、段の下に確かめを出す (印の answer は作った字)", () => {
  const sec = { type: "work", id: "work", rows: [{ id: "E", title: "e", steps: [{ label: "merge", state: "active" }], children: [pr("dotfiles#12")] }] };
  const v = treePanel({ sections: [sec] });
  const m = { section: "work", row: "E", label: "merge", answer: "dotfiles#12 -> merge して", at: "", sent: false };
  v.sp.cur.set(["work", "E", "merge", m.answer].join("\u0000"), m);
  const el = v.workTree(sec, "work", C);
  assert.ok(tooltips(el).includes("もう一度押すと、送らずに閉じる"));
  const found = [];
  const walk = (x) => {
    const node = x?.__node;
    if (!node) return;
    for (const k of node.kids) if (typeof k === "string" && k.includes("dotfiles#12 -> merge して")) found.push(k);
    node.kids.forEach(walk);
  };
  walk(el);
  assert.ok(found.some((s) => s.includes("を送る?")), inspect(found));
});

// ---- 木の行の箱 (頭のコメントの「チケット・進み具合・PR の木」の「箱」と、木の行の「題の貼り付け」) ----------------------------------------
// 箱の地・余白・入れ子と、題の貼り付けの位置 (箱の余白を足した高さ)・写しの帯を、偽の要素の呼び出しで見る。色の見え方 (深さごとの明るさ・hover が
// 見えるか) と線のつながりは herdr-app で確かめる。

// 箱の地の色を置いた色 (colors() の treeBox・onHover。C は置かない)
const CB = { ...C, treeBox: "#d7dae00c", onHover: "#d7dae01a" };

// 偽の要素の 1 つの呼び出しの引数 (無ければ undefined)
const callArg = (node, name) => node?.calls.find(([n]) => n === name)?.[1];

// 要素の木から、地に tint を塗った要素 (行の箱・写しの帯) を、外から数えた箱の深さと、最初の子の id とともに拾う
function boxesOf(el, tint) {
  const out = [];
  const walk = (x, depth) => {
    const node = x?.__node;
    if (!node) return;
    const boxed = node.calls.some(([n, a]) => n === "bg" && a === tint);
    if (boxed) out.push({ node, depth, first: callArg(node.kids[0]?.__node, "id") });
    node.kids.forEach((k) => walk(k, depth + (boxed ? 1 : 0)));
  };
  walk(el, 0);
  return out;
}

// 要素の木から、最初の子が id の要素 (行の箱。最初の子は上の段) を探す
function rowBoxOf(el, topId) {
  let hit = null;
  const walk = (x) => {
    const node = x?.__node;
    if (!node || hit) return;
    if (callArg(node.kids[0]?.__node, "id") === topId) {
      hit = node;
      return;
    }
    node.kids.forEach(walk);
  };
  walk(el);
  return hit;
}

// 箱の試験の木: 根 A の下に、段と open の PR を持つ B、済んだ一言だけの C (初めは畳む)、畳めない open の PR を並べる
const boxSec = (last = pr("demo#2")) => ({
  type: "work",
  id: "work",
  rows: [
    {
      id: "A",
      title: "a",
      status: "In Progress",
      children: [
        { id: "B", title: "b", status: "In Progress", steps: [{ label: "x", state: "active" }], children: [pr("demo#1")] },
        { id: "C", title: "c", status: "Done", note: "済んだ" },
        ...(last ? [last] : []),
      ],
    },
  ],
});

test("木の箱: 畳める行 (閉じた行も) は地・角・上下の余白の箱で、子の箱は親の箱の中に入れ子になる。畳めない行は左右の余白だけ", () => {
  const sec = boxSec();
  const v = treePanel({ sections: [sec] });
  const el = v.workTree(sec, "work", CB);
  const boxes = boxesOf(el, CB.treeBox);
  // 同じ深さの箱は、重なりの数 (外から数えた箱の深さ) が同じ
  assert.deepEqual(
    boxes.map((b) => [b.first, b.depth]),
    [
      ["hp-wtr-work-0", 0],
      ["hp-wtr-work-0.0", 1],
      ["hp-wtr-work-0.1", 1],
    ],
  );
  const [a, , c] = boxes.map((b) => b.node);
  for (const [name, want] of [
    ["px", 4],
    ["py", 4],
    ["rounded", 6],
  ])
    assert.equal(callArg(a, name), want, name);
  // 済んだ行 (小さく出す行) の箱は、上下の余白を詰める。閉じた行も箱にする
  assert.equal(callArg(c, "py"), 2);
  assert.ok(!plainKids(el).includes("済んだ"), "C は初めは畳む");
  // 畳めない行 (open の PR) は、地も上下の余白も無く、左右の余白だけ
  const p = rowBoxOf(el, "hp-wtr-work-0.2");
  assert.ok(p, "PR の行の箱がある");
  assert.equal(callArg(p, "px"), 4);
  assert.equal(callArg(p, "py"), undefined);
  assert.equal(callArg(p, "bg"), undefined);
  // 箱の地の色が無い (theme の前景が #rrggbb でなく、hover も色でない) なら、地を塗らずに余白だけ取る
  const bare = v.workTree(sec, "work", { ...CB, treeBox: null });
  assert.equal(callArg(rowBoxOf(bare, "hp-wtr-work-0"), "py"), 4);
  assert.equal(boxesOf(bare, null).length, 0);
});

test("木の箱: 線を引く子の箱は、字下げから箱の左の余白を引いた溝の後ろに置き、子の印の欄が親の ID の頭にそろう", () => {
  const sec = boxSec();
  const v = treePanel({ sections: [sec] });
  const el = v.workTree(sec, "work", CB);
  const g = v.treeGeom();
  const b = rowBoxOf(el, "hp-wtr-work-0.0");
  // 子の箱を包む行: [溝 | 子の箱]。溝の幅 + 子の箱の左の余白 = 字下げ (I)
  let wrap = null;
  const walk = (x) => {
    const node = x?.__node;
    if (!node || wrap) return;
    if (node.kids.some((k) => k?.__node === b)) wrap = node;
    else node.kids.forEach(walk);
  };
  walk(el);
  const gutter = wrap.kids[0].__node;
  assert.equal(callArg(gutter, "w") + callArg(b, "px"), g.I);
  // 段の並び (treePiece) の溝は字下げのまま (段は親の ID の頭にそろう)
  const steps = findById(el, "hp-wsp-work-0.0");
  assert.equal(callArg(steps.kids[0].__node, "w"), g.I);
});

test("木の箱: 最後の子の縦の線は、子の箱の上の余白の分も上へ延ばす (畳めない最後の子は延ばさない)", () => {
  // 印の欄の印 (mark) に描いた線 (absolute の要素)。markId は印の id (畳める行だけが持つ)
  const linesIn = (mark) => mark.kids.map((k) => k?.__node).filter((n) => n && n.calls.some(([name]) => name === "absolute"));
  const lines = (el, markId) => linesIn(findById(el, markId));
  const up = (ls) => ls.filter((n) => typeof callArg(n, "top") === "number" && callArg(n, "top") < 0).map((n) => [callArg(n, "top"), callArg(n, "h")]);
  // 最後の子が済んだ C (小さく出す行。箱の上の余白は 2 px)
  const sec = boxSec(null);
  const v = treePanel({ sections: [sec] });
  const el = v.workTree(sec, "work", CB);
  assert.deepEqual(up(lines(el, "hp-wt-work-0.1")), [[-2, 2]]);
  // 最後でない子 (B) は、溝に親の縦の線を通すので延ばさない
  assert.deepEqual(up(lines(el, "hp-wt-work-0.0")), []);
  // 段を持つ最後の子の箱は 4 px
  const sec2 = { type: "work", id: "work", rows: [{ id: "A", title: "a", status: "In Progress", children: [{ id: "D", title: "d", steps: [{ label: "x", state: "active" }] }] }] };
  const v2 = treePanel({ sections: [sec2] });
  assert.deepEqual(up(lines(v2.workTree(sec2, "work", CB), "hp-wt-work-0.0")), [[-4, 4]]);
  // 畳めない最後の子 (open の PR) は箱の上の余白が無いので延ばさない (角の線は印の上の端から)。印は上の段の頭の印の欄の中
  const sec3 = boxSec();
  const el3 = treePanel({ sections: [sec3] }).workTree(sec3, "work", CB);
  const slot = rowBoxOf(el3, "hp-wtr-work-0.2").kids[0].__node.kids[0].__node;
  const mark = slot.kids[0].__node;
  const ls = linesIn(mark);
  assert.equal(ls.length, 2, "横の線と角の縦の線");
  assert.deepEqual(up(ls), []);
});

test("木の箱: 行の高さと題の貼り付けの控え (上の端・下の端・左の端) に、箱の上下の余白と、子の箱の左の位置を入れる", () => {
  const sec = boxSec();
  const v = treePanel({ sections: [sec] });
  // 測った高さ: 上の段 A 20・B 18・C 14・PR 16、B の段の並び 22
  Object.assign(v.hs, {
    "hp-wtr-work-0": 20,
    "hp-wtr-work-0.0": 18,
    "hp-wsp-work-0.0": 22,
    "hp-wtr-work-0.0.0": 16,
    "hp-wtr-work-0.1": 14,
    "hp-wtr-work-0.2": 16,
  });
  const g = v.treeGeom();
  const pin = { y: 100, x: 0, list: [] };
  v.workTree(sec, "work", CB, pin);
  // B: 4 + 18 + 22 + 8 + 16 + 4 = 72。C (閉じた済んだ行): 2 + 14 + 2 = 18。PR: 16。A: 4 + 20 + (8 + 72) + (8 + 18) + (8 + 16) + 4 = 158
  assert.equal(pin.list.length, 1);
  const [a] = pin.list;
  assert.deepEqual([a.y, a.end, a.h], [100, 258, 20 + 3 * 2 + 1]);
  // 貼り付けるのは開いた畳める行だけ (閉じた C・畳めない PR は無い)
  assert.equal(a.kids.length, 1);
  const [b] = a.kids;
  // B の箱の上の端は、A の箱の上の余白・上の段・間の後ろ
  assert.deepEqual([b.y, b.end], [100 + 4 + 20 + 8, 100 + 4 + 20 + 8 + 72]);
  assert.deepEqual(b.kids, []);
  // 写しの帯: A の箱 (左の端 0。中の B の箱は字下げ I だけ右) と B の箱 (左右の余白 4)。どれも地を塗る
  const clone = b.clone(40, 30);
  const bands = boxesOf(clone, CB.treeBox);
  assert.deepEqual(
    bands.map(({ node, depth }) => [depth, callArg(node, "pl"), callArg(node, "pr")]),
    [
      [0, g.I, 4],
      [1, 4, 4],
    ],
  );
  // 写しの上の段は B の帯の中に置き、押すと写しを貼った所まで送り戻す控え (pin) を持つ
  assert.ok(findById(bands[1].node.kids[0], "hp-wt-work-pin-0.0"), "B の帯の中に写しの印の欄がある");
  // 帯の外の左の空きは、根の行の箱の左の端 (ここでは 0)
  const row = clone.__node.kids[0].__node;
  assert.equal(callArg(row.kids[0].__node, "w"), 0);
});

test("木の箱: 関連の行の箱も同じで、「関連」の字は 1 つ目の関連の行の 1 行目 (箱の上の余白の下) にそろえる", () => {
  const rel = (row) => ({ type: "work", id: "work", rows: [{ id: "A", title: "a", status: "In Progress" }, { ...row, related: true }] });
  const label = (sec) => {
    const v = treePanel({ sections: [sec] });
    return findById(v.workTree(sec, "work", CB), "hp-wrl-work");
  };
  assert.equal(callArg(label(rel({ id: "R", title: "r", status: "In Progress", note: "n" })), "pt"), 4);
  assert.equal(callArg(label(rel({ id: "R", title: "r", status: "Done", note: "n" })), "pt"), 2);
  assert.equal(callArg(label(rel({ id: "R", title: "r", status: "In Progress" })), "pt"), 0);
  // 関連の行の箱も地を塗る
  const sec = rel({ id: "R", title: "r", status: "In Progress", note: "n" });
  const v = treePanel({ sections: [sec] });
  assert.deepEqual(
    boxesOf(v.workTree(sec, "work", CB), CB.treeBox).map((b) => b.first),
    ["hp-wtr-work-1"],
  );
});

test("colors: 木の箱の地は前景の色に不透明度 0c、hover は 1a を付けた色。前景が #rrggbb でなければ theme の hover と raised", () => {
  const v = treePanel({ sections: [] });
  globalThis.__herdr.theme = { foreground: "#eeeeef", raised: "#2c2e31", hover: "#ffffff0e" };
  let c = v.colors();
  assert.equal(c.treeBox, "#eeeeef0c");
  assert.equal(c.onHover, "#eeeeef1a");
  globalThis.__herdr.theme = { foreground: "#eee", raised: "#2c2e31", hover: "#ffffff0e" };
  c = v.colors();
  assert.equal(c.treeBox, "#ffffff0e");
  assert.equal(c.onHover, "#2c2e31");
  globalThis.__herdr.theme = { foreground: "#eee", hover: "rgba(1,2,3,0.1)" };
  assert.equal(v.colors().treeBox, null);
  delete globalThis.__herdr.theme;
});

test("木の箱: 開け閉めのボタン・ID を写すボタン・押せる段の hover は onHover (箱の地の上でも見える)", () => {
  const sec = {
    type: "work",
    id: "work",
    rows: [{ id: "A", title: "a", status: "In Progress", children: [{ id: "TKT-2", title: "b", steps: [{ label: "見る", state: "active", answer: "TKT-2 -> 見た" }], children: [pr("demo#3")] }] }],
  };
  const v = treePanel({ sections: [sec] });
  v.hasKids = () => true;
  v.foldActions = () => [{ verb: "Expand", scope: "all", tip: "t", keys: [], open: true }];
  v.busy = false;
  v.marksOn = () => true;
  const el = v.workTree(sec, "work", CB);
  // hover の関数に渡す style を偽の記録で受け、塗った色を拾う
  const hoverBg = (node) => {
    const f = callArg(node, "hover");
    const got = [];
    const st = new Proxy({}, { get: (_, name) => (...args) => (name === "bg" && got.push(args[0]), st) });
    f(st);
    return got;
  };
  assert.deepEqual(hoverBg(findById(el, "hp-wf-work-0-0")), [CB.onHover]);
  assert.deepEqual(hoverBg(findById(el, "hp-wcp-work-0.0")), [CB.onHover]);
  assert.deepEqual(hoverBg(findById(el, "hp-st-w-work-0.0-0")), [CB.onHover]);
});

// ---- 段の選択肢 (step-choices.js と、木の段の札・箱・送り方。頭のコメントの「段の選択肢」) ----------------------------------------

const sc = await import(pathToFileURL(join(modDir, "step-choices.js")).href);
const APPLY = [
  { label: "apply-all", answer: "/pjp-dotfiles-apply-all" },
  { label: "apply-single", answer: "/pjp-dotfiles-apply-single local" },
  { label: "apply済み", answer: "TKT-1 dotfiles の反映 -> 当てた" },
];
const APPLY_FORMATTED = [
  { label: "apply-all", answer: "/pjp-dotfiles-apply-all" },
  { label: "apply-single (local)", answer: "/pjp-dotfiles-apply-single local" },
  { label: "apply済み", answer: "TKT-1 dotfiles の反映 -> 当てた" },
];
const APPLY_ANSWERS = APPLY.map((x) => x.answer);

test("formatChoiceLabel: 素の apply-single で対象マシン引数があるときだけ apply-single (<target>) に補完する", () => {
  assert.equal(sc.formatChoiceLabel("apply-single", "/pjp-dotfiles-apply-single local"), "apply-single (local)");
  assert.equal(sc.formatChoiceLabel("apply-single", "/pjp-dotfiles-apply-single example-wsl"), "apply-single (example-wsl)");
  assert.equal(sc.formatChoiceLabel("  apply-single  ", "  /pjp-dotfiles-apply-single   dev-vm  "), "apply-single (dev-vm)");
  // 引数なしの apply-single はそのまま
  assert.equal(sc.formatChoiceLabel("apply-single", "/pjp-dotfiles-apply-single"), "apply-single");
  assert.equal(sc.formatChoiceLabel("apply-single", "/pjp-dotfiles-apply-single   "), "apply-single");
  // 既に対象が付いている場合は二重にしない
  assert.equal(sc.formatChoiceLabel("apply-single (local)", "/pjp-dotfiles-apply-single local"), "apply-single (local)");
  assert.equal(sc.formatChoiceLabel("apply-single (example-wsl)", "/pjp-dotfiles-apply-single example-wsl"), "apply-single (example-wsl)");
  // ほかのラベル・ほかのコマンド・オプション風引数・複数引数は変えない
  assert.equal(sc.formatChoiceLabel("apply-all", "/pjp-dotfiles-apply-all"), "apply-all");
  assert.equal(sc.formatChoiceLabel("1 台だけ", "/pjp-dotfiles-apply-single local"), "1 台だけ");
  assert.equal(sc.formatChoiceLabel("apply-single", "/pjp-dotfiles-apply-all"), "apply-single");
  assert.equal(sc.formatChoiceLabel("apply-single", "/pjp-dotfiles-apply-single-x local"), "apply-single");
  assert.equal(sc.formatChoiceLabel("apply-single", "/pjp-dotfiles-apply-single --dry-run"), "apply-single");
  assert.equal(sc.formatChoiceLabel("apply-single", "/pjp-dotfiles-apply-single local extra"), "apply-single");
  assert.equal(sc.formatChoiceLabel("apply-single", "TKT-1 -> 当てた"), "apply-single");
  assert.equal(sc.formatChoiceLabel(null, "/pjp-dotfiles-apply-single local"), "");
  assert.equal(sc.formatChoiceLabel("apply-single", null), "apply-single");
});

test("choicesOf: label と answer が押せる 1 行の字の要素だけを並びのまま。label は前後の空白を除いて補完し、同じ answer の 2 つ目は捨てる", () => {
  assert.deepEqual(sc.choicesOf(APPLY), APPLY_FORMATTED);
  // 既に括弧付きで書かれた場合と引数なしの場合もそのまま通る
  assert.deepEqual(
    sc.choicesOf([
      { label: "apply-single (local)", answer: "/pjp-dotfiles-apply-single local" },
      { label: "apply-single", answer: "/pjp-dotfiles-apply-single" },
    ]),
    [
      { label: "apply-single (local)", answer: "/pjp-dotfiles-apply-single local" },
      { label: "apply-single", answer: "/pjp-dotfiles-apply-single" },
    ],
  );
  const raw = [
    { label: " a ", answer: "x -> a" },
    { label: "", answer: "x -> b" },
    { label: "  ", answer: "x -> c" },
    { label: "d", answer: "" },
    { label: "e", answer: "x\ny" },
    { label: "f\nf", answer: "x -> f" },
    { label: 1, answer: "x -> g" },
    null,
    "h",
    { label: "a2", answer: "x -> a" },
    { label: "i", answer: "x -> i" },
  ];
  assert.deepEqual(sc.choicesOf(raw), [
    { label: "a", answer: "x -> a" },
    { label: "i", answer: "x -> i" },
  ]);
});

test("choicesOf: 配列でない・押せる要素が無いなら null", () => {
  for (const v of [undefined, null, "a", {}, [], [{ label: "", answer: "" }], [null]]) assert.equal(sc.choicesOf(v), null, inspect(v));
});

test("answerOf: 空白だけ・改行・制御文字・行と段落の区切りを含む字と、字でない値は null", () => {
  assert.equal(sc.answerOf("/pjp-dotfiles-apply-all"), "/pjp-dotfiles-apply-all");
  const bad = ["", "  ", "a\nb", "a\rb", "a\tb", "a\u0000", "a\u007f", "a\u0085", `a${String.fromCharCode(0x2028)}`, `a${String.fromCharCode(0x2029)}`, 1, null, undefined];
  for (const v of bad) assert.equal(sc.answerOf(v), null, inspect(v));
});

test("choiceSig: 頭に \\u0001 を置いて並べ、answer の字 (制御文字を含まない) と重ならない", () => {
  const sig = sc.choiceSig(["a", "b"]);
  assert.equal(sig, "\u0001a\u0001b");
  assert.equal(sc.answerOf(sig), null);
  assert.notEqual(sc.choiceSig(["a", "b"]), sc.choiceSig(["b", "a"]));
});

test("readChoiceMark: 選ぶ前 (answer が空) と送った後を読み、形の違う印は null", () => {
  const choices = APPLY_ANSWERS;
  assert.deepEqual(sc.readChoiceMark({ answer: "", choices, choice: "", sent: false }), { answer: "", choices, choice: "", sent: false });
  assert.deepEqual(sc.readChoiceMark({ answer: choices[0], choices, choice: "apply-all", sent: true }), { answer: choices[0], choices, choice: "apply-all", sent: true });
  // 空の answer で sent が true は、送っていないとみる
  assert.deepEqual(sc.readChoiceMark({ answer: "", choices, sent: true }), { answer: "", choices, choice: "", sent: false });
  // 送っていない印に answer があっても、選んでいないとみる (ハブは拾わない)
  assert.deepEqual(sc.readChoiceMark({ answer: choices[1], choices, sent: false }), { answer: "", choices, choice: "", sent: false });
  const bads = [
    { answer: "", choices: [] },
    { answer: "", choices: "x" },
    { answer: "", choices: ["a", "a"] },
    { answer: "", choices: ["a", ""] },
    { answer: "z", choices: ["a"], sent: true },
    { answer: null, choices: ["a"] },
    null,
  ];
  for (const bad of bads) assert.equal(sc.readChoiceMark(bad), null, inspect(bad));
});

// 要素の木から、字の子 (TextView でない素の字) を拾う
function plainKids(el) {
  const out = [];
  const walk = (x) => {
    const node = x?.__node;
    if (!node) return;
    for (const k of node.kids) if (typeof k === "string") out.push(k);
    node.kids.forEach(walk);
  };
  walk(el);
  return out;
}

const applySec = (step) => ({ type: "work", id: "work", rows: [{ id: "E", title: "e", steps: [{ label: "PR", state: "done" }, step] }] });
const applyKey = () => ["work", "E", "当てる", sc.choiceSig(APPLY_ANSWERS)].join("\u0000");
const openMark = () => ({ section: "work", row: "E", label: "当てる", answer: "", choices: APPLY_ANSWERS, choice: "", at: "", sent: false });
// 印の控えを書いたことにする (ファイルには書かない)
const applyOp = (book, op) => {
  const next = op(book.cur);
  if (next) book.cur = next;
};

test("木: choices のある段は押せる札で、ヒントに選択肢の label を並べる。choices が answer より先で、merge の段にも answer を作らない", () => {
  const sec = {
    type: "work",
    id: "work",
    rows: [
      { id: "E", title: "e", steps: [{ label: "当てる", state: "active", choices: APPLY, answer: "E -> 当てた" }] },
      { id: "F", title: "f", steps: [{ label: "merge", state: "active", choices: [{ label: "今", answer: "F -> merge して" }] }], children: [pr("dotfiles#20")] },
      { id: "G", title: "g", steps: [{ label: "当てる", state: "active", choices: [{ label: "", answer: "" }], answer: "G -> 当てた" }] },
    ],
  };
  const v = treePanel({ sections: [sec] });
  const tips = tooltips(v.workTree(sec, "work", C)).filter((t) => t.startsWith("押すと"));
  assert.deepEqual(tips, [
    "押すと選択肢 (apply-all・apply-single (local)・apply済み) を出す (選ぶとハブに送る)",
    "押すと選択肢 (今) を出す (選ぶとハブに送る)",
    // 押せる選択肢の無い choices は無いものとみて、answer で押せる
    "押すと「G -> 当てた」をハブに送る (送る前に確かめる)",
  ]);
});

test("木: choices の段を押すと、answer が空の字で choices を持つ印を書き、もう一度押すと外す", () => {
  const v = treePanel({ sections: [applySec({ label: "当てる", state: "active", choices: APPLY })] });
  v.commitMarks = applyOp;
  const cx = fakeCx();
  const info = { section: "work", row: "E", label: "当てる", answer: null, choices: APPLY_ANSWERS };
  v.pressStep(info, cx);
  const m = v.sp.cur.get(applyKey());
  assert.equal(m.answer, "");
  assert.deepEqual(m.choices, APPLY_ANSWERS);
  assert.equal(m.sent, false);
  assert.equal(m.choice, "");
  v.pressStep(info, cx);
  assert.equal(v.sp.cur.size, 0);
});

test("木: choices の段の印があれば、段の下に選択肢と「入力欄」の組 (ヒント付き) と「やめる」の箱を出す", () => {
  const sec = applySec({ label: "当てる", state: "active", choices: APPLY });
  const v = treePanel({ sections: [sec] });
  v.busy = false;
  v.sp.cur.set(applyKey(), openMark());
  const el = v.workTree(sec, "work", C);
  const t = plainKids(el);
  assert.ok(t.includes("当てる: 選んでハブに送る"), inspect(t));
  for (const x of ["apply-all", "apply-single (local)", "apply済み", "入力欄", "やめる"]) assert.ok(t.includes(x), x);
  // 各選択肢は送信ボタンと「入力欄」ボタンを flex_none の組に束ねて分断を防ぐ
  for (let i = 0; i < APPLY_FORMATTED.length; i++) {
    const pair = findById(el, `hp-spg-w-work-0-1-${i}`);
    assert.ok(pair, `組 hp-spg-w-work-0-1-${i} がある`);
    assert.ok(pair.calls.some(([name]) => name === "flex_none"), "組が flex_none");
    assert.equal(callArg(pair.kids[0]?.__node, "id"), `hp-spo-w-work-0-1-${i}`);
    assert.equal(callArg(pair.kids[1]?.__node, "id"), `hp-spop-w-work-0-1-${i}`);
    assert.deepEqual(pair.kids[0].__node.kids, [APPLY_FORMATTED[i].label]);
    assert.deepEqual(pair.kids[1].__node.kids, ["入力欄"]);
  }
  const tips = tooltips(el);
  assert.ok(tips.includes("もう一度押すと、選ばずに閉じる"));
  for (const x of APPLY) {
    assert.ok(tips.includes(`「${x.answer}」を送る`), x.answer);
    assert.ok(tips.includes(`「${x.answer}」を入力欄に入れる (Enter は押さない)`), x.answer);
  }
});

test("木: 選択肢を押すと、その answer を送り、印に answer と choice を書いて sent にする。送った印は「送った」の 1 行", async () => {
  const sec = applySec({ label: "当てる", state: "active", choices: APPLY });
  const v = treePanel({ sections: [sec] });
  const pk = applyKey();
  v.busy = false;
  v.sp.cur.set(pk, openMark());
  const sent = [];
  v.sendToTerminal = async (text) => {
    sent.push(text);
    return { ok: true, term: "t1" };
  };
  v.stageMarks = applyOp;
  v.writeMarks = async () => true;
  const cx = fakeCx();
  // 選択肢に無い answer は送らない
  v.sendStep(pk, cx, { label: "x", answer: "/other" });
  await cx.done();
  assert.deepEqual(sent, []);
  v.sendStep(pk, cx, APPLY[0]);
  await cx.done();
  assert.deepEqual(sent, ["/pjp-dotfiles-apply-all"]);
  const m = v.sp.cur.get(pk);
  assert.equal(m.sent, true);
  assert.equal(m.answer, "/pjp-dotfiles-apply-all");
  assert.equal(m.choice, "apply-all");
  assert.equal(v.busy, false);
  const el = v.workTree(sec, "work", C);
  assert.ok(plainKids(el).includes("✓ 「apply-all」を送った (/pjp-dotfiles-apply-all)"), inspect(plainKids(el)));
  // 送った段は押せない (ヒントだけ)
  assert.ok(tooltips(el).includes("送った (ハブが段を進めるまで、下に「送った」と出す)"));
});

test("木: 選択肢を送れなければ、箱にわけを出し、印は answer が空の字・sent が false のまま", async () => {
  const v = treePanel({ sections: [applySec({ label: "当てる", state: "active", choices: APPLY })] });
  const pk = applyKey();
  v.busy = false;
  v.sp.cur.set(pk, openMark());
  v.sendToTerminal = async () => ({ ok: false, msg: "端末 t1 が確かめの画面で止まっている (blocked)。端末で答えてから送る" });
  const cx = fakeCx();
  v.sendStep(pk, cx, APPLY[1]);
  await cx.done();
  const m = v.sp.cur.get(pk);
  assert.equal(m.sent, false);
  assert.equal(m.answer, "");
  assert.match(v.stepMsg[pk], /blocked/);
});

// findById の返した生の node から on_click を拾う
const nodeClick = (node) => node?.calls.find(([n]) => n === "on_click")?.[1];

test("pressBox: 「入力欄に入れる」「送る」「やめる」を順に並べ、押下で pasteToInput を呼び、成功時に印を外して箱を閉じ status を出す", async () => {
  const ans = "dotfiles#12 -> merge して";
  const sec = { type: "work", id: "work", rows: [{ id: "E", title: "e", steps: [{ label: "merge", state: "active" }], children: [pr("dotfiles#12")] }] };
  const v = treePanel({ sections: [sec] });
  v.busy = false;
  const pk = ["work", "E", "merge", ans].join("\u0000");
  v.sp.cur.set(pk, { section: "work", row: "E", label: "merge", answer: ans, at: "", sent: false });
  const el = v.workTree(sec, "work", C);
  const ids = idsOf(el);
  const at = ["hp-spp-w-work-0-0", "hp-sps-w-work-0-0", "hp-spc-w-work-0-0"].map((id) => ids.indexOf(id));
  assert.ok(at[0] >= 0 && at[0] < at[1] && at[1] < at[2], inspect(at));
  const pasteBtn = findById(el, "hp-spp-w-work-0-0");
  assert.deepEqual(pasteBtn.kids, ["入力欄に入れる"]);
  assert.ok(tooltips(el).includes(`「${ans}」を入力欄に入れる (Enter は押さない)`));

  // pasteToInput 実行中に busy・sending が立ち二重実行と他ボタンを防ぎ、成功時に印が外れて箱が閉じる
  let release;
  const pasted = [];
  let writeCalls = 0;
  v.sendToTerminal = async () => {
    throw new Error("sendToTerminal は呼ばれない");
  };
  v.pasteToInput = async (text) => {
    pasted.push(text);
    await new Promise((r) => {
      release = r;
    });
    return { ok: true, term: "t1" };
  };
  v.stageMarks = applyOp;
  v.writeMarks = async () => {
    writeCalls++;
    return true;
  };
  const cx = fakeCx();
  // ダブルクリック 2 回目は無視
  nodeClick(pasteBtn)({ click_count: 2 }, cx);
  assert.equal(v.busy, false);
  assert.deepEqual(pasted, []);

  nodeClick(pasteBtn)({ click_count: 1 }, cx);
  assert.equal(v.busy, true);
  assert.equal(v.sending, pk);
  assert.equal(v.stepMsg[pk], "入れています…");
  // 実行中はボタンが押せず、二重実行も無視される
  const busyEl = v.workTree(sec, "work", C);
  assert.equal(nodeClick(findById(busyEl, "hp-spp-w-work-0-0")), undefined);
  assert.equal(nodeClick(findById(busyEl, "hp-sps-w-work-0-0")), undefined);
  assert.equal(nodeClick(findById(busyEl, "hp-spc-w-work-0-0")), undefined);
  assert.ok(tooltips(busyEl).includes("入れています…"));
  v.pasteStep(pk, cx);
  v.sendStep(pk, cx);

  // spawn の先頭まで進めてから pasteToInput を完了させる
  await Promise.resolve();
  release();
  await cx.done();

  assert.deepEqual(pasted, [ans]);
  assert.equal(writeCalls, 1);
  assert.equal(v.sp.cur.has(pk), false);
  assert.equal(v.stepMsg[pk], undefined);
  assert.equal(v.status, "t1 の入力欄に入れた。Enter で送る");
  assert.equal(v.busy, false);
  assert.equal(v.sending, null);
  assert.equal(findById(v.workTree(sec, "work", C), "hp-sp-w-work-0-0"), null);
});

test("pressBox: 入力欄に入れるのが失敗・例外のときは印と箱を残し、エラー理由を箱内に出す (writeMarks 失敗時も理由を出す)", async () => {
  const ans = "TKT-1 確認 -> 確かめた";
  const sec = { type: "work", id: "work", rows: [{ id: "E", title: "e", steps: [{ label: "確かめ", state: "active", answer: ans }] }] };
  const pk = ["work", "E", "確かめ", ans].join("\u0000");

  // 1) pasteToInput が ok: false (blocked 等)
  const v = treePanel({ sections: [sec] });
  v.busy = false;
  v.sp.cur.set(pk, { section: "work", row: "E", label: "確かめ", answer: ans, at: "", sent: false });
  v.pasteToInput = async () => ({ ok: false, term: "t1", msg: "端末 t1 が確かめの画面で止まっている (blocked)。端末で答えてから送る" });
  const cx = fakeCx();
  v.pasteStep(pk, cx);
  await cx.done();
  assert.equal(v.sp.cur.get(pk)?.sent, false);
  assert.equal(v.status, "");
  assert.match(v.stepMsg[pk], /blocked/);
  assert.ok(plainKids(v.workTree(sec, "work", C)).some((s) => s.includes("blocked")));
  assert.equal(v.busy, false);
  assert.equal(v.sending, null);

  // 2) pasteToInput が例外を投げたとき
  v.pasteToInput = async () => {
    throw new Error("hc boom");
  };
  const cx2 = fakeCx();
  v.pasteStep(pk, cx2);
  await cx2.done();
  assert.equal(v.sp.cur.get(pk)?.sent, false);
  assert.match(v.stepMsg[pk], /止まった: Error: hc boom/);
  assert.equal(v.busy, false);
  assert.equal(v.sending, null);

  // 3) pasteToInput 成功後に writeMarks が失敗 (印を外せない)
  v.pasteToInput = async () => ({ ok: true, term: "t1" });
  v.stageMarks = applyOp;
  v.writeMarks = async () => {
    v.sp.cur.set(pk, { section: "work", row: "E", label: "確かめ", answer: ans, at: "", sent: false });
    return false;
  };
  const cx3 = fakeCx();
  v.pasteStep(pk, cx3);
  await cx3.done();
  assert.equal(v.status, "t1 の入力欄に入れた。Enter で送る");
  assert.equal(v.stepMsg[pk], "t1 の入力欄に入れたが、押した印を外せない");
  assert.equal(v.sp.cur.has(pk), true);
});

test("pressBox: 本物の pasteToInput 経由でクリップボード→focus→terminal.paste し、blocked なら貼らずに止める", async () => {
  const ans = "dotfiles#12 -> merge して";
  const sec = { type: "work", id: "work", rows: [{ id: "E", title: "e", steps: [{ label: "merge", state: "active" }], children: [pr("dotfiles#12")] }] };
  const pk = ["work", "E", "merge", ans].join("\u0000");

  // 成功経路: hc get idle -> write_to_clipboard -> read_from_clipboard -> pane.focus + terminal.paste
  const w1 = world({ list: [] });
  const hcCalls = [];
  w1.hc = async (args) => {
    hcCalls.push(args);
    return { code: 0, stdout: JSON.stringify({ status: { state: "idle" } }), stderr: "" };
  };
  const v1 = panel({ sections: [sec] });
  Object.assign(v1, { tiny: false, newMark: () => null, hasKids: () => false, hs: {}, ws: {}, vw: { cur: new Map() }, sp: { cur: new Map() }, stepMsg: {}, sending: null, busy: false, treeCache: null });
  v1.sp.cur.set(pk, { section: "work", row: "E", label: "merge", answer: ans, at: "", sent: false });
  v1.stageMarks = applyOp;
  v1.writeMarks = async () => true;
  let clip = "";
  const cx1 = fakeCx();
  cx1.write_to_clipboard = (t) => {
    clip = t;
  };
  cx1.read_from_clipboard = () => clip;
  v1.pasteStep(pk, cx1);
  await cx1.done();
  assert.deepEqual(hcCalls, [["get", "t1", "--json"]]);
  assert.equal(clip, ans);
  assert.deepEqual(w1.ran, [
    ["pane.focus", { terminal: "t1" }],
    ["terminal.paste", undefined],
  ]);
  assert.equal(v1.sp.cur.has(pk), false);
  assert.equal(v1.status, "t1 の入力欄に入れた。Enter で送る");

  // blocked 経路: クリップボードもフォーカスも触らず箱内にエラーを残す
  const w2 = world({ list: [] });
  w2.hc = async () => ({ code: 0, stdout: JSON.stringify({ status: { state: "blocked" } }), stderr: "" });
  const v2 = panel({ sections: [sec] });
  Object.assign(v2, { tiny: false, newMark: () => null, hasKids: () => false, hs: {}, ws: {}, vw: { cur: new Map() }, sp: { cur: new Map() }, stepMsg: {}, sending: null, busy: false, treeCache: null });
  v2.sp.cur.set(pk, { section: "work", row: "E", label: "merge", answer: ans, at: "", sent: false });
  let touchedClip = false;
  const cx2 = fakeCx();
  cx2.write_to_clipboard = () => {
    touchedClip = true;
  };
  cx2.read_from_clipboard = () => "";
  v2.pasteStep(pk, cx2);
  await cx2.done();
  assert.equal(touchedClip, false);
  assert.deepEqual(w2.ran, []);
  assert.equal(v2.sp.cur.get(pk)?.sent, false);
  assert.match(v2.stepMsg[pk], /blocked/);
});

test("choiceBox: 各選択肢の「入力欄」ボタンで pasteToInput(ch.answer) を呼び、成功時は印を外して箱を閉じ、失敗時は箱と印を残す", async () => {
  const sec = applySec({ label: "当てる", state: "active", choices: APPLY });
  const pk = applyKey();
  const v = treePanel({ sections: [sec] });
  v.busy = false;
  v.sp.cur.set(pk, openMark());
  const pasted = [];
  v.pasteToInput = async (text) => {
    pasted.push(text);
    return { ok: true, term: "t1" };
  };
  v.stageMarks = applyOp;
  v.writeMarks = async () => true;

  // 選択肢に無い answer は無視
  const cx0 = fakeCx();
  v.pasteStep(pk, cx0, { label: "x", answer: "/other" });
  await cx0.done();
  assert.deepEqual(pasted, []);

  // 2 番目 (apply-single (local)) の「入力欄」ボタンをクリック
  const el = v.workTree(sec, "work", C);
  const pasteBtn = findById(el, "hp-spop-w-work-0-1-1");
  assert.ok(pasteBtn, "2 番目の「入力欄」ボタンがある");
  const cx1 = fakeCx();
  nodeClick(pasteBtn)({ click_count: 1 }, cx1);
  await cx1.done();
  assert.deepEqual(pasted, ["/pjp-dotfiles-apply-single local"]);
  assert.equal(v.sp.cur.has(pk), false);
  assert.equal(v.status, "t1 の入力欄に入れた。Enter で送る");
  assert.equal(findById(v.workTree(sec, "work", C), "hp-sp-w-work-0-1"), null);

  // 失敗時は箱と印を残しエラーを出す
  v.status = "";
  v.sp.cur.set(pk, openMark());
  v.pasteToInput = async () => ({ ok: false, term: "t1", msg: "端末 t1 が確かめの画面で止まっている (blocked)。端末で答えてから送る" });
  const cx2 = fakeCx();
  v.pasteStep(pk, cx2, APPLY_FORMATTED[0]);
  await cx2.done();
  assert.equal(v.sp.cur.get(pk)?.sent, false);
  assert.equal(v.sp.cur.get(pk)?.answer, "");
  assert.equal(v.status, "");
  assert.match(v.stepMsg[pk], /blocked/);

  // busy 中は送信ボタンも入力欄ボタンも押せない
  v.busy = true;
  const busyEl = v.workTree(sec, "work", C);
  assert.equal(nodeClick(findById(busyEl, "hp-spo-w-work-0-1-0")), undefined);
  assert.equal(nodeClick(findById(busyEl, "hp-spop-w-work-0-1-0")), undefined);
  const beforeCount = pasted.length;
  const cx3 = fakeCx();
  v.pasteStep(pk, cx3, APPLY_FORMATTED[0]);
  await cx3.done();
  assert.equal(pasted.length, beforeCount);
});

// ---- 送った後の確かめ (send-check.js と sendToTerminal。頭のコメントの「答えの送り方」の「送った後の確かめ」) ---------------------------------

const sk = await import(pathToFileURL(join(modDir, "send-check.js")).href);
// pjp child send・report (Rust の deliver.rs) の試験と同じ見本
const COMPOSER = join(here, "..", "..", "nix", "pkgs", "pjp-tools", "crates", "pjp-hc-child", "src", "deliver", "composer.json");

test("composerHolds: 見本 (deliver/composer.json) のどの画面も、Rust の composer と同じ答え", () => {
  const { cases } = JSON.parse(readFileSync(COMPOSER, "utf8"));
  assert.ok(cases.length >= 10, `見本が少ない: ${cases.length}`);
  for (const c of cases) assert.equal(sk.composerHolds(c.screen.join("\n"), c.text), c.want, c.name);
});

test("send-check の数: 見本 (deliver/composer.json) の limits と同じ (Rust の deliver.rs と同じ値)", () => {
  const { limits } = JSON.parse(readFileSync(COMPOSER, "utf8"));
  assert.deepEqual(
    { tail_chars: sk.TAIL_CHARS, long_chars: sk.LONG_CHARS, max_enters: sk.MAX_ENTERS, settle_ms: sk.SETTLE_MS, after_enter_ms: sk.AFTER_ENTER_MS },
    limits,
  );
});

test("composerHolds: CRLF の画面と空の画面", () => {
  assert.equal(sk.composerHolds("❯ 見本の文\r\n───\r\n", "見本の文"), "holds");
  assert.equal(sk.composerHolds("", "見本の文"), "missing");
});

test("startedOf: hc send の返りの started を読み、読めなければ null", () => {
  assert.equal(sk.startedOf('{"started":true,"status":"idle","turn":3}'), true);
  assert.equal(sk.startedOf('{"started":false,"turn":3}'), false);
  for (const s of ['{"started":null,"turn":0}', "", "x", "{}"]) assert.equal(sk.startedOf(s), null, s);
});

const BOX_STUCK = "› 前の文\n\n› [Pasted Content 1001 chars]\n\n  model-x default · ~\work\demo";
const BOX_CLEAR = "› 送った文の終わり\n\n• Working (0s • esc to interrupt)\n\n› Ask Codex to do anything\n\n  model-x default";
const LONG = `${"見本の長い文です。".repeat(30)}送った文の終わり`;

// 偽の hc: send は sendReply、get は state の端末、read は screens を Enter を押した回数で選んで返す (最後を繰り返す)。打った引数を控える
function fakeHc({ screens, state = "idle", sendReply = '{"started":false,"status":"idle","turn":3}', getCode = 0 }) {
  const h = { calls: [], enters: 0 };
  h.run = async (args) => {
    h.calls.push(args);
    const [sub] = args;
    if (sub === "send") return { code: 0, stdout: sendReply, stderr: "" };
    if (sub === "get") {
      if (getCode !== 0) return { code: getCode, stdout: "", stderr: '{"error":{"kind":"not_found","message":"no t1"}}' };
      return { code: 0, stdout: JSON.stringify({ address: "t1", state: "live", status: { app: "codex", state } }), stderr: "" };
    }
    if (sub === "read") return { code: 0, stdout: JSON.stringify({ text: screens[Math.min(h.enters, screens.length - 1)], complete: true }), stderr: "" };
    if (sub === "keys") {
      h.enters++;
      return { code: 0, stdout: '{"status":"idle","turn":3}', stderr: "" };
    }
    return { code: 1, stdout: "", stderr: "知らない hc" };
  };
  h.subs = () => h.calls.map((a) => a[0]);
  return h;
}

test("confirmSent: 入力欄に残っていれば Enter を 1 回押し、見直して受け取られたとみる (文は送り直さない)", async () => {
  const h = fakeHc({ screens: [BOX_STUCK, BOX_CLEAR] });
  const slept = [];
  let renews = 0;
  const c = await sk.confirmSent({ term: "t1", text: LONG, hcRun: h.run, sleep: async (ms) => slept.push(ms), renew: () => renews++ });
  assert.deepEqual(c, { after: "taken", enters: 1, why: "" });
  assert.deepEqual(h.subs(), ["get", "read", "keys", "get", "read"]);
  assert.deepEqual(h.calls[2], ["keys", "--json", "t1", "enter"]);
  assert.deepEqual(h.calls[1], ["read", "t1", "--lines", "0", "--json"]);
  assert.deepEqual(slept, [sk.SETTLE_MS, sk.AFTER_ENTER_MS]);
  // hc を打つ前に、送っている印を延ばす
  assert.equal(renews, 5);
});

test("confirmSent: MAX_ENTERS 回押しても残っていれば stuck", async () => {
  const h = fakeHc({ screens: [BOX_STUCK] });
  const c = await sk.confirmSent({ term: "t1", text: LONG, hcRun: h.run, sleep: async () => {} });
  assert.deepEqual(c, { after: "stuck", enters: sk.MAX_ENTERS, why: "" });
  assert.equal(h.subs().filter((s) => s === "keys").length, 2);
});

test("confirmSent: 確かめの画面 (blocked) では画面も読まず、Enter を押さない", async () => {
  const h = fakeHc({ screens: [BOX_STUCK], state: "blocked" });
  const c = await sk.confirmSent({ term: "t1", text: LONG, hcRun: h.run, sleep: async () => {} });
  assert.deepEqual(c, { after: "blocked", enters: 0, why: "" });
  assert.deepEqual(h.subs(), ["get"]);
});

test("confirmSent: 入力欄が見つからない・端末が無くなったなら、確かめられないとだけ返す", async () => {
  let h = fakeHc({ screens: ["PS C:\work> echo hi\nhi"] });
  let c = await sk.confirmSent({ term: "t1", text: "echo hi", hcRun: h.run, sleep: async () => {} });
  assert.equal(c.after, "unknown");
  assert.match(c.why, /入力欄/);
  h = fakeHc({ screens: [BOX_STUCK], getCode: 3 });
  c = await sk.confirmSent({ term: "t1", text: LONG, hcRun: h.run, sleep: async () => {} });
  assert.deepEqual(c, { after: "unknown", enters: 0, why: "端末が無くなった" });
  assert.equal(h.subs().includes("keys"), false);
});

// sendToTerminal を、偽の hc を置いた世界で打つ
function sendPanel(h) {
  const w = world({ list: [] });
  w.hc = h.run;
  return panel({});
}

test("sendToTerminal: 送った文が入力欄に残れば Enter を入れ直し、送れたことにして、入れ直したことを添える", async () => {
  const h = fakeHc({ screens: [BOX_STUCK, BOX_CLEAR] });
  const v = sendPanel(h);
  const res = await v.sendToTerminal(LONG, fakeCx(), () => {});
  assert.equal(res.ok, true);
  assert.equal(res.warn, false);
  assert.match(res.note, /Enter を 1 回入れ直した/);
  assert.deepEqual(h.calls[0], ["send", "--", "t1", LONG]);
  assert.equal(h.subs().filter((s) => s === "send").length, 1);
});

test("sendToTerminal: 入れ直しても残れば送れなかったことにし、送り直さないよう出す", async () => {
  const h = fakeHc({ screens: [BOX_STUCK] });
  const v = sendPanel(h);
  const res = await v.sendToTerminal(LONG, fakeCx(), () => {});
  assert.equal(res.ok, false);
  assert.match(res.msg, /入力欄に送った文が残っている \(Enter を 2 回入れ直しても送られない\)/);
  assert.match(res.msg, /送り直さない/);
  assert.equal(h.subs().filter((s) => s === "send").length, 1);
});

test("sendToTerminal: 入力欄が空なら何も添えない。動き出さずに確かめられなければ warn", async () => {
  let v = sendPanel(fakeHc({ screens: [BOX_CLEAR], sendReply: '{"started":true,"status":"idle","turn":3}' }));
  assert.deepEqual(await v.sendToTerminal("送った文の終わり", fakeCx(), () => {}), { ok: true, term: "t1", note: "", warn: false });
  v = sendPanel(fakeHc({ screens: ["何も無い画面"] }));
  const res = await v.sendToTerminal("続けて", fakeCx(), () => {});
  assert.equal(res.ok, true);
  assert.equal(res.warn, true);
  assert.match(res.note, /確かめられない/);
});

// ---- 外部タスク (work-task.js と workTree。頭のコメントの「外部タスク」) ------------------------------------------------------

const wt = await import(pathToFileURL(join(modDir, "work-task.js")).href);

test("normalizeKind: task・issue を task に正規化し、空は ticket、知らない値は item", () => {
  assert.equal(wt.normalizeKind(undefined), "ticket");
  assert.equal(wt.normalizeKind(null), "ticket");
  assert.equal(wt.normalizeKind(""), "ticket");
  assert.equal(wt.normalizeKind("  "), "ticket");
  assert.equal(wt.normalizeKind("ticket"), "ticket");
  assert.equal(wt.normalizeKind("TICKET"), "ticket");
  assert.equal(wt.normalizeKind("pr"), "pr");
  assert.equal(wt.normalizeKind("PR"), "pr");
  assert.equal(wt.normalizeKind("task"), "task");
  assert.equal(wt.normalizeKind("TASK"), "task");
  assert.equal(wt.normalizeKind("issue"), "task");
  assert.equal(wt.normalizeKind(" Issue "), "task");
  assert.equal(wt.normalizeKind("item"), "item");
  assert.equal(wt.normalizeKind("epic"), "item");
  assert.equal(wt.normalizeKind(123), "item");
});

test("taskStatusOf: status を優先し、空なら state にフォールバックする", () => {
  assert.equal(wt.taskStatusOf({ status: "In Progress", state: "open" }), "In Progress");
  assert.equal(wt.taskStatusOf({ status: "  ", state: "open" }), "open");
  assert.equal(wt.taskStatusOf({ state: " closed " }), "closed");
  assert.equal(wt.taskStatusOf({}), "");
  assert.equal(wt.taskStatusOf(null), "");
});

test("taskStatusColor: 拡張色マップを大小文字無視で引き、知らない値や prototype 名は muted", () => {
  assert.equal(wt.taskStatusColor("open"), "ok");
  assert.equal(wt.taskStatusColor("OPEN"), "ok");
  for (const s of ["in progress", "doing", "active", "working", "in_progress"]) assert.equal(wt.taskStatusColor(s), "working", s);
  for (const s of ["in review", "review", "in_review"]) assert.equal(wt.taskStatusColor(s), "accent", s);
  for (const s of ["todo", "to do", "backlog", "triage", "pending", "planned", "new"]) assert.equal(wt.taskStatusColor(s), "muted", s);
  for (const s of ["done", "closed", "completed", "resolved", "fixed", "merged"]) assert.equal(wt.taskStatusColor(s), "ok", s);
  for (const s of ["canceled", "cancelled", "wontfix", "won't fix", "not planned", "not_planned", "duplicate"]) assert.equal(wt.taskStatusColor(s), "dim", s);
  for (const s of ["blocked", "on hold", "on_hold"]) assert.equal(wt.taskStatusColor(s), "blocked", s);
  for (const s of ["対応中", "確認待ち", "custom", "", "constructor", "toString", "__proto__"]) assert.equal(wt.taskStatusColor(s), "muted", s);
});

test("isTaskDone: done boolean が最優先、未指定なら完了語彙 (英語・日本語) で判定する", () => {
  assert.equal(wt.isTaskDone({ status: "open", done: true }), true);
  assert.equal(wt.isTaskDone({ status: "closed", done: false }), false);
  assert.equal(wt.isTaskDone({ status: "open", done: "true" }), false);
  for (const s of ["done", "closed", "completed", "resolved", "fixed", "merged", "canceled", "cancelled", "wontfix", "won't fix", "not planned", "not_planned", "duplicate", "完了", "終了", "クローズ", "解決済み"]) {
    assert.equal(wt.isTaskDone({ status: s }), true, s);
  }
  assert.equal(wt.isTaskDone({ state: "CLOSED" }), true);
  for (const s of ["open", "in progress", "review", "todo", "blocked", "対応中", ""]) {
    assert.equal(wt.isTaskDone({ status: s }), false, s);
  }
});

// ---- メモ (memo-item.js。頭のコメントの「メモ」) ---------------------------------------------------------------------------

const mi = await import(pathToFileURL(join(modDir, "memo-item.js")).href);

test("memoKindOf: 明示 kind を優先し、省略・不正値時は value から url / path / text を自動判定する", () => {
  assert.equal(mi.memoKindOf({ kind: "path", value: "anything" }), "path");
  assert.equal(mi.memoKindOf({ kind: "URL", value: "anything" }), "url");
  assert.equal(mi.memoKindOf({ kind: "text", value: "https://example.com" }), "text");
  assert.equal(mi.memoKindOf({ kind: "unknown", value: "https://example.com/dash" }), "url");
  assert.equal(mi.memoKindOf({ value: "http://example.com:8080/a?b=1" }), "url");
  assert.equal(mi.memoKindOf({ value: "https://user@example.com/a" }), "text");
  assert.equal(mi.memoKindOf({ value: "C:\\Users\\example\\Pictures\\cap.jpg" }), "path");
  assert.equal(mi.memoKindOf({ value: "D:/work/demo/report.pdf" }), "path");
  assert.equal(mi.memoKindOf({ value: "\\\\fileserver\\shared\\out.png" }), "path");
  assert.equal(mi.memoKindOf({ value: "git status --short" }), "text");
  assert.equal(mi.memoKindOf({ label: "メモだけ" }), "text");
  assert.equal(mi.memoKindOf(null), "text");
});

test("isWindowsLocalPath & normalizeWinPath: ドライブ/UNC を受理し、制御文字・二重引用符・ADS・相対パスを拒否する", () => {
  assert.equal(mi.isWindowsLocalPath("C:\\Users\\example\\a.jpg"), true);
  assert.equal(mi.isWindowsLocalPath("c:/work/sub/dir"), true);
  assert.equal(mi.isWindowsLocalPath("\\\\nas\\share\\a b\\c.png"), true);
  assert.equal(mi.isWindowsLocalPath("\\\\wsl.localhost\\Ubuntu\\home\\demo\\out.txt"), true);
  for (const bad of [
    "",
    "   ",
    null,
    123,
    "relative\\path.txt",
    "/etc/passwd",
    "https://example.com",
    "C:\\a\\b\nc.txt",
    "C:\\a\\b\0c.txt",
    "C:\\a\\b\tc.txt",
    'C:\\a\\"b.txt',
    "C:\\a\\b.txt:evil.exe",
    "\\\\nas\\share\\a:stream",
    "\\\\onlyserver",
    "\\\\nas\\",
  ]) {
    assert.equal(mi.isWindowsLocalPath(bad), false, inspect(bad));
  }
  assert.equal(mi.normalizeWinPath(" C:/Users/example/a.jpg "), "C:\\Users\\example\\a.jpg");
  assert.equal(mi.normalizeWinPath("\\\\nas\\share/dir/a.png"), "\\\\nas\\share\\dir\\a.png");
  assert.equal(mi.normalizeWinPath(null), "");
});

test("canOpenLocalPath: 安全なデータ拡張子と拡張子なしディレクトリ候補だけ true、実行系・未知拡張子は false", () => {
  const safeFiles = [
    "C:\\out\\a.png",
    "C:\\out\\a.JPG",
    "C:\\out\\a.jpeg",
    "C:\\out\\a.gif",
    "C:\\out\\a.webp",
    "C:\\out\\a.svg",
    "C:\\out\\a.bmp",
    "C:\\out\\a.ico",
    "C:\\out\\a.pdf",
    "C:\\out\\a.txt",
    "C:\\out\\a.md",
    "C:\\out\\a.csv",
    "C:\\out\\a.tsv",
    "C:\\out\\a.json",
    "C:\\out\\a.yaml",
    "C:\\out\\a.yml",
    "C:\\out\\a.toml",
    "C:\\out\\a.xml",
    "C:\\out\\a.log",
    "C:\\out\\a.html",
    "C:\\out\\a.htm",
    "C:\\out\\a.mp4",
    "C:\\out\\a.webm",
    "C:\\out\\a.mov",
    "C:\\out\\a.mp3",
    "C:\\out\\a.wav",
    "C:\\out\\a.m4a",
  ];
  for (const p of safeFiles) assert.equal(mi.canOpenLocalPath(p), true, p);
  for (const dir of ["C:\\Users\\example\\output", "C:\\Users\\example\\", "C:\\", "\\\\nas\\share", "\\\\nas\\share\\logs"]) {
    assert.equal(mi.canOpenLocalPath(dir), true, dir);
  }
  const unsafe = [
    "C:\\bin\\app.exe",
    "C:\\bin\\setup.msi",
    "C:\\bin\\run.bat",
    "C:\\bin\\run.cmd",
    "C:\\bin\\run.ps1",
    "C:\\bin\\mod.psm1",
    "C:\\bin\\a.vbs",
    "C:\\bin\\a.vbe",
    "C:\\bin\\a.js",
    "C:\\bin\\a.jse",
    "C:\\bin\\a.wsf",
    "C:\\bin\\a.wsh",
    "C:\\bin\\a.msc",
    "C:\\bin\\a.scr",
    "C:\\bin\\a.com",
    "C:\\bin\\a.pif",
    "C:\\bin\\a.lnk",
    "C:\\bin\\a.reg",
    "C:\\bin\\a.hta",
    "C:\\bin\\a.jar",
    "C:\\bin\\a.dll",
    "C:\\out\\invoice.pdf.exe",
    "C:\\out\\photo.jpg.lnk",
    "C:\\out\\evil.exe.",
    "C:\\out\\.ps1",
    "C:\\out\\archive.zip",
    "relative\\a.png",
  ];
  for (const p of unsafe) assert.equal(mi.canOpenLocalPath(p), false, p);
});

test("copyTextOf: value が空でなければ value、空なら label を返す", () => {
  assert.equal(mi.copyTextOf({ label: "保存先", value: " C:\\out\\a.png " }), "C:\\out\\a.png");
  assert.equal(mi.copyTextOf({ label: " 確認メモ ", value: "   " }), "確認メモ");
  assert.equal(mi.copyTextOf({ label: "確認メモ" }), "確認メモ");
  assert.equal(mi.copyTextOf(null), "");
});

// buildOpenLocalArgs が埋め込んだ psStr の code point 配列を復元する
function decodePsStr(cmd) {
  const m = /\$p = -join \(@\(([0-9,]+)\) \| ForEach-Object \{ \[char\]::ConvertFromUtf32\(\$_\) \}\)/.exec(cmd);
  assert.ok(m, `psStr が見つからない: ${cmd}`);
  return m[1]
    .split(",")
    .map((n) => String.fromCodePoint(Number(n)))
    .join("");
}

test("buildOpenLocalArgs: 記号・日本語を含むパスをコードポイント復元で安全に組み立て、インジェクションや実行系起動を防ぐ", () => {
  // 実行系ファイルは open 拒否、folder は許可
  assert.equal(mi.buildOpenLocalArgs("C:\\bin\\tool.exe", "open"), null);
  assert.equal(mi.buildOpenLocalArgs("C:\\bin\\script.ps1", "open"), null);
  assert.equal(mi.buildOpenLocalArgs("C:\\bin\\tool.exe", "folder") != null, true);
  assert.equal(mi.buildOpenLocalArgs("C:\\out\\a.png", "badmode"), null);
  assert.equal(mi.buildOpenLocalArgs("not-a-path", "folder"), null);

  // インジェクションになりうる記号 (& ; $() ' ` 空白 日本語) を含むパス
  const tricky = "C:/work/画像 & $(calc); 'test' `a/cap,1.png";
  const openArgs = mi.buildOpenLocalArgs(tricky, "open");
  assert.equal(openArgs[0], "-NoProfile");
  assert.equal(openArgs[1], "-NonInteractive");
  assert.equal(openArgs[2], "-Command");
  const openCmd = openArgs[3];
  // コマンド文字列は純 ASCII で、生の記号入りパスを含まない
  assert.match(openCmd, /^[\x20-\x7e]+$/);
  assert.equal(openCmd.includes("$(calc)"), false);
  assert.equal(openCmd.includes("-LiteralPath $it"), false);
  assert.match(openCmd, /Test-Path -LiteralPath \$p/);
  assert.match(openCmd, /Start-Process -FilePath \$it\.FullName/);
  assert.match(openCmd, /UNSAFE_EXT/);
  assert.equal(decodePsStr(openCmd), "C:\\work\\画像 & $(calc); 'test' `a\\cap,1.png");

  // folder モードは /select, とカンマ時の親フォルダフォールバックを持つ
  const folderArgs = mi.buildOpenLocalArgs(tricky, "folder");
  const folderCmd = folderArgs[3];
  assert.match(folderCmd, /^[\x20-\x7e]+$/);
  assert.match(folderCmd, /\/select,/);
  assert.match(folderCmd, /\$full\.Contains\(','\)/);
  assert.match(folderCmd, /Split-Path -Parent \$full/);
  assert.equal(decodePsStr(folderCmd), "C:\\work\\画像 & $(calc); 'test' `a\\cap,1.png");
});

test("platformOfHome: herdr-app の home がドライブ文字か UNC なら windows、ほかは posix (Linux・macOS)", () => {
  assert.equal(mi.platformOfHome("C:\\Users\\example\\.config\\herdr-app"), "windows");
  assert.equal(mi.platformOfHome("D:/apps/herdr-app"), "windows");
  assert.equal(mi.platformOfHome("\\\\nas\\share\\herdr-app"), "windows");
  assert.equal(mi.platformOfHome("/home/example/.config/herdr-app"), "posix");
  assert.equal(mi.platformOfHome("/Users/example/.config/herdr-app"), "posix");
  assert.equal(mi.platformOfHome(""), "posix");
  assert.equal(mi.platformOfHome(null), "posix");
});

test("Linux・macOS (posix) のメモ: / で始まる絶対パスを path にし、Windows のパスは text にする。platform を省けば Windows の形のまま", () => {
  assert.equal(mi.isPosixLocalPath("/home/example/out/a.png"), true);
  assert.equal(mi.isPosixLocalPath(" /tmp/a b/'c' $(d).png "), true);
  for (const bad of ["relative/a.png", "~/a.png", "//host/share", "/tmp/a\nb", "", null, "C:\\a.png"]) {
    assert.equal(mi.isPosixLocalPath(bad), false, inspect(bad));
  }
  assert.equal(mi.memoKindOf({ value: "/home/example/out/a.png" }, "posix"), "path");
  assert.equal(mi.memoKindOf({ value: "C:\\Users\\example\\a.png" }, "posix"), "text");
  assert.equal(mi.memoKindOf({ value: "https://example.com/a" }, "posix"), "url");
  assert.equal(mi.memoKindOf({ kind: "path", value: "C:\\a.png" }, "posix"), "path");
  // platform を省けば今までどおり (Windows)
  assert.equal(mi.memoKindOf({ value: "/home/example/out/a.png" }), "text");
  assert.equal(mi.isLocalPath("/home/example/a.png", "posix"), true);
  assert.equal(mi.isLocalPath("C:\\a.png", "posix"), false);
  assert.equal(mi.isLocalPath("C:\\a.png"), true);
  assert.equal(mi.normalizeLocalPath(" /home/example/a b.png ", "posix"), "/home/example/a b.png");
  assert.equal(mi.normalizeLocalPath(" C:/a/b.png "), "C:\\a\\b.png");
  // 開くボタン: 安全な拡張子と、拡張子の無いディレクトリ候補だけ
  for (const p of ["/home/example/a.png", "/home/example/a.PDF", "/home/example/out", "/home/example/out/", "/"]) {
    assert.equal(mi.canOpenLocalPath(p, "posix"), true, p);
  }
  for (const p of ["/home/example/run.sh", "/home/example/app.desktop", "/home/example/tool.AppImage", "/home/example/a.png.sh", "/home/example/.bashrc", "C:\\out\\a.png"]) {
    assert.equal(mi.canOpenLocalPath(p, "posix"), false, p);
  }
});

test("buildOpenLocalCommand: Windows は powershell.exe と buildOpenLocalArgs、Linux・macOS は sh の決まった script にパスと mode を位置引数で渡す", () => {
  const win = mi.buildOpenLocalCommand("C:\\out\\a.png", "open");
  assert.deepEqual(win, { command: "powershell.exe", args: mi.buildOpenLocalArgs("C:\\out\\a.png", "open") });
  assert.equal(mi.buildOpenLocalCommand("C:\\bin\\tool.exe", "open"), null);
  const tricky = "/work/画像 & $(calc); 'test' `a/cap,1.png";
  const posix = mi.buildOpenLocalCommand(` ${tricky} `, "open", "posix");
  assert.deepEqual(posix, { command: "sh", args: ["-c", mi.POSIX_OPEN_SCRIPT, "sh", tricky, "open"] });
  // パスは script の字に埋めない
  assert.equal(mi.POSIX_OPEN_SCRIPT.includes("calc"), false);
  assert.deepEqual(mi.buildOpenLocalCommand("/home/example/run.sh", "folder", "posix").args.slice(3), ["/home/example/run.sh", "folder"]);
  assert.equal(mi.buildOpenLocalCommand("/home/example/run.sh", "open", "posix"), null);
  assert.equal(mi.buildOpenLocalCommand("/home/example/a.png", "badmode", "posix"), null);
  assert.equal(mi.buildOpenLocalCommand("C:\\out\\a.png", "open", "posix"), null);
});

test("POSIX_OPEN_SCRIPT: 無いパス・安全でないファイル・開くコマンドの無いマシンを分け、開くときは xdg-open にパスを 1 つの引数で渡す", async () => {
  const { spawnSync } = await import("node:child_process");
  const { symlinkSync, existsSync } = await import("node:fs");
  const work = mkdtempSync(join(tmpdir(), "pjp-hub-panel-open-"));
  try {
    // 偽の xdg-open (受けた引数を 1 行ずつ書く) と tr だけを置いた PATH (本物の xdg-open を見せない)
    const bin = join(work, "bin");
    const bare = join(work, "bare");
    mkdirSync(bin);
    mkdirSync(bare);
    const tr = spawnSync("sh", ["-c", "command -v tr"], { encoding: "utf8" }).stdout.trim();
    const sh = spawnSync("sh", ["-c", "command -v sh"], { encoding: "utf8" }).stdout.trim();
    for (const d of [bin, bare]) symlinkSync(tr, join(d, "tr"));
    const log = join(work, "opened.txt");
    writeFileSync(join(bin, "xdg-open"), `#!${sh}\nfor a in "$@"; do printf '%s\\n' "$a"; done >>"${log}"\n`, { mode: 0o755 });
    const files = join(work, "files");
    const tricky = join(files, "画像 & $(calc); 'q' `a");
    mkdirSync(tricky, { recursive: true });
    writeFileSync(join(tricky, "cap,1.PNG"), "x");
    writeFileSync(join(tricky, "run.sh"), "x");
    const run = (path, mode, pathEnv = bin) => {
      const cmd = mi.buildOpenLocalCommand(path, mode, "posix") ?? { command: "sh", args: ["-c", mi.POSIX_OPEN_SCRIPT, "sh", path, mode] };
      return spawnSync(sh, cmd.args, { encoding: "utf8", env: { PATH: pathEnv } });
    };
    const opened = async (n) => {
      for (let i = 0; i < 50 && !(existsSync(log) && readFileSync(log, "utf8").split("\n").filter(Boolean).length >= n); i++) {
        await new Promise((r) => setTimeout(r, 20));
      }
      return existsSync(log) ? readFileSync(log, "utf8").split("\n").filter(Boolean) : [];
    };
    let r = run(join(files, "nope.png"), "open");
    assert.equal(r.status, 2);
    assert.match(r.stdout, /NOT_FOUND/);
    r = run(join(tricky, "run.sh"), "open");
    assert.equal(r.status, 3, "安全でない拡張子は script でも止める");
    assert.match(r.stdout, /UNSAFE_EXT/);
    r = run(join(tricky, "cap,1.PNG"), "open", bare);
    assert.equal(r.status, 4);
    assert.match(r.stdout, /NO_OPENER/);
    r = run(join(tricky, "cap,1.PNG"), "open");
    assert.equal(r.status, 0, r.stderr);
    assert.deepEqual(await opened(1), [join(tricky, "cap,1.PNG")]);
    r = run(join(tricky, "run.sh"), "folder");
    assert.equal(r.status, 0, r.stderr);
    assert.deepEqual(await opened(2), [join(tricky, "cap,1.PNG"), tricky]);
    r = run(tricky, "open");
    assert.equal(r.status, 0, r.stderr);
    assert.deepEqual(await opened(3), [join(tricky, "cap,1.PNG"), tricky, tricky]);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
});

// ---- 統合テスト: 外部タスク (workTree) と会話メモ節 (memoBody / memoItem / openLocalPath / dismiss / view / 🔔) ---------

// 要素の木から、指定 id を持つノードを探す
function findById(el, targetId) {
  let hit = null;
  const walk = (x) => {
    const node = x?.__node;
    if (!node || hit) return;
    if (node.calls.some(([n, arg]) => n === "id" && arg === targetId)) {
      hit = node;
      return;
    }
    node.kids.forEach(walk);
  };
  walk(el);
  return hit;
}

test("workTree: kind task・issue の行は source 枠チップ・ID コピーボタン・拡張状態チップ・done 上書きで描画される", async () => {
  const sec = {
    type: "work",
    id: "work",
    rows: [
      {
        kind: "issue",
        source: "GitHub Issue",
        id: "demo-repo#42",
        title: "外部課題の対応",
        url: "https://github.com/example/demo-repo/issues/42",
        state: "open",
        note: "関連する issue",
      },
      {
        kind: "task",
        source: "Jira",
        id: "DEMO-101",
        title: "完了扱いに上書きしたタスク",
        status: "open",
        done: true,
        note: "既定で畳まれる補足",
      },
      {
        kind: "task",
        source: "Linear",
        id: "LIN-7",
        title: "未完了扱いに上書きしたタスク",
        status: "closed",
        done: false,
        note: "既定で開く補足",
      },
    ],
  };
  const v = treePanel({ sections: [sec] });
  const el = v.workTree(sec, "work", C);
  const kids = plainKids(el);
  assert.ok(kids.includes("GitHub Issue"), inspect(kids));
  assert.ok(kids.includes("demo-repo#42"), inspect(kids));
  assert.ok(kids.includes("open"), inspect(kids));
  assert.ok(kids.includes("Jira"), inspect(kids));
  assert.ok(kids.includes("Linear"), inspect(kids));
  // done: true で既定で畳まれ、done: false で既定で開く
  assert.equal(kids.includes("既定で畳まれる補足"), false);
  assert.equal(kids.includes("既定で開く補足"), true);
  // ID コピーボタンを押すとクリップボードに入る
  const copyBtn = findById(el, "hp-wcp-work-0");
  assert.ok(copyBtn, "外部タスク行に ID コピーボタンがある");
  const clickFn = copyBtn.calls.find(([n]) => n === "on_click")?.[1];
  const cx = clipCx();
  cx.stop_propagation = () => {};
  clickFn({ click_count: 1 }, cx);
  assert.deepEqual(cx.clip, ["demo-repo#42"]);
  await cx.done();
});

// メモ節の統合テスト用 panel を作る
function memoPanel(data, extra = {}) {
  const w = world({ list: [] });
  Object.assign(w, extra);
  const v = panel(data);
  Object.assign(v, {
    tiny: false,
    hs: {},
    ws: {},
    vw: { kind: { what: "開け閉めの覚え" }, cur: new Map(), pending: [], error: null },
    dm: { kind: { what: "消す印" }, cur: new Map(), pending: [], error: null },
    sp: { kind: { what: "押した印" }, cur: new Map(), pending: [], error: null },
    markTail: Promise.resolve(),
    hash: "h1",
    linkMsg: null,
    copyMsg: null,
    copied: null,
    busy: false,
    treeCache: null,
    miniCheck: new Map(),
    probe: {},
  });
  return { v, w };
}

test("memo 節: path (安全/実行系)・url・text・値なし項目を出し、コピー・開く・フォルダの操作が安全に動く", async () => {
  const execCalls = [];
  const sec = {
    type: "memo",
    id: "memo",
    title: "メモ",
    items: [
      { id: "m1", label: "画像の保存先", value: "C:\\work\\out\\capture.jpg", at: "12/17 15:30" },
      { id: "m2", label: "ビルド済み実行ファイル", value: "C:\\work\\out\\app.exe", at: "12/17 15:28" },
      { id: "m3", label: "確認用 URL", value: "https://example.com/status", at: "12/17 15:25" },
      { id: "m4", label: "メモだけの項目" },
    ],
  };
  const { v } = memoPanel(
    { sections: [sec] },
    {
      exec: async (cmd, args, opts) => {
        execCalls.push([cmd, args, opts]);
        return { code: 0, stdout: "", stderr: "" };
      },
    },
  );
  const card = v.section(sec, 0, C);
  // 節見出しに (4) が付く
  const tvTexts = texts(card);
  assert.ok(tvTexts.some((t) => t.id === "hp-tt-s-memo" && t.text === "メモ \\(4\\)"), inspect(tvTexts));
  // m1 (.jpg): コピー・開く・フォルダの 3 つ
  assert.ok(findById(card, "hp-mcp-memo-0"));
  assert.ok(findById(card, "hp-mop-memo-0"));
  assert.ok(findById(card, "hp-mfd-memo-0"));
  // m2 (.exe): コピー・フォルダはあり、開くボタンは無い
  assert.ok(findById(card, "hp-mcp-memo-1"));
  assert.equal(findById(card, "hp-mop-memo-1"), null);
  assert.ok(findById(card, "hp-mfd-memo-1"));
  // m3 (URL): コピー・開くはあり、フォルダは無い
  assert.ok(findById(card, "hp-mcp-memo-2"));
  assert.ok(findById(card, "hp-mop-memo-2"));
  assert.equal(findById(card, "hp-mfd-memo-2"), null);
  // m4 (値なし): コピーは頭の行にあり、開く・フォルダは無い
  assert.ok(findById(card, "hp-mcp-memo-3"));
  assert.equal(findById(card, "hp-mop-memo-3"), null);
  assert.equal(findById(card, "hp-mfd-memo-3"), null);
  // detail を持つ項目が無いので節の開け閉めボタンは出ない
  assert.equal(v.hasKids("s\u0000memo\u0000"), false);

  // コピーボタン (m1 と m4)
  const cx = clipCx();
  cx.stop_propagation = () => {};
  const openedUrls = [];
  cx.open_url = (u) => openedUrls.push(u);
  findById(card, "hp-mcp-memo-0").calls.find(([n]) => n === "on_click")[1]({ click_count: 1 }, cx);
  findById(card, "hp-mcp-memo-3").calls.find(([n]) => n === "on_click")[1]({ click_count: 1 }, cx);
  assert.deepEqual(cx.clip, ["C:\\work\\out\\capture.jpg", "メモだけの項目"]);

  // m1 の「開く」と m2 の「フォルダ」で powershell.exe が呼ばれる
  findById(card, "hp-mop-memo-0").calls.find(([n]) => n === "on_click")[1]({ click_count: 1 }, cx);
  findById(card, "hp-mfd-memo-1").calls.find(([n]) => n === "on_click")[1]({ click_count: 1 }, cx);
  // m3 の「開く」で open_url が呼ばれる
  findById(card, "hp-mop-memo-2").calls.find(([n]) => n === "on_click")[1]({ click_count: 1 }, cx);
  await cx.done();

  assert.equal(execCalls.length, 2);
  assert.equal(execCalls[0][0], "powershell.exe");
  assert.equal(decodePsStr(execCalls[0][1][3]), "C:\\work\\out\\capture.jpg");
  assert.match(execCalls[0][1][3], /UNSAFE_EXT/);
  assert.equal(execCalls[1][0], "powershell.exe");
  assert.equal(decodePsStr(execCalls[1][1][3]), "C:\\work\\out\\app.exe");
  assert.match(execCalls[1][1][3], /\/select,/);
  assert.deepEqual(openedUrls, ["https://example.com/status"]);
});

test("memo 節 (Linux・macOS の home): / のパスに開く・フォルダを出して sh で開き、Windows のパスはコピーだけにする", async () => {
  const execCalls = [];
  const sec = {
    type: "memo",
    id: "memo",
    title: "メモ",
    items: [
      { id: "m1", label: "画像の保存先", value: "/home/example/out/capture.jpg" },
      { id: "m2", label: "スクリプト", value: "/home/example/out/run.sh" },
      { id: "m3", label: "Windows の保存先", value: "C:\\work\\out\\capture.jpg" },
    ],
  };
  const { v } = memoPanel(
    { sections: [sec] },
    {
      appHome: "/home/example/.config/herdr-app",
      exec: async (cmd, args, opts) => {
        execCalls.push([cmd, args, opts]);
        return { code: 0, stdout: "", stderr: "" };
      },
    },
  );
  const card = v.section(sec, 0, C);
  // m1 (.jpg): 開く・フォルダ。m2 (.sh): フォルダだけ。m3 (Windows のパス): コピーだけ
  assert.ok(findById(card, "hp-mop-memo-0"));
  assert.ok(findById(card, "hp-mfd-memo-0"));
  assert.equal(findById(card, "hp-mop-memo-1"), null);
  assert.ok(findById(card, "hp-mfd-memo-1"));
  assert.ok(findById(card, "hp-mcp-memo-2"));
  assert.equal(findById(card, "hp-mop-memo-2"), null);
  assert.equal(findById(card, "hp-mfd-memo-2"), null);
  const cx = clipCx();
  cx.stop_propagation = () => {};
  findById(card, "hp-mop-memo-0").calls.find(([n]) => n === "on_click")[1]({ click_count: 1 }, cx);
  findById(card, "hp-mfd-memo-1").calls.find(([n]) => n === "on_click")[1]({ click_count: 1 }, cx);
  await cx.done();
  assert.deepEqual(
    execCalls.map(([cmd, args]) => [cmd, args]),
    [
      ["sh", ["-c", mi.POSIX_OPEN_SCRIPT, "sh", "/home/example/out/capture.jpg", "open"]],
      ["sh", ["-c", mi.POSIX_OPEN_SCRIPT, "sh", "/home/example/out/run.sh", "folder"]],
    ],
  );
});

test("openLocalPath: パスが存在しない (exit 2 / NOT_FOUND) ときはわけの行に出す", async () => {
  const { v } = memoPanel(
    { sections: [] },
    {
      exec: async () => ({ code: 2, stdout: "NOT_FOUND\n", stderr: "" }),
    },
  );
  const cx = fakeCx();
  v.openLocalPath("C:\\work\\missing.jpg", "open", cx);
  await cx.done();
  assert.match(v.status, /開けない: パスが見つからない/);
  assert.match(v.status, /C:\\work\\missing\.jpg/);
});

test("memo 節: 個別 × (消す印)・detail トグルの開閉覚え・閉じたままの変化で 🔔 が出る", async () => {
  const sec1 = {
    type: "memo",
    id: "memo",
    title: "メモ",
    items: [
      { id: "m1", label: "補足つきメモ", value: "C:\\work\\a.txt", detail: "- **補足**\n  - 最初の補足" },
      { id: "m2", label: "消す対象のメモ", value: "abc" },
    ],
  };
  const files = new Map();
  const panelPath = "C:/s/hub-panel/panel.json";
  files.set(panelPath, JSON.stringify({ version: 1, sections: [sec1] }));
  memoPanel(null, {
    readTextFile: async (p) => (files.has(p) ? files.get(p) : null),
    writeTextFile: async (p, text) => {
      files.set(p, text);
    },
  });
  const real = new HubPanel();
  real.init({}, { focus_handle: () => ({ focus() {}, is_focused: () => false }), spawn() {}, notify() {}, timer: { after() {} } });
  const cx = fakeCx();
  cx.stop_propagation = () => {};
  await real.reload(cx);

  // detail を持つ項目があるので hasKids が true、かつ既定で閉じている
  const skey = "s\u0000memo\u0000";
  const ikey = "q\u0000memo\u0000m1";
  assert.equal(real.hasKids(skey), true);
  assert.equal(real.isOpen(ikey, false), false);
  assert.equal(real.isNew(ikey), false);

  // open の変更だけでは閉じた節の 🔔 が立たない
  real.setFold([skey], false, cx);
  await cx.done();
  files.set(panelPath, JSON.stringify({ version: 1, sections: [{ ...sec1, items: [{ ...sec1.items[0], open: true }, sec1.items[1]] }] }));
  await real.reload(cx);
  assert.equal(real.isNew(skey), false);
  real.setFold([skey], true, cx);
  await cx.done();

  // 閉じたまま m1 の detail を書き換えて reload → 🔔 が立つ
  const sec2 = {
    ...sec1,
    items: [
      { id: "m1", label: "補足つきメモ", value: "C:\\work\\a.txt", detail: "- **補足**\n  - 更新した補足" },
      { id: "m2", label: "消す対象のメモ", value: "abc" },
    ],
  };
  files.set(panelPath, JSON.stringify({ version: 1, sections: [sec2] }));
  await real.reload(cx);
  assert.equal(real.isNew(ikey), true);
  let card = real.section(real.data.sections[0], 0, C);
  assert.ok(findById(card, "hp-mn-memo-0"), "閉じた項目に 🔔 が出る");

  // m1 を開くと 🔔 が消え、detail が描画される
  real.setFold([ikey], true, cx);
  await cx.done();
  assert.equal(real.isOpen(ikey, false), true);
  assert.equal(real.isNew(ikey), false);
  card = real.section(real.data.sections[0], 0, C);
  assert.ok(texts(card).some((t) => t.text.includes("更新した補足")), inspect(texts(card)));

  // m2 に × の消す印を付ける → panel.json が同じ間は marked (「次の更新で消える」)
  findById(card, "hp-mmk-memo-1").calls.find(([n]) => n === "on_click")[1]({ click_count: 1 }, cx);
  await cx.done();
  assert.equal(real.markState(real.data.sections[0].items[1]), "marked");
  card = real.section(real.data.sections[0], 0, C);
  assert.ok(plainKids(card).some((s) => s.includes("次の更新で消える")), inspect(plainKids(card)));

  // panel.json の中身が変わると m2 は非表示になり、節見出しの件数が (1) に減る
  const sec3 = { ...sec2, items: [{ ...sec2.items[0], value: "C:\\work\\b.txt" }, sec2.items[1]] };
  files.set(panelPath, JSON.stringify({ version: 1, sections: [sec3] }));
  await real.reload(cx);
  assert.equal(real.markState(real.data.sections[0].items[1]), "hidden");
  assert.equal(real.memoTitle(real.data.sections[0]), "メモ (1)");

  // panel.json から m2 を外して reload すると、panel.dismiss.json から m2 の印も消える
  const sec4 = { ...sec3, items: [sec3.items[0]] };
  files.set(panelPath, JSON.stringify({ version: 1, sections: [sec4] }));
  await real.reload(cx);
  assert.equal(real.dm.cur.has("m2"), false);
});

test("memo 節: children でネストした親メモは既定で開き・件数 (N) を表示し・純粋見出しにコピーを出さず・親 × と子個別 × が動く", async () => {
  const sec1 = {
    type: "memo",
    id: "memo",
    title: "メモ",
    items: [
      {
        id: "m-group",
        label: "確認手順 (1〜3)",
        at: "12/17 16:00",
        children: [
          { id: "m-c1", label: "1. 状態確認", value: "git status" },
          { id: "m-c2", label: "2. テスト", value: "cargo test", detail: "- **補足**\n  - 単体テスト\n  ![ミニ絵](fig/mini-nested.svg)" },
          { id: "m-c3", label: "3. 差分確認", value: "git diff --stat" },
        ],
      },
      {
        id: "m-closed",
        label: "既定で閉じる親",
        open: false,
        value: "echo top",
        children: [{ id: "m-cc1", label: "子 1", value: "echo sub" }],
      },
    ],
  };
  const files = new Map();
  const panelPath = "C:/s/hub-panel/panel.json";
  const miniPath = "C:/Users/example/.config/herdr-app/pjp-hub-panel-media/fig/mini-nested.svg";
  files.set(panelPath, JSON.stringify({ version: 1, sections: [sec1] }));
  files.set(miniPath, '<svg xmlns="http://www.w3.org/2000/svg" width="800" height="320" viewBox="0 0 200 80"></svg>');
  memoPanel(null, {
    appHome: "C:/Users/example/.config/herdr-app",
    readTextFile: async (p) => (files.has(p) ? files.get(p) : null),
    writeTextFile: async (p, text) => {
      files.set(p, text);
    },
  });
  const real = new HubPanel();
  real.init({}, { focus_handle: () => ({ focus() {}, is_focused: () => false }), spawn() {}, notify() {}, timer: { after() {} } });
  const cx = clipCx();
  cx.stop_propagation = () => {};
  await real.reload(cx);

  // 節見出しはトップレベル件数 (2)
  assert.equal(real.memoTitle(real.data.sections[0]), "メモ (2)");
  // 親メモの children 内のミニ絵も checkMinis で検証される
  assert.deepEqual(real.miniCheck.get("fig/mini-nested.svg"), { ok: true });

  // toggleTree: 節 → 親メモ → detail 付き子メモ の親子関係と既定開閉
  const skey = "s\u0000memo\u0000";
  const gkey = "q\u0000memo\u0000m-group";
  const c2key = "q\u0000memo\u0000m-c2";
  const closedKey = "q\u0000memo\u0000m-closed";
  assert.equal(real.hasKids(skey), true);
  assert.equal(real.hasKids(gkey), true); // m-c2 が detail を持つので畳める子あり
  assert.equal(real.hasKids(closedKey), false); // m-cc1 は畳めない子だけ
  assert.equal(real.isOpen(gkey, false), true); // children を持つ親は既定で開く
  assert.equal(real.isOpen(c2key, true), false); // detail のみの子は既定で閉じる
  assert.equal(real.isOpen(closedKey, true), false); // open: false を尊重

  // 描画: 親見出しに (3) があり、純粋グループ見出し (val === "" かつ子あり) には inlineCopy ボタンを出さない
  let card = real.section(real.data.sections[0], 0, C, { y: 12, list: [] });
  assert.ok(findById(card, "hp-mcnt-memo-0"));
  assert.ok(findById(card, "hp-mcnt-memo-0").kids.includes("(3)"));
  assert.equal(findById(card, "hp-mcp-memo-0"), null, "純粋グループ見出しには inlineCopy を出さない");
  assert.ok(findById(card, "hp-mf-memo-0-0"), "畳める子を持つ親には Expand/Collapse が出る");
  // value がある親メモ (m-closed) には valRow のコピーボタンが出る
  assert.ok(findById(card, "hp-mcp-memo-1"));
  assert.equal(findById(card, "hp-mf-memo-1-0"), null);
  // 子メモ 3 件がインデント内に並び、子コピーボタンが動く
  assert.ok(findById(card, "hp-mkids-memo-0"));
  assert.ok(findById(card, "hp-mm-memo-0.0"));
  assert.ok(findById(card, "hp-mm-memo-0.1"));
  assert.ok(findById(card, "hp-mm-memo-0.2"));
  // m-closed は閉じているので子は描かれない
  assert.equal(findById(card, "hp-mm-memo-1.0"), null);
  findById(card, "hp-mcp-memo-0.0").calls.find(([n]) => n === "on_click")[1]({ click_count: 1 }, cx);
  assert.deepEqual(cx.clip, ["git status"]);

  // pin (上端貼り付け): 開いた親メモが pin node になり、子メモも開けば pin.kids に入る
  const pins = [];
  real.hs = { "hp-s-memo": 300, "hp-mm-memo-0": 200, "hp-mhr-memo-0": 24, "hp-mm-memo-0.1": 80, "hp-mhr-memo-0.1": 22 };
  real.setFold([c2key], true, cx);
  await cx.done();
  real.section(real.data.sections[0], 0, C, { y: 12, list: pins });
  assert.equal(pins.length, 1);
  assert.equal(pins[0].kids.length, 1);
  assert.equal(pins[0].kids[0].kids.length, 1);

  // 親メモの開閉と閉じた親への 🔔 伝播 (open 変更だけでは 🔔 は立たず、子メモの value 変更で立つ)
  real.setFold([gkey], false, cx);
  await cx.done();
  assert.equal(real.isOpen(gkey, true), false);
  const secOnlyOpen = structuredClone(sec1);
  secOnlyOpen.items[0].children[1].open = true;
  files.set(panelPath, JSON.stringify({ version: 1, sections: [secOnlyOpen] }));
  await real.reload(cx);
  assert.equal(real.isNew(gkey), false, "子の open 変更だけでは閉じた親に 🔔 が立たない");
  const secChildChanged = structuredClone(secOnlyOpen);
  secChildChanged.items[0].children[0].value = "git status -sb";
  files.set(panelPath, JSON.stringify({ version: 1, sections: [secChildChanged] }));
  await real.reload(cx);
  assert.equal(real.isNew(gkey), true, "子の value 変更で閉じた親に 🔔 が立つ");
  // 親を開くと 🔔 が消える
  real.setFold([gkey], true, cx);
  await cx.done();
  assert.equal(real.isNew(gkey), false);

  // 子個別の ×: m-c1 に × を付けると marked、次更新で m-c1 だけ非表示になり親の件数が (2) に減る
  card = real.section(real.data.sections[0], 0, C);
  findById(card, "hp-mmk-memo-0.0").calls.find(([n]) => n === "on_click")[1]({ click_count: 1 }, cx);
  await cx.done();
  assert.equal(real.markState(real.data.sections[0].items[0].children[0]), "marked");
  const secBump1 = structuredClone(secChildChanged);
  secBump1.items[0].children[2].value = "git diff";
  files.set(panelPath, JSON.stringify({ version: 1, sections: [secBump1] }));
  await real.reload(cx);
  assert.equal(real.markState(real.data.sections[0].items[0].children[0]), "hidden");
  // liveIds はネストした id も集めるので、panel.json に残る間は m-c1 の消す印を掃除しない
  assert.equal(real.dm.cur.has("m-c1"), true);
  card = real.section(real.data.sections[0], 0, C);
  assert.equal(findById(card, "hp-mm-memo-0.0"), null);
  assert.ok(findById(card, "hp-mcnt-memo-0").kids.includes("(2)"));

  // 親の ×: m-group に × を付けると「次の更新で消える」が出て子コンテナも薄くなり、次更新で親ごと非表示
  findById(card, "hp-mmk-memo-0").calls.find(([n]) => n === "on_click")[1]({ click_count: 1 }, cx);
  await cx.done();
  assert.equal(real.markState(real.data.sections[0].items[0]), "marked");
  card = real.section(real.data.sections[0], 0, C);
  assert.ok(plainKids(card).some((s) => s.includes("次の更新で消える")));
  const secBump2 = structuredClone(secBump1);
  secBump2.items[1].value = "echo top2";
  files.set(panelPath, JSON.stringify({ version: 1, sections: [secBump2] }));
  await real.reload(cx);
  assert.equal(real.markState(real.data.sections[0].items[0]), "hidden");
  assert.equal(real.memoTitle(real.data.sections[0]), "メモ (1)");

  // panel.json から m-group ごと消えると m-group と m-c1 の消す印も掃除される
  const secRemoved = { ...secBump2, items: [secBump2.items[1]] };
  files.set(panelPath, JSON.stringify({ version: 1, sections: [secRemoved] }));
  await real.reload(cx);
  assert.equal(real.dm.cur.has("m-group"), false);
  assert.equal(real.dm.cur.has("m-c1"), false);
});

// ---- 全部推奨 (pick-recommended.js と、答えの欄のボタン・押したときの選び。頭のコメントの「全部推奨」) ----------------------------------

const rc = await import(pathToFileURL(join(modDir, "pick-recommended.js")).href);

// 選択肢の見本 (answer は label から作る) と、推奨の印
const opt = (label, extra = {}) => ({ label, answer: `${label} の答え`, ...extra });
const REC = { recommended: true };

test("isRecommended: recommended が真の選択肢だけ (前から「推奨」の札を出していた決まりと同じ)", () => {
  assert.equal(rc.isRecommended({ recommended: true }), true);
  assert.equal(rc.isRecommended({ recommended: "yes" }), true);
  for (const o of [{}, { recommended: false }, { recommended: 0 }, { recommended: "" }, null, undefined, "x", 3]) {
    assert.equal(rc.isRecommended(o), false, inspect(o));
  }
});

test("questionTag: 問いのカードの札 (0 からの位置 → Q1…)", () => {
  assert.equal(rc.questionTag(0), "Q1");
  assert.equal(rc.questionTag(11), "Q12");
});

test("recommendedIndex: 推奨の選択肢の位置 (2 つ以上あれば先頭)。無い・options が配列でなければ -1", () => {
  assert.equal(rc.recommendedIndex({ options: [opt("a"), opt("b", REC), opt("c", REC)] }), 1);
  assert.equal(rc.recommendedIndex({ options: [opt("a"), null, "c"] }), -1);
  assert.equal(rc.recommendedIndex({ options: { 0: opt("a", REC) } }), -1);
  assert.equal(rc.recommendedIndex({}), -1);
  assert.equal(rc.recommendedIndex(null), -1);
});

test("recommendedCount: 推奨の選択肢を持つ問いの数。配列でなければ 0", () => {
  const qs = [{ id: "q1", options: [opt("a", REC)] }, { id: "q2", options: [opt("b")] }, { id: "q3", options: [opt("c"), opt("d", REC)] }];
  assert.equal(rc.recommendedCount(qs), 2);
  assert.equal(rc.recommendedCount([{ id: "q2", options: [opt("b")] }]), 0);
  assert.equal(rc.recommendedCount(null), 0);
  assert.equal(rc.recommendedCount({ q1: {} }), 0);
});

test("pickRecommended: 推奨のある問いは推奨 (2 つ以上なら先頭) に替え、推奨の無い問いの選びはそのまま。picked は書き替えない", () => {
  const qs = [
    { id: "q1", options: [opt("a"), opt("b", REC)] },
    { id: "q2", options: [opt("c"), opt("d")] },
    { id: "q3", options: [opt("e", REC), opt("f", REC)] },
    { id: "q4", options: [opt("g")] },
  ];
  const before = { q1: 0, q2: 1 };
  const res = rc.pickRecommended(qs, before);
  assert.deepEqual(res.picked, { q1: 1, q2: 1, q3: 0 });
  assert.equal(res.chosen, 2);
  assert.deepEqual(res.rest, [1, 3]);
  assert.equal(res.note, "推奨を 2 件選んだ。推奨の無い問い 2 件 (Q2・Q4) はそのまま");
  assert.deepEqual(before, { q1: 0, q2: 1 });
});

test("pickRecommended: 全部の問いに推奨があれば数だけ。推奨が無ければ選びを変えない。形の違う問いは推奨の無い問いとみる", () => {
  assert.equal(rc.pickRecommended([{ id: "q1", options: [opt("a", REC)] }], {}).note, "推奨を 1 件選んだ");
  assert.deepEqual(rc.pickRecommended([{ id: "q1", options: [opt("a")] }], { q1: 0 }), {
    picked: { q1: 0 },
    chosen: 0,
    rest: [0],
    note: "推奨の選択肢が無い",
  });
  const odd = rc.pickRecommended([null, "x", { id: "q3", options: "o" }, { id: "q4", options: [opt("h", REC)] }], undefined);
  assert.deepEqual(odd.picked, { q4: 0 });
  assert.equal(odd.note, "推奨を 1 件選んだ。推奨の無い問い 3 件 (Q1・Q2・Q3) はそのまま");
  assert.deepEqual(rc.pickRecommended(null, null), { picked: {}, chosen: 0, rest: [], note: "推奨の選択肢が無い" });
});

// 答えの欄を出すペインの panel を init から作る (role の既定は questions)。handle の focus と、打った hc を数える
function answerPanel(questions, role = "questions") {
  const w = world({ list: [] });
  w.props = { file: "C:/s/hub-panel/panel.json", terminal: "t1", role };
  const hcCalls = [];
  w.hc = async (args) => {
    hcCalls.push(args);
    return { code: 1, stdout: "", stderr: "" };
  };
  const handle = {
    focused: 0,
    focus() {
      handle.focused++;
    },
    is_focused: () => false,
  };
  const v = new HubPanel();
  v.init({}, { focus_handle: () => handle, spawn() {}, notify() {}, timer: { after() {} } });
  v.data = { version: 1, questions };
  return { v, w, handle, hcCalls };
}

// 要素の木の id を、出る順 (深さ優先。並んだ子は左から) に拾う
function idsOf(el) {
  const out = [];
  const walk = (x) => {
    const node = x?.__node;
    if (!node) return;
    for (const [name, arg] of node.calls) if (name === "id") out.push(arg);
    node.kids.forEach(walk);
  };
  walk(el);
  return out;
}

// findById の拾った要素の on_click (押せないボタンには無い)
const clickOf = (node) => node?.calls.find(([n]) => n === "on_click")?.[1];

const RQ = [
  { id: "q1", title: "一つ目", options: [opt("a"), opt("b", REC)] },
  { id: "q2", title: "二つ目", options: [opt("c"), opt("d")] },
  { id: "q3", title: "三つ目", options: [opt("e", REC)] },
];

test("答えの欄: 「全部推奨」をボタンの組の頭 (「入力欄に入れる」の左) に出し、推奨があれば押せる", () => {
  const { v } = answerPanel(RQ);
  const el = v.render(fakeCx());
  const ids = idsOf(el);
  const at = ["hp-recommend-all", "hp-paste", "hp-send"].map((id) => ids.indexOf(id));
  assert.ok(at[0] >= 0 && at[0] < at[1] && at[1] < at[2], inspect(at));
  const btn = findById(el, "hp-recommend-all");
  assert.ok(btn.kids.includes("全部推奨"), inspect(btn.kids));
  assert.equal(typeof clickOf(btn), "function");
  assert.ok(tooltips(el).includes("推奨を 2 件選ぶ (送りはしない)"), inspect(tooltips(el)));
  // 選ぶ前は「入力欄に入れる」「送信」を押せない (答えの文が無い)
  assert.equal(clickOf(findById(el, "hp-send")), undefined);
});

test("答えの欄: role の無い 1 枚のペインにも「全部推奨」を出し、まとめのペインには出さない", () => {
  assert.ok(findById(answerPanel(RQ, undefined).v.render(fakeCx()), "hp-recommend-all"));
  assert.equal(findById(answerPanel(RQ, "summary").v.render(fakeCx()), "hp-recommend-all"), null);
});

test("答えの欄: 推奨の選択肢が無い・送っている間は「全部推奨」を押せない (薄く出す)。送っている間は押した手が来ても選ばない", () => {
  const none = answerPanel([{ id: "q2", options: [opt("c"), opt("d")] }]).v;
  const noneEl = none.render(fakeCx());
  const noneBtn = findById(noneEl, "hp-recommend-all");
  assert.equal(clickOf(noneBtn), undefined);
  assert.equal(noneBtn.calls.find(([n]) => n === "text_color")?.[1], none.colors().dim);
  assert.ok(tooltips(noneEl).includes("推奨の選択肢が無い"), inspect(tooltips(noneEl)));

  const { v: busy } = answerPanel(RQ);
  busy.busy = true;
  busy.status = "送っています…";
  const busyEl = busy.render(fakeCx());
  assert.equal(clickOf(findById(busyEl, "hp-recommend-all")), undefined);
  assert.ok(tooltips(busyEl).includes("送り終えてから押す"), inspect(tooltips(busyEl)));
  // 描いた後に送り始めた (押せるボタンの on_click が、送っている間に来た) ときも、選ばずにわけの字を残す
  const cx = fakeCx();
  busy.pickAll(cx);
  assert.deepEqual(busy.picked, {});
  assert.equal(busy.status, "送っています…");
  assert.equal(cx.notified, 0);
});

test("全部推奨: 押すと推奨を選び (推奨の無い問いはそのまま)、わけの行に数を出し、handle に focus する。送らず、入力欄にも入れない", async () => {
  const { v, w, handle, hcCalls } = answerPanel(RQ);
  v.picked = { q1: 0, q2: 1 };
  const cx = fakeCx();
  clickOf(findById(v.render(cx), "hp-recommend-all"))({ click_count: 1 }, cx);
  await cx.done();
  const note = "推奨を 2 件選んだ。推奨の無い問い 1 件 (Q2) はそのまま";
  assert.deepEqual(v.picked, { q1: 1, q2: 1, q3: 0 });
  assert.equal(v.status, note);
  assert.equal(handle.focused, 1);
  assert.equal(cx.notified, 1);
  assert.deepEqual(w.ran, []);
  assert.deepEqual(hcCalls, []);
  assert.equal(v.busy, false);
  assert.equal(v.answerText(), "b の答え\nd の答え\ne の答え");
  // 描き直すと、わけの字と答えの文が答えの欄に出て、「送信」を押せる (Enter で送るのは、focus した handle の on_key_down)
  const el = v.render(fakeCx());
  const kids = plainKids(el);
  for (const s of [note, "b の答え", "d の答え", "e の答え"]) assert.ok(kids.includes(s), `${s}: ${inspect(kids)}`);
  assert.equal(typeof clickOf(findById(el, "hp-send")), "function");
});

test("問いのカード: 札は questionTag で、「推奨」の札は isRecommended と同じ決まりで出す (全部推奨の選ぶ選択肢とずれない)", () => {
  const { v } = answerPanel(RQ);
  const kids = plainKids(v.questionCard({ id: "q9", title: "t", options: [opt("x", { recommended: "yes" }), opt("y", { recommended: false })] }, 4, C));
  assert.ok(kids.includes("Q5"), inspect(kids));
  assert.equal(kids.filter((k) => k === "推奨").length, 1, inspect(kids));
});

const SKILL_DIR = join(here, "..", "..", "nix", "files", "claude", "skills", "pjp-hc-hub");

test("結合: 節の見本 (assets/panel/sections.json) に、メモが木のすぐ下にあり、外部タスクの行がある", () => {
  const sample = JSON.parse(readFileSync(join(SKILL_DIR, "assets", "panel", "sections.json"), "utf8"));
  const types = sample.sections.map((s) => s.type);
  assert.equal(types.indexOf("memo"), types.indexOf("work") + 1);
  const workSec = sample.sections.find((s) => s.type === "work");
  assert.ok(JSON.stringify(workSec).includes('"kind":"task"'));
});

// ---- 欄の検査 (panel-schema.js・panel-check.js。頭のコメントの「欄の検査」) -------------------------------------------------

const SCHEMA_DIR = join(here, "..", "..", "nix", "pkgs", "pjp-tools", "crates", "pjp-panel-schema");
const schemaSrc = JSON.parse(readFileSync(join(SCHEMA_DIR, "panel.schema.json"), "utf8"));
const { PANEL_SCHEMA } = await import(pathToFileURL(join(modDir, "panel-schema.js")).href);
const pc = await import(pathToFileURL(join(modDir, "panel-check.js")).href);

test("欄の検査: mod の写し (panel-schema.js) が正 (crate pjp-panel-schema の panel.schema.json) と同じ", () => {
  assert.deepEqual(PANEL_SCHEMA, schemaSrc, "panel-schema.js の = の後ろへ panel.schema.json の中身をそのまま写す");
});

// ハブの Claude は、欄の名前と型を skill pjp-hc-hub の panel.md の「欄」の表 (図の動きは panel-figures.md) で知る (main.js の頭のコメントは長い
// ので、ふだんは読ませない)。決まりに欄を足した・名前を替えたのに表を直し忘れると、ハブがその欄を書けない
test("結合: skill の「欄」の表に、欄の決まり (panel.schema.json) の節の種類と欄が全部ある", () => {
  const md = readFileSync(join(SKILL_DIR, "references", "panel.md"), "utf8");
  const table = md.slice(md.indexOf("\n### 欄\n"), md.indexOf("\n### 例\n"));
  const figures = readFileSync(join(SKILL_DIR, "references", "panel-figures.md"), "utf8");
  const marks = figures.slice(figures.indexOf("\n## 動きの置き方 (marks)\n"), figures.indexOf("\n## 大きさと字\n"));
  assert.ok(table.length > 0 && marks.length > 0);
  const has = (text, name) => new RegExp(`(^|[^A-Za-z0-9])${name}([^A-Za-z0-9]|$)`).test(text);
  // 木の前の形 (使わないと表に書いてある)
  const OLD = ["flow", "tickets", "prs"];
  for (const old of OLD) assert.ok(has(table, old), old);
  const names = (o) => [...Object.keys(o.fields), ...Object.values(o.variants ?? {}).flatMap((f) => Object.keys(f))];
  for (const [key, o] of Object.entries(schemaSrc.objects)) {
    if (["flowRow", "flowStep", "ticketRow", "prRow"].includes(key)) continue;
    const text = key === "mark" ? marks : table;
    for (const n of names(o)) assert.ok(has(text, n), `${o.name} の ${n} が無い`);
    for (const v of Object.keys(o.variants ?? {})) assert.ok(has(text, v), `${o.name} の種類 ${v} が無い`);
  }
});

test("欄の検査: 見本 (crate pjp-panel-schema の tests/cases.json) で Rust と同じ行を同じ順に出す", () => {
  const { cases } = JSON.parse(readFileSync(join(SCHEMA_DIR, "tests", "cases.json"), "utf8"));
  assert.ok(cases.length > 0);
  for (const c of cases) assert.deepEqual(pc.checkPanel(PANEL_SCHEMA, c.panel).map(pc.problemLine), c.want, c.name);
});

test("欄の検査: skill の雛形 (assets/panel/sections.json) は誤りも警告も出さない", () => {
  const sample = JSON.parse(readFileSync(join(here, "..", "..", "nix", "files", "claude", "skills", "pjp-hc-hub", "assets", "panel", "sections.json"), "utf8"));
  assert.deepEqual(pc.checkPanel(PANEL_SCHEMA, sample).map(pc.problemLine), []);
});

// 段 merge に書く選択肢の字の源は panel-steps.md の表で、panel.md の例はその写し。字がずれると、ハブが何を承認されたかを読み違える。mod は
// 形の違う選択肢を黙って捨てるので、表の字が捨てられずにそのまま届くことも見る
test("結合: merge と release を 1 つの問いで聞く選択肢の字が、skill の表と panel.md の例で同じで、mod がそのまま選択肢にする", () => {
  const read = (name) => readFileSync(join(SKILL_DIR, "references", name), "utf8");
  const steps = read("panel-steps.md");
  const from = steps.indexOf("\n### merge と release を 1 つの問いで聞く\n");
  assert.ok(from >= 0);
  const section = steps.slice(from, steps.indexOf("\n### ", from + 1));
  const table = [...section.matchAll(/^\| `([^`]+)` \| `<PR の id> (-> [^`]+)` \|/gm)].map(([, label, answer]) => ({ label, answer: `dotfiles#12 ${answer}` }));
  assert.equal(table.length, 4, inspect(table));
  assert.deepEqual(sc.choicesOf(table), table);
  // 段の choices に書くのは、merge する 3 つ (4 つ目の「まだ merge しない」は問いのペインと返答の文だけ)。どれも release の可否まで書いてある
  const merges = table.slice(0, 3);
  for (const c of merges) assert.match(c.answer, /-> merge .*release は/);
  assert.doesNotMatch(table[3].answer, /release/);

  const example = JSON.parse(/\n### 例\n[\s\S]*?\n```json\n([\s\S]*?)\n```\n/.exec(read("panel.md"))[1]);
  assert.deepEqual(pc.checkPanel(PANEL_SCHEMA, example).map(pc.problemLine), []);
  const step = example.sections[0].rows[0].children[0].steps.find((st) => st.label === "merge");
  assert.deepEqual(step, { label: "merge", state: "active", choices: merges });
});

test("結合: dotfiles を当てる段の選択肢の例と表が apply-single (<マシン>) の形になっており、mod の正規化と一致する", () => {
  const steps = readFileSync(join(SKILL_DIR, "references", "panel-steps.md"), "utf8");
  const jsonMatch = /\n## 段の選択肢[^\n]*\n[\s\S]*?\n```json\n([\s\S]*?)\n```\n/.exec(steps);
  assert.ok(jsonMatch, "panel-steps.md の段の選択肢に JSON 例がある");
  const stepEx = JSON.parse(jsonMatch[1]);
  assert.deepEqual(sc.choicesOf(stepEx.choices), stepEx.choices);
  assert.equal(
    stepEx.choices.find((c) => c.answer === "/pjp-dotfiles-apply-single local")?.label,
    "apply-single (local)",
  );
  const from = steps.indexOf("\n### dotfiles を当てる段\n");
  assert.ok(from >= 0);
  const tableSec = steps.slice(from, steps.indexOf("\n## ", from + 1));
  assert.match(tableSec, /^\| `apply-single \(<マシン>\)` \| `\/pjp-dotfiles-apply-single <マシン>` \|$/m);
});

test("欄の検査: problemBanner は誤りを先に 3 行まで出し、残りを数だけの 1 行にする", () => {
  assert.deepEqual(pc.problemBanner([]), []);
  const p = (level, path) => ({ level, path, msg: "m" });
  const lines = pc.problemBanner([p("警告", "a"), p("警告", "b"), p("誤り", "c"), p("警告", "d"), p("誤り", "")]);
  assert.deepEqual(lines.slice(0, 3), ["⚠ 誤り c: m", "⚠ 誤り (全体): m", "⚠ 警告 a: m"]);
  assert.match(lines[3], /^⚠ ほか 2 件 \(ハブで pjp hub panel check <panel\.json> を打つと全部出る\)$/);
  assert.equal(lines.length, 4);
});

// 頭のコメントの欄の見取り図 ({ a, b: [{ … }], c: "x"|"y" } の形) を読む。( … ) の注は捨て、[...]・[<行>…] は中身を見ない配列にする
function parseShape(text) {
  let s = text;
  for (let prev = null; prev !== s; ) {
    prev = s;
    s = s.replace(/\([^()]*\)/g, " ");
  }
  s = s.replace(/\[\s*(\.\.\.|<[^>]*>…)\s*\]/g, "[ ? ]");
  const toks = s.match(/"[^"]*"|[{}[\]:,|?]|[A-Za-z_][A-Za-z0-9_]*/g);
  let i = 0;
  const eat = (t) => {
    assert.equal(toks[i], t, `見取り図の ${i} 番目は ${t} のはず: ${toks.slice(Math.max(0, i - 5), i + 5).join(" ")}`);
    i++;
  };
  const obj = () => {
    eat("{");
    const fields = {};
    while (toks[i] !== "}") {
      const name = toks[i++];
      let sub = null;
      if (toks[i] === ":") {
        i++;
        if (toks[i] === "[") {
          i++;
          if (toks[i] === "?") {
            i++;
            sub = { opaque: true };
          } else {
            // 形の並び ([{ … }, { … }]) か、どれか ([{ … } | { … }])
            const alts = [obj()];
            while (toks[i] === "|" || (toks[i] === "," && toks[i + 1] === "{")) {
              i++;
              alts.push(obj());
            }
            sub = { alts };
          }
          eat("]");
        } else {
          const tags = [JSON.parse(toks[i++])];
          while (toks[i] === "|") {
            i++;
            tags.push(JSON.parse(toks[i++]));
          }
          sub = { tags };
        }
      }
      fields[name] = sub;
      if (toks[i] === ",") i++;
    }
    eat("}");
    return fields;
  };
  return obj();
}

// 見取り図の形 (alts) と決まりの形 (name) を比べる。tag のある形は、alt ごとに tag の値の variant と比べる (共通の欄は省いてよい)
function compareShape(alts, name, where) {
  const spec = schemaSrc.objects[name];
  const common = Object.keys(spec.fields);
  const sortU = (a) => [...new Set(a)].sort();
  if (spec.tag) {
    const seen = [];
    for (const alt of alts) {
      const tag = alt[spec.tag]?.tags?.[0];
      assert.ok(tag in spec.variants, `${where}: ${spec.tag} ${tag} が決まりに無い`);
      seen.push(tag);
      const variant = Object.keys(spec.variants[tag]);
      const keys = Object.keys(alt);
      for (const k of keys) assert.ok(common.includes(k) || variant.includes(k), `${where} ${tag}: 欄 ${k} が決まりに無い`);
      for (const k of variant) assert.ok(keys.includes(k), `${where} ${tag}: 決まりの欄 ${k} が見取り図に無い`);
      recurseShape(alt, { ...spec.fields, ...spec.variants[tag] }, `${where} ${tag}`);
    }
    assert.deepEqual(sortU(seen), sortU(Object.keys(spec.variants)), `${where}: ${spec.tag} の並び`);
  } else {
    assert.equal(alts.length, 1, where);
    assert.deepEqual(sortU(Object.keys(alts[0])), sortU(common), `${where}: 欄が決まり (${name}) と違う`);
    recurseShape(alts[0], spec.fields, where);
  }
}

function recurseShape(alt, fields, where) {
  for (const [k, sub] of Object.entries(alt)) {
    if (!sub?.alts) continue;
    const of = fields[k]?.of;
    assert.ok(of in schemaSrc.objects, `${where}.${k}: 決まりでは形の配列でない`);
    compareShape(sub.alts, of, `${where}.${k}`);
  }
}

test("欄の検査: 頭のコメントの欄の名前 (panel.json の形・木の行・段の選択肢・Q&A とメモの項目) が決まり (panel.schema.json) と合う", () => {
  const head = readFileSync(join(modDir, "main.js"), "utf8").split(/^import /m, 2)[0];
  const lines = head.split(/\r?\n/).map((l) => l.replace(/^\/\/ ?/, ""));
  // panel.json の形: 見出しの次の行から、「collapsed と done は」の行の前まで
  const from = lines.findIndex((l) => l.startsWith("panel.json の形"));
  const to = lines.findIndex((l, i) => i > from && l.trim().startsWith("collapsed と done は"));
  assert.ok(from >= 0 && to > from, "頭のコメントに「panel.json の形」の塊が無い");
  compareShape([parseShape(lines.slice(from + 1, to).join(" "))], "panel", "panel.json の形");
  // 木の行の形 (「チケット・進み具合・PR の木」の「行の形:」の次の行)
  const rowAt = lines.findIndex((l) => l.trim().startsWith("{ kind, source, id, title"));
  assert.ok(rowAt >= 0, "頭のコメントに木の行の形が無い");
  compareShape([parseShape(lines[rowAt].trim())], "workRow", "木の行");
  // 段の選択肢 (choices ([{ label, answer }]))
  const ch = head.match(/段に choices \(\[(\{[^}]*\})\]\)/);
  assert.ok(ch, "頭のコメントに段の選択肢の形が無い");
  compareShape([parseShape(ch[1])], "choice", "段の選択肢");
  // Q&A とメモの「項目の形は { … }」
  for (const [label, name] of [["// Q&A (type ", "qaItem"], ["// メモ (type ", "memoItem"]]) {
    const at = head.indexOf(label);
    const m = at >= 0 ? head.slice(at).match(/項目の形は (\{[^}]*\})/) : null;
    assert.ok(m, `頭のコメントに ${label} の項目の形が無い`);
    compareShape([parseShape(m[1])], name, `${label}の項目`);
  }
});

test("欄の検査: 読み直すたびに確かめ、panel の頭に警告を出す (問いのペインは questions の分だけ)", async () => {
  const files = new Map();
  const panelPath = "C:/s/hub-panel/panel.json";
  const bad = {
    version: 1,
    questions: [{ id: "q1", title: "t", options: [{ label: "a", text: "x" }] }],
    sections: [{ type: "memo", id: "memo", title: "メモ", items: [{ id: "m1", label: "置き場所", text: "C:\\work\\out" }] }],
  };
  files.set(panelPath, JSON.stringify(bad));
  const { w } = memoPanel(null, {
    readTextFile: async (p) => (files.has(p) ? files.get(p) : null),
    writeTextFile: async (p, text) => {
      files.set(p, text);
    },
  });
  const real = new HubPanel();
  real.init({}, { focus_handle: () => ({ focus() {}, is_focused: () => false }), spawn() {}, notify() {}, timer: { after() {} } });
  const cx = fakeCx();
  await real.reload(cx);
  const memoLine = "⚠ 警告 sections[memo].items[m1].text: 知らない欄 (メモの項目の欄は id・label・value・kind・at・detail・open・children)";
  const qLine = "⚠ 警告 questions[q1].options[0].text: 知らない欄 (問いの選択肢の欄は label・desc・recommended・answer)";
  assert.deepEqual(
    real.problems.map((p) => `⚠ ${pc.problemLine(p)}`),
    [qLine, memoLine],
  );
  let kids = plainKids(real.render(fakeCx()));
  assert.ok(kids.includes(memoLine) && !kids.includes(qLine), inspect(kids));

  w.props = { ...w.props, role: "questions" };
  kids = plainKids(real.render(fakeCx()));
  assert.ok(kids.includes(qLine) && !kids.includes(memoLine), inspect(kids));

  // 読めない中身に書き換わっても、前に読めた中身の検査を残す。直せば消える
  w.props = { ...w.props, role: "summary" };
  files.set(panelPath, '{"sections": [');
  await real.reload(cx);
  assert.match(real.error, /^読めない: /);
  assert.equal(real.problems.length, 2);
  files.set(panelPath, JSON.stringify({ version: 2, sections: [{ type: "memo", id: "memo", items: [{ id: "m1", label: "置き場所", value: "C:\\work\\out" }] }] }));
  await real.reload(cx);
  assert.deepEqual(real.problems, []);
  kids = plainKids(real.render(fakeCx()));
  assert.ok(!kids.some((k) => k.startsWith("⚠ ")), inspect(kids));
});

// ---- pjp mq キュー節 (type "mq") -----------------------------------------------------------------------------------

test("mq 節: repo カード (paused・lease・waiting・merges・releases・actions) を描画し、ボタン押下で send-check 経由送信する", async () => {
  const hcCalls = [];
  const data = {
    version: 1,
    title: "ハブ",
    sections: [
      {
        type: "mq",
        id: "mq-auto",
        title: "merge・release キュー",
        repos: [
          {
            repo: "example/demo",
            paused: true,
            lease: "release (mq-worker)",
            waiting: "残り 42s",
            merges: [{ id: "pr-12", label: "#12", state: "CI 待ち", note: "ABC-1 (t8)" }],
            releases: [{ id: "r1", label: "release (#12)", state: "#12 の merge を待つ", note: "ABC-1 (t8)" }],
            actions: [
              { label: "resume", answer: "pjp mq resume --repo example/demo して" },
              { label: "今すぐ流す", answer: "pjp mq flush --repo example/demo して" },
              { label: "壊れた行", answer: "line1\nline2" },
            ],
          },
        ],
      },
    ],
  };
  assert.deepEqual(pc.checkPanel(PANEL_SCHEMA, data).map(pc.problemLine), []);

  const { v } = memoPanel(data, {
    hc: async (args) => {
      hcCalls.push(args);
      if (args[0] === "send") return { code: 0, stdout: JSON.stringify({ started: true }), stderr: "" };
      if (args[0] === "get") return { code: 0, stdout: JSON.stringify({ state: "live", status: { state: "working" } }), stderr: "" };
      if (args[0] === "read") return { code: 0, stdout: JSON.stringify({ text: "❯ \n", complete: true }), stderr: "" };
      return { code: 0, stdout: "{}", stderr: "" };
    },
  });
  v.mqMsg = {};
  v.mqSending = null;
  const root = v.render(fakeCx());
  const shown = plainKids(root);
  assert.ok(shown.includes("example/demo"), inspect(shown));
  assert.ok(shown.includes("paused"), inspect(shown));
  assert.ok(shown.includes("占有: release (mq-worker)"), inspect(shown));
  assert.ok(shown.includes("残り 42s"), inspect(shown));
  assert.ok(shown.includes("#12"), inspect(shown));
  assert.ok(shown.includes("CI 待ち"), inspect(shown));
  assert.ok(shown.includes("ABC-1 (t8)"), inspect(shown));
  assert.ok(shown.includes("release (#12)"), inspect(shown));
  assert.ok(shown.includes("resume"), inspect(shown));
  assert.ok(shown.includes("今すぐ流す"), inspect(shown));
  // 改行を含む answer は choicesOf が弾き、ボタンを出さない
  assert.ok(!shown.includes("壊れた行"), inspect(shown));

  // resume ボタンをクリック -> hc send + send-check (hc get / hc read) が走る
  const btn = findById(root, "hp-mqa-mq-auto-0-0");
  assert.ok(btn, "resume ボタンが存在する");
  const clickCall = btn.calls.find(([k]) => k === "on_click");
  assert.ok(clickCall, "on_click が付いている");
  const cx = fakeCx();
  clickCall[1]({ click_count: 1 }, cx);
  await cx.done();

  assert.deepEqual(hcCalls[0], ["send", "--", "t1", "pjp mq resume --repo example/demo して"]);
  assert.ok(hcCalls.some((a) => a[0] === "get"), inspect(hcCalls));
  assert.ok(hcCalls.some((a) => a[0] === "read"), inspect(hcCalls));

  const afterShown = plainKids(v.render(fakeCx()));
  assert.ok(
    afterShown.some((s) => s.includes("✓ 「resume」を送った (pjp mq resume --repo example/demo して)")),
    inspect(afterShown),
  );
  assert.equal(v.busy, false);
});

test("mq 節: repos が空なら「(キューはありません)」を出す", () => {
  const data = { version: 1, sections: [{ type: "mq", id: "mq-auto", title: "merge・release キュー", repos: [] }] };
  assert.deepEqual(pc.checkPanel(PANEL_SCHEMA, data).map(pc.problemLine), []);
  const { v } = memoPanel(data);
  const shown = plainKids(v.render(fakeCx()));
  assert.ok(shown.includes("(キューはありません)"), inspect(shown));
});
