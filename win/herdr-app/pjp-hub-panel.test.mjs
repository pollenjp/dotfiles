// pjp-hub-panel (herdr-app の mod。隣の mods/pjp-hub-panel/) の「問いを開くボタン」(main.js の頭のコメントの「問いを開くボタン」) の
// 決まりと、押したときに打つ command を、herdr-app の外 (node) で確かめる。
//
//   node --test win/herdr-app/pjp-hub-panel.test.mjs
//
// CI の workflow pjp-spaces が流す。計算は questions-pane.js をそのまま読む。押したときの動き (openQuestions・openBar) は、pjp-spaces.test.mjs と
// 同じく一時ディレクトリの node_modules に gpui-kit・gpui-base・herdr の偽物を置き、main.js を写した main.mjs を読んで確かめる。偽の要素は
// 呼ばれた builder を控えるだけで、見た目と、mod から pane.split で mod のペインを開けるか・キーボードの先は herdr-app で確かめる。

import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, copyFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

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

const FAKE_UI = `
export function el(kind, arg) {
  const node = { kind, arg, calls: [], kids: [] };
  const proxy = new Proxy(node, {
    get(target, prop) {
      if (prop === "__node") return target;
      if (typeof prop === "symbol" || prop === "then") return undefined;
      return (...args) => {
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
export const hc = async () => ({ code: 1, stdout: "", stderr: "" });
export const theme = () => ({});
export const readTextFile = async () => null;
export const writeTextFile = async () => null;
export const watchFolder = () => Object.assign(new Promise(() => {}), { cancel() {} });
export const nextCommand = () => new Promise(() => {});
export const shared = () => undefined;
export const setShared = () => null;
export const settings = () => ({});
export const openOverlay = () => "overlay";
export const closeOverlay = () => null;
export const appHome = () => "C:/home/.config/herdr-app";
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
  pkg("gpui-base", `import { el } from "fake-ui"; export const v_flex = () => el("v_flex"); export const h_flex = () => el("h_flex"); export const TextView = { markdown: () => el("text") };`);
  pkg("herdr", FAKE_HERDR);
  copyFileSync(join(modDir, "main.js"), join(work, "main.mjs"));
  copyFileSync(join(modDir, "questions-pane.js"), join(work, "questions-pane.js"));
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
