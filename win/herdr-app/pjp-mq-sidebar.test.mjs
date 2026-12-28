// pjp-mq-sidebar (herdr-app の mod。隣の mods/pjp-mq-sidebar/) のモデル構築・安全操作バリデーション・ポーリング・描画を、
// herdr-app の外 (node) で確かめる。
//
//   node --test win/herdr-app/pjp-mq-sidebar.test.mjs
//
// CI の workflow pjp-spaces が流す。一時ディレクトリの node_modules に gpui-kit・gpui-base・herdr の偽物を置き、
// mod のファイルを写して読む。見た目 (並び・色・幅) は herdr-app で確かめる (win/README.md の「MQ サイドバー (pjp-mq-sidebar)」)。

import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, copyFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const mods = join(here, "mods");

const FAKE_UI = `
const NODE = Symbol.for("pjp-mq-sidebar.fake-node");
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
export const focused = () => S().focused ?? null;
export const run = (name, args) => { S().ran.push([name, args]); return null; };
export const exec = async (cmd, args, opts) => {
  S().execCalls.push([cmd, args, opts]);
  if (S().execImpl) return S().execImpl(cmd, args, opts);
  return { code: 0, stdout: "", stderr: "" };
};
export const theme = () => new Proxy({}, { get: (_t, k) => (typeof k === "string" ? "#" + k : undefined) });
export const shared = (k) => (S().shared ?? {})[k];
export const setShared = (k, v) => {
  S().shared = S().shared ?? {};
  S().shared[k] = v;
  S().sharedWrites.push([k, v]);
};
export const layout = () => S().layout;
export const checking = () => Boolean(S().checking);
`;

let work;
let mq;

before(async () => {
  work = mkdtempSync(join(tmpdir(), "pjp-mq-sidebar-test-"));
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
  mkdirSync(join(work, "pjp-mq-sidebar"));
  copyFileSync(join(mods, "pjp-mq-sidebar", "main.js"), join(work, "pjp-mq-sidebar", "main.js"));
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
  mq = await import(pathToFileURL(join(work, "pjp-mq-sidebar", "main.js")).href);
});

after(() => {
  if (work) rmSync(work, { recursive: true, force: true });
});

// ---- 補助 ----------------------------------------------------------------------------------------------------------

const NODE = Symbol.for("pjp-mq-sidebar.fake-node");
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

function space(id, name, { machine = null, active = false } = {}) {
  const q = (s) => (machine ? `${machine}/${s}` : s);
  return { id: q(id), name, machine, active, tabs: [{ id: q(`${id}-tab1`), index: 1 }] };
}

function term(address, { space: sp, role, repo, program = CLAUDE, status = "working", state = "live", name, labels = {} } = {}) {
  const l = { ...labels };
  if (sp) l["herdr.space"] = sp;
  if (role) l["pjp.role"] = role;
  if (repo) l["pjp.mq.repo"] = repo;
  return { address, state, status, name, program, labels: l };
}

function pane(id, tab, { terminal, program = CLAUDE, status = "working", focused = false } = {}) {
  return { pane: id, terminal, tab, title: "", cwd: "/tmp/worker", program, status, focused };
}

function sampleStatus() {
  return {
    worker: true,
    repos: [
      {
        repo: "example-org/app-alpha",
        paused: false,
        pause_reason: null,
        merge_breaker: null,
        release_breaker: null,
        lease: { purpose: "release", owner: "t1", expires_at: "2026-12-27T12:34:00Z", reason: "bump" },
        lease_activity: {
          pr: 42,
          title: "chore: release v1.2.0",
          url: "https://github.com/example-org/app-alpha/pull/42",
          checks: { pass: 3, pending: 1, fail: 0, pending_names: ["ci / build"] },
        },
        release_activity: null,
        pending_merges: [
          {
            pr: 41,
            title: "feat: add sidebar",
            url: "https://github.com/example-org/app-alpha/pull/41",
            checks: { pass: 4, pending: 0, fail: 0 },
            state: "進められる",
          },
        ],
        pending_releases: [
          {
            intent_id: "rel-1",
            requires: [41],
            mode: "train",
            state: "まとめ待ち",
            require_prs: [{ pr: 41, url: "https://github.com/example-org/app-alpha/pull/41" }],
          },
        ],
        waiting_reason: "まとめ待ち (あと 30 秒)",
        viewed_at: "2026-12-27T12:30:00Z",
        bad_lines: 0,
      },
      {
        repo: "example-org/app-paused",
        paused: true,
        pause_reason: "手動停止",
        merge_breaker: "CI 失敗が連続",
        release_breaker: null,
        lease: null,
        lease_activity: null,
        release_activity: null,
        pending_merges: [],
        pending_releases: [],
        waiting_reason: null,
        viewed_at: null,
        bad_lines: 0,
      },
      {
        repo: "example-org/app-idle",
        paused: false,
        pause_reason: null,
        merge_breaker: null,
        release_breaker: null,
        lease: null,
        lease_activity: null,
        release_activity: null,
        pending_merges: [],
        pending_releases: [],
        waiting_reason: null,
        viewed_at: null,
        bad_lines: 0,
      },
    ],
  };
}

// ---- 純粋関数の検証 ------------------------------------------------------------------------------------------------

test("isValidRepoSlug / buildActionArgs / buildPruneTerminalArgs: 許可操作 5 種と端末住所検証のみ通し、submit・cancel・不正文字は拒否する", () => {
  for (const ok of ["example-org/app-alpha", "git.example.com/example-org/app_1.2"]) {
    assert.equal(mq.isValidRepoSlug(ok), true, ok);
  }
  for (const ng of ["", "-evil/repo", "owner/repo;rm -rf /", "owner/../repo", "owner/repo\n", "onlyone", "a/b/c/d", "host_bad/a/b", ".host/a/b", "owner/repo "]) {
    assert.equal(mq.isValidRepoSlug(ng), false, String(ng));
  }
  assert.deepEqual(mq.buildActionArgs("pause", "example-org/app-alpha"), ["mq", "pause", "--repo", "example-org/app-alpha"]);
  assert.deepEqual(mq.buildActionArgs("resume", "example-org/app-alpha"), ["mq", "resume", "--repo", "example-org/app-alpha"]);
  assert.deepEqual(mq.buildActionArgs("flush", "example-org/app-alpha"), ["mq", "flush", "--repo", "example-org/app-alpha"]);
  assert.deepEqual(mq.buildActionArgs("tick", "example-org/app-alpha"), ["mq", "tick", "--repo", "example-org/app-alpha"]);
  assert.deepEqual(mq.buildActionArgs("prune", "example-org/app-alpha"), ["mq", "prune", "--repo", "example-org/app-alpha"]);
  assert.equal(mq.buildActionArgs("submit", "example-org/app-alpha"), null);
  assert.equal(mq.buildActionArgs("cancel", "example-org/app-alpha"), null);
  assert.equal(mq.buildActionArgs("pause", "-evil/repo"), null);

  for (const ok of ["t10", "box-1/t99", "win_1.local/t4a"]) {
    assert.equal(mq.isValidTerminalAddress(ok), true, ok);
    assert.deepEqual(mq.buildPruneTerminalArgs(ok), ["mq", "prune", "--terminal", ok]);
  }
  for (const ng of ["", " t1", "t1 ", "-t1", "box/-t1", "a/b/c", "../t1", "t1;rm -rf /", "t1\nt2", null]) {
    assert.equal(mq.isValidTerminalAddress(ng), false, String(ng));
    assert.equal(mq.buildPruneTerminalArgs(ng), null, String(ng));
  }
});

test("webUrl / parseStatusJson / summarizeChecks: 境界値と異常系を安全に扱う", () => {
  assert.equal(mq.webUrl("https://github.com/example-org/app/pull/1"), "https://github.com/example-org/app/pull/1");
  assert.equal(mq.webUrl("http://localhost:8080/x"), "http://localhost:8080/x");
  for (const ng of ["javascript:alert(1)", "file:///etc/passwd", "https://user@example.com/a", "https://example.com/a b", "https://example.com/\n", "", null]) {
    assert.equal(mq.webUrl(ng), null, String(ng));
  }
  assert.equal(mq.parseStatusJson(""), null);
  assert.equal(mq.parseStatusJson("{broken"), null);
  assert.equal(mq.parseStatusJson("[]"), null);
  assert.deepEqual(mq.parseStatusJson('{"worker":true,"repos":[]}'), { worker: true, repos: [] });

  assert.equal(mq.summarizeChecks(null), null);
  assert.equal(mq.summarizeChecks({ pass: 0, pending: 0, fail: 0 }), null);
  assert.equal(mq.summarizeChecks({ pass: 3, pending: 0, fail: 0 }).kind, "pass");
  assert.equal(mq.summarizeChecks({ pass: 2, pending: 1, fail: 0, pending_names: ["lint"] }).tip, "lint");
  assert.equal(mq.summarizeChecks({ pass: 1, pending: 0, fail: 2, failed_names: ["test"] }).kind, "fail");
});

test("buildMqModel: アクティブと idle の分離・mq-worker の紐づけ・未紐づけワーカー・repoProblems 件数", () => {
  const status = sampleStatus();
  const sps = [space("sw1", "mq: app-alpha release", { machine: "box1" })];
  const ts = [
    term("t0", { role: "mq", name: "mq-daemon", status: "working" }),
    term("box1/t10", { space: "sw1", role: "mq-worker", repo: "example-org/app-alpha", name: "mq-release", status: "working" }),
    term("box1/t11", { role: "mq-worker", repo: "example-org/app-unlisted", name: "mq-new", status: "blocked" }),
    term("box1/t12", { role: "mq-worker", name: "mq-orphan", status: "idle" }),
  ];
  const ps = [pane("box1/p10", "box1/sw1-tab1", { terminal: "box1/t10", status: "working" })];
  const m = mq.buildMqModel(status, ts, sps, ps);

  assert.equal(m.daemonRunning, true);
  assert.equal(m.daemonTerm?.address, "t0");
  assert.equal(m.repoProblems, 1, "app-paused 1 件のみ");
  assert.deepEqual(
    m.activeRepos.map((r) => r.slug),
    ["example-org/app-paused", "example-org/app-unlisted", "example-org/app-alpha"],
  );
  assert.deepEqual(
    m.idleRepos.map((r) => r.slug),
    ["example-org/app-idle"],
  );
  assert.deepEqual(
    m.orphanWorkers.map((w) => w.address),
    ["box1/t12"],
  );
  const alpha = m.activeRepos.find((r) => r.slug === "example-org/app-alpha");
  assert.equal(alpha.workers.length, 1);
  assert.equal(alpha.workers[0].space?.id, "box1/sw1");
  assert.equal(alpha.workers[0].pane?.pane, "box1/p10");
  assert.deepEqual(alpha.actions, { canPause: true, canResume: false, canFlush: true, canTick: true, canPrune: false });
  const paused = m.activeRepos.find((r) => r.slug === "example-org/app-paused");
  assert.deepEqual(paused.actions, { canPause: false, canResume: true, canFlush: false, canTick: true, canPrune: false });
});

// ---- 描画・操作・ポーリング ----------------------------------------------------------------------------------------

test("render(): アクティブ展開・idle 既定畳み・PR リンク・mq-worker クリック・ズーム・rail 表示", () => {
  localStorage.removeItem("opened");
  localStorage.removeItem("zoom");
  const status = sampleStatus();
  const sps = [space("sw1", "mq: app-alpha release", { machine: "box1", active: true })];
  const ts = [
    term("box1/t10", { space: "sw1", role: "mq-worker", repo: "example-org/app-alpha", name: "mq-release", status: "working" }),
    term("box1/t11", { role: "mq-worker", repo: "example-org/app-alpha", name: "mq-bg", status: "idle" }),
  ];
  const ps = [pane("box1/p10", "box1/sw1-tab1", { terminal: "box1/t10", status: "working", focused: true })];
  const openedUrls = [];
  const cx = {
    timer: { every() {} },
    spawn() {},
    notify() {},
    open_url: (u) => openedUrls.push(u),
  };
  globalThis.__herdr = {
    spaces: sps,
    panes: ps,
    terminals: ts,
    focused: { pane: "box1/p10" },
    shared: {},
    sharedWrites: [],
    ran: [],
    execCalls: [],
    checking: true,
    layout: { id: "root", children: [{ id: "sidebar", size: { px: 300 } }] },
  };
  const view = new mq.default();
  view.init({}, cx);
  view.status = status;
  const root = view.render(cx);

  // ヘッダー・アクティブ repo・idle 畳み
  assert.ok(texts(findId(root, "mq-header")).includes("MQ"));
  assert.ok(findId(root, "repo-head-example-org/app-alpha"));
  assert.ok(findId(root, "repo-head-example-org/app-paused"));
  assert.equal(findId(root, "repo-head-example-org/app-idle"), undefined, "idle は既定で畳む");
  assert.deepEqual(texts(findId(root, mq.IDLE_GROUP)), ["idle", "1"]);

  // idle 節をクリックして展開
  findId(root, mq.IDLE_GROUP).props.on_click({}, cx);
  const expanded = view.render(cx);
  assert.ok(findId(expanded, "repo-head-example-org/app-idle"));

  // PR リンクで cx.open_url
  findId(expanded, "pr-example-org/app-alpha-41").props.on_click({}, cx);
  assert.deepEqual(openedUrls, ["https://github.com/example-org/app-alpha/pull/41"]);

  // mq-worker の space / pane / ペイン無し端末のクリック
  findId(expanded, "worker-space-box1/sw1").props.on_click();
  findId(expanded, "worker-pane-box1/p10").props.on_click();
  findId(expanded, "worker-term-box1/t11").props.on_click();
  assert.deepEqual(globalThis.__herdr.ran, [
    ["space.select", { id: "box1/sw1" }],
    ["pane.focus", { pane: "box1/p10" }],
    ["terminal.peek", { terminal: "box1/t11" }],
  ]);

  // ズーム操作と localStorage 保存
  findId(expanded, "mq-zoom-in").props.on_click({}, cx);
  assert.equal(view.zoom, 110);
  assert.equal(localStorage.getItem("zoom"), "110");
  findId(view.render(cx), "mq-zoom-reset").props.on_click({}, cx);
  assert.equal(view.zoom, 100);

  // rail 表示 (幅 < 160px)
  globalThis.__herdr.layout = { id: "root", children: [{ id: "sidebar", size: { px: 44 } }] };
  const rail = view.render(cx);
  assert.equal(findId(rail, "mq-header"), undefined);
  assert.ok(findId(rail, "mq-rail-daemon"));
  assert.ok(findId(rail, "rail-repo-example-org/app-alpha"));
  assert.ok(findId(rail, "rail-pane-box1/p10"));

  localStorage.removeItem("opened");
  localStorage.removeItem("zoom");
});

test("checking() 中はポーリングも直接操作も exec を呼ばず、通常時は status 取得・setShared・操作後即時再取得が動く", async () => {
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
    open_url() {},
  };
  globalThis.__herdr = {
    spaces: [],
    panes: [],
    terminals: [],
    shared: {},
    sharedWrites: [],
    ran: [],
    execCalls: [],
    checking: true,
    layout: { id: "root", children: [{ id: "sidebar", size: { px: 300 } }] },
  };
  const checkView = new mq.default();
  checkView.init({}, cx);
  checkView.runAction("tick", "example-org/app-alpha", cx);
  assert.equal(timers.length, 0);
  assert.equal(globalThis.__herdr.execCalls.length, 0, "checking() 中は一切 exec しない");

  // 通常起動: init で 1 回 status を取得し setShared に異常件数を書く
  const statusJson = JSON.stringify(sampleStatus());
  globalThis.__herdr.checking = false;
  globalThis.__herdr.execImpl = async (_cmd, args) => {
    if (args[1] === "status") return { code: 0, stdout: statusJson, stderr: "" };
    if (args[1] === "pause") return { code: 0, stdout: "停止した\n", stderr: "" };
    return { code: 1, stdout: "", stderr: "unexpected error" };
  };
  const view = new mq.default();
  view.init({}, cx);
  await Promise.all(spawned);
  assert.equal(timers.length, 1);
  assert.equal(timers[0][0], mq.POLL_EVERY);
  assert.deepEqual(globalThis.__herdr.execCalls[0].slice(0, 2), ["pjp", ["mq", "status", "--json"]]);
  assert.deepEqual(
    globalThis.__herdr.sharedWrites.filter(([k]) => k === mq.ATTENTION_KEY),
    [[mq.ATTENTION_KEY, 1]],
  );
  assert.deepEqual(
    globalThis.__herdr.sharedWrites.filter(([k]) => k === mq.MQ_SNAPSHOT_KEY),
    [[mq.MQ_SNAPSHOT_KEY, mq.extractMqSnapshot(sampleStatus())]],
  );

  // 直接操作 pause: 実行中は二重実行ロックされ、完了後にフィードバックを出して即時再取得する
  spawned.length = 0;
  view.runAction("pause", "example-org/app-alpha", cx);
  assert.ok(view.busyAction, "実行中ロックが立つ");
  view.runAction("tick", "example-org/app-alpha", cx);
  await Promise.all(spawned);
  // pause 完了後に refresh が追加 spawn されるため全完了を待つ
  await Promise.all(spawned);
  assert.equal(view.busyAction, null);
  assert.deepEqual(view.feedback, { ok: true, text: "停止した" });
  const actionsCalled = globalThis.__herdr.execCalls.slice(1).map((c) => c[1]);
  assert.deepEqual(actionsCalled, [
    ["mq", "pause", "--repo", "example-org/app-alpha"],
    ["mq", "status", "--json"],
  ]);

  // exec が失敗しても落ちずにエラーバナーへ反映する
  spawned.length = 0;
  globalThis.__herdr.execImpl = async () => ({ code: 2, stdout: "", stderr: "gh auth expired\n" });
  view.refresh(cx);
  await Promise.all(spawned);
  assert.match(view.error, /gh auth expired/);
  const root = view.render(cx);
  assert.ok(findId(root, "mq-error"), "エラーバナーが出る");
});

test("mq-worker に pjp.asking が付くと判断待ちバッジと要旨を描画し、要対応として強調する", () => {
  const status = {
    worker: true,
    repos: [
      {
        repo: "github.com/example-org/app-alpha",
        paused: false,
        merge_breaker: null,
        release_breaker: null,
        lease: null,
        release_activity: null,
        pending_merges: [],
        pending_releases: [],
        bad_lines: 0,
      },
    ],
  };
  const sps = [space("sw1", "mq release: app-alpha", { machine: "box1" })];
  const ts = [
    term("box1/t10", {
      space: "sw1",
      role: "mq-worker",
      repo: "github.com/example-org/app-alpha",
      status: "done",
      labels: { "pjp.asking": "major 変更を検出: 次版の判断が必要" },
    }),
  ];
  const ps = [pane("box1/p10", "box1/sw1-tab1", { terminal: "box1/t10", status: "done" })];
  const m = mq.buildMqModel(status, ts, sps, ps);
  assert.equal(m.activeRepos.length, 1);
  assert.equal(m.activeRepos[0].workers[0].asking, "major 変更を検出: 次版の判断が必要");

  globalThis.__herdr = {
    spaces: sps,
    panes: ps,
    terminals: ts,
    focused: null,
    shared: {},
    sharedWrites: [],
    ran: [],
    execCalls: [],
    checking: true,
    layout: { id: "root", children: [{ id: "sidebar", size: { px: 300 } }] },
  };
  const view = new mq.default();
  view.init({}, { timer: { every() {} }, spawn() {}, notify() {}, open_url() {} });
  view.status = status;
  const root = view.render({ open_url() {}, notify() {} });
  const paneRow = findId(root, "worker-pane-box1/p10");
  assert.ok(paneRow);
  const allTexts = texts(nodeOf(root));
  assert.ok(allTexts.includes("❓ 判断待ち"), "判断待ちバッジが出る");
  assert.ok(allTexts.some((t) => t.includes("major 変更を検出")), "asking 要旨が出る");
  assert.equal(findId(root, "worker-close-box1/t10"), undefined, "pjp.asking 付きワーカーには × ボタンを出さない");
});

test("完了済みワーカーは [ワーカー稼働中] にせず [ワーカー残置 N]・完了バッジで区別し、× / prune ボタンで安全に片付けられる", async () => {
  const status = {
    worker: false,
    repos: [
      {
        repo: "github.com/example-org/app-leftover",
        paused: false,
        merge_breaker: null,
        release_breaker: null,
        lease: null,
        release_activity: null,
        pending_merges: [],
        pending_releases: [],
        bad_lines: 0,
      },
      {
        repo: "github.com/example-org/app-leased",
        paused: false,
        merge_breaker: null,
        release_breaker: null,
        lease: {
          owner: "mq-worker:box1/t30",
          purpose: "release",
          worker: { name: "pjp-mq-rel-app-0003", terminal: "box1/t30" },
        },
        release_activity: null,
        pending_merges: [],
        pending_releases: [],
        bad_lines: 0,
      },
    ],
  };
  const sps = [
    space("sw1", "mq release: app-leftover", { machine: "box1" }),
    space("sw2", "mq release: app-leftover", { machine: "box1" }),
    space("sw3", "mq release: app-leased", { machine: "box1" }),
  ];
  const ts = [
    term("box1/t20", { space: "sw1", role: "mq-worker", repo: "github.com/example-org/app-leftover", name: "pjp-mq-rel-app-0001", status: "done" }),
    term("box1/t21", { space: "sw2", role: "mq-worker", repo: "github.com/example-org/app-leftover", name: "pjp-mq-rel-app-0002", status: "idle" }),
    term("box1/t30", { space: "sw3", role: "mq-worker", repo: "github.com/example-org/app-leased", name: "pjp-mq-rel-app-0003", status: "done" }),
  ];
  const ps = [
    pane("box1/p20", "box1/sw1-tab1", { terminal: "box1/t20", status: "done" }),
    pane("box1/p21", "box1/sw2-tab1", { terminal: "box1/t21", status: "idle" }),
    pane("box1/p30", "box1/sw3-tab1", { terminal: "box1/t30", status: "done" }),
  ];

  const m = mq.buildMqModel(status, ts, sps, ps);
  const leftover = m.activeRepos.find((r) => r.slug === "github.com/example-org/app-leftover");
  const leased = m.activeRepos.find((r) => r.slug === "github.com/example-org/app-leased");
  assert.deepEqual(leftover.badge, { kind: "leftover", label: "ワーカー残置 2" });
  assert.equal(leftover.activeWorkers.length, 0);
  assert.equal(leftover.completedWorkers.length, 2);
  assert.equal(leftover.actions.canPrune, true);
  assert.equal(leased.badge.kind, "running");
  assert.equal(leased.activeWorkers.length, 1);
  assert.equal(leased.workers[0].hasLease, true);
  assert.equal(leased.workers[0].canClose, false, "占有札に紐づくワーカーは done でも閉じさせない");
  assert.equal(leased.actions.canPrune, false);

  // status 未読込時 (null) は lease 状態不明のため fail-closed で完了扱い・× 表示にしない
  const unknownModel = mq.buildMqModel(null, ts, sps, ps);
  const unknownLeftover = unknownModel.activeRepos.find((r) => r.slug === "github.com/example-org/app-leftover");
  assert.equal(unknownLeftover.badge.label, "ワーカー稼働中");
  assert.equal(unknownLeftover.workers[0].canClose, false);

  // 描画と × / prune クリック操作
  const spawned = [];
  let stopped = 0;
  const cx = {
    timer: { every() {} },
    spawn: (f) => {
      const p = f(cx);
      spawned.push(p);
      return p;
    },
    notify() {},
    open_url() {},
    stop_propagation() {
      stopped += 1;
    },
  };
  globalThis.__herdr = {
    spaces: sps,
    panes: ps,
    terminals: ts,
    focused: null,
    shared: {},
    sharedWrites: [],
    ran: [],
    execCalls: [],
    execImpl: async (_cmd, args) => {
      if (args[1] === "prune") return { code: 0, stdout: "片付けた\n", stderr: "" };
      return { code: 0, stdout: JSON.stringify(status), stderr: "" };
    },
    checking: false,
    layout: { id: "root", children: [{ id: "sidebar", size: { px: 300 } }] },
  };
  const view = new mq.default();
  view.status = status;
  view.opened = {};
  view.zoom = mq.ZOOM.def;
  view.keys = new Set();
  const root = view.render(cx);

  assert.ok(texts(findId(root, "repo-head-github.com/example-org/app-leftover")).includes("[ワーカー残置 2]"));
  assert.ok(texts(findId(root, "worker-pane-box1/p20")).includes("完了"));
  assert.ok(findId(root, "act-prune-github.com/example-org/app-leftover"), "prune ボタンが出る");
  assert.equal(findId(root, "act-prune-github.com/example-org/app-leased"), undefined, "占有札中の repo には prune ボタンを出さない");
  assert.ok(findId(root, "worker-close-box1/t20"), "完了済みワーカー行に × ボタンが出る");
  assert.equal(findId(root, "worker-close-box1/t30"), undefined, "占有札に紐づくワーカー行には × ボタンを出さない");

  // × ボタンクリック: stop_propagation され、pjp mq prune --terminal box1/t20 が呼ばれる
  findId(root, "worker-close-box1/t20").props.on_click({}, cx);
  await Promise.all(spawned);
  await Promise.all(spawned);
  assert.equal(stopped, 1, "行の pane.focus へ伝播させない");
  assert.deepEqual(
    globalThis.__herdr.execCalls.map((c) => c[1]),
    [
      ["mq", "prune", "--terminal", "box1/t20"],
      ["mq", "status", "--json"],
    ],
  );
  assert.deepEqual(view.feedback, { ok: true, text: "片付けた" });

  // repo の prune ボタンクリック: pjp mq prune --repo github.com/example-org/app-leftover が呼ばれる
  spawned.length = 0;
  globalThis.__herdr.execCalls.length = 0;
  findId(root, "act-prune-github.com/example-org/app-leftover").props.on_click({}, cx);
  await Promise.all(spawned);
  await Promise.all(spawned);
  assert.deepEqual(
    globalThis.__herdr.execCalls.map((c) => c[1]),
    [
      ["mq", "prune", "--repo", "github.com/example-org/app-leftover"],
      ["mq", "status", "--json"],
    ],
  );
});
