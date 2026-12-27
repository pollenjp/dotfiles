// pjp-attention-tray: herdr-app の全サイドバータブ (ConvTree・MQ・Spaces・Agents) 共通の「要判断」トレイ。
// layout pjp-main の sidebar カラムで sidebar-lists の直下・sidebar-footer の直上に `sidebar-attention` ブロックとして
// 配置される (初期 hidden: true)。表示・非表示 (0 件時 0px) と件数・ユーザー手動高さに応じたリサイズは、サイドバー表示中に
// 常にマウントされる pjp-sidebar-tabs と shared キー (`pjp.attention.height`) で協調制御する。
//
// 検知対象 (優先度順・同一端末は 1 行に重複排除) と 2 ブロック分離:
//   - 上段「MQ 要判断」: `pjp.role=mq-worker` な端末の全種別 (`asking` / `error` / `blocked` / `mq-action` / `mq-stalled`)、
//     他端末の `pjp.mq state=action`、および `pjp mq status --json` 由来の repo 異常 (`mq-repo`)
//   - 下段「会話の要判断」: 上記以外の通常会話の `pjp.asking` / `error` / `blocked`
//   片方のみ 1 件以上のときは該当ブロックだけを表示し、両方 1 件以上のときは独立した 2 つの ScrollHandle で縦スクロールする。
//
// 起動中の領域・占有率変更:
// - トレイ上端ハンドル: 上下ドラッグでトレイ全体の高さを変更 (`pjp.attention.height` に永続化 + `layout.resize`)、ダブルクリックで自動高さへ戻す
// - MQ / 会話ブロック間ハンドル (両方 1 件以上時): 上下ドラッグで 2 ブロックの占有率を変更 (`pjp.attention.mqRatio` に永続化)、ダブルクリックで既定比率へ戻す
// - ポインタ座標と `on_size_change` は `settings()?.zoom || 1` で割って論理 px へ揃える
//
// 見た目・操作:
// - 色は theme() のトークンに準拠 (t.blocked / t.ansi3 / t.accent / t.chrome / t.raised / t.hover / t.foreground / t.muted)
// - rail 時 (sidebar 幅 < 160px): 高さ 36px のコンパクトバッジ (!N)。ホバーで MQ → 会話の順に分けた一覧を出し、クリックで MQ 優先ジャンプ
// - 経緯は dotfiles-private の ADR 196 (`docs/adr/196_herdr_attention_tray_and_mq_asking_*`)。

import { View, div } from "gpui-kit";
import { v_flex, h_flex, ScrollHandle } from "gpui-base";
import { agents, checking, layout, panes, props, run, setShared, settings, shared, spaces, terminals, theme } from "herdr";
import {
  ATTENTION_NODE_ID,
  DEFAULT_STACK_ID,
  MQ_SNAPSHOT_KEY,
  STALL_GRACE_MS,
  TRAY_HEADER_PX,
  TRAY_HEIGHT_KEY,
  TRAY_LIST_PAD_Y,
  TRAY_MQ_RATIO_KEY,
  TRAY_ROW_GAP_PX,
  TRAY_ROW_PX,
  TRAY_SINGLE_MIN_PX,
  TRAY_SPLIT_HANDLE_PX,
  TRAY_SPLIT_MIN_PX,
  TRAY_TOP_HANDLE_PX,
  collectAttention,
  computeDraggedMqRatio,
  computeDraggedTrayHeight,
  computeSplitHeights,
  dragMaxTrayHeight,
  findNode,
  formatRailTooltip,
  jumpCommands,
  normalizeZoom,
  parseUserMqRatio,
  parseUserTrayHeight,
  partitionAttention,
  railTopItem,
  syncIdleTracker,
  trayHeightPx,
} from "./attention.js";

export {
  ATTENTION_NODE_ID,
  DEFAULT_MQ_RATIO,
  MQ_SNAPSHOT_KEY,
  STALL_GRACE_MS,
  TRAY_CHROME_PX,
  TRAY_HEADER_PX,
  TRAY_HEIGHT_KEY,
  TRAY_LIST_PAD_Y,
  TRAY_MANUAL_MAX_PX,
  TRAY_MAX_PX,
  TRAY_MIN_ABOVE_PX,
  TRAY_MIN_LIST_PX,
  TRAY_MQ_RATIO_KEY,
  TRAY_RAIL_PX,
  TRAY_ROW_GAP_PX,
  TRAY_ROW_PX,
  TRAY_SINGLE_FIXED_PX,
  TRAY_SINGLE_MIN_PX,
  TRAY_SPLIT_FIXED_PX,
  TRAY_SPLIT_HANDLE_PX,
  TRAY_SPLIT_MAX_PX,
  TRAY_SPLIT_MIN_PX,
  TRAY_TOP_HANDLE_PX,
  clampTrayHeight,
  collectAttention,
  computeDraggedMqRatio,
  computeDraggedTrayHeight,
  computeSplitHeights,
  countSnapshotProblems,
  defaultMqRatio,
  dragMaxTrayHeight,
  extractMqSnapshot,
  formatRailTooltip,
  isMqAttentionItem,
  jumpCommands,
  listHeightForRows,
  normalizeZoom,
  parseMqStatusJson,
  parseUserMqRatio,
  parseUserTrayHeight,
  partitionAttention,
  railTopItem,
  syncIdleTracker,
  trayHeightPx,
  trayLayoutPlan,
} from "./attention.js";

const MAX_COUNT = 99;
const GRACE_POLL_MS = 10_000;
const DRAG_HEIGHT_THROTTLE_MS = 16;

// #rrggbb の相対輝度 (WCAG 2)。読めない色なら null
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

function readableOn(bg, t) {
  const [b, f, k] = [luminance(bg), luminance(t.foreground), luminance(t.background)];
  if (b === null || f === null || k === null) return t.foreground;
  const ratio = (x, y) => (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
  return ratio(b, f) >= ratio(b, k) ? t.foreground : t.background;
}

function alphaColor(hex, alpha, fallback) {
  return typeof hex === "string" && /^#[0-9a-f]{6}$/i.test(hex) ? hex + alpha : fallback;
}

function appZoom() {
  let z;
  try {
    z = settings()?.zoom;
  } catch {
    z = undefined;
  }
  return normalizeZoom(z);
}

const narrow = (root) => (findNode(root, "sidebar")?.size?.px ?? Infinity) < 160;

function formatCount(n) {
  return n > MAX_COUNT ? `${MAX_COUNT}+` : String(n);
}

function accentFor(kind, t) {
  if (kind === "asking" || kind === "error" || kind === "blocked") return t.blocked ?? t.ansi1 ?? "#e06c75";
  return t.ansi3 ?? t.working ?? t.blocked ?? "#e3814f";
}

function executeJump(item, root, stackId) {
  for (const [cmd, args] of jumpCommands(item, root, stackId)) {
    run(cmd, args);
  }
}

export default class AttentionTray extends View {
  constructor() {
    super();
    this.scrollMq = null;
    this.scrollOther = null;
    this.idleSince = new Map();
    this.hasPendingGrace = false;
    this.measuredHeight = null;
    this.drag = null;
    this.draftMqRatio = null;
    this.hoverHandle = null;
  }

  init(_props, cx) {
    this.scrollMq = ScrollHandle.new();
    this.scrollOther = ScrollHandle.new();
    this.idleSince = new Map();
    this.hasPendingGrace = false;
    this.measuredHeight = null;
    this.drag = null;
    this.draftMqRatio = null;
    this.hoverHandle = null;
    if (checking()) return;
    cx.timer.every(GRACE_POLL_MS, (c) => {
      if (this.hasPendingGrace) c.notify();
    });
  }

  saveShared(key, value) {
    if (checking()) return;
    try {
      setShared(key, value);
    } catch {
      // 共有できなくても描画は継続
    }
  }

  applyTrayHeight(px) {
    // pjp-sidebar-tabs が layout 更新時の再描画で自動高さへ引き戻さないよう、必ず shared を先に書く
    this.saveShared(TRAY_HEIGHT_KEY, px);
    if (!checking()) run("layout.resize", { id: ATTENTION_NODE_ID, px });
  }

  currentTrayHeight(root, mqCount, otherCount, userHeight) {
    if (typeof this.measuredHeight === "number" && Number.isFinite(this.measuredHeight) && this.measuredHeight > 0) {
      return this.measuredHeight;
    }
    const nodePx = findNode(root, ATTENTION_NODE_ID)?.size?.px;
    if (typeof nodePx === "number" && Number.isFinite(nodePx) && nodePx > 0) {
      return nodePx;
    }
    return trayHeightPx({ mqCount, otherCount }, false, { userHeight });
  }

  onTopHandleMouseDown(e, cx, { root, mqCount, otherCount, userHeight }) {
    cx?.stop_propagation?.();
    const split = mqCount > 0 && otherCount > 0;
    if ((e?.click_count ?? 1) >= 2) {
      this.drag = null;
      if (shared(TRAY_HEIGHT_KEY) != null) this.saveShared(TRAY_HEIGHT_KEY, null);
      const autoPx = trayHeightPx({ mqCount, otherCount }, false);
      const curPx = findNode(root, ATTENTION_NODE_ID)?.size?.px;
      if (!checking() && autoPx > 0 && Math.round(curPx ?? -1) !== autoPx) {
        run("layout.resize", { id: ATTENTION_NODE_ID, px: autoPx });
      }
      cx?.notify?.();
      return;
    }
    const startY = e?.position?.y;
    if (typeof startY !== "number" || !Number.isFinite(startY)) return;
    const z = appZoom();
    const startHeight = this.currentTrayHeight(root, mqCount, otherCount, userHeight);
    const maxPx = dragMaxTrayHeight(startY / z, startHeight, { split });
    const roundedStart = Math.round(startHeight);
    this.drag = {
      mode: "height",
      startY,
      startHeight,
      pendingPx: roundedStart,
      lastEmittedPx: roundedStart,
      lastEmitAt: 0,
      maxPx,
      split,
      moved: false,
    };
    cx?.notify?.();
  }

  onSplitHandleMouseDown(e, cx, { split }) {
    cx?.stop_propagation?.();
    if ((e?.click_count ?? 1) >= 2) {
      this.drag = null;
      this.draftMqRatio = null;
      if (shared(TRAY_MQ_RATIO_KEY) != null) this.saveShared(TRAY_MQ_RATIO_KEY, null);
      cx?.notify?.();
      return;
    }
    const startY = e?.position?.y;
    if (typeof startY !== "number" || !Number.isFinite(startY)) return;
    this.drag = {
      mode: "ratio",
      startY,
      startMqListPx: split.mqListPx,
      availListPx: split.availListPx,
      lastRatio: split.effectiveRatio,
      moved: false,
    };
    cx?.notify?.();
  }

  onWindowMouseMove(e, cx) {
    const d = this.drag;
    if (!d) return;
    // ウィンドウ外で左ボタンが離された場合は、次の move イベントで非押下を検知して終了・確定する
    if (e?.pressed_button !== "left") {
      this.finishDrag(cx);
      return;
    }
    const currentY = e?.position?.y;
    if (typeof currentY !== "number" || !Number.isFinite(currentY)) return;
    const z = appZoom();
    if (d.mode === "height") {
      const nextPx = computeDraggedTrayHeight({
        startHeight: d.startHeight,
        startY: d.startY,
        currentY,
        zoom: z,
        split: d.split,
        maxPx: d.maxPx,
      });
      if (nextPx === d.pendingPx) return;
      d.pendingPx = nextPx;
      d.moved = true;
      const now = Date.now();
      if (d.lastEmitAt === 0 || now - d.lastEmitAt >= DRAG_HEIGHT_THROTTLE_MS) {
        d.lastEmittedPx = nextPx;
        d.lastEmitAt = now;
        this.applyTrayHeight(nextPx);
        cx?.notify?.();
      }
      return;
    }
    if (d.mode === "ratio") {
      const nextRatio = computeDraggedMqRatio({
        startMqListPx: d.startMqListPx,
        availListPx: d.availListPx,
        startY: d.startY,
        currentY,
        zoom: z,
      });
      if (nextRatio === d.lastRatio && this.draftMqRatio === nextRatio) return;
      d.lastRatio = nextRatio;
      d.moved = true;
      this.draftMqRatio = nextRatio;
      cx?.notify?.();
    }
  }

  finishDrag(cx) {
    const d = this.drag;
    if (!d) return;
    this.drag = null;
    if (d.mode === "height") {
      if (d.moved && typeof d.pendingPx === "number" && d.pendingPx !== d.lastEmittedPx) {
        this.applyTrayHeight(d.pendingPx);
      }
    } else if (d.mode === "ratio") {
      const finalRatio = d.moved ? d.lastRatio : null;
      this.draftMqRatio = null;
      if (finalRatio !== null) {
        this.saveShared(TRAY_MQ_RATIO_KEY, finalRatio);
      }
    }
    cx?.notify?.();
  }

  render() {
    const t = theme();
    const root = layout();
    const stackId = props()?.stack ?? DEFAULT_STACK_ID;
    const ts = terminals() ?? [];
    const sp = spaces() ?? [];
    const ps = panes() ?? [];
    const ag = agents() ?? [];
    const mqSnapshot = shared(MQ_SNAPSHOT_KEY) ?? null;
    const now = Date.now();

    const tracked = syncIdleTracker(this.idleSince, {
      terminals: ts,
      panes: ps,
      agents: ag,
      mqSnapshot,
      now,
      stallGraceMs: STALL_GRACE_MS,
    });
    this.idleSince = tracked.nextMap;
    this.hasPendingGrace = tracked.hasPendingGrace;

    const items = collectAttention({
      terminals: ts,
      spaces: sp,
      panes: ps,
      agents: ag,
      mqSnapshot,
      idleSinceMap: this.idleSince,
      now,
      stallGraceMs: STALL_GRACE_MS,
    });
    const partitioned = partitionAttention(items);
    const { mq, other } = partitioned;

    const collapsed = narrow(root);
    if (collapsed) {
      if (this.drag) {
        this.drag = null;
        this.draftMqRatio = null;
      }
      this.hoverHandle = null;
      return this.renderRail(t, partitioned, root, stackId);
    }

    const hasMq = mq.length > 0;
    const hasOther = other.length > 0;
    const hasBoth = hasMq && hasOther;

    if (!hasMq && !hasOther) {
      if (this.drag) {
        this.drag = null;
        this.draftMqRatio = null;
      }
      this.hoverHandle = null;
      return v_flex().id("pjp-attention-tray").size_full().min_h(0).bg(t.chrome);
    }
    if (!hasBoth && this.drag?.mode === "ratio") {
      this.drag = null;
      this.draftMqRatio = null;
    }
    if (this.drag?.mode === "height") {
      this.drag.split = hasBoth;
      const minPx = hasBoth ? TRAY_SPLIT_MIN_PX : TRAY_SINGLE_MIN_PX;
      if (this.drag.maxPx < minPx) this.drag.maxPx = minPx;
    }

    const warnColor = t.blocked ?? t.ansi1 ?? "#e06c75";
    const mqColor = t.ansi3 ?? t.working ?? warnColor;
    const accentColor = t.accent ?? t.working ?? warnColor;

    const userHeight = parseUserTrayHeight(shared(TRAY_HEIGHT_KEY));
    const userMqRatio = parseUserMqRatio(shared(TRAY_MQ_RATIO_KEY));
    const activeRatio = this.draftMqRatio ?? userMqRatio;
    const totalPx = this.currentTrayHeight(root, mq.length, other.length, userHeight);
    const split = hasBoth
      ? computeSplitHeights(totalPx, activeRatio, { mqCount: mq.length, otherCount: other.length })
      : null;

    const isHeightDrag = this.drag?.mode === "height";
    const isRatioDrag = this.drag?.mode === "ratio";
    const isTopActive = isHeightDrag || this.hoverHandle === "top";
    const isSplitActive = isRatioDrag || this.hoverHandle === "split";
    const topAccent = hasMq ? mqColor : warnColor;
    const topTip =
      userHeight !== null
        ? "ドラッグでトレイ高さを調整 (手動設定中) / ダブルクリックで自動高さに戻す"
        : "ドラッグでトレイ高さを調整 / ダブルクリックで自動高さに戻す";
    const splitTip =
      userMqRatio !== null
        ? "ドラッグで MQ / 会話の比率を調整 (手動設定中) / ダブルクリックで既定比率に戻す"
        : "ドラッグで MQ / 会話の比率を調整 / ダブルクリックで既定比率に戻す";

    const setHoverHandle = (name, on, cx) => {
      const next = on ? name : this.hoverHandle === name ? null : this.hoverHandle;
      if (next !== this.hoverHandle) {
        this.hoverHandle = next;
        cx?.notify?.();
      }
    };

    const topHandle = h_flex()
      .id("attention-top-handle")
      .h(TRAY_TOP_HANDLE_PX)
      .flex_none()
      .items_center()
      .justify_center()
      .border_t(1)
      .border_color(isTopActive ? accentColor : alphaColor(topAccent, "88", t.border))
      .bg(isHeightDrag ? alphaColor(accentColor, "33", t.selected) : isTopActive ? alphaColor(accentColor, "22", t.hover) : t.chrome)
      .cursor_row_resize()
      .hover((s) => s.bg(alphaColor(accentColor, "29", t.hover)))
      .on_hover((on, cx) => setHoverHandle("top", on, cx))
      .tooltip(topTip)
      .on_mouse_down("left", (e, cx) =>
        this.onTopHandleMouseDown(e, cx, { root, mqCount: mq.length, otherCount: other.length, userHeight }),
      )
      .child(
        div()
          .w(28)
          .h(2)
          .rounded(1)
          .bg(isTopActive ? accentColor : alphaColor(t.muted, "66", t.border)),
      );

    const splitHandle = hasBoth
      ? h_flex()
          .id("attention-split-handle")
          .h(TRAY_SPLIT_HANDLE_PX)
          .flex_none()
          .items_center()
          .justify_center()
          .border_t(1)
          .border_color(isSplitActive ? accentColor : alphaColor(t.border, "cc", t.raised))
          .bg(isRatioDrag ? alphaColor(accentColor, "33", t.selected) : isSplitActive ? alphaColor(accentColor, "22", t.hover) : t.chrome)
          .cursor_row_resize()
          .hover((s) => s.bg(alphaColor(accentColor, "29", t.hover)))
          .on_hover((on, cx) => setHoverHandle("split", on, cx))
          .tooltip(splitTip)
          .on_mouse_down("left", (e, cx) => this.onSplitHandleMouseDown(e, cx, { split }))
          .child(
            div()
              .w(32)
              .h(2)
              .rounded(1)
              .bg(isSplitActive ? accentColor : alphaColor(t.muted, "77", t.border)),
          )
      : null;

    return v_flex()
      .id("pjp-attention-tray")
      .size_full()
      .min_h(0)
      .bg(t.chrome)
      .on_size_change((size, cx) => {
        const h = size?.height;
        if (typeof h !== "number" || !Number.isFinite(h) || h <= 0) return;
        const logicalH = h / appZoom();
        if (this.measuredHeight !== null && Math.abs(this.measuredHeight - logicalH) <= 0.5) return;
        this.measuredHeight = logicalH;
        cx?.notify?.();
      })
      .on_window_mouse_move((e, cx) => {
        if (this.drag) this.onWindowMouseMove(e, cx);
      })
      .on_window_mouse_up("left", (_e, cx) => {
        if (this.drag) this.finishDrag(cx);
      })
      .child(topHandle)
      .when(hasMq, (el) =>
        el.child(
          this.renderBlock({
            blockId: "attention-block-mq",
            headerId: "attention-header-mq",
            listId: "attention-list-mq",
            title: `MQ 要判断 (${formatCount(mq.length)})`,
            color: mqColor,
            headerTint: "24",
            scrollHandle: this.scrollMq,
            heightPx: hasBoth ? split.mqBlockPx : null,
            items: mq,
            t,
            root,
            stackId,
          }),
        ),
      )
      .when(Boolean(splitHandle), (el) => el.child(splitHandle))
      .when(hasOther, (el) =>
        el.child(
          this.renderBlock({
            blockId: "attention-block-other",
            headerId: "attention-header-other",
            listId: "attention-list-other",
            title: `会話の要判断 (${formatCount(other.length)})`,
            color: warnColor,
            headerTint: "1f",
            scrollHandle: this.scrollOther,
            heightPx: null,
            items: other,
            t,
            root,
            stackId,
          }),
        ),
      );
  }

  renderBlock({ blockId, headerId, listId, title, color, headerTint, scrollHandle, heightPx, items, t, root, stackId }) {
    return v_flex()
      .id(blockId)
      .min_h(0)
      .when(heightPx !== null, (el) => el.h(heightPx).flex_none())
      .when(heightPx === null, (el) => el.flex_1())
      .child(
        h_flex()
          .id(headerId)
          .h(TRAY_HEADER_PX)
          .flex_none()
          .px(8)
          .gap(6)
          .items_center()
          .bg(alphaColor(color, headerTint, t.raised))
          .child(div().size(7).flex_none().rounded(4).bg(color))
          .child(
            div()
              .flex_1()
              .min_w(0)
              .truncate()
              .text_size(11)
              .font_semibold()
              .text_color(color)
              .child(title),
          ),
      )
      .child(
        v_flex()
          .id(listId)
          .flex_1()
          .min_h(0)
          .px(6)
          .py(TRAY_LIST_PAD_Y)
          .gap(TRAY_ROW_GAP_PX)
          .overflow_y_scrollbar()
          .mode("always")
          .track_scroll(scrollHandle)
          .children(items.map((item) => this.renderRow(item, t, root, stackId))),
      );
  }

  renderRow(item, t, root, stackId) {
    const color = accentFor(item.kind, t);
    return v_flex()
      .id(`attention-item-${item.key}`)
      .h(TRAY_ROW_PX)
      .flex_none()
      .px(6)
      .justify_center()
      .gap(1)
      .rounded(5)
      .bg(t.raised)
      .border_l(2)
      .border_color(color)
      .cursor_pointer()
      .hover((s) => s.bg(t.hover))
      .tooltip(item.tooltip)
      .on_click(() => executeJump(item, root, stackId))
      .child(
        h_flex()
          .h(16)
          .gap(5)
          .items_center()
          .child(
            div()
              .flex_none()
              .px(4)
              .h(14)
              .rounded(3)
              .bg(alphaColor(color, "2b", t.selected))
              .text_size(9.5)
              .font_semibold()
              .text_color(color)
              .flex()
              .items_center()
              .child(`${item.icon} ${item.badge}`),
          )
          .child(
            div()
              .flex_1()
              .min_w(0)
              .truncate()
              .text_size(11)
              .font_semibold()
              .text_color(t.foreground)
              .child(item.target),
          ),
      )
      .child(
        div()
          .h(14)
          .min_w(0)
          .truncate()
          .text_size(10)
          .text_color(t.muted)
          .child(item.summary),
      );
  }

  renderRail(t, partitioned, root, stackId) {
    const warnColor = t.blocked ?? t.ansi1 ?? "#e06c75";
    const count = partitioned.mq.length + partitioned.other.length;
    const countText = formatCount(count);
    const tooltip = formatRailTooltip(partitioned);
    const topItem = railTopItem(partitioned);

    return h_flex()
      .id("pjp-attention-tray")
      .size_full()
      .min_h(0)
      .bg(t.chrome)
      .border_t(1)
      .border_color(alphaColor(warnColor, "88", t.border))
      .items_center()
      .justify_center()
      .when(count > 0, (el) =>
        el.child(
          h_flex()
            .id("attention-rail-badge")
            .w(32)
            .h(26)
            .rounded(6)
            .bg(warnColor)
            .text_color(readableOn(warnColor, t))
            .text_size(10.5)
            .font_bold()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .tooltip(tooltip)
            .on_click(() => {
              if (topItem) executeJump(topItem, root, stackId);
            })
            .child(`!${countText}`),
        ),
      );
  }
}
