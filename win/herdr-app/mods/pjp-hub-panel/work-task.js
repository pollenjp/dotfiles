// pjp-hub-panel の外部タスク管理アイテム (kind "task"・別名 "issue") の判定と状態色・完了判定。
// herdr にも gpui にも触らない純粋計算だけを分け、node --test で直接検証できるようにする。
//
// 契約:
// - normalizeKind(raw): 無い・空なら "ticket"、"ticket"・"pr" はそのまま、"task"・"issue" (大小文字無視) は "task"、ほかは "item"
// - taskStatusOf(row): row.status の trim が空でなければそれ、空なら row.state の trim (無ければ "")
// - taskStatusColor(status): 拡張ステータス色マップ (colors() / theme() の名前)。知らない値は "muted"
// - isTaskDone(row): typeof row.done === "boolean" なら row.done を優先。未指定なら taskStatusOf(row) が完了語彙集合に含まれるか

const objOr = (v) => (v !== null && typeof v === "object" && !Array.isArray(v) ? v : {});
const strOf = (v) => (v == null ? "" : typeof v === "string" ? v : String(v));

export const TASK_COLOR = {
  open: "ok",
  "in progress": "working",
  doing: "working",
  active: "working",
  working: "working",
  in_progress: "working",
  "in review": "accent",
  review: "accent",
  in_review: "accent",
  todo: "muted",
  "to do": "muted",
  backlog: "muted",
  triage: "muted",
  pending: "muted",
  planned: "muted",
  new: "muted",
  done: "ok",
  closed: "ok",
  completed: "ok",
  resolved: "ok",
  fixed: "ok",
  merged: "ok",
  canceled: "dim",
  cancelled: "dim",
  wontfix: "dim",
  "won't fix": "dim",
  "not planned": "dim",
  not_planned: "dim",
  duplicate: "dim",
  blocked: "blocked",
  "on hold": "blocked",
  on_hold: "blocked",
};

export const CLOSED_TASK_STATUS = new Set([
  "done",
  "closed",
  "completed",
  "resolved",
  "fixed",
  "merged",
  "canceled",
  "cancelled",
  "wontfix",
  "won't fix",
  "not planned",
  "not_planned",
  "duplicate",
  "完了",
  "終了",
  "クローズ",
  "解決済み",
]);

export function normalizeKind(raw) {
  const k = strOf(raw).trim().toLowerCase();
  if (k === "") return "ticket";
  if (k === "ticket" || k === "pr") return k;
  if (k === "task" || k === "issue") return "task";
  return "item";
}

export function taskStatusOf(row) {
  const r = objOr(row);
  const status = strOf(r.status).trim();
  return status !== "" ? status : strOf(r.state).trim();
}

export function taskStatusColor(status) {
  const k = strOf(status).trim().toLowerCase();
  return Object.hasOwn(TASK_COLOR, k) ? TASK_COLOR[k] : "muted";
}

export function isTaskDone(row) {
  const r = objOr(row);
  if (typeof r.done === "boolean") return r.done;
  return CLOSED_TASK_STATUS.has(taskStatusOf(r).toLowerCase());
}
