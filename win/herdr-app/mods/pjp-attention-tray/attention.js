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

// 展開時トレイの寸法 (px)。1 件 68px〜4 件 176px、5 件以上は 184px で頭打ちにして内部スクロールさせる。
export const TRAY_HEADER_PX = 24;
export const TRAY_CHROME_PX = 10; // 上枠 1px + リスト上下余白 (py 3×2 + 余裕 3px)
export const TRAY_ROW_PX = 34;
export const TRAY_ROW_GAP_PX = 2;
export const TRAY_MAX_PX = 184;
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
    items.push({
      key: `term:${a.address}`,
      kind: isError ? "error" : "blocked",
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
 * 要判断件数と rail 状態に応じた `sidebar-attention` ブロックの高さ (px)。0 件時は 0。
 * @param {number} count
 * @param {boolean} isRail
 * @returns {number}
 */
export function trayHeightPx(count, isRail) {
  if (!Number.isFinite(count) || count <= 0) return 0;
  if (isRail) return TRAY_RAIL_PX;
  const rows = Math.floor(count);
  const raw = TRAY_HEADER_PX + TRAY_CHROME_PX + rows * TRAY_ROW_PX + Math.max(0, rows - 1) * TRAY_ROW_GAP_PX;
  return Math.min(TRAY_MAX_PX, raw);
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
 * 現在の layout 木と要判断件数・rail 状態から、発行すべき layout コマンド列を返す。
 * 既に目標どおり (hidden / px が一致) なら空配列を返し、無駄な再発行を避ける。
 *
 * @param {any} root layout()
 * @param {number} count 要判断件数
 * @param {boolean} isRail sidebar 幅 < 160px か
 * @returns {{ targetKey: string | null, actualKey: string | null, commands: [string, Record<string, any>][] }}
 */
export function trayLayoutPlan(root, count, isRail) {
  const node = findNode(root, ATTENTION_NODE_ID);
  if (!node) return { targetKey: null, actualKey: null, commands: [] };
  const curHidden = Boolean(node.hidden);
  const curPx = typeof node.size?.px === "number" && Number.isFinite(node.size.px) ? Math.round(node.size.px) : null;
  const actualKey = curHidden ? "hide" : `show:${curPx ?? "?"}`;
  if (!Number.isFinite(count) || count <= 0) {
    return {
      targetKey: "hide",
      actualKey,
      commands: curHidden ? [] : [["layout.hide", { id: ATTENTION_NODE_ID }]],
    };
  }
  const wantPx = trayHeightPx(count, isRail);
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
