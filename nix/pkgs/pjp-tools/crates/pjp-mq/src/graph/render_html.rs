//! `pjp mq graph --format html` レンダラ。
//!
//! 外部 CDN・ネットワークアクセス不要の単一 HTML ファイルで、スイムレーン型タイムライン / 因果フロー図と
//! インタラクティブ詳細インスペクタを提供する。
//!
//! XSS 対策 (多層防御):
//! - `<script type="application/json">` 内の JSON は `<`, `>`, `&`, U+2028, U+2029 をすべて `\uXXXX` へエスケープし、`</script>` 脱出を遮断する
//! - HTML 文字列は厳密にエンティティエスケープする
//! - クライアント JS は `innerHTML` を一切使わず、`createElement` / `createElementNS` + `textContent` のみで DOM を構築する
//! - URL リンクは `http://` または `https://` のみ許可する
//! - 厳格な CSP (`default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:;`) を付与する

use crate::graph::model::DecisionGraph;

/// 単一 HTML ページを生成する。
pub fn render_html(graph: &DecisionGraph) -> String {
    let title = if graph.meta.repos.len() == 1 {
        format!("pjp mq 意思決定グラフ — {}", graph.meta.repos[0])
    } else if let Some(r) = &graph.meta.filter_repo {
        format!("pjp mq 意思決定グラフ — {r}")
    } else {
        "pjp mq 意思決定グラフ".to_owned()
    };
    let escaped_title = escape_html(&title);
    let raw_json = graph.to_json().to_string();
    let safe_json = escape_json_for_script(&raw_json);

    format!(
        r##"<!DOCTYPE html>
<html lang="ja">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:;">
<title>{escaped_title}</title>
<style>
{CSS}
</style>
</head>
<body>
<div class="app" id="app">
  <header class="topbar">
    <div class="topbar-main">
      <div class="brand">
        <span class="brand-dot" aria-hidden="true"></span>
        <div>
          <h1 id="page-title">{escaped_title}</h1>
          <div class="subtitle" id="page-subtitle"></div>
        </div>
      </div>
      <div class="stats" id="stats-bar"></div>
      <div class="top-actions">
        <button type="button" class="btn" id="btn-theme">ダーク切替</button>
      </div>
    </div>
    <div class="filters" id="filter-bar">
      <label class="field" id="wrap-repo">
        <span>Repo</span>
        <select id="filter-repo"></select>
      </label>
      <label class="field">
        <span>PR</span>
        <select id="filter-pr"></select>
      </label>
      <label class="field">
        <span>会話</span>
        <select id="filter-caller"></select>
      </label>
      <label class="field field-search">
        <span>検索</span>
        <input type="search" id="filter-search" placeholder="理由・メッセージ・SHA・タグ・intent...">
      </label>
      <button type="button" class="btn btn-subtle" id="btn-reset">フィルタ解除</button>
    </div>
    <div class="cat-pills" id="cat-pills"></div>
  </header>

  <div class="workspace">
    <main class="canvas-pane">
      <div class="legend" id="legend-bar"></div>
      <div class="canvas-scroll" id="canvas-scroll">
        <div class="lane-header-sticky" id="lane-header"></div>
        <div class="svg-host" id="svg-host"></div>
      </div>
    </main>
    <aside class="inspector" id="inspector" aria-label="詳細インスペクタ"></aside>
  </div>
</div>

<script type="application/json" id="mq-graph-data">{safe_json}</script>
<script>
{JS}
</script>
</body>
</html>
"##
    )
}

/// HTML テキスト・属性用の厳格なエスケープ。
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// `<script>` 要素内へ JSON を安全に埋め込むためのエスケープ (`</script>`, `<!--`, `-->`, U+2028/2029 を無害化)。
pub fn escape_json_for_script(json_str: &str) -> String {
    let mut out = String::with_capacity(json_str.len());
    for c in json_str.chars() {
        match c {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            _ => out.push(c),
        }
    }
    out
}

const CSS: &str = r##"
:root {
  --bg: #f5f7fb;
  --surface: #ffffff;
  --surface-2: #f0f4fa;
  --border: #d8e0ec;
  --border-strong: #b6c3d6;
  --text: #162033;
  --muted: #5a6880;
  --rail: #e2e8f2;
  --row-alt: rgba(15, 23, 42, 0.022);
  --shadow: 0 2px 6px rgba(15, 23, 42, 0.06);
  --shadow-active: 0 0 0 3px rgba(37, 99, 235, 0.28), 0 4px 12px rgba(15, 23, 42, 0.12);

  --c-intake: #2563eb;
  --c-queue: #4f46e5;
  --c-update_branch: #0891b2;
  --c-ci: #d97706;
  --c-merge: #059669;
  --c-release: #7c3aed;
  --c-error: #dc2626;
  --c-discard: #64748b;
  --c-control: #6d28d9;

  --lane-caller: #eff6ff;
  --lane-mq: #f5f3ff;
  --lane-worker: #fffbeb;
  --lane-github: #ecfdf5;
}

[data-theme="dark"] {
  --bg: #0f1420;
  --surface: #171e2e;
  --surface-2: #1e273b;
  --border: #2a364f;
  --border-strong: #3d4e70;
  --text: #e6edf8;
  --muted: #93a4c2;
  --rail: #26324a;
  --row-alt: rgba(255, 255, 255, 0.02);
  --shadow: 0 2px 8px rgba(0, 0, 0, 0.35);
  --shadow-active: 0 0 0 3px rgba(96, 165, 250, 0.4), 0 4px 14px rgba(0, 0, 0, 0.5);

  --c-intake: #60a5fa;
  --c-queue: #818cf8;
  --c-update_branch: #22d3ee;
  --c-ci: #fbbf24;
  --c-merge: #34d399;
  --c-release: #a78bfa;
  --c-error: #f87171;
  --c-discard: #94a3b8;
  --c-control: #c084fc;

  --lane-caller: #17243d;
  --lane-mq: #211d3a;
  --lane-worker: #2c2416;
  --lane-github: #132a23;
}

* { box-sizing: border-box; }
html, body {
  margin: 0;
  padding: 0;
  height: 100%;
  background: var(--bg);
  color: var(--text);
  font-family: system-ui, -apple-system, "Segoe UI", "Hiragino Kaku Gothic ProN", "Yu Gothic UI", Meiryo, sans-serif;
  font-size: 13px;
  line-height: 1.45;
}
.app {
  display: flex;
  flex-direction: column;
  height: 100vh;
  overflow: hidden;
}
.topbar {
  background: var(--surface);
  border-bottom: 1px solid var(--border);
  padding: 10px 16px 8px;
  flex: 0 0 auto;
}
.topbar-main {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}
.brand {
  display: flex;
  align-items: center;
  gap: 10px;
}
.brand-dot {
  width: 12px;
  height: 12px;
  border-radius: 50%;
  background: linear-gradient(135deg, var(--c-intake), var(--c-release));
  flex: 0 0 auto;
}
.brand h1 {
  margin: 0;
  font-size: 16px;
  font-weight: 700;
  letter-spacing: -0.01em;
}
.subtitle {
  font-size: 12px;
  color: var(--muted);
}
.stats {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.stat-chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 3px 9px;
  border-radius: 999px;
  background: var(--surface-2);
  border: 1px solid var(--border);
  font-size: 12px;
  font-weight: 600;
}
.stat-chip .dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
}
.filters {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  margin-top: 8px;
}
.field {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--muted);
}
.field select, .field input {
  background: var(--surface-2);
  color: var(--text);
  border: 1px solid var(--border);
  border-radius: 6px;
  padding: 4px 8px;
  font-size: 12px;
}
.field-search input {
  width: 240px;
}
.btn {
  background: var(--surface-2);
  color: var(--text);
  border: 1px solid var(--border-strong);
  border-radius: 6px;
  padding: 4px 10px;
  font-size: 12px;
  cursor: pointer;
  font-weight: 600;
}
.btn:hover { filter: brightness(0.96); }
.btn-subtle {
  border-color: var(--border);
  color: var(--muted);
  font-weight: 500;
}
.cat-pills {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 8px;
}
.pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  border: 1px solid var(--border);
  background: var(--surface);
  color: var(--text);
  border-radius: 999px;
  padding: 2px 10px;
  font-size: 11.5px;
  cursor: pointer;
  user-select: none;
}
.pill.active {
  background: var(--surface-2);
  border-color: var(--border-strong);
  font-weight: 600;
}
.pill.inactive {
  opacity: 0.42;
}
.pill .sw {
  width: 8px;
  height: 8px;
  border-radius: 2px;
}

.workspace {
  display: flex;
  flex: 1 1 auto;
  min-height: 0;
  overflow: hidden;
}
.canvas-pane {
  flex: 1 1 auto;
  min-width: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
.legend {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  padding: 6px 16px;
  font-size: 11.5px;
  color: var(--muted);
  background: var(--surface-2);
  border-bottom: 1px solid var(--border);
  flex: 0 0 auto;
}
.legend-item {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.legend-line {
  width: 22px;
  height: 0;
  border-top: 2px solid var(--muted);
}
.legend-line.dashed { border-top-style: dashed; }
.legend-line.dotted { border-top-style: dotted; }

.canvas-scroll {
  flex: 1 1 auto;
  overflow: auto;
  position: relative;
}
.lane-header-sticky {
  position: sticky;
  top: 0;
  z-index: 5;
  display: flex;
  background: var(--surface);
  border-bottom: 1px solid var(--border);
  box-shadow: 0 1px 4px rgba(15, 23, 42, 0.05);
}
.lane-hdr-time {
  flex: 0 0 auto;
  padding: 8px 10px;
  font-size: 11px;
  font-weight: 700;
  color: var(--muted);
  border-right: 1px solid var(--border);
  display: flex;
  align-items: center;
  justify-content: center;
}
.lane-hdr-col {
  flex: 0 0 auto;
  padding: 8px 10px;
  border-right: 1px solid var(--border);
  text-align: center;
}
.lane-hdr-col.kind-caller { background: var(--lane-caller); }
.lane-hdr-col.kind-mq { background: var(--lane-mq); }
.lane-hdr-col.kind-worker { background: var(--lane-worker); }
.lane-hdr-col.kind-github { background: var(--lane-github); }
.lane-hdr-title {
  font-weight: 700;
  font-size: 12.5px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.lane-hdr-sub {
  font-size: 11px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.svg-host {
  padding: 0 0 32px 0;
}
.svg-node {
  cursor: pointer;
}
.svg-node.dimmed {
  opacity: 0.25;
}
.svg-edge {
  cursor: pointer;
}
.svg-edge.dimmed {
  opacity: 0.14;
}
.empty-state {
  padding: 48px 24px;
  text-align: center;
  color: var(--muted);
  font-size: 14px;
}

.inspector {
  width: 370px;
  flex: 0 0 370px;
  background: var(--surface);
  border-left: 1px solid var(--border);
  overflow-y: auto;
  padding: 14px 16px;
}
.insp-header {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  margin-bottom: 8px;
}
.insp-badge {
  display: inline-block;
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 700;
  color: #fff;
}
.insp-kind {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 11.5px;
  color: var(--muted);
}
.insp-title {
  margin: 0 0 8px 0;
  font-size: 15px;
  font-weight: 700;
}
.insp-callout {
  padding: 9px 11px;
  border-radius: 8px;
  background: var(--surface-2);
  border-left: 4px solid var(--border-strong);
  margin: 8px 0 12px;
  word-break: break-word;
}
.insp-callout.error {
  border-left-color: var(--c-error);
  background: rgba(220, 38, 38, 0.08);
}
.insp-callout.discard {
  border-left-color: var(--c-discard);
}
.insp-callout-label {
  font-size: 11px;
  font-weight: 700;
  color: var(--muted);
  margin-bottom: 3px;
}
.insp-dl {
  display: grid;
  grid-template-columns: 108px 1fr;
  gap: 6px 8px;
  margin: 0 0 14px;
  font-size: 12px;
}
.insp-dl dt {
  color: var(--muted);
  font-weight: 600;
}
.insp-dl dd {
  margin: 0;
  word-break: break-word;
}
.mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 11.5px;
}
.insp-section {
  margin-top: 14px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}
.insp-section h3 {
  margin: 0 0 8px;
  font-size: 12px;
  color: var(--muted);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}
.jump-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.jump-btn {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  text-align: left;
  padding: 6px 9px;
  border-radius: 7px;
  border: 1px solid var(--border);
  background: var(--surface-2);
  color: var(--text);
  cursor: pointer;
  font-size: 12px;
}
.jump-btn:hover {
  border-color: var(--border-strong);
}
.jump-time {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 11px;
  color: var(--muted);
  flex: 0 0 auto;
}
.jump-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.insp-link {
  color: var(--c-intake);
  text-decoration: underline;
  word-break: break-all;
}

@media (max-width: 960px) {
  .workspace { flex-direction: column; }
  .inspector {
    width: 100%;
    flex: 0 0 38%;
    border-left: none;
    border-top: 1px solid var(--border);
  }
}
"##;

const JS: &str = r##"
(function() {
  "use strict";

  const SVG_NS = "http://www.w3.org/2000/svg";
  const rawEl = document.getElementById("mq-graph-data");
  const DATA = JSON.parse(rawEl ? rawEl.textContent : "{}");
  const LANES = Array.isArray(DATA.lanes) ? DATA.lanes : [];
  const NODES = Array.isArray(DATA.nodes) ? DATA.nodes : [];
  const EDGES = Array.isArray(DATA.edges) ? DATA.edges : [];
  const META = DATA.meta || {};

  const CATS = [
    { id: "intake",        label: "依頼",         colorVar: "--c-intake" },
    { id: "queue",         label: "キュー/追越し", colorVar: "--c-queue" },
    { id: "update_branch", label: "update-branch", colorVar: "--c-update_branch" },
    { id: "ci",            label: "CI 待ち",      colorVar: "--c-ci" },
    { id: "merge",         label: "Merge",        colorVar: "--c-merge" },
    { id: "release",       label: "Release",      colorVar: "--c-release" },
    { id: "error",         label: "エラー/停止",  colorVar: "--c-error" },
    { id: "discard",       label: "破棄",         colorVar: "--c-discard" },
    { id: "control",       label: "制御",         colorVar: "--c-control" }
  ];
  const CAT_MAP = Object.fromEntries(CATS.map(c => [c.id, c]));

  const EDGE_STYLE = {
    submit:   { label: "依頼投入",   colorVar: "--c-intake",  dash: "" },
    flow:     { label: "状態遷移",   colorVar: "--c-queue",   dash: "" },
    execute:  { label: "実行",       colorVar: "--c-merge",   dash: "" },
    overtake: { label: "追い越し",   colorVar: "--c-ci",      dash: "6,4" },
    join:     { label: "train 合流", colorVar: "--c-release", dash: "" },
    return:   { label: "返却/通知",  colorVar: "--c-error",   dash: "" },
    discard:  { label: "キュー破棄", colorVar: "--c-discard", dash: "4,4" },
    control:  { label: "手動制御",   colorVar: "--c-control", dash: "2,4" }
  };

  const state = {
    repo: "",
    pr: "",
    caller: "",
    search: "",
    enabledCats: new Set(CATS.map(c => c.id)),
    selectedNodeId: null,
    selectedEdgeId: null,
    dark: false
  };

  function cssVar(name) {
    return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || "#475569";
  }

  function el(tag, attrs, text) {
    const node = document.createElement(tag);
    if (attrs) {
      for (const [k, v] of Object.entries(attrs)) {
        if (v !== null && v !== undefined) {
          if (k === "class") node.className = v;
          else node.setAttribute(k, String(v));
        }
      }
    }
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  function svgEl(tag, attrs, text) {
    const node = document.createElementNS(SVG_NS, tag);
    if (attrs) {
      for (const [k, v] of Object.entries(attrs)) {
        if (v !== null && v !== undefined) node.setAttribute(k, String(v));
      }
    }
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  function clear(node) {
    while (node.firstChild) node.removeChild(node.firstChild);
  }

  function isSafeHttpUrl(url) {
    return typeof url === "string" && /^https?:\/\/[^\s]+$/i.test(url.trim());
  }

  function truncate(s, max) {
    if (!s) return "";
    const chars = Array.from(String(s));
    return chars.length > max ? chars.slice(0, max - 1).join("") + "…" : chars.join("");
  }

  function shortSha(s) {
    return typeof s === "string" && s.length > 7 ? s.slice(0, 7) : (s || "");
  }

  function initHeader() {
    const sub = document.getElementById("page-subtitle");
    const dates = Array.isArray(META.dates) ? META.dates : [];
    const dateStr = dates.length === 0 ? "-" : dates.length === 1 ? dates[0] : (dates[0] + " .. " + dates[dates.length - 1]);
    const repoCount = Array.isArray(META.repos) ? META.repos.length : 0;
    const prNote = META.filter_pr ? (" · PR #" + META.filter_pr) : "";
    sub.textContent = "期間: " + dateStr + " · repo: " + repoCount + " 件" + prNote;

    const statsBar = document.getElementById("stats-bar");
    clear(statsBar);
    const merged = NODES.filter(n => n.kind === "merge_succeeded" || n.kind === "merge_completed_external").length;
    const released = NODES.filter(n => n.kind === "release_completed").length;
    const overtakes = NODES.filter(n => n.kind === "overtake").length;
    const errors = NODES.filter(n => n.category === "error").length;
    const discards = NODES.filter(n => n.category === "discard").length;

    const chips = [
      { label: "ノード " + NODES.length, varName: "--c-intake" },
      { label: "Merge " + merged, varName: "--c-merge" },
      { label: "Release " + released, varName: "--c-release" },
      { label: "追い越し " + overtakes, varName: "--c-ci" },
      { label: "エラー/停止 " + errors, varName: "--c-error" },
      { label: "破棄 " + discards, varName: "--c-discard" }
    ];
    for (const c of chips) {
      const chip = el("span", { class: "stat-chip" });
      const dot = el("span", { class: "dot" });
      dot.style.background = "var(" + c.varName + ")";
      chip.appendChild(dot);
      chip.appendChild(document.createTextNode(c.label));
      statsBar.appendChild(chip);
    }

    const legend = document.getElementById("legend-bar");
    clear(legend);
    for (const [key, cfg] of Object.entries(EDGE_STYLE)) {
      const item = el("span", { class: "legend-item" });
      const line = el("span", { class: "legend-line" + (cfg.dash === "6,4" || cfg.dash === "4,4" ? " dashed" : cfg.dash === "2,4" ? " dotted" : "") });
      line.style.borderTopColor = "var(" + cfg.colorVar + ")";
      item.appendChild(line);
      item.appendChild(document.createTextNode(cfg.label));
      legend.appendChild(item);
    }
  }

  function initFilters() {
    const repoSel = document.getElementById("filter-repo");
    const repoWrap = document.getElementById("wrap-repo");
    const repos = Array.from(new Set(NODES.map(n => n.repo).filter(Boolean))).sort();
    if (repos.length <= 1) {
      repoWrap.style.display = "none";
    } else {
      repoWrap.style.display = "";
      clear(repoSel);
      repoSel.appendChild(el("option", { value: "" }, "すべての repo"));
      for (const r of repos) repoSel.appendChild(el("option", { value: r }, r.replace(/^github\.com\//, "")));
      repoSel.addEventListener("change", () => { state.repo = repoSel.value; render(); });
    }

    const prSel = document.getElementById("filter-pr");
    const prs = Array.from(new Set(NODES.flatMap(n => [
      ...(n.pr ? [n.pr] : []),
      ...(Array.isArray(n.prs) ? n.prs : []),
      ...(Array.isArray(n.overtaken_prs) ? n.overtaken_prs : [])
    ]))).sort((a, b) => a - b);
    clear(prSel);
    prSel.appendChild(el("option", { value: "" }, "すべての PR"));
    for (const p of prs) prSel.appendChild(el("option", { value: String(p) }, "#" + p));
    prSel.addEventListener("change", () => { state.pr = prSel.value; render(); });

    const callerSel = document.getElementById("filter-caller");
    const callerLanes = LANES.filter(l => l.kind === "caller");
    clear(callerSel);
    callerSel.appendChild(el("option", { value: "" }, "すべての会話"));
    for (const l of callerLanes) callerSel.appendChild(el("option", { value: l.id }, l.label));
    callerSel.addEventListener("change", () => { state.caller = callerSel.value; render(); });

    const searchInput = document.getElementById("filter-search");
    searchInput.addEventListener("input", () => { state.search = searchInput.value.trim().toLowerCase(); render(); });

    document.getElementById("btn-reset").addEventListener("click", () => {
      state.repo = "";
      state.pr = "";
      state.caller = "";
      state.search = "";
      state.enabledCats = new Set(CATS.map(c => c.id));
      state.selectedNodeId = null;
      state.selectedEdgeId = null;
      repoSel.value = "";
      prSel.value = "";
      callerSel.value = "";
      searchInput.value = "";
      renderCategoryPills();
      render();
    });

    document.getElementById("btn-theme").addEventListener("click", () => {
      state.dark = !state.dark;
      document.documentElement.setAttribute("data-theme", state.dark ? "dark" : "light");
      document.getElementById("btn-theme").textContent = state.dark ? "ライト切替" : "ダーク切替";
      render();
    });

    renderCategoryPills();
  }

  function renderCategoryPills() {
    const host = document.getElementById("cat-pills");
    clear(host);
    for (const c of CATS) {
      const on = state.enabledCats.has(c.id);
      const pill = el("button", { type: "button", class: "pill " + (on ? "active" : "inactive") });
      const sw = el("span", { class: "sw" });
      sw.style.background = "var(" + c.colorVar + ")";
      pill.appendChild(sw);
      pill.appendChild(document.createTextNode(c.label));
      pill.addEventListener("click", () => {
        if (state.enabledCats.has(c.id)) state.enabledCats.delete(c.id);
        else state.enabledCats.add(c.id);
        renderCategoryPills();
        render();
      });
      host.appendChild(pill);
    }
  }

  function matchesNode(n) {
    if (!state.enabledCats.has(n.category)) return false;
    if (state.repo && n.repo !== state.repo) return false;
    if (state.pr) {
      const want = Number(state.pr);
      const hit = n.pr === want
        || (Array.isArray(n.prs) && n.prs.includes(want))
        || (Array.isArray(n.overtaken_prs) && n.overtaken_prs.includes(want));
      if (!hit) return false;
    }
    if (state.caller) {
      const hit = n.lane_id === state.caller
        || (Array.isArray(n.caller_lanes) && n.caller_lanes.includes(state.caller));
      if (!hit) return false;
    }
    if (state.search) {
      const hay = [
        n.title, n.reason, n.message, n.kind, n.repo, n.tag, n.worker,
        n.approved_head, n.prev_head, n.new_head, n.merge_sha,
        ...(Array.isArray(n.intent_ids) ? n.intent_ids : []),
        ...(Array.isArray(n.caller_labels) ? n.caller_labels : []),
        ...(Array.isArray(n.checks_pending) ? n.checks_pending : []),
        ...(Array.isArray(n.checks_failed) ? n.checks_failed : [])
      ].filter(Boolean).join(" ").toLowerCase();
      if (!hay.includes(state.search)) return false;
    }
    return true;
  }

  function computeConnected(visibleNodes, visibleEdges) {
    if (!state.selectedNodeId && !state.selectedEdgeId) return null;
    const nodeSet = new Set();
    const edgeSet = new Set();
    if (state.selectedEdgeId) {
      const e = visibleEdges.find(x => x.id === state.selectedEdgeId);
      if (e) {
        edgeSet.add(e.id);
        nodeSet.add(e.from);
        nodeSet.add(e.to);
      }
      return { nodeSet, edgeSet };
    }
    const start = state.selectedNodeId;
    nodeSet.add(start);
    // 上流・下流の因果連鎖を辿る
    const fwd = new Map();
    const rev = new Map();
    for (const e of visibleEdges) {
      if (!fwd.has(e.from)) fwd.set(e.from, []);
      fwd.get(e.from).push(e);
      if (!rev.has(e.to)) rev.set(e.to, []);
      rev.get(e.to).push(e);
    }
    const walk = (adj, pickNext) => {
      const q = [start];
      const seen = new Set([start]);
      while (q.length > 0) {
        const cur = q.shift();
        for (const e of (adj.get(cur) || [])) {
          edgeSet.add(e.id);
          const nxt = pickNext(e);
          if (!seen.has(nxt)) {
            seen.add(nxt);
            nodeSet.add(nxt);
            q.push(nxt);
          }
        }
      }
    };
    walk(fwd, e => e.to);
    walk(rev, e => e.from);
    return { nodeSet, edgeSet };
  }

  function render() {
    const visibleNodes = NODES.filter(matchesNode);
    const visibleIds = new Set(visibleNodes.map(n => n.id));
    const visibleEdges = EDGES.filter(e => visibleIds.has(e.from) && visibleIds.has(e.to));

    if (state.selectedNodeId && !visibleIds.has(state.selectedNodeId)) state.selectedNodeId = null;
    if (state.selectedEdgeId && !visibleEdges.some(e => e.id === state.selectedEdgeId)) state.selectedEdgeId = null;

    renderCanvas(visibleNodes, visibleEdges);
    renderInspector(visibleNodes, visibleEdges);
  }

  function renderCanvas(visibleNodes, visibleEdges) {
    const hdr = document.getElementById("lane-header");
    const host = document.getElementById("svg-host");
    clear(hdr);
    clear(host);

    if (visibleNodes.length === 0 || LANES.length === 0) {
      host.appendChild(el("div", { class: "empty-state" }, "表示するノードがありません (フィルタ条件またはログ日付を確認してください)"));
      return;
    }

    const TIME_W = 86;
    const LANE_W = 248;
    const CARD_W = 222;
    const CARD_H = 68;
    const ROW_H = 92;
    const DATE_H = 28;
    const PAD_TOP = 16;
    const PAD_BOTTOM = 24;
    const totalW = TIME_W + LANES.length * LANE_W + 24;

    // 固定スイムレーンヘッダ
    hdr.style.width = totalW + "px";
    const tHdr = el("div", { class: "lane-hdr-time" }, "時刻");
    tHdr.style.width = TIME_W + "px";
    hdr.appendChild(tHdr);
    const laneIndex = new Map();
    LANES.forEach((lane, i) => {
      laneIndex.set(lane.id, i);
      const col = el("div", { class: "lane-hdr-col kind-" + lane.kind });
      col.style.width = LANE_W + "px";
      col.appendChild(el("div", { class: "lane-hdr-title" }, lane.label));
      if (lane.sublabel) col.appendChild(el("div", { class: "lane-hdr-sub" }, lane.sublabel));
      hdr.appendChild(col);
    });

    // 日付区切りを計算しつつ Y 座標を割り当て
    const multiDay = new Set(visibleNodes.map(n => n.date).filter(Boolean)).size > 1;
    const pos = new Map();
    const dateBanners = [];
    let y = PAD_TOP;
    let prevDate = "";
    for (const n of visibleNodes) {
      if (multiDay && n.date && n.date !== prevDate) {
        dateBanners.push({ y, date: n.date });
        y += DATE_H;
        prevDate = n.date;
      }
      const li = laneIndex.has(n.lane_id) ? laneIndex.get(n.lane_id) : 0;
      const cx = TIME_W + li * LANE_W + LANE_W / 2;
      const cy = y + CARD_H / 2;
      pos.set(n.id, { x: cx - CARD_W / 2, y, cx, cy, laneIdx: li });
      y += ROW_H;
    }
    const totalH = y + PAD_BOTTOM;

    const connected = computeConnected(visibleNodes, visibleEdges);
    const svg = svgEl("svg", {
      width: totalW,
      height: totalH,
      viewBox: "0 0 " + totalW + " " + totalH,
      role: "img",
      "aria-label": "pjp mq 意思決定スイムレーン図"
    });

    // 矢印マーカー定義
    const defs = svgEl("defs");
    for (const [key, cfg] of Object.entries(EDGE_STYLE)) {
      const m = svgEl("marker", {
        id: "arrow-" + key,
        viewBox: "0 0 10 10",
        refX: "8.5",
        refY: "5",
        markerWidth: "7",
        markerHeight: "7",
        orient: "auto-start-reverse"
      });
      m.appendChild(svgEl("path", { d: "M 0 1.2 L 9 5 L 0 8.8 z", fill: cssVar(cfg.colorVar) }));
      defs.appendChild(m);
    }
    // 緑の return 矢印 (release 完了等)
    const mOk = svgEl("marker", {
      id: "arrow-return-ok",
      viewBox: "0 0 10 10",
      refX: "8.5",
      refY: "5",
      markerWidth: "7",
      markerHeight: "7",
      orient: "auto-start-reverse"
    });
    mOk.appendChild(svgEl("path", { d: "M 0 1.2 L 9 5 L 0 8.8 z", fill: cssVar("--c-merge") }));
    defs.appendChild(mOk);
    svg.appendChild(defs);

    // レーン背景・縦ガイド線
    const bgGroup = svgEl("g");
    const railColor = cssVar("--rail");
    const rowAlt = cssVar("--row-alt");
    LANES.forEach((lane, i) => {
      const lx = TIME_W + i * LANE_W;
      bgGroup.appendChild(svgEl("line", {
        x1: lx, y1: 0, x2: lx, y2: totalH,
        stroke: railColor, "stroke-width": "1"
      }));
      const center = lx + LANE_W / 2;
      bgGroup.appendChild(svgEl("line", {
        x1: center, y1: 0, x2: center, y2: totalH,
        stroke: railColor, "stroke-width": "1", "stroke-dasharray": "4,6"
      }));
    });
    bgGroup.appendChild(svgEl("line", {
      x1: TIME_W + LANES.length * LANE_W, y1: 0, x2: TIME_W + LANES.length * LANE_W, y2: totalH,
      stroke: railColor, "stroke-width": "1"
    }));
    visibleNodes.forEach((n, idx) => {
      const p = pos.get(n.id);
      if (idx % 2 === 1) {
        bgGroup.appendChild(svgEl("rect", {
          x: 0, y: p.y - 10, width: totalW, height: ROW_H,
          fill: rowAlt
        }));
      }
      bgGroup.appendChild(svgEl("text", {
        x: TIME_W - 10, y: p.cy + 4,
        "text-anchor": "end",
        fill: cssVar("--muted"),
        "font-family": "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
        "font-size": "11"
      }, n.time || ""));
    });
    for (const b of dateBanners) {
      bgGroup.appendChild(svgEl("rect", {
        x: 6, y: b.y + 2, width: totalW - 18, height: 22, rx: 6,
        fill: cssVar("--surface-2"), stroke: cssVar("--border")
      }));
      bgGroup.appendChild(svgEl("text", {
        x: 18, y: b.y + 17,
        fill: cssVar("--muted"), "font-size": "11.5", "font-weight": "700"
      }, b.date));
    }
    svg.appendChild(bgGroup);

    // エッジ描画
    const nodeById = new Map(visibleNodes.map(n => [n.id, n]));
    const edgeGroup = svgEl("g");
    for (const e of visibleEdges) {
      const p1 = pos.get(e.from);
      const p2 = pos.get(e.to);
      if (!p1 || !p2) continue;
      const targetNode = nodeById.get(e.to);
      const cfg = EDGE_STYLE[e.kind] || EDGE_STYLE.flow;
      const isReturnOk = e.kind === "return" && targetNode && targetNode.category !== "error";
      const strokeColor = isReturnOk ? cssVar("--c-merge") : cssVar(cfg.colorVar);
      const markerId = isReturnOk ? "arrow-return-ok" : ("arrow-" + (EDGE_STYLE[e.kind] ? e.kind : "flow"));
      const isSelected = state.selectedEdgeId === e.id;
      const isDim = connected && !connected.edgeSet.has(e.id);

      let pathD = "";
      let lx = 0;
      let ly = 0;
      if (p1.laneIdx === p2.laneIdx) {
        const startY = p1.y + CARD_H;
        const endY = p2.y - 3;
        const gap = endY - startY;
        if (gap <= 34) {
          pathD = "M " + p1.cx + " " + startY + " L " + p2.cx + " " + endY;
          lx = p1.cx + 4;
          ly = (startY + endY) / 2;
        } else {
          // 長い同一レーン接続はカード右脇を迂回して他カードとの重なりを避ける
          const bendX = p1.x + CARD_W + 14;
          pathD = "M " + (p1.x + CARD_W) + " " + p1.cy
            + " C " + (bendX + 12) + " " + p1.cy + ", " + (bendX + 12) + " " + p2.cy + ", " + (p2.x + CARD_W + 3) + " " + p2.cy;
          lx = bendX + 4;
          ly = (p1.cy + p2.cy) / 2;
        }
      } else {
        const goingRight = p2.laneIdx > p1.laneIdx;
        const sx = goingRight ? (p1.x + CARD_W) : p1.x;
        const sy = p1.cy;
        const ex = goingRight ? (p2.x - 3) : (p2.x + CARD_W + 3);
        const ey = p2.cy;
        const dx = Math.max(40, Math.abs(ex - sx) * 0.45);
        const c1x = goingRight ? (sx + dx) : (sx - dx);
        const c2x = goingRight ? (ex - dx) : (ex + dx);
        pathD = "M " + sx + " " + sy + " C " + c1x + " " + sy + ", " + c2x + " " + ey + ", " + ex + " " + ey;
        lx = (sx + ex) / 2;
        ly = (sy + ey) / 2 - 4;
      }

      const g = svgEl("g", { class: "svg-edge" + (isDim ? " dimmed" : "") });
      // クリックしやすい透明ヒットパス
      g.appendChild(svgEl("path", {
        d: pathD, fill: "none", stroke: "transparent", "stroke-width": "14"
      }));
      g.appendChild(svgEl("path", {
        d: pathD,
        fill: "none",
        stroke: strokeColor,
        "stroke-width": isSelected ? "3.2" : "2",
        "stroke-dasharray": cfg.dash || null,
        "marker-end": "url(#" + markerId + ")"
      }));
      if (e.label && (p1.laneIdx !== p2.laneIdx || e.kind === "overtake")) {
        const lblText = truncate(e.label, 18);
        const lw = Math.max(44, lblText.length * 7.4 + 12);
        g.appendChild(svgEl("rect", {
          x: lx - lw / 2, y: ly - 10, width: lw, height: 17, rx: 8,
          fill: cssVar("--surface"), stroke: strokeColor, "stroke-width": "1"
        }));
        g.appendChild(svgEl("text", {
          x: lx, y: ly + 2,
          "text-anchor": "middle",
          fill: strokeColor, "font-size": "10", "font-weight": "600"
        }, lblText));
      }
      g.addEventListener("click", (ev) => {
        ev.stopPropagation();
        state.selectedEdgeId = e.id;
        state.selectedNodeId = null;
        render();
      });
      edgeGroup.appendChild(g);
    }
    svg.appendChild(edgeGroup);

    // ノードカード描画
    const nodeGroup = svgEl("g");
    const surfaceColor = cssVar("--surface");
    const borderColor = cssVar("--border");
    const textColor = cssVar("--text");
    const mutedColor = cssVar("--muted");

    for (const n of visibleNodes) {
      const p = pos.get(n.id);
      const cat = CAT_MAP[n.category] || CATS[1];
      const accent = cssVar(cat.colorVar);
      const isSelected = state.selectedNodeId === n.id;
      const isDim = connected && !connected.nodeSet.has(n.id);
      const g = svgEl("g", { class: "svg-node" + (isDim ? " dimmed" : "") });

      // カード本体
      g.appendChild(svgEl("rect", {
        x: p.x, y: p.y, width: CARD_W, height: CARD_H, rx: 9,
        fill: surfaceColor,
        stroke: isSelected ? accent : borderColor,
        "stroke-width": isSelected ? "2.5" : "1.2",
        "stroke-dasharray": n.category === "discard" ? "5,3" : null
      }));
      // 左アクセントバー
      g.appendChild(svgEl("rect", {
        x: p.x, y: p.y, width: 6, height: CARD_H, rx: 3,
        fill: accent
      }));
      // 上段: カテゴリバッジ + PR バッジ + シーケンス番号
      const badgeText = cat.label;
      const bw = Math.max(36, badgeText.length * 7.2 + 12);
      g.appendChild(svgEl("rect", {
        x: p.x + 12, y: p.y + 7, width: bw, height: 16, rx: 8,
        fill: accent
      }));
      g.appendChild(svgEl("text", {
        x: p.x + 12 + bw / 2, y: p.y + 18.5,
        "text-anchor": "middle", fill: "#ffffff", "font-size": "9.5", "font-weight": "700"
      }, badgeText));

      if (n.pr) {
        const prText = "#" + n.pr;
        const pw = Math.max(28, prText.length * 6.8 + 10);
        const px = p.x + 16 + bw;
        g.appendChild(svgEl("rect", {
          x: px, y: p.y + 7, width: pw, height: 16, rx: 8,
          fill: cssVar("--surface-2"), stroke: borderColor
        }));
        g.appendChild(svgEl("text", {
          x: px + pw / 2, y: p.y + 18.5,
          "text-anchor": "middle", fill: textColor, "font-size": "9.5", "font-weight": "700"
        }, prText));
      } else if (n.tag) {
        const tText = truncate(n.tag, 12);
        const tw = Math.max(34, tText.length * 6.4 + 10);
        const tx = p.x + 16 + bw;
        g.appendChild(svgEl("rect", {
          x: tx, y: p.y + 7, width: tw, height: 16, rx: 8,
          fill: cssVar("--surface-2"), stroke: borderColor
        }));
        g.appendChild(svgEl("text", {
          x: tx + tw / 2, y: p.y + 18.5,
          "text-anchor": "middle", fill: textColor, "font-size": "9.5", "font-weight": "700"
        }, tText));
      }

      g.appendChild(svgEl("text", {
        x: p.x + CARD_W - 8, y: p.y + 18,
        "text-anchor": "end", fill: mutedColor,
        "font-family": "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
        "font-size": "9.5"
      }, "#" + n.seq));

      // 中段: タイトル
      g.appendChild(svgEl("text", {
        x: p.x + 13, y: p.y + 39,
        fill: textColor, "font-size": "12", "font-weight": "700"
      }, truncate(n.title, 22)));

      // 下段: 理由の 1 行プレビュー
      const subLine = n.reason && n.reason !== n.title ? n.reason : (n.message || "");
      g.appendChild(svgEl("text", {
        x: p.x + 13, y: p.y + 56,
        fill: mutedColor, "font-size": "10.5"
      }, truncate(subLine, 26)));

      g.addEventListener("click", (ev) => {
        ev.stopPropagation();
        state.selectedNodeId = n.id;
        state.selectedEdgeId = null;
        render();
      });
      nodeGroup.appendChild(g);
    }
    svg.appendChild(nodeGroup);

    svg.addEventListener("click", () => {
      if (state.selectedNodeId || state.selectedEdgeId) {
        state.selectedNodeId = null;
        state.selectedEdgeId = null;
        render();
      }
    });
    host.appendChild(svg);
  }

  function renderInspector(visibleNodes, visibleEdges) {
    const insp = document.getElementById("inspector");
    clear(insp);

    if (state.selectedNodeId) {
      const n = visibleNodes.find(x => x.id === state.selectedNodeId);
      if (n) {
        renderNodeInspector(insp, n, visibleNodes, visibleEdges);
        return;
      }
    }
    if (state.selectedEdgeId) {
      const e = visibleEdges.find(x => x.id === state.selectedEdgeId);
      if (e) {
        renderEdgeInspector(insp, e, visibleNodes);
        return;
      }
    }

    // 未選択時: 概要 + 注目イベントへのクイックジャンプ
    insp.appendChild(el("h2", { class: "insp-title" }, "詳細インスペクタ"));
    insp.appendChild(el("p", { class: "subtitle" }, "左の図のノードまたは矢印をクリックすると、時刻・判断理由・返却メッセージ・SHA・試行回数・因果リンクを表示します。"));

    const notable = visibleNodes.filter(n =>
      n.category === "error" || n.category === "discard" || n.kind === "overtake" || n.kind === "release_completed" || n.kind === "release_tag_created"
    );
    if (notable.length > 0) {
      const sec = el("div", { class: "insp-section" });
      sec.appendChild(el("h3", null, "注目イベント (" + notable.length + " 件)"));
      const list = el("div", { class: "jump-list" });
      for (const n of notable) {
        const cat = CAT_MAP[n.category] || CATS[1];
        const btn = el("button", { type: "button", class: "jump-btn" });
        const sw = el("span", { class: "insp-badge" }, cat.label);
        sw.style.background = "var(" + cat.colorVar + ")";
        btn.appendChild(sw);
        btn.appendChild(el("span", { class: "jump-time" }, n.time || ""));
        btn.appendChild(el("span", { class: "jump-text" }, n.title));
        btn.addEventListener("click", () => {
          state.selectedNodeId = n.id;
          state.selectedEdgeId = null;
          render();
        });
        list.appendChild(btn);
      }
      sec.appendChild(list);
      insp.appendChild(sec);
    }
  }

  function addRow(dl, label, value, isMono) {
    if (value === null || value === undefined || value === "") return;
    dl.appendChild(el("dt", null, label));
    dl.appendChild(el("dd", isMono ? { class: "mono" } : null, value));
  }

  function renderNodeInspector(insp, n, visibleNodes, visibleEdges) {
    const cat = CAT_MAP[n.category] || CATS[1];
    const hdr = el("div", { class: "insp-header" });
    const badge = el("span", { class: "insp-badge" }, cat.label);
    badge.style.background = "var(" + cat.colorVar + ")";
    hdr.appendChild(badge);
    hdr.appendChild(el("span", { class: "insp-kind" }, n.kind));
    insp.appendChild(hdr);

    insp.appendChild(el("h2", { class: "insp-title" }, "#" + n.seq + " " + n.title));

    if (n.reason) {
      const box = el("div", { class: "insp-callout" + (n.category === "error" ? " error" : n.category === "discard" ? " discard" : "") });
      box.appendChild(el("div", { class: "insp-callout-label" }, "判断理由 / 要約"));
      box.appendChild(el("div", null, n.reason));
      insp.appendChild(box);
    }
    if (n.message) {
      const box = el("div", { class: "insp-callout" + (n.category === "error" ? " error" : "") });
      box.appendChild(el("div", { class: "insp-callout-label" }, "返却メッセージ / 詳細"));
      box.appendChild(el("div", null, n.message));
      insp.appendChild(box);
    }

    const laneObj = LANES.find(l => l.id === n.lane_id);
    const dl = el("dl", { class: "insp-dl" });
    addRow(dl, "時刻", n.at, true);
    addRow(dl, "Repo", n.repo, true);
    addRow(dl, "レーン", laneObj ? laneObj.label : n.lane_id, false);
    if (n.pr) addRow(dl, "対象 PR", "#" + n.pr, true);
    if (Array.isArray(n.prs) && n.prs.length > 0) addRow(dl, "関連 PR", n.prs.map(p => "#" + p).join(", "), true);
    if (Array.isArray(n.overtaken_prs) && n.overtaken_prs.length > 0) addRow(dl, "追い越し対象", n.overtaken_prs.map(p => "#" + p).join(", "), true);
    if (Array.isArray(n.intent_ids) && n.intent_ids.length > 0) addRow(dl, "intent_id", n.intent_ids.join(", "), true);
    if (Array.isArray(n.caller_labels) && n.caller_labels.length > 0) addRow(dl, "会話 / 返却先", n.caller_labels.join(" · "), false);
    if (n.event_kind) addRow(dl, "event_kind", n.event_kind, true);
    if (n.attempt) addRow(dl, "試行回数", n.max_attempts ? (n.attempt + " / " + n.max_attempts) : String(n.attempt), true);
    if (n.base_ref) addRow(dl, "base branch", n.base_ref, true);
    if (n.approved_head) addRow(dl, "承認 head", shortSha(n.approved_head) + " (" + n.approved_head + ")", true);
    if (n.prev_head && n.prev_head !== n.approved_head) addRow(dl, "旧/対象 head", shortSha(n.prev_head) + " (" + n.prev_head + ")", true);
    if (n.new_head) addRow(dl, "新 head", shortSha(n.new_head) + " (" + n.new_head + ")", true);
    if (n.base_parent) addRow(dl, "第2親 (base)", shortSha(n.base_parent) + " (" + n.base_parent + ")", true);
    if (n.merge_sha) addRow(dl, "merge SHA", shortSha(n.merge_sha) + " (" + n.merge_sha + ")", true);
    if (n.method) addRow(dl, "merge 方式", n.method, true);
    if (n.tag) addRow(dl, "タグ", n.tag, true);
    if (n.strategy) addRow(dl, "release 戦略", n.strategy, true);
    if (n.mode) addRow(dl, "release mode", n.mode, true);
    if (n.worker) addRow(dl, "ワーカー", n.worker, true);
    if (n.lease_owner) addRow(dl, "占有札 owner", n.lease_owner, true);
    if (n.lease_purpose) addRow(dl, "占有札 purpose", n.lease_purpose, true);
    if (Array.isArray(n.checks_pending) && n.checks_pending.length > 0) addRow(dl, "実行中 CI", n.checks_pending.join(", "), true);
    if (Array.isArray(n.checks_failed) && n.checks_failed.length > 0) addRow(dl, "失敗 CI", n.checks_failed.join(", "), true);
    addRow(dl, "ログ種別", n.raw_what, true);

    if (isSafeHttpUrl(n.url)) {
      dl.appendChild(el("dt", null, "リンク"));
      const dd = el("dd");
      const a = el("a", {
        class: "insp-link",
        href: n.url.trim(),
        target: "_blank",
        rel: "noopener noreferrer"
      }, n.url.trim());
      dd.appendChild(a);
      dl.appendChild(dd);
    }
    insp.appendChild(dl);

    // 前後の因果エッジ
    const nodeById = new Map(visibleNodes.map(x => [x.id, x]));
    const incoming = visibleEdges.filter(e => e.to === n.id);
    const outgoing = visibleEdges.filter(e => e.from === n.id);

    const renderLinks = (heading, edgeList, pickPeer) => {
      if (edgeList.length === 0) return;
      const sec = el("div", { class: "insp-section" });
      sec.appendChild(el("h3", null, heading));
      const list = el("div", { class: "jump-list" });
      for (const e of edgeList) {
        const peer = nodeById.get(pickPeer(e));
        if (!peer) continue;
        const btn = el("button", { type: "button", class: "jump-btn" });
        btn.appendChild(el("span", { class: "jump-time" }, "#" + peer.seq));
        btn.appendChild(el("span", { class: "jump-text" }, peer.title + (e.label ? (" [" + e.label + "]") : "")));
        btn.addEventListener("click", () => {
          state.selectedNodeId = peer.id;
          state.selectedEdgeId = null;
          render();
        });
        list.appendChild(btn);
      }
      sec.appendChild(list);
      insp.appendChild(sec);
    };
    renderLinks("前の因果 (入力)", incoming, e => e.from);
    renderLinks("次の因果 (出力)", outgoing, e => e.to);
  }

  function renderEdgeInspector(insp, e, visibleNodes) {
    const cfg = EDGE_STYLE[e.kind] || EDGE_STYLE.flow;
    const hdr = el("div", { class: "insp-header" });
    const badge = el("span", { class: "insp-badge" }, cfg.label);
    badge.style.background = "var(" + cfg.colorVar + ")";
    hdr.appendChild(badge);
    hdr.appendChild(el("span", { class: "insp-kind" }, e.kind));
    insp.appendChild(hdr);

    insp.appendChild(el("h2", { class: "insp-title" }, "因果エッジ " + (e.label || e.id)));
    const dl = el("dl", { class: "insp-dl" });
    addRow(dl, "エッジ ID", e.id, true);
    addRow(dl, "種別", e.kind, true);
    if (e.pr) addRow(dl, "関連 PR", "#" + e.pr, true);
    insp.appendChild(dl);

    const fromNode = visibleNodes.find(x => x.id === e.from);
    const toNode = visibleNodes.find(x => x.id === e.to);
    const sec = el("div", { class: "insp-section" });
    sec.appendChild(el("h3", null, "接続ノード"));
    const list = el("div", { class: "jump-list" });
    for (const [prefix, target] of [["起点", fromNode], ["終点", toNode]]) {
      if (!target) continue;
      const btn = el("button", { type: "button", class: "jump-btn" });
      btn.appendChild(el("span", { class: "jump-time" }, prefix + " #" + target.seq));
      btn.appendChild(el("span", { class: "jump-text" }, target.title));
      btn.addEventListener("click", () => {
        state.selectedNodeId = target.id;
        state.selectedEdgeId = null;
        render();
      });
      list.appendChild(btn);
    }
    sec.appendChild(list);
    insp.appendChild(sec);
  }

  initHeader();
  initFilters();
  render();
})();
"##;
