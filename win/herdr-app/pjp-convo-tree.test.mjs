// pjp-convo-tree (herdr-app の mod。隣の mods/pjp-convo-tree/) の木の組み方・最後の agent の控え・描き方と、pjp-sidebar-tabs のキーの命令
// (prev・next) を、herdr-app の外 (node) で確かめる。
//
//   node --test win/herdr-app/pjp-convo-tree.test.mjs
//
// CI の workflow pjp-spaces が流す。pjp-spaces.test.mjs と同じく、一時ディレクトリの node_modules に gpui-kit・gpui-base・herdr の偽物を置き、
// mod のファイルを写して読む。見た目 (並び・色・線) は herdr-app で確かめる (win/README.md の「ConvTree (pjp-convo-tree)」)。

import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, copyFileSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const mods = join(here, "mods");

const FAKE_UI = `
const NODE = Symbol.for("pjp-convo-tree.fake-node");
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
export const spaces = () => S().spaces;
export const panes = () => S().panes ?? [];
export const terminals = () => S().terminals ?? [];
export const agents = () => S().agents ?? [];
export const focused = () => S().focused ?? null;
export const run = (name, args) => { S().ran.push([name, args]); return null; };
export const exec = async (cmd, args, opts) => {
  S().execCalls?.push([cmd, args, opts]);
  if (S().execImpl) return S().execImpl(cmd, args, opts);
  return { code: 1, stdout: "", stderr: "" };
};
export const hc = async (args) => { S().hc.push(args); return { code: 0, stdout: "", stderr: "" }; };
export const theme = () => new Proxy({}, { get: (_t, k) => (typeof k === "string" ? "#" + k : undefined) });
export const shared = (k) => S().shared[k];
export const setShared = (k, v) => {
  S().shared = S().shared ?? {};
  S().shared[k] = v;
  S().sharedWrites?.push([k, v]);
};
export const setAgentOrder = (list) => { S().order = list; return null; };
export const layout = () => S().layout;
export const props = () => S().props ?? {};
export const checking = () => Boolean(S().checking);
export const nextCommand = () => S().commands?.shift() ?? new Promise(() => {});
export const appHome = () => S().appHome ?? "";
export const home = () => S().home ?? "";
export const readTextFile = async (p) => {
  S().read?.push(p);
  if (S().readTextFile) return S().readTextFile(p);
  return S().files?.[p] ?? null;
};
`;

let work;
let tree;
let tabs;

before(async () => {
  work = mkdtempSync(join(tmpdir(), "pjp-convo-tree-test-"));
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
  // mod の .js を ES module として読ませる
  writeFileSync(join(work, "package.json"), JSON.stringify({ type: "module" }));
  for (const [dir, files] of [
    ["pjp-convo-tree", ["main.js", "marks.js"]],
    ["pjp-sidebar-tabs", ["main.js", "attention.js"]],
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
  tree = await import(pathToFileURL(join(work, "pjp-convo-tree", "main.js")).href);
  tabs = await import(pathToFileURL(join(work, "pjp-sidebar-tabs", "main.js")).href);
});

after(() => {
  if (work) rmSync(work, { recursive: true, force: true });
});

// ---- 場面の部品 ----------------------------------------------------------------------------------------------------

function space(id, name, { machine = null, tabs: n = 1, branch = null, active = false, folder = "" } = {}) {
  const q = (s) => (machine ? `${machine}/${s}` : s);
  return {
    id: q(id),
    name,
    machine,
    index: 1,
    named: true,
    folder,
    branch,
    active,
    status: null,
    tabs: Array.from({ length: n }, (_, i) => ({ id: q(`${id}-tab${i + 1}`), index: i + 1 })),
  };
}

const CLAUDE = { key: "claude", name: "Claude Code", icon: "icons/claude.svg", tint: false, shell: false, agent: true };
const AGY = { key: "agy", name: "Antigravity", icon: "icons/agy.svg", tint: true, shell: false, agent: true };
const PWSH = { key: "shell", name: "pwsh", icon: "icons/pwsh.svg", tint: true, shell: true, agent: false };
// hc run --bg の常駐のプログラム (shell でない)
const BGPROG = { key: "program", name: "node", icon: null, tint: false, shell: false, agent: false };

function term(address, { space: sp, tab = 1, parent = null, role, letter, ticket, program = PWSH, status = null, state = "live", name, labels = {} } = {}) {
  const l = { ...labels };
  if (sp) {
    l["herdr.space"] = sp;
    l["herdr.tab"] = `${sp}-tab${tab}`;
  }
  if (role) l["pjp.role"] = role;
  if (letter) l["pjp.letter"] = letter;
  if (ticket) l["pjp.ticket"] = ticket;
  return { address, parent, state, status, name, program, labels: l };
}

function pane(id, tab, { terminal = null, mod, program = PWSH, status = null, focused = false } = {}) {
  return terminal ? { pane: id, terminal, tab, title: "", cwd: null, program, status, focused } : { pane: id, terminal: null, mod, tab, title: mod, focused };
}

// ハブの space h (panel・会話 t1・問い)、子 A の space (wsl1。最初の shell と子の claude)、A の孫 A1 の space、子 B の space (agent を抜けた)、
// 素の space x
function world() {
  return {
    spaces: [
      space("sh", "TKT-1 ハブの題", { branch: "hc/hub-1" }),
      space("sx", "~"),
      space("sa", "A dotfiles: 子の題", { machine: "wsl1", branch: "feat/a" }),
      space("sb", "B infra: 子の題", { machine: "wsl1" }),
      space("sg", "A1 孫の題", { machine: "wsl1" }),
    ],
    terminals: [
      term("t1", { space: "sh", role: "hub", ticket: "TKT-1", program: CLAUDE, status: "working" }),
      term("t9", { space: "sx" }),
      term("wsl1/t10", { space: "sa" }),
      term("wsl1/t11", { space: "sa", parent: "t1", role: "child", letter: "A", program: CLAUDE, status: "done" }),
      term("wsl1/t20", { space: "sb", parent: "t1", role: "child", letter: "B", labels: { "pjp.agent.last": JSON.stringify({ key: "agy", name: "Antigravity", icon: "icons/agy.svg", tint: true }) } }),
      term("wsl1/t30", { space: "sg", parent: "wsl1/t11", role: "child", letter: "A1", program: CLAUDE, status: "blocked" }),
      // 子 A の手伝いの常駐の端末 (ペインが無い。hc run --bg)
      term("wsl1/t12", { parent: "wsl1/t11", name: "helper", program: BGPROG, status: "working" }),
    ],
    panes: [
      pane("p1", "sh-tab1", { mod: "pjp-hub-panel" }),
      pane("p2", "sh-tab1", { terminal: "t1", program: CLAUDE, status: "working" }),
      pane("p3", "sh-tab1", { mod: "pjp-hub-panel" }),
      pane("p9", "sx-tab1", { terminal: "t9" }),
      pane("wsl1/p10", "wsl1/sa-tab1", { terminal: "wsl1/t10" }),
      pane("wsl1/p11", "wsl1/sa-tab1", { terminal: "wsl1/t11", program: CLAUDE, status: "done" }),
      pane("wsl1/p20", "wsl1/sb-tab1", { terminal: "wsl1/t20" }),
      pane("wsl1/p30", "wsl1/sg-tab1", { terminal: "wsl1/t30", program: CLAUDE, status: "blocked" }),
    ],
  };
}

const build = (w) => tree.convoTree(w.terminals, w.spaces, w.panes);
// 木を 1 行 1 つの字に (段の深さで字下げ)
function outline(nodes, depth = 0, out = []) {
  for (const n of nodes) {
    const what =
      n.kind === "space" ? `space ${n.space.id}` : n.kind === "pane" ? `${n.role} ${n.pane.pane}${n.last ? ` (${n.last.key})` : ""}` : `sub ${n.term.address}`;
    out.push(`${"  ".repeat(depth)}${what}`);
    outline(n.children, depth + 1, out);
  }
  return out;
}

// ---- 木の組み方 ----------------------------------------------------------------------------------------------------

test("marks.js は pjp-spaces の写しと同じ中身 (herdr-app は mod のフォルダの外を import させない)", () => {
  assert.equal(readFileSync(join(mods, "pjp-convo-tree", "marks.js"), "utf8"), readFileSync(join(mods, "pjp-spaces", "marks.js"), "utf8"));
});

test("ハブの space の下にペイン、agent の端末の下に子の space (孫も入れ子)、どの木にも入らない space はその他", () => {
  const t = build(world());
  assert.equal(t.groups.length, 1);
  assert.equal(t.groups[0].label, "~/h");
  assert.deepEqual(outline(t.groups[0].children), [
    "space sh",
    "  agent p2",
    "    space wsl1/sa",
    "      agent wsl1/p11",
    "        sub wsl1/t12",
    "        space wsl1/sg",
    "          agent wsl1/p30",
    "    space wsl1/sb",
    "      last wsl1/p20 (agy)",
    "  question p3",
  ]);
  // 素の shell だけの端末 (子 A の最初の pwsh wsl1/p10・素の space の p9) は空の端末として出さない
  assert.deepEqual(outline(t.other.children), ["space sx"]);
  assert.equal(t.other.key, tree.OTHER);
});

test("同じ space にペインのある子は二重に出さず、1 つの space は木に 1 回だけ出す", () => {
  const w = world();
  // 子 A の claude が、同じ space に手伝いの端末をペインで開いた
  w.terminals.push(term("wsl1/t13", { space: "sa", parent: "wsl1/t11", program: BGPROG }));
  w.panes.push(pane("wsl1/p13", "wsl1/sa-tab1", { terminal: "wsl1/t13", program: BGPROG }));
  // B の space に、A の子もいる (先に辿った A の下に出る)
  w.terminals.push(term("wsl1/t21", { space: "sb", parent: "wsl1/t11", role: "child", letter: "C" }));
  const lines = outline(build(w).groups[0].children);
  assert.equal(lines.filter((l) => l.includes("wsl1/p13")).length, 1);
  assert.equal(lines.filter((l) => l.includes("space wsl1/sb")).length, 1);
  assert.ok(lines.indexOf("        space wsl1/sb") > lines.indexOf("      agent wsl1/p11"), lines.join("\n"));
});

test("旧い形のハブ (pjp.role なし・親なしで child の子がいる) も根にし、根はマシンごとの群 (このマシンが先)", () => {
  const w = world();
  w.spaces.push(space("so", "旧いハブ"), space("sr", "遠いハブ", { machine: "vps" }));
  w.terminals.push(term("t5", { space: "so", program: CLAUDE }), term("wsl1/t50", { parent: "t5", role: "child", space: "sb" }));
  w.terminals.push(term("vps/t2", { space: "sr", role: "hub", program: CLAUDE }));
  w.panes.push(pane("p5", "so-tab1", { terminal: "t5", program: CLAUDE }), pane("vps/p2", "vps/sr-tab1", { terminal: "vps/t2", program: CLAUDE }));
  const t = build(w);
  assert.deepEqual(
    t.groups.map((g) => [g.label, g.children.map((n) => n.space.id)]),
    [
      ["~/h", ["sh", "so"]],
      ["vps · ~/h", ["vps/sr"]],
    ],
  );
});

test("label の space とペインの space が違えば、ペインを信じる (ペインを動かした後の古い label で子が消えない)", () => {
  const w = world();
  // ハブ t1 の label は子 B の space を指したまま (古い)、ペインはハブの space。ペインの無い子 t60 の label も B の space
  w.terminals = w.terminals.map((x) => (x.address === "t1" ? { ...x, labels: { ...x.labels, "herdr.space": "wsl1/sb" } } : x));
  w.terminals.push(term("wsl1/t60", { space: "sb", parent: "t1", name: "bg", program: BGPROG }));
  const lines = outline(build(w).groups[0].children);
  assert.equal(lines[0], "space sh");
  assert.ok(lines.includes("      sub wsl1/t60"), lines.join("\n"));
});

test("生きている親のいる pjp.role=hub の端末は根にせず、親の下に入れ子にする (spaces() の並びによらない)", () => {
  for (const first of [true, false]) {
    const w = world();
    const extra = space("s2", "二つ目のハブ");
    w.spaces = first ? [extra, ...w.spaces] : [...w.spaces, extra];
    w.terminals.push(term("t2", { space: "s2", role: "hub", parent: "t1", program: CLAUDE }));
    w.panes.push(pane("p20", "s2-tab1", { terminal: "t2", program: CLAUDE }));
    const t = build(w);
    assert.deepEqual(
      t.groups[0].children.map((n) => n.space.id),
      ["sh"],
      String(first),
    );
    assert.ok(outline(t.groups[0].children).includes("    space s2"), String(first));
  }
});

test("マシンの名前が other でも、根の群の key はその他の節と重ならない", () => {
  const w = world();
  w.spaces.push(space("sr", "遠いハブ", { machine: "other" }));
  w.terminals.push(term("other/t2", { space: "sr", role: "hub", program: CLAUDE }));
  const t = build(w);
  assert.deepEqual(
    t.groups.map((g) => g.key),
    ["hub:", "hub:other"],
  );
  assert.notEqual(t.groups[1].key, tree.OTHER);
});

test("終わった端末 (state が live でない) は根にも子にもしない (ペインが残れば、その下に生きている子はつながる)", () => {
  const w = world();
  w.terminals = w.terminals.map((x) => (x.address === "t1" ? { ...x, state: "exited" } : x));
  w.terminals = w.terminals.map((x) => (x.address === "wsl1/t20" ? { ...x, state: "exited" } : x));
  const t = build(w);
  assert.deepEqual(t.groups, []);
  const lines = outline(t.other.children);
  assert.equal(lines[0], "space sh");
  assert.ok(lines.includes("    space wsl1/sa"), lines.join("\n"));
  // 終わった子 B は子にしないので、B の space は木の下に出ず、その他の並びに出る
  assert.ok(lines.includes("space wsl1/sb"), lines.join("\n"));
});

test("ペインに映っていない端末のうち、その space にいて親が同じ space にいないものは、space の末尾に端末の行で出す", () => {
  const w = world();
  w.terminals.push(term("t40", { space: "sx", program: AGY, status: "idle" }));
  assert.deepEqual(outline(build(w).other.children), ["space sx", "  sub t40"]);
});

test("空の端末 (前面が shell だけで、agent も最後の agent の控えも子も無い) は出さない。常駐・shell の中のコマンド・控えのある端末は出す", () => {
  const w = world();
  const NVIM = { key: "nvim", name: "Neovim", icon: "icons/nvim.svg", tint: false, shell: false, agent: false };
  // 子 A の space: 最初の pwsh (空)・pwsh の中で nvim が前面 (出す)。子 A の claude が立てた、ペインの無い素の pwsh (空) と常駐の node (出す)
  w.terminals.push(term("wsl1/t14", { space: "sa", program: NVIM }));
  w.panes.push(pane("wsl1/p14", "wsl1/sa-tab1", { terminal: "wsl1/t14", program: NVIM }));
  w.terminals.push(term("wsl1/t15", { parent: "wsl1/t11", name: "idle-shell", program: PWSH }));
  // 素の pwsh でも、子 (常駐の端末) を立てていれば出す
  w.terminals.push(term("t16", { space: "sx", program: PWSH }), term("t17", { parent: "t16", program: BGPROG }));
  w.panes.push(pane("p16", "sx-tab1", { terminal: "t16", program: PWSH }));
  const t = build(w);
  const lines = outline([...t.groups[0].children, ...t.other.children]);
  assert.ok(!lines.some((l) => l.includes("wsl1/p10") || l.includes("wsl1/t15") || l.includes(" p9")), lines.join("\n"));
  assert.ok(lines.includes("      terminal wsl1/p14"), lines.join("\n"));
  assert.ok(lines.includes("        sub wsl1/t12"), lines.join("\n"));
  assert.ok(lines.includes("      last wsl1/p20 (agy)"), lines.join("\n"));
  assert.ok(lines.includes("  terminal p16") && lines.includes("    sub t17"), lines.join("\n"));
});

test("ほかの mod のペインは mod の名前で、pjp-hub-panel の写しも panel (出さない) と問いに見分ける", () => {
  const w = world();
  w.panes = w.panes.map((p) => (p.pane === "p3" ? { ...p, mod: "pjp-hub-panel-dev", title: "pjp-hub-panel-dev" } : p));
  w.panes.push(pane("p4", "sh-tab1", { mod: "files" }));
  // 端末のペインより前の pjp-hub-panel の写しは panel (まとめ) とみて出さない
  w.panes.unshift(pane("p0", "sh-tab1", { mod: "pjp-hub-panel-dev" }));
  const kids = build(w).groups[0].children[0].children;
  assert.deepEqual(
    kids.map((n) => n.role),
    ["agent", "question", "mod"],
  );
  assert.ok(!kids.some((n) => n.pane?.pane === "p0" || n.pane?.pane === "p1"));
});

test("isHubWorktreeFolder / parseWorktreeDir: ~/h の worktree 判定 (Windows・Linux・カスタム worktrees.directory・除外ケース)", () => {
  // settings.json の読み取り
  assert.equal(tree.parseWorktreeDir('{"worktrees":{"directory":"D:\\\\wt"}}'), "D:\\wt");
  assert.equal(tree.parseWorktreeDir('{"worktrees":{"directory":"  ~/custom-wt  "}}'), "~/custom-wt");
  for (const raw of [null, "", "{}", '{"worktrees":{}}', '{"worktrees":{"directory":""}}', '{"worktrees":{"directory":123}}', "broken"]) {
    assert.equal(tree.parseWorktreeDir(raw), null, String(raw));
  }
  // 既定 ~/.herdr/worktrees の一致 (Windows の / と \ の混在・大文字小文字、Linux・macOS・~)
  for (const ok of [
    "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-brave-cloud-7d08",
    "C:/Users/polle/.herdr/worktrees/h/hc-brave-cloud-7d08",
    "C:\\Users/polle/.herdr\\worktrees/h\\hc-mixed\\",
    "c:/USERS/Polle/.HERDR/WORKTREES/H/hc-upper/",
    "/home/pollenjp/.herdr/worktrees/h/hc-linux",
    "/root/.herdr/worktrees/h/hc-root",
    "/Users/alice/.herdr/worktrees/h/hc-mac",
    "~/.herdr/worktrees/h/hc-tilde",
  ]) {
    assert.equal(tree.isHubWorktreeFolder(ok), true, ok);
  }
  // 除外: 本体の ~/h、他 repo の worktree、h 直下でないもの、Linux の大文字 H、不正値
  for (const ng of [
    "",
    null,
    "C:\\Users\\polle\\h",
    "~/h",
    "/home/pollenjp/h",
    "C:\\Users\\polle\\.herdr\\worktrees\\dotfiles\\feat-a",
    "/home/pollenjp/.herdr/worktrees/dotfiles/feat-a",
    "~/.herdr/worktrees/hub/hc-a",
    "C:\\Users\\polle\\.herdr\\worktrees\\h",
    "C:\\Users\\polle\\.herdr\\worktrees\\h\\",
    "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-a\\sub",
    "C:\\Users\\polle\\.herdr\\worktrees\\h\\..",
    "C:\\Users\\polle\\.herdr\\worktrees\\h\\.",
    "/home/pollenjp/.herdr/worktrees/H/hc-upper-linux",
  ]) {
    assert.equal(tree.isHubWorktreeFolder(ng), false, String(ng));
  }
  // カスタム worktrees.directory (絶対パス・~ 始まり・任意の home)
  assert.equal(tree.isHubWorktreeFolder("d:/MY-WT/H/hc-1", { worktreeDir: "D:\\my-wt" }), true);
  assert.equal(tree.isHubWorktreeFolder("D:\\my-wt\\dotfiles\\feat-1", { worktreeDir: "D:\\my-wt" }), false);
  assert.equal(tree.isHubWorktreeFolder("/srv/wt/h/hc-1", { worktreeDir: "/srv/wt/" }), true);
  assert.equal(tree.isHubWorktreeFolder("/srv/wt/H/hc-1", { worktreeDir: "/srv/wt" }), false);
  assert.equal(tree.isHubWorktreeFolder("C:\\Users\\polle\\custom-wt\\h\\hc-1", { worktreeDir: "~/custom-wt" }), true);
  assert.equal(tree.isHubWorktreeFolder("/home/pollenjp/custom-wt/h/hc-1", { worktreeDir: "~/custom-wt" }), true);
  assert.equal(tree.isHubWorktreeFolder("D:\\Homes\\polle\\.herdr\\worktrees\\h\\hc-1", { home: "D:\\Homes\\polle" }), true);
  // カスタム worktreeDir があっても既定 ~/.herdr/worktrees (リモートマシン等) も一致する
  assert.equal(tree.isHubWorktreeFolder("/home/pollenjp/.herdr/worktrees/h/hc-remote", { worktreeDir: "D:\\my-wt" }), true);
});

test("~/h の新規 worktree space は pjp.role=hub 付与前から根になり、spaces() 順に並ぶ (リモート・除外・重複防止・exited)", () => {
  const w = world();
  // spaces() の先頭と末尾に新規 ~/h worktree を置き、途中の既存 sh (pjp.role=hub) と spaces() 順に揃うか確かめる
  const sFirst = space("sn1", "hc-first", { folder: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-first" });
  const sLast = space("sn2", "hc-last", { folder: "C:/Users/polle/.herdr/worktrees/h/hc-last" });
  // リモートの ~/h worktree (Linux)
  const sRemote = space("sr", "hc-remote", { machine: "wsl1", folder: "/home/pollenjp/.herdr/worktrees/h/hc-remote" });
  // 除外されるべき space: 本体 ~/h・他 repo の worktree・端末がすべて exited・端末なし
  const sMain = space("smain", "h", { folder: "C:\\Users\\polle\\h" });
  const sOtherRepo = space("sdot", "dotfiles-wt", { folder: "C:\\Users\\polle\\.herdr\\worktrees\\dotfiles\\feat-x" });
  const sDead = space("sdead", "hc-dead", { folder: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-dead" });
  const sEmpty = space("sempty", "hc-empty", { folder: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-empty" });
  // 既に sh の子として入れ子になっている space に ~/h worktree の folder が付いていても二重に出さない
  w.spaces = w.spaces.map((s) => (s.id === "wsl1/sa" ? { ...s, folder: "/home/pollenjp/.herdr/worktrees/h/nested-child" } : s));
  // 既存ハブ sh 自身も ~/h worktree の folder を持っていても二重に出さない
  w.spaces = w.spaces.map((s) => (s.id === "sh" ? { ...s, folder: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-hub" } : s));
  w.spaces = [sFirst, ...w.spaces, sLast, sRemote, sMain, sOtherRepo, sDead, sEmpty];
  w.terminals.push(
    term("tn1", { space: "sn1", program: PWSH }),
    term("tn2", { space: "sn2", program: CLAUDE, status: "idle" }),
    term("wsl1/tr", { space: "sr", program: PWSH }),
    term("tmain", { space: "smain", program: PWSH }),
    term("tdot", { space: "sdot", program: PWSH }),
    term("tdead", { space: "sdead", state: "exited", program: PWSH }),
  );
  w.panes.push(
    pane("pn1", "sn1-tab1", { terminal: "tn1", program: PWSH }),
    pane("pn2", "sn2-tab1", { terminal: "tn2", program: CLAUDE, status: "idle" }),
    pane("wsl1/pr", "wsl1/sr-tab1", { terminal: "wsl1/tr", program: PWSH }),
    pane("pmain", "smain-tab1", { terminal: "tmain", program: PWSH }),
    pane("pdot", "sdot-tab1", { terminal: "tdot", program: PWSH }),
    pane("pdead", "sdead-tab1", { terminal: "tdead", program: PWSH }),
  );
  const t = build(w);
  assert.deepEqual(
    t.groups.map((g) => [g.key, g.label, g.children.map((n) => n.space.id)]),
    [
      ["hub:", "~/h", ["sn1", "sh", "sn2"]],
      ["hub:wsl1", "wsl1 · ~/h", ["wsl1/sr"]],
    ],
  );
  // sn2 には Claude のペインがぶら下がり、sn1 は空の shell なので子ペインなし
  assert.deepEqual(outline(t.groups[0].children.filter((n) => n.space.id !== "sh")), ["space sn1", "space sn2", "  agent pn2"]);
  // 除外ケースはすべてその他に入る
  assert.deepEqual(
    t.other.children.map((n) => n.space.id),
    ["sx", "smain", "sdot", "sdead", "sempty"],
  );
});

test("convoTree の第 4 引数でカスタム worktreeDir を渡せる", () => {
  const w = {
    spaces: [space("sc", "hc-custom", { folder: "D:\\worktrees\\h\\hc-custom" })],
    terminals: [term("tc", { space: "sc", program: PWSH })],
    panes: [pane("pc", "sc-tab1", { terminal: "tc", program: PWSH })],
  };
  // 既定のみではその他
  assert.equal(tree.convoTree(w.terminals, w.spaces, w.panes).groups.length, 0);
  // カスタム worktreeDir を渡すと根になる
  const t = tree.convoTree(w.terminals, w.spaces, w.panes, { worktreeDir: "D:\\worktrees" });
  assert.deepEqual(
    t.groups.map((g) => [g.label, g.children.map((n) => n.space.id)]),
    [["~/h", ["sc"]]],
  );
});

// ---- 畳みと並べ方 --------------------------------------------------------------------------------------------------

test("行の頭の線: 兄弟の後ろは ├、最後は └、上の段の続きは │", () => {
  const t = build(world());
  const rows = tree.flatten(t.groups[0].children, () => true);
  const at = (key) => rows.find((r) => r.node.key === key).guides.map((g) => g || " ").join("");
  assert.equal(at("space:sh"), "");
  assert.equal(at("pane:p2"), "├");
  assert.equal(at("pane:p3"), "└");
  assert.equal(at("space:wsl1/sa"), "│├");
  assert.equal(at("space:wsl1/sb"), "│└");
  assert.equal(at("pane:wsl1/p20"), "│ └");
  assert.equal(at("space:wsl1/sg"), "││ └");
});

test("畳んだ行の子は並べない", () => {
  const t = build(world());
  const rows = tree.flatten(t.groups[0].children, (n) => n.key !== "pane:p2");
  assert.deepEqual(
    rows.map((r) => r.node.key),
    ["space:sh", "pane:p2", "pane:p3"],
  );
  assert.equal(rows[1].open, false);
});

test("2 行目の右の branch は main・master と名前と同じものを除く", () => {
  assert.equal(tree.branchOf({ name: "x", branch: "feat/a" }), "feat/a");
  for (const b of ["main", "master", "", null]) assert.equal(tree.branchOf({ name: "x", branch: b }), "");
  assert.equal(tree.branchOf({ name: "Feat/A", branch: "feat/a" }), "");
});

// ---- 最後の agent --------------------------------------------------------------------------------------------------

test("agent が動いている端末で、label が今の agent と違うものだけ控える (ほかのマシンの端末も)", () => {
  const w = world();
  const writes = tree.lastToWrite(w.terminals);
  assert.deepEqual(
    writes.map(([a]) => a),
    ["t1", "wsl1/t11", "wsl1/t30"],
  );
  assert.deepEqual(JSON.parse(writes[0][1]), { key: "claude", name: "Claude Code", icon: "icons/claude.svg", tint: false });
  // 書いてあれば控えない
  w.terminals = w.terminals.map((x) => (x.address === "t1" ? { ...x, labels: { ...x.labels, [tree.LAST]: writes[0][1] } } : x));
  assert.deepEqual(
    tree.lastToWrite(w.terminals).map(([a]) => a),
    ["wsl1/t11", "wsl1/t30"],
  );
});

test("label の読めない値は最後の agent にしない", () => {
  for (const raw of ["", "x", "[]", "{}", '{"key":""}', "null", 3]) assert.equal(tree.parseLast(raw), null, String(raw));
  assert.deepEqual(tree.parseLast('{"key":"agy"}'), { key: "agy", name: "agy", icon: null, tint: false });
});

test("timer は label を hc label で打ち、返るまで (30 秒) 同じ値を打ち直さない。herdr-app check の間は timer を回さない", async () => {
  const w = world();
  const timers = [];
  const spawned = [];
  const cx = { timer: { every: (ms, f) => timers.push([ms, f]) }, spawn: (f) => spawned.push(f(cx)), notify() {} };
  globalThis.__herdr = { ...w, shared: {}, ran: [], hc: [], layout: { id: "root" }, checking: true };
  new tree.default().init({}, cx);
  assert.equal(timers.length, 0, "check の間は回さない");
  assert.equal(spawned.length, 0, "check の間は命令待ちも起こさない");
  globalThis.__herdr.checking = false;
  const view = new tree.default();
  view.init({}, cx);
  assert.equal(timers.length, 1);
  // init() が起こす nextCommand() の待ちは終わらないので、timer の spawn だけを待つ
  spawned.length = 0;
  timers[0][1](cx);
  await Promise.all(spawned);
  assert.deepEqual(
    globalThis.__herdr.hc.map((a) => a.slice(0, 2)),
    [
      ["label", "t1"],
      ["label", "wsl1/t11"],
      ["label", "wsl1/t30"],
    ],
  );
  assert.match(globalThis.__herdr.hc[0][2], /^pjp\.agent\.last=\{"key":"claude"/);
  timers[0][1](cx);
  assert.equal(globalThis.__herdr.hc.length, 3, "返るまで打ち直さない");
  // label が返ったら控えを捨てる (消えた端末の控えも残さない)
  globalThis.__herdr.terminals = globalThis.__herdr.terminals.map((x) => (x.program?.agent ? { ...x, labels: { ...x.labels, [tree.LAST]: tree.lastValue(x.program) } } : x));
  timers[0][1](cx);
  assert.equal(view.pending.size, 0);
});

// ---- 描き方 --------------------------------------------------------------------------------------------------------

const NODE = Symbol.for("pjp-convo-tree.fake-node");
const nodeOf = (el) => (el && typeof el === "object" ? el[NODE] : undefined);
function* walk(el) {
  const n = nodeOf(el) ?? (el && Array.isArray(el.kids) ? el : undefined);
  if (!n) return;
  yield n;
  for (const k of n.kids) yield* walk(k);
}
const findId = (root, id) => [...walk(root)].find((n) => n.props.id === id);
function texts(n) {
  const out = [];
  for (const k of n.kids) {
    if (typeof k === "string") out.push(k);
    else if (nodeOf(k)) out.push(...texts(nodeOf(k)));
  }
  return out;
}
const CX = { timer: { every() {} }, spawn() {}, notify() {}, stop_propagation() {} };
function draw(w, { sidebar = 480 } = {}) {
  globalThis.__herdr = { ...w, shared: {}, ran: [], hc: [], layout: { id: "root", children: [{ id: "sidebar", size: { px: sidebar } }] } };
  const view = new tree.default();
  view.init({}, CX);
  return { view, root: view.render(CX) };
}

// ---- 親の無い space を寄せる (label pjp.parent・チケット ID) -------------------------------------------------------------

// herdr-app do space.new で u24 に作った space (hc の parent の無い bash だけ)。name で space の名前、labels で端末の label
function adrift(w, name, labels = {}, { id = "sw", machine = "u24", program = PWSH } = {}) {
  w.spaces.push(space(id, name, { machine }));
  w.terminals.push(term(`${machine}/t10`, { space: id, labels, program }));
  w.panes.push(pane(`${machine}/p10`, `${machine}/${id}-tab1`, { terminal: `${machine}/t10`, program }));
  return w;
}
const findSpace = (nodes, id) => {
  for (const n of nodes) {
    if (n.kind === "space" && n.space.id === id) return n;
    const got = findSpace(n.children, id);
    if (got) return got;
  }
  return null;
};

test("label pjp.parent: hc の parent の無い端末は、その住所の生きている端末の下に入れ子にする (bash だけでも space の行は出す)", () => {
  const t = build(adrift(world(), "aws", { "pjp.parent": "t1" }));
  const lines = outline(t.groups[0].children);
  assert.equal(lines[1], "  agent p2");
  assert.ok(lines.includes("    space u24/sw"), lines.join("\n"));
  // 中は空の bash なので端末の行は出さず、space の行だけ
  assert.equal(lines[lines.indexOf("    space u24/sw") + 1].startsWith("      "), false);
  assert.deepEqual(findSpace(t.groups[0].children, "u24/sw").adopted, { by: "parent", parent: "t1" });
  assert.deepEqual(outline(t.other.children), ["space sx"]);
});

test("label pjp.parent: hc の parent が先。住所の端末が無い・終わっている・自分なら効かない", () => {
  // hc の parent (子 A の claude) があれば、pjp.parent (ハブ) より先
  const w = world();
  w.spaces.push(space("sw", "aws", { machine: "u24" }));
  w.terminals.push(term("u24/t10", { space: "sw", parent: "wsl1/t11", program: AGY, labels: { "pjp.parent": "t1" } }));
  w.panes.push(pane("u24/p10", "u24/sw-tab1", { terminal: "u24/t10", program: AGY }));
  const t = build(w);
  const lines = outline(t.groups[0].children);
  assert.ok(lines.indexOf("        space u24/sw") > lines.indexOf("      agent wsl1/p11"), lines.join("\n"));
  assert.equal(findSpace(t.groups[0].children, "u24/sw").adopted, undefined);
  for (const to of ["t404", "u24/t10"]) {
    const t2 = build(adrift(world(), "aws", { "pjp.parent": to }, { program: AGY }));
    assert.ok(outline(t2.other.children).includes("space u24/sw"), to);
  }
  const w3 = adrift(world(), "aws", { "pjp.parent": "t9" }, { program: AGY });
  w3.terminals = w3.terminals.map((x) => (x.address === "t9" ? { ...x, state: "exited" } : x));
  assert.ok(outline(build(w3).other.children).includes("space u24/sw"));
});

test("label pjp.parent: 親がペインの無い端末なら、その端末の行の下に入る", () => {
  const w = adrift(world(), "aws", { "pjp.parent": "wsl1/t12" });
  const lines = outline(build(w).groups[0].children);
  assert.ok(lines.indexOf("          space u24/sw") === lines.indexOf("        sub wsl1/t12") + 1, lines.join("\n"));
});

test("チケット ID: space の名前の頭の ID と同じ pjp.ticket の会話 (pjp.role=hub) がちょうど 1 つなら、その agent のペインの下に寄せる", () => {
  const t = build(adrift(world(), "TKT-1 aws (u24)"));
  const lines = outline(t.groups[0].children);
  // ハブのペインの子の末尾 (子 A・子 B の後ろ)
  assert.deepEqual(lines.slice(lines.indexOf("  agent p2"), lines.indexOf("  question p3")).filter((l) => l.startsWith("    space")), [
    "    space wsl1/sa",
    "    space wsl1/sb",
    "    space u24/sw",
  ]);
  assert.deepEqual(findSpace(t.groups[0].children, "u24/sw").adopted, { by: "ticket", ticket: "TKT-1", parent: "t1" });
  assert.deepEqual(outline(t.other.children), ["space sx"]);
  assert.ok(tree.allKeys(t).has("space:u24/sw"));
});

test("チケット ID: 名前に ID が無ければ、中の生きている端末の label pjp.ticket で寄せる", () => {
  const t = build(adrift(world(), "aws", { "pjp.ticket": "TKT-1" }));
  assert.equal(findSpace(t.groups[0].children, "u24/sw")?.adopted?.by, "ticket");
});

test("チケット ID: 会話が 0 個・2 個以上、生きている端末の無い space、ID の形でない名前は寄せない", () => {
  // 0 個
  assert.ok(outline(build(adrift(world(), "TKT-9 aws")).other.children).includes("space u24/sw"));
  // 2 個 (同じ ID のハブがもう 1 つ)
  const w = adrift(world(), "TKT-1 aws");
  w.spaces.push(space("s2", "TKT-1 二つ目"));
  w.terminals.push(term("t2", { space: "s2", role: "hub", ticket: "TKT-1", program: CLAUDE }));
  w.panes.push(pane("p20", "s2-tab1", { terminal: "t2", program: CLAUDE }));
  const t = build(w);
  assert.ok(outline(t.other.children).includes("space u24/sw"));
  assert.equal(findSpace(t.groups[0].children, "u24/sw"), null);
  // 生きている端末が無い
  const w2 = adrift(world(), "TKT-1 aws");
  w2.terminals = w2.terminals.map((x) => (x.address === "u24/t10" ? { ...x, state: "exited" } : x));
  assert.ok(outline(build(w2).other.children).includes("space u24/sw"));
  // ID の形でない (空白が続かない・小文字)
  for (const name of ["TKT-1aws", "tkt-1 aws", "TKT- aws"]) assert.ok(outline(build(adrift(world(), name)).other.children).includes("space u24/sw"), name);
});

test("ticketOfSpace: 名前の頭の ID (TKT-n・WRK-TKT-n) が先、無ければ中の端末の pjp.ticket が 1 種類のときだけ", () => {
  const x = (ticket) => term("t", { ticket });
  assert.equal(tree.ticketOfSpace({ name: "TKT-1431 aws (u24)" }, []), "TKT-1431");
  assert.equal(tree.ticketOfSpace({ name: "WRK-TKT-12 調べもの" }, [x("TKT-3")]), "WRK-TKT-12");
  assert.equal(tree.ticketOfSpace({ name: "TKT-7" }, []), "TKT-7");
  assert.equal(tree.ticketOfSpace({ name: "aws" }, [x("TKT-3"), x("TKT-3"), term("u")]), "TKT-3");
  assert.equal(tree.ticketOfSpace({ name: "aws" }, [x("TKT-3"), x("TKT-4")]), null);
  assert.equal(tree.ticketOfSpace({ name: "aws" }, []), null);
});

test("寄せた space の行は、名前のホバーに寄せ方を出す (rail ではホバーの末尾)", () => {
  assert.equal(tree.adoptedTip({ adopted: { by: "ticket", ticket: "TKT-1", parent: "t1" } }), "チケット ID TKT-1 で t1 の会話の下に寄せた (hc の親が無い space)");
  assert.equal(tree.adoptedTip({ adopted: { by: "parent", parent: "t1" } }), "label pjp.parent で t1 の下に寄せた (hc の親が無い端末)");
  assert.equal(tree.adoptedTip({}), "");
  const { root } = draw(adrift(world(), "TKT-1 aws (u24)"));
  const row = findId(root, "space-u24/sw");
  const tips = [...walk(row)].map((n) => n.props.tooltip).filter(Boolean);
  assert.deepEqual(tips, ["TKT-1 aws (u24)\nチケット ID TKT-1 で t1 の会話の下に寄せた (hc の親が無い space)"]);
  const { root: rail } = draw(adrift(world(), "TKT-1 aws (u24)"), { sidebar: 100 });
  assert.match(findId(rail, "space-u24/sw").props.tooltip, /チケット ID TKT-1 で t1 の会話の下に寄せた/);
  // ふつうの子の space には出さない
  assert.ok(![...walk(findId(root, "space-wsl1/sb"))].some((n) => String(n.props.tooltip ?? "").includes("寄せた")));
});

test("会話の space の行は 2 行目に pjp-spaces と同じ印と branch、押すと space.select", () => {
  const { root } = draw(world());
  const hub = findId(root, "space-sh");
  // 一番上の段 (×0.8・行間 ×0.3): 上下の空き 0.6 ずつ・名前の行 9.6+4×0.3・印の行 8.4+2.5×0.3
  assert.ok(Math.abs(hub.props.h - (0.6 * 2 + 10.8 + 9.15)) < 1e-9, String(hub.props.h));
  // 子 A の手伝いの端末が working なので 👀 (子に working がいないので 🔄 は無い)
  assert.deepEqual(texts(hub), ["T", "TKT-1 ハブの題", "t1 🌳[2]👀", "hc/hub-1"]);
  const child = findId(root, "space-wsl1/sa");
  assert.deepEqual(texts(child), ["A", "A dotfiles: 子の題", "wsl1/t11 🌱🌳[1]👀 ↑ TKT-1", "feat/a"]);
  hub.props.on_click();
  assert.deepEqual(globalThis.__herdr.ran.at(-1), ["space.select", { id: "sh" }]);
});

test("字と行の大きさ: 一番上の段は ×0.8、一段下より下は ×0.6、行間は ×0.3 (倍率は SCALE の 1 か所)", () => {
  assert.deepEqual(tree.SCALE, { top: 0.8, below: 0.6, lead: 0.3 });
  const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} != ${b}`);
  const top = tree.sizes(true);
  near(top.text.space, 9.6);
  near(top.row.space, 9.6 + 10 * 0.3);
  const below = tree.sizes(false);
  near(below.text.pane, 6.9);
  near(below.row.pane, 6.9 + 8.5 * 0.3);
  near(below.icon.pane, 7.2);
  // 描いた行にも効く: 子の space (一段下) は ×0.6 の字、ペインの行は ×0.6 の字の高さ
  const { root } = draw(world());
  const child = findId(root, "space-wsl1/sa");
  near(child.props.h, 0.6 * 2 + (7.2 + 4 * 0.3) + (6.3 + 2.5 * 0.3));
  near(findId(root, "pane-p2").props.h, below.row.pane);
});

test("選び (今の space・キーボードのあるペイン) が替わったときだけ、その行が見える所までスクロールする", () => {
  const w = world();
  w.spaces = w.spaces.map((s) => ({ ...s, active: s.id === "sh" }));
  globalThis.__herdr = { ...w, focused: { pane: "wsl1/p30" }, shared: {}, ran: [], hc: [], layout: { id: "root", children: [{ id: "sidebar", size: { px: 480 } }] } };
  const view = new tree.default();
  view.init({}, CX);
  const root = view.render(CX);
  const list = findId(root, "convo-list");
  const kids = list.kids;
  // キーボードのあるペインの行の位置へ (space の行より先)
  assert.equal(view.scroll.to.length, 1);
  assert.equal(nodeOf(kids[view.scroll.to[0]]).props.id, "pane-wsl1/p30");
  // 選びが同じなら動かさない (手でスクロールしても引き戻さない)
  view.render(CX);
  assert.equal(view.scroll.to.length, 1);
  // ペインの無い space に移ったら、その space の行へ
  globalThis.__herdr.focused = null;
  globalThis.__herdr.spaces = w.spaces.map((s) => ({ ...s, active: s.id === "wsl1/sb" }));
  const again = view.render(CX);
  assert.equal(view.scroll.to.length, 2);
  assert.equal(nodeOf(findId(again, "convo-list").kids[view.scroll.to[1]]).props.id, "space-wsl1/sb");
});

test("見出しの − % + で木の字と行を 10% ずつ (50%〜200%) 替え、% で戻し、localStorage に残す。rail では出さない", () => {
  localStorage.removeItem("zoom");
  const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} != ${b}`);
  // 読み: 壊れた値・範囲の外は 100
  assert.equal(tree.readZoom(null), 100);
  assert.equal(tree.readZoom("abc"), 100);
  assert.equal(tree.readZoom("40"), 100);
  assert.equal(tree.readZoom("210"), 100);
  assert.equal(tree.readZoom("120"), 120);
  // 倍率は top・below・lead にまとめて掛かる
  near(tree.sizes(false, 120).text.pane, 11.5 * 0.6 * 1.2);
  near(tree.sizes(false, 120).row.pane, 11.5 * 0.6 * 1.2 + 8.5 * 0.3 * 1.2);
  const { view, root } = draw(world());
  assert.deepEqual(texts(findId(root, "convo-zoom")), ["−", "100%", "+"]);
  const h0 = findId(root, "pane-p2").props.h;
  findId(root, "convo-zoom-in").props.on_click({}, CX);
  let again = view.render(CX);
  assert.equal(view.zoom, 110);
  near(findId(again, "pane-p2").props.h, h0 * 1.1);
  assert.equal(localStorage.getItem("zoom"), "110");
  // 次に開いた view も覚えている
  assert.equal(draw(world()).view.zoom, 110);
  // % で戻す・端で止まる
  findId(again, "convo-zoom-reset").props.on_click({}, CX);
  assert.equal(view.zoom, 100);
  for (let i = 0; i < 20; i++) view.setZoom(view.zoom - 10, CX);
  assert.equal(view.zoom, 50);
  again = view.render(CX);
  assert.equal(findId(again, "convo-zoom-out").props.on_click, undefined, "50% では − を押せない");
  // rail では出さない
  assert.equal(findId(draw(world(), { sidebar: 100 }).root, "convo-zoom"), undefined);
  localStorage.removeItem("zoom");
});

test("根 (会話の space) の行だけ背景を accent で薄く塗る。子の space とその他の節の space は塗らない", () => {
  const w = world();
  w.spaces = w.spaces.map((s) => ({ ...s, active: false }));
  globalThis.__herdr = { ...w, shared: {}, ran: [], hc: [], layout: { id: "root", children: [{ id: "sidebar", size: { px: 480 } }] } };
  const view = new tree.default();
  view.init({}, CX);
  view.opened = { [tree.OTHER]: true };
  const root = view.render(CX);
  // fake の theme は名前に # を付けて返す (#rrggbb でないので raised になる)
  assert.equal(findId(root, "space-sh").props.bg, "#raised");
  assert.equal(findId(root, "space-wsl1/sa").props.bg, undefined);
  assert.equal(findId(root, "space-sx").props.bg, undefined);
});

test("選んでいる space の行と、キーボードのあるペイン (focused()) の行だけを赤 (blocked) の枠で囲む", () => {
  const w = world();
  w.spaces = w.spaces.map((s) => ({ ...s, active: s.id === "sh" }));
  globalThis.__herdr = {
    ...w,
    focused: { space: "sh", tab: "sh-tab1", pane: "p2", terminal: "t1" },
    shared: {},
    ran: [],
    hc: [],
    layout: { id: "root", children: [{ id: "sidebar", size: { px: 480 } }] },
  };
  const view = new tree.default();
  view.init({}, CX);
  const root = view.render(CX);
  const hub = findId(root, "space-sh");
  assert.equal(hub.props.border, 1.5);
  assert.equal(hub.props.border_color, "#blocked");
  assert.equal(findId(root, "pane-p2").props.border_color, "#blocked");
  assert.equal(findId(root, "pane-p3").props.border_color, undefined);
  assert.equal(findId(root, "space-wsl1/sa").props.border_color, undefined);
});

test("agent のペインは名前と状態の印、agent を抜けた端末は最後の agent を半透明で「今は …」、押すと pane.focus", () => {
  const { root } = draw(world());
  const agent = findId(root, "pane-p2");
  assert.deepEqual(texts(agent), ["Claude Code"]);
  assert.ok([...walk(agent)].some((n) => n.kind === "svg" && n.arg === "mods/workspace-chrome/spinner.svg"), "working は回る印");
  const last = findId(root, "pane-wsl1/p20");
  assert.deepEqual(texts(last), ["Antigravity", "今は pwsh"]);
  assert.ok([...walk(last)].some((n) => n.props.opacity === 0.45), "アイコンを半透明に");
  assert.ok([...walk(last)].some((n) => n.kind === "svg" && n.arg === "icons/agy.svg"));
  const blocked = findId(root, "pane-wsl1/p30");
  assert.ok(texts(blocked).includes("Needs you"));
  last.props.on_click();
  assert.deepEqual(globalThis.__herdr.ran.at(-1), ["pane.focus", { pane: "wsl1/p20" }]);
  assert.equal(findId(root, "pane-p1"), undefined, "panel (まとめ) の行は出さない");
  assert.deepEqual(texts(findId(root, "pane-p3")), ["問い"]);
});

test("その他の節は既定で畳み、見出しを押すと開き、畳みは localStorage に残る", () => {
  const { view, root } = draw(world());
  const other = findId(root, tree.OTHER);
  assert.deepEqual(texts(other), ["その他", "1"]);
  assert.equal(findId(root, "space-sx"), undefined);
  other.props.on_click({}, CX);
  const again = view.render(CX);
  assert.ok(findId(again, "space-sx"));
  assert.equal(JSON.parse(localStorage.getItem("opened"))[tree.OTHER], true);
  // 次に開いた view も覚えている
  assert.ok(findId(draw(world()).root, "space-sx"));
});

test("行の頭の ▾ で畳む (行を押した扱いにしない)", () => {
  const { view, root } = draw(world());
  const fold = findId(root, "fold-pane:p2");
  let stopped = false;
  fold.props.on_click({}, { ...CX, stop_propagation: () => (stopped = true) });
  assert.ok(stopped);
  const again = view.render(CX);
  assert.equal(findId(again, "space-wsl1/sa"), undefined);
  assert.ok(findId(again, "pane-p2"));
});

test("rail (sidebar が 160px 未満) では、space の色の印と agent の状態の印だけを並べ、名前はホバー", () => {
  localStorage.removeItem("opened");
  const { root } = draw(world(), { sidebar: 44 });
  const hub = findId(root, "space-sh");
  assert.match(hub.props.tooltip, /^TKT-1 ハブの題\nt1 🌳\[2\]👀/);
  assert.ok(findId(root, "pane-p2"));
  assert.equal(findId(root, "pane-p1"), undefined, "agent でないペインは出さない");
  assert.equal(findId(root, tree.OTHER), undefined, "群の見出しは出さない");
  assert.ok(findId(root, "space-sx"), "見出しで開けないので、その他の節も畳まずに並べる");
});

test("会話が無ければ、そう書き、space はその他に入る", () => {
  localStorage.removeItem("opened");
  const w = world();
  w.terminals = w.terminals.filter((x) => x.address !== "t1");
  const { root } = draw(w);
  assert.ok(texts(nodeOf(root)).includes("会話 (~/h の worktree や label pjp.role=hub の端末) がまだ無い"));
  assert.ok(findId(root, tree.OTHER));
});

test("ConvoTree は初回描画で既定 ~/.herdr/worktrees を同期的に効かせ、settings.json の worktrees.directory を非同期に読む (checking 中は読まない)", async () => {
  localStorage.removeItem("opened");
  const w = {
    spaces: [
      space("sdef", "hc-default", { folder: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-default" }),
      space("scust", "hc-custom", { folder: "D:\\my-wt\\h\\hc-custom" }),
    ],
    terminals: [
      term("tdef", { space: "sdef", program: PWSH }),
      term("tcust", { space: "scust", program: PWSH }),
    ],
    panes: [
      pane("pdef", "sdef-tab1", { terminal: "tdef", program: PWSH }),
      pane("pcust", "scust-tab1", { terminal: "tcust", program: PWSH }),
    ],
  };
  const files = { "C:\\Users\\polle\\.config\\herdr-app/settings.json": JSON.stringify({ worktrees: { directory: "D:\\my-wt" } }) };
  // checking() の間は readTextFile を呼ばず、既定だけ効く
  const readDuringCheck = [];
  globalThis.__herdr = {
    ...w,
    shared: {},
    ran: [],
    hc: [],
    read: readDuringCheck,
    appHome: "C:\\Users\\polle\\.config\\herdr-app",
    home: "C:\\Users\\polle",
    files,
    layout: { id: "root", children: [{ id: "sidebar", size: { px: 480 } }] },
    checking: true,
  };
  const checkView = new tree.default();
  checkView.init({}, CX);
  assert.equal(readDuringCheck.length, 0, "checking() 中は settings.json を読まない");
  const checkRoot = checkView.render(CX);
  assert.ok(findId(checkRoot, "space-sdef"), "初回描画から既定 worktree は根に出る");
  assert.equal(findId(checkRoot, "space-scust"), undefined, "settings.json 未読時はカスタム先はまだその他 (畳み)");

  // 通常起動: init() の非同期読み込み後に notify() され、カスタム先も根に出る
  const readNormal = [];
  const spawned = [];
  let notified = 0;
  const cx = {
    timer: { every() {} },
    spawn: (f) => spawned.push(f(cx)),
    notify: () => {
      notified += 1;
    },
    stop_propagation() {},
  };
  globalThis.__herdr = { ...globalThis.__herdr, checking: false, read: readNormal };
  const view = new tree.default();
  view.init({}, cx);
  // 初回描画 (非同期完了前) でも既定 worktree は根に出る
  const first = view.render(cx);
  assert.ok(findId(first, "space-sdef"));
  assert.equal(findId(first, "space-scust"), undefined);
  // spawned[0] が loadWorktreeDir の非同期読み込み (後ろの nextCommand() 待ちは終わらない)
  await spawned[0];
  assert.deepEqual(readNormal, ["C:\\Users\\polle\\.config\\herdr-app/settings.json"]);
  assert.equal(notified, 1);
  const after = view.render(cx);
  assert.ok(findId(after, "space-sdef"));
  assert.ok(findId(after, "space-scust"));
  // 根の行の背景が付く
  assert.equal(findId(after, "space-scust").props.bg, "#raised");
});

test("pjp.role=mq-worker のみ (と space.new 既定の空 shell) の space は ConvTree の「その他」とチケット寄せから除外する (別コマンド同居時は残す)", () => {
  const w = world();
  const NVIM = { key: "nvim", name: "Neovim", icon: "icons/nvim.svg", tint: false, shell: false, agent: false };
  // 純粋な mq-worker のみ
  w.spaces.push(space("smq1", "TKT-1 mq-release-1", { machine: "wsl1" }));
  w.terminals.push(term("wsl1/tmq1", { space: "smq1", role: "mq-worker", program: CLAUDE, status: "working" }));
  w.panes.push(pane("wsl1/pmq1", "wsl1/smq1-tab1", { terminal: "wsl1/tmq1", program: CLAUDE, status: "working" }));
  // mq-worker + space.new 既定の空 shell (pwsh)
  w.spaces.push(space("smq2", "mq-release-2", { machine: "wsl1" }));
  w.terminals.push(
    term("wsl1/tmq2s", { space: "smq2", program: PWSH }),
    term("wsl1/tmq2", { space: "smq2", role: "mq-worker", program: CLAUDE, status: "working" }),
  );
  w.panes.push(
    pane("wsl1/pmq2s", "wsl1/smq2-tab1", { terminal: "wsl1/tmq2s", program: PWSH }),
    pane("wsl1/pmq2", "wsl1/smq2-tab1", { terminal: "wsl1/tmq2", program: CLAUDE, status: "working" }),
  );
  // mq-worker + ユーザーが開いた非 shell コマンド (nvim): MQ 専用ではないので「その他」に残す
  w.spaces.push(space("smq3", "mq-mixed", { machine: "wsl1" }));
  w.terminals.push(
    term("wsl1/tmq3", { space: "smq3", role: "mq-worker", program: CLAUDE, status: "working" }),
    term("wsl1/tmq3u", { space: "smq3", program: NVIM }),
  );
  w.panes.push(
    pane("wsl1/pmq3", "wsl1/smq3-tab1", { terminal: "wsl1/tmq3", program: CLAUDE, status: "working" }),
    pane("wsl1/pmq3u", "wsl1/smq3-tab1", { terminal: "wsl1/tmq3u", program: NVIM }),
  );
  const t = build(w);
  const allSpaces = [...outline(t.groups[0].children), ...outline(t.other.children)];
  assert.ok(!allSpaces.some((l) => l.includes("wsl1/smq1")), "チケット ID 付きの mq-worker 専用 space も寄せず除外する");
  assert.ok(!allSpaces.some((l) => l.includes("wsl1/smq2")), "mq-worker + 空 shell の space は除外する");
  assert.deepEqual(
    t.other.children.map((n) => n.space.id),
    ["sx", "wsl1/smq3"],
    "非 shell コマンドが同居する space はその他に残す",
  );
});

// ---- pjp-sidebar-tabs のキーの命令 --------------------------------------------------------------------------------

test("pjp-sidebar-tabs: prev・next は出ている子の 1 つ左・右 (4 タブでも端で回らない。隠れた子は飛ばす)", () => {
  const node = { id: "sidebar-lists", active: "spaces", children: [{ id: "convo" }, { id: "mq" }, { id: "spaces" }, { id: "agents" }] };
  assert.equal(tabs.stepTo(node, "prev"), "mq");
  assert.equal(tabs.stepTo(node, "next"), "agents");
  assert.equal(tabs.stepTo({ ...node, active: "convo" }, "prev"), null);
  assert.equal(tabs.stepTo({ ...node, active: "convo" }, "next"), "mq");
  assert.equal(tabs.stepTo({ ...node, active: "agents" }, "next"), null);
  assert.equal(tabs.stepTo({ ...node, children: [{ id: "convo" }, { id: "mq", hidden: true }, { id: "spaces" }, { id: "agents" }], active: "convo" }, "next"), "spaces");
  assert.equal(tabs.stepTo(node, "other"), null);
  // active が無ければ最初の子 (herdr-app の active_child と同じ) から
  assert.equal(tabs.stepTo({ ...node, active: undefined }, "next"), "mq");
});

test("pjp-sidebar-tabs: 命令を受けると layout.select を打つ", async () => {
  const layout = { id: "root", children: [{ id: "sidebar", size: { px: 268 }, children: [{ id: "sidebar-lists", active: "convo", children: [{ id: "convo" }, { id: "mq" }, { id: "spaces" }, { id: "agents" }] }] }] };
  globalThis.__herdr = { spaces: [], shared: {}, ran: [], hc: [], layout, props: { stack: "sidebar-lists" }, commands: [Promise.resolve("next")] };
  let loop;
  new tabs.default().init({}, { spawn: (f) => (loop = f({ notify() {} })) });
  await new Promise((r) => setImmediate(r));
  assert.deepEqual(globalThis.__herdr.ran, [["layout.select", { stack: "sidebar-lists", child: "mq" }]]);
  assert.ok(loop);
});

test("pjp-sidebar-tabs: ConvTree と MQ のタブは名前とアイコン、rail は 3 タブ 13px / 4 タブ 10px で収まり MQ 赤バッジが出る", () => {
  const layout = (px, children) => ({
    id: "root",
    children: [{ id: "sidebar", size: { px }, children: [{ id: "sidebar-lists", active: "convo", children }] }],
  });
  const three = [{ id: "convo" }, { id: "spaces" }, { id: "agents" }];
  const four = [{ id: "convo" }, { id: "mq" }, { id: "spaces" }, { id: "agents" }];
  globalThis.__herdr = {
    spaces: [],
    terminals: [
      term("t-w1", { role: "mq-worker", program: CLAUDE, status: "blocked" }),
      term("t-h1", { role: "hub", labels: { "pjp.mq": JSON.stringify({ state: "action", count: 1, text: "conflict" }) } }),
    ],
    shared: { "pjp.mq.attention": 2 },
    ran: [],
    hc: [],
    agents: [],
    layout: layout(268, four),
    props: { stack: "sidebar-lists" },
  };
  const view = new tabs.default();
  const wide = view.render();
  assert.ok(texts(findId(wide, "tab-convo")).includes("ConvTree"));
  assert.ok([...walk(wide)].some((n) => n.kind === "svg" && n.arg === "mods/pjp-sidebar-tabs/tree.svg"));
  assert.ok([...walk(wide)].some((n) => n.kind === "svg" && n.arg === "mods/pjp-sidebar-tabs/mq.svg"));
  // mqBadgeCount: blocked worker 1 + max(action terminal 1, shared 2) = 3
  assert.equal(tabs.mqBadgeCount(globalThis.__herdr.terminals, 2), 3);
  assert.equal(tabs.mqBadgeCount(globalThis.__herdr.terminals, undefined), 2, "MQ タブ未展開でも terminals() から拾う");
  assert.equal(findId(wide, "tab-mq").props.tooltip, "MQ · 要対応 3");
  assert.ok(texts(findId(wide, "tab-mq")).includes("3"));

  // rail 幅: 3 タブは 13px (41px)、4 タブは 10px (43px <= 44px)
  assert.deepEqual(tabs.railSpec(2), { cell: 20, icon: 14, gap: 2 });
  assert.deepEqual(tabs.railSpec(3), { cell: 13, icon: 10, gap: 1 });
  assert.deepEqual(tabs.railSpec(4), { cell: 10, icon: 8, gap: 1 });
  globalThis.__herdr.layout = layout(44, three);
  assert.equal(findId(view.render(), "tab-convo").props.size, 13);
  globalThis.__herdr.layout = layout(44, four);
  assert.equal(findId(view.render(), "tab-convo").props.size, 10);
  assert.equal(findId(view.render(), "tab-mq").props.size, 10);
});

// ---- pjp-sidebar-tabs の上下移動ディスパッチ -----------------------------------------------------------------------

test("pjp-sidebar-tabs: routeNav は ConvTree 表示中のみ pjp-convo-tree へ委譲し、MQ 含む他タブ・stack 不在時は既存の space/agent 移動へ回す", () => {
  const mk = (active, children = [{ id: "convo" }, { id: "mq" }, { id: "spaces" }, { id: "agents" }]) => ({ id: "sidebar-lists", active, children });
  // ConvTree 表示中 (明示 active / active 省略で先頭が convo)
  for (const node of [mk("convo"), mk(undefined)]) {
    assert.equal(tabs.routeNav(node, "root-prev"), "pjp-convo-tree.root-prev");
    assert.equal(tabs.routeNav(node, "root-next"), "pjp-convo-tree.root-next");
    assert.equal(tabs.routeNav(node, "item-prev"), "pjp-convo-tree.item-prev");
    assert.equal(tabs.routeNav(node, "item-next"), "pjp-convo-tree.item-next");
  }
  // 別タブ (mq・spaces・agents) 表示中・convo 非表示・convo 不在・stack 不在
  for (const node of [
    mk("mq"),
    mk("spaces"),
    mk("agents"),
    mk("convo", [{ id: "convo", hidden: true }, { id: "mq" }, { id: "spaces" }, { id: "agents" }]),
    mk("spaces", [{ id: "spaces" }, { id: "agents" }]),
    null,
  ]) {
    assert.equal(tabs.routeNav(node, "root-prev"), "space.prev");
    assert.equal(tabs.routeNav(node, "root-next"), "space.next");
    assert.equal(tabs.routeNav(node, "item-prev"), "agent.prev");
    assert.equal(tabs.routeNav(node, "item-next"), "agent.next");
  }
  assert.equal(tabs.routeNav(mk("convo"), "other"), null);
});

test("pjp-sidebar-tabs: 上下移動の命令を受けると表示中タブに応じて委譲・フォールバックを run する", async () => {
  const mkLayout = (active) => ({
    id: "root",
    children: [{ id: "sidebar", size: { px: 268 }, children: [{ id: "sidebar-lists", active, children: [{ id: "convo" }, { id: "spaces" }, { id: "agents" }] }] }],
  });
  globalThis.__herdr = {
    spaces: [],
    shared: {},
    ran: [],
    hc: [],
    layout: mkLayout("convo"),
    props: { stack: "sidebar-lists" },
    commands: [Promise.resolve("root-next"), Promise.resolve("item-prev")],
  };
  new tabs.default().init({}, { spawn: (f) => f({ notify() {} }) });
  await new Promise((r) => setImmediate(r));
  assert.deepEqual(globalThis.__herdr.ran, [["pjp-convo-tree.root-next", undefined], ["pjp-convo-tree.item-prev", undefined]]);

  globalThis.__herdr = {
    spaces: [],
    shared: {},
    ran: [],
    hc: [],
    layout: mkLayout("spaces"),
    props: { stack: "sidebar-lists" },
    commands: [Promise.resolve("root-prev"), Promise.resolve("item-next")],
  };
  new tabs.default().init({}, { spawn: (f) => f({ notify() {} }) });
  await new Promise((r) => setImmediate(r));
  assert.deepEqual(globalThis.__herdr.ran, [["space.prev", undefined], ["agent.next", undefined]]);
});

// ---- pjp-convo-tree のキーボード上下移動 (root / item) -------------------------------------------------------------

function multiRootWorld() {
  const w = world();
  w.spaces.push(space("sh2", "TKT-2 二つ目のハブ"), space("sr", "遠いハブ", { machine: "vps" }));
  w.terminals.push(
    term("t2", { space: "sh2", role: "hub", ticket: "TKT-2", program: CLAUDE, status: "idle" }),
    term("vps/t1", { space: "sr", role: "hub", ticket: "TKT-3", program: CLAUDE, status: "done" }),
  );
  w.panes.push(
    pane("p2b", "sh2-tab1", { terminal: "t2", program: CLAUDE, status: "idle" }),
    pane("vps/p1", "vps/sr-tab1", { terminal: "vps/t1", program: CLAUDE, status: "done" }),
  );
  return w;
}

test("pjp-convo-tree: stepRoot は開いている群の最上位 space を上下端ループで移り、「その他」は開いているとき・rail 時のみ含める", () => {
  const t = build(multiRootWorld());
  const defaultOpen = (k) => k !== tree.OTHER;
  const allOpen = () => true;
  assert.deepEqual(
    tree.visibleRoots(t, defaultOpen, false).map((n) => n.space.id),
    ["sh", "sh2", "vps/sr"],
  );
  assert.deepEqual(
    tree.visibleRoots(t, allOpen, false).map((n) => n.space.id),
    ["sh", "sh2", "vps/sr", "sx"],
  );
  // rail 時は「その他」が畳み状態でも含める
  assert.deepEqual(
    tree.visibleRoots(t, defaultOpen, true).map((n) => n.space.id),
    ["sh", "sh2", "vps/sr", "sx"],
  );
  // 通常移動と上下端ループ
  assert.equal(tree.stepRoot(t, { isOpenKey: defaultOpen, activeSpaceId: "sh" }, 1), "sh2");
  assert.equal(tree.stepRoot(t, { isOpenKey: defaultOpen, activeSpaceId: "sh2" }, 1), "vps/sr");
  assert.equal(tree.stepRoot(t, { isOpenKey: defaultOpen, activeSpaceId: "vps/sr" }, 1), "sh");
  assert.equal(tree.stepRoot(t, { isOpenKey: defaultOpen, activeSpaceId: "sh" }, -1), "vps/sr");
  // 「その他」が開いているときは sx も循環対象
  assert.equal(tree.stepRoot(t, { isOpenKey: allOpen, activeSpaceId: "vps/sr" }, 1), "sx");
  assert.equal(tree.stepRoot(t, { isOpenKey: allOpen, activeSpaceId: "sx" }, 1), "sh");
  assert.equal(tree.stepRoot(t, { isOpenKey: allOpen, activeSpaceId: "sh" }, -1), "sx");
});

test("pjp-convo-tree: stepRoot は子孫 space からは上=親 root・下=次の root へ移り、対象外 space からは先頭/末尾へ移る", () => {
  const t = build(multiRootWorld());
  const defaultOpen = (k) => k !== tree.OTHER;
  // 子・孫 space (sh 配下)
  for (const childId of ["wsl1/sa", "wsl1/sb", "wsl1/sg"]) {
    assert.equal(tree.stepRoot(t, { isOpenKey: defaultOpen, activeSpaceId: childId }, -1), "sh", `${childId} prev`);
    assert.equal(tree.stepRoot(t, { isOpenKey: defaultOpen, activeSpaceId: childId }, 1), "sh2", `${childId} next`);
  }
  // 畳まれた「その他」の space sx・null からは next=先頭、prev=末尾
  for (const activeSpaceId of ["sx", null]) {
    assert.equal(tree.stepRoot(t, { isOpenKey: defaultOpen, activeSpaceId }, 1), "sh");
    assert.equal(tree.stepRoot(t, { isOpenKey: defaultOpen, activeSpaceId }, -1), "vps/sr");
  }
  // root が 1 つだけ: すでにその root なら null、子 space や対象外からはその root へ移る
  const one = build(world());
  assert.equal(tree.stepRoot(one, { isOpenKey: defaultOpen, activeSpaceId: "sh" }, 1), null);
  assert.equal(tree.stepRoot(one, { isOpenKey: defaultOpen, activeSpaceId: "sh" }, -1), null);
  assert.equal(tree.stepRoot(one, { isOpenKey: defaultOpen, activeSpaceId: "wsl1/sa" }, -1), "sh");
  assert.equal(tree.stepRoot(one, { isOpenKey: defaultOpen, activeSpaceId: "wsl1/sa" }, 1), "sh");
  assert.equal(tree.stepRoot(one, { isOpenKey: defaultOpen, activeSpaceId: "sx" }, 1), "sh");
  // 表示中の root が 0 個なら null
  assert.equal(tree.stepRoot(one, { isOpenKey: () => false, activeSpaceId: "sh" }, 1), null);
});

test("pjp-convo-tree: itemTargets・stepItem は展開中ペインと畳み/空 space を順に巡り、sub 行をスキップする", () => {
  const t = build(world());
  const defaultOpen = (k) => k !== tree.OTHER;
  // 全展開 (「その他」畳み): space 行は配下にペインがあるのでスキップ、sub (wsl1/t12) もスキップ
  // question p3 は子 space の後ろに並ぶが所属 spaceId は sh のまま
  assert.deepEqual(tree.itemTargets(t, defaultOpen, false), [
    { kind: "pane", paneId: "p2", spaceId: "sh" },
    { kind: "pane", paneId: "wsl1/p11", spaceId: "wsl1/sa" },
    { kind: "pane", paneId: "wsl1/p30", spaceId: "wsl1/sg" },
    { kind: "pane", paneId: "wsl1/p20", spaceId: "wsl1/sb" },
    { kind: "pane", paneId: "p3", spaceId: "sh" },
  ]);
  // ループ確認
  assert.deepEqual(tree.stepItem(t, { isOpenKey: defaultOpen, activeSpaceId: "sh", focusedPaneId: "p2" }, 1), {
    kind: "pane",
    paneId: "wsl1/p11",
    spaceId: "wsl1/sa",
  });
  assert.deepEqual(tree.stepItem(t, { isOpenKey: defaultOpen, activeSpaceId: "sh", focusedPaneId: "p2" }, -1), {
    kind: "pane",
    paneId: "p3",
    spaceId: "sh",
  });
  assert.deepEqual(tree.stepItem(t, { isOpenKey: defaultOpen, activeSpaceId: "sh", focusedPaneId: "p3" }, 1), {
    kind: "pane",
    paneId: "p2",
    spaceId: "sh",
  });
  // space:wsl1/sa を畳むと、sa が space 候補になり、配下 (wsl1/p11・wsl1/p30) は消える
  const foldSa = (k) => k !== tree.OTHER && k !== "space:wsl1/sa";
  assert.deepEqual(tree.itemTargets(t, foldSa, false), [
    { kind: "pane", paneId: "p2", spaceId: "sh" },
    { kind: "space", spaceId: "wsl1/sa" },
    { kind: "pane", paneId: "wsl1/p20", spaceId: "wsl1/sb" },
    { kind: "pane", paneId: "p3", spaceId: "sh" },
  ]);
  // 畳んだ sa の中のペインにフォーカスがあっても activeSpaceId=wsl1/sa で現在位置を掴み次/前へ移れる
  assert.deepEqual(tree.stepItem(t, { isOpenKey: foldSa, activeSpaceId: "wsl1/sa", focusedPaneId: "wsl1/p11" }, 1), {
    kind: "pane",
    paneId: "wsl1/p20",
    spaceId: "wsl1/sb",
  });
  assert.deepEqual(tree.stepItem(t, { isOpenKey: foldSa, activeSpaceId: "wsl1/sa", focusedPaneId: "wsl1/p11" }, -1), {
    kind: "pane",
    paneId: "p2",
    spaceId: "sh",
  });
});

test("pjp-convo-tree: stepItem の特殊場面 (隠れ panel フォーカス・空/sub のみ space・rail モード・要素 1 件・対象外)", () => {
  const w = world();
  // sx にペインの無い端末 (sub) だけを足し、「その他」を開いた状態でも sx が space 候補になり sub はスキップされる
  w.terminals.push(term("t40", { space: "sx", program: AGY, status: "idle" }));
  const t = build(w);
  const allOpen = () => true;
  const defaultOpen = (k) => k !== tree.OTHER;
  assert.deepEqual(tree.itemTargets(t, allOpen, false).at(-1), { kind: "space", spaceId: "sx" });
  // 隠している panel (まとめ) ペイン p1 にフォーカスがあるときは、sh の最初のペイン p2 を現在位置とみなす
  assert.deepEqual(tree.stepItem(t, { isOpenKey: defaultOpen, activeSpaceId: "sh", focusedPaneId: "p1" }, 1), {
    kind: "pane",
    paneId: "wsl1/p11",
    spaceId: "wsl1/sa",
  });
  assert.deepEqual(tree.stepItem(t, { isOpenKey: defaultOpen, activeSpaceId: "sh", focusedPaneId: "p1" }, -1), {
    kind: "pane",
    paneId: "p3",
    spaceId: "sh",
  });
  // rail モード: agent ペインのみが pane 候補。agent ペインが無い wsl1/sb (last のみ) と sx (その他) は space 候補、question p3 は除外
  assert.deepEqual(tree.itemTargets(t, defaultOpen, true), [
    { kind: "pane", paneId: "p2", spaceId: "sh" },
    { kind: "pane", paneId: "wsl1/p11", spaceId: "wsl1/sa" },
    { kind: "pane", paneId: "wsl1/p30", spaceId: "wsl1/sg" },
    { kind: "space", spaceId: "wsl1/sb" },
    { kind: "space", spaceId: "sx" },
  ]);
  // 畳まれた「その他」の sx にいて候補外 → next は先頭、prev は末尾
  assert.deepEqual(tree.stepItem(t, { isOpenKey: defaultOpen, activeSpaceId: "sx", focusedPaneId: null }, 1), {
    kind: "pane",
    paneId: "p2",
    spaceId: "sh",
  });
  assert.deepEqual(tree.stepItem(t, { isOpenKey: defaultOpen, activeSpaceId: "sx", focusedPaneId: null }, -1), {
    kind: "pane",
    paneId: "p3",
    spaceId: "sh",
  });
  // 候補が 1 件だけ (空の space が 1 つ): すでにそこなら null、他からならその 1 件へ
  const single = build({ spaces: [space("sx", "~")], terminals: [], panes: [] });
  assert.equal(tree.stepItem(single, { isOpenKey: allOpen, activeSpaceId: "sx", focusedPaneId: null }, 1), null);
  assert.deepEqual(tree.stepItem(single, { isOpenKey: allOpen, activeSpaceId: "other", focusedPaneId: null }, 1), {
    kind: "space",
    spaceId: "sx",
  });
  // 候補が 1 件だけ (ペイン 1 つ): 隠れ panel からならそのペインへ、すでにフォーカス中なら null
  const singlePane = build({
    spaces: [space("sh", "H")],
    terminals: [term("t1", { space: "sh", role: "hub", program: CLAUDE })],
    panes: [pane("p1", "sh-tab1", { mod: "pjp-hub-panel" }), pane("p2", "sh-tab1", { terminal: "t1", program: CLAUDE })],
  });
  assert.equal(tree.stepItem(singlePane, { isOpenKey: defaultOpen, activeSpaceId: "sh", focusedPaneId: "p2" }, 1), null);
  assert.deepEqual(tree.stepItem(singlePane, { isOpenKey: defaultOpen, activeSpaceId: "sh", focusedPaneId: "p1" }, 1), {
    kind: "pane",
    paneId: "p2",
    spaceId: "sh",
  });
});

test("pjp-convo-tree: nextCommand で root-next / item-next / item-prev を受けて space.select・pane.focus を打つ", async () => {
  localStorage.removeItem("opened");
  const w = multiRootWorld();
  w.spaces = w.spaces.map((s) => ({ ...s, active: s.id === "sh" }));
  globalThis.__herdr = {
    ...w,
    focused: { pane: "p2" },
    shared: {},
    ran: [],
    hc: [],
    layout: { id: "root", children: [{ id: "sidebar", size: { px: 480 } }] },
    checking: false,
    commands: [Promise.resolve("root-next"), Promise.resolve("item-next"), Promise.resolve("unknown")],
  };
  const view = new tree.default();
  view.init({}, { timer: { every() {} }, spawn: (f) => f({ notify() {} }), notify() {} });
  await new Promise((r) => setImmediate(r));
  assert.deepEqual(globalThis.__herdr.ran, [
    ["space.select", { id: "sh2" }],
    ["pane.focus", { pane: "wsl1/p11" }],
  ]);
  // 畳んだ space を item-next で踏むときは space.select を打つ
  view.opened = { "space:wsl1/sa": false };
  globalThis.__herdr.ran = [];
  view.handleCommand("item-next");
  assert.deepEqual(globalThis.__herdr.ran, [["space.select", { id: "wsl1/sa" }]]);
});

test("pjp-convo-tree: handleCommand も render() と同じ worktreeDir・home の opts を convoTree へ渡す", async () => {
  localStorage.removeItem("opened");
  const w = {
    spaces: [
      space("sdef", "hc-default", { folder: "C:\\Users\\polle\\.herdr\\worktrees\\h\\hc-default", active: true }),
      space("scust", "hc-custom", { folder: "D:\\my-wt\\h\\hc-custom" }),
    ],
    terminals: [
      term("tdef", { space: "sdef", program: PWSH }),
      term("tcust", { space: "scust", program: PWSH }),
    ],
    panes: [
      pane("pdef", "sdef-tab1", { terminal: "tdef", program: PWSH }),
      pane("pcust", "scust-tab1", { terminal: "tcust", program: PWSH }),
    ],
  };
  const files = { "C:\\Users\\polle\\.config\\herdr-app/settings.json": JSON.stringify({ worktrees: { directory: "D:\\my-wt" } }) };
  const spawned = [];
  const cx = { timer: { every() {} }, spawn: (f) => spawned.push(f(cx)), notify() {} };
  globalThis.__herdr = {
    ...w,
    focused: null,
    shared: {},
    ran: [],
    hc: [],
    read: [],
    appHome: "C:\\Users\\polle\\.config\\herdr-app",
    home: "C:\\Users\\polle",
    files,
    layout: { id: "root", children: [{ id: "sidebar", size: { px: 480 } }] },
    checking: false,
  };
  const view = new tree.default();
  view.init({}, cx);
  // settings.json 読み込み完了前: scust は畳まれた「その他」側なので root が 1 件だけで root-next は何もしない
  view.handleCommand("root-next");
  assert.deepEqual(globalThis.__herdr.ran, []);
  // settings.json 読み込み完了後: worktreeDir が効いて scust も根になり、root-next・item-next で移れる
  await spawned[0];
  view.handleCommand("root-next");
  view.handleCommand("item-next");
  assert.deepEqual(globalThis.__herdr.ran, [
    ["space.select", { id: "scust" }],
    ["space.select", { id: "scust" }],
  ]);
});

test("pjp.mq ラベルを持つハブ端末の 2 行目の印とホバーに 🚦/🚀/⚠️ が出る (不正 JSON は無視)", () => {
  const w = world();
  w.terminals[0].labels["pjp.mq"] = JSON.stringify({ state: "action", count: 2, text: "dotfiles#12 conflict" });
  const shown = texts(nodeOf(draw(w).root)).join("\n");
  assert.ok(shown.includes("⚠️"), shown);
  // 不正 JSON でも壊れずに描画できる
  w.terminals[0].labels["pjp.mq"] = "{broken";
  const safe = texts(nodeOf(draw(w).root)).join("\n");
  assert.ok(!safe.includes("⚠️"), safe);
});
