// pjp-mq-sidebar: 左のサイドパネルの「MQ」タブ。`pjp mq status --json` のキュー状態 (merge 待ち・release 待ち・占有札・進行中作業・
// CI サマリ・pause・遮断器・常駐デーモン稼働) と、herdr-app のライブ状態 (terminals()・spaces()・panes()・focused()) から紐づく
// release 専用ワーカー (pjp.role=mq-worker・pjp.mq.repo=<slug>) の space・ペイン・端末を合成して一覧表示する。
//
// layout pjp-main の stack `sidebar-lists` の 2 番目 (convo の右) に置く。layout に置くのは dotfiles の runner の herdr-app-pjp-spaces
// (Linux は bootstrap-herdr-app.sh)、mod を配るのは herdr-app-mods。
//
// 決まり:
// - データ源は shell を通さない `exec("pjp", ["mq", "status", "--json"])` (定期ポーリング + 操作直後の即時再取得 + 手動更新ボタン)。
//   `herdr-app check` の間 (`checking()`) は一切実行しない。失敗時は前回の状態を保ちつつエラーバナーを出し、例外で落ちない
// - アクティブな repo (pause・遮断器・占有札・release_activity・pending merges/releases・読込エラー・bad_lines・mq-worker の
//   いずれかがある repo) を上に展開表示し、idle な repo は下の節「idle N」(既定畳み) にまとめる。占有札から離れた完了済み
//   mq-worker だけが残る repo は `[ワーカー稼働中]` にせず、控えめな `[ワーカー残置 N]` とワーカー行の `完了` 表示で区別する
// - 安全な直接操作ボタン: `pause`・`resume`・`flush` (train release 待機時のみ)・`tick`・`prune` (片付け可能なワーカーがある時のみ) の
//   5 操作を、検証済み repo slug に対し shell を通さない `exec("pjp", ["mq", "<subcmd>", "--repo", "<slug>"])` で直接実行する。
//   完了済み (または error かつ占有札無し・`pjp.asking` 無し) のワーカー行には手動クローズ `×` ボタンを出し、検証済み端末住所に対し
//   `exec("pjp", ["mq", "prune", "--terminal", "<addr>"])` を呼ぶ。承認手続きと会話文脈が要る `submit` と `cancel` は
//   誤操作防止のため入れない。実行中はボタンをロックし、完了直後に結果フィードバックを出して即時再取得する
// - PR リンクは http / https (webUrl 検証済み) のみ `cx.open_url` で既定ブラウザへ開く
// - `mq-worker` の行は、space クリックで `space.select`、ペインクリックで `pane.focus`、ペイン無し端末クリックで `terminal.peek` を実行する
// - repo 側の異常件数 (error・paused・merge_breaker・release_breaker) を `setShared("pjp.mq.attention", n)` で共有し、
//   `pjp-sidebar-tabs` の MQ タブ赤バッジに反映する
// - sidebar 幅 160px 未満 (rail) ではヘッダー・ボタンを出さず、常駐ドット・アクティブ repo バッジ・mq-worker 状態印だけを縦に並べる
// - 経緯は dotfiles-private の ADR 195 (`docs/adr/195_pjp_mq_worker_dir_and_herdr_mq_sidebar_*`) と ADR 198
//   (`docs/adr/198_pjp_mq_worker_auto_cleanup_and_sidebar_*`)。win/README.md の「MQ サイドバー (pjp-mq-sidebar)」。

import { View, div, image, svg } from "gpui-kit";
import { v_flex, h_flex, ScrollHandle } from "gpui-base";
import { spaces, panes, terminals, focused, run, exec, theme, shared, setShared, layout, checking } from "herdr";

// ポーリング間隔とコマンドの待ち上限 (ms)
export const POLL_EVERY = 5000;
const STATUS_TIMEOUT = 15000;
const ACTION_TIMEOUT = 30000;

// pjp-sidebar-tabs と分け合う shared キー (repo 側異常件数: error・paused・breaker)
// dotfiles-ref.LINT.IfChange(mq-attention-key)
export const ATTENTION_KEY = "pjp.mq.attention";
// dotfiles-ref.LINT.ThenChange(win/herdr-app/mods/pjp-sidebar-tabs/main.js:mq-attention-key)

// pjp-attention-tray / pjp-sidebar-tabs と分け合う決定的 MQ スナップショットキー
// dotfiles-ref.LINT.IfChange(mq-snapshot-key)
export const MQ_SNAPSHOT_KEY = "pjp.mq.snapshot";
// dotfiles-ref.LINT.ThenChange(win/herdr-app/mods/pjp-attention-tray/attention.js:mq-snapshot-key, win/herdr-app/mods/pjp-sidebar-tabs/attention.js:mq-snapshot-key)

// idle な repo をまとめる節の key (既定で畳む)
export const IDLE_GROUP = "group:idle";

// 許可する安全な直接操作のみ (submit・cancel は誤操作防止のため含めない)
export const ALLOWED_ACTIONS = new Set(["pause", "resume", "flush", "tick", "prune"]);

// 見る人ごとの字の大きさ (%)。見出しの「− % +」で 10% ずつ、50%〜200% (localStorage の zoom)
export const ZOOM = { min: 50, max: 200, step: 10, def: 100 };

export function readZoom(raw) {
  const n = Number(raw);
  return raw !== null && raw !== "" && Number.isFinite(n) && n >= ZOOM.min && n <= ZOOM.max ? Math.round(n) : ZOOM.def;
}

const BASE = {
  text: { repo: 11.5, badge: 9.5, item: 10.5, sub: 9.5, btn: 9.5 },
  icon: { chevron: 10, pane: 11, status: 10, avatar: 13 },
  row: { repo: 24, item: 19, worker: 20 },
  gap: 5,
};

export function sizes(zoom = ZOOM.def) {
  const k = zoom / 100;
  return {
    k,
    text: Object.fromEntries(Object.entries(BASE.text).map(([n, v]) => [n, v * k])),
    icon: Object.fromEntries(Object.entries(BASE.icon).map(([n, v]) => [n, v * k])),
    row: Object.fromEntries(Object.entries(BASE.row).map(([n, v]) => [n, v * k])),
    gap: BASE.gap * k,
  };
}

const RAIL_CELL = 32;
const PICKED = 1.5;
const MARK = { ansi6: "#22a99a", ansi3: "#e3814f", ansi4: "#5b8def", ansi5: "#8b7cf6", ansi2: "#3fae6a", ansi1: "#d9649a" };

function picked(t) {
  return t.blocked ?? t.ansi1 ?? "#e06c75";
}

function tint(t, alpha) {
  const c = t.accent;
  return typeof c === "string" && /^#[0-9a-f]{6}$/i.test(c) ? c + alpha : t.raised;
}

function find(node, id) {
  if (node?.id === id) return node;
  for (const child of node?.children ?? []) {
    const found = find(child, id);
    if (found) return found;
  }
  return null;
}

const narrow = () => (find(layout(), "sidebar")?.size?.px ?? Infinity) < 160;

const isLive = (x) => (x?.state ?? "live") === "live";
const labelsOf = (x) => x?.labels ?? {};
const wordOf = (x) => (typeof x?.status === "string" ? x.status : (x?.status?.state ?? x?.report?.state ?? null));
const machineOf = (address) => {
  const at = String(address ?? "").lastIndexOf("/");
  return at < 0 ? null : String(address).slice(0, at);
};
const byAddress = (a, b) => {
  const id = (x) => x.address.slice(x.address.lastIndexOf("/") + 1);
  const [p, q] = [id(a), id(b)];
  if (p.length !== q.length) return p.length - q.length;
  return p < q ? -1 : p > q ? 1 : a.address < b.address ? -1 : a.address > b.address ? 1 : 0;
};
const firstLine = (text) =>
  String(text ?? "")
    .split(/\r?\n/)
    .map((s) => s.trim())
    .find(Boolean) ?? "";

const cleanText = (v) => (typeof v === "string" ? v.replace(/[\u0000-\u001f\u007f]+/g, " ").trim() : "");

/**
 * `owner/repo` または `host/owner/repo` 形式の安全な repo slug か検証する (`RepoKey::parse` 準拠)。
 * 空白・制御文字・先頭 `-`・`.`/`..`・許可外文字は拒否する。
 * @param {unknown} slug
 * @returns {boolean}
 */
export function isValidRepoSlug(slug) {
  if (typeof slug !== "string" || !slug || slug !== slug.trim() || slug.startsWith("-")) return false;
  const parts = slug.split("/");
  if (parts.length !== 2 && parts.length !== 3) return false;
  const cleanPart = (s) => s.length >= 1 && s.length <= 100 && s !== "." && s !== ".." && /^[A-Za-z0-9._-]+$/.test(s);
  if (parts.length === 3) {
    const [host, owner, name] = parts;
    const hostOk = cleanPart(host) && host.includes(".") && !host.startsWith(".") && !host.endsWith(".") && !host.includes("..") && !host.includes("_");
    return hostOk && cleanPart(owner) && cleanPart(name);
  }
  return cleanPart(parts[0]) && cleanPart(parts[1]);
}

/**
 * 安全な直接操作の `exec("pjp", argv)` 用引数を組む。許可外の操作や不正な repo slug は null。
 * @param {string} action
 * @param {string} slug
 * @returns {string[] | null}
 */
export function buildActionArgs(action, slug) {
  if (!ALLOWED_ACTIONS.has(action) || !isValidRepoSlug(slug)) return null;
  return ["mq", action, "--repo", slug];
}

/**
 * `t12` または `<machine>/t12` 形式の安全な hc 端末住所か検証する (`is_valid_terminal_addr` 準拠)。
 * 空白・制御文字・先頭 `-`・`.`/`..`・許可外文字は拒否する。
 * @param {unknown} addr
 * @returns {boolean}
 */
export function isValidTerminalAddress(addr) {
  if (typeof addr !== "string" || !addr || addr.length > 128 || addr !== addr.trim() || addr.startsWith("-")) return false;
  const cleanPart = (s) => s.length >= 1 && s !== "." && s !== ".." && !s.startsWith("-") && /^[A-Za-z0-9._-]+$/.test(s);
  const parts = addr.split("/");
  if (parts.length === 1) return cleanPart(parts[0]);
  if (parts.length === 2) return cleanPart(parts[0]) && cleanPart(parts[1]);
  return false;
}

/**
 * 単一 mq-worker 端末を安全に閉じる `exec("pjp", argv)` 用引数を組む。不正な端末住所は null。
 * @param {unknown} addr
 * @returns {string[] | null}
 */
// dotfiles-ref.LINT.IfChange(mq-prune-cli)
export function buildPruneTerminalArgs(addr) {
  if (!isValidTerminalAddress(addr)) return null;
  return ["mq", "prune", "--terminal", addr];
}
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/src/cli.rs:mq-prune-cli)

/**
 * http・https の URL (host のあるもの) ならその字、ほかは null。user@host・空白・制御文字は拒否する。
 * @param {unknown} v
 * @returns {string | null}
 */
export function webUrl(v) {
  if (typeof v !== "string" || /[\u0000-\u001f\u007f]/.test(v)) return null;
  const u = v.trim();
  return /^https?:\/\/[^\s/?#@\\]+(?:[/?#]\S*)?$/i.test(u) ? u : null;
}

/**
 * `pjp mq status --json` の stdout を安全に読む。不正 JSON や形違いは null。
 * @param {unknown} stdout
 * @returns {{ worker: boolean, repos: any[] } | null}
 */
export function parseStatusJson(stdout) {
  if (typeof stdout !== "string" || !stdout.trim()) return null;
  let v;
  try {
    v = JSON.parse(stdout);
  } catch {
    return null;
  }
  if (!v || typeof v !== "object" || Array.isArray(v) || !Array.isArray(v.repos)) return null;
  return { worker: Boolean(v.worker), repos: v.repos };
}

/**
 * `pjp mq status --json` の結果から `pjp.mq.snapshot` 用の決定的スナップショットを抽出する
 * (`pjp-attention-tray/attention.js` の `extractMqSnapshot` と同一契約)。
 * @param {{ repos?: any[] } | null} status
 */
export function extractMqSnapshot(status) {
  const repos = [];
  for (const raw of Array.isArray(status?.repos) ? status.repos : []) {
    if (!raw || typeof raw !== "object") continue;
    const slug = cleanText(raw.repo).replace(/\s+/g, " ").toLowerCase();
    if (!slug) continue;
    const error = cleanText(raw.error).replace(/\s+/g, " ") || null;
    const paused = raw.paused === true;
    const pauseReason = paused ? cleanText(raw.pause_reason).replace(/\s+/g, " ") || null : null;
    const mergeBreaker = cleanText(raw.merge_breaker).replace(/\s+/g, " ") || null;
    const releaseBreaker = cleanText(raw.release_breaker).replace(/\s+/g, " ") || null;

    let workerLease = null;
    const lease = raw.lease && typeof raw.lease === "object" ? raw.lease : null;
    if (lease) {
      const owner = cleanText(lease.owner).replace(/\s+/g, " ");
      const isWorker = Boolean(lease.worker && typeof lease.worker === "object") || owner.startsWith("mq-worker:");
      if (isWorker) {
        const purpose = cleanText(lease.purpose).replace(/\s+/g, " ");
        const terminal = cleanText(lease.worker?.terminal).replace(/\s+/g, " ") || null;
        const actKind =
          raw.lease_activity && typeof raw.lease_activity === "object"
            ? cleanText(raw.lease_activity.kind).replace(/\s+/g, " ") || null
            : null;
        workerLease = { owner, purpose, terminal, activity_kind: actKind };
      }
    }
    if (!error && !paused && !mergeBreaker && !releaseBreaker && !workerLease) continue;
    repos.push({
      repo: slug,
      error,
      paused,
      pause_reason: pauseReason,
      merge_breaker: mergeBreaker,
      release_breaker: releaseBreaker,
      worker_lease: workerLease,
    });
  }
  repos.sort((a, b) => (a.repo < b.repo ? -1 : a.repo > b.repo ? 1 : 0));
  return { repos };
}

export function shortRepoName(slug) {
  const s = String(slug ?? "");
  return s.startsWith("github.com/") ? s.slice("github.com/".length) : s;
}

function hhmm(iso) {
  return typeof iso === "string" && iso.length >= 16 ? iso.slice(11, 16) : "";
}

/**
 * CI チェックサマリ (`checks` オブジェクト) を短い表示に整形する。
 * @param {any} checks
 * @returns {{ kind: "fail" | "pending" | "pass", icon: string, text: string, tip: string } | null}
 */
export function summarizeChecks(checks) {
  if (!checks || typeof checks !== "object") return null;
  const pass = Number(checks.pass) || 0;
  const pending = Number(checks.pending) || 0;
  const fail = Number(checks.fail) || 0;
  if (pass === 0 && pending === 0 && fail === 0) return null;
  const names = (arr) => (Array.isArray(arr) ? arr.filter((s) => typeof s === "string" && s).slice(0, 3) : []);
  if (fail > 0) {
    const failed = names(checks.failed_names);
    const counts = pending > 0 ? `pass ${pass} / pending ${pending} / fail ${fail}` : `pass ${pass} / fail ${fail}`;
    return { kind: "fail", icon: "❌", text: `CI 失敗 (${counts})`, tip: failed.join(", ") };
  }
  if (pending > 0) {
    const running = names(checks.pending_names);
    return { kind: "pending", icon: "⏳", text: `CI 実行中 (pass ${pass} / pending ${pending})`, tip: running.join(", ") };
  }
  return { kind: "pass", icon: "✅", text: `CI 全通過 (${pass})`, tip: "" };
}

function leaseMatchesWorker(lease, w) {
  if (!lease || typeof lease !== "object") return false;
  const owner = cleanText(lease.owner);
  if (owner === `mq-worker:${w.address}`) return true;
  const lw = lease.worker && typeof lease.worker === "object" ? lease.worker : null;
  if (!lw) return false;
  const lt = cleanText(lw.terminal);
  if (lt && lt === w.address) return true;
  const wName = cleanText(w.term?.name);
  const lName = cleanText(lw.name);
  if (wName && lName && lName === wName) return true;
  return false;
}

function classifyWorker(w, hasLease, leaseKnown) {
  const isAlert = w.status === "blocked" || w.status === "error" || Boolean(w.asking);
  const isWorking = w.status === "working";
  const isActive = !leaseKnown || hasLease || isWorking || isAlert;
  const isCompleted = leaseKnown && !isActive;
  const canClose =
    leaseKnown &&
    !hasLease &&
    !isWorking &&
    w.status !== "blocked" &&
    !w.asking &&
    isValidTerminalAddress(w.address);
  return { ...w, hasLease, isAlert, isWorking, isActive, isCompleted, canClose };
}

function repoBadge(r) {
  if (r.error) return { kind: "error", label: "読めない" };
  if (r.paused) return { kind: "paused", label: "停止中" };
  if (r.mergeBreaker || r.releaseBreaker) return { kind: "breaker", label: "遮断器" };
  if (r.lease) return { kind: "running", label: `実行中: ${cleanText(r.lease.purpose) || "lease"}` };
  if (r.releaseActivity) return { kind: "running", label: "進行中: release" };
  if (r.activeWorkers.length > 0) return { kind: "running", label: "ワーカー稼働中" };
  if (r.pendingMerges.length > 0 || r.pendingReleases.length > 0) return { kind: "waiting", label: "待機中" };
  if (r.badLines > 0) return { kind: "warn", label: "警告あり" };
  if (r.completedWorkers.length > 0) return { kind: "leftover", label: `ワーカー残置 ${r.completedWorkers.length}` };
  return { kind: "idle", label: "idle" };
}

const BADGE_RANK = { error: 6, paused: 5, breaker: 5, running: 4, waiting: 3, warn: 2, leftover: 1, idle: 0 };

/**
 * `pjp mq status --json` と herdr-app のライブ状態 (`terminals`・`spaces`・`panes`) を合成した表示モデル。
 * @param {{ worker: boolean, repos: any[] } | null} status
 * @param {any[]} ts terminals()
 * @param {any[]} sp spaces()
 * @param {any[]} ps panes()
 */
export function buildMqModel(status, ts, sp, ps) {
  const allTerms = (Array.isArray(ts) ? ts : []).filter((x) => x && typeof x.address === "string");
  const liveTerms = allTerms.filter(isLive);
  const spaceList = Array.isArray(sp) ? sp : [];
  const spaceById = new Map(spaceList.map((s) => [s.id, s]));
  const tabSpace = new Map();
  for (const s of spaceList) for (const tab of s.tabs ?? []) tabSpace.set(tab.id, s.id);
  const paneList = (Array.isArray(ps) ? ps : []).filter((p) => p && tabSpace.has(p.tab));
  const paneOf = new Map();
  for (const p of paneList) if (p.terminal && !paneOf.has(p.terminal)) paneOf.set(p.terminal, p);

  const spaceOf = (x) => {
    const p = paneOf.get(x.address);
    if (p) return tabSpace.get(p.tab);
    const m = machineOf(x.address);
    const qualify = (id) => (id && m && !String(id).startsWith(`${m}/`) ? `${m}/${id}` : id || null);
    const labeled = qualify(labelsOf(x)["herdr.space"]);
    return labeled && spaceById.has(labeled) ? labeled : null;
  };

  const daemonTerms = liveTerms.filter((x) => labelsOf(x)["pjp.role"] === "mq").sort(byAddress);
  const workerTerms = liveTerms.filter((x) => labelsOf(x)["pjp.role"] === "mq-worker").sort(byAddress);

  const workersByRepo = new Map();
  const orphanWorkers = [];
  for (const x of workerTerms) {
    const p = paneOf.get(x.address) ?? null;
    const sid = spaceOf(x);
    const s = sid ? (spaceById.get(sid) ?? null) : null;
    const rawRepo = cleanText(labelsOf(x)["pjp.mq.repo"]).toLowerCase();
    const asking = cleanText(labelsOf(x)["pjp.asking"]).replace(/\s+/g, " ") || null;
    const program = p?.program ?? x.program ?? null;
    const st = p?.status ?? wordOf(x) ?? "idle";
    const entry = {
      key: `worker:${x.address}`,
      address: x.address,
      term: x,
      pane: p,
      space: s,
      program,
      status: st,
      asking,
      repoSlug: rawRepo,
    };
    if (rawRepo && isValidRepoSlug(rawRepo)) {
      if (!workersByRepo.has(rawRepo)) workersByRepo.set(rawRepo, []);
      workersByRepo.get(rawRepo).push(entry);
    } else {
      orphanWorkers.push(entry);
    }
  }

  const repoMap = new Map();
  const allActiveLeases = [];
  for (const raw of status?.repos ?? []) {
    if (!raw || typeof raw !== "object") continue;
    const slug = cleanText(raw.repo).toLowerCase();
    if (!slug) continue;
    repoMap.set(slug, raw);
    if (raw.lease && typeof raw.lease === "object") allActiveLeases.push(raw.lease);
  }
  // status 未取得または新規起動直後の mq-worker が紐づく repo も必ず出す
  for (const slug of workersByRepo.keys()) {
    if (!repoMap.has(slug)) repoMap.set(slug, { repo: slug });
  }

  const statusKnown = status !== null;
  const classifiedOrphans = orphanWorkers.map((w) =>
    classifyWorker(
      w,
      allActiveLeases.some((l) => leaseMatchesWorker(l, w)),
      statusKnown,
    ),
  );

  const normalized = [];
  for (const [slug, raw] of repoMap.entries()) {
    const rawWorkers = workersByRepo.get(slug) ?? [];
    const error = cleanText(raw.error) || null;
    const paused = raw.paused === true;
    const pauseReason = cleanText(raw.pause_reason) || null;
    const mergeBreaker = cleanText(raw.merge_breaker) || null;
    const releaseBreaker = cleanText(raw.release_breaker) || null;
    const lease = raw.lease && typeof raw.lease === "object" ? raw.lease : null;
    const leaseActivity = raw.lease_activity && typeof raw.lease_activity === "object" ? raw.lease_activity : null;
    const releaseActivity = raw.release_activity && typeof raw.release_activity === "object" ? raw.release_activity : null;
    const pendingMerges = Array.isArray(raw.pending_merges) ? raw.pending_merges : [];
    const pendingReleases = Array.isArray(raw.pending_releases) ? raw.pending_releases : [];
    const waitingReason = cleanText(raw.waiting_reason) || null;
    const viewedAt = hhmm(raw.viewed_at) || null;
    const badLines = Number(raw.bad_lines) > 0 ? Math.floor(Number(raw.bad_lines)) : 0;

    const leaseKnown = statusKnown && !error;
    const workers = rawWorkers.map((w) => classifyWorker(w, leaseMatchesWorker(lease, w), leaseKnown));
    const activeWorkers = workers.filter((w) => w.isActive);
    const completedWorkers = workers.filter((w) => w.isCompleted);
    const closableWorkers = workers.filter((w) => w.canClose);

    const item = {
      key: `repo:${slug}`,
      slug,
      shortName: shortRepoName(slug),
      error,
      paused,
      pauseReason,
      mergeBreaker,
      releaseBreaker,
      lease,
      leaseActivity,
      releaseActivity,
      pendingMerges,
      pendingReleases,
      waitingReason,
      viewedAt,
      badLines,
      workers,
      activeWorkers,
      completedWorkers,
      closableWorkers,
      hasTrainRelease: pendingReleases.some((q) => q?.mode === "train"),
      hasRepoProblem: Boolean(error || paused || mergeBreaker || releaseBreaker),
      hasWorkerAlert: workers.some((w) => w.isAlert),
    };
    item.badge = repoBadge(item);
    item.active =
      item.hasRepoProblem ||
      Boolean(lease || releaseActivity) ||
      pendingMerges.length > 0 ||
      pendingReleases.length > 0 ||
      badLines > 0 ||
      workers.length > 0;
    item.attention = item.hasRepoProblem || item.hasWorkerAlert;
    const validSlug = isValidRepoSlug(slug);
    item.actions = {
      canPause: !error && !paused && validSlug,
      canResume: !error && (paused || Boolean(mergeBreaker || releaseBreaker)) && validSlug,
      canFlush: !error && item.hasTrainRelease && validSlug,
      canTick: !error && validSlug,
      canPrune: !error && closableWorkers.length > 0 && validSlug,
    };
    normalized.push(item);
  }

  const byRepoOrder = (a, b) =>
    Number(b.attention) - Number(a.attention) ||
    (BADGE_RANK[b.badge.kind] ?? 0) - (BADGE_RANK[a.badge.kind] ?? 0) ||
    (a.slug < b.slug ? -1 : a.slug > b.slug ? 1 : 0);

  const activeRepos = normalized.filter((r) => r.active).sort(byRepoOrder);
  const idleRepos = normalized.filter((r) => !r.active).sort((a, b) => (a.slug < b.slug ? -1 : a.slug > b.slug ? 1 : 0));
  const repoProblems = normalized.filter((r) => r.hasRepoProblem).length;
  const daemonRunning = Boolean(status?.worker) || daemonTerms.length > 0;

  return {
    daemonRunning,
    daemonTerm: daemonTerms[0] ?? null,
    activeRepos,
    idleRepos,
    orphanWorkers: classifiedOrphans,
    repoProblems,
  };
}

function progIcon(p, size, color) {
  if (!p?.icon) return null;
  return p.tint ? svg(p.icon).size(size).flex_none().text_color(color) : image(p.icon).w(size).h(size).flex_none();
}

export default class MqSidebar extends View {
  init(_props, cx) {
    try {
      this.opened = JSON.parse(localStorage.getItem("opened") ?? "{}");
    } catch {
      this.opened = {};
    }
    if (!this.opened || typeof this.opened !== "object" || Array.isArray(this.opened)) this.opened = {};
    try {
      this.zoom = readZoom(localStorage.getItem("zoom"));
    } catch {
      this.zoom = ZOOM.def;
    }
    this.status = null;
    this.error = null;
    this.fetchedAt = null;
    this.refreshing = false;
    this.refreshQueued = false;
    this.busyAction = null;
    this.feedback = null;
    this.lastSharedAttention = null;
    this.lastSharedSnapshotSig = null;
    this.keys = new Set();
    this.scroll = ScrollHandle.new();
    if (checking()) return;
    this.refresh(cx);
    cx.timer.every(POLL_EVERY, (cx) => this.refresh(cx));
  }

  isOpen(key, defaultOpen = true) {
    return this.opened[key] ?? defaultOpen;
  }

  toggle(key, open) {
    const kept = {};
    for (const [k, v] of Object.entries(this.opened)) if (this.keys.has(k)) kept[k] = v;
    kept[key] = !open;
    this.opened = kept;
    try {
      localStorage.setItem("opened", JSON.stringify(kept));
    } catch {
      // 残せなくても今の表示は替える
    }
  }

  setZoom(v, cx) {
    this.zoom = Math.min(ZOOM.max, Math.max(ZOOM.min, v));
    try {
      localStorage.setItem("zoom", String(this.zoom));
    } catch {
      // 残せなくても今の表示は替える
    }
    cx?.notify?.();
  }

  publishAttention(count) {
    if (checking()) return;
    const next = Number.isFinite(count) && count > 0 ? Math.floor(count) : 0;
    if (next === this.lastSharedAttention) return;
    this.lastSharedAttention = next;
    try {
      setShared(ATTENTION_KEY, next);
    } catch {
      // 共有できなくても画面表示は継続する
    }
  }

  publishSnapshot(parsed) {
    if (checking()) return;
    const snap = extractMqSnapshot(parsed);
    const sig = JSON.stringify(snap);
    if (sig === this.lastSharedSnapshotSig) return;
    this.lastSharedSnapshotSig = sig;
    try {
      setShared(MQ_SNAPSHOT_KEY, snap);
    } catch {
      // 共有できなくても画面表示は継続する
    }
  }

  refresh(cx) {
    if (checking()) return;
    if (this.refreshing) {
      this.refreshQueued = true;
      return;
    }
    this.refreshing = true;
    cx?.notify?.();
    cx.spawn(async (cx) => {
      try {
        const r = await exec("pjp", ["mq", "status", "--json"], { timeout: STATUS_TIMEOUT });
        if (r && r.code === 0) {
          const parsed = parseStatusJson(r.stdout);
          if (parsed) {
            this.status = parsed;
            this.error = null;
            this.fetchedAt = Date.now();
            const problems = parsed.repos.filter(
              (repo) =>
                repo &&
                typeof repo === "object" &&
                (cleanText(repo.error) || repo.paused === true || cleanText(repo.merge_breaker) || cleanText(repo.release_breaker)),
            ).length;
            this.publishAttention(problems);
            this.publishSnapshot(parsed);
          } else {
            this.error = "pjp mq status --json の出力を JSON として読めない";
          }
        } else {
          const why = firstLine(r?.stderr) || firstLine(r?.stdout) || `終了コード ${r?.code ?? "?"}`;
          this.error = `pjp mq status 失敗: ${why}`;
        }
      } catch (e) {
        this.error = `pjp mq status を実行できない: ${firstLine(e?.message ?? String(e))}`;
      } finally {
        this.refreshing = false;
        cx?.notify?.();
        if (this.refreshQueued) {
          this.refreshQueued = false;
          this.refresh(cx);
        }
      }
    });
  }

  runAction(action, slug, cx) {
    if (checking() || this.busyAction) return;
    const args = buildActionArgs(action, slug);
    if (!args) return;
    this.busyAction = { action, slug };
    this.feedback = null;
    cx?.notify?.();
    cx.spawn(async (cx) => {
      try {
        const r = await exec("pjp", args, { timeout: ACTION_TIMEOUT });
        if (r && r.code === 0) {
          const msg = firstLine(r.stdout) || `${shortRepoName(slug)}: ${action} を実行した`;
          this.feedback = { ok: true, text: msg };
        } else {
          const why = firstLine(r?.stderr) || firstLine(r?.stdout) || `終了コード ${r?.code ?? "?"}`;
          this.feedback = { ok: false, text: `${action} 失敗: ${why}` };
        }
      } catch (e) {
        this.feedback = { ok: false, text: `${action} 実行エラー: ${firstLine(e?.message ?? String(e))}` };
      } finally {
        this.busyAction = null;
        cx?.notify?.();
        this.refresh(cx);
      }
    });
  }

  pruneWorker(addr, cx) {
    if (checking() || this.busyAction) return;
    const args = buildPruneTerminalArgs(addr);
    if (!args) return;
    this.busyAction = { action: "prune-worker", address: addr };
    this.feedback = null;
    cx?.notify?.();
    cx.spawn(async (cx) => {
      try {
        const r = await exec("pjp", args, { timeout: ACTION_TIMEOUT });
        if (r && r.code === 0) {
          const msg = firstLine(r.stdout) || `${addr} を片付けた`;
          this.feedback = { ok: true, text: msg };
        } else {
          const why = firstLine(r?.stderr) || firstLine(r?.stdout) || `終了コード ${r?.code ?? "?"}`;
          this.feedback = { ok: false, text: `片付け失敗 (${addr}): ${why}` };
        }
      } catch (e) {
        this.feedback = { ok: false, text: `片付け実行エラー (${addr}): ${firstLine(e?.message ?? String(e))}` };
      } finally {
        this.busyAction = null;
        cx?.notify?.();
        this.refresh(cx);
      }
    });
  }

  openLink(url, cx) {
    const u = webUrl(url);
    if (!u) {
      this.feedback = { ok: false, text: "開かない (http・https の URL のみ開ける)" };
      cx?.notify?.();
      return;
    }
    try {
      cx.open_url(u);
    } catch (e) {
      this.feedback = { ok: false, text: `URL を開けない: ${firstLine(e?.message ?? String(e))}` };
      cx?.notify?.();
    }
  }

  render(cx) {
    const t = theme();
    const sp = spaces() ?? [];
    const ps = panes() ?? [];
    const ts = terminals() ?? [];
    this.focusedPane = focused()?.pane ?? null;
    const model = buildMqModel(this.status, ts, sp, ps);
    const collapsed = narrow();
    const z = sizes(this.zoom);

    const keys = new Set([IDLE_GROUP]);
    for (const r of [...model.activeRepos, ...model.idleRepos]) keys.add(r.key);
    this.keys = keys;

    if (collapsed) return this.renderRail(t, model);

    const items = [];
    if (this.error) items.push(this.banner(t, z, "mq-error", t.blocked, `⚠ ${this.error}`));
    if (this.feedback) {
      items.push(
        this.banner(
          t,
          z,
          "mq-feedback",
          this.feedback.ok ? (t.ansi2 ?? t.accent) : t.blocked,
          `${this.feedback.ok ? "✓" : "⚠"} ${this.feedback.text}`,
        ),
      );
    }

    if (model.activeRepos.length === 0 && model.orphanWorkers.length === 0 && !this.error) {
      items.push(
        div()
          .id("mq-empty")
          .px(8)
          .py(6)
          .text_size(z.text.item)
          .text_color(t.dim)
          .child(this.status === null && this.refreshing ? "読み込み中…" : "進行中のキューは無い"),
      );
    }

    for (const repo of model.activeRepos) {
      items.push(this.repoSection(repo, true, t, z, cx));
    }

    if (model.orphanWorkers.length > 0) {
      items.push(
        div()
          .id("mq-orphan-workers-head")
          .px(6)
          .pt(6)
          .text_size(z.text.sub)
          .text_color(t.dim)
          .child("repo 未紐づけの mq-worker"),
      );
      for (const w of model.orphanWorkers) items.push(...this.workerRows(w, t, z, cx));
    }

    if (model.idleRepos.length > 0) {
      const idleOpen = this.isOpen(IDLE_GROUP, false);
      items.push(this.idleGroupRow(model.idleRepos.length, idleOpen, t));
      if (idleOpen) {
        for (const repo of model.idleRepos) items.push(this.repoSection(repo, false, t, z, cx));
      }
    }

    return v_flex()
      .id("pjp-mq-sidebar")
      .size_full()
      .min_h(0)
      .bg(t.chrome)
      .text_size(z.text.item)
      .child(this.header(t, model, cx))
      .child(
        v_flex()
          .id("mq-list")
          .flex_1()
          .min_h(0)
          .px(6)
          .pb(12)
          .gap(4)
          .overflow_y_scrollbar()
          .mode("always")
          .track_scroll(this.scroll)
          .children(items),
      );
  }

  header(t, model, cx) {
    const daemonColor = model.daemonRunning ? (t.ansi2 ?? t.done ?? t.accent) : t.dim;
    const daemonTip = model.daemonRunning
      ? `常駐: 稼働中${model.daemonTerm ? ` (${model.daemonTerm.address})` : ""}`
      : "常駐: 停止中 (submit・wait が起こす)";
    const canRefresh = !this.refreshing && !checking();
    return h_flex()
      .id("mq-header")
      .h(26)
      .flex_none()
      .pl(10)
      .pr(8)
      .gap(6)
      .items_center()
      .justify_between()
      .text_size(11)
      .text_color(t.dim)
      .child(
        h_flex()
          .gap(5)
          .items_center()
          .child(div().font_medium().text_color(t.muted).child("MQ"))
          .child(
            div()
              .id("mq-daemon")
              .flex_none()
              .text_size(10)
              .text_color(daemonColor)
              .tooltip(daemonTip)
              .when(Boolean(model.daemonTerm), (el) =>
                el.cursor_pointer().on_click(() => run("terminal.peek", { terminal: model.daemonTerm.address })),
              )
              .child(model.daemonRunning ? "●" : "○"),
          ),
      )
      .child(
        h_flex()
          .gap(4)
          .items_center()
          .child(
            h_flex()
              .id("mq-refresh")
              .flex_none()
              .h(18)
              .min_w(20)
              .px(4)
              .justify_center()
              .items_center()
              .rounded(4)
              .border_1()
              .border_color(t.border)
              .text_size(11)
              .text_color(canRefresh ? t.foreground : t.dim)
              .tooltip(this.refreshing ? "更新中…" : "今すぐ更新 (pjp mq status)")
              .when(canRefresh, (el) =>
                el
                  .cursor_pointer()
                  .hover((s) => s.bg(t.raised))
                  .on_click((_e, c) => this.refresh(c ?? cx)),
              )
              .child(this.refreshing ? "…" : "↻"),
          )
          .child(this.zoomControls(t)),
      );
  }

  zoomControls(t) {
    const z = this.zoom;
    const seg = (id, label, tip, enabled, onClick, color, offColor = t.dim) =>
      h_flex()
        .id(id)
        .flex_none()
        .h(18)
        .min_w(18)
        .px(4)
        .justify_center()
        .items_center()
        .rounded(4)
        .text_size(11)
        .text_color(enabled ? color : offColor)
        .tooltip(tip)
        .when(enabled, (el) => el.cursor_pointer().hover((s) => s.bg(t.raised)).on_click(onClick))
        .child(label);
    const changed = z !== ZOOM.def;
    const step = (dir) => (_e, cx) => this.setZoom(this.zoom + dir * ZOOM.step, cx);
    return h_flex()
      .id("mq-zoom")
      .flex_none()
      .gap(1)
      .p(1)
      .items_center()
      .rounded(5)
      .border_1()
      .border_color(t.border)
      .child(seg("mq-zoom-out", "−", `字を小さく (${ZOOM.min}% まで)`, z > ZOOM.min, step(-1), t.foreground))
      .child(
        seg(
          "mq-zoom-reset",
          `${z}%`,
          changed ? `既定 (${ZOOM.def}%) に戻す` : `字の大きさ (既定 ${ZOOM.def}%)`,
          changed,
          (_e, cx) => this.setZoom(ZOOM.def, cx),
          t.accent,
          t.muted,
        ).min_w(38),
      )
      .child(seg("mq-zoom-in", "+", `字を大きく (${ZOOM.max}% まで)`, z < ZOOM.max, step(1), t.foreground));
  }

  banner(t, z, id, color, text) {
    return div()
      .id(id)
      .px(6)
      .py(4)
      .rounded(5)
      .bg(t.raised)
      .border_1()
      .border_color(color)
      .text_size(z.text.sub)
      .text_color(color)
      .child(text);
  }

  idleGroupRow(count, open, t) {
    return h_flex()
      .id(IDLE_GROUP)
      .px(6)
      .pt(6)
      .h(22)
      .flex_none()
      .gap(5)
      .items_center()
      .text_size(10.5)
      .font_medium()
      .text_color(t.dim)
      .cursor_pointer()
      .hover((s) => s.text_color(t.foreground))
      .on_click((_e, cx) => {
        this.toggle(IDLE_GROUP, open);
        cx.notify();
      })
      .child(svg(`mods/workspace-chrome/chevron-${open ? "down" : "right"}.svg`).size(BASE.icon.chevron).flex_none())
      .child(div().truncate().child("idle"))
      .child(div().flex_none().child(String(count)));
  }

  badgeColor(kind, t) {
    if (kind === "error" || kind === "paused" || kind === "breaker") return t.blocked;
    if (kind === "running") return t.accent ?? t.working;
    if (kind === "waiting" || kind === "warn") return t.ansi3 ?? t.working;
    return t.dim;
  }

  repoSection(repo, defaultOpen, t, z, cx) {
    const open = this.isOpen(repo.key, defaultOpen);
    const bColor = this.badgeColor(repo.badge.kind, t);
    const emphasized = repo.active && repo.badge.kind !== "leftover";
    const headerBg = emphasized ? tint(t, "1f") : t.raised;
    const headerRow = h_flex()
      .id(`repo-head-${repo.slug}`)
      .h(z.row.repo)
      .px(5)
      .gap(z.gap)
      .rounded(5)
      .items_center()
      .bg(headerBg)
      .cursor_pointer()
      .hover((s) => s.bg(emphasized ? tint(t, "33") : t.hover))
      .on_click((_e, c) => {
        this.toggle(repo.key, open);
        (c ?? cx)?.notify?.();
      })
      .child(svg(`mods/workspace-chrome/chevron-${open ? "down" : "right"}.svg`).size(z.icon.chevron).flex_none().text_color(t.dim))
      .child(
        div()
          .flex_1()
          .min_w(0)
          .truncate()
          .text_size(z.text.repo)
          .font_semibold()
          .text_color(emphasized ? t.foreground : t.muted)
          .tooltip(repo.slug)
          .child(repo.shortName),
      )
      .child(
        div()
          .flex_none()
          .px(4 * z.k)
          .rounded(4)
          .text_size(z.text.badge)
          .font_semibold()
          .text_color(bColor)
          .child(`[${repo.badge.label}]`),
      );

    if (!open) return v_flex().id(`repo-${repo.slug}`).child(headerRow);

    const body = [];
    // 安全な直接操作ボタン列 (pause / resume / flush / tick / prune)
    const btns = [];
    if (repo.actions.canPause) btns.push(this.actionBtn("pause", "pause", "キューを一時停止する", repo.slug, t, z, cx));
    if (repo.actions.canResume) btns.push(this.actionBtn("resume", "resume", "停止・遮断器を解除して再開する", repo.slug, t, z, cx));
    if (repo.actions.canFlush) btns.push(this.actionBtn("flush", "flush", "まとめ待ちの release を今すぐ流す", repo.slug, t, z, cx));
    if (repo.actions.canTick) btns.push(this.actionBtn("tick", "tick", "GitHub 状態を今すぐ 1 回見直す", repo.slug, t, z, cx));
    if (repo.actions.canPrune) btns.push(this.actionBtn("prune", "prune", "完了済みワーカーを安全に片付ける", repo.slug, t, z, cx));
    if (btns.length > 0) {
      body.push(h_flex().id(`actions-${repo.slug}`).pl(14).pt(2).gap(4).items_center().children(btns));
    }

    if (repo.error) {
      body.push(div().pl(14).text_size(z.text.sub).text_color(t.blocked).child(`✖ 読めない: ${repo.error}`));
    }
    if (repo.paused) {
      body.push(
        div()
          .pl(14)
          .text_size(z.text.sub)
          .text_color(t.blocked)
          .child(`⏸ 停止中${repo.pauseReason ? `: ${repo.pauseReason}` : ""}`),
      );
    }
    if (repo.mergeBreaker) {
      body.push(div().pl(14).text_size(z.text.sub).text_color(t.blocked).child(`⚠ merge 遮断器: ${repo.mergeBreaker}`));
    }
    if (repo.releaseBreaker) {
      body.push(div().pl(14).text_size(z.text.sub).text_color(t.blocked).child(`⚠ release 遮断器: ${repo.releaseBreaker}`));
    }
    if (repo.badLines > 0) {
      body.push(div().pl(14).text_size(z.text.sub).text_color(t.ansi3 ?? t.working).child(`⚠ 読めない行 ${repo.badLines} 件`));
    }

    // 進行中の占有札・release_activity
    if (repo.lease) {
      body.push(this.leaseBlock(repo.slug, repo.lease, repo.leaseActivity, t, z, cx));
    } else if (repo.releaseActivity) {
      body.push(this.activityBlock(repo.slug, "▶ 進行中 release", repo.releaseActivity, t, z, cx));
    }

    // merge 待ち PR 一覧
    for (const m of repo.pendingMerges) {
      body.push(this.mergeRow(repo.slug, m, t, z, cx));
    }

    // release 待ち依頼一覧
    for (const q of repo.pendingReleases) {
      body.push(this.releaseRow(repo.slug, q, t, z, cx));
    }

    if (repo.waitingReason) {
      body.push(
        div()
          .pl(14)
          .text_size(z.text.sub)
          .text_color(t.dim)
          .child(`待ち: ${repo.waitingReason}${repo.viewedAt ? ` (${repo.viewedAt})` : ""}`),
      );
    }

    // 配下の release 専用ワーカー (mq-worker)
    for (const w of repo.workers) {
      body.push(...this.workerRows(w, t, z, cx));
    }

    return v_flex().id(`repo-${repo.slug}`).gap(2).child(headerRow).children(body);
  }

  actionBtn(action, label, tip, slug, t, z, cx) {
    const runningHere = this.busyAction?.action === action && this.busyAction?.slug === slug;
    const disabled = Boolean(this.busyAction) || checking();
    return h_flex()
      .id(`act-${action}-${slug}`)
      .flex_none()
      .px(5 * z.k)
      .py(1)
      .rounded(4)
      .border_1()
      .border_color(t.border)
      .text_size(z.text.btn)
      .text_color(disabled ? t.dim : t.foreground)
      .tooltip(tip)
      .when(!disabled, (el) =>
        el
          .cursor_pointer()
          .hover((s) => s.bg(t.hover))
          .on_click((_e, c) => this.runAction(action, slug, c ?? cx)),
      )
      .child(runningHere ? `${label}…` : label);
  }

  leaseBlock(slug, lease, activity, t, z, cx) {
    const purpose = cleanText(lease.purpose) || "lease";
    const owner = cleanText(lease.owner) || "-";
    const until = hhmm(lease.expires_at);
    const title = `▶ 実行中 ${purpose} (${owner}${until ? `・${until} まで` : ""})`;
    if (activity) return this.activityBlock(slug, title, activity, t, z, cx);
    return v_flex()
      .pl(14)
      .gap(1)
      .child(div().text_size(z.text.item).text_color(t.accent ?? t.foreground).truncate().child(title))
      .when(Boolean(cleanText(lease.reason)), (el) =>
        el.child(div().pl(8).text_size(z.text.sub).text_color(t.muted).truncate().child(cleanText(lease.reason))),
      );
  }

  activityBlock(slug, heading, act, t, z, cx) {
    const prNum = typeof act.pr === "number" ? act.pr : null;
    const title = cleanText(act.title);
    const summary = cleanText(act.summary);
    const url = webUrl(act.url);
    const ci = summarizeChecks(act.checks);
    const detail = prNum ? `#${prNum}${title ? ` ${title}` : ""}` : summary;
    return v_flex()
      .pl(14)
      .gap(1)
      .child(div().text_size(z.text.item).text_color(t.accent ?? t.foreground).truncate().child(heading))
      .when(Boolean(detail), (el) => el.child(this.linkLine(`act-link-${slug}-${prNum ?? "x"}`, detail, url, t, z, cx)))
      .when(Boolean(ci), (el) =>
        el.child(
          div()
            .pl(8)
            .text_size(z.text.sub)
            .text_color(ci.kind === "fail" ? t.blocked : ci.kind === "pass" ? (t.ansi2 ?? t.muted) : t.muted)
            .when(Boolean(ci.tip), (e) => e.tooltip(ci.tip))
            .truncate()
            .child(`${ci.icon} ${ci.text}`),
        ),
      );
  }

  mergeRow(slug, m, t, z, cx) {
    const pr = m.pr;
    const title = cleanText(m.title);
    const url = webUrl(m.url);
    const ci = summarizeChecks(m.checks);
    const state = cleanText(m.state);
    const icon = ci?.icon ?? (state === "進められる" ? "✅" : "○");
    const label = `${icon} merge #${pr}${title ? ` ${title}` : ""}`;
    const sub = [ci?.text, state].filter(Boolean).join(" · ");
    return v_flex()
      .id(`merge-${slug}-${pr}`)
      .pl(14)
      .gap(1)
      .child(this.linkLine(`pr-${slug}-${pr}`, label, url, t, z, cx))
      .when(Boolean(sub), (el) =>
        el.child(
          div()
            .pl(8)
            .text_size(z.text.sub)
            .text_color(ci?.kind === "fail" ? t.blocked : t.dim)
            .when(Boolean(ci?.tip), (e) => e.tooltip(ci.tip))
            .truncate()
            .child(sub),
        ),
      );
  }

  releaseRow(slug, q, t, z, cx) {
    const reqs = Array.isArray(q.requires) ? q.requires.map((n) => `#${n}`).join("・") : "";
    const mode = q.mode === "now" ? "単独" : "まとめる";
    const state = cleanText(q.state);
    const links = Array.isArray(q.require_prs) ? q.require_prs : [];
    const firstUrl = links.length === 1 ? webUrl(links[0]?.url) : null;
    const label = `⏳ release ${reqs} [${mode}]`;
    return v_flex()
      .id(`release-${slug}-${cleanText(q.intent_id) || reqs}`)
      .pl(14)
      .gap(1)
      .child(this.linkLine(`rel-${slug}-${cleanText(q.intent_id) || "x"}`, label, firstUrl, t, z, cx))
      .when(Boolean(state), (el) => el.child(div().pl(8).text_size(z.text.sub).text_color(t.dim).truncate().child(state)));
  }

  linkLine(id, label, url, t, z, cx) {
    return div()
      .id(id)
      .text_size(z.text.item)
      .truncate()
      .text_color(url ? t.foreground : t.muted)
      .when(Boolean(url), (el) =>
        el
          .cursor_pointer()
          .tooltip(`${label}\n${url}`)
          .hover((s) => s.text_color(t.accent ?? t.foreground))
          .on_click((_e, c) => this.openLink(url, c ?? cx)),
      )
      .child(label);
  }

  avatar(s, size, t) {
    const color = (shared("space.colors") ?? {})[s.id] ?? "ansi6";
    const fill = color.startsWith("#") ? color : (MARK[color] ?? t[color] ?? t.accent);
    return h_flex()
      .size(size)
      .flex_none()
      .rounded(4)
      .bg(fill)
      .items_center()
      .justify_center()
      .text_size(size * 0.58)
      .font_bold()
      .text_color("#ffffff")
      .child([...String(s.name ?? "")][0]?.toUpperCase() ?? "M");
  }

  closeWorkerBtn(w, t, z, cx) {
    const runningHere = this.busyAction?.action === "prune-worker" && this.busyAction?.address === w.address;
    const disabled = Boolean(this.busyAction) || checking();
    return h_flex()
      .id(`worker-close-${w.address}`)
      .flex_none()
      .size(16 * z.k)
      .justify_center()
      .items_center()
      .rounded(4)
      .text_size(z.text.btn)
      .text_color(disabled ? t.dim : t.muted)
      .tooltip(runningHere ? "片付け中…" : "このワーカーと空 space を安全に閉じる (pjp mq prune)")
      .when(!disabled, (el) =>
        el
          .cursor_pointer()
          .hover((s) => s.bg(t.raised).text_color(t.blocked))
          .on_click((_e, c) => {
            (c ?? cx)?.stop_propagation?.();
            this.pruneWorker(w.address, c ?? cx);
          }),
      )
      .child(runningHere ? "…" : "×");
  }

  workerRows(w, t, z, cx) {
    const out = [];
    const badgeWord = w.asking ? "asking" : w.isCompleted ? "completed" : w.status;
    if (w.space) {
      const s = w.space;
      out.push(
        h_flex()
          .id(`worker-space-${s.id}`)
          .pl(14)
          .pr(4)
          .h(z.row.worker)
          .gap(z.gap)
          .rounded(5)
          .items_center()
          .cursor_pointer()
          .when(Boolean(s.active), (el) => el.bg(t.selected).border(PICKED).border_color(picked(t)))
          .when(!s.active, (el) => el.hover((st) => st.bg(t.hover)))
          .tooltip(`${s.name} (${w.address})${w.isCompleted ? " · 完了済み" : ""}`)
          .on_click(() => run("space.select", { id: s.id }))
          .child(this.avatar(s, z.icon.avatar, t))
          .child(
            div()
              .flex_1()
              .min_w(0)
              .truncate()
              .text_size(z.text.item)
              .text_color(w.isCompleted ? t.muted : t.foreground)
              .child(s.name),
          ),
      );
    }
    if (w.pane) {
      const p = w.pane;
      const focusedHere = p.pane === this.focusedPane;
      const name = w.term?.name || w.program?.name || p.title || w.address;
      const textColor = w.isCompleted ? (p.focused ? t.muted : t.dim) : p.focused ? t.foreground : t.muted;
      out.push(
        h_flex()
          .id(`worker-pane-${p.pane}`)
          .pl(w.space ? 24 : 14)
          .pr(4)
          .h(z.row.worker)
          .gap(z.gap)
          .rounded(5)
          .items_center()
          .cursor_pointer()
          .when(Boolean(p.focused), (el) => el.bg(t.raised))
          .when(focusedHere, (el) => el.border(PICKED).border_color(picked(t)))
          .hover((st) => st.bg(t.hover))
          .tooltip(
            [name, w.address, w.program?.name, p.cwd, w.isCompleted ? "完了済み (占有札なし)" : null, w.asking ? `問い: ${w.asking}` : null]
              .filter(Boolean)
              .join(" · "),
          )
          .on_click(() => run("pane.focus", { pane: p.pane }))
          .child(
            progIcon(w.program, z.icon.pane, w.isCompleted ? t.dim : t.foreground) ??
              svg("mods/workspace-chrome/terminal.svg").size(z.icon.pane).flex_none().text_color(t.dim),
          )
          .child(div().flex_1().min_w(0).truncate().text_size(z.text.item).text_color(textColor).child(name))
          .child(this.statusBadge(t, badgeWord, false, z.k))
          .when(w.canClose, (el) => el.child(this.closeWorkerBtn(w, t, z, cx))),
      );
    } else {
      const name = w.term?.name || w.program?.name || w.address;
      out.push(
        h_flex()
          .id(`worker-term-${w.address}`)
          .pl(w.space ? 24 : 14)
          .pr(4)
          .h(z.row.worker)
          .gap(z.gap)
          .rounded(5)
          .items_center()
          .cursor_pointer()
          .hover((st) => st.bg(t.hover))
          .tooltip(
            [name, w.address, w.program?.name, w.isCompleted ? "完了済み (占有札なし)" : null, w.asking ? `問い: ${w.asking}` : null]
              .filter(Boolean)
              .join(" · "),
          )
          .on_click(() => run("terminal.peek", { terminal: w.address }))
          .child(
            progIcon(w.program, z.icon.pane, w.isCompleted ? t.dim : t.foreground) ??
              svg("mods/workspace-chrome/terminal.svg").size(z.icon.pane).flex_none().text_color(t.dim),
          )
          .child(div().flex_1().min_w(0).truncate().text_size(z.text.item).text_color(w.isCompleted ? t.dim : t.muted).child(name))
          .child(this.statusBadge(t, badgeWord, false, z.k))
          .when(w.canClose, (el) => el.child(this.closeWorkerBtn(w, t, z, cx))),
      );
    }
    if (w.asking) {
      out.push(
        div()
          .id(`worker-asking-${w.address}`)
          .pl(w.space ? 36 : 24)
          .pr(4)
          .truncate()
          .text_size(z.text.sub)
          .text_color(t.blocked)
          .tooltip(w.asking)
          .child(`❓ ${w.asking}`),
      );
    }
    return out;
  }

  renderRail(t, model) {
    const cell = (el) => h_flex().flex_none().justify_center().child(el);
    const items = [
      cell(
        h_flex()
          .id("mq-rail-daemon")
          .w(RAIL_CELL)
          .h(20)
          .items_center()
          .justify_center()
          .text_size(10)
          .text_color(model.daemonRunning ? (t.ansi2 ?? t.accent) : t.dim)
          .tooltip(model.daemonRunning ? "MQ 常駐: 稼働中" : "MQ 常駐: 停止中")
          .child(model.daemonRunning ? "●" : "○"),
      ),
    ];
    for (const repo of model.activeRepos) {
      const firstSpace = repo.workers.find((w) => w.space)?.space ?? null;
      const bColor = this.badgeColor(repo.badge.kind, t);
      const initial = [...repo.shortName.split("/").pop()][0]?.toUpperCase() ?? "M";
      items.push(
        cell(
          h_flex()
            .id(`rail-repo-${repo.slug}`)
            .w(RAIL_CELL)
            .h(26)
            .rounded(6)
            .items_center()
            .justify_center()
            .when(Boolean(firstSpace), (el) =>
              el
                .cursor_pointer()
                .hover((s) => s.bg(t.hover))
                .on_click(() => run("space.select", { id: firstSpace.id })),
            )
            .tooltip(`${repo.shortName} [${repo.badge.label}]`)
            .child(
              h_flex()
                .size(16)
                .rounded(4)
                .bg(bColor)
                .items_center()
                .justify_center()
                .text_size(9.5)
                .font_bold()
                .text_color("#ffffff")
                .child(initial),
            ),
        ),
      );
      for (const w of repo.workers) items.push(this.railWorker(w, t));
    }
    for (const w of model.orphanWorkers) items.push(this.railWorker(w, t));

    return v_flex()
      .id("pjp-mq-sidebar")
      .size_full()
      .min_h(0)
      .bg(t.chrome)
      .child(v_flex().id("mq-list").flex_1().min_h(0).pb(12).overflow_y_scrollbar().mode("always").track_scroll(this.scroll).children(items));
  }

  railWorker(w, t) {
    const p = w.pane;
    const focusedHere = Boolean(p && p.pane === this.focusedPane);
    const badgeWord = w.asking ? "asking" : w.isCompleted ? "completed" : w.status;
    return h_flex()
      .flex_none()
      .justify_center()
      .child(
        h_flex()
          .id(p ? `rail-pane-${p.pane}` : `rail-term-${w.address}`)
          .w(RAIL_CELL)
          .h(22)
          .rounded(6)
          .items_center()
          .justify_center()
          .cursor_pointer()
          .when(Boolean(p?.focused), (el) => el.bg(t.raised))
          .when(focusedHere, (el) => el.border(PICKED).border_color(picked(t)))
          .hover((s) => s.bg(t.hover))
          .tooltip(`${w.term?.name || w.address} (${w.asking ? `問い: ${w.asking}` : w.isCompleted ? "完了済み" : w.status})`)
          .on_click(() => (p ? run("pane.focus", { pane: p.pane }) : run("terminal.peek", { terminal: w.address })))
          .child(this.statusBadge(t, badgeWord, true, 1)),
      );
  }

  statusBadge(t, word, compact = false, f = 1) {
    if (word === "completed") {
      if (compact) return div().size(7 * f).mx(3 * f).flex_none().rounded(4 * f).border(1 * f).border_color(t.dim);
      return div()
        .flex_none()
        .px(4 * f)
        .h(14 * f)
        .rounded(4 * f)
        .border_1()
        .border_color(t.border)
        .text_size(9 * f)
        .text_color(t.dim)
        .flex()
        .items_center()
        .child("完了");
    }
    const st = word === "error" || word === "asking" ? "blocked" : word;
    const color = t[st] ?? t.dim;
    if (st === "working") return svg("mods/workspace-chrome/spinner.svg").size(BASE.icon.status * f).mx(f).flex_none().text_color(t.working).spin(900);
    if (st === "blocked" && compact) {
      return div().size(14).flex_none().rounded(4).bg(t.blocked + "26").text_size(10.5).font_bold().text_color(t.blocked).flex().items_center().justify_center().child(word === "asking" ? "?" : "!");
    }
    if (st === "blocked") {
      return div()
        .flex_none()
        .px(5 * f)
        .h(15 * f)
        .rounded(4 * f)
        .bg(t.blocked + "26")
        .text_size(9.5 * f)
        .font_semibold()
        .text_color(t.blocked)
        .flex()
        .items_center()
        .child(word === "error" ? "Error" : word === "asking" ? "❓ 判断待ち" : "Needs you");
    }
    if (st === "idle") return div().size(7 * f).mx(3 * f).flex_none().rounded(4 * f).border(1.5 * f).border_color(t.idle ?? t.dim);
    return div().size(7 * f).mx(3 * f).flex_none().rounded(4 * f).bg(st === "done" ? color : t.dim + "00");
  }
}
