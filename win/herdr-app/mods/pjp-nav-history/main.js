// pjp-nav-history: herdr-app のマウスサイドボタン (back / forward) で Space 単位の会話履歴を戻る・進むする専用 mod。
// layout pjp-main の work 末尾にある既存の 8px 余白 `work-bottom` の中に透明・無枠のブロック (`nav-history`) として
// 常駐配置される (旧版 main.json で work-bottom が無い場合は `work` 末尾に 0px ブロックとして配置)。
// サイドバーの外に常時マウントされるため、Ctrl+Shift+B でサイドバーを完全非表示にしている間も動作し、見た目変化は 0px。
//
// - `on_window_mouse_up("back", ...)` / `on_window_mouse_up("forward", ...)` でウィンドウ全体 (端末ペイン上を含む) の
//   マウスサイドボタン解放を受動的に受け取り、Space 単位の履歴スタックを 1 つ前 / 1 つ先へ `space.select` で移動する
// - `nextCommand()` でも `"back"` / `"forward"` (`pjp-nav-history.back` / `pjp-nav-history.forward`) を受け付ける
// - 履歴は `localStorage` に最大 100 件まで永続化し、mod リロードをまたいでも維持する
// - 閉じられた・削除済みの Space (現在の `spaces()` に存在しない ID) は自動でスキップする
// - 自分の `space.select` による非同期フォーカス反映は inFlight キューで照合し、連続クリックでも「進む」履歴を壊さない
//
// 配る: dotfiles の runner の herdr-app-mods (mod.json の place は none)。layout に置くのは herdr-app-pjp-spaces (Linux は
// nix/scripts/bootstrap-herdr-app.sh)。設計は dotfiles-private の docs/superpowers/specs/2026-12-30-herdr-nav-history-design.md。

import { View, div } from "gpui-kit";
import { checking, focused, nextCommand, run, spaces } from "herdr";
import {
  MAX_ENTRIES,
  NavHistory,
  PENDING_TIMEOUT_MS,
  STORAGE_KEY,
  currentSpaceId,
  deserializeHistory,
  liveSpaceIdSet,
  serializeHistory,
} from "./history.js";

export {
  MAX_ENTRIES,
  NavHistory,
  PENDING_TIMEOUT_MS,
  STORAGE_KEY,
  currentSpaceId,
  deserializeHistory,
  liveSpaceIdSet,
  serializeHistory,
};

function safeLocalStorage() {
  try {
    return typeof localStorage !== "undefined" ? localStorage : null;
  } catch {
    return null;
  }
}

export default class NavHistoryView extends View {
  constructor() {
    super();
    this.history = null;
  }

  ensureHistory() {
    if (!this.history) {
      this.history = new NavHistory({
        maxEntries: MAX_ENTRIES,
        pendingTimeoutMs: PENDING_TIMEOUT_MS,
        storage: checking() ? null : safeLocalStorage(),
      });
    }
    return this.history;
  }

  init(_props, cx) {
    const history = this.ensureHistory();
    if (!checking()) {
      history.observeFocus(currentSpaceId(focused(), spaces()), Date.now());
    }
    if (checking() || !cx?.spawn) return;
    cx.spawn(async (c) => {
      for (;;) {
        const command = await nextCommand();
        if (command === null || command === undefined) return;
        if (command === "back" || command === "forward") {
          this.navigate(command, c ?? cx);
        }
      }
    });
  }

  navigate(direction, cx) {
    if (checking()) return null;
    const history = this.ensureHistory();
    const now = Date.now();
    const f = focused();
    const s = spaces();
    history.observeFocus(currentSpaceId(f, s), now);
    const targetId = history.step(direction, liveSpaceIdSet(s), now);
    if (!targetId) return null;
    run("space.select", { id: targetId });
    cx?.notify?.();
    return targetId;
  }

  render() {
    const f = focused();
    const s = spaces();
    if (!checking()) {
      this.ensureHistory().observeFocus(currentSpaceId(f, s), Date.now());
    }
    return div()
      .id("pjp-nav-history")
      .size_full()
      .on_window_mouse_up("back", (_e, cx) => this.navigate("back", cx))
      .on_window_mouse_up("forward", (_e, cx) => this.navigate("forward", cx));
  }
}
