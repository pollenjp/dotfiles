// pjp-hub-panel の会話メモ節 (type "memo") の項目種別判定・Windows ローカルパス検証・安全な起動引数組み立て。
// herdr にも gpui にも触らない純粋計算だけを分け、node --test で直接検証できるようにする。
//
// 契約と安全性:
// - memoKindOf(item): 明示の kind ("path" | "url" | "text"、大小文字無視) があればそれ、省略・不正値なら value から自動判定
// - isWindowsLocalPath(value): ドライブ文字 (C:\... / C:/...) または UNC (\\server\share...) を受理し、制御文字・二重引用符・
//   ドライブ文字以外のコロン (NTFS ADS) を拒否する
// - canOpenLocalPath(value): 安全なデータファイル拡張子ホワイトリスト (SAFE_OPEN_EXTS) または拡張子なしのディレクトリ候補のみ true。
//   実行可能ファイル・スクリプト・ショートカット (.exe/.ps1/.bat/.cmd/.lnk 等) は false
// - buildOpenLocalArgs(path, mode): Windows PowerShell 5.1 の -Command は後ろの引数を結合して PowerShell 文として解釈するため、
//   パス文字列をそのまま埋めず ASCII 数値コードポイント配列 ([char]::ConvertFromUtf32($_)) に変換して渡す。
//   mode "open" は PowerShell 側でも拡張子ホワイトリストを二重確認し、mode "folder" はカンマを含むパスで親ディレクトリを開く

const objOr = (v) => (v !== null && typeof v === "object" && !Array.isArray(v) ? v : {});
const strOf = (v) => (v == null ? "" : typeof v === "string" ? v : String(v));

export const SAFE_OPEN_EXTS = new Set([
  ".png",
  ".jpg",
  ".jpeg",
  ".gif",
  ".webp",
  ".svg",
  ".bmp",
  ".ico",
  ".pdf",
  ".txt",
  ".md",
  ".csv",
  ".tsv",
  ".json",
  ".yaml",
  ".yml",
  ".toml",
  ".xml",
  ".log",
  ".html",
  ".htm",
  ".mp4",
  ".webm",
  ".mov",
  ".mp3",
  ".wav",
  ".m4a",
]);

const PS_UTF8 = "$utf8 = [System.Text.UTF8Encoding]::new($false); try { [Console]::OutputEncoding = $utf8 } catch {}; $OutputEncoding = $utf8";
const PS_SAFE_EXTS = [...SAFE_OPEN_EXTS].map((e) => `'${e}'`).join(",");

// 任意の文字列を純 ASCII の PowerShell コードポイント復元式にする (引用符・$・&・;・改行・非 ASCII の影響を受けない)
export const psStr = (s) => {
  const pts = Array.from(String(s), (c) => c.codePointAt(0));
  return pts.length === 0 ? "''" : `-join (@(${pts.join(",")}) | ForEach-Object { [char]::ConvertFromUtf32($_) })`;
};

const isWebUrl = (v) => {
  if (typeof v !== "string") return false;
  const u = v.trim();
  return /^https?:\/\/[^\s/?#@\\]+(?:[/?#]\S*)?$/i.test(u) && !/[\u0000-\u001f\u007f]/.test(u);
};

export function isWindowsLocalPath(value) {
  if (typeof value !== "string") return false;
  const t = value.trim();
  if (t === "" || /[\u0000-\u001f\u007f"]/.test(t)) return false;
  if (/^[A-Za-z]:[\\/]/.test(t)) return !t.slice(2).includes(":");
  if (/^\\\\[^\\/\s]+\\[^\\/]+/.test(t)) return !t.includes(":");
  return false;
}

export function normalizeWinPath(value) {
  if (typeof value !== "string") return "";
  return value.trim().replace(/\//g, "\\");
}

export function memoKindOf(item) {
  const it = objOr(item);
  const explicit = strOf(it.kind).trim().toLowerCase();
  if (explicit === "path" || explicit === "url" || explicit === "text") return explicit;
  const val = strOf(it.value).trim();
  if (isWebUrl(val)) return "url";
  if (isWindowsLocalPath(val)) return "path";
  return "text";
}

export function canOpenLocalPath(value) {
  if (!isWindowsLocalPath(value)) return false;
  const norm = normalizeWinPath(value);
  if (norm.endsWith("\\")) return true;
  if (norm.startsWith("\\\\")) {
    const segs = norm.slice(2).split("\\").filter((s) => s !== "");
    if (segs.length <= 2) return true;
  }
  const base = norm.slice(norm.lastIndexOf("\\") + 1);
  if (base === "" || base === "." || base === "..") return true;
  const dot = base.lastIndexOf(".");
  if (dot < 0) return true;
  return SAFE_OPEN_EXTS.has(base.slice(dot).toLowerCase());
}

export function copyTextOf(item) {
  const it = objOr(item);
  const val = strOf(it.value).trim();
  return val !== "" ? val : strOf(it.label).trim();
}

// mode: "open" (安全なファイルは既定アプリ、ディレクトリはエクスプローラー) | "folder" (エクスプローラーで場所を開く)
// 返り: powershell.exe へ渡す引数配列、または不正・拒否時は null
export function buildOpenLocalArgs(path, mode) {
  if (mode !== "open" && mode !== "folder") return null;
  if (!isWindowsLocalPath(path)) return null;
  if (mode === "open" && !canOpenLocalPath(path)) return null;
  const norm = normalizeWinPath(path);
  const quoteDir = "$q = if ($d -match '^[A-Za-z]:\\\\$') { $d } else { '\"' + $d.TrimEnd('\\') + '\"' }";
  const body =
    mode === "open"
      ? [
          "if ($it.PSIsContainer) {",
          "  $d = $it.FullName;",
          `  ${quoteDir};`,
          "  Start-Process -FilePath explorer.exe -ArgumentList $q;",
          "} else {",
          `  $safe = @(${PS_SAFE_EXTS});`,
          "  $ext = $it.Extension.ToLowerInvariant();",
          "  if ($safe -notcontains $ext) { Write-Output 'UNSAFE_EXT'; exit 3 }",
          "  Start-Process -FilePath $it.FullName;",
          "}",
        ].join(" ")
      : [
          "if ($it.PSIsContainer) {",
          "  $d = $it.FullName;",
          `  ${quoteDir};`,
          "  Start-Process -FilePath explorer.exe -ArgumentList $q;",
          "} else {",
          "  $full = $it.FullName;",
          "  if ($full.Contains(',')) {",
          "    $d = Split-Path -Parent $full;",
          `    ${quoteDir};`,
          "    Start-Process -FilePath explorer.exe -ArgumentList $q;",
          "  } else {",
          "    Start-Process -FilePath explorer.exe -ArgumentList ('/select,\"' + $full + '\"');",
          "  }",
          "}",
        ].join(" ");
  const ps = [
    "$ErrorActionPreference = 'Stop';",
    `${PS_UTF8};`,
    `$p = ${psStr(norm)};`,
    "if (-not (Test-Path -LiteralPath $p)) { Write-Output 'NOT_FOUND'; exit 2 }",
    "$it = Get-Item -LiteralPath $p -Force;",
    body,
  ].join(" ");
  return ["-NoProfile", "-NonInteractive", "-Command", ps];
}
