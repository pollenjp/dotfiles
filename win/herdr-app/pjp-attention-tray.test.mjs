// pjp-attention-tray (herdr-app の mod。隣の mods/pjp-attention-tray/) と、表示制御を担う pjp-sidebar-tabs の
// 全会話横断要判断検知・優先度・重複排除・mq-worker 滞留フォールバック・0 件自動非表示・伸縮・rail 表示・クリックジャンプを、
// herdr-app の外 (node) で確かめる。
//
//   node --test win/herdr-app/pjp-attention-tray.test.mjs
//
// CI の workflow pjp-spaces が流す。

import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, copyFileSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const mods = join(here, "mods");

const FAKE_UI = `
const NODE = Symbol.for("pjp-attention-tray.fake-node");
export function el(kind, arg) {
  const node = { kind, arg, calls: [], kids: [], props: {} };
  const proxy = new Proxy(node, {
    get(target, prop) {
      if (prop === NODE) return target;
      if (typeof prop === "symbol" || prop === "then") return undefined;
      return (...args) => {
        target.calls.push([prop, ...args]);
        if (prop === "when") return args[0] ? args[1](proxy) : proxy;
        if (prop === "child") target.kids.push(args[0]);
        else if (prop === "children") target.kids.push(...(args[0] ?? []));
        else target.props[prop] = args.length <= 1 ? args[0] : args;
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
export const panes = () => S().panes ?? [];
export const terminals = () => S().terminals ?? [];
export const agents = () => S().agents ?? [];
export const focused = () => S().focused ?? null;
export const run = (name, args) => { S().events?.push(["run", name, args]); S().ran.push([name, args]); return null; };
export const exec = async (cmd, args, opts) => {
  S().execCalls.push([cmd, args, opts]);
  if (S().execImpl) return S().execImpl(cmd, args, opts);
  return { code: 0, stdout: JSON.stringify({ worker: true, repos: [] }), stderr: "" };
};
export const theme = () => new Proxy({}, { get: (_t, k) => (typeof k === "string" ? "#334455" : undefined) });
export const shared = (k) => (S().shared ?? {})[k];
export const setShared = (k, v) => {
  S().events?.push(["setShared", k, v]);
  S().shared = S().shared ?? {};
  S().shared[k] = v;
  S().sharedWrites.push([k, v]);
};
export const setAgentOrder = (list) => { S().order = list; return null; };
export const layout = () => S().layout;
export const props = () => S().props ?? {};
export const settings = () => S().settings ?? { zoom: 1 };
export const checking = () => Boolean(S().checking);
export const nextCommand = () => S().commands?.shift() ?? new Promise(() => {});
`;

let work;
let tray;
let tabs;
let mq;

before(async () => {
  work = mkdtempSync(join(tmpdir(), "pjp-attention-tray-test-"));
  const pkg = (name, body) => {
    const dir = join(work, "node_modules", name);
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "package.json"), JSON.stringify({ name, type: "module", main: "index.js" }));
    writeFileSync(join(dir, "index.js"), body);
  };
  pkg("fake-ui", FAKE_UI);
  pkg("gpui-kit", `import { el } from "fake-ui"; export class View {} export const div = () => el("div"); export const svg = (p) => el("svg", p); export const image = (p) => el("image", p);`);
  pkg("gpui-base", `import { el } from "fake-ui"; export const v_flex = () => el("v_flex"); export const h_flex = () => el("h_flex"); export const ScrollHandle = { new: () => ({ to: [], scroll_to_item(i) { this.to.push(i); } }) };`);
  pkg("herdr", FAKE_HERDR);
  writeFileSync(join(work, "package.json"), JSON.stringify({ type: "module" }));
  for (const [dir, files] of [
    ["pjp-attention-tray", ["main.js", "attention.js"]],
    ["pjp-sidebar-tabs", ["main.js", "attention.js"]],
    ["pjp-mq-sidebar", ["main.js"]],
  ]) {
    mkdirSync(join(work, dir));
    for (const f of files) copyFileSync(join(mods, dir, f), join(work, dir, f));
  }
  const store = new Map();
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    writable: true,
    value: {
      getItem: (k) => (store.has(k) ? store.get(k) : null),
      setItem: (k, v) => store.set(k, String(v)),
      removeItem: (k) => store.delete(k),
    },
  });
  tray = await import(pathToFileURL(join(work, "pjp-attention-tray", "main.js")).href);
  tabs = await import(pathToFileURL(join(work, "pjp-sidebar-tabs", "main.js")).href);
  mq = await import(pathToFileURL(join(work, "pjp-mq-sidebar", "main.js")).href);
});

after(() => {
  if (work) rmSync(work, { recursive: true, force: true });
});

// ---- 補助 ----------------------------------------------------------------------------------------------------------

const NODE = Symbol.for("pjp-attention-tray.fake-node");
const nodeOf = (el) => (el && typeof el === "object" ? el[NODE] : undefined);
function* walk(el) {
  const n = nodeOf(el) ?? (el && Array.isArray(el.kids) ? el : undefined);
  if (!n) return;
  yield n;
  for (const k of n.kids) yield* walk(k);
}
const findId = (root, id) => [...walk(root)].find((n) => n.props.id === id);
function texts(n) {
  if (!n) return [];
  const out = [];
  for (const k of n.kids) {
    if (typeof k === "string") out.push(k);
    else if (nodeOf(k)) out.push(...texts(nodeOf(k)));
  }
  return out;
}

const CLAUDE = { key: "claude", name: "Claude Code", icon: "icons/claude.svg", tint: false, shell: false, agent: true };
const AGY = { key: "agy", name: "Antigravity", icon: "icons/agy.svg", tint: false, shell: false, agent: true };

function space(id, name, { machine = null, active = false } = {}) {
  const q = (s) => (machine ? `${machine}/${s}` : s);
  return { id: q(id), name, machine, active, tabs: [{ id: q(`${id}-tab1`), index: 1 }] };
}

function term(address, { space: sp, role, repo, ticket, asking, finished, mq: mqLabel, program = CLAUDE, status = "idle", state = "live", name, labels = {} } = {}) {
  const l = { ...labels };
  if (sp) l["herdr.space"] = sp;
  if (role) l["pjp.role"] = role;
  if (repo) l["pjp.mq.repo"] = repo;
  if (ticket) l["pjp.ticket"] = ticket;
  if (asking) l["pjp.asking"] = asking;
  if (finished) l["pjp.finished"] = finished;
  if (mqLabel) l["pjp.mq"] = typeof mqLabel === "string" ? mqLabel : JSON.stringify(mqLabel);
  return { address, state, status, name, program, labels: l };
}

function pane(id, tab, { terminal, program = CLAUDE, status = "idle", focused = false } = {}) {
  return { pane: id, terminal, tab, title: "", cwd: "/tmp/work", program, status, focused };
}

function makeLayout({ sidebarPx = 268, attentionHidden = true, attentionPx = 68, withAttention = true, withMq = true } = {}) {
  const listKids = [{ id: "convo" }, ...(withMq ? [{ id: "mq" }] : []), { id: "spaces" }, { id: "agents" }];
  const sidebarKids = [
    { id: "sidebar-top", type: "block", size: { px: 46 } },
    { id: "sidebar-lists", type: "stack", active: "convo", children: listKids },
    ...(withAttention ? [{ id: "sidebar-attention", type: "block", size: { px: attentionPx }, hidden: attentionHidden, content: { mod: "pjp-attention-tray" } }] : []),
    { id: "sidebar-footer", type: "block", size: { px: 32 } },
  ];
  return {
    id: "root",
    type: "row",
    children: [{ id: "sidebar", type: "column", size: { px: sidebarPx }, children: sidebarKids }],
  };
}

// ---- ファイル一致・スナップショット一致 ----------------------------------------------------------------------------

test("attention.js は pjp-attention-tray と pjp-sidebar-tabs で完全に同一の写し", () => {
  assert.equal(
    readFileSync(join(mods, "pjp-attention-tray", "attention.js"), "utf8"),
    readFileSync(join(mods, "pjp-sidebar-tabs", "attention.js"), "utf8"),
  );
});

test("extractMqSnapshot は pjp-attention-tray と pjp-mq-sidebar で同一の決定的 JSON を返す", () => {
  const raw = {
    worker: true,
    repos: [
      {
        repo: "github.com/example-org/app-beta",
        paused: false,
        merge_breaker: null,
        release_breaker: "bump PR failed",
        lease: null,
        lease_activity: null,
        viewed_at: "2026-12-27T12:00:00Z",
      },
      {
        repo: "github.com/example-org/app-alpha",
        paused: false,
        merge_breaker: null,
        release_breaker: null,
        lease: {
          owner: "mq-worker:box1/t10",
          purpose: "release",
          expires_at: "2026-12-27T13:00:00Z",
          worker: { name: "pjp-mq-rel-alpha-0001", terminal: "box1/t10" },
        },
        lease_activity: { kind: "creating_bump_pr", summary: "版上げ PR を作成中" },
        viewed_at: "2026-12-27T12:00:05Z",
      },
      {
        repo: "github.com/example-org/app-idle",
        paused: false,
        merge_breaker: null,
        release_breaker: null,
        lease: null,
        lease_activity: null,
      },
    ],
  };
  const a = tray.extractMqSnapshot(raw);
  const b = mq.extractMqSnapshot(raw);
  assert.deepEqual(a, b);
  assert.deepEqual(
    a.repos.map((r) => r.repo),
    ["github.com/example-org/app-alpha", "github.com/example-org/app-beta"],
    "idle repo は含めず、slug 昇順で決定的",
  );
  // タイムスタンプ (viewed_at / expires_at) が変わってもスナップショットは不変
  raw.repos[0].viewed_at = "2026-12-27T12:59:59Z";
  raw.repos[1].lease.expires_at = "2026-12-27T13:59:59Z";
  assert.deepEqual(tray.extractMqSnapshot(raw), a);
});

// ---- 全会話横断検知・優先度・重複排除 ------------------------------------------------------------------------------

test("collectAttention: 優先度順 (asking > error > blocked > mq-action > mq-repo > mq-stalled) と同一端末の 1 行統合", () => {
  const now = 1_700_000_100_000;
  const sps = [
    space("s-hub", "ABC-1 ハブ会話"),
    space("s-child", "A dotfiles: 子", { machine: "box1" }),
    space("s-plain", "一般作業"),
    space("s-mq1", "mq release: app-alpha", { machine: "box1" }),
    space("s-mq2", "mq release: app-gamma", { machine: "box1" }),
  ];
  const ts = [
    // 1. pjp.asking + blocked + pjp.mq action が同一端末に重複 → 1 行 (asking) に統合
    term("t1", {
      space: "s-hub",
      role: "hub",
      ticket: "ABC-1",
      asking: "案 1 と案 2 のどちらにするか",
      mq: { state: "action", count: 1, text: "app#10 要修正" },
      status: "blocked",
      program: CLAUDE,
    }),
    // 2. 子会話が error
    term("box1/t2", { space: "s-child", role: "child", status: "error", program: AGY }),
    // 3. 一般エージェント (role なし) が blocked
    term("t3", { space: "s-plain", status: "blocked", program: CLAUDE }),
    // 4. ハブに pjp.mq action のみ (pane 無し → peek)
    term("t4", { role: "hub", ticket: "ABC-4", mq: { state: "action", count: 2, text: "app-delta#5 conflict" }, status: "idle" }),
    // 5. mq-worker に pjp.asking が付いた → 優先度 1 (asking) で拾う
    term("box1/t5", {
      space: "s-mq1",
      role: "mq-worker",
      repo: "github.com/example-org/app-alpha",
      asking: "major 変更を検出: 次版の判断が必要",
      status: "done",
      program: AGY,
    }),
    // 6. mq-worker が pjp.asking 付け忘れで done のまま 60 秒滞留 (creating_bump_pr) → フォールバック検知
    term("box1/t6", {
      space: "s-mq2",
      role: "mq-worker",
      repo: "github.com/example-org/app-gamma",
      status: "done",
      program: AGY,
    }),
    // 終了済み端末は無視
    term("t-dead", { asking: "dead", state: "exited", status: "error" }),
  ];
  const ps = [
    pane("p1", "s-hub-tab1", { terminal: "t1", status: "blocked", program: CLAUDE }),
    pane("box1/p2", "box1/s-child-tab1", { terminal: "box1/t2", status: "error", program: AGY }),
    pane("p3", "s-plain-tab1", { terminal: "t3", status: "blocked", program: CLAUDE }),
    pane("box1/p5", "box1/s-mq1-tab1", { terminal: "box1/t5", status: "done", program: AGY }),
    pane("box1/p6", "box1/s-mq2-tab1", { terminal: "box1/t6", status: "done", program: AGY }),
  ];
  const ags = [
    { address: "box1/t6", pane: "box1/p6", space: "box1/s-mq2", space_name: "mq release: app-gamma", status: "done", since: now - 60_000, program: AGY },
  ];
  const snap = tray.extractMqSnapshot({
    repos: [
      {
        repo: "github.com/example-org/app-beta",
        paused: false,
        release_breaker: "版上げ PR の CI が連続失敗",
        lease: null,
        lease_activity: null,
      },
      {
        repo: "github.com/example-org/app-gamma",
        paused: false,
        lease: { owner: "mq-worker:box1/t6", purpose: "release", worker: { terminal: "box1/t6" } },
        lease_activity: { kind: "creating_bump_pr" },
      },
    ],
  });

  const items = tray.collectAttention({ terminals: ts, spaces: sps, panes: ps, agents: ags, mqSnapshot: snap, now });
  assert.deepEqual(
    items.map((it) => [it.key, it.kind, it.badge]),
    [
      ["term:t1", "asking", "問い・確認"],
      ["term:box1/t5", "asking", "問い"],
      ["term:box1/t2", "error", "エラー"],
      ["term:t3", "blocked", "確認待ち"],
      ["term:t4", "mq-action", "MQ"],
      ["mq-repo:github.com/example-org/app-beta", "mq-repo", "MQ"],
      ["term:box1/t6", "mq-stalled", "滞留"],
    ],
  );
  // t1 は 1 行に統合され、併発情報が tooltip に載る
  assert.match(items[0].tooltip, /併発: 確認待ち/);
  assert.match(items[0].tooltip, /併発: MQ: app#10 要修正/);
  // ジャンプ先コマンド確認
  const root = makeLayout();
  assert.deepEqual(tray.jumpCommands(items[0], root), [
    ["space.select", { id: "s-hub" }],
    ["pane.focus", { pane: "p1" }],
  ]);
  assert.deepEqual(tray.jumpCommands(items[4], root), [["terminal.peek", { terminal: "t4" }]]);
  assert.deepEqual(tray.jumpCommands(items[5], root), [["layout.select", { stack: "sidebar-lists", child: "mq" }]]);
});

// ---- mq-worker フォールバック誤検知防止 ----------------------------------------------------------------------------

test("mq-worker フォールバック: 正常終了・PR 作成済み・旧ワーカー・猶予未満・working・finished は誤検知しない", () => {
  const now = 1_700_000_100_000;
  const sps = [space("sw1", "mq release: app-alpha", { machine: "box1" })];
  const ps = [pane("box1/pw1", "box1/sw1-tab1", { terminal: "box1/tw1", status: "done", program: AGY })];
  const makeWorker = (overrides = {}) => term("box1/tw1", { space: "sw1", role: "mq-worker", repo: "github.com/example-org/app-alpha", status: "done", program: AGY, ...overrides });
  const makeAgent = (since, status = "done") => [{ address: "box1/tw1", pane: "box1/pw1", space: "box1/sw1", status, since, program: AGY }];

  // 1. 正常に PR を作成し終わり lease が外れた片付け待ちワーカー → 0 件
  assert.equal(
    tray.collectAttention({
      terminals: [makeWorker()],
      spaces: sps,
      panes: ps,
      agents: makeAgent(now - 600_000),
      mqSnapshot: tray.extractMqSnapshot({ repos: [{ repo: "github.com/example-org/app-alpha", lease: null }] }),
      now,
    }).length,
    0,
    "lease 解除済みなら誤検知しない",
  );

  // 2. PR 作成済みで lease_activity が bump_pr へ移行済み → 0 件
  assert.equal(
    tray.collectAttention({
      terminals: [makeWorker()],
      spaces: sps,
      panes: ps,
      agents: makeAgent(now - 600_000),
      mqSnapshot: tray.extractMqSnapshot({
        repos: [
          {
            repo: "github.com/example-org/app-alpha",
            lease: { owner: "mq-worker:box1/tw1", purpose: "release", worker: { terminal: "box1/tw1" } },
            lease_activity: { kind: "bump_pr" },
          },
        ],
      }),
      now,
    }).length,
    0,
    "bump_pr へ移行済みなら誤検知しない",
  );

  // 3. 同じ repo で別の新ワーカー (box1/tw2) が lease を持っている間の旧ワーカー (box1/tw1) → 0 件
  assert.equal(
    tray.collectAttention({
      terminals: [makeWorker()],
      spaces: sps,
      panes: ps,
      agents: makeAgent(now - 600_000),
      mqSnapshot: tray.extractMqSnapshot({
        repos: [
          {
            repo: "github.com/example-org/app-alpha",
            lease: { owner: "mq-worker:box1/tw2", purpose: "release", worker: { terminal: "box1/tw2" } },
            lease_activity: { kind: "creating_bump_pr" },
          },
        ],
      }),
      now,
    }).length,
    0,
    "端末 ID が一致しない旧ワーカーは誤検知しない",
  );

  // 4. creating_bump_pr の lease を持つが done になって 20 秒 (猶予 45 秒未満: PR 作成直後の pjp mq tick 待ち) → 0 件
  const activeSnap = tray.extractMqSnapshot({
    repos: [
      {
        repo: "github.com/example-org/app-alpha",
        lease: { owner: "mq-worker:box1/tw1", purpose: "release", worker: { terminal: "box1/tw1" } },
        lease_activity: { kind: "creating_bump_pr" },
      },
    ],
  });
  assert.equal(
    tray.collectAttention({
      terminals: [makeWorker()],
      spaces: sps,
      panes: ps,
      agents: makeAgent(now - 20_000),
      mqSnapshot: activeSnap,
      now,
    }).length,
    0,
    "猶予 45 秒未満は誤検知しない",
  );

  // 5. 猶予 45 秒に達したらフォールバック検知する
  const hit = tray.collectAttention({
    terminals: [makeWorker()],
    spaces: sps,
    panes: ps,
    agents: makeAgent(now - tray.STALL_GRACE_MS),
    mqSnapshot: activeSnap,
    now,
  });
  assert.equal(hit.length, 1);
  assert.equal(hit[0].kind, "mq-stalled");

  // 6. pjp.finished が付いているワーカーは誤検知しない
  assert.equal(
    tray.collectAttention({
      terminals: [makeWorker({ finished: "2026-12-27T12:00+09:00" })],
      spaces: sps,
      panes: ps,
      agents: makeAgent(now - 600_000),
      mqSnapshot: activeSnap,
      now,
    }).length,
    0,
    "pjp.finished 付きは誤検知しない",
  );

  // 7. AgentInfo.since が null でも syncIdleTracker が初回観測時刻から 45 秒後に検知し、working に戻ればリセットする
  const t0 = 1_700_000_000_000;
  const tr1 = tray.syncIdleTracker(new Map(), { terminals: [makeWorker()], panes: ps, agents: makeAgent(null), mqSnapshot: activeSnap, now: t0 });
  assert.equal(tr1.hasPendingGrace, true);
  assert.equal(
    tray.collectAttention({ terminals: [makeWorker()], spaces: sps, panes: ps, agents: makeAgent(null), mqSnapshot: activeSnap, idleSinceMap: tr1.nextMap, now: t0 + 30_000 }).length,
    0,
  );
  const tr2 = tray.syncIdleTracker(tr1.nextMap, { terminals: [makeWorker()], panes: ps, agents: makeAgent(null), mqSnapshot: activeSnap, now: t0 + 46_000 });
  assert.equal(tr2.hasPendingGrace, false);
  assert.equal(
    tray.collectAttention({ terminals: [makeWorker()], spaces: sps, panes: ps, agents: makeAgent(null), mqSnapshot: activeSnap, idleSinceMap: tr2.nextMap, now: t0 + 46_000 }).length,
    1,
  );
  // working に戻ると追跡がリセットされる
  const workingPane = [pane("box1/pw1", "box1/sw1-tab1", { terminal: "box1/tw1", status: "working", program: AGY })];
  const tr3 = tray.syncIdleTracker(tr2.nextMap, { terminals: [makeWorker({ status: "working" })], panes: workingPane, agents: makeAgent(null, "working"), mqSnapshot: activeSnap, now: t0 + 50_000 });
  assert.equal(tr3.nextMap.size, 0);
});

// ---- 0 件自動非表示・件数別高さ伸縮・rail 動作 ---------------------------------------------------------------------

test("trayHeightPx / trayLayoutPlan: 0 件は layout.hide、1〜4 件は自動伸縮、5 件以上は上限頭打ち、rail は 36px", () => {
  assert.equal(tray.trayHeightPx(0, false), 0);
  assert.equal(tray.trayHeightPx(1, false), 68);
  assert.equal(tray.trayHeightPx(2, false), 104);
  assert.equal(tray.trayHeightPx(3, false), 140);
  assert.equal(tray.trayHeightPx(4, false), 176);
  assert.equal(tray.trayHeightPx(5, false), 184);
  assert.equal(tray.trayHeightPx(20, false), 184);
  assert.equal(tray.trayHeightPx(1, true), 36);
  assert.equal(tray.trayHeightPx(5, true), 36);

  // 既に hidden で 0 件 → コマンド不要
  assert.deepEqual(tray.trayLayoutPlan(makeLayout({ attentionHidden: true }), 0, false).commands, []);
  // 表示中に 0 件 → layout.hide のみ
  assert.deepEqual(tray.trayLayoutPlan(makeLayout({ attentionHidden: false, attentionPx: 104 }), 0, false).commands, [
    ["layout.hide", { id: "sidebar-attention" }],
  ]);
  // hidden (68px) で 1 件 → layout.show のみ (px は既に 68 で一致)
  assert.deepEqual(tray.trayLayoutPlan(makeLayout({ attentionHidden: true, attentionPx: 68 }), 1, false).commands, [
    ["layout.show", { id: "sidebar-attention" }],
  ]);
  // hidden (68px) で 2 件 → layout.show + layout.resize(104)
  assert.deepEqual(tray.trayLayoutPlan(makeLayout({ attentionHidden: true, attentionPx: 68 }), 2, false).commands, [
    ["layout.show", { id: "sidebar-attention" }],
    ["layout.resize", { id: "sidebar-attention", px: 104 }],
  ]);
  // rail 時は 36px へリサイズ
  assert.deepEqual(tray.trayLayoutPlan(makeLayout({ sidebarPx: 44, attentionHidden: false, attentionPx: 104 }), 2, true).commands, [
    ["layout.resize", { id: "sidebar-attention", px: 36 }],
  ]);
  // sidebar-attention 不在のレイアウトでは何も発行しない
  assert.deepEqual(tray.trayLayoutPlan(makeLayout({ withAttention: false }), 3, false).commands, []);
});

test("pjp-sidebar-tabs: 要判断件数の増減に応じて layout.show/resize/hide を差分時のみ発行し、MQ ポーリングでスナップショットを共有する", async () => {
  const timers = [];
  const spawned = [];
  const cx = {
    timer: { every: (ms, f) => timers.push([ms, f]) },
    spawn: (f) => {
      const p = f(cx);
      spawned.push(p);
      return p;
    },
    notify() {},
  };
  const breakerStatus = JSON.stringify({
    worker: true,
    repos: [
      {
        repo: "github.com/example-org/app-beta",
        paused: false,
        merge_breaker: null,
        release_breaker: "CI failed",
        lease: null,
        lease_activity: null,
      },
    ],
  });
  globalThis.__herdr = {
    spaces: [space("s1", "ABC-1 ハブ")],
    panes: [pane("p1", "s1-tab1", { terminal: "t1", status: "idle" })],
    terminals: [term("t1", { space: "s1", role: "hub", status: "idle" })],
    agents: [],
    shared: {},
    sharedWrites: [],
    ran: [],
    execCalls: [],
    execImpl: async () => ({ code: 0, stdout: breakerStatus, stderr: "" }),
    checking: false,
    layout: makeLayout({ attentionHidden: true, attentionPx: 68 }),
    props: { stack: "sidebar-lists" },
    commands: [],
  };

  const view = new tabs.default();
  view.init({}, cx);
  // 初回 MQ ポーリング完了を待つ (commands ループは pending のままなので 2 番目のみ待つ)
  await spawned[1];
  assert.equal(timers.length, 1);
  assert.equal(timers[0][0], tabs.MQ_POLL_EVERY);
  assert.equal(globalThis.__herdr.shared[tray.MQ_SNAPSHOT_KEY].repos.length, 1);
  assert.equal(globalThis.__herdr.shared["pjp.mq.attention"], 1);

  // 1 件 (mq-repo のみ → 単一ブロック 68px) あり → render で layout.show が 1 回だけ発行される
  view.render();
  assert.deepEqual(globalThis.__herdr.ran, [["layout.show", { id: "sidebar-attention" }]]);
  // layout 反映前の再 render では同じ目標コマンドを二重発行しない
  view.render();
  assert.equal(globalThis.__herdr.ran.length, 1, "反映前の連続 render で重複発行しない");

  // layout 反映後 + 通常会話 pjp.asking 追加 (MQ 1 + 会話 1 → 2 ブロック 138px) → layout.resize(138) のみ発行
  globalThis.__herdr.layout = makeLayout({ attentionHidden: false, attentionPx: 68 });
  globalThis.__herdr.terminals[0].labels["pjp.asking"] = "方針を確認してください";
  view.render();
  assert.deepEqual(globalThis.__herdr.ran.slice(1), [["layout.resize", { id: "sidebar-attention", px: 138 }]]);

  // 0 件に戻ると layout.hide が 1 回だけ発行される
  globalThis.__herdr.layout = makeLayout({ attentionHidden: false, attentionPx: 138 });
  delete globalThis.__herdr.terminals[0].labels["pjp.asking"];
  globalThis.__herdr.shared[tray.MQ_SNAPSHOT_KEY] = { repos: [] };
  view.render();
  assert.deepEqual(globalThis.__herdr.ran.slice(2), [["layout.hide", { id: "sidebar-attention" }]]);
});

// ---- pjp-attention-tray 描画 (2 ブロック分離・独立スクロール・rail 優先ジャンプ) -----------------------------------

test("pjp-attention-tray render(): 2 ブロック独立スクロール描画・クリックジャンプ・rail の MQ 優先ジャンプとグループ化ツールチップ", () => {
  const sps = [space("s1", "ABC-1 ハブ")];
  const ps = [pane("p1", "s1-tab1", { terminal: "t1", status: "idle", program: CLAUDE })];
  const ts = [term("t1", { space: "s1", role: "hub", asking: "デプロイ先を選んでください", status: "idle", program: CLAUDE })];
  const snap = tray.extractMqSnapshot({
    repos: [{ repo: "github.com/example-org/app-beta", paused: true, pause_reason: "メンテ中" }],
  });
  globalThis.__herdr = {
    spaces: sps,
    panes: ps,
    terminals: ts,
    agents: [],
    shared: { [tray.MQ_SNAPSHOT_KEY]: snap },
    sharedWrites: [],
    events: [],
    ran: [],
    execCalls: [],
    checking: true,
    layout: makeLayout({ sidebarPx: 268, attentionHidden: false, attentionPx: 138 }),
    props: { stack: "sidebar-lists" },
  };
  const view = new tray.default();
  view.init({}, { timer: { every() {} } });

  const wide = view.render();
  // 2 ブロック + 仕切りハンドル + 上端ハンドルが描画され、別々の ScrollHandle を持つ
  assert.ok(findId(wide, "attention-top-handle"));
  assert.ok(findId(wide, "attention-split-handle"));
  assert.ok(texts(findId(wide, "attention-header-mq")).includes("MQ 要判断 (1)"));
  assert.ok(texts(findId(wide, "attention-header-other")).includes("会話の要判断 (1)"));
  const mqList = findId(wide, "attention-list-mq");
  const otherList = findId(wide, "attention-list-other");
  assert.ok(mqList && otherList);
  assert.notEqual(mqList.props.track_scroll, otherList.props.track_scroll, "MQ と会話で独立した ScrollHandle を使う");
  assert.equal(mqList.props.track_scroll, view.scrollMq);
  assert.equal(otherList.props.track_scroll, view.scrollOther);

  const askRow = findId(wide, "attention-item-term:t1");
  assert.ok(askRow);
  assert.ok(texts(askRow).includes("ABC-1 ハブ"));
  assert.ok(texts(askRow).includes("デプロイ先を選んでください"));
  askRow.props.on_click();
  assert.deepEqual(globalThis.__herdr.ran, [
    ["space.select", { id: "s1" }],
    ["pane.focus", { pane: "p1" }],
  ]);

  const mqRow = findId(wide, "attention-item-mq-repo:github.com/example-org/app-beta");
  assert.ok(mqRow);
  mqRow.props.on_click();
  assert.deepEqual(globalThis.__herdr.ran.slice(2), [["layout.select", { stack: "sidebar-lists", child: "mq" }]]);

  // rail 表示 (44px): コンパクトバッジ (!2) を出し、ツールチップは MQ 先頭→会話、クリックは MQ 最優先項目へジャンプ
  globalThis.__herdr.ran = [];
  globalThis.__herdr.layout = makeLayout({ sidebarPx: 44, attentionHidden: false, attentionPx: 36 });
  const rail = view.render();
  assert.equal(findId(rail, "attention-header-mq"), undefined);
  assert.equal(findId(rail, "attention-header-other"), undefined);
  const badge = findId(rail, "attention-rail-badge");
  assert.ok(badge);
  assert.deepEqual(texts(badge), ["!2"]);
  const tip = badge.props.tooltip;
  assert.match(tip, /要判断 \(2\)/);
  assert.ok(tip.indexOf("MQ 要判断 (1)") > 0);
  assert.ok(tip.indexOf("会話の要判断 (1)") > tip.indexOf("MQ 要判断 (1)"), "MQ 要判断が先・会話の要判断が後");
  badge.props.on_click();
  assert.deepEqual(globalThis.__herdr.ran, [["layout.select", { stack: "sidebar-lists", child: "mq" }]]);

  // MQ が 0 件 (会話のみ) の rail では、ツールチップから MQ を省き、クリックで会話の最優先項目へジャンプ
  globalThis.__herdr.ran = [];
  globalThis.__herdr.shared[tray.MQ_SNAPSHOT_KEY] = { repos: [] };
  const railOtherOnly = view.render();
  const badgeOther = findId(railOtherOnly, "attention-rail-badge");
  assert.ok(badgeOther);
  assert.deepEqual(texts(badgeOther), ["!1"]);
  assert.doesNotMatch(badgeOther.props.tooltip, /MQ 要判断/);
  assert.match(badgeOther.props.tooltip, /会話の要判断 \(1\)/);
  badgeOther.props.on_click();
  assert.deepEqual(globalThis.__herdr.ran, [
    ["space.select", { id: "s1" }],
    ["pane.focus", { pane: "p1" }],
  ]);

  // 片方のみ (会話のみ) の展開表示: MQ ヘッダーと仕切りハンドルを出さない
  globalThis.__herdr.layout = makeLayout({ sidebarPx: 268, attentionHidden: false, attentionPx: 68 });
  const otherOnly = view.render();
  assert.ok(findId(otherOnly, "attention-top-handle"));
  assert.equal(findId(otherOnly, "attention-header-mq"), undefined);
  assert.equal(findId(otherOnly, "attention-split-handle"), undefined);
  assert.ok(findId(otherOnly, "attention-header-other"));

  // 片方のみ (MQ のみ) の展開表示: 会話ヘッダーと仕切りハンドルを出さない
  globalThis.__herdr.terminals = [];
  globalThis.__herdr.shared[tray.MQ_SNAPSHOT_KEY] = snap;
  const mqOnly = view.render();
  assert.ok(findId(mqOnly, "attention-top-handle"));
  assert.ok(findId(mqOnly, "attention-header-mq"));
  assert.equal(findId(mqOnly, "attention-split-handle"), undefined);
  assert.equal(findId(mqOnly, "attention-header-other"), undefined);
});

// ---- MQ / 会話分類・分割高さ計算・ドラッグ・競合防止 ----------------------------------------------------------------

test("partitionAttention / isMq: mq-worker 全種別・mq-action・mq-repo を MQ 側、通常会話 asking/error/blocked を会話側へ分類する", () => {
  const now = 1_700_000_100_000;
  const sps = [
    space("s-hub", "ABC-1 ハブ"),
    space("s-child", "A dotfiles: 子", { machine: "box1" }),
    space("s-plain", "一般作業"),
    space("s-mq-ask", "mq release: app-a", { machine: "box1" }),
    space("s-mq-err", "mq release: app-b", { machine: "box1" }),
    space("s-mq-blk", "mq release: app-c", { machine: "box1" }),
    space("s-mq-act", "mq release: app-d", { machine: "box1" }),
    space("s-mq-stl", "mq release: app-e", { machine: "box1" }),
  ];
  const ts = [
    // 通常会話 (asking + pjp.mq 併発でも通常会話側)
    term("t-hub", { space: "s-hub", role: "hub", asking: "案 A/B 選択", mq: { state: "action", count: 1, text: "x" }, status: "idle" }),
    // 通常会話 error / blocked
    term("box1/t-child", { space: "s-child", role: "child", status: "error" }),
    term("t-plain", { space: "s-plain", status: "blocked" }),
    // 他端末の mq-action → MQ 側
    term("t-hub-mq", { role: "hub", mq: { state: "action", count: 1, text: "merge conflict" }, status: "idle" }),
    // mq-worker の全種別 → すべて MQ 側
    term("box1/t-mq-ask", { space: "s-mq-ask", role: "mq-worker", repo: "github.com/example-org/app-a", asking: "major 確認", status: "done" }),
    term("box1/t-mq-err", { space: "s-mq-err", role: "mq-worker", repo: "github.com/example-org/app-b", status: "error" }),
    term("box1/t-mq-blk", { space: "s-mq-blk", role: "mq-worker", repo: "github.com/example-org/app-c", status: "blocked" }),
    term("box1/t-mq-act", { space: "s-mq-act", role: "mq-worker", repo: "github.com/example-org/app-d", mq: { state: "action", count: 1, text: "手動介入" }, status: "idle" }),
    term("box1/t-mq-stl", { space: "s-mq-stl", role: "mq-worker", repo: "github.com/example-org/app-e", status: "done" }),
  ];
  const ps = [
    pane("p-hub", "s-hub-tab1", { terminal: "t-hub", status: "idle" }),
    pane("box1/p-child", "box1/s-child-tab1", { terminal: "box1/t-child", status: "error" }),
    pane("p-plain", "s-plain-tab1", { terminal: "t-plain", status: "blocked" }),
    pane("box1/p-mq-ask", "box1/s-mq-ask-tab1", { terminal: "box1/t-mq-ask", status: "done" }),
    pane("box1/p-mq-err", "box1/s-mq-err-tab1", { terminal: "box1/t-mq-err", status: "error" }),
    pane("box1/p-mq-blk", "box1/s-mq-blk-tab1", { terminal: "box1/t-mq-blk", status: "blocked" }),
    pane("box1/p-mq-act", "box1/s-mq-act-tab1", { terminal: "box1/t-mq-act", status: "idle" }),
    pane("box1/p-mq-stl", "box1/s-mq-stl-tab1", { terminal: "box1/t-mq-stl", status: "done" }),
  ];
  const ags = [
    { address: "box1/t-mq-stl", pane: "box1/p-mq-stl", space: "box1/s-mq-stl", status: "done", since: now - 60_000, program: AGY },
  ];
  const snap = tray.extractMqSnapshot({
    repos: [
      { repo: "github.com/example-org/app-e", lease: { owner: "mq-worker:box1/t-mq-stl", purpose: "release", worker: { terminal: "box1/t-mq-stl" } }, lease_activity: { kind: "creating_bump_pr" } },
      { repo: "github.com/example-org/app-f", release_breaker: "bump failed" },
    ],
  });

  const items = tray.collectAttention({ terminals: ts, spaces: sps, panes: ps, agents: ags, mqSnapshot: snap, now });
  const { mq: mqItems, other: otherItems } = tray.partitionAttention(items);

  assert.deepEqual(
    mqItems.map((it) => [it.key, it.kind, it.isMq, it.group]),
    [
      ["term:box1/t-mq-ask", "asking", true, "mq"],
      ["term:box1/t-mq-err", "error", true, "mq"],
      ["term:box1/t-mq-blk", "blocked", true, "mq"],
      ["term:t-hub-mq", "mq-action", true, "mq"],
      ["term:box1/t-mq-act", "mq-action", true, "mq"],
      ["mq-repo:github.com/example-org/app-f", "mq-repo", true, "mq"],
      ["term:box1/t-mq-stl", "mq-stalled", true, "mq"],
    ],
  );
  assert.deepEqual(
    otherItems.map((it) => [it.key, it.kind, it.isMq, it.group]),
    [
      ["term:t-hub", "asking", false, "other"],
      ["term:box1/t-child", "error", false, "other"],
      ["term:t-plain", "blocked", false, "other"],
    ],
  );
  // railTopItem は MQ 側の最優先 (mq-worker の asking) を選ぶ
  assert.equal(tray.railTopItem(items).key, "term:box1/t-mq-ask");
});

test("trayHeightPx / trayLayoutPlan: 2 ブロック自動高さ・ユーザー手動高さ優先・クランプ・リセット復帰・0 件と rail 優先", () => {
  // 片方のみ: 現行と同じ単一ブロック高さ (68..184)
  assert.equal(tray.trayHeightPx({ mqCount: 0, otherCount: 0 }, false), 0);
  assert.equal(tray.trayHeightPx({ mqCount: 1, otherCount: 0 }, false), 68);
  assert.equal(tray.trayHeightPx({ mqCount: 0, otherCount: 3 }, false), 140);
  assert.equal(tray.trayHeightPx({ mqCount: 6, otherCount: 0 }, false), 184);

  // 両方あり: 2 ブロック自動高さ (138..282)
  assert.equal(tray.trayHeightPx({ mqCount: 1, otherCount: 1 }, false), 138);
  assert.equal(tray.trayHeightPx({ mqCount: 1, otherCount: 2 }, false), 174);
  assert.equal(tray.trayHeightPx({ mqCount: 2, otherCount: 1 }, false), 174);
  assert.equal(tray.trayHeightPx({ mqCount: 2, otherCount: 2 }, false), 210);
  assert.equal(tray.trayHeightPx({ mqCount: 2, otherCount: 3 }, false), 246);
  assert.equal(tray.trayHeightPx({ mqCount: 3, otherCount: 3 }, false), 282);
  assert.equal(tray.trayHeightPx({ mqCount: 8, otherCount: 8 }, false), 282);

  // ユーザー手動高さ: 適用と安全クランプ (単一最小 68 / 2 ブロック最小 138 / 最大 640)
  assert.equal(tray.trayHeightPx({ mqCount: 1, otherCount: 1 }, false, { userHeight: 320 }), 320);
  assert.equal(tray.trayHeightPx({ mqCount: 1, otherCount: 1 }, false, { userHeight: 90 }), 138, "2 ブロック時は両ブロック 1 行分 (138px) を下回らない");
  assert.equal(tray.trayHeightPx({ mqCount: 1, otherCount: 0 }, false, { userHeight: 90 }), 90, "単一ブロック時は 68px 以上ならそのまま維持");
  assert.equal(tray.trayHeightPx({ mqCount: 1, otherCount: 0 }, false, { userHeight: 20 }), 68, "単一ブロック最小 68px クランプ");
  assert.equal(tray.trayHeightPx({ mqCount: 2, otherCount: 2 }, false, { userHeight: 2000 }), 640, "手動高さ上限 640px クランプ");

  // 0 件非表示と rail (36px) はユーザー手動高さより常に優先
  assert.equal(tray.trayHeightPx({ mqCount: 0, otherCount: 0 }, false, { userHeight: 320 }), 0);
  assert.equal(tray.trayHeightPx({ mqCount: 2, otherCount: 2 }, true, { userHeight: 320 }), 36);

  // trayLayoutPlan: 手動高さ一致時はコマンド不要、ダブルクリックリセット (userHeight: null) で自動高さへ戻る
  assert.deepEqual(
    tray.trayLayoutPlan(makeLayout({ attentionHidden: false, attentionPx: 320 }), { mqCount: 1, otherCount: 1 }, false, { userHeight: 320 }).commands,
    [],
  );
  assert.deepEqual(
    tray.trayLayoutPlan(makeLayout({ attentionHidden: false, attentionPx: 320 }), { mqCount: 1, otherCount: 1 }, false, { userHeight: null }).commands,
    [["layout.resize", { id: "sidebar-attention", px: 138 }]],
  );
  assert.deepEqual(
    tray.trayLayoutPlan(makeLayout({ attentionHidden: false, attentionPx: 320 }), { mqCount: 0, otherCount: 0 }, false, { userHeight: 320 }).commands,
    [["layout.hide", { id: "sidebar-attention" }]],
  );
  assert.deepEqual(
    tray.trayLayoutPlan(makeLayout({ sidebarPx: 44, attentionHidden: false, attentionPx: 320 }), { mqCount: 1, otherCount: 1 }, true, { userHeight: 320 }).commands,
    [["layout.resize", { id: "sidebar-attention", px: 36 }]],
  );
});

test("computeSplitHeights / computeDraggedMqRatio / computeDraggedTrayHeight: 比率算出・最低 1 行保証・zoom 補正・上側余白保護", () => {
  // 既定比率 (mqRatio=null): 件数比で無駄な余白を作らず 3+3 は均等 50/50
  const s12 = tray.computeSplitHeights(174, null, { mqCount: 1, otherCount: 2 });
  assert.equal(s12.availListPx, 112);
  assert.equal(s12.mqListPx, 38);
  assert.equal(s12.otherListPx, 74);

  const s33 = tray.computeSplitHeights(282, null, { mqCount: 3, otherCount: 3 });
  assert.equal(s33.availListPx, 220);
  assert.equal(s33.mqListPx, 110);
  assert.equal(s33.otherListPx, 110);
  assert.equal(s33.effectiveRatio, 0.5);

  // 極端な比率指定でも両ブロック最低 1 行分 (38px) を必ず保証する
  const hi = tray.computeSplitHeights(282, 0.99);
  assert.equal(hi.mqListPx, 220 - 38);
  assert.equal(hi.otherListPx, 38);
  const lo = tray.computeSplitHeights(282, 0.01);
  assert.equal(lo.mqListPx, 38);
  assert.equal(lo.otherListPx, 220 - 38);

  // トレイ高が 2 行分未満に縮められた異常ケースでも負値・オーバーフローしない
  const tiny = tray.computeSplitHeights(100, 0.5);
  assert.equal(tiny.availListPx, 38);
  assert.equal(tiny.mqListPx + tiny.otherListPx, 38);
  assert.ok(tiny.mqListPx >= 0 && tiny.otherListPx >= 0);

  // ドラッグ差分からの新比率計算と zoom 補正
  // zoom=1.5 で 45 window px 下へドラッグ → +30 論理 px → (100 + 30) / 200 = 0.65
  assert.equal(
    tray.computeDraggedMqRatio({ startMqListPx: 100, availListPx: 200, startY: 500, currentY: 545, zoom: 1.5 }),
    0.65,
  );
  // 下端を超えてドラッグしても他ブロック最低 1 行 (38px) 分を残してクランプ: (200 - 38) / 200 = 0.81
  assert.equal(
    tray.computeDraggedMqRatio({ startMqListPx: 100, availListPx: 200, startY: 500, currentY: 999, zoom: 1 }),
    0.81,
  );
  // 上端を超えてドラッグしても MQ 最低 1 行 (38px) 分を残してクランプ: 38 / 200 = 0.19
  assert.equal(
    tray.computeDraggedMqRatio({ startMqListPx: 100, availListPx: 200, startY: 500, currentY: 0, zoom: 1 }),
    0.19,
  );

  // 上端ドラッグの新高さ計算と zoom 補正
  // zoom=1.25 で 50 window px 上へドラッグ → dy = -40 論理 px → 140 - (-40) = 180
  assert.equal(
    tray.computeDraggedTrayHeight({ startHeight: 140, startY: 600, currentY: 550, zoom: 1.25, split: true, maxPx: 500 }),
    180,
  );
  // 2 ブロック時に下へドラッグしても 138px で下限クランプ
  assert.equal(
    tray.computeDraggedTrayHeight({ startHeight: 180, startY: 600, currentY: 900, zoom: 1, split: true, maxPx: 500 }),
    138,
  );
  // dragMaxTrayHeight: 上側に TRAY_MIN_ABOVE_PX (160) を残す
  assert.equal(tray.dragMaxTrayHeight(400, 140, { split: true }), 380);
  assert.equal(tray.dragMaxTrayHeight(900, 200, { split: true }), tray.TRAY_MANUAL_MAX_PX);
  // 不正 zoom は 1 へフォールバック
  assert.equal(tray.normalizeZoom(0), 1);
  assert.equal(tray.normalizeZoom(NaN), 1);
});

test("pjp-attention-tray ドラッグ操作と pjp-sidebar-tabs 非競合協調: 高さドラッグ・比率ドラッグ・zoom・ウィンドウ外離し・ダブルクリックリセット", () => {
  const sps = [space("s1", "ABC-1 ハブ")];
  const ps = [pane("p1", "s1-tab1", { terminal: "t1", status: "idle", program: CLAUDE })];
  const ts = [term("t1", { space: "s1", role: "hub", asking: "確認してください", status: "idle", program: CLAUDE })];
  const snap = tray.extractMqSnapshot({
    repos: [{ repo: "github.com/example-org/app-beta", release_breaker: "CI failed" }],
  });
  globalThis.__herdr = {
    spaces: sps,
    panes: ps,
    terminals: ts,
    agents: [],
    shared: { [tray.MQ_SNAPSHOT_KEY]: snap },
    sharedWrites: [],
    events: [],
    ran: [],
    execCalls: [],
    checking: false,
    settings: { zoom: 1.5 },
    layout: makeLayout({ sidebarPx: 268, attentionHidden: false, attentionPx: 138 }),
    props: { stack: "sidebar-lists" },
    commands: [],
  };
  let notified = 0;
  const cx = {
    timer: { every() {} },
    spawn() {},
    stop_propagation() {},
    notify() {
      notified += 1;
    },
  };

  const trayView = new tray.default();
  trayView.init({}, cx);
  const tabsView = new tabs.default();

  // 1. on_size_change で window px (423 = 282 * 1.5) を受けると zoom=1.5 で割って論理 px 282 を保持する
  const initialTree = trayView.render();
  const rootNode = nodeOf(initialTree);
  rootNode.props.on_size_change({ width: 402, height: 423 }, cx);
  assert.equal(trayView.measuredHeight, 282);

  // 2. 上端ハンドルをドラッグして高さを変更 (zoom=1.5: 90 window px 上へ = +60 論理 px → 282 + 60 = 342px)
  const tree2 = trayView.render();
  const topHandle = findId(tree2, "attention-top-handle");
  assert.ok(topHandle.calls.some(([m]) => m === "cursor_row_resize"), "上端ハンドルに cursor_row_resize が付く");

  globalThis.__herdr.events = [];
  topHandle.props.on_mouse_down[1]({ position: { y: 900 }, click_count: 1 }, cx);
  // 同じ y では発行しない
  nodeOf(tree2).props.on_window_mouse_move({ position: { y: 900 }, pressed_button: "left" }, cx);
  assert.equal(globalThis.__herdr.ran.length, 0);

  // 上へ 90 window px 移動 → 論理 +60px → 342px
  nodeOf(tree2).props.on_window_mouse_move({ position: { y: 810 }, pressed_button: "left" }, cx);
  assert.equal(globalThis.__herdr.shared[tray.TRAY_HEIGHT_KEY], 342);
  assert.deepEqual(globalThis.__herdr.ran, [["layout.resize", { id: "sidebar-attention", px: 342 }]]);
  assert.deepEqual(
    globalThis.__herdr.events,
    [
      ["setShared", tray.TRAY_HEIGHT_KEY, 342],
      ["run", "layout.resize", { id: "sidebar-attention", px: 342 }],
    ],
    "競合防止のため必ず setShared を layout.resize より先に発行する",
  );

  // layout 更新後に pjp-sidebar-tabs が即座に再描画されても、自動高さ (138) へ引き戻さない (競合防止!)
  globalThis.__herdr.ran = [];
  globalThis.__herdr.layout = makeLayout({ sidebarPx: 268, attentionHidden: false, attentionPx: 342 });
  tabsView.render();
  assert.deepEqual(globalThis.__herdr.ran, [], "pjp-sidebar-tabs がユーザー手動高さを自動高さへ戻さない");

  // ウィンドウ外でボタンが離された場合: 次の move (pressed_button !== "left") でドラッグを終了する
  nodeOf(tree2).props.on_window_mouse_move({ position: { y: 750 }, pressed_button: null }, cx);
  assert.equal(trayView.drag, null);
  assert.equal(globalThis.__herdr.shared[tray.TRAY_HEIGHT_KEY], 342, "キャンセル・確定後に余分な移動を適用しない");

  // 3. ブロック間ハンドルをドラッグして MQ / 会話比率を変更し、mouse_up で shared へ永続化する
  // 現在の measuredHeight を 342 に更新 (window px 513 = 342 * 1.5 → availListPx = 342 - 62 = 280)
  nodeOf(tree2).props.on_size_change({ width: 402, height: 513 }, cx);
  const tree3 = trayView.render();
  const splitHandle = findId(tree3, "attention-split-handle");
  assert.ok(splitHandle.calls.some(([m]) => m === "cursor_row_resize"), "ブロック間ハンドルに cursor_row_resize が付く");

  // 開始時: mq=1, other=1 → 既定比率 0.5 → mqListPx = 140, availListPx = 280
  assert.equal(findId(tree3, "attention-block-mq").props.h, 24 + 140);
  const writesBeforeRatio = globalThis.__herdr.sharedWrites.length;
  splitHandle.props.on_mouse_down[1]({ position: { y: 600 }, click_count: 1 }, cx);
  // zoom=1.5 で 105 window px 下へドラッグ → +70 論理 px → mqListPx = 210 / 280 = 0.75
  nodeOf(tree3).props.on_window_mouse_move({ position: { y: 705 }, pressed_button: "left" }, cx);
  assert.equal(trayView.draftMqRatio, 0.75);
  // ドラッグ中は draft のみで shared 書込を連打しない
  assert.equal(globalThis.__herdr.sharedWrites.length, writesBeforeRatio);
  const treeMid = trayView.render();
  assert.equal(findId(treeMid, "attention-block-mq").props.h, 24 + 210, "ドラッグ中に MQ ブロック高さが即時反映される");

  // mouse_up で shared("pjp.attention.mqRatio") へ永続化
  nodeOf(treeMid).props.on_window_mouse_up[1]({}, cx);
  assert.equal(trayView.drag, null);
  assert.equal(trayView.draftMqRatio, null);
  assert.equal(globalThis.__herdr.shared[tray.TRAY_MQ_RATIO_KEY], 0.75);

  // 新しいインスタンス (タブ切替・再起動相当) でも shared の比率が維持され、トレイ高さ変更後も 75% を維持する
  const reopened = new tray.default();
  reopened.init({}, cx);
  globalThis.__herdr.layout = makeLayout({ sidebarPx: 268, attentionHidden: false, attentionPx: 262 }); // avail = 200
  const treeReopened = reopened.render();
  assert.equal(findId(treeReopened, "attention-block-mq").props.h, 24 + 150, "再表示・リサイズ後も 75% 占有率を維持");

  // 4. ブロック間ハンドルのダブルクリックで既定比率へ戻す
  findId(treeReopened, "attention-split-handle").props.on_mouse_down[1]({ position: { y: 600 }, click_count: 2 }, cx);
  assert.equal(globalThis.__herdr.shared[tray.TRAY_MQ_RATIO_KEY], null);
  const treeRatioReset = reopened.render();
  assert.equal(findId(treeRatioReset, "attention-block-mq").props.h, 24 + 100, "ダブルクリックで既定比率 50% へ復帰");

  // 5. 上端ハンドルのダブルクリックで手動高さを解除し自動高さ (138px) へ戻す
  globalThis.__herdr.ran = [];
  findId(treeRatioReset, "attention-top-handle").props.on_mouse_down[1]({ position: { y: 500 }, click_count: 2 }, cx);
  assert.equal(globalThis.__herdr.shared[tray.TRAY_HEIGHT_KEY], null);
  assert.deepEqual(globalThis.__herdr.ran, [["layout.resize", { id: "sidebar-attention", px: 138 }]]);
  // pjp-sidebar-tabs も同じ 138px を目標とする
  globalThis.__herdr.ran = [];
  globalThis.__herdr.layout = makeLayout({ sidebarPx: 268, attentionHidden: false, attentionPx: 138 });
  tabsView.render();
  assert.deepEqual(globalThis.__herdr.ran, []);

  // 6. 連続高速ドラッグの間引きと mouse_up 時の最終 px フラッシュ、および hide→show / rail→展開をまたぐ手動高さ維持
  globalThis.__herdr.ran = [];
  globalThis.__herdr.events = [];
  const treeFast = reopened.render();
  findId(treeFast, "attention-top-handle").props.on_mouse_down[1]({ position: { y: 800 }, click_count: 1 }, cx);
  // 1 回目の move は即発行 (zoom=1.5: -30px → +20 論理 px → 138+20=158)
  nodeOf(treeFast).props.on_window_mouse_move({ position: { y: 770 }, pressed_button: "left" }, cx);
  assert.equal(globalThis.__herdr.shared[tray.TRAY_HEIGHT_KEY], 158);
  // 直後 (同一 ms) の連続 move は間引かれ、mouse_up で最終値 (zoom=1.5: -90px → +60 論理 px → 198) がフラッシュされる
  nodeOf(treeFast).props.on_window_mouse_move({ position: { y: 710 }, pressed_button: "left" }, cx);
  nodeOf(treeFast).props.on_window_mouse_up[1]({}, cx);
  assert.equal(globalThis.__herdr.shared[tray.TRAY_HEIGHT_KEY], 198);
  assert.deepEqual(globalThis.__herdr.ran.at(-1), ["layout.resize", { id: "sidebar-attention", px: 198 }]);

  // 0 件非表示 → 再出現、および rail (36px) → 展開後も手動高さ 198px が復元される
  globalThis.__herdr.ran = [];
  globalThis.__herdr.layout = makeLayout({ sidebarPx: 268, attentionHidden: false, attentionPx: 198 });
  globalThis.__herdr.terminals = [];
  globalThis.__herdr.shared[tray.MQ_SNAPSHOT_KEY] = { repos: [] };
  tabsView.render();
  assert.deepEqual(globalThis.__herdr.ran, [["layout.hide", { id: "sidebar-attention" }]]);
  assert.equal(globalThis.__herdr.shared[tray.TRAY_HEIGHT_KEY], 198, "0 件非表示でも手動高さ設定は消さない");

  globalThis.__herdr.ran = [];
  globalThis.__herdr.layout = makeLayout({ sidebarPx: 268, attentionHidden: true, attentionPx: 138 });
  globalThis.__herdr.terminals = ts;
  globalThis.__herdr.shared[tray.MQ_SNAPSHOT_KEY] = snap;
  tabsView.render();
  assert.deepEqual(globalThis.__herdr.ran, [
    ["layout.show", { id: "sidebar-attention" }],
    ["layout.resize", { id: "sidebar-attention", px: 198 }],
  ]);

  globalThis.__herdr.ran = [];
  globalThis.__herdr.layout = makeLayout({ sidebarPx: 44, attentionHidden: false, attentionPx: 198 });
  tabsView.render();
  assert.deepEqual(globalThis.__herdr.ran, [["layout.resize", { id: "sidebar-attention", px: 36 }]]);

  globalThis.__herdr.ran = [];
  globalThis.__herdr.layout = makeLayout({ sidebarPx: 268, attentionHidden: false, attentionPx: 36 });
  tabsView.render();
  assert.deepEqual(globalThis.__herdr.ran, [["layout.resize", { id: "sidebar-attention", px: 198 }]]);
  assert.ok(notified > 0);
});

test("pjp-sidebar-tabs mqBadgeCount: mq-worker の pjp.asking と滞留ワーカーを重複なしで数える", () => {
  const ts = [
    // asking + blocked でも 1 件
    term("box1/t1", { role: "mq-worker", asking: "major 確認", status: "blocked" }),
    // done だが滞留フォールバック対象 (collectAttention が asking/blocked 非該当端末のみを mq-stalled として数える)
    term("box1/t2", { role: "mq-worker", status: "done" }),
    // 正常稼働中 → 0 件
    term("box1/t3", { role: "mq-worker", status: "working" }),
  ];
  assert.equal(tabs.mqBadgeCount(ts, 1, { stalledWorkers: 1 }), 3);
});
