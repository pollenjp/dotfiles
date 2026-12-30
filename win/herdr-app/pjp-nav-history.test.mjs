// pjp-nav-history (herdr-app の mod。隣の mods/pjp-nav-history/) の Space 単位履歴ナビゲーション
// (履歴積み上げ・重複抑止・連続 back/forward・途中からの新規移動による forward 切り捨て・削除済み Space スキップ・
// 自己遷移ガードと非同期フォーカス反映・上限トリム・localStorage 永続化と破損耐性・nextCommand・checking ガード) を、
// herdr-app の外 (node) で確かめる。
//
//   node --test win/herdr-app/pjp-nav-history.test.mjs
//
// CI の workflow pjp-spaces が流す。

import { test, before, after, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, copyFileSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const mods = join(here, "mods");

const FAKE_UI = `
const NODE = Symbol.for("pjp-nav-history.fake-node");
export function el(kind, arg) {
  const node = { kind, arg, calls: [], kids: [], props: {}, windowMouseUp: {} };
  const proxy = new Proxy(node, {
    get(target, prop) {
      if (prop === NODE) return target;
      if (typeof prop === "symbol" || prop === "then") return undefined;
      return (...args) => {
        target.calls.push([prop, ...args]);
        if (prop === "on_window_mouse_up") {
          target.windowMouseUp[args[0]] = args[1];
        } else if (prop === "child") {
          target.kids.push(args[0]);
        } else if (prop === "children") {
          target.kids.push(...(args[0] ?? []));
        } else {
          target.props[prop] = args.length <= 1 ? args[0] : args;
        }
        return proxy;
      };
    },
  });
  return proxy;
}
`;

const FAKE_HERDR = `
const S = () => globalThis.__herdr;
export const spaces = () => S().spaces ?? [];
export const focused = () => S().focused ?? null;
export const run = (name, args) => { S().ran.push([name, args]); return null; };
export const checking = () => Boolean(S().checking);
export const nextCommand = () => {
  if (S().commands && S().commands.length > 0) return Promise.resolve(S().commands.shift());
  return new Promise(() => {});
};
`;

let work;
let mod;
let store;

before(async () => {
  work = mkdtempSync(join(tmpdir(), "pjp-nav-history-test-"));
  const pkg = (name, body) => {
    const dir = join(work, "node_modules", name);
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "package.json"), JSON.stringify({ name, type: "module", main: "index.js" }));
    writeFileSync(join(dir, "index.js"), body);
  };
  pkg("fake-ui", FAKE_UI);
  pkg("gpui-kit", `import { el } from "fake-ui"; export class View {} export const div = () => el("div");`);
  pkg("herdr", FAKE_HERDR);
  writeFileSync(join(work, "package.json"), JSON.stringify({ type: "module" }));
  mkdirSync(join(work, "pjp-nav-history"));
  for (const f of ["main.js", "history.js"]) {
    copyFileSync(join(mods, "pjp-nav-history", f), join(work, "pjp-nav-history", f));
  }
  store = new Map();
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    writable: true,
    value: {
      getItem: (k) => (store.has(k) ? store.get(k) : null),
      setItem: (k, v) => store.set(k, String(v)),
      removeItem: (k) => store.delete(k),
      clear: () => store.clear(),
    },
  });
  mod = await import(pathToFileURL(join(work, "pjp-nav-history", "main.js")).href);
});

after(() => {
  if (work) rmSync(work, { recursive: true, force: true });
});

beforeEach(() => {
  store.clear();
  globalThis.__herdr = {
    spaces: [],
    focused: null,
    ran: [],
    checking: false,
    commands: [],
  };
});

const NODE = Symbol.for("pjp-nav-history.fake-node");
const nodeOf = (el) => (el && typeof el === "object" ? el[NODE] : undefined);

function makeSpaces(ids, activeId = null) {
  return ids.map((id) => ({ id, name: id, active: id === activeId }));
}

function makeMemoryStorage(initial = null) {
  const map = new Map();
  if (initial !== null) map.set(mod.STORAGE_KEY, initial);
  let writes = 0;
  return {
    getItem: (k) => (map.has(k) ? map.get(k) : null),
    setItem: (k, v) => {
      writes += 1;
      map.set(k, String(v));
    },
    raw: () => map.get(mod.STORAGE_KEY) ?? null,
    writes: () => writes,
  };
}

// ---- mod.json の形 -------------------------------------------------------------------------------------------------

test("mod.json は place=none で配置される", () => {
  const meta = JSON.parse(readFileSync(join(mods, "pjp-nav-history", "mod.json"), "utf8"));
  assert.equal(meta.place, "none");
  assert.equal(typeof meta.title, "string");
  assert.ok(meta.title.length > 0);
});

// ---- 履歴の積み上げ・同一 Space での重複抑止 ------------------------------------------------------------------------

test("NavHistory: フォーカス遷移を積み上げ、同一 Space 内のペイン移動・再フォーカスでは重複させない", () => {
  const storage = makeMemoryStorage();
  const h = new mod.NavHistory({ storage });

  assert.equal(h.observeFocus("s1", 100), true);
  assert.equal(h.observeFocus("s1", 110), false);
  assert.equal(h.observeFocus(null, 120), false);
  assert.equal(h.observeFocus("", 130), false);
  assert.equal(h.observeFocus("s1", 140), false);
  assert.equal(h.observeFocus("s2", 200), true);
  assert.equal(h.observeFocus("s2", 210), false);
  assert.equal(h.observeFocus("s3", 300), true);

  assert.deepEqual(h.snapshot(), {
    entries: ["s1", "s2", "s3"],
    index: 2,
    pending: null,
  });
  assert.equal(storage.writes(), 3, "変化時のみ localStorage へ書く");
});

// ---- 連続 back / forward と途中からの新規移動による forward 切り捨て ------------------------------------------------

test("NavHistory: 押した回数ぶん連続で back/forward でき、途中からの手動遷移で forward 履歴を切り捨てる", () => {
  const h = new mod.NavHistory();
  const live = new Set(["s1", "s2", "s3", "s4"]);
  h.observeFocus("s1", 100);
  h.observeFocus("s2", 200);
  h.observeFocus("s3", 300);

  // back 1 回目: s3 -> s2
  assert.equal(h.step("back", live, 400), "s2");
  assert.equal(h.observeFocus("s2", 410), false, "自分の遷移で forward が消えない");
  assert.deepEqual(h.snapshot(), { entries: ["s1", "s2", "s3"], index: 1, pending: null });

  // back 2 回目: s2 -> s1
  assert.equal(h.step("back", live, 500), "s1");
  assert.equal(h.observeFocus("s1", 510), false);
  assert.deepEqual(h.snapshot(), { entries: ["s1", "s2", "s3"], index: 0, pending: null });

  // 先頭でさらに back -> null (境界で止まる)
  assert.equal(h.step("back", live, 600), null);
  assert.equal(h.snapshot().index, 0);

  // forward 1 回目: s1 -> s2
  assert.equal(h.step("forward", live, 700), "s2");
  assert.equal(h.observeFocus("s2", 710), false);
  assert.equal(h.snapshot().index, 1);

  // 途中 (s2) から手動で s4 へ移動 -> forward の s3 は切り捨てられる
  assert.equal(h.observeFocus("s4", 800), true);
  assert.deepEqual(h.snapshot(), { entries: ["s1", "s2", "s4"], index: 2, pending: null });
  assert.equal(h.step("forward", live, 900), null);
  assert.equal(h.step("back", live, 910), "s2");
});

// ---- 削除済み Space の自動スキップ・隣接重複回避 --------------------------------------------------------------------

test("NavHistory: 削除済み Space をスキップし、スキップ後に現在 Space と同じ ID が並ぶ場合も通り越す", () => {
  const h = new mod.NavHistory();
  h.observeFocus("s0", 100);
  h.observeFocus("s1", 200);
  h.observeFocus("s2", 300);
  h.observeFocus("s1", 400);
  h.observeFocus("s3", 500);
  // entries = [s0, s1, s2, s1, s3], index = 4

  // s2 が削除された状態で s3 -> back -> s1 (index 3)
  const live = new Set(["s0", "s1", "s3"]);
  assert.equal(h.step("back", live, 600), "s1");
  h.observeFocus("s1", 610);
  assert.equal(h.snapshot().index, 3);

  // さらに back: index 2 (s2) は削除済み、index 1 (s1) は現在の s1 と同一なのでスキップし、index 0 (s0) へ戻る
  assert.equal(h.step("back", live, 700), "s0");
  h.observeFocus("s0", 710);
  assert.equal(h.snapshot().index, 0);

  // forward: index 1 (s1) へ進む
  assert.equal(h.step("forward", live, 800), "s1");
  h.observeFocus("s1", 810);
  assert.equal(h.snapshot().index, 1);

  // さらに forward: index 2 (s2) は削除済み、index 3 (s1) は現在と同一なのでスキップし、index 4 (s3) へ進む
  assert.equal(h.step("forward", live, 900), "s3");
  h.observeFocus("s3", 910);
  assert.equal(h.snapshot().index, 4);

  // 履歴上の遷移先がすべて削除済みなら null
  assert.equal(h.step("back", new Set(["s3"]), 1000), null);
});

// ---- 自己遷移ガード: 連続クリック・非同期反映・途中手動割り込み・タイムアウト復帰 ----------------------------------

test("NavHistory: フォーカス反映前の連続 back/forward クリックでも中間フォーカスや coalescing で履歴を壊さない", () => {
  const h = new mod.NavHistory();
  const live = new Set(["s1", "s2", "s3", "s4"]);
  h.observeFocus("s1", 100);
  h.observeFocus("s2", 200);
  h.observeFocus("s3", 300);
  h.observeFocus("s4", 400);

  // フォーカスがまだ s4 のまま 3 連打で back (s4 -> s3 -> s2 -> s1)
  assert.equal(h.step("back", live, 500), "s3");
  assert.equal(h.observeFocus("s4", 505), false, "未反映の元 Space では pending を消さない");
  assert.equal(h.step("back", live, 510), "s2");
  assert.equal(h.step("back", live, 520), "s1");
  assert.equal(h.snapshot().index, 0);

  // 非同期に s3, s2, s1 の順でフォーカスが届く
  assert.equal(h.observeFocus("s3", 530), false);
  assert.ok(h.snapshot().pending !== null, "途中の s3 では pending を維持");
  assert.equal(h.observeFocus("s2", 540), false);
  assert.ok(h.snapshot().pending !== null, "途中の s2 では pending を維持");
  assert.equal(h.observeFocus("s1", 550), false);
  assert.equal(h.snapshot().pending, null, "最終目的の s1 到着で pending 解除");
  assert.deepEqual(h.snapshot().entries, ["s1", "s2", "s3", "s4"], "forward 履歴がすべて残る");
  assert.equal(h.snapshot().index, 0);

  // 解除直後に手動で s2 を選んだ場合は手動遷移として forward (s3, s4) を切り捨てる
  assert.equal(h.observeFocus("s2", 560), true);
  assert.deepEqual(h.snapshot(), { entries: ["s1", "s2"], index: 1, pending: null });
});

test("NavHistory: 連続クリックの中間フォーカスが coalescing で省かれて最終先のみ届いても pending が正常解除される", () => {
  const h = new mod.NavHistory();
  const live = new Set(["s1", "s2", "s3"]);
  h.observeFocus("s1", 100);
  h.observeFocus("s2", 200);
  h.observeFocus("s3", 300);

  assert.equal(h.step("back", live, 400), "s2");
  assert.equal(h.step("back", live, 410), "s1");
  // s2 が省かれて s1 のみ到着
  assert.equal(h.observeFocus("s1", 430), false);
  assert.equal(h.snapshot().pending, null);
  assert.deepEqual(h.snapshot(), { entries: ["s1", "s2", "s3"], index: 0, pending: null });
});

test("NavHistory: localStorage が例外を投げても落ちずにメモリ上で履歴移動を継続する", () => {
  const brokenStorage = {
    getItem() {
      throw new Error("read denied");
    },
    setItem() {
      throw new Error("quota exceeded");
    },
  };
  const h = new mod.NavHistory({ storage: brokenStorage });
  const live = new Set(["s1", "s2"]);
  assert.equal(h.observeFocus("s1", 100), true);
  assert.equal(h.observeFocus("s2", 200), true);
  assert.equal(h.step("back", live, 300), "s1");
  assert.equal(h.observeFocus("s1", 310), false);
  assert.equal(h.step("forward", live, 400), "s2");
});

test("NavHistory: 連続クリック後に back -> back -> forward しても中間フレームで誤解除しない", () => {
  const h = new mod.NavHistory();
  const live = new Set(["s1", "s2", "s3"]);
  h.observeFocus("s1", 100);
  h.observeFocus("s2", 200);
  h.observeFocus("s3", 300);

  assert.equal(h.step("back", live, 400), "s2");
  assert.equal(h.step("back", live, 410), "s1");
  assert.equal(h.step("forward", live, 420), "s2");
  assert.equal(h.snapshot().index, 1);

  // s2 (1回目) -> s1 (2回目) -> s2 (3回目) が順に届いても forward 履歴 (s3) を維持する
  assert.equal(h.observeFocus("s2", 430), false);
  assert.ok(h.snapshot().pending !== null);
  assert.equal(h.observeFocus("s1", 440), false);
  assert.ok(h.snapshot().pending !== null);
  assert.equal(h.observeFocus("s2", 450), false);
  assert.equal(h.snapshot().pending, null);
  assert.deepEqual(h.snapshot(), { entries: ["s1", "s2", "s3"], index: 1, pending: null });
});

test("NavHistory: 自己遷移の反映待ち中に無関係な Space へ手動遷移したら確定済み位置から積む", () => {
  const h = new mod.NavHistory();
  const live = new Set(["s1", "s2", "s3", "s9"]);
  h.observeFocus("s1", 100);
  h.observeFocus("s2", 200);
  h.observeFocus("s3", 300);

  // s3 -> s2 を要求したが反映前に手動で s9 へ移動
  assert.equal(h.step("back", live, 400), "s2");
  assert.equal(h.observeFocus("s9", 450), true);
  assert.deepEqual(h.snapshot(), { entries: ["s1", "s2", "s3", "s9"], index: 3, pending: null });
});

test("NavHistory: 自己遷移が反映されずタイムアウトしたら元の確定位置へ復帰して整合を保つ", () => {
  const storage = makeMemoryStorage();
  const h = new mod.NavHistory({ storage, pendingTimeoutMs: 1_000 });
  const live = new Set(["s1", "s2", "s3", "s4"]);
  h.observeFocus("s1", 100);
  h.observeFocus("s2", 200);
  h.observeFocus("s3", 300);
  h.observeFocus("s4", 400);
  // index = 3 (s4) -> back to s3 -> 反映成功
  assert.equal(h.step("back", live, 500), "s3");
  h.observeFocus("s3", 520);
  // index = 2 (s3) -> back to s2 したが何らかの理由で反映されず s3 のまま 1000ms 超過
  assert.equal(h.step("back", live, 600), "s2");
  assert.equal(h.snapshot().index, 1);
  assert.equal(h.observeFocus("s3", 1_700), false);
  assert.deepEqual(h.snapshot(), {
    entries: ["s1", "s2", "s3", "s4"],
    index: 2,
    pending: null,
  });
});

// ---- 上限トリム・localStorage 永続化・破損耐性 ----------------------------------------------------------------------

test("NavHistory: 最大件数 (MAX_ENTRIES=100) を超えたら古い方からトリムする", () => {
  const h = new mod.NavHistory({ maxEntries: 5 });
  for (let i = 1; i <= 8; i += 1) {
    h.observeFocus(`s${i}`, i * 100);
  }
  assert.deepEqual(h.snapshot(), {
    entries: ["s4", "s5", "s6", "s7", "s8"],
    index: 4,
    pending: null,
  });
  assert.equal(mod.MAX_ENTRIES, 100);
});

test("deserializeHistory / NavHistory: localStorage から復元でき、破損データや範囲外 index でも落ちない", () => {
  // 正常な永続化と mod リロード相当の復元
  const storage = makeMemoryStorage();
  const h1 = new mod.NavHistory({ storage });
  const live = new Set(["s1", "s2", "s3"]);
  h1.observeFocus("s1", 100);
  h1.observeFocus("s2", 200);
  h1.observeFocus("s3", 300);
  assert.equal(h1.step("back", live, 400), "s2");

  const h2 = new mod.NavHistory({ storage });
  assert.deepEqual(h2.snapshot(), { entries: ["s1", "s2", "s3"], index: 1, pending: null });
  // リロード後に同じ s2 がフォーカスされていれば forward (s3) を維持
  assert.equal(h2.observeFocus("s2", 500), false);
  assert.equal(h2.step("forward", live, 600), "s3");

  // 破損・異常データ
  for (const broken of [
    null,
    "",
    "{broken",
    "null",
    "[]",
    JSON.stringify({ entries: "not-array", index: 0 }),
    JSON.stringify({ entries: [null, 123, ""], index: 0 }),
  ]) {
    assert.deepEqual(mod.deserializeHistory(broken), { entries: [], index: -1 }, String(broken));
  }

  // 不正要素除去・連続重複圧縮・index 追従・上限クランプ
  assert.deepEqual(
    mod.deserializeHistory(JSON.stringify({ entries: ["s1", "", "s1", "s2", 42, "s3"], index: 3 })),
    { entries: ["s1", "s2", "s3"], index: 1 },
  );
  assert.deepEqual(
    mod.deserializeHistory(JSON.stringify({ entries: ["s1", "s2"], index: 999 })),
    { entries: ["s1", "s2"], index: 1 },
  );
  assert.deepEqual(
    mod.deserializeHistory(JSON.stringify({ entries: ["s1", "s2"], index: -5 })),
    { entries: ["s1", "s2"], index: 0 },
  );
  // 上限超過で index が前半にある場合でも index 位置を含む窓で安全にトリムする
  assert.deepEqual(
    mod.deserializeHistory(JSON.stringify({ entries: ["s1", "s2", "s3", "s4", "s5"], index: 1 }), 3),
    { entries: ["s2", "s3", "s4"], index: 0 },
  );
  // 上限超過で index が後半にある場合は末尾寄りの窓を保つ
  assert.deepEqual(
    mod.deserializeHistory(JSON.stringify({ entries: ["s1", "s2", "s3", "s4", "s5"], index: 4 }), 3),
    { entries: ["s3", "s4", "s5"], index: 2 },
  );
});

// ---- currentSpaceId フォールバック ----------------------------------------------------------------------------------

test("currentSpaceId: focused().space を優先し、focused() が null のときは active space へフォールバックする", () => {
  assert.equal(mod.currentSpaceId({ space: "s2" }, makeSpaces(["s1", "s2"], "s1")), "s2");
  assert.equal(mod.currentSpaceId(null, makeSpaces(["s1", "s2"], "s2")), "s2");
  assert.equal(mod.currentSpaceId({}, makeSpaces(["s1", "s2"], null)), null);
});

// ---- View (render / on_window_mouse_up / nextCommand / checking ガード) ---------------------------------------------

test("NavHistoryView: 透明・無枠の div に back/forward の window mouse up を張り、space.select で連続移動する", () => {
  const sps = makeSpaces(["s1", "s2", "s3"], "s1");
  globalThis.__herdr = {
    spaces: sps,
    focused: { space: "s1", tab: "t1", pane: "p1" },
    ran: [],
    checking: false,
    commands: [],
  };
  let notified = 0;
  const cx = { spawn: () => {}, notify: () => { notified += 1; } };
  const view = new mod.default();
  view.init({}, cx);

  const root1 = nodeOf(view.render());
  assert.equal(root1.kind, "div");
  assert.equal(root1.props.id, "pjp-nav-history");
  assert.ok(root1.calls.some(([name]) => name === "size_full"));
  // 透明・無枠: bg / border 系の描画呼び出しを持たない
  assert.equal(root1.calls.some(([name]) => name === "bg" || name.startsWith("border")), false);
  assert.equal(typeof root1.windowMouseUp.back, "function");
  assert.equal(typeof root1.windowMouseUp.forward, "function");

  // 同一 Space 内のペイン変更は積まない
  globalThis.__herdr.focused = { space: "s1", tab: "t2", pane: "p2" };
  view.render();

  // s2 -> s3 へ遷移
  globalThis.__herdr.focused = { space: "s2", tab: "t3", pane: "p3" };
  view.render();
  globalThis.__herdr.focused = { space: "s3", tab: "t4", pane: "p4" };
  const root3 = nodeOf(view.render());

  // サイドボタン back を 2 回連続押下 (フォーカス未反映のまま)
  root3.windowMouseUp.back({ button: "back" }, cx);
  root3.windowMouseUp.back({ button: "back" }, cx);
  assert.deepEqual(globalThis.__herdr.ran, [
    ["space.select", { id: "s2" }],
    ["space.select", { id: "s1" }],
  ]);
  assert.equal(notified, 2);

  // フォーカスが s2 -> s1 と非同期に届いた後、forward で s2 へ進める
  globalThis.__herdr.focused = { space: "s2" };
  view.render();
  globalThis.__herdr.focused = { space: "s1" };
  const rootAfter = nodeOf(view.render());
  rootAfter.windowMouseUp.forward({ button: "forward" }, cx);
  assert.deepEqual(globalThis.__herdr.ran.slice(2), [["space.select", { id: "s2" }]]);

  // localStorage にも保存されている
  const saved = JSON.parse(store.get(mod.STORAGE_KEY));
  assert.deepEqual(saved, { entries: ["s1", "s2", "s3"], index: 1 });
});

test("NavHistoryView: nextCommand() で back / forward を受け、未知のコマンドは無視する", async () => {
  globalThis.__herdr = {
    spaces: makeSpaces(["s1", "s2", "s3"], "s3"),
    focused: { space: "s3" },
    ran: [],
    checking: false,
    commands: ["unknown", "back", "back", "forward", null],
  };
  store.set(mod.STORAGE_KEY, JSON.stringify({ entries: ["s1", "s2", "s3"], index: 2 }));

  const spawned = [];
  const cx = {
    spawn: (fn) => {
      const p = fn(cx);
      spawned.push(p);
      return p;
    },
    notify() {},
  };
  const view = new mod.default();
  view.init({}, cx);
  assert.equal(spawned.length, 1);
  await spawned[0];

  assert.deepEqual(globalThis.__herdr.ran, [
    ["space.select", { id: "s2" }],
    ["space.select", { id: "s1" }],
    ["space.select", { id: "s2" }],
  ]);
});

test("NavHistoryView: checking() 中は spawn・localStorage 書き込み・space.select の副作用を一切起こさない", () => {
  globalThis.__herdr = {
    spaces: makeSpaces(["s1", "s2"], "s2"),
    focused: { space: "s2" },
    ran: [],
    checking: true,
    commands: ["back"],
  };
  let spawnCalls = 0;
  const cx = {
    spawn: () => {
      spawnCalls += 1;
    },
    notify() {},
  };
  const view = new mod.default();
  view.init({}, cx);
  const el = nodeOf(view.render());
  el.windowMouseUp.back({ button: "back" }, cx);
  el.windowMouseUp.forward({ button: "forward" }, cx);

  assert.equal(spawnCalls, 0);
  assert.deepEqual(globalThis.__herdr.ran, []);
  assert.equal(store.size, 0);
});
