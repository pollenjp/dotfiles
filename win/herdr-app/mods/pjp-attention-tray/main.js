// pjp-attention-tray: herdr-app の全サイドバータブ (ConvTree・MQ・Spaces・Agents) 共通の「要判断」トレイ。
// layout pjp-main の sidebar カラムで sidebar-lists の直下・sidebar-footer の直上に `sidebar-attention` ブロックとして
// 配置される (初期 hidden: true)。表示・非表示 (0 件時 0px) と件数に応じた高さ伸縮は、サイドバー表示中に常にマウントされる
// pjp-sidebar-tabs が layout.hide / layout.show / layout.resize で制御する。
//
// 検知対象 (優先度順・同一端末は 1 行に重複排除):
//   1. pjp.asking ラベルが付いた生きている端末 (ハブの問い・mq-worker の判断待ち等)
//   2. 確認待ち / エラー (blocked / error) の全端末・エージェント
//   3. pjp.mq の要対応状態 (端末の pjp.mq state=action、および pjp mq status --json 由来の repo 異常)
//   4. mq-worker 判断待ちフォールバック (creating_bump_pr の占有札保持のまま done/idle で猶予超過)
//
// 見た目・操作:
// - 色は theme() のトークンに準拠 (t.blocked / t.ansi3 / t.chrome / t.raised / t.hover / t.foreground / t.muted)
// - 展開時: ヘッダー「要判断 (N)」+ 2 行コンパクト行 ([バッジ] 対象名 / 要旨 1 行省略)。最大 184px で頭打ちにして内部スクロール
// - rail 時 (sidebar 幅 < 160px): 高さ 36px のコンパクトバッジ (!N)。ホバーで全件一覧を出し、クリックで最優先項目へ即ジャンプ
// - 経緯は dotfiles-private の ADR 196 (`docs/adr/196_herdr_attention_tray_and_mq_asking_*`)。

import { View, div } from "gpui-kit";
import { v_flex, h_flex, ScrollHandle } from "gpui-base";
import { agents, checking, layout, panes, props, run, shared, spaces, terminals, theme } from "herdr";
import {
  DEFAULT_STACK_ID,
  MQ_SNAPSHOT_KEY,
  STALL_GRACE_MS,
  TRAY_HEADER_PX,
  TRAY_ROW_GAP_PX,
  TRAY_ROW_PX,
  collectAttention,
  findNode,
  jumpCommands,
  syncIdleTracker,
} from "./attention.js";

export {
  ATTENTION_NODE_ID,
  MQ_SNAPSHOT_KEY,
  STALL_GRACE_MS,
  collectAttention,
  countSnapshotProblems,
  extractMqSnapshot,
  jumpCommands,
  parseMqStatusJson,
  syncIdleTracker,
  trayHeightPx,
  trayLayoutPlan,
} from "./attention.js";

const MAX_COUNT = 99;
const GRACE_POLL_MS = 10_000;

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

const narrow = (root) => (findNode(root, "sidebar")?.size?.px ?? Infinity) < 160;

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
  init(_props, cx) {
    this.scroll = ScrollHandle.new();
    this.idleSince = new Map();
    this.hasPendingGrace = false;
    if (checking()) return;
    cx.timer.every(GRACE_POLL_MS, (cx) => {
      if (this.hasPendingGrace) cx.notify();
    });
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

    const collapsed = narrow(root);
    if (collapsed) return this.renderRail(t, items, root, stackId);

    const warnColor = t.blocked ?? t.ansi1 ?? "#e06c75";
    const countText = items.length > MAX_COUNT ? `${MAX_COUNT}+` : String(items.length);

    return v_flex()
      .id("pjp-attention-tray")
      .size_full()
      .min_h(0)
      .bg(t.chrome)
      .border_t(1)
      .border_color(alphaColor(warnColor, "88", t.border))
      .child(
        h_flex()
          .id("attention-header")
          .h(TRAY_HEADER_PX)
          .flex_none()
          .px(8)
          .gap(6)
          .items_center()
          .bg(alphaColor(warnColor, "1f", t.raised))
          .child(
            div()
              .size(7)
              .flex_none()
              .rounded(4)
              .bg(warnColor),
          )
          .child(
            div()
              .flex_1()
              .min_w(0)
              .truncate()
              .text_size(11)
              .font_semibold()
              .text_color(warnColor)
              .child(`要判断 (${countText})`),
          ),
      )
      .child(
        v_flex()
          .id("attention-list")
          .flex_1()
          .min_h(0)
          .px(6)
          .py(3)
          .gap(TRAY_ROW_GAP_PX)
          .overflow_y_scrollbar()
          .mode("always")
          .track_scroll(this.scroll)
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

  renderRail(t, items, root, stackId) {
    const warnColor = t.blocked ?? t.ansi1 ?? "#e06c75";
    const count = items.length;
    const countText = count > MAX_COUNT ? `${MAX_COUNT}+` : String(count);
    const tipLines = [`要判断 (${count})`];
    for (const it of items.slice(0, 6)) {
      tipLines.push(`• [${it.badge}] ${it.target}: ${it.summary}`);
    }
    if (items.length > 6) tipLines.push(`…ほか ${items.length - 6} 件`);
    const topItem = items[0] ?? null;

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
            .tooltip(tipLines.join("\n"))
            .on_click(() => {
              if (topItem) executeJump(topItem, root, stackId);
            })
            .child(`!${countText}`),
        ),
      );
  }
}
