//! Orca の profile の db (`profile-state.db`。SQLite の WAL) を、Windows に入っている `winsqlite3.dll` で読む・書く PowerShell の本文。
//!
//! - runner は OS の API を外のコマンドで呼ぶ (C のコンパイラの要る crate を足さない) ので、PowerShell の `Add-Type` で `winsqlite3` を
//!   P/Invoke する。Windows PowerShell 5.1 でも読めるよう、C# は C# 5 の書き方にする
//! - 本文は ASCII だけで書き、パスと値は env で渡す (`DOTFILES_ORCA_*`)。payload は 16 進で受け取り、書く payload はファイルで渡す
//!   (大きさが command line と env の上限に届きうるため)
//! - 読む本文は db を読むだけ (`SQLITE_OPEN_READONLY`) で、ほかに、Node の `os.hostname()` と同じ字のホスト名
//!   (`[System.Net.Dns]::GetHostName()`)・印の token (新しい GUID)・渡した pid のうち生きているもの (作られた時刻と名前) を出す
//! - 書く本文は、`BEGIN IMMEDIATE` の中で quick_check・表の形の版・profile id・revision・settings の hash を確かめてから、settings の行
//!   (payload・revision・updated_at・content_hash) と meta の revision を書き、読み直して確かめてから COMMIT する (Orca の
//!   `writeProfileStateDomains` と同じ書き方)。確かめが合わなければ何も書かずに `conflict <わけ>` (終了コード 2)

use crate::process::{CommandSpec, Exit, Sys};
use std::path::Path;
use std::time::Duration;

/// PowerShell を待つ上限 (C# の compile と quick_check)
pub const PS_SECS: u64 = 120;

/// 読む本文が出したもの
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    /// このマシンのホスト名 (Node の `os.hostname()` と同じ字)
    pub host: String,
    /// 印に使う token (新しい GUID の小文字)
    pub token: String,
    /// 渡した pid のうち生きているもの
    pub alive: Vec<Alive>,
    /// db (無ければ None)
    pub db: Option<Db>,
}

/// 生きているプロセス 1 つ
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alive {
    pub pid: u32,
    /// 作られた時刻 (`Process.StartTime` の Unix の ms。読めなければ None)。同じプロセスを同じ求め方で読み直すと同じ値になる
    pub start_ms: Option<i64>,
    /// プロセスの名前 (`.exe` を除いたもの)
    pub name: String,
}

/// db から読んだもの (確かめるのは手順の側)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Db {
    /// db の頭の、読めたバイト数と 18・19 バイト目 (SQLite の書く版・読む版。WAL なら 2・2)
    pub header: [i64; 3],
    /// `immutable=1` で開いた (-wal・-shm が無かった。何も作らずに読む)
    pub immutable: bool,
    pub user_version: i64,
    pub tables: Vec<String>,
    /// profile_state_meta・profile_state_documents の列
    pub columns: Vec<Column>,
    /// profile_state_meta の profile_id・revision (key・typeof・値)
    pub meta: Vec<(String, String, String)>,
    /// profile_state_documents の domain (rowid の順)
    pub domains: Vec<String>,
    /// profile_state_document_parts_meta の settings の行の数 (表が無ければ None)
    pub parts_settings: Option<i64>,
    /// settings の行 (無ければ None)
    pub settings: Option<SettingsRow>,
}

/// 表の列 (`PRAGMA table_info`)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub table: String,
    pub name: String,
    pub ty: String,
    pub notnull: i64,
    pub pk: i64,
}

/// settings の行。数の列は typeof と字のまま (確かめるのは手順の側)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsRow {
    /// domain_version・revision・updated_at・content_hash・payload の typeof と字 (payload の字は空)
    pub cells: [(String, String); 5],
    pub payload: Vec<u8>,
}

/// 書いた結果
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Written {
    /// 書いた (新しい revision と updated_at)
    Done { revision: i64, updated_at: i64 },
    /// 確かめが合わず書かなかった (わけ)
    Conflict(String),
}

/// 本文の頭: 出力の形、`Say` (改行を空白にして 1 行で出す)、`winsqlite3` の P/Invoke (`DotfilesOrcaDb`)、`Q` (SQL を流して行を返す。
/// 字は UTF-8 のバイト列のまま)・`T` (バイト列を字に)。本文はこの後ろに続き、誤りは [`TAIL`] が `error: ` の行にして 1 で終える
const HEAD: &str = r##"[Console]::OutputEncoding = [Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'
$o = [Console]::Out
function Say([string]$s) { $o.WriteLine($s.Replace("`r", ' ').Replace("`n", ' ')) }
try {
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class DotfilesOrcaDb {
  const string L = "winsqlite3";
  [DllImport(L)] static extern int sqlite3_open_v2(byte[] f, out IntPtr db, int flags, IntPtr vfs);
  [DllImport(L)] static extern int sqlite3_close_v2(IntPtr db);
  [DllImport(L)] static extern int sqlite3_busy_timeout(IntPtr db, int ms);
  [DllImport(L)] static extern IntPtr sqlite3_errmsg(IntPtr db);
  [DllImport(L)] static extern int sqlite3_prepare_v2(IntPtr db, byte[] sql, int n, out IntPtr st, IntPtr tail);
  [DllImport(L)] static extern int sqlite3_step(IntPtr st);
  [DllImport(L)] static extern int sqlite3_finalize(IntPtr st);
  [DllImport(L)] static extern int sqlite3_bind_text(IntPtr st, int i, byte[] v, int n, IntPtr d);
  [DllImport(L)] static extern int sqlite3_bind_int64(IntPtr st, int i, long v);
  [DllImport(L)] static extern int sqlite3_column_count(IntPtr st);
  [DllImport(L)] static extern int sqlite3_column_type(IntPtr st, int i);
  [DllImport(L)] static extern long sqlite3_column_int64(IntPtr st, int i);
  [DllImport(L)] static extern double sqlite3_column_double(IntPtr st, int i);
  [DllImport(L)] static extern IntPtr sqlite3_column_blob(IntPtr st, int i);
  [DllImport(L)] static extern IntPtr sqlite3_column_text(IntPtr st, int i);
  [DllImport(L)] static extern int sqlite3_column_bytes(IntPtr st, int i);
  [DllImport(L)] static extern int sqlite3_changes(IntPtr db);
  static string Msg(IntPtr db) {
    IntPtr p = sqlite3_errmsg(db);
    if (p == IntPtr.Zero) return "";
    int n = 0;
    while (Marshal.ReadByte(p, n) != 0) n++;
    byte[] b = new byte[n];
    Marshal.Copy(p, b, 0, n);
    return Encoding.UTF8.GetString(b);
  }
  public static IntPtr Open(string path, bool write, bool immutable) {
    IntPtr db;
    string name = path;
    int flags = write ? 2 : 1;
    if (immutable) {
      string p = path.Replace('\\', '/');
      if (!p.StartsWith("/")) p = "/" + p;
      name = "file://" + p.Replace("%", "%25").Replace("?", "%3F").Replace("#", "%23") + "?immutable=1";
      flags |= 0x40;
    }
    int rc = sqlite3_open_v2(Encoding.UTF8.GetBytes(name + "\0"), out db, flags, IntPtr.Zero);
    if (rc != 0) { string m = Msg(db); sqlite3_close_v2(db); throw new Exception("sqlite3_open_v2 " + rc + ": " + m); }
    sqlite3_busy_timeout(db, 5000);
    return db;
  }
  public static void Close(IntPtr db) { sqlite3_close_v2(db); }
  public static int Changes(IntPtr db) { return sqlite3_changes(db); }
  public static List<object[]> Run(IntPtr db, string sql, object[] args) {
    IntPtr st;
    byte[] q = Encoding.UTF8.GetBytes(sql);
    if (sqlite3_prepare_v2(db, q, q.Length, out st, IntPtr.Zero) != 0) throw new Exception(Msg(db) + ": " + sql);
    try {
      for (int i = 0; i < args.Length; i++) {
        int bound;
        if (args[i] is long) bound = sqlite3_bind_int64(st, i + 1, (long)args[i]);
        else {
          byte[] b = args[i] is byte[] ? (byte[])args[i] : Encoding.UTF8.GetBytes((string)args[i]);
          bound = sqlite3_bind_text(st, i + 1, b, b.Length, new IntPtr(-1));
        }
        if (bound != 0) throw new Exception(Msg(db) + ": bind " + (i + 1));
      }
      List<object[]> rows = new List<object[]>();
      while (true) {
        int rc = sqlite3_step(st);
        if (rc == 101) return rows;
        if (rc != 100) throw new Exception(Msg(db) + ": " + sql);
        int n = sqlite3_column_count(st);
        object[] row = new object[n];
        for (int c = 0; c < n; c++) {
          int t = sqlite3_column_type(st, c);
          if (t == 1) row[c] = sqlite3_column_int64(st, c);
          else if (t == 2) row[c] = sqlite3_column_double(st, c);
          else if (t == 5) row[c] = null;
          else {
            IntPtr p = t == 3 ? sqlite3_column_text(st, c) : sqlite3_column_blob(st, c);
            int len = sqlite3_column_bytes(st, c);
            byte[] b = new byte[len];
            if (len > 0) Marshal.Copy(p, b, 0, len);
            row[c] = b;
          }
        }
        rows.Add(row);
      }
    } finally { sqlite3_finalize(st); }
  }
}
'@
function Q([string]$sql, [object[]]$a = @()) { return ,([DotfilesOrcaDb]::Run($db, $sql, $a)) }
function T($v) { if ($v -is [byte[]]) { return [Text.Encoding]::UTF8.GetString($v) } else { return [string]$v } }
"##;

/// 本文の末尾 (受け止めた誤りを `error: ` の行にして 1 で終える)
const TAIL: &str = r#"
} catch {
  Say ('error: ' + $_.Exception.Message)
  exit 1
}"#;

/// 読む本文 (`DOTFILES_ORCA_DB`・`DOTFILES_ORCA_PIDS` (`,` 区切り))。出す行は `host`・`token`・`alive <pid> <作られた時刻 (ms) か -> <名前>`・`db missing` か、
/// `user_version`・`journal_mode`・`table`・`column <表> <列> <型> <notnull> <pk>`・`meta <key> <typeof> <値>`・`domain`・
/// `parts_settings <数>|absent`・`settings <typeof と値の 4 組> <payload の typeof>`・`payload <16 進>`
const READ_BODY: &str = r#"Say ('host ' + [System.Net.Dns]::GetHostName())
Say ('token ' + [guid]::NewGuid().ToString())
foreach ($p in (([string]$env:DOTFILES_ORCA_PIDS) -split ',')) {
  if (-not $p) { continue }
  $proc = Get-Process -Id ([int]$p) -ErrorAction SilentlyContinue
  if ($proc) {
    $start = '-'
    try { $start = [string](New-Object DateTimeOffset -ArgumentList $proc.StartTime).ToUnixTimeMilliseconds() } catch { }
    Say ('alive ' + $p + ' ' + $start + ' ' + $proc.ProcessName)
  }
}
$path = [string]$env:DOTFILES_ORCA_DB
if (-not [IO.File]::Exists($path)) { Say 'db missing'; exit 0 }
$fs = [IO.File]::Open($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]'ReadWrite, Delete')
try { $hd = New-Object byte[] 100; $n = $fs.Read($hd, 0, 100) } finally { $fs.Dispose() }
Say ('header ' + $n + ' ' + $hd[18] + ' ' + $hd[19])
$shared = [IO.File]::Exists($path + '-wal') -or [IO.File]::Exists($path + '-shm')
if ($shared) { Say 'open shared' } else { Say 'open immutable' }
$db = [DotfilesOrcaDb]::Open($path, $false, -not $shared)
try {
  Say ('user_version ' + (Q 'PRAGMA user_version')[0][0])
  $tables = @()
  foreach ($r in (Q "SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")) { $tables += (T $r[0]); Say ('table ' + (T $r[0])) }
  foreach ($t in @('profile_state_meta', 'profile_state_documents')) {
    if ($tables -notcontains $t) { continue }
    foreach ($r in (Q ('PRAGMA table_info(' + $t + ')'))) { Say ('column ' + $t + ' ' + (T $r[1]) + ' ' + (T $r[2]) + ' ' + $r[3] + ' ' + $r[5]) }
  }
  if ($tables -contains 'profile_state_meta') {
    foreach ($r in (Q "SELECT key, typeof(value), value FROM profile_state_meta WHERE key IN ('profile_id', 'revision') ORDER BY key")) {
      Say ('meta ' + (T $r[0]) + ' ' + (T $r[1]) + ' ' + (T $r[2]))
    }
  }
  if ($tables -contains 'profile_state_documents') {
    foreach ($r in (Q 'SELECT domain FROM profile_state_documents ORDER BY rowid')) { Say ('domain ' + (T $r[0])) }
    foreach ($r in (Q "SELECT typeof(domain_version), domain_version, typeof(revision), revision, typeof(updated_at), updated_at, typeof(content_hash), content_hash, typeof(payload), payload FROM profile_state_documents WHERE domain = 'settings'")) {
      Say ('settings ' + ((0..8 | ForEach-Object { T $r[$_] }) -join ' '))
      if ($r[9] -is [byte[]]) { Say ('payload ' + [BitConverter]::ToString([byte[]]$r[9]).Replace('-', '')) }
    }
  }
  if ($tables -contains 'profile_state_document_parts_meta') {
    Say ('parts_settings ' + (Q "SELECT count(*) FROM profile_state_document_parts_meta WHERE domain = 'settings'")[0][0])
  } else { Say 'parts_settings absent' }
} finally { [DotfilesOrcaDb]::Close($db) }
exit 0"#;

/// 書く本文 (`DOTFILES_ORCA_DB`・`DOTFILES_ORCA_PROFILE_ID`・`DOTFILES_ORCA_REVISION` (読んだ revision)・`DOTFILES_ORCA_OLD_HASH`・
/// `DOTFILES_ORCA_NEW_HASH`・`DOTFILES_ORCA_PAYLOAD` (書く payload のファイル))。出す行は `written <revision> <updated_at>` (0) か
/// `conflict <わけ>` (2)
const WRITE_BODY: &str = r#"$payload = [IO.File]::ReadAllBytes([string]$env:DOTFILES_ORCA_PAYLOAD)
$sha = [Security.Cryptography.SHA256]::Create()
$hash = (($sha.ComputeHash($payload) | ForEach-Object { $_.ToString('x2') }) -join '')
$rev = [long]$env:DOTFILES_ORCA_REVISION
$next = $rev + 1
$old = [string]$env:DOTFILES_ORCA_OLD_HASH
$out = ''
$code = 0
if ($hash -ne [string]$env:DOTFILES_ORCA_NEW_HASH) { Say 'conflict payload-hash'; exit 2 }
$db = [DotfilesOrcaDb]::Open([string]$env:DOTFILES_ORCA_DB, $true, $false)
try {
  [void](Q 'PRAGMA synchronous = FULL')
  [void](Q 'BEGIN IMMEDIATE')
  $committed = $false
  try {
    $why = ''
    $check = Q 'PRAGMA quick_check'
    if ($check.Count -ne 1 -or (T $check[0][0]) -ne 'ok') { $why = 'quick-check' }
    if (-not $why -and [long]((Q 'PRAGMA user_version')[0][0]) -ne 3) { $why = 'user-version' }
    if (-not $why) {
      $m = @{}
      foreach ($r in (Q "SELECT key, value FROM profile_state_meta WHERE key IN ('profile_id', 'revision')")) { $m[(T $r[0])] = (T $r[1]) }
      if ($m['profile_id'] -cne [string]$env:DOTFILES_ORCA_PROFILE_ID) { $why = 'profile-id' }
      elseif ($m['revision'] -cne [string]$rev) { $why = 'revision' }
    }
    if (-not $why) {
      $s = Q "SELECT content_hash, typeof(payload), revision FROM profile_state_documents WHERE domain = 'settings'"
      if ($s.Count -ne 1 -or (T $s[0][0]) -cne $old -or (T $s[0][1]) -cne 'text' -or [long]$s[0][2] -gt $rev) { $why = 'settings-row' }
    }
    if (-not $why) {
      $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
      [void](Q "UPDATE profile_state_documents SET payload = ?1, revision = ?2, updated_at = ?3, content_hash = ?4 WHERE domain = 'settings' AND content_hash = ?5" @($payload, [long]$next, [long]$now, $hash, $old))
      if ([DotfilesOrcaDb]::Changes($db) -ne 1) { $why = 'update-settings' }
    }
    if (-not $why) {
      [void](Q "UPDATE profile_state_meta SET value = ?1 WHERE key = 'revision' AND value = ?2" @([string]$next, [string]$rev))
      if ([DotfilesOrcaDb]::Changes($db) -ne 1) { $why = 'update-revision' }
    }
    if (-not $why) {
      $v = Q "SELECT payload, content_hash, revision, typeof(payload) FROM profile_state_documents WHERE domain = 'settings'"
      $same = $v.Count -eq 1 -and (T $v[0][3]) -ceq 'text' -and [Convert]::ToBase64String([byte[]]$v[0][0]) -ceq [Convert]::ToBase64String($payload) -and (T $v[0][1]) -ceq $hash -and [long]$v[0][2] -eq $next
      if (-not $same) { $why = 'verify' }
    }
    if ($why) { $out = 'conflict ' + $why; $code = 2 }
    else {
      [void](Q 'COMMIT')
      $committed = $true
      $out = 'written ' + $next + ' ' + $now
    }
  } finally {
    if (-not $committed) { try { [void](Q 'ROLLBACK') } catch { } }
  }
} finally { [DotfilesOrcaDb]::Close($db) }
Say $out
exit $code"#;

/// 読む本文 (頭と末尾を付けたもの)
pub fn read_script() -> String {
    format!("{HEAD}{READ_BODY}{TAIL}")
}

/// 書く本文 (頭と末尾を付けたもの)
pub fn write_script() -> String {
    format!("{HEAD}{WRITE_BODY}{TAIL}")
}

/// 本文を流すコマンド
fn command(shell: &Path, script: &str) -> CommandSpec {
    super::super::ps1::encoded_command(shell.to_path_buf(), script, Duration::from_secs(PS_SECS))
}

/// 本文を流し、終了コードと平文の行を返す (起こせない・時間切れは誤り)
fn run(sys: &dyn Sys, spec: &CommandSpec) -> Result<(i32, Vec<String>), String> {
    let r = sys.run(spec, &mut |_| {});
    let lines = super::super::ps1::plain_lines(&r.output);
    match r.exit {
        Exit::Code(c) => Ok((c, lines)),
        Exit::TimedOut => Err(format!("PowerShell が {PS_SECS} 秒たっても終わらなかった")),
        Exit::SpawnFailed(e) => Err(format!("PowerShell を起こせなかった: {e}")),
        Exit::NoCode => Err(format!("PowerShell が落ちた: {}", lines.join(" / "))),
    }
}

/// 受け止めた誤りの行 (`error: …`) か、出力の全部
fn failure(code: i32, lines: &[String]) -> String {
    match lines.iter().find_map(|l| l.strip_prefix("error: ")) {
        Some(e) => e.to_string(),
        None => format!("PowerShell が {code} で終わった: {}", lines.join(" / ")),
    }
}

/// db を読む (無ければ db は None)。`pids` は生きているかを見る pid
pub fn read(sys: &dyn Sys, shell: &Path, db: &Path, pids: &[u32]) -> Result<Read, String> {
    let pids: Vec<String> = pids.iter().map(u32::to_string).collect();
    let spec = command(shell, &read_script())
        .env("DOTFILES_ORCA_DB", db)
        .env("DOTFILES_ORCA_PIDS", pids.join(","));
    match run(sys, &spec)? {
        (0, lines) => parse_read(&lines),
        (c, lines) => Err(failure(c, &lines)),
    }
}

/// 書く本文に渡すもの
pub struct WriteArgs<'a> {
    pub db: &'a Path,
    pub profile_id: &'a str,
    /// 読んだ meta の revision
    pub revision: i64,
    /// 読んだ settings の content_hash
    pub old_hash: &'a str,
    /// 書く payload の sha256
    pub new_hash: &'a str,
    /// 書く payload を置いたファイル
    pub payload_file: &'a Path,
}

/// settings の行と meta の revision を書く
pub fn write(sys: &dyn Sys, shell: &Path, a: &WriteArgs) -> Result<Written, String> {
    let spec = command(shell, &write_script())
        .env("DOTFILES_ORCA_DB", a.db)
        .env("DOTFILES_ORCA_PROFILE_ID", a.profile_id)
        .env("DOTFILES_ORCA_REVISION", a.revision.to_string())
        .env("DOTFILES_ORCA_OLD_HASH", a.old_hash)
        .env("DOTFILES_ORCA_NEW_HASH", a.new_hash)
        .env("DOTFILES_ORCA_PAYLOAD", a.payload_file);
    let (code, lines) = run(sys, &spec)?;
    parse_write(code, &lines)
}

/// 読む本文の出力を読む
pub fn parse_read(lines: &[String]) -> Result<Read, String> {
    let mut host = None;
    let mut token = None;
    let mut alive = Vec::new();
    let mut missing = false;
    let mut seen_db = false;
    let mut db = Db::default();
    let mut payload: Option<Vec<u8>> = None;
    let mut settings: Option<[(String, String); 5]> = None;
    let bad = |l: &str| format!("読む本文の出力の行の形が違う: {l}");
    for line in lines {
        let (tag, rest) = line.split_once(' ').unwrap_or((line.as_str(), ""));
        match tag {
            "host" if !rest.is_empty() => host = Some(rest.to_string()),
            "token" if super::access::valid_token(rest) => token = Some(rest.to_string()),
            "alive" => {
                let mut f = rest.splitn(3, ' ');
                let (Some(pid), Some(start), Some(name)) = (f.next(), f.next(), f.next()) else {
                    return Err(bad(line));
                };
                alive.push(Alive {
                    pid: pid.parse().map_err(|_| bad(line))?,
                    start_ms: match start {
                        "-" => None,
                        n => Some(n.parse().map_err(|_| bad(line))?),
                    },
                    name: name.to_string(),
                });
            }
            "db" if rest == "missing" => missing = true,
            "header" => {
                let f: Vec<&str> = rest.split(' ').collect();
                let [n, w, r] = f.as_slice() else {
                    return Err(bad(line));
                };
                let num = |s: &str| s.parse::<i64>().map_err(|_| bad(line));
                db.header = [num(n)?, num(w)?, num(r)?];
                seen_db = true;
            }
            "open" => {
                db.immutable = match rest {
                    "immutable" => true,
                    "shared" => false,
                    _ => return Err(bad(line)),
                }
            }
            "user_version" => {
                db.user_version = rest.parse().map_err(|_| bad(line))?;
                seen_db = true;
            }
            "table" => db.tables.push(rest.to_string()),
            "column" => {
                let f: Vec<&str> = rest.split(' ').collect();
                let [table, name, ty, notnull, pk] = f.as_slice() else {
                    return Err(bad(line));
                };
                db.columns.push(Column {
                    table: table.to_string(),
                    name: name.to_string(),
                    ty: ty.to_string(),
                    notnull: notnull.parse().map_err(|_| bad(line))?,
                    pk: pk.parse().map_err(|_| bad(line))?,
                });
            }
            "meta" => {
                let mut f = rest.splitn(3, ' ');
                let (Some(k), Some(t), Some(v)) = (f.next(), f.next(), f.next()) else {
                    return Err(bad(line));
                };
                db.meta.push((k.to_string(), t.to_string(), v.to_string()));
            }
            "domain" => db.domains.push(rest.to_string()),
            "parts_settings" => {
                db.parts_settings = match rest {
                    "absent" => None,
                    n => Some(n.parse().map_err(|_| bad(line))?),
                }
            }
            "settings" => {
                let f: Vec<&str> = rest.split(' ').collect();
                let [t0, v0, t1, v1, t2, v2, t3, v3, t4] = f.as_slice() else {
                    return Err(bad(line));
                };
                let c = |t: &str, v: &str| (t.to_string(), v.to_string());
                settings = Some([c(t0, v0), c(t1, v1), c(t2, v2), c(t3, v3), c(t4, "")]);
            }
            "payload" => payload = Some(unhex(rest).ok_or_else(|| bad(line))?),
            _ => return Err(bad(line)),
        }
    }
    let host = host.ok_or("読む本文がホスト名を出さなかった")?;
    let token = token.ok_or("読む本文が token を出さなかった")?;
    if let Some(cells) = settings {
        // payload が字でなければ本文は payload の行を出さない (字でないことは手順の側が見る)
        let payload = match payload {
            Some(p) => p,
            None if cells[4].0 != "text" => Vec::new(),
            None => return Err("読む本文が settings の payload を出さなかった".to_string()),
        };
        db.settings = Some(SettingsRow { cells, payload });
    }
    let db = if missing && !seen_db {
        None
    } else if seen_db {
        Some(db)
    } else {
        return Err("読む本文が db の版も、db が無いことも出さなかった".to_string());
    };
    Ok(Read {
        host,
        token,
        alive,
        db,
    })
}

/// 16 進の字をバイト列に (大文字も小文字も読む)
fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// 書く本文の出力を読む (終了コード 0 なら `written`、2 なら `conflict`)
pub fn parse_write(code: i32, lines: &[String]) -> Result<Written, String> {
    let last = lines.iter().rev().find(|l| !l.trim().is_empty());
    match (code, last.and_then(|l| l.split_once(' '))) {
        (0, Some(("written", rest))) => {
            let (r, u) = rest.split_once(' ').ok_or("written の行の形が違う")?;
            Ok(Written::Done {
                revision: r.parse().map_err(|_| "written の revision が数でない")?,
                updated_at: u.parse().map_err(|_| "written の updated_at が数でない")?,
            })
        }
        (2, Some(("conflict", why))) => Ok(Written::Conflict(why.to_string())),
        _ => Err(failure(code, lines)),
    }
}

#[cfg(test)]
pub(crate) use tests::{create_orca_db, real_pwsh};

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 読む本文の出力: ホスト名・token・生きている pid・db が無い・db の版・表・列・meta・domain・分割の表・settings の行と payload (16 進)
    //!   を読む。ホスト名か token が無い・token の形が違う・payload が 16 進でない・行の形が違えば誤り
    //! - 書く本文の出力: 0 で `written <revision> <updated_at>`、2 で `conflict <わけ>`。ほかは誤り

    use super::*;

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    const TOKEN: &str = "0123abcd-4567-89ef-0123-456789abcdef";

    #[test]
    fn reads_the_read_output() {
        let r = parse_read(&lines(&[
            "host pc-01",
            &format!("token {TOKEN}"),
            "alive 4321 1765500000123 Orca",
            "alive 99 - Some App",
            "header 100 2 2",
            "open immutable",
            "user_version 3",
            "table profile_state_documents",
            "table profile_state_meta",
            "column profile_state_meta key TEXT 1 1",
            "column profile_state_meta value TEXT 1 0",
            "meta profile_id text local-default",
            "meta revision text 41",
            "domain settings",
            "domain ui",
            "parts_settings 0",
            "settings integer 1 integer 40 integer 1765500000000 text 00ff text",
            // {"a":"日"}
            "payload 7B2261223A22E697A5227D",
        ]))
        .unwrap();
        assert_eq!(r.host, "pc-01");
        assert_eq!(r.token, TOKEN);
        assert_eq!(
            r.alive,
            vec![
                Alive {
                    pid: 4321,
                    start_ms: Some(1765500000123),
                    name: "Orca".to_string()
                },
                Alive {
                    pid: 99,
                    start_ms: None,
                    name: "Some App".to_string()
                }
            ]
        );
        let db = r.db.unwrap();
        assert_eq!(db.user_version, 3);
        assert_eq!(db.header, [100, 2, 2]);
        assert!(db.immutable);
        assert_eq!(
            db.tables,
            vec!["profile_state_documents", "profile_state_meta"]
        );
        assert_eq!(
            db.columns[1],
            Column {
                table: "profile_state_meta".to_string(),
                name: "value".to_string(),
                ty: "TEXT".to_string(),
                notnull: 1,
                pk: 0
            }
        );
        assert_eq!(
            db.meta,
            vec![
                (
                    "profile_id".to_string(),
                    "text".to_string(),
                    "local-default".to_string()
                ),
                ("revision".to_string(), "text".to_string(), "41".to_string()),
            ]
        );
        assert_eq!(db.domains, vec!["settings", "ui"]);
        assert_eq!(db.parts_settings, Some(0));
        let s = db.settings.unwrap();
        assert_eq!(s.cells[1], ("integer".to_string(), "40".to_string()));
        assert_eq!(s.cells[3], ("text".to_string(), "00ff".to_string()));
        assert_eq!(s.cells[4], ("text".to_string(), String::new()));
        assert_eq!(String::from_utf8(s.payload).unwrap(), r#"{"a":"日"}"#);
    }

    #[test]
    fn reads_a_missing_db_and_absent_parts() {
        let r = parse_read(&lines(&[
            "host pc-01",
            &format!("token {TOKEN}"),
            "db missing",
        ]))
        .unwrap();
        assert_eq!(r.db, None);
        assert!(r.alive.is_empty());
        let r = parse_read(&lines(&[
            "host pc-01",
            &format!("token {TOKEN}"),
            "header 100 1 1",
            "open shared",
            "user_version 0",
            "parts_settings absent",
        ]))
        .unwrap();
        let db = r.db.unwrap();
        assert_eq!(db.header, [100, 1, 1]);
        assert!(!db.immutable);
        assert_eq!(db.parts_settings, None);
        assert_eq!(db.settings, None);
        assert!(db.tables.is_empty());
    }

    #[test]
    fn rejects_broken_read_output() {
        for bad in [
            vec!["token 0123abcd-4567-89ef-0123-456789abcdef", "db missing"],
            vec!["host pc-01", "db missing"],
            vec!["host pc-01", "token NOT-A-GUID", "db missing"],
            vec![
                "host pc-01",
                "token 0123abcd-4567-89ef-0123-456789abcdef",
                "alive x 1 Orca",
            ],
            vec![
                "host pc-01",
                "token 0123abcd-4567-89ef-0123-456789abcdef",
                "alive 1 x Orca",
            ],
            vec![
                "host pc-01",
                "token 0123abcd-4567-89ef-0123-456789abcdef",
                "alive 1 5",
            ],
            vec![
                "host pc-01",
                "token 0123abcd-4567-89ef-0123-456789abcdef",
                "user_version x",
            ],
            vec![
                "host pc-01",
                "token 0123abcd-4567-89ef-0123-456789abcdef",
                "user_version 3",
                "settings integer 1",
            ],
            vec![
                "host pc-01",
                "token 0123abcd-4567-89ef-0123-456789abcdef",
                "user_version 3",
                "settings integer 1 integer 2 integer 3 text ab text",
                "payload 7G",
            ],
            vec![
                "host pc-01",
                "token 0123abcd-4567-89ef-0123-456789abcdef",
                "user_version 3",
                "settings integer 1 integer 2 integer 3 text ab text",
            ],
            vec![
                "host pc-01",
                "token 0123abcd-4567-89ef-0123-456789abcdef",
                "unknown line",
            ],
            vec![
                "host pc-01",
                "token 0123abcd-4567-89ef-0123-456789abcdef",
                "header 100 2",
            ],
            vec![
                "host pc-01",
                "token 0123abcd-4567-89ef-0123-456789abcdef",
                "open sideways",
            ],
        ] {
            assert!(parse_read(&lines(&bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn reads_the_write_output() {
        assert_eq!(
            parse_write(0, &lines(&["written 42 1765500000123"])).unwrap(),
            Written::Done {
                revision: 42,
                updated_at: 1765500000123
            }
        );
        assert_eq!(
            parse_write(2, &lines(&["conflict revision"])).unwrap(),
            Written::Conflict("revision".to_string())
        );
        assert!(parse_write(0, &lines(&["conflict revision"])).is_err());
        assert!(parse_write(2, &lines(&["written 1 2"])).is_err());
        assert!(parse_write(0, &lines(&["written x 2"])).is_err());
        assert!(parse_write(1, &lines(&["error: boom"])).is_err());
    }

    /// 本物の pwsh と SQLite で流すか: Windows は pwsh があればいつも (`winsqlite3.dll`)。ほかの OS は `DOTFILES_WIN_REAL_SQLITE=1` のときだけ
    /// (`winsqlite3` の名前で libsqlite3 を引けるようにして流す。手元で本文を試すため)
    pub(crate) fn real_pwsh() -> Option<std::path::PathBuf> {
        use crate::process::RealSys;
        if !cfg!(windows) && std::env::var("DOTFILES_WIN_REAL_SQLITE").as_deref() != Ok("1") {
            return None;
        }
        RealSys.which("pwsh")
    }

    /// 本物の pwsh で、Orca 1.4.286〜1.4.307 と同じ表 (schema 3) の db を作る。settings の payload は `settings`、meta の revision は `revision`
    pub(crate) fn create_orca_db(pwsh: &Path, db: &Path, settings: &str, revision: i64) {
        use crate::process::RealSys;
        // 本文の Open は db を作らない (SQLITE_OPEN_CREATE を付けない) ので、空のファイルを置いて開く (SQLite は空の db として読む)
        let body = r#"[IO.File]::WriteAllBytes([string]$env:T_DB, [byte[]]@())
$db = [DotfilesOrcaDb]::Open([string]$env:T_DB, $true, $false)
try {
  foreach ($sql in @(
    'PRAGMA auto_vacuum = INCREMENTAL',
    'CREATE TABLE IF NOT EXISTS profile_state_meta (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL)',
    'CREATE TABLE IF NOT EXISTS profile_state_documents (domain TEXT PRIMARY KEY NOT NULL, payload TEXT NOT NULL, domain_version INTEGER NOT NULL, revision INTEGER NOT NULL, updated_at INTEGER NOT NULL, content_hash TEXT NOT NULL)',
    'CREATE TABLE IF NOT EXISTS profile_state_automation_runs_meta (domain TEXT PRIMARY KEY NOT NULL, presence TEXT NOT NULL, domain_version INTEGER NOT NULL, revision INTEGER NOT NULL, updated_at INTEGER NOT NULL, content_hash TEXT NOT NULL)',
    'CREATE TABLE IF NOT EXISTS profile_state_automation_runs (run_id TEXT PRIMARY KEY NOT NULL, ordinal INTEGER NOT NULL, payload TEXT NOT NULL, content_hash TEXT NOT NULL, revision INTEGER NOT NULL, updated_at INTEGER NOT NULL)',
    'CREATE TABLE IF NOT EXISTS profile_state_document_parts_meta (domain TEXT PRIMARY KEY NOT NULL, domain_version INTEGER NOT NULL, revision INTEGER NOT NULL, updated_at INTEGER NOT NULL, content_hash TEXT NOT NULL, legacy_revision INTEGER)',
    'CREATE TABLE IF NOT EXISTS profile_state_document_parts (domain TEXT NOT NULL, part_key TEXT NOT NULL, ordinal INTEGER NOT NULL, payload TEXT NOT NULL, content_hash TEXT NOT NULL, PRIMARY KEY (domain, part_key))',
    'PRAGMA user_version = 3',
    'PRAGMA journal_mode = WAL')) { [void](Q $sql) }
  $p = [Text.Encoding]::UTF8.GetBytes([string]$env:T_SETTINGS)
  $sha = [Security.Cryptography.SHA256]::Create()
  $h = (($sha.ComputeHash($p) | ForEach-Object { $_.ToString('x2') }) -join '')
  $rev = [long]$env:T_REVISION
  [void](Q 'INSERT INTO profile_state_meta (key, value) VALUES (?1, ?2)' @('profile_id', 'local-default'))
  [void](Q 'INSERT INTO profile_state_meta (key, value) VALUES (?1, ?2)' @('revision', [string]$rev))
  [void](Q 'INSERT INTO profile_state_documents VALUES (?1, ?2, ?3, ?4, ?5, ?6)' @('settings', $p, [long]1, $rev, [long]1765500000000, $h))
  $u = [Text.Encoding]::UTF8.GetBytes('{"sidebarWidth":280}')
  $uh = (($sha.ComputeHash($u) | ForEach-Object { $_.ToString('x2') }) -join '')
  [void](Q 'INSERT INTO profile_state_documents VALUES (?1, ?2, ?3, ?4, ?5, ?6)' @('ui', $u, [long]1, [long]($rev - 1), [long]1765500000000, $uh))
} finally { [DotfilesOrcaDb]::Close($db) }
exit 0"#;
        let script = format!("{HEAD}{body}{TAIL}");
        let spec = command(pwsh, &script)
            .env("T_DB", db)
            .env("T_SETTINGS", settings)
            .env("T_REVISION", revision.to_string());
        let r = RealSys.run(&spec, &mut |_| {});
        assert_eq!(r.exit, Exit::Code(0), "{:?}", r.output);
    }

    /// 本物の pwsh と SQLite で、読む本文と書く本文を流す (Orca と同じ表の db を作り、書いて読み直す。確かめが合わなければ書かない)
    #[test]
    fn real_pwsh_reads_and_writes_an_orca_db() {
        use crate::fsutil::sha256_bytes;
        use crate::process::RealSys;
        use crate::testutil::TempDir;

        let Some(pwsh) = real_pwsh() else {
            return;
        };
        let t = TempDir::new("orca-db-real");
        let db = t.path().join("profile-state.db");
        // 無い db は読まない (作らない)
        let r = read(&RealSys, &pwsh, &db, &[]).unwrap();
        assert_eq!(r.db, None);
        assert!(!db.exists());
        assert!(super::super::access::valid_token(&r.token), "{}", r.token);
        assert!(!r.host.is_empty());

        let before =
            r#"{"telemetry":{"optedIn":false},"theme":"dark","name":"一覧","updateDelayDays":3}"#;
        create_orca_db(&pwsh, &db, before, 5);
        let sidecars = || {
            ["-wal", "-shm"]
                .iter()
                .filter(|s| Path::new(&format!("{}{s}", db.display())).exists())
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
        };
        // 閉じた db には -wal・-shm が無い
        assert!(sidecars().is_empty(), "{:?}", sidecars());
        // 生きている pid (この試験) と、無い pid
        let me = std::process::id();
        let r = read(&RealSys, &pwsh, &db, &[me, 2_147_483_644]).unwrap();
        assert_eq!(r.alive.len(), 1, "{:?}", r.alive);
        assert_eq!(r.alive[0].pid, me);
        // 自分のプロセスの作られた時刻は読める (この試験の中で、今より前)
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let start = r.alive[0].start_ms.expect("作られた時刻");
        assert!(start > 0 && start <= now_ms, "{start} {now_ms}");
        // 同じプロセスを 2 回読むと、同じ時刻になる (印の時刻と比べる元)
        let again = read(&RealSys, &pwsh, &db, &[me]).unwrap();
        assert_eq!(again.alive[0].start_ms, Some(start));
        // -wal・-shm が無ければ immutable で開き、何も作らない
        assert!(sidecars().is_empty(), "{:?}", sidecars());
        let d = r.db.unwrap();
        assert!(d.immutable);
        assert_eq!(d.user_version, 3);
        // WAL の db (頭の 18・19 バイト目が 2)
        assert_eq!(d.header, [100, 2, 2]);
        assert!(
            d.tables
                .contains(&"profile_state_document_parts_meta".to_string())
        );
        assert_eq!(
            d.columns
                .iter()
                .filter(|c| c.table == "profile_state_documents")
                .map(|c| format!("{} {} {} {}", c.name, c.ty, c.notnull, c.pk))
                .collect::<Vec<_>>(),
            vec![
                "domain TEXT 1 1",
                "payload TEXT 1 0",
                "domain_version INTEGER 1 0",
                "revision INTEGER 1 0",
                "updated_at INTEGER 1 0",
                "content_hash TEXT 1 0"
            ]
        );
        assert_eq!(
            d.meta,
            vec![
                (
                    "profile_id".to_string(),
                    "text".to_string(),
                    "local-default".to_string()
                ),
                ("revision".to_string(), "text".to_string(), "5".to_string()),
            ]
        );
        assert_eq!(d.domains, vec!["settings", "ui"]);
        assert_eq!(d.parts_settings, Some(0));
        let s = d.settings.unwrap();
        assert_eq!(String::from_utf8(s.payload.clone()).unwrap(), before);
        let old_hash = sha256_bytes(before.as_bytes());
        assert_eq!(
            s.cells,
            [
                ("integer".to_string(), "1".to_string()),
                ("integer".to_string(), "5".to_string()),
                ("integer".to_string(), "1765500000000".to_string()),
                ("text".to_string(), old_hash.clone()),
                ("text".to_string(), String::new()),
            ]
        );

        let after =
            r#"{"telemetry":{"optedIn":false},"theme":"dark","name":"一覧","updateDelayDays":7}"#;
        let new_hash = sha256_bytes(after.as_bytes());
        let file = t.write("next-settings.json", after);
        let w = |revision: i64, old: &str, new: &str| {
            write(
                &RealSys,
                &pwsh,
                &WriteArgs {
                    db: &db,
                    profile_id: "local-default",
                    revision,
                    old_hash: old,
                    new_hash: new,
                    payload_file: &file,
                },
            )
            .unwrap()
        };
        // 確かめが合わなければ書かない
        assert_eq!(
            w(4, &old_hash, &new_hash),
            Written::Conflict("revision".to_string())
        );
        assert_eq!(
            w(5, &new_hash, &new_hash),
            Written::Conflict("settings-row".to_string())
        );
        assert_eq!(
            w(5, &old_hash, &old_hash),
            Written::Conflict("payload-hash".to_string())
        );
        let unchanged = read(&RealSys, &pwsh, &db, &[]).unwrap().db.unwrap();
        assert_eq!(unchanged.settings.unwrap().payload, before.as_bytes());
        // 書く
        let Written::Done {
            revision,
            updated_at,
        } = w(5, &old_hash, &new_hash)
        else {
            panic!("書けなかった");
        };
        assert_eq!(revision, 6);
        assert!(updated_at > 1_765_500_000_000, "{updated_at}");
        let d = read(&RealSys, &pwsh, &db, &[]).unwrap().db.unwrap();
        let s = d.settings.unwrap();
        assert_eq!(String::from_utf8(s.payload).unwrap(), after);
        assert_eq!(s.cells[1], ("integer".to_string(), "6".to_string()));
        assert_eq!(s.cells[2], ("integer".to_string(), updated_at.to_string()));
        assert_eq!(s.cells[3], ("text".to_string(), new_hash.clone()));
        assert_eq!(s.cells[4].0, "text");
        assert_eq!(
            d.meta[1],
            ("revision".to_string(), "text".to_string(), "6".to_string())
        );
        // 2 回目は revision が進んだので、古い revision では書かない
        assert_eq!(
            w(5, &old_hash, &new_hash),
            Written::Conflict("revision".to_string())
        );
        // 書く接続は閉じるときに -wal を db に戻して消す
        assert!(sidecars().is_empty(), "{:?}", sidecars());
        // -wal があれば (Orca が動いている・落ちた後)、ふつうの読む接続で -wal の中身も読む
        std::fs::write(format!("{}-wal", db.display()), b"").unwrap();
        let d = read(&RealSys, &pwsh, &db, &[]).unwrap().db.unwrap();
        assert!(!d.immutable);
        assert_eq!(
            String::from_utf8(d.settings.unwrap().payload).unwrap(),
            after
        );
    }
}
