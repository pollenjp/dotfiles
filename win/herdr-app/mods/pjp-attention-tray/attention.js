// attention.js: herdr-app の全サイドバー共通「要判断」トレイ (pjp-attention-tray) と、表示制御を担う
// pjp-sidebar-tabs で共有する純粋な検知・優先度付け・重複排除・ジャンプ先決定・レイアウト伸縮計算。
// gpui-kit / herdr を import しない素の関数だけを置く。
//
// 同じ中身のファイルが 2 つある:
//   - win/herdr-app/mods/pjp-attention-tray/attention.js (正本)
//   - win/herdr-app/mods/pjp-sidebar-tabs/attention.js   (写し)
// herdr-app は mod フォルダ外の import を許さないため写しを置く。直すときは正本を直して写しへコピーし、
// 一致は win/herdr-app/pjp-attention-tray.test.mjs と win/runner の試験で検証する。

// layout pjp-main の sidebar に配置するブロック ID
// dotfiles-ref.LINT.IfChange(attention-node-id)
export const ATTENTION_NODE_ID = "sidebar-attention";
// dotfiles-ref.LINT.ThenChange(win/runner/src/steps/herdr_app_pjp_spaces.rs:attention-node-id, nix/scripts/bootstrap-herdr-app.sh:attention-node-id)

// pjp-mq-sidebar・pjp-sidebar-tabs・pjp-attention-tray で共有する決定的 MQ 状態スナップショットの shared キー。
// タイムスタンプを含めず、異常またはアクティブな release worker lease のある repo だけをソートして保持する
// (変化がないポーリングで shared.json への書込・不要な再描画を起こさないため)。
// dotfiles-ref.LINT.IfChange(mq-snapshot-key)
export const MQ_SNAPSHOT_KEY = "pjp.mq.snapshot";
// dotfiles-ref.LINT.ThenChange(win/herdr-app/mods/pjp-mq-sidebar/main.js:mq-snapshot-key)

// mq-worker が creating_bump_pr の占有札を持ったまま done/idle で滞留したとみなす猶予 (ms)。
// 正常に版上げ PR を作成・push した直後、pjp mq work (15 秒周期) が GitHub を確認して札を外すまでの
// 過渡期での誤検知を避けるため 45 秒 (3 周期分) を設ける。
export const STALL_GRACE_MS = 45_000;

// ユーザーがドラッグで変更したトレイ全体高さ (論理 px) と 2 ブロック時の MQ 占有率 (0..1) を共有・永続化する shared キー。
// null / 未設定のときは件数ベースの自動高さ・既定比率を使う。
export const TRAY_HEIGHT_KEY = "pjp.attention.height";
export const TRAY_MQ_RATIO_KEY = "pjp.attention.mqRatio";

// 展開時トレイの寸法 (論理 px)。
// 単一ブロック時は 1 件 68px〜4 件 176px、5 件以上は 184px で頭打ちにして内部スクロールさせる。
// 2 ブロック同時表示時は 2 件 (1+1) 138px〜上限 282px (MQ 3 行 + 会話 3 行がちょうど収まる) で自動伸縮する。
export const TRAY_TOP_HANDLE_PX = 6; // 上端リサイズハンドル (上枠 1px を含む)
export const TRAY_HEADER_PX = 24;
export const TRAY_SPLIT_HANDLE_PX = 8; // MQ / 会話ブロック間の比率リサイズハンドル
export const TRAY_LIST_PAD_Y = 2; // 各リストの上下余白 (上下計 4px)
export const TRAY_CHROME_PX = TRAY_TOP_HANDLE_PX + TRAY_LIST_PAD_Y * 2; // 10 (単一ブロック時のヘッダー外固定高)
export const TRAY_ROW_PX = 34;
export const TRAY_ROW_GAP_PX = 2;
export const TRAY_MIN_LIST_PX = TRAY_LIST_PAD_Y * 2 + TRAY_ROW_PX; // 38 (各ブロック最低 1 行分)
export const TRAY_SINGLE_FIXED_PX = TRAY_TOP_HANDLE_PX + TRAY_HEADER_PX; // 30
export const TRAY_SPLIT_FIXED_PX = TRAY_TOP_HANDLE_PX + TRAY_HEADER_PX + TRAY_SPLIT_HANDLE_PX + TRAY_HEADER_PX; // 62
export const TRAY_SINGLE_MIN_PX = TRAY_SINGLE_FIXED_PX + TRAY_MIN_LIST_PX; // 68
export const TRAY_SPLIT_MIN_PX = TRAY_SPLIT_FIXED_PX + TRAY_MIN_LIST_PX * 2; // 138
export const TRAY_MAX_PX = 184;
export const TRAY_SPLIT_MAX_PX = 282;
export const TRAY_MANUAL_MAX_PX = 640; // ユーザー手動リサイズ時の絶対上限
export const TRAY_MIN_ABOVE_PX = 160; // 上端ドラッグ時にトレイ上側 (sidebar-top + sidebar-lists) へ最低限残す高さ
export const DEFAULT_MQ_RATIO = 0.5;
// rail (幅 160px 未満) 時のコンパクトバッジ高さ (px)
export const TRAY_RAIL_PX = 36;

// 既定の sidebar-lists stack ID
export const DEFAULT_STACK_ID = "sidebar-lists";

// 優先度 (小さいほど上)
export const PRIORITY = {
  asking: 1,
  error: 2,
  blocked: 3,
  mqAction: 4,
  mqRepo: 5,
  mqStalled: 6,
};

const WORKER_LEASE_PREFIX = "mq-worker:";
const MQ_WORKER_ROLE = "mq-worker";
const MQ_LABEL = "pjp.mq";
const MQ_STATES = new Set(["waiting", "running", "action"]);

export const isLive = (x) => (x?.state ?? "live") === "live";
export const labelsOf = (x) => x?.labels ?? {};
export const wordOf = (x) => (typeof x?.status === "string" ? x.status : (x?.status?.state ?? x?.report?.state ?? null));
export const machineOf = (address) => {
  const at = String(address ?? "").lastIndexOf("/");
  return at < 0 ? null : String(address).slice(0, at);
};

export function cleanOneLine(v) {
  return typeof v === "string" ? v.replace(/[\u0000-\u001f\u007f]+/g, " ").replace(/\s+/g, " ").trim() : "";
}

export function shortRepoName(slug) {
  const s = String(slug ?? "");
  return s.startsWith("github.com/") ? s.slice("github.com/".length) : s;
}

export const byAddress = (a, b) => {
  const id = (x) => String(x ?? "").slice(String(x ?? "").lastIndexOf("/") + 1);
  const [p, q] = [id(a), id(b)];
  if (p.length !== q.length) return p.length - q.length;
  return p < q ? -1 : p > q ? 1 : a < b ? -1 : a > b ? 1 : 0;
};

/**
 * 端末の `pjp.mq` ラベル JSON を安全に読む。不正 JSON・空・未知 state は null。
 * @param {any} x
 * @returns {{ state: "waiting" | "running" | "action", count: number, text: string } | null}
 */
export function parseMqLabel(x) {
  const raw = labelsOf(x)[MQ_LABEL];
  if (typeof raw !== "string" || raw.trim() === "") return null;
  let v;
  try {
    v = JSON.parse(raw);
  } catch {
    return null;
  }
  if (!v || typeof v !== "object" || Array.isArray(v) || !MQ_STATES.has(v.state)) return null;
  const count = typeof v.count === "number" && Number.isFinite(v.count) && v.count > 0 ? Math.floor(v.count) : 0;
  const text = cleanOneLine(v.text);
  return { state: v.state, count, text };
}

/**
 * `pjp mq status --json` の stdout を安全に読む。不正 JSON や形違いは null。
 * @param {unknown} stdout
 * @returns {{ worker: boolean, repos: any[] } | null}
 */
export function parseMqStatusJson(stdout) {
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
 * `pjp mq status --json` の結果から、`shared("pjp.mq.snapshot")` へ書く決定的なコンパクト表現を作る。
 * タイムスタンプ等の毎回変わる欄を一切含めず、要対応異常またはアクティブな release worker lease を持つ
 * repo のみを slug 昇順で残す。
 * @param {{ repos?: any[] } | null} status
 * @returns {{ repos: {
 *   repo: string,
 *   error: string | null,
 *   paused: boolean,
 *   pause_reason: string | null,
 *   merge_breaker: string | null,
 *   release_breaker: string | null,
 *   worker_lease: { owner: string, purpose: string, terminal: string | null, activity_kind: string | null } | null,
 * }[] }}
 */
export function extractMqSnapshot(status) {
  const repos = [];
  for (const raw of Array.isArray(status?.repos) ? status.repos : []) {
    if (!raw || typeof raw !== "object") continue;
    const slug = cleanOneLine(raw.repo).toLowerCase();
    if (!slug) continue;
    const error = cleanOneLine(raw.error) || null;
    const paused = raw.paused === true;
    const pauseReason = paused ? cleanOneLine(raw.pause_reason) || null : null;
    const mergeBreaker = cleanOneLine(raw.merge_breaker) || null;
    const releaseBreaker = cleanOneLine(raw.release_breaker) || null;

    let workerLease = null;
    const lease = raw.lease && typeof raw.lease === "object" ? raw.lease : null;
    if (lease) {
      const owner = cleanOneLine(lease.owner);
      const isWorker = Boolean(lease.worker && typeof lease.worker === "object") || owner.startsWith(WORKER_LEASE_PREFIX);
      if (isWorker) {
        const purpose = cleanOneLine(lease.purpose);
        const terminal = cleanOneLine(lease.worker?.terminal) || null;
        const actKind =
          raw.lease_activity && typeof raw.lease_activity === "object"
            ? cleanOneLine(raw.lease_activity.kind) || null
            : null;
        workerLease = {
          owner,
          purpose,
          terminal,
          activity_kind: actKind,
        };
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

/**
 * `extractMqSnapshot` が返したスナップショットから repo 側の異常件数 (error・paused・遮断器) を数える。
 * @param {any} snapshot
 * @returns {number}
 */
export function countSnapshotProblems(snapshot) {
  const repos = Array.isArray(snapshot?.repos) ? snapshot.repos : [];
  let n = 0;
  for (const r of repos) {
    if (r && (r.error || r.paused === true || r.merge_breaker || r.release_breaker)) n += 1;
  }
  return n;
}

/**
 * `worker_lease` が指定端末 `address` に紐づくか (spawning 中は false)。
 * 端末 ID で厳密一致させることで、過去に終了して片付け待ちの旧ワーカー端末を誤検知しない。
 * @param {{ owner?: string, purpose?: string, terminal?: string | null, activity_kind?: string | null } | null} wl
 * @param {string} address
 * @returns {boolean}
 */
export function workerLeaseMatchesTerminal(wl, address) {
  if (!wl || !address) return false;
  if (wl.purpose !== "release") return false;
  if (wl.owner === `${WORKER_LEASE_PREFIX}spawning`) return false;
  if (wl.terminal) return wl.terminal === address;
  return wl.owner === `${WORKER_LEASE_PREFIX}${address}`;
}

/**
 * `worker_lease` が「版上げ PR 未作成で作業中 (`creating_bump_pr` または view 未更新の null)」か。
 * PR 作成済み (`bump_pr` / `merged_bump_pr` / `workflow`) は false。
 * @param {{ activity_kind?: string | null } | null} wl
 * @returns {boolean}
 */
export function isCreatingBumpPrLease(wl) {
  if (!wl) return false;
  return wl.activity_kind === null || wl.activity_kind === undefined || wl.activity_kind === "creating_bump_pr";
}

function findWorkerLeaseForTerminal(mqRepos, address) {
  for (const r of mqRepos) {
    if (r?.worker_lease && workerLeaseMatchesTerminal(r.worker_lease, address)) {
      return { repo: r, lease: r.worker_lease };
    }
  }
  return null;
}

/**
 * フォールバック検知 (mq-worker の done/idle 滞留) の初回観測時刻マップを最新化する純関数。
 * `AgentInfo.since` が取れない端末 (リモート旧 core 等) のために初回観測時刻を保持し、
 * working に戻った端末や lease が外れた端末は即座にマップから消す。
 *
 * @param {Map<string, number> | null | undefined} prevMap
 * @param {{ terminals?: any[], panes?: any[], agents?: any[], mqSnapshot?: any, now?: number, stallGraceMs?: number }} ctx
 * @returns {{ nextMap: Map<string, number>, hasPendingGrace: boolean }}
 */
export function syncIdleTracker(prevMap, { terminals = [], panes = [], agents = [], mqSnapshot = null, now = Date.now(), stallGraceMs = STALL_GRACE_MS } = {}) {
  const nextMap = new Map();
  let hasPendingGrace = false;
  const mqRepos = Array.isArray(mqSnapshot?.repos) ? mqSnapshot.repos : [];
  if (mqRepos.length === 0) return { nextMap, hasPendingGrace };

  const paneByTerm = new Map();
  for (const p of Array.isArray(panes) ? panes : []) {
    if (p?.terminal && !paneByTerm.has(p.terminal)) paneByTerm.set(p.terminal, p);
  }
  const agentByAddr = new Map();
  for (const a of Array.isArray(agents) ? agents : []) {
    if (a?.address && !agentByAddr.has(a.address)) agentByAddr.set(a.address, a);
  }

  for (const x of Array.isArray(terminals) ? terminals : []) {
    if (!x || typeof x.address !== "string" || !isLive(x)) continue;
    const labels = labelsOf(x);
    if (labels["pjp.role"] !== MQ_WORKER_ROLE) continue;
    if (cleanOneLine(labels["pjp.asking"]) || cleanOneLine(labels["pjp.finished"])) continue;
    const st = paneByTerm.get(x.address)?.status ?? agentByAddr.get(x.address)?.status ?? wordOf(x) ?? null;
    if (st !== "done" && st !== "idle") continue;
    const matched = findWorkerLeaseForTerminal(mqRepos, x.address);
    if (!matched || !isCreatingBumpPrLease(matched.lease)) continue;

    const agentSince = agentByAddr.get(x.address)?.since;
    const validSince = typeof agentSince === "number" && Number.isFinite(agentSince) && agentSince > 0 && agentSince <= now ? agentSince : null;
    const observedAt = validSince ?? prevMap?.get(x.address) ?? now;
    nextMap.set(x.address, observedAt);
    if (now - observedAt < stallGraceMs) hasPendingGrace = true;
  }
  return { nextMap, hasPendingGrace };
}

/**
 * 全会話横断の「要判断」項目一覧を優先度順・重複排除済みで組み立てる。
 *
 * 優先度:
 *   1. `pjp.asking` ラベルあり (同一端末の blocked/error/pjp.mq action は 1 行に統合)
 *   2. 端末/agent の `error`
 *   3. 端末/agent の `blocked`
 *   4. 端末の `pjp.mq` (`state === "action"`)
 *   5. `pjp mq status --json` の repo 異常 (`error` / `release_breaker` / `merge_breaker` / `paused`)
 *   6. `mq-worker` 判断待ちフォールバック (`creating_bump_pr` lease 保持のまま `done`/`idle` で猶予超過)
 *
 * @param {{
 *   terminals?: any[],
 *   spaces?: any[],
 *   panes?: any[],
 *   agents?: any[],
 *   mqSnapshot?: any,
 *   idleSinceMap?: Map<string, number>,
 *   now?: number,
 *   stallGraceMs?: number,
 * }} input
 * @returns {{
 *   key: string,
 *   kind: "asking" | "error" | "blocked" | "mq-action" | "mq-repo" | "mq-stalled",
 *   isMq: boolean,
 *   group: "mq" | "other",
 *   priority: number,
 *   badge: string,
 *   icon: string,
 *   target: string,
 *   summary: string,
 *   tooltip: string,
 *   action: "pane" | "peek" | "mq-tab",
 *   spaceId: string | null,
 *   paneId: string | null,
 *   terminal: string | null,
 *   repoSlug: string | null,
 *   fallbackWorker?: { spaceId: string | null, paneId: string | null, terminal: string } | null,
 *   sortKey: string,
 * }[]}
 */
export function collectAttention({
  terminals = [],
  spaces = [],
  panes = [],
  agents = [],
  mqSnapshot = null,
  idleSinceMap = null,
  now = Date.now(),
  stallGraceMs = STALL_GRACE_MS,
} = {}) {
  const spaceList = Array.isArray(spaces) ? spaces : [];
  const spaceById = new Map(spaceList.map((s) => [s.id, s]));
  const tabSpace = new Map();
  for (const s of spaceList) {
    for (const tab of s?.tabs ?? []) tabSpace.set(tab.id, s.id);
  }
  const paneList = (Array.isArray(panes) ? panes : []).filter((p) => p && tabSpace.has(p.tab));
  const paneByTerm = new Map();
  for (const p of paneList) {
    if (p.terminal && !paneByTerm.has(p.terminal)) paneByTerm.set(p.terminal, p);
  }
  const agentList = Array.isArray(agents) ? agents : [];
  const agentByAddr = new Map();
  for (const a of agentList) {
    if (a?.address && !agentByAddr.has(a.address)) agentByAddr.set(a.address, a);
  }

  const spaceOf = (x) => {
    const p = paneByTerm.get(x.address);
    if (p) return tabSpace.get(p.tab) ?? null;
    const a = agentByAddr.get(x.address);
    if (a?.space && spaceById.has(a.space)) return a.space;
    const m = machineOf(x.address);
    const qualify = (id) => (id && m && !String(id).startsWith(`${m}/`) ? `${m}/${id}` : id || null);
    const labeled = qualify(labelsOf(x)["herdr.space"]);
    return labeled && spaceById.has(labeled) ? labeled : null;
  };

  const mqRepos = Array.isArray(mqSnapshot?.repos) ? mqSnapshot.repos : [];
  const workersByRepo = new Map();
  const seenAddresses = new Set();
  const items = [];

  for (const x of Array.isArray(terminals) ? terminals : []) {
    if (!x || typeof x.address !== "string" || !isLive(x)) continue;
    seenAddresses.add(x.address);
    const labels = labelsOf(x);
    const pane = paneByTerm.get(x.address) ?? null;
    const agent = agentByAddr.get(x.address) ?? null;
    const spaceId = spaceOf(x);
    const space = spaceId ? (spaceById.get(spaceId) ?? null) : null;
    const isMqWorker = labels["pjp.role"] === MQ_WORKER_ROLE;
    const repoSlug = cleanOneLine(labels["pjp.mq.repo"]).toLowerCase() || null;
    if (isMqWorker && repoSlug && !workersByRepo.has(repoSlug)) {
      workersByRepo.set(repoSlug, { spaceId, paneId: pane?.pane ?? null, terminal: x.address });
    }

    const asking = cleanOneLine(labels["pjp.asking"]);
    const finished = Boolean(cleanOneLine(labels["pjp.finished"]));
    const st = pane?.status ?? agent?.status ?? wordOf(x) ?? null;
    const isError = st === "error";
    const isBlocked = st === "blocked";
    const mqLbl = parseMqLabel(x);
    const isMqAction = mqLbl?.state === "action";
    const programName = cleanOneLine(pane?.program?.name ?? agent?.program?.name ?? x.program?.name);

    // 4. mq-worker 判断待ちフォールバック検知
    let stalledRepo = null;
    if (isMqWorker && !asking && !isError && !isBlocked && !finished && (st === "done" || st === "idle")) {
      const matched = findWorkerLeaseForTerminal(mqRepos, x.address);
      if (matched && isCreatingBumpPrLease(matched.lease)) {
        const agentSince = agent?.since;
        const validSince = typeof agentSince === "number" && Number.isFinite(agentSince) && agentSince > 0 && agentSince <= now ? agentSince : null;
        const idleSince = validSince ?? idleSinceMap?.get(x.address) ?? null;
        if (idleSince !== null && now - idleSince >= stallGraceMs) {
          stalledRepo = matched.repo.repo;
        }
      }
    }

    if (!asking && !isError && !isBlocked && !isMqAction && !stalledRepo) continue;

    const target =
      cleanOneLine(space?.name) ||
      (isMqWorker && repoSlug ? shortRepoName(repoSlug) : "") ||
      cleanOneLine(labels["pjp.ticket"]) ||
      cleanOneLine(x.name) ||
      programName ||
      x.address;
    const paneId = pane?.pane ?? agent?.pane ?? null;
    const action = paneId ? "pane" : "peek";

    if (asking) {
      const extras = [isError ? "エラー" : isBlocked ? "確認待ち" : null, isMqAction ? `MQ: ${mqLbl.text || "要対応"}` : null].filter(Boolean);
      const badge = isError ? "問い・エラー" : isBlocked ? "問い・確認" : "問い";
      const tipLines = [`[${badge}] ${target} (${x.address})`, asking, ...extras.map((e) => `併発: ${e}`)];
      items.push({
        key: `term:${x.address}`,
        kind: "asking",
        isMq: isMqWorker,
        group: isMqWorker ? "mq" : "other",
        priority: PRIORITY.asking,
        badge,
        icon: "❓",
        target,
        summary: asking,
        tooltip: tipLines.join("\n"),
        action,
        spaceId,
        paneId,
        terminal: x.address,
        repoSlug,
        sortKey: x.address,
      });
    } else if (isError || isBlocked) {
      const kind = isError ? "error" : "blocked";
      const badge = isError ? "エラー" : "確認待ち";
      const baseSummary = isError
        ? (programName ? `${programName} がエラーで停止` : "エラーで停止")
        : (programName ? `${programName} が確認待ち` : "確認待ち");
      const summary = isMqAction && mqLbl.text ? `${baseSummary} · ${mqLbl.text}` : baseSummary;
      const tipLines = [`[${badge}] ${target} (${x.address})`, summary];
      items.push({
        key: `term:${x.address}`,
        kind,
        isMq: isMqWorker,
        group: isMqWorker ? "mq" : "other",
        priority: isError ? PRIORITY.error : PRIORITY.blocked,
        badge,
        icon: isError ? "✖" : "!",
        target,
        summary,
        tooltip: tipLines.join("\n"),
        action,
        spaceId,
        paneId,
        terminal: x.address,
        repoSlug,
        sortKey: x.address,
      });
    } else if (isMqAction) {
      const summary = mqLbl.text ? (mqLbl.count > 1 ? `${mqLbl.text} (計 ${mqLbl.count} 件)` : mqLbl.text) : "MQ 要対応";
      items.push({
        key: `term:${x.address}`,
        kind: "mq-action",
        isMq: true,
        group: "mq",
        priority: PRIORITY.mqAction,
        badge: "MQ",
        icon: "⚠",
        target,
        summary,
        tooltip: `[MQ 要対応] ${target} (${x.address})\n${summary}`,
        action,
        spaceId,
        paneId,
        terminal: x.address,
        repoSlug,
        sortKey: x.address,
      });
    } else if (stalledRepo) {
      const summary = `${shortRepoName(stalledRepo)}: 版上げ PR 未作成のまま停止 (判断待ちの可能性)`;
      items.push({
        key: `term:${x.address}`,
        kind: "mq-stalled",
        isMq: true,
        group: "mq",
        priority: PRIORITY.mqStalled,
        badge: "滞留",
        icon: "⏸",
        target,
        summary,
        tooltip: `[MQ ワーカー滞留] ${target} (${x.address})\n${summary}`,
        action,
        spaceId,
        paneId,
        terminal: x.address,
        repoSlug: stalledRepo,
        sortKey: x.address,
      });
    }
  }

  // 防御的フォールバック: terminals() にまだ入っていない blocked / error な agent があれば拾う
  for (const a of agentList) {
    if (!a || typeof a.address !== "string" || seenAddresses.has(a.address)) continue;
    if (a.status !== "blocked" && a.status !== "error") continue;
    const isError = a.status === "error";
    const badge = isError ? "エラー" : "確認待ち";
    const programName = cleanOneLine(a.program?.name);
    const target = cleanOneLine(a.space_name) || cleanOneLine(a.pane_name) || cleanOneLine(a.title) || a.address;
    const summary = isError
      ? (programName ? `${programName} がエラーで停止` : "エラーで停止")
      : (programName ? `${programName} が確認待ち` : "確認待ち");
    const spaceId = a.space && spaceById.has(a.space) ? a.space : null;
    const paneId = a.pane || null;
    const isMqAgent = labelsOf(a)["pjp.role"] === MQ_WORKER_ROLE;
    items.push({
      key: `term:${a.address}`,
      kind: isError ? "error" : "blocked",
      isMq: isMqAgent,
      group: isMqAgent ? "mq" : "other",
      priority: isError ? PRIORITY.error : PRIORITY.blocked,
      badge,
      icon: isError ? "✖" : "!",
      target,
      summary,
      tooltip: `[${badge}] ${target} (${a.address})\n${summary}`,
      action: paneId ? "pane" : "peek",
      spaceId,
      paneId,
      terminal: a.address,
      repoSlug: null,
      sortKey: a.address,
    });
  }

  // 3B. pjp mq status --json 由来の repo 異常 (error / release_breaker / merge_breaker / paused)
  for (const r of mqRepos) {
    if (!r || typeof r.repo !== "string") continue;
    const reasons = [];
    if (r.error) reasons.push(`読込エラー: ${r.error}`);
    if (r.release_breaker) reasons.push(`release 遮断器: ${r.release_breaker}`);
    if (r.merge_breaker) reasons.push(`merge 遮断器: ${r.merge_breaker}`);
    if (r.paused) reasons.push(r.pause_reason ? `停止中: ${r.pause_reason}` : "停止中 (pause)");
    if (reasons.length === 0) continue;
    const target = shortRepoName(r.repo);
    const summary = reasons.join(" / ");
    items.push({
      key: `mq-repo:${r.repo}`,
      kind: "mq-repo",
      isMq: true,
      group: "mq",
      priority: PRIORITY.mqRepo,
      badge: "MQ",
      icon: "⚠",
      target,
      summary,
      tooltip: `[MQ 要対応] ${r.repo}\n${reasons.join("\n")}`,
      action: "mq-tab",
      spaceId: null,
      paneId: null,
      terminal: null,
      repoSlug: r.repo,
      fallbackWorker: workersByRepo.get(r.repo) ?? null,
      sortKey: r.repo,
    });
  }

  items.sort((a, b) => {
    if (a.priority !== b.priority) return a.priority - b.priority;
    if (a.kind === "mq-repo" && b.kind === "mq-repo") {
      return a.sortKey < b.sortKey ? -1 : a.sortKey > b.sortKey ? 1 : 0;
    }
    return byAddress(a.sortKey, b.sortKey);
  });
  return items;
}

/**
 * 項目が MQ 要判断ブロックに属するか判定する。
 * @param {any} item
 * @returns {boolean}
 */
export function isMqAttentionItem(item) {
  if (!item || typeof item !== "object") return false;
  if (typeof item.isMq === "boolean") return item.isMq;
  if (item.group === "mq") return true;
  if (item.group === "other") return false;
  return item.kind === "mq-action" || item.kind === "mq-repo" || item.kind === "mq-stalled";
}

/**
 * 要判断項目を MQ 要判断ブロックと通常会話の要判断ブロックに分離する。
 * 各ブロック内は入力順 (優先度順) を保持する。
 * @param {any[]} items
 * @returns {{ mq: any[], other: any[] }}
 */
export function partitionAttention(items) {
  const mq = [];
  const other = [];
  for (const it of Array.isArray(items) ? items : []) {
    if (!it) continue;
    if (isMqAttentionItem(it)) mq.push(it);
    else other.push(it);
  }
  return { mq, other };
}

/**
 * rail モードでバッジをクリックしたときの最優先ジャンプ対象を返す。
 * MQ 項目があれば MQ の最優先項目、無ければ通常会話の最優先項目を選ぶ。
 * @param {any[] | { mq?: any[], other?: any[] }} itemsOrPartitioned
 * @returns {any | null}
 */
export function railTopItem(itemsOrPartitioned) {
  const { mq, other } = Array.isArray(itemsOrPartitioned)
    ? partitionAttention(itemsOrPartitioned)
    : {
        mq: Array.isArray(itemsOrPartitioned?.mq) ? itemsOrPartitioned.mq : [],
        other: Array.isArray(itemsOrPartitioned?.other) ? itemsOrPartitioned.other : [],
      };
  return mq[0] ?? other[0] ?? null;
}

/**
 * rail モードの `!N` バッジ用ツールチップ文を組み立てる。
 * MQ 要判断を先頭・会話の要判断を次に分けて要約し、0 件のグループは省く。
 * @param {any[] | { mq?: any[], other?: any[] }} itemsOrPartitioned
 * @param {{ maxSingle?: number, maxSplit?: number }} [opts]
 * @returns {string}
 */
export function formatRailTooltip(itemsOrPartitioned, { maxSingle = 6, maxSplit = 4 } = {}) {
  const { mq, other } = Array.isArray(itemsOrPartitioned)
    ? partitionAttention(itemsOrPartitioned)
    : {
        mq: Array.isArray(itemsOrPartitioned?.mq) ? itemsOrPartitioned.mq : [],
        other: Array.isArray(itemsOrPartitioned?.other) ? itemsOrPartitioned.other : [],
      };
  const total = mq.length + other.length;
  const lines = [`要判断 (${total})`];
  const limit = mq.length > 0 && other.length > 0 ? maxSplit : maxSingle;
  const pushGroup = (label, list) => {
    if (list.length === 0) return;
    lines.push(`${label} (${list.length})`);
    for (const it of list.slice(0, limit)) {
      lines.push(`• [${it.badge}] ${it.target}: ${it.summary}`);
    }
    if (list.length > limit) lines.push(`…ほか ${list.length - limit} 件`);
  };
  pushGroup("MQ 要判断", mq);
  pushGroup("会話の要判断", other);
  return lines.join("\n");
}

/**
 * アプリの zoom 倍率を安全に正規化する (正の有限数以外は 1)。
 * @param {unknown} zoom
 * @returns {number}
 */
export function normalizeZoom(zoom) {
  return typeof zoom === "number" && Number.isFinite(zoom) && zoom > 0 ? zoom : 1;
}

/**
 * shared に保存されたユーザー手動トレイ高さ (論理 px) を安全に読む。未設定・不正値は null。
 * @param {unknown} value
 * @returns {number | null}
 */
export function parseUserTrayHeight(value) {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? Math.round(value) : null;
}

/**
 * shared に保存されたユーザー手動 MQ 占有率 (0 < r < 1) を安全に読む。未設定・不正値は null。
 * @param {unknown} value
 * @returns {number | null}
 */
export function parseUserMqRatio(value) {
  return typeof value === "number" && Number.isFinite(value) && value > 0 && value < 1 ? value : null;
}

/**
 * 行数に応じた 1 ブロック内リストの自然高さ (論理 px)。
 * @param {number} rows
 * @returns {number}
 */
export function listHeightForRows(rows) {
  const n = Number.isFinite(rows) ? Math.max(0, Math.floor(rows)) : 0;
  if (n <= 0) return 0;
  return TRAY_LIST_PAD_Y * 2 + n * TRAY_ROW_PX + Math.max(0, n - 1) * TRAY_ROW_GAP_PX;
}

/**
 * ユーザー手動高さを安全な最小・最大範囲へクランプする。
 * 2 ブロック同時表示時は両ブロックが最低 1 行見える最小高 (TRAY_SPLIT_MIN_PX) を保証する。
 * @param {number} px
 * @param {{ split?: boolean, maxPx?: number }} [opts]
 * @returns {number}
 */
export function clampTrayHeight(px, { split = false, maxPx = TRAY_MANUAL_MAX_PX } = {}) {
  const minPx = split ? TRAY_SPLIT_MIN_PX : TRAY_SINGLE_MIN_PX;
  const cap = Number.isFinite(maxPx) ? Math.max(minPx, Math.round(maxPx)) : Math.max(minPx, TRAY_MANUAL_MAX_PX);
  const val = Number.isFinite(px) ? Math.round(px) : minPx;
  return Math.max(minPx, Math.min(cap, val));
}

/**
 * 上端ドラッグ開始時の論理 Y 座標と開始高さから、トレイ上側の最低表示領域 (TRAY_MIN_ABOVE_PX) を
 * 潰さない安全な最大トレイ高さを求める。
 * @param {number} startLogicalY
 * @param {number} startHeight
 * @param {{ split?: boolean, maxPx?: number }} [opts]
 * @returns {number}
 */
export function dragMaxTrayHeight(startLogicalY, startHeight, { split = false, maxPx = TRAY_MANUAL_MAX_PX } = {}) {
  const minPx = split ? TRAY_SPLIT_MIN_PX : TRAY_SINGLE_MIN_PX;
  const absMax = Number.isFinite(maxPx) ? Math.max(minPx, Math.round(maxPx)) : Math.max(minPx, TRAY_MANUAL_MAX_PX);
  if (
    typeof startLogicalY !== "number" ||
    !Number.isFinite(startLogicalY) ||
    typeof startHeight !== "number" ||
    !Number.isFinite(startHeight)
  ) {
    return absMax;
  }
  const room = Math.round(startLogicalY + startHeight - TRAY_MIN_ABOVE_PX);
  return Math.min(absMax, Math.max(minPx, room));
}

/**
 * 上端リサイズハンドルのドラッグ差分 (window px) と zoom から、クランプ済みの新しいトレイ高さ (論理 px) を算出する。
 * 上方向へ引く (currentY < startY) とトレイは高くなる。
 * @param {{ startHeight: number, startY: number, currentY: number, zoom?: number, split?: boolean, maxPx?: number }} args
 * @returns {number}
 */
export function computeDraggedTrayHeight({ startHeight, startY, currentY, zoom = 1, split = false, maxPx = TRAY_MANUAL_MAX_PX }) {
  const z = normalizeZoom(zoom);
  const dy = (currentY - startY) / z;
  return clampTrayHeight(startHeight - dy, { split, maxPx });
}

/**
 * ユーザー未指定時の 2 ブロック既定比率。
 * 両ブロックとも 3 件以上なら 0.5 (均等)、片方が少ないときは無駄な余白・不要スクロールを避けるよう件数比で配分する。
 * @param {number} [mqCount]
 * @param {number} [otherCount]
 * @returns {number}
 */
export function defaultMqRatio(mqCount = 0, otherCount = 0) {
  const mc = Number.isFinite(mqCount) ? Math.max(0, Math.floor(mqCount)) : 0;
  const oc = Number.isFinite(otherCount) ? Math.max(0, Math.floor(otherCount)) : 0;
  if (mc <= 0 || oc <= 0) return DEFAULT_MQ_RATIO;
  if (mc >= 3 && oc >= 3) return DEFAULT_MQ_RATIO;
  const mh = listHeightForRows(Math.min(mc, 3));
  const oh = listHeightForRows(Math.min(oc, 4));
  return mh / (mh + oh);
}

/**
 * トレイ全体高さ (論理 px) と比率から、2 ブロック同時表示時の MQ / 会話それぞれのリスト高さ・ブロック高さを算出する。
 * 利用可能高さが 2 行分以上あるときは、両ブロックとも最低 1 行分 (TRAY_MIN_LIST_PX) を保証する。
 * @param {number} totalPx
 * @param {number | null | undefined} [mqRatio]
 * @param {{ mqCount?: number, otherCount?: number }} [opts]
 * @returns {{
 *   availListPx: number,
 *   mqListPx: number,
 *   otherListPx: number,
 *   mqBlockPx: number,
 *   otherBlockPx: number,
 *   effectiveRatio: number,
 * }}
 */
export function computeSplitHeights(totalPx, mqRatio = null, { mqCount = 0, otherCount = 0 } = {}) {
  const total = Number.isFinite(totalPx) && totalPx > 0 ? Math.round(totalPx) : TRAY_SPLIT_MIN_PX;
  const availListPx = Math.max(0, total - TRAY_SPLIT_FIXED_PX);
  const userRatio = parseUserMqRatio(mqRatio);
  const baseRatio = userRatio ?? defaultMqRatio(mqCount, otherCount);
  if (availListPx <= 0) {
    return {
      availListPx: 0,
      mqListPx: 0,
      otherListPx: 0,
      mqBlockPx: TRAY_HEADER_PX,
      otherBlockPx: TRAY_HEADER_PX,
      effectiveRatio: DEFAULT_MQ_RATIO,
    };
  }
  let mqListPx;
  if (availListPx >= TRAY_MIN_LIST_PX * 2) {
    const minMq = TRAY_MIN_LIST_PX;
    const maxMq = availListPx - TRAY_MIN_LIST_PX;
    mqListPx = Math.max(minMq, Math.min(maxMq, Math.round(availListPx * baseRatio)));
  } else {
    mqListPx = Math.max(0, Math.min(availListPx, Math.round(availListPx * baseRatio)));
  }
  const otherListPx = availListPx - mqListPx;
  const effectiveRatio = Math.round((mqListPx / availListPx) * 1000) / 1000;
  return {
    availListPx,
    mqListPx,
    otherListPx,
    mqBlockPx: TRAY_HEADER_PX + mqListPx,
    otherBlockPx: TRAY_HEADER_PX + otherListPx,
    effectiveRatio,
  };
}

/**
 * ブロック間境界ハンドルのドラッグ差分 (window px) と zoom から、クランプ済みの新しい MQ 比率 (0.01..0.99) を算出する。
 * 下方向へ引く (currentY > startY) と MQ ブロックが広がる。
 * @param {{ startMqListPx: number, availListPx: number, startY: number, currentY: number, zoom?: number }} args
 * @returns {number}
 */
export function computeDraggedMqRatio({ startMqListPx, availListPx, startY, currentY, zoom = 1 }) {
  if (!Number.isFinite(availListPx) || availListPx <= 0) return DEFAULT_MQ_RATIO;
  const z = normalizeZoom(zoom);
  const dy = (currentY - startY) / z;
  const nextMq =
    availListPx >= TRAY_MIN_LIST_PX * 2
      ? Math.max(TRAY_MIN_LIST_PX, Math.min(availListPx - TRAY_MIN_LIST_PX, startMqListPx + dy))
      : Math.max(0, Math.min(availListPx, startMqListPx + dy));
  const rounded = Math.round((nextMq / availListPx) * 1000) / 1000;
  return Math.max(0.01, Math.min(0.99, rounded));
}

function normalizeCounts(countsOrCount) {
  if (typeof countsOrCount === "number") {
    const n = Number.isFinite(countsOrCount) && countsOrCount > 0 ? Math.floor(countsOrCount) : 0;
    return { mqCount: 0, otherCount: n, total: n, split: false };
  }
  if (countsOrCount && typeof countsOrCount === "object") {
    const rawMq = Array.isArray(countsOrCount.mq) ? countsOrCount.mq.length : countsOrCount.mqCount;
    const rawOther = Array.isArray(countsOrCount.other) ? countsOrCount.other.length : countsOrCount.otherCount;
    const mqCount = Number.isFinite(rawMq) && rawMq > 0 ? Math.floor(rawMq) : 0;
    const otherCount = Number.isFinite(rawOther) && rawOther > 0 ? Math.floor(rawOther) : 0;
    return { mqCount, otherCount, total: mqCount + otherCount, split: mqCount > 0 && otherCount > 0 };
  }
  return { mqCount: 0, otherCount: 0, total: 0, split: false };
}

/**
 * 要判断件数 (数値または `{ mqCount, otherCount }`)・rail 状態・ユーザー手動高さに応じた
 * `sidebar-attention` ブロックの高さ (論理 px)。0 件時は 0、rail 時は常に 36。
 * @param {number | { mqCount?: number, otherCount?: number, mq?: any[], other?: any[] }} countsOrCount
 * @param {boolean} isRail
 * @param {{ userHeight?: number | null, maxPx?: number } | null} [opts]
 * @returns {number}
 */
export function trayHeightPx(countsOrCount, isRail, opts = null) {
  const { mqCount, otherCount, total, split } = normalizeCounts(countsOrCount);
  if (total <= 0) return 0;
  if (isRail) return TRAY_RAIL_PX;
  const userHeight = parseUserTrayHeight(opts?.userHeight);
  if (userHeight !== null) {
    return clampTrayHeight(userHeight, { split, maxPx: opts?.maxPx });
  }
  if (!split) {
    const rows = Math.max(mqCount, otherCount);
    return Math.min(TRAY_MAX_PX, TRAY_SINGLE_FIXED_PX + listHeightForRows(rows));
  }
  const raw = TRAY_SPLIT_FIXED_PX + listHeightForRows(Math.min(mqCount, 3)) + listHeightForRows(Math.min(otherCount, 4));
  return Math.min(TRAY_SPLIT_MAX_PX, raw);
}

export function findNode(node, id) {
  if (node?.id === id) return node;
  for (const child of node?.children ?? []) {
    const found = findNode(child, id);
    if (found) return found;
  }
  return null;
}

/**
 * 現在の layout 木と要判断件数・rail 状態・ユーザー手動高さから、発行すべき layout コマンド列を返す。
 * 0 件非表示と rail (36px) は常に優先し、それ以外はユーザー手動高さがあればクランプ適用、無ければ自動高さを使う。
 * 既に目標どおり (hidden / px が一致) なら空配列を返し、無駄な再発行を避ける。
 *
 * @param {any} root layout()
 * @param {number | { mqCount?: number, otherCount?: number, mq?: any[], other?: any[] }} countsOrCount
 * @param {boolean} isRail sidebar 幅 < 160px か
 * @param {{ userHeight?: number | null, maxPx?: number } | null} [opts]
 * @returns {{ targetKey: string | null, actualKey: string | null, commands: [string, Record<string, any>][] }}
 */
export function trayLayoutPlan(root, countsOrCount, isRail, opts = null) {
  const node = findNode(root, ATTENTION_NODE_ID);
  if (!node) return { targetKey: null, actualKey: null, commands: [] };
  const curHidden = Boolean(node.hidden);
  const curPx = typeof node.size?.px === "number" && Number.isFinite(node.size.px) ? Math.round(node.size.px) : null;
  const actualKey = curHidden ? "hide" : `show:${curPx ?? "?"}`;
  const { total } = normalizeCounts(countsOrCount);
  if (total <= 0) {
    return {
      targetKey: "hide",
      actualKey,
      commands: curHidden ? [] : [["layout.hide", { id: ATTENTION_NODE_ID }]],
    };
  }
  const wantPx = trayHeightPx(countsOrCount, isRail, opts);
  const targetKey = `show:${wantPx}`;
  const commands = [];
  if (curHidden) commands.push(["layout.show", { id: ATTENTION_NODE_ID }]);
  if (curPx !== wantPx) commands.push(["layout.resize", { id: ATTENTION_NODE_ID, px: wantPx }]);
  return { targetKey, actualKey, commands };
}

/**
 * 要判断項目をクリックしたときに実行すべき herdr-app コマンド列を返す。
 * @param {any} item collectAttention() の 1 件
 * @param {any} root layout()
 * @param {string} [stackId]
 * @returns {[string, Record<string, any>][]}
 */
export function jumpCommands(item, root, stackId = DEFAULT_STACK_ID) {
  if (!item) return [];
  if (item.action === "pane" && item.paneId) {
    const cmds = [];
    if (item.spaceId) cmds.push(["space.select", { id: item.spaceId }]);
    cmds.push(["pane.focus", { pane: item.paneId }]);
    return cmds;
  }
  if (item.action === "peek" && item.terminal) {
    const cmds = [];
    if (item.spaceId) cmds.push(["space.select", { id: item.spaceId }]);
    cmds.push(["terminal.peek", { terminal: item.terminal }]);
    return cmds;
  }
  if (item.action === "mq-tab") {
    const stackNode = findNode(root, stackId);
    const hasMqTab = Boolean(stackNode?.children?.some((c) => c?.id === "mq" && !c.hidden));
    if (hasMqTab) {
      return [["layout.select", { stack: stackId, child: "mq" }]];
    }
    const w = item.fallbackWorker;
    if (w?.paneId) {
      const cmds = [];
      if (w.spaceId) cmds.push(["space.select", { id: w.spaceId }]);
      cmds.push(["pane.focus", { pane: w.paneId }]);
      return cmds;
    }
    if (w?.terminal) {
      const cmds = [];
      if (w.spaceId) cmds.push(["space.select", { id: w.spaceId }]);
      cmds.push(["terminal.peek", { terminal: w.terminal }]);
      return cmds;
    }
  }
  return [];
}
