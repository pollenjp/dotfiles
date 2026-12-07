// pjp-worktree-remove (herdr-app の mod。隣の mods/pjp-worktree-remove/) の PowerShell UTF-8 化・
// Claude Code 裏セッション (bg worker) の検出と claude stop 停止・最終削除失敗時の CWD 保持プロセス案内を、
// herdr-app の外 (node) で確かめる。
//
//   node --test win/herdr-app/pjp-worktree-remove.test.mjs
//
// CI の workflow pjp-spaces が流す。pjp-convo-tree.test.mjs と同じく、一時ディレクトリの node_modules に
// gpui-kit・gpui-base・herdr の偽物を置き、main.js を写して読む (E2E の待ち時間は縮めて流す)。

import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const modSrc = join(here, "mods", "pjp-worktree-remove", "main.js");

const FAKE_UI = `
const NODE = Symbol.for("pjp-worktree-remove.fake-node");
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
const S = () => globalThis.__pwr;
export const run = (name, args) => { S().ran.push([name, args]); return S().onRun ? S().onRun(name, args) : null; };
export const props = () => S().props ?? {};
export const closeOverlay = (ov) => { S().closed.push(ov); };
export const notify = (n) => { S().notified.push(n); };
export const theme = () => new Proxy({}, { get: (_t, k) => (typeof k === "string" ? "#" + k : undefined) });
export const spaces = () => S().spaces ?? [];
export const panes = () => S().panes ?? [];
export const terminals = () => S().terminals ?? [];
export const focused = () => S().focused ?? null;
export const exec = async (cmd, args, opts) => {
  S().execCalls.push({ cmd, args: args ?? [], opts: opts ?? {} });
  return S().onExec(cmd, args ?? [], opts ?? {});
};
export const hc = async (args) => {
  S().hcCalls.push(args);
  return S().onHc(args);
};
export const home = () => S().home ?? "C:/Users/polle";
export const checking = () => Boolean(S().checking);
export const nextCommand = () => new Promise(() => {});
`;

const NODE = Symbol.for("pjp-worktree-remove.fake-node");

function collectTexts(node, out = []) {
  if (node == null || typeof node === "boolean") return out;
  if (typeof node === "string" || typeof node === "number") {
    out.push(String(node));
    return out;
  }
  const raw = node[NODE];
  if (!raw) return out;
  for (const k of raw.kids) collectTexts(k, out);
  return out;
}

function makeCx() {
  const timers = [];
  const tasks = [];
  const cx = {
    notifies: 0,
    focuses: 0,
    stopped: 0,
    notify() {
      this.notifies++;
    },
    stop_propagation() {
      this.stopped++;
    },
    focus_handle() {
      return {
        focus() {
          cx.focuses++;
        },
      };
    },
    timer: {
      after(_ms, fn) {
        const id = setTimeout(() => fn(cx), 1);
        timers.push({ kind: "timeout", id });
        return id;
      },
      every(_ms, fn) {
        const id = setInterval(() => fn(cx), 5);
        timers.push({ kind: "interval", id });
        return id;
      },
    },
    sleep(ms) {
      return new Promise((resolve) => setTimeout(resolve, ms));
    },
    spawn(fn) {
      const p = Promise.resolve().then(() => fn(cx));
      tasks.push(p);
      return p;
    },
    cleanup() {
      for (const t of timers) {
        if (t.kind === "timeout") clearTimeout(t.id);
        else clearInterval(t.id);
      }
    },
  };
  return cx;
}

async function waitFor(pred, timeoutMs = 2000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    if (pred()) return;
    await new Promise((r) => setTimeout(r, 5));
  }
  throw new Error("waitFor timed out");
}

function resetState(overrides = {}) {
  globalThis.__pwr = {
    props: { space: "sp1", overlay: "ov1" },
    spaces: [
      {
        id: "sp1",
        name: "hc/test-wt",
        machine: null,
        folder: "C:/Users/polle/.herdr/worktrees/h/hc-test-wt",
        tabs: [{ id: "tab1", index: 1, name: "1", named: false }],
      },
    ],
    panes: [
      {
        id: "p1",
        tab: "tab1",
        terminal: "t1",
        cwd: "C:/Users/polle/.herdr/worktrees/h/hc-test-wt",
        program: { name: "claude" },
        title: "Claude",
        status: null,
      },
    ],
    terminals: [
      {
        address: "t1",
        state: "live",
        cwd: "C:/Users/polle/.herdr/worktrees/h/hc-test-wt",
        program: { name: "claude" },
        labels: { "herdr.space": "sp1" },
      },
    ],
    focused: { space: "sp1" },
    home: "C:/Users/polle",
    checking: false,
    ran: [],
    closed: [],
    notified: [],
    execCalls: [],
    hcCalls: [],
    onExec: async () => ({ code: 0, stdout: "", stderr: "" }),
    onHc: async () => ({ code: 0, stdout: JSON.stringify({ state: "finished" }), stderr: "" }),
    ...overrides,
  };
  return globalThis.__pwr;
}

// PowerShell の psStr 式 (-join (@(codes) | ...)) を JS で元の文字列へ戻す
function decodePsStrExpr(ps, varName) {
  const re = new RegExp(`\\$${varName}\\s*=\\s*(?:\\()?\\s*-join \\(@\\(([0-9,]*)\\) \\| ForEach-Object \\{ \\[char\\]::ConvertFromUtf32\\(\\$_\\) \\}\\)`);
  const m = re.exec(ps);
  if (!m) return null;
  if (!m[1]) return "";
  return m[1]
    .split(",")
    .map((n) => String.fromCodePoint(Number(n)))
    .join("");
}

let work;
let mod;

before(async () => {
  work = mkdtempSync(join(tmpdir(), "pjp-worktree-remove-test-"));
  const pkg = (name, body) => {
    const dir = join(work, "node_modules", name);
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "package.json"), JSON.stringify({ name, type: "module", main: "index.js" }));
    writeFileSync(join(dir, "index.js"), body);
  };
  pkg("fake-ui", FAKE_UI);
  pkg("gpui-kit", `import { el } from "fake-ui"; export class View {} export const div = () => el("div");`);
  pkg("gpui-base", `import { el } from "fake-ui"; export const v_flex = () => el("v_flex"); export const h_flex = () => el("h_flex");`);
  pkg("herdr", FAKE_HERDR);
  writeFileSync(join(work, "package.json"), JSON.stringify({ type: "module" }));
  // 待ち時間定数だけを短縮してテストを高速化する (ロジックは本物の main.js そのまま)
  const src = readFileSync(modSrc, "utf8")
    .replace("const STOP_LIMIT_MS = 60_000;", "const STOP_LIMIT_MS = 120;")
    .replace("const POLL_MS = 500;", "const POLL_MS = 10;")
    .replace("const QUIET_MS = 1000;", "const QUIET_MS = 10;")
    .replace("const SETTLE_MS = 1000;", "const SETTLE_MS = 5;")
    .replace("const REMOVE_WAITS = [1000, 2000, 3000, 5000];", "const REMOVE_WAITS = [5, 5, 5, 5];")
    .replace("const RMDIR_WAITS = [1000, 2000, 3000];", "const RMDIR_WAITS = [5, 5, 5];");
  const modDir = join(work, "pjp-worktree-remove");
  mkdirSync(modDir, { recursive: true });
  writeFileSync(join(modDir, "main.js"), src);
  mod = await import(pathToFileURL(join(modDir, "main.js")).href);
});

after(() => {
  if (work) rmSync(work, { recursive: true, force: true });
});

// ---- 純粋関数のテスト ----

test("norm / isWin / inside: Windows 拡張パス接頭辞や前方一致衝突を正しく扱う", () => {
  assert.equal(mod.norm("\\\\?\\C:\\Users\\polle\\wt\\"), "C:/Users/polle/wt");
  assert.equal(mod.isWin("\\\\?\\C:\\Users\\polle\\wt"), true);
  assert.equal(mod.isWin("/home/pollenjp/wt"), false);
  assert.equal(mod.inside("C:\\Users\\polle\\wt\\sub", "C:/Users/polle/wt"), true);
  assert.equal(mod.inside("\\\\?\\c:\\users\\polle\\wt\\sub", "C:/Users/polle/wt"), true);
  assert.equal(mod.inside("C:\\Users\\polle\\wt-other", "C:/Users/polle/wt"), false);
  assert.equal(mod.inside("C:\\Users\\polle", "C:/"), false);
  assert.equal(mod.inside("/home/pollenjp/wt/a", "/home/pollenjp/wt"), true);
  assert.equal(mod.inside("/home/pollenjp/wt2", "/home/pollenjp/wt"), false);
});

test("psStr: 記号・引用符・日本語・サロゲートペアを安全に code point 化する", () => {
  for (const sample of ["", "C:\\Users\\o'neil\\a $b; calc", "C:\\日本語\\🚀\\test"]) {
    const expr = mod.psStr(sample);
    assert.ok(!expr.includes("'"), "単引用符を含まない");
    assert.ok(!expr.includes('"'), "二重引用符を含まない");
    const m = /@\(([0-9,]*)\)/.exec(expr);
    assert.ok(m);
    const decoded = m[1]
      ? m[1]
          .split(",")
          .map((n) => String.fromCodePoint(Number(n)))
          .join("")
      : "";
    assert.equal(decoded, sample);
  }
});

test("accountName / bgActivity / parseRoster / fmtHolders", () => {
  assert.equal(mod.accountName("C:\\Users\\polle\\.claude"), "default");
  assert.equal(mod.accountName("C:\\Users\\polle\\.claude-personal"), "personal");
  assert.equal(mod.accountName("/home/pollenjp/.claude-work"), "work");
  assert.equal(mod.bgActivity({ status: "working" }), "working");
  assert.equal(mod.bgActivity({ state: "running" }), "working");
  assert.equal(mod.bgActivity({ status: "blocked" }), "blocked");
  assert.equal(mod.bgActivity({ status: "idle" }), null);

  const parsed = mod.parseRoster(
    JSON.stringify({
      supervisorPid: 37952,
      workers: {
        "9d15bab6": {
          pid: 38364,
          sessionId: "sess-1",
          cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-a",
          dispatch: { seed: { name: "WSLコマンド出力の途切れ" } },
        },
      },
    }),
  );
  assert.equal(parsed.supervisorPid, 37952);
  assert.equal(parsed.workers.length, 1);
  assert.equal(parsed.workers[0].id, "9d15bab6");
  assert.equal(parsed.workers[0].name, "WSLコマンド出力の途切れ");

  assert.equal(
    mod.fmtHolders([
      { name: "claude", pid: 38364 },
      { name: "conhost", pid: 41712 },
    ]),
    "claude (38364)・conhost (41712)",
  );
  const ten = Array.from({ length: 10 }, (_, i) => ({ name: "p", pid: i + 1 }));
  assert.equal(mod.fmtHolders(ten).endsWith(" ほか 2 件"), true);
});

// ---- PowerShell UTF-8 化 ----

test("remoteHome と removeDir: powershell.exe 呼び出しの先頭で BOM 無し UTF-8 を設定する", async () => {
  const s = resetState({
    onExec: async (cmd, args) => {
      if (cmd === "sh") return { code: 1, stdout: "", stderr: "not found" };
      if (cmd === "powershell.exe" && args.at(-1).includes("[Console]::Write($HOME)")) {
        return { code: 0, stdout: "C:\\Users\\日本語ユーザー", stderr: "" };
      }
      if (cmd === "powershell.exe" && args.at(-1).includes("[System.IO.Directory]::Delete")) {
        return { code: 1, stdout: "", stderr: "別のプロセスで使用されているため、プロセスはファイル 'hc-a' にアクセスできません。" };
      }
      return { code: 0, stdout: "", stderr: "" };
    },
  });

  const h = await mod.remoteHome("winbox");
  assert.equal(h, "C:/Users/日本語ユーザー");
  const psHome = s.execCalls.find((c) => c.cmd === "powershell.exe");
  assert.ok(psHome.args.includes("-NonInteractive"));
  assert.ok(psHome.args.at(-1).startsWith(mod.PS_UTF8));
  assert.ok(psHome.args.at(-1).includes("[System.Text.UTF8Encoding]::new($false)"));

  const d = await mod.removeDir("C:/Users/polle/.herdr/worktrees/h/hc-a", null);
  assert.equal(d.result, "error");
  assert.equal(d.err, "別のプロセスで使用されているため、プロセスはファイル 'hc-a' にアクセスできません。");
  const psRm = s.execCalls.filter((c) => c.cmd === "powershell.exe").at(-1);
  assert.ok(psRm.args.at(-1).startsWith(mod.PS_UTF8));
  assert.equal(decodePsStrExpr(psRm.args.at(-1), "p"), "C:/Users/polle/.herdr/worktrees/h/hc-a");
});

// ---- Claude Code bg worker 検出 ----

test("findClaudeBg: roster.json が無い・別 worktree・死んだ PID だけなら claude コマンドを一切呼ばない", async () => {
  // 1) roster なし
  let s = resetState({
    onExec: async () => ({ code: 0, stdout: "[]", stderr: "" }),
  });
  assert.deepEqual(await mod.findClaudeBg("C:/Users/polle/.herdr/worktrees/h/hc-target", null), []);
  assert.equal(s.execCalls.length, 1);
  assert.ok(!s.execCalls.some((c) => c.args.join(" ").includes("claude agents")));

  // 2) 別 worktree の worker だけ
  s = resetState({
    onExec: async () => ({
      code: 0,
      stdout: JSON.stringify([
        {
          configDir: "C:\\Users\\polle\\.claude-personal",
          raw: JSON.stringify({
            supervisorPid: 1000,
            workers: { other1: { pid: 1001, cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-other" } },
          }),
          alive: [1000, 1001],
        },
      ]),
      stderr: "",
    }),
  });
  assert.deepEqual(await mod.findClaudeBg("C:/Users/polle/.herdr/worktrees/h/hc-target", null), []);
  assert.equal(s.execCalls.length, 1);

  // 3) 該当 cwd だが supervisorPid も worker pid も死んでいる (stale roster.json)
  s = resetState({
    onExec: async () => ({
      code: 0,
      stdout: JSON.stringify([
        {
          configDir: "C:\\Users\\polle\\.claude-personal",
          raw: JSON.stringify({
            supervisorPid: 2000,
            workers: { stale1: { pid: 2001, cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-target" } },
          }),
          alive: [],
        },
      ]),
      stderr: "",
    }),
  });
  assert.deepEqual(await mod.findClaudeBg("C:/Users/polle/.herdr/worktrees/h/hc-target", null), []);
  assert.equal(s.execCalls.length, 1);
});

test("findClaudeBg: 複数アカウントのうち該当アカウントだけ claude agents --json を呼び background だけ返す", async () => {
  const s = resetState({
    onExec: async (_cmd, args) => {
      const ps = args.at(-1);
      if (ps.includes("Get-ChildItem")) {
        return {
          code: 0,
          stdout: JSON.stringify([
            {
              configDir: "C:\\Users\\polle\\.claude",
              raw: JSON.stringify({
                supervisorPid: 1111,
                workers: { other1: { pid: 1112, cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-other" } },
              }),
              alive: [1111, 1112],
            },
            {
              configDir: "C:\\Users\\polle\\.claude-personal",
              raw: JSON.stringify({
                supervisorPid: 37952,
                workers: {
                  "9d15bab6": {
                    pid: 38364,
                    sessionId: "sid-bg",
                    cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-target\\sub",
                    dispatch: { seed: { name: "WSLコマンド出力の途切れ" } },
                  },
                },
              }),
              alive: [37952, 38364],
            },
          ]),
          stderr: "",
        };
      }
      if (ps.includes("claude agents --json")) {
        assert.equal(decodePsStrExpr(ps, "env:CLAUDE_CONFIG_DIR"), "C:\\Users\\polle\\.claude-personal");
        assert.ok(ps.startsWith(mod.PS_UTF8));
        assert.ok(ps.includes("; exit $LASTEXITCODE"));
        return {
          code: 0,
          stdout: JSON.stringify([
            { id: "int-1", kind: "interactive", cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-target", pid: 9999, status: "working" },
            { id: "other-bg", kind: "background", cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-other", pid: 8888, status: "idle" },
            { id: "done-bg", kind: "background", cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-target", pid: 7777, status: "completed" },
            { id: "9d15bab6", kind: "background", sessionId: "sid-bg", cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-target\\sub", pid: 38364, name: "WSLコマンド出力の途切れ", status: "working" },
          ]),
          stderr: "",
        };
      }
      throw new Error(`unexpected exec: ${ps}`);
    },
  });

  const found = await mod.findClaudeBg("C:/Users/polle/.herdr/worktrees/h/hc-target", null);
  assert.equal(found.length, 1);
  assert.deepEqual(found[0], {
    id: "9d15bab6",
    sessionId: "sid-bg",
    name: "WSLコマンド出力の途切れ",
    cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-target\\sub",
    pid: 38364,
    status: "working",
    state: null,
    configDir: "C:\\Users\\polle\\.claude-personal",
    account: "personal",
  });
  // .claude には claude agents を呼んでいない (.claude-personal の 1 回だけ)
  assert.equal(s.execCalls.filter((c) => c.args.join(" ").includes("claude agents")).length, 1);
});

test("findClaudeBg (Linux remote): 本物の sh スクリプトが $HOME/.claude*/daemon/roster.json を読める", async () => {
  const fakeHome = mkdtempSync(join(tmpdir(), "pjp-wt-linux-home-"));
  try {
    mkdirSync(join(fakeHome, ".claude-work", "daemon"), { recursive: true });
    writeFileSync(
      join(fakeHome, ".claude-work", "daemon", "roster.json"),
      JSON.stringify({
        supervisorPid: process.pid,
        workers: {
          "abc12345": {
            pid: process.pid,
            sessionId: "sid-linux",
            cwd: "/home/pollenjp/.herdr/worktrees/dotfiles/wt-1",
            dispatch: { seed: { name: "Linux裏作業" } },
          },
        },
      }),
    );

    const s = resetState({
      onExec: async (cmd, args, opts) => {
        assert.equal(opts.on, "pjp-lynx");
        if (cmd === "sh" && args[1].includes("roster.json")) {
          const out = execFileSync("sh", args, { env: { ...process.env, HOME: fakeHome }, encoding: "utf8" });
          return { code: 0, stdout: out, stderr: "" };
        }
        if (cmd === "sh" && args[1].includes("claude agents --json")) {
          assert.equal(args[3], join(fakeHome, ".claude-work"));
          return {
            code: 0,
            stdout: JSON.stringify([
              { id: "abc12345", kind: "background", sessionId: "sid-linux", cwd: "/home/pollenjp/.herdr/worktrees/dotfiles/wt-1", pid: process.pid, name: "Linux裏作業", status: "idle" },
            ]),
            stderr: "",
          };
        }
        throw new Error(`unexpected exec: ${cmd} ${args.join(" ")}`);
      },
    });

    const found = await mod.findClaudeBg("/home/pollenjp/.herdr/worktrees/dotfiles/wt-1", "pjp-lynx");
    assert.equal(found.length, 1);
    assert.equal(found[0].id, "abc12345");
    assert.equal(found[0].account, "work");
    assert.equal(found[0].name, "Linux裏作業");
    assert.equal(s.execCalls.length, 2);
  } finally {
    rmSync(fakeHome, { recursive: true, force: true });
  }
});

// ---- E2E フロー (WorktreeRemove view) ----

function gitExecHandler(top, main, { removeFails = false, registeredAfterFail = false, dirty = false } = {}) {
  let removedOnce = false;
  return (cmd, args) => {
    if (cmd !== "git") return null;
    if (args[0] === "rev-parse" && args[1] === "--show-toplevel") return { code: 0, stdout: `${top}\n`, stderr: "" };
    if (args[0] === "rev-parse" && args[2] === "--git-common-dir") return { code: 0, stdout: `${main}/.git\n`, stderr: "" };
    if (args[0] === "worktree" && args[1] === "list") {
      const wtBlock = removedOnce && !registeredAfterFail ? "" : `\n\nworktree ${top}\nHEAD 2222222\nbranch refs/heads/hc/test-wt`;
      return { code: 0, stdout: `worktree ${main}\nHEAD 1111111\nbranch refs/heads/main${wtBlock}\n`, stderr: "" };
    }
    if (args.includes("status")) return { code: 0, stdout: dirty ? " M a.txt\n" : "", stderr: "" };
    if (args.includes("--absolute-git-dir")) return { code: 0, stdout: `${main}/.git/worktrees/hc-test-wt\n`, stderr: "" };
    if (args.includes("--get-regexp")) return { code: 1, stdout: "", stderr: "" };
    if (args[0] === "worktree" && args[1] === "remove") {
      removedOnce = true;
      if (removeFails) return { code: 255, stdout: "", stderr: `error: failed to delete '${top}': Permission denied\n` };
      return { code: 0, stdout: "", stderr: "" };
    }
    return { code: 0, stdout: "", stderr: "" };
  };
}

test("E2E (Windows): bg worker を確認画面に出し、claude stop で停止完了を待ってから worktree を消す", async () => {
  const top = "C:/Users/polle/.herdr/worktrees/h/hc-test-wt";
  const main = "C:/Users/polle/h";
  const cfgDir = "C:\\Users\\polle\\.claude-personal";
  const handleGit = gitExecHandler(top, main);
  let bgAlive = true;
  let stopCalled = false;
  let probeTicksAfterStop = 0;

  const s = resetState({
    onExec: async (cmd, args) => {
      const g = handleGit(cmd, args);
      if (g) return g;
      if (cmd === "powershell.exe") {
        const ps = args.at(-1);
        if (ps.includes("Get-ChildItem") && ps.includes("roster.json")) {
          return {
            code: 0,
            stdout: JSON.stringify([
              {
                configDir: cfgDir,
                raw: JSON.stringify({
                  supervisorPid: 37952,
                  workers: bgAlive
                    ? { "9d15bab6": { pid: 38364, sessionId: "sid-1", cwd: top, dispatch: { seed: { name: "裏タスク" } } } }
                    : {},
                }),
                alive: bgAlive ? [37952, 38364] : [37952],
              },
            ]),
            stderr: "",
          };
        }
        if (ps.includes("claude agents --json")) {
          return {
            code: 0,
            stdout: JSON.stringify(
              bgAlive
                ? [{ id: "9d15bab6", kind: "background", sessionId: "sid-1", cwd: top, pid: 38364, name: "裏タスク", status: "working" }]
                : [],
            ),
            stderr: "",
          };
        }
        if (ps.includes("claude stop")) {
          assert.equal(decodePsStrExpr(ps, "env:CLAUDE_CONFIG_DIR"), cfgDir);
          assert.equal(decodePsStrExpr(ps, "id"), "9d15bab6");
          stopCalled = true;
          return { code: 0, stdout: "", stderr: "" };
        }
        if (ps.includes("$rosters = @()")) {
          // 1 回目の poll ではまだ PID が生きていて、2 回目で終了する
          probeTicksAfterStop++;
          if (probeTicksAfterStop >= 2) bgAlive = false;
          return {
            code: 0,
            stdout: JSON.stringify({
              alive: bgAlive ? [37952, 38364] : [37952],
              rosters: [
                {
                  configDir: cfgDir,
                  raw: JSON.stringify({
                    supervisorPid: 37952,
                    workers: bgAlive ? { "9d15bab6": { pid: 38364, sessionId: "sid-1", cwd: top } } : {},
                  }),
                },
              ],
            }),
            stderr: "",
          };
        }
      }
      return { code: 0, stdout: "", stderr: "" };
    },
  });

  const cx = makeCx();
  const view = new mod.default();
  try {
    view.init({}, cx);
    await waitFor(() => view.info !== undefined);

    const texts = collectTexts(view.render(cx));
    assert.ok(texts.some((t) => t.includes("Claude Code の裏セッションも止める (1)")), `got: ${texts.join(" | ")}`);
    assert.ok(texts.includes("9d15bab6"));
    assert.ok(texts.includes("裏タスク"));
    assert.ok(texts.includes("claude · personal"));
    assert.ok(texts.some((t) => t.includes("作業中か答え待ちの Claude Code 裏セッションが 1 つある")));

    view.go(cx);
    await waitFor(() => view.job?.done === true);

    assert.equal(stopCalled, true);
    assert.ok(probeTicksAfterStop >= 2, "PID 終了まで待った");
    assert.equal(view.job.ok, true, view.job.message);
    assert.ok(s.hcCalls.some((a) => a[0] === "kill" && a[1] === "t1"));
    assert.ok(s.ran.some(([name]) => name === "space.close"));
    assert.ok(s.notified.some((n) => n.level === "success"));
    // 成功時は PjpWinCwd を一切呼ばない
    assert.ok(!s.execCalls.some((c) => c.args.join(" ").includes("PjpWinCwd")));
  } finally {
    cx.cleanup();
  }
});

test("E2E (Windows): bg worker が止まらないと space と worktree に触れずにエラー停止する", async () => {
  const top = "C:/Users/polle/.herdr/worktrees/h/hc-stuck";
  const main = "C:/Users/polle/h";
  const cfgDir = "C:\\Users\\polle\\.claude-personal";
  const handleGit = gitExecHandler(top, main);

  const s = resetState({
    props: { space: "sp-stuck", overlay: "ov-stuck" },
    spaces: [
      { id: "sp-stuck", name: "hc/stuck", machine: null, folder: top, tabs: [{ id: "tab1", index: 1, name: "1", named: false }] },
    ],
    panes: [{ id: "p1", tab: "tab1", terminal: "t1", cwd: top, program: { name: "pwsh" }, title: "pwsh", status: null }],
    terminals: [{ address: "t1", state: "live", cwd: top, program: { name: "pwsh" }, labels: { "herdr.space": "sp-stuck" } }],
    onExec: async (cmd, args) => {
      const g = handleGit(cmd, args);
      if (g) return g;
      const ps = args.at(-1);
      if (ps.includes("Get-ChildItem") && ps.includes("roster.json")) {
        return {
          code: 0,
          stdout: JSON.stringify([
            {
              configDir: cfgDir,
              raw: JSON.stringify({ supervisorPid: 37952, workers: { stuck99: { pid: 44444, sessionId: "sid-s", cwd: top } } }),
              alive: [37952, 44444],
            },
          ]),
          stderr: "",
        };
      }
      if (ps.includes("claude agents --json")) {
        return {
          code: 0,
          stdout: JSON.stringify([{ id: "stuck99", kind: "background", sessionId: "sid-s", cwd: top, pid: 44444, name: "粘る裏セッション", status: "working" }]),
          stderr: "",
        };
      }
      if (ps.includes("claude stop")) return { code: 1, stdout: "", stderr: "daemon refused" };
      if (ps.includes("$rosters = @()")) {
        return {
          code: 0,
          stdout: JSON.stringify({
            alive: [37952, 44444],
            rosters: [{ configDir: cfgDir, raw: JSON.stringify({ supervisorPid: 37952, workers: { stuck99: { pid: 44444, cwd: top } } }) }],
          }),
          stderr: "",
        };
      }
      return { code: 0, stdout: "", stderr: "" };
    },
  });

  const cx = makeCx();
  const view = new mod.default();
  try {
    view.init({}, cx);
    await waitFor(() => view.info !== undefined);
    view.go(cx);
    await waitFor(() => view.job?.done === true);

    assert.equal(view.job.ok, false);
    assert.ok(view.job.message.includes("stuck99"), view.job.message);
    assert.ok(view.job.message.includes("space と worktree には触っていない"), view.job.message);
    assert.equal(s.ran.length, 0, "space.close を打っていない");
    assert.ok(!s.execCalls.some((c) => c.cmd === "git" && c.args[0] === "worktree" && c.args[1] === "remove"), "git worktree remove を打っていない");
  } finally {
    cx.cleanup();
  }
});

test("E2E (Windows): 開いた後に bg worker が増えたら recheck でもう一度 Enter を求める", async () => {
  const top = "C:/Users/polle/.herdr/worktrees/h/hc-recheck";
  const main = "C:/Users/polle/h";
  const cfgDir = "C:\\Users\\polle\\.claude";
  const handleGit = gitExecHandler(top, main);
  let scanCount = 0;

  resetState({
    props: { space: "sp-re", overlay: "ov-re" },
    spaces: [{ id: "sp-re", name: "hc/re", machine: null, folder: top, tabs: [{ id: "tab1", index: 1, name: "1", named: false }] }],
    panes: [{ id: "p1", tab: "tab1", terminal: "t1", cwd: top, program: { name: "pwsh" }, title: "pwsh", status: null }],
    terminals: [{ address: "t1", state: "live", cwd: top, program: { name: "pwsh" }, labels: { "herdr.space": "sp-re" } }],
    onExec: async (cmd, args) => {
      const g = handleGit(cmd, args);
      if (g) return g;
      const ps = args.at(-1);
      if (ps.includes("Get-ChildItem") && ps.includes("roster.json")) {
        scanCount++;
        if (scanCount === 1) return { code: 0, stdout: "[]", stderr: "" };
        return {
          code: 0,
          stdout: JSON.stringify([
            {
              configDir: cfgDir,
              raw: JSON.stringify({ supervisorPid: 5000, workers: { newbg1: { pid: 5001, cwd: top } } }),
              alive: [5000, 5001],
            },
          ]),
          stderr: "",
        };
      }
      if (ps.includes("claude agents --json")) {
        return {
          code: 0,
          stdout: JSON.stringify([{ id: "newbg1", kind: "background", cwd: top, pid: 5001, name: "後から増えた", status: "idle" }]),
          stderr: "",
        };
      }
      return { code: 0, stdout: "", stderr: "" };
    },
  });

  const cx = makeCx();
  const view = new mod.default();
  try {
    view.init({}, cx);
    await waitFor(() => view.info !== undefined);
    assert.equal(view.info.bgSessions.length, 0);

    view.go(cx);
    await waitFor(() => !view.busy);
    assert.equal(view.job, null, "1 回目では実行しない");
    assert.ok(view.notice.includes("Claude Code の裏セッションが増えた"), view.notice);
    assert.equal(view.info.bgSessions.length, 1);
    assert.equal(view.info.bgSessions[0].id, "newbg1");
  } finally {
    cx.cleanup();
  }
});

test("E2E (Windows): cleanup の最終失敗時だけ CWD 保持プロセスを調べてエラー文に添える", async () => {
  const top = "C:/Users/polle/.herdr/worktrees/h/hc-fail";
  const main = "C:/Users/polle/h";
  const handleGit = gitExecHandler(top, main, { removeFails: true, registeredAfterFail: false });
  let rmdirAttempts = 0;
  let cwdCheckAtAttempt = [];

  const s = resetState({
    props: { space: "sp-fail", overlay: "ov-fail" },
    spaces: [{ id: "sp-fail", name: "hc/fail", machine: null, folder: top, tabs: [{ id: "tab1", index: 1, name: "1", named: false }] }],
    panes: [{ id: "p1", tab: "tab1", terminal: "t1", cwd: top, program: { name: "pwsh" }, title: "pwsh", status: null }],
    terminals: [{ address: "t1", state: "live", cwd: top, program: { name: "pwsh" }, labels: { "herdr.space": "sp-fail" } }],
    onExec: async (cmd, args) => {
      const g = handleGit(cmd, args);
      if (g) return g;
      const ps = args.at(-1);
      if (ps.includes("Get-ChildItem") && ps.includes("roster.json")) return { code: 0, stdout: "[]", stderr: "" };
      if (ps.includes("[System.IO.Directory]::Delete")) {
        rmdirAttempts++;
        return { code: 1, stdout: "", stderr: "別のプロセスで使用されているため、プロセスはファイル 'hc-fail' にアクセスできません。" };
      }
      if (ps.includes("PjpWinCwd")) {
        cwdCheckAtAttempt.push(rmdirAttempts);
        assert.ok(ps.startsWith(mod.PS_UTF8));
        assert.equal(decodePsStrExpr(ps, "t"), top.toLowerCase());
        return {
          code: 0,
          stdout: JSON.stringify([
            { name: "conhost", pid: 41712, cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-fail" },
            { name: "claude", pid: 38364, cwd: "\\\\?\\C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-fail\\sub" },
            { name: "other", pid: 11111, cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-other" },
          ]),
          stderr: "",
        };
      }
      return { code: 0, stdout: "", stderr: "" };
    },
  });

  const cx = makeCx();
  const view = new mod.default();
  try {
    view.init({}, cx);
    await waitFor(() => view.info !== undefined);
    view.go(cx);
    await waitFor(() => view.job?.done === true);

    assert.equal(view.job.ok, false);
    assert.equal(rmdirAttempts, 4, "4 回試す");
    assert.deepEqual(cwdCheckAtAttempt, [4], "最終試行 (4 回目) の後だけ 1 回呼ぶ");
    assert.ok(view.job.message.includes("別のプロセスで使用されているため"), view.job.message);
    assert.ok(view.job.message.includes("フォルダを使用中のプロセス: claude (38364)・conhost (41712)"), view.job.message);
    assert.ok(!view.job.message.includes("other (11111)"), "関係ないフォルダのプロセスは含めない");
    assert.equal(s.notified.at(-1).level, "error");
  } finally {
    cx.cleanup();
  }
});

test("E2E (Windows): CWD 保持プロセス調査が失敗しても元のエラー文を壊さず、リトライ成功時は呼ばない", async () => {
  // 1) CWD 調査が失敗しても元のエラー文を保つ
  const top1 = "C:/Users/polle/.herdr/worktrees/h/hc-cwderr";
  const main = "C:/Users/polle/h";
  const handleGit1 = gitExecHandler(top1, main, { removeFails: true, registeredAfterFail: false });
  resetState({
    props: { space: "sp-ce", overlay: "ov-ce" },
    spaces: [{ id: "sp-ce", name: "hc/ce", machine: null, folder: top1, tabs: [{ id: "tab1", index: 1, name: "1", named: false }] }],
    panes: [{ id: "p1", tab: "tab1", terminal: "t1", cwd: top1, program: { name: "pwsh" }, title: "pwsh", status: null }],
    terminals: [{ address: "t1", state: "live", cwd: top1, program: { name: "pwsh" }, labels: { "herdr.space": "sp-ce" } }],
    onExec: async (cmd, args) => {
      const g = handleGit1(cmd, args);
      if (g) return g;
      const ps = args.at(-1);
      if (ps.includes("Get-ChildItem") && ps.includes("roster.json")) return { code: 0, stdout: "[]", stderr: "" };
      if (ps.includes("[System.IO.Directory]::Delete")) return { code: 1, stdout: "", stderr: "元の日本語エラー文" };
      if (ps.includes("PjpWinCwd")) throw new Error("Add-Type blocked by policy");
      return { code: 0, stdout: "", stderr: "" };
    },
  });

  const cx1 = makeCx();
  const v1 = new mod.default();
  try {
    v1.init({}, cx1);
    await waitFor(() => v1.info !== undefined);
    v1.go(cx1);
    await waitFor(() => v1.job?.done === true);
    assert.equal(v1.job.ok, false);
    assert.ok(v1.job.message.includes("元の日本語エラー文"), v1.job.message);
    assert.ok(!v1.job.message.includes("フォルダを使用中のプロセス"), v1.job.message);
  } finally {
    cx1.cleanup();
  }

  // 2) リトライ 2 回目で成功すれば CWD 調査は 0 回
  const top2 = "C:/Users/polle/.herdr/worktrees/h/hc-retryok";
  const handleGit2 = gitExecHandler(top2, main, { removeFails: true, registeredAfterFail: false });
  let attempts = 0;
  const s2 = resetState({
    props: { space: "sp-ro", overlay: "ov-ro" },
    spaces: [{ id: "sp-ro", name: "hc/ro", machine: null, folder: top2, tabs: [{ id: "tab1", index: 1, name: "1", named: false }] }],
    panes: [{ id: "p1", tab: "tab1", terminal: "t1", cwd: top2, program: { name: "pwsh" }, title: "pwsh", status: null }],
    terminals: [{ address: "t1", state: "live", cwd: top2, program: { name: "pwsh" }, labels: { "herdr.space": "sp-ro" } }],
    onExec: async (cmd, args) => {
      const g = handleGit2(cmd, args);
      if (g) return g;
      const ps = args.at(-1);
      if (ps.includes("Get-ChildItem") && ps.includes("roster.json")) return { code: 0, stdout: "[]", stderr: "" };
      if (ps.includes("[System.IO.Directory]::Delete")) {
        attempts++;
        return attempts === 1 ? { code: 1, stdout: "", stderr: "busy" } : { code: 0, stdout: "removed\n", stderr: "" };
      }
      return { code: 0, stdout: "", stderr: "" };
    },
  });

  const cx2 = makeCx();
  const v2 = new mod.default();
  try {
    v2.init({}, cx2);
    await waitFor(() => v2.info !== undefined);
    v2.go(cx2);
    await waitFor(() => v2.job?.done === true);
    assert.equal(v2.job.ok, true);
    assert.equal(attempts, 2);
    assert.ok(!s2.execCalls.some((c) => c.args.join(" ").includes("PjpWinCwd")));
  } finally {
    cx2.cleanup();
  }
});

test("findClaudeBg: claude agents --json が失敗したときは生きている roster の worker にフォールバックする", async () => {
  resetState({
    onExec: async (_cmd, args) => {
      const ps = args.at(-1);
      if (ps.includes("Get-ChildItem") && ps.includes("roster.json")) {
        return {
          code: 0,
          stdout: JSON.stringify([
            {
              configDir: "C:\\Users\\polle\\.claude-personal",
              raw: JSON.stringify({
                supervisorPid: 1000,
                workers: {
                  alive1: { pid: 1001, sessionId: "s1", cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-fb", dispatch: { seed: { name: "生存" } } },
                  dead1: { pid: 1002, sessionId: "s2", cwd: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-fb", dispatch: { seed: { name: "終了済" } } },
                },
              }),
              alive: [1000, 1001],
            },
          ]),
          stderr: "",
        };
      }
      if (ps.includes("claude agents --json")) return { code: 127, stdout: "", stderr: "claude not found" };
      return { code: 0, stdout: "", stderr: "" };
    },
  });
  const found = await mod.findClaudeBg("C:/Users/polle/.herdr/worktrees/h/hc-fb", null);
  assert.equal(found.length, 1);
  assert.equal(found[0].id, "alive1");
  assert.equal(found[0].name, "生存");
});

test("E2E (Linux remote): Linux パスでは cleanup 最終失敗でも Windows の PjpWinCwd を呼ばない", async () => {
  const top = "/home/pollenjp/.herdr/worktrees/dotfiles/wt-linux-fail";
  const main = "/home/pollenjp/ghq/github.com/pollenjp/dotfiles";
  const handleGit = gitExecHandler(top, main, { removeFails: true, registeredAfterFail: false });
  const s = resetState({
    props: { space: "pjp-lynx/sp-l", overlay: "ov-l" },
    spaces: [{ id: "pjp-lynx/sp-l", name: "wt-l", machine: "pjp-lynx", folder: top, tabs: [{ id: "pjp-lynx/tab1", index: 1, name: "1", named: false }] }],
    panes: [{ id: "pjp-lynx/p1", tab: "pjp-lynx/tab1", terminal: "pjp-lynx/t1", cwd: top, program: { name: "fish" }, title: "fish", status: null }],
    terminals: [{ address: "pjp-lynx/t1", state: "live", cwd: top, program: { name: "fish" }, labels: { "herdr.space": "sp-l" } }],
    onExec: async (cmd, args) => {
      const g = handleGit(cmd, args);
      if (g) return g;
      if (cmd === "sh" && args[1] === 'printf %s "$HOME"') return { code: 0, stdout: "/home/pollenjp", stderr: "" };
      if (cmd === "sh" && args[1].includes("roster.json")) return { code: 0, stdout: "", stderr: "" };
      if (cmd === "sh" && args[1].includes("rmdir")) return { code: 1, stdout: "", stderr: "rmdir: Directory not empty" };
      return { code: 0, stdout: "", stderr: "" };
    },
  });

  const cx = makeCx();
  const view = new mod.default();
  try {
    view.init({}, cx);
    await waitFor(() => view.info !== undefined);
    view.go(cx);
    await waitFor(() => view.job?.done === true);
    assert.equal(view.job.ok, false);
    assert.ok(!s.execCalls.some((c) => c.cmd === "powershell.exe"), "Linux remote では powershell.exe を呼ばない");
  } finally {
    cx.cleanup();
  }
});

test("E2E (セキュリティ): 不正な bg セッション ID は claude stop に渡さず安全に止める", async () => {
  const top = "C:/Users/polle/.herdr/worktrees/h/hc-badid";
  const main = "C:/Users/polle/h";
  const cfgDir = "C:\\Users\\polle\\.claude";
  const handleGit = gitExecHandler(top, main);

  const s = resetState({
    props: { space: "sp-bad", overlay: "ov-bad" },
    spaces: [{ id: "sp-bad", name: "hc/bad", machine: null, folder: top, tabs: [{ id: "tab1", index: 1, name: "1", named: false }] }],
    panes: [{ id: "p1", tab: "tab1", terminal: "t1", cwd: top, program: { name: "pwsh" }, title: "pwsh", status: null }],
    terminals: [{ address: "t1", state: "live", cwd: top, program: { name: "pwsh" }, labels: { "herdr.space": "sp-bad" } }],
    onExec: async (cmd, args) => {
      const g = handleGit(cmd, args);
      if (g) return g;
      const ps = args.at(-1);
      if (ps.includes("Get-ChildItem") && ps.includes("roster.json")) {
        return {
          code: 0,
          stdout: JSON.stringify([
            {
              configDir: cfgDir,
              raw: JSON.stringify({ supervisorPid: 6000, workers: { "--help": { pid: 6001, cwd: top } } }),
              alive: [6000, 6001],
            },
          ]),
          stderr: "",
        };
      }
      if (ps.includes("claude agents --json")) {
        return {
          code: 0,
          stdout: JSON.stringify([{ id: "--help", kind: "background", cwd: top, pid: 6001, name: "悪意ID", status: "idle" }]),
          stderr: "",
        };
      }
      return { code: 0, stdout: "", stderr: "" };
    },
  });

  const cx = makeCx();
  const view = new mod.default();
  try {
    view.init({}, cx);
    await waitFor(() => view.info !== undefined);
    view.go(cx);
    await waitFor(() => view.job?.done === true);
    assert.equal(view.job.ok, false);
    assert.ok(!s.execCalls.some((c) => c.args.join(" ").includes("claude stop")), "不正 ID は claude stop を呼ばない");
    assert.equal(s.ran.length, 0);
  } finally {
    cx.cleanup();
  }
});
