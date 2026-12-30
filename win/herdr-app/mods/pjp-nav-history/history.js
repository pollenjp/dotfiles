// pjp-nav-history の純粋ロジック (herdr / gpui-kit に依存しない)。
// Space 単位のブラウザ型履歴スタックを管理し、連続 back/forward・非同期フォーカス反映・手動遷移割り込み・
// 削除済み Space スキップ・上限トリム・localStorage 永続化と破損耐性を担う。

export const STORAGE_KEY = "pjp.navHistory.spaces.v1";
export const MAX_ENTRIES = 100;
export const PENDING_TIMEOUT_MS = 2_000;

/**
 * 現在のアクティブ Space ID を返す。
 * focused().space を優先し、ペイン不在などで focused() が null のときは spaces() の active 要素へフォールバックする。
 * @param {any} focusedObj
 * @param {any[]} spacesList
 * @returns {string | null}
 */
export function currentSpaceId(focusedObj, spacesList) {
  if (typeof focusedObj?.space === "string" && focusedObj.space.length > 0) {
    return focusedObj.space;
  }
  if (Array.isArray(spacesList)) {
    const active = spacesList.find((s) => s && s.active && typeof s.id === "string" && s.id.length > 0);
    if (active) return active.id;
  }
  return null;
}

/**
 * 生きている (現在の spaces() に存在する) Space ID の集合を返す。
 * @param {any[]} spacesList
 * @returns {Set<string>}
 */
export function liveSpaceIdSet(spacesList) {
  const set = new Set();
  if (!Array.isArray(spacesList)) return set;
  for (const s of spacesList) {
    if (s && typeof s.id === "string" && s.id.length > 0) {
      set.add(s.id);
    }
  }
  return set;
}

/**
 * localStorage 等から読んだ JSON 文字列を検証・正規化して { entries, index } を返す。
 * 破損・型不正・範囲外 index・連続重複・上限超過を安全に吸収する。
 * @param {unknown} raw
 * @param {number} [maxEntries]
 * @returns {{ entries: string[], index: number }}
 */
export function deserializeHistory(raw, maxEntries = MAX_ENTRIES) {
  const limit = Number.isInteger(maxEntries) && maxEntries > 0 ? maxEntries : MAX_ENTRIES;
  if (typeof raw !== "string" || raw.length === 0) {
    return { entries: [], index: -1 };
  }
  let parsed;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return { entries: [], index: -1 };
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed) || !Array.isArray(parsed.entries)) {
    return { entries: [], index: -1 };
  }

  const rawIndex = Number.isInteger(parsed.index) ? parsed.index : parsed.entries.length - 1;
  const entries = [];
  let index = -1;
  for (let i = 0; i < parsed.entries.length; i += 1) {
    const item = parsed.entries[i];
    if (typeof item !== "string" || item.length === 0) continue;
    if (entries.length === 0 || entries[entries.length - 1] !== item) {
      entries.push(item);
    }
    if (i <= rawIndex) {
      index = entries.length - 1;
    }
  }
  if (entries.length === 0) {
    return { entries: [], index: -1 };
  }
  if (index < 0) index = 0;
  if (index >= entries.length) index = entries.length - 1;

  if (entries.length > limit) {
    const overflow = entries.length - limit;
    if (index >= overflow) {
      entries.splice(0, overflow);
      index -= overflow;
    } else {
      entries.splice(0, index);
      entries.length = limit;
      index = 0;
    }
  }
  return { entries, index };
}

/**
 * 履歴状態を永続化用の JSON 文字列へシリアライズする。
 * @param {{ entries: string[], index: number }} state
 * @returns {string}
 */
export function serializeHistory(state) {
  return JSON.stringify({ entries: state.entries, index: state.index });
}

export class NavHistory {
  /**
   * @param {{
   *   maxEntries?: number,
   *   pendingTimeoutMs?: number,
   *   storage?: { getItem?: (k: string) => string | null, setItem?: (k: string, v: string) => void } | null,
   *   storageKey?: string,
   * }} [options]
   */
  constructor(options = {}) {
    this.maxEntries = Number.isInteger(options.maxEntries) && options.maxEntries > 0 ? options.maxEntries : MAX_ENTRIES;
    this.pendingTimeoutMs =
      typeof options.pendingTimeoutMs === "number" && Number.isFinite(options.pendingTimeoutMs) && options.pendingTimeoutMs >= 0
        ? options.pendingTimeoutMs
        : PENDING_TIMEOUT_MS;
    this.storage = options.storage ?? null;
    this.storageKey = typeof options.storageKey === "string" && options.storageKey.length > 0 ? options.storageKey : STORAGE_KEY;

    let raw = null;
    if (this.storage && typeof this.storage.getItem === "function") {
      try {
        raw = this.storage.getItem(this.storageKey);
      } catch {
        raw = null;
      }
    }
    const loaded = deserializeHistory(raw, this.maxEntries);
    this.entries = loaded.entries;
    this.index = loaded.index;
    this.lastObservedId = null;
    this.pending = null;
    this.lastSaved = null;
  }

  snapshot() {
    return {
      entries: [...this.entries],
      index: this.index,
      pending: this.pending
        ? {
            inFlight: this.pending.inFlight.map((item) => ({ ...item })),
            confirmedIndex: this.pending.confirmedIndex,
            expiresAt: this.pending.expiresAt,
          }
        : null,
    };
  }

  save() {
    if (!this.storage || typeof this.storage.setItem !== "function") return false;
    const serialized = serializeHistory(this);
    if (serialized === this.lastSaved) return false;
    try {
      this.storage.setItem(this.storageKey, serialized);
      this.lastSaved = serialized;
      return true;
    } catch {
      return false;
    }
  }

  expirePendingIfNeeded(now) {
    if (!this.pending || now <= this.pending.expiresAt) return false;
    const { confirmedIndex } = this.pending;
    this.pending = null;
    if (
      this.index !== confirmedIndex &&
      confirmedIndex >= 0 &&
      confirmedIndex < this.entries.length &&
      (this.lastObservedId === null || this.entries[confirmedIndex] === this.lastObservedId)
    ) {
      this.index = confirmedIndex;
      this.save();
    }
    return true;
  }

  /**
   * 現在のフォーカス先 Space ID を観測し、手動遷移なら forward 履歴を切り捨てて末尾に追加する。
   * 自分の space.select による遷移中は inFlight キューで照合し、forward 履歴を維持する。
   * @param {string | null | undefined} spaceId
   * @param {number} [now]
   * @returns {boolean} 履歴スタックを変更したら true
   */
  observeFocus(spaceId, now = Date.now()) {
    this.expirePendingIfNeeded(now);
    const id = typeof spaceId === "string" && spaceId.length > 0 ? spaceId : null;
    if (!id) return false;

    if (this.pending) {
      if (id === this.lastObservedId) {
        return false;
      }
      this.lastObservedId = id;
      const matchAt = this.pending.inFlight.findIndex((item) => item.id === id);
      if (matchAt !== -1) {
        this.pending.confirmedIndex = this.pending.inFlight[matchAt].index;
        this.pending.inFlight.splice(0, matchAt + 1);
        if (this.pending.inFlight.length === 0) {
          this.pending = null;
        }
        return false;
      }
      // 想定外の Space へ移った場合は手動遷移として扱い、直前まで確定していた位置から積む
      const { confirmedIndex } = this.pending;
      this.pending = null;
      if (confirmedIndex >= 0 && confirmedIndex < this.entries.length) {
        this.index = confirmedIndex;
      }
    }

    this.lastObservedId = id;
    if (this.index >= 0 && this.entries[this.index] === id) {
      return false;
    }

    if (this.index + 1 < this.entries.length) {
      this.entries.length = this.index + 1;
    }
    this.entries.push(id);
    this.index = this.entries.length - 1;
    if (this.entries.length > this.maxEntries) {
      const overflow = this.entries.length - this.maxEntries;
      this.entries.splice(0, overflow);
      this.index = Math.max(0, this.index - overflow);
    }
    this.save();
    return true;
  }

  /**
   * 指定方向 ("back" / "forward") で移動可能な次の有効エントリの添字を返す。無ければ -1。
   * 削除済み Space (liveSpaceIds に無い ID) と現在位置と同一 ID の重複エントリは自動でスキップする。
   * @param {"back" | "forward"} direction
   * @param {Iterable<string> | Set<string>} liveSpaceIds
   * @returns {number}
   */
  findTargetIndex(direction, liveSpaceIds) {
    const delta = direction === "back" ? -1 : direction === "forward" ? 1 : 0;
    if (!delta || this.entries.length === 0 || this.index < 0) return -1;
    const live = liveSpaceIds instanceof Set ? liveSpaceIds : new Set(liveSpaceIds ?? []);
    if (live.size === 0) return -1;
    const currentTargetId = this.entries[this.index] ?? null;
    for (let i = this.index + delta; i >= 0 && i < this.entries.length; i += delta) {
      const candidate = this.entries[i];
      if (!live.has(candidate)) continue;
      if (candidate === currentTargetId) continue;
      return i;
    }
    return -1;
  }

  canStep(direction, liveSpaceIds) {
    return this.findTargetIndex(direction, liveSpaceIds) >= 0;
  }

  /**
   * 履歴を 1 段階 back / forward へ進め、遷移先の Space ID を返す。移動先が無ければ null。
   * 連続クリックでフォーカス反映より先に次クリックが来ても連続で辿れるよう、先に index を更新し inFlight へ積む。
   * @param {"back" | "forward"} direction
   * @param {Iterable<string> | Set<string>} liveSpaceIds
   * @param {number} [now]
   * @returns {string | null}
   */
  step(direction, liveSpaceIds, now = Date.now()) {
    this.expirePendingIfNeeded(now);
    const nextIndex = this.findTargetIndex(direction, liveSpaceIds);
    if (nextIndex < 0) return null;

    const targetId = this.entries[nextIndex];
    const prevIndex = this.index;
    this.index = nextIndex;
    if (this.pending) {
      this.pending.inFlight.push({ id: targetId, index: nextIndex });
      this.pending.expiresAt = now + this.pendingTimeoutMs;
    } else {
      this.pending = {
        inFlight: [{ id: targetId, index: nextIndex }],
        confirmedIndex: prevIndex,
        expiresAt: now + this.pendingTimeoutMs,
      };
    }
    this.save();
    return targetId;
  }
}
