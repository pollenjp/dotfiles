// pjp-sidebar-tabs: 左のサイドパネルの上端に、ConvTree・MQ・Spaces・Agents を切り替えるアイコンのタブを描く、layout の stack の header の mod。
// 選んでいるタブはアイコン + 名前 (薄い地の角丸)、ほかはアイコンだけ (hover で名前)。Agents のタブには、確認の画面で止まっている (status が
// blocked の) agent の数を、MQ のタブには要対応件数 (blocked/error/pjp.asking/滞留な mq-worker + pjp.mq state=action または MQ 異常 repo 数)
// を赤い丸の数の印で出す (0 なら出さない)。
//
// あわせて、全サイドバー共通の「要判断」トレイ (layout の `sidebar-attention` ブロック・mod `pjp-attention-tray`) の表示・非表示と
// 高さを制御する: herdr-app は `hidden: true` の mod を初回表示までマウントしないため、サイドバー表示中に常時マウントされているこの mod が
// 全会話横断の要判断件数 (MQ / 会話の 2 ブロック別件数)・ユーザー手動高さ (`shared("pjp.attention.height")`)・`pjp mq status --json` の
// 軽量ポーリング結果を見て `layout.hide` / `layout.show` / `layout.resize` を差分時のみ発行する。
//
// layout (dotfiles の runner の herdr-app-pjp-spaces が、同梱の main の column sidebar-lists をこの形にして layout pjp-main に書く):
//
//   { "id": "sidebar-lists", "type": "stack", "active": "convo",
//     "header": { "content": { "mod": "pjp-sidebar-tabs", "props": { "stack": "sidebar-lists" } }, "height": 36 },
//     "children": [ { "id": "convo", …, "content": { "mod": "pjp-convo-tree" } },
//                   { "id": "mq", …, "content": { "mod": "pjp-mq-sidebar" } },
//                   { "id": "spaces", …, "content": { "mod": "pjp-spaces" } },
//                   { "id": "agents", …, "content": { "mod": "sheet-side", "props": { "part": "agents" } } } ] }
//
//   agents は同梱の main のまま (herdr-app 0.1.19 からは mod sheet-side の agents の部分。0.1.18 までは { "mod": "agents" })
//
//   convo (ConvTree。mod pjp-convo-tree) は、herdr-app の home に pjp-convo-tree が置けているときだけ runner が一番左に足し、active にする
//   (無ければ spaces が active)。mq (MQ。mod pjp-mq-sidebar) は pjp-mq-sidebar が置けているときだけ convo の右 (convo が無ければ先頭) に足す
//
// herdr-app 0.1.16 の決まり (AGENTS.md と、本体 (herdrdev/herdr-app の v0.1.16) の src/window.rs・layout_sync.rs・mods.rs で確かめた):
// - stack の header の mod が受けるのは layout に書いた props だけで、どの stack の header かは渡らない。props の stack で受け、無ければ
//   sidebar-lists とみる
// - 出ている子は layout() の stack の node の active。active が無い・隠れた子を指すときは、隠れていない最初の子 (本体の active_child と同じ)
// - layout() を読んだ copy は layout が変わると描き直る。押した後も、ほかの手 (コマンドの layout.select・clicks の復元・layout のファイルの
//   書き直し) で替わっても、描き直しで追いつく。agents()・terminals() も同じ (状態が変わると描き直る)
// - 押すと layout.select {stack, child}。選んだ子は herdr-app が clicks (layouts\.state\) に残し、再起動をまたぐ。layout のファイルの active
//   (runner が書く convo または spaces) が前と変わらない限り、ファイルを書き直しても clicks の選んだ子が残る
// - キーでも替わる: dotfiles の keys.json の section layout:pjp-main が、Ctrl+Alt+← / → に pjp-sidebar-tabs.prev / pjp-sidebar-tabs.next を
//   当てる (runner の herdr-app-keys が書き足す)。herdr-app は `<mod>.<command>` を、出ているこの mod の nextCommand() に "prev" / "next" で
//   渡す。この mod は並べている子 (隠れていない子) のうち、出ている子の 1 つ左 / 右を layout.select で出す (端で回らない)。子が 3 つ以上に
//   なって、キーごとに決まった子を選ぶ layout.select では左右に送れなくなったので、命令にした
// - 同じ仕組みで layout:pjp-main の Ctrl+Alt+↑ / ↓ ("root-prev" / "root-next") と Alt+↑ / ↓ ("item-prev" / "item-next") もこの mod が受ける。
//   出ている子が ConvTree ("convo") のときだけ pjp-convo-tree.<command> へ委譲し、ほかのタブを出している間 (または stack が無いとき) は
//   既存の space.prev / space.next・agent.prev / agent.next を実行する。サイドバー自体を Ctrl+Shift+B で完全に隠している間は、この mod も
//   非表示になり 4 キーは発火しない (rail 最小化時は動く)
// - herdr-app は出ていない slot の copy を描かない (一度も出していなければ起こしもしない)。同梱の Agents の一覧 (0.1.19 からは mod sheet-side の
//   agents の部分、0.1.18 までは mod agents。どちらも同じ並べ方) は描くときにだけ setAgentOrder を呼んで agent.next・agent.prev が辿る順 (一覧の
//   順) を渡すので、agents の子を隠している間は順が届かず、space・tab の順に落ちる (prefix の小窓の Shift+O = agent.next が、確認待ちを先に
//   辿らなくなる)。そこで stack に agents の子があって出ていない間は、この mod が同梱の Agents の一覧の並べ方に寄せた順を渡す (agentOrder。
//   Agents を出している間は同梱の一覧が渡すので渡さない)
//
// 見た目: 色は theme() の名前 (帯は chrome、選んだタブの地は selected、hover は hover、数の印の地は blocked)。数の印の数字は、blocked の地の
// 上で theme の foreground と background のうち明るさの差 (コントラスト比) が大きい方。sidebar が 160px 未満 (rail。同梱の spaces・agents と
// 同じ見分け方) では、タブを小さなアイコンだけにし、数の印は点にする (数は tooltip)。名前とアイコンを知らない子 (layout に足した 3 つ目の子
// など) は、layout の title (無ければ id) を字で出す。
//
// 配る: dotfiles の runner の herdr-app-mods (mod.json の place は none: herdr-app は初めて見た mod を place に従って表示中の layout へ
// 差し込むので)。layout に置くのは herdr-app-pjp-spaces。win/README.md の「サイドパネルのタブ (pjp-sidebar-tabs)」。経緯は dotfiles-private
// の ADR 106 (docs/adr/106_win_herdr_app_sidebar_tabs_*)・ADR 196 (docs/adr/196_herdr_attention_tray_and_mq_asking_*)。

import { View, div, svg } from "gpui-kit";
import { h_flex } from "gpui-base";
import { agents, checking, exec, layout, nextCommand, panes, props, run, setAgentOrder, setShared, shared, spaces, terminals, theme } from "herdr";
import {
  MQ_SNAPSHOT_KEY,
  STALL_GRACE_MS,
  TRAY_HEIGHT_KEY,
  cleanOneLine,
  collectAttention,
  countSnapshotProblems,
  extractMqSnapshot,
  findNode,
  parseMqStatusJson,
  parseUserTrayHeight,
  partitionAttention,
  syncIdleTracker,
  trayLayoutPlan,
} from "./attention.js";

// props の stack が無いときの stack の id (runner の herdr_app_pjp_spaces.rs の LISTS と同じ)
const STACK = "sidebar-lists";
// 子の id ごとの名前とアイコン (この mod のフォルダの svg。字の色で塗る)
const TABS = {
  convo: { label: "ConvTree", icon: "mods/pjp-sidebar-tabs/tree.svg" },
  mq: { label: "MQ", icon: "mods/pjp-sidebar-tabs/mq.svg" },
  spaces: { label: "Spaces", icon: "mods/pjp-sidebar-tabs/spaces.svg" },
  agents: { label: "Agents", icon: "mods/pjp-sidebar-tabs/agents.svg" },
};
// 数の印を出すタブ (blocked の agent の数) と、MQ 要対応の印を出すタブ
const COUNTED = "agents";
const MQ_TAB = "mq";
// pjp-mq-sidebar と分け合う shared キー (repo 側異常件数: error・paused・breaker)
// dotfiles-ref.LINT.IfChange(mq-attention-key)
const MQ_ATTENTION_KEY = "pjp.mq.attention";
// dotfiles-ref.LINT.ThenChange(win/herdr-app/mods/pjp-mq-sidebar/main.js:mq-attention-key)
// MQ 状態スナップショットの軽量ポーリング間隔とタイムアウト (ms)
export const MQ_POLL_EVERY = 10_000;
const MQ_STATUS_TIMEOUT = 15_000;
const MQ_FAIL_BACKOFF_TICKS = 2; // 失敗時は次の 2 周期 (計 30 秒) 飛ばす
// layout に stack が見つからないとき (herdr-app check・props の stack の書き違い) に並べる子
const FALLBACK = [{ id: "convo" }, { id: "mq" }, { id: "spaces" }, { id: "agents" }];
// 数の印に出す上限 (超えたら 99+)
const MAX_COUNT = 99;
// rail (sidebar の幅が 160px 未満) のときのタブの一辺とアイコンの大きさと間 (px)。折りたたんだ sidebar (44px) に、タブが 2 つまでなら
// 一辺 20 (2 つと間 2 で 42)、3 つなら一辺 13 (3 つと間 1 で 41)、4 つからは一辺 10 (4 つと間 1 で 43) が収まる
export const RAIL = {
  few: { cell: 20, icon: 14, gap: 2 },
  three: { cell: 13, icon: 10, gap: 1 },
  many: { cell: 10, icon: 8, gap: 1 },
};
export function railSpec(count) {
  if (count >= 4) return RAIL.many;
  if (count === 3) return RAIL.three;
  return RAIL.few;
}
// 同梱の Agents の一覧の急ぎ順 (大きいほど先)
const RANK = { blocked: 4, done: 3, working: 2, idle: 1 };
// 上下移動の命令と振り分け先 (ConvTree を表示中 → convo、それ以外 → fallback)
const NAV = {
  "root-prev": { convo: "pjp-convo-tree.root-prev", fallback: "space.prev" },
  "root-next": { convo: "pjp-convo-tree.root-next", fallback: "space.next" },
  "item-prev": { convo: "pjp-convo-tree.item-prev", fallback: "agent.prev" },
  "item-next": { convo: "pjp-convo-tree.item-next", fallback: "agent.next" },
};

/**
 * MQ タブの赤バッジ件数: 生きている mq-worker の blocked/error/pjp.asking 件数 + 滞留フォールバック件数 +
 * max(他端末の pjp.mq state=action 件数, pjp-mq-sidebar / pjp-sidebar-tabs が共有する異常 repo 数)。
 * MQ タブを一度も開く前でも terminals() だけで要対応を拾え、開いた後は shared の異常件数と二重計上しない。
 * @param {any[]} ts terminals()
 * @param {unknown} sharedProblems shared("pjp.mq.attention")
 * @param {{ stalledWorkers?: number }} [extra]
 * @returns {number}
 */
export function mqBadgeCount(ts, sharedProblems, extra = null) {
  let alertWorkers = 0;
  let actionTerminals = 0;
  for (const x of Array.isArray(ts) ? ts : []) {
    if (!x || (x.state ?? "live") !== "live") continue;
    const labels = x.labels ?? {};
    const role = labels["pjp.role"];
    if (role === "mq-worker") {
      const st = typeof x.status === "string" ? x.status : (x.status?.state ?? x.report?.state ?? null);
      const asking = Boolean(cleanOneLine(labels["pjp.asking"]));
      if (st === "blocked" || st === "error" || asking) alertWorkers += 1;
      continue;
    }
    const raw = labels["pjp.mq"];
    if (typeof raw === "string" && raw) {
      try {
        const v = JSON.parse(raw);
        if (v && typeof v === "object" && !Array.isArray(v) && v.state === "action") actionTerminals += 1;
      } catch {
        // 不正 JSON は無視
      }
    }
  }
  const n = Number(sharedProblems);
  const sharedCount = Number.isFinite(n) && n > 0 ? Math.floor(n) : 0;
  const stalled = Number(extra?.stalledWorkers);
  const stalledCount = Number.isFinite(stalled) && stalled > 0 ? Math.floor(stalled) : 0;
  return alertWorkers + stalledCount + Math.max(actionTerminals, sharedCount);
}

// 同梱の spaces・agents と同じ: sidebar の幅が 160px 未満なら rail
const narrow = (root) => (findNode(root, "sidebar")?.size?.px ?? Infinity) < 160;

// 並べる子 (隠れていない子) と、出ている子の id。herdr-app の active_child と同じく、active が隠れていない子を指せばそれ、ほかは最初の子
function tabsOf(node) {
  const kids = node ? (node.children ?? []).filter((c) => !c.hidden) : FALLBACK;
  const active = kids.some((c) => c.id === node?.active) ? node.active : (kids[0]?.id ?? null);
  return { kids, active };
}

// 同梱の Agents の一覧 (頭のコメント) の並べ方に寄せた、agent の address の順 (agent.next・agent.prev が辿る順)。shared の agents.sort が grouped
// なら agents() の順、ほか (同梱の既定の priority) は急ぎ順で、同じなら新しく変わった順 (seq の大きい順)。どちらもピン留めが先。同梱との違い:
// sub-agent の急ぎを親に寄せない・変わった時刻 (同梱が自分の localStorage に持つ) の代わりに seq を使う
function agentOrder(list, sort) {
  const sorted = sort === "grouped" ? list : [...list].sort((x, y) => (RANK[y.status] ?? 0) - (RANK[x.status] ?? 0) || (y.seq ?? 0) - (x.seq ?? 0));
  return [...sorted.filter((a) => a.pinned), ...sorted.filter((a) => !a.pinned)].map((a) => a.address);
}

// #rrggbb (後ろの aa は見ない) の相対輝度 (WCAG 2)。読めない色なら null
function luminance(color) {
  const m = /^#([0-9a-f]{6})/i.exec(color ?? "");
  if (!m) return null;
  const n = parseInt(m[1], 16);
  const lin = (v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(n >> 16) + 0.7152 * lin((n >> 8) & 255) + 0.0722 * lin(n & 255);
}

// 地の色 bg の上で読める字の色: theme の foreground と background のうち、bg とのコントラスト比が大きい方 (読めない色なら foreground)
function readableOn(bg, t) {
  const [b, f, k] = [luminance(bg), luminance(t.foreground), luminance(t.background)];
  if (b === null || f === null || k === null) return t.foreground;
  const ratio = (x, y) => (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
  return ratio(b, f) >= ratio(b, k) ? t.foreground : t.background;
}

/**
 * キーの命令 ("prev" / "next") で出す子の id。並べている子のうち、出ている子の 1 つ左 / 右。端・ほかの命令・子が無いときは null。
 * @param {any} node layout の stack の node (無ければ FALLBACK)
 * @param {string} command
 * @returns {string | null}
 */
export function stepTo(node, command) {
  const by = command === "prev" ? -1 : command === "next" ? 1 : 0;
  if (!by) return null;
  const { kids, active } = tabsOf(node);
  const at = kids.findIndex((c) => c.id === active);
  return at < 0 ? null : (kids[at + by]?.id ?? null);
}

/**
 * 上下移動の命令 ("root-prev" / "root-next" / "item-prev" / "item-next") の振り分け先コマンド。
 * ConvTree ("convo") を表示中なら pjp-convo-tree へ委譲し、それ以外 (別タブ表示中・stack 不在) は既存の space / agent 移動を返す。
 * 対象外の命令は null。
 * @param {any} node layout の stack の node
 * @param {string} command
 * @returns {string | null}
 */
export function routeNav(node, command) {
  const entry = Object.hasOwn(NAV, command) ? NAV[command] : null;
  if (!entry) return null;
  return node && tabsOf(node).active === "convo" ? entry.convo : entry.fallback;
}

export default class SidebarTabs extends View {
  constructor() {
    super();
    this.idleSince = new Map();
    this.hasPendingGrace = false;
    this.lastTrayTarget = null;
    this.mqRefreshing = false;
    this.mqSkipTicks = 0;
    this.lastSnapshotSig = null;
    this.lastAttentionCount = null;
  }

  // キーの命令を受ける (頭のコメントの「キーでも替わる」) と、MQ 状態の軽量ポーリング
  init(_props, cx) {
    cx.spawn(async (cx) => {
      for (;;) {
        const command = await nextCommand();
        const stack = props()?.stack ?? STACK;
        const node = findNode(layout(), stack);
        const child = node ? stepTo(node, command) : null;
        if (child) {
          run("layout.select", { stack, child });
        } else {
          const action = routeNav(node, command);
          if (action) run(action);
        }
        cx.notify();
      }
    });
    if (checking() || !cx?.timer?.every) return;
    this.refreshMq(cx);
    cx.timer.every(MQ_POLL_EVERY, (c) => {
      if (this.hasPendingGrace) c?.notify?.();
      if (this.mqSkipTicks > 0) {
        this.mqSkipTicks -= 1;
        return;
      }
      this.refreshMq(c ?? cx);
    });
  }

  publishMqSnapshot(parsed) {
    if (checking()) return;
    const snap = extractMqSnapshot(parsed);
    const sig = JSON.stringify(snap);
    if (sig !== this.lastSnapshotSig) {
      this.lastSnapshotSig = sig;
      try {
        setShared(MQ_SNAPSHOT_KEY, snap);
      } catch {
        // 共有できなくても描画は継続
      }
    }
    const problems = countSnapshotProblems(snap);
    if (problems !== this.lastAttentionCount) {
      this.lastAttentionCount = problems;
      try {
        setShared(MQ_ATTENTION_KEY, problems);
      } catch {
        // 共有できなくても描画は継続
      }
    }
  }

  refreshMq(cx) {
    if (checking() || this.mqRefreshing) return;
    this.mqRefreshing = true;
    cx.spawn(async (c) => {
      try {
        const r = await exec("pjp", ["mq", "status", "--json"], { timeout: MQ_STATUS_TIMEOUT });
        if (r && r.code === 0) {
          const parsed = parseMqStatusJson(r.stdout);
          if (parsed) {
            this.mqSkipTicks = 0;
            this.publishMqSnapshot(parsed);
          } else {
            this.mqSkipTicks = MQ_FAIL_BACKOFF_TICKS;
          }
        } else {
          this.mqSkipTicks = MQ_FAIL_BACKOFF_TICKS;
        }
      } catch {
        this.mqSkipTicks = MQ_FAIL_BACKOFF_TICKS;
      } finally {
        this.mqRefreshing = false;
        (c ?? cx)?.notify?.();
      }
    });
  }

  syncTrayLayout(root, counts, isRail, userHeight = null) {
    if (checking()) return;
    const plan = trayLayoutPlan(root, counts, isRail, { userHeight });
    if (!plan.targetKey) return;
    if (plan.commands.length === 0) {
      this.lastTrayTarget = null;
      return;
    }
    if (this.lastTrayTarget === plan.targetKey) return;
    this.lastTrayTarget = plan.targetKey;
    for (const [cmd, args] of plan.commands) {
      run(cmd, args);
    }
  }

  render() {
    const t = theme();
    const root = layout();
    const stack = props()?.stack ?? STACK;
    const node = findNode(root, stack);
    const { kids, active } = tabsOf(node);
    const list = agents() ?? [];
    const ts = terminals() ?? [];
    const sp = spaces() ?? [];
    const ps = panes() ?? [];
    const mqSnapshot = shared(MQ_SNAPSHOT_KEY) ?? null;
    const now = Date.now();

    const tracked = syncIdleTracker(this.idleSince, {
      terminals: ts,
      panes: ps,
      agents: list,
      mqSnapshot,
      now,
      stallGraceMs: STALL_GRACE_MS,
    });
    this.idleSince = tracked.nextMap;
    this.hasPendingGrace = tracked.hasPendingGrace;

    const attentionItems = collectAttention({
      terminals: ts,
      spaces: sp,
      panes: ps,
      agents: list,
      mqSnapshot,
      idleSinceMap: this.idleSince,
      now,
      stallGraceMs: STALL_GRACE_MS,
    });
    const { mq: mqAttention, other: otherAttention } = partitionAttention(attentionItems);
    const stalledWorkers = attentionItems.filter((it) => it.kind === "mq-stalled").length;
    const userTrayHeight = parseUserTrayHeight(shared(TRAY_HEIGHT_KEY));

    const rail = narrow(root) ? railSpec(kids.length) : null;
    this.syncTrayLayout(
      root,
      { mqCount: mqAttention.length, otherCount: otherAttention.length },
      Boolean(rail),
      userTrayHeight,
    );

    const blocked = list.filter((a) => a.status === "blocked").length;
    const mqCount = mqBadgeCount(ts, shared(MQ_ATTENTION_KEY), { stalledWorkers });
    // agents の子を隠している間は、同梱の agents の代わりに一覧の順を渡す (頭のコメント)
    if (node && active !== COUNTED && (node.children ?? []).some((c) => c.id === COUNTED)) setAgentOrder(agentOrder(list, shared("agents.sort")));
    const badgeOf = (id) => (id === COUNTED ? blocked : id === MQ_TAB ? mqCount : 0);
    return h_flex()
      .id("pjp-sidebar-tabs")
      .size_full()
      .min_w(0)
      .items_center()
      .gap(rail ? rail.gap : 4)
      .px(rail ? 0 : 6)
      .bg(t.chrome)
      .when(Boolean(rail), (el) => el.justify_center())
      .children(kids.map((c) => this.tab(t, stack, c, c.id === active, badgeOf(c.id), rail)));
  }

  // タブ 1 つ。on: 出ている子。badge: 数の印に出す数 (0 なら出さない)。rail: 小さなアイコンだけにする (RAIL の大きさ。rail でなければ null)
  tab(t, stack, c, on, badge, rail) {
    const def = TABS[c.id] ?? { label: c.title || c.id, icon: null };
    const badgeWord = c.id === MQ_TAB ? "要対応" : "確認待ち";
    const tip = badge > 0 ? `${def.label} · ${badgeWord} ${badge}` : def.label;
    const id = `tab-${c.id}`;
    // タブの地・字の色・押したとき (選んでいるタブは押しても何もしない)
    const look = (el) =>
      el
        .flex_none()
        .items_center()
        .when(on, (e) => e.bg(t.selected).text_color(t.foreground))
        .when(!on, (e) =>
          e
            .text_color(t.muted)
            .cursor_pointer()
            .hover((s) => s.bg(t.hover).text_color(t.foreground))
            .on_click(() => run("layout.select", { stack, child: c.id })),
        );
    // アイコン (字の色で塗る)。overlay: アイコンの右上に重ねる数の印 ("count") か点 ("dot")。同梱の spaces の machine の印と同じく、
    // relative の中の absolute
    const dotSize = rail && rail.cell <= 10 ? 5 : 7;
    const dotRight = rail && rail.cell <= 10 ? -2 : -3;
    const icon = (size, overlay) =>
      div()
        .relative()
        .flex_none()
        .size(size)
        .child(svg(def.icon).size(size).flex_none())
        .when(overlay === "dot", (el) => el.child(div().absolute().right(dotRight).top(-2).size(dotSize).rounded(4).border_1().border_color(t.chrome).bg(t.blocked)))
        .when(overlay === "count", (el) => el.child(this.count(t, badge, true)));
    if (rail) {
      return look(div().id(id).flex().justify_center().size(rail.cell).rounded(rail.cell > 16 ? 5 : 3))
        .tooltip(tip)
        .when(Boolean(def.icon), (el) => el.child(icon(rail.icon, badge > 0 ? "dot" : null)))
        .when(!def.icon, (el) => el.text_size(rail.icon - 3).child(Array.from(def.label)[0] ?? "?"));
    }
    if (on) {
      return look(h_flex().id(id).h(28).px(10).gap(7).rounded(7).text_size(12.5).font_medium())
        .when(Boolean(def.icon), (el) => el.child(icon(15, null)))
        .child(div().whitespace_nowrap().child(def.label))
        .when(badge > 0, (el) => el.child(this.count(t, badge, false)));
    }
    if (!def.icon) {
      return look(h_flex().id(id).h(28).px(10).rounded(7).text_size(12.5))
        .tooltip(tip)
        .child(div().whitespace_nowrap().child(def.label));
    }
    return look(div().id(id).flex().justify_center().size(28).rounded(7))
      .tooltip(tip)
      .child(icon(15, badge > 0 ? "count" : null));
  }

  // 数の印: blocked の地の丸に数 (2 桁からは横に伸びる)。overlay: アイコンの右上に重ね、帯の色の縁で下のアイコンと分ける。ほかは名前の
  // 後ろに並べる
  count(t, n, overlay) {
    return div()
      .when(overlay, (el) => el.absolute().right(-9).top(-7).border_1().border_color(t.chrome))
      .flex_none()
      .h(15)
      .min_w(15)
      .px(4)
      .rounded(8)
      .bg(t.blocked)
      .text_color(readableOn(t.blocked, t))
      .text_size(9.5)
      .font_bold()
      .flex()
      .items_center()
      .justify_center()
      .child(n > MAX_COUNT ? `${MAX_COUNT}+` : String(n));
  }
}

