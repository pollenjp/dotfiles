//! hc-core-deny-ssh-start (order 98): ホストの値の `[herdr] denySshCoreStart = true` を書いたホストで、SSH の会話からは hc の core を起こせないように
//! する。hc の状態のフォルダに、書き込みを断る権限を 1 つ付ける。書いていないホストでは、前にこの手順が付けた 1 つだけを外す
//! (dotfiles-private の docs/adr/199_win_hc_core_at_logon_*)。
//!
//! 管理者のユーザーの SSH の会話は昇格していて、そこで起きた core には、普段の権限の herdr-app も hc もつなげない。hc は、同じユーザーが
//! デスクトップにログオンしている間は昇格した会話から core を起こさないが、だれもログオンしていない間は起こす。ほかのマシンの hc はつなぎ直し
//! 続けるので、PC を再起動した・サインアウトした後は、ログオンより先に昇格した core が起き、ログオンした後もつなげないままになる。
//!
//! - 効くわけ: hc は core を起こすときに、状態のフォルダの `start.lock`・`core.lock` を書き込みで開く。動いている core へのつなぎは pipe だけで、
//!   このフォルダに書かない。hc は状態のフォルダに自分の権限を付けず、フォルダの権限に従う (hc の docs/security.md)
//! - 相手: NETWORK (S-1-5-2)。Win32-OpenSSH は、鍵でもパスワードでも Network のログオンで会話の token を作り、この印が付く。デスクトップの会話と、
//!   そこで動く task の token には付かない
//! - 形: 書き込みと追記 (フォルダでは、中にファイルとフォルダを作ること) だけの拒否で、中のファイルとフォルダに継ぐ。読む・消す・権限を直すことは
//!   断らないので、SSH の会話から流した apply でも付け外しできる
//! - 触る前の守り: 同じ相手への別の行があるとき (icacls は、許可の行を削り、拒否の行をまとめて外す) と、DACL の無いフォルダ (拒否だけの DACL に
//!   なり、だれも入れなくなる) と、リンクと、`XDG_STATE_HOME` があるとき (hc の状態のフォルダが別の場所になる) は、触らずに知らせる。もう断られて
//!   いれば足さない (icacls は同じ行をもう 1 つ足す)
//! - SSH の会話から起きた core が動いている間は付けない。その core の token にも NETWORK の印があり、付けると、その core が状態を書けなくなる
//!   (`hc exec` が落ち、新しい端末を起こせない)
//! - 見分け: 権限には印を書けないので、付ける前に記録 (`RECORD`) を書く。外すのは、記録があり、行がこの手順の形だけのとき
//! - フォルダが無ければ作ってから付ける (core を一度も起こしていない PC でも、初めの core を SSH に取らせない)。hc は、あるフォルダをそのまま使う
//! - apply でするのは権限を付ける・外すことだけで、core は起こさない・止めない。前から昇格した core が動いていれば、直し方を知らせる
//! - 既定の session だけに効く。`HC_SESSION` で分けた session は別のフォルダを使うので、SSH からも起こせる

use super::hc_core_at_logon::CORE_EXE;
use super::ps1::{encoded_command, find_powershell};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok};
use crate::context::{Ctx, join_segments};
use crate::process::{CommandSpec, RunResult};
use crate::report::Kind;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// hc の既定の session の状態のフォルダ (`%LOCALAPPDATA%` からの相対。`/` 区切り)
const STATE_FOLDER: &str = "herdr-core/default";
/// 付けた記録 (`Ctx::state_dir` の下)。`{"folder": "<付けたフォルダ>"}`
const RECORD: &str = "hc-core-deny-ssh-start.json";
/// 断る相手 (NETWORK。ネットワーク越しのログオンの token に付く印)
const SID: &str = "S-1-5-2";
// dotfiles-ref.LINT.IfChange(hc-deny-rights)
/// 断る権限の icacls の書き方 (継ぐ・書き込みと追記)
const RIGHTS: &str = ":(OI)(CI)(WD,AD)";
// dotfiles-ref.LINT.ThenChange(win/herdr-app/Test-HerdrCoreDenyStart.ps1:hc-deny-rights)
/// `RIGHTS` の権限の数 (書き込み 2 と追記 4)
const WRITE: u32 = 6;
/// `RIGHTS` の継がせ方の数 (フォルダ 1 とファイル 2)
const TO_CHILDREN: u32 = 3;
/// 継がせ方の絞りのうち、中へ継ぐだけで、そのもの自身には効かない印
const INHERIT_ONLY: u32 = 2;
/// hc が core を起こすときに書き込みで開く錠のファイル (両方を開けないと起こせない)
const LOCKS: [&str; 2] = ["start.lock", "core.lock"];
/// PowerShell の待ちの上限
const PS_SECS: u64 = 120;
/// `herdr-core.exe server status` の待ちの上限
const STATUS_SECS: u64 = 20;

/// PowerShell に渡す値の env の名前
const ENV_ACTION: &str = "DOTFILES_HC_DENY_ACTION";
const ENV_FOLDER: &str = "DOTFILES_HC_DENY_FOLDER";
const ENV_SID: &str = "DOTFILES_HC_DENY_SID";
const ENV_RIGHTS: &str = "DOTFILES_HC_DENY_RIGHTS";
const ENV_LOCKS: &str = "DOTFILES_HC_DENY_LOCKS";
const ENV_CORE_PID: &str = "DOTFILES_HC_DENY_CORE_PID";

/// 手順が流す PowerShell の本文。動きは `DOTFILES_HC_DENY_ACTION` (status・add・remove) で選び、どれも終わりに今の様子を `<鍵>=<値>` の行で出す
/// (付けた・外した後の読み直しを兼ねる)。落ちたら `error=<わけ>` を出して 1 で終わる
pub const SCRIPT: &str = r#"# dotfiles の runner の手順 hc-core-deny-ssh-start が流す (win/runner/src/steps/hc_core_deny_ssh_start.rs)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

# 権限の行を、上から順に、<network・other>,<Deny・Allow>,<権限の数>,<継がせ方の数>,<継がせ方の絞りの数>,<explicit・inherited> で返す
function Get-RuleText($Security) {
    foreach ($r in $Security.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])) {
        $who = 'other'
        if ($r.IdentityReference.Value -eq $sid) { $who = 'network' }
        $from = 'explicit'
        if ($r.IsInherited) { $from = 'inherited' }
        '{0},{1},{2},{3},{4},{5}' -f $who, $r.AccessControlType, [int]$r.FileSystemRights, [int]$r.InheritanceFlags, [int]$r.PropagationFlags, $from
    }
}

function Write-Folder {
    $s = New-Object Security.AccessControl.DirectorySecurity $folder, 'Access'
    if ($s.GetSecurityDescriptorSddlForm('Access')) { Write-Output 'dacl=present' } else { Write-Output 'dacl=none' }
    foreach ($t in @(Get-RuleText $s)) { Write-Output ('folder=' + $t) }
    foreach ($name in ([string]$env:DOTFILES_HC_DENY_LOCKS -split ',')) {
        $file = Join-Path $folder $name
        if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { continue }
        Write-Output ('file=' + $name)
        $s = New-Object Security.AccessControl.FileSecurity $file, 'Access'
        foreach ($t in @(Get-RuleText $s)) { Write-Output ('file.' + $name + '=' + $t) }
    }
}

# /L は、フォルダがリンクに替わっていても、先には触らない
function Invoke-Icacls([string[]]$Arguments) {
    # わけは stderr に出る。5.1 は、Stop のままだと外のコマンドの stderr の 1 行目で止まる
    $ErrorActionPreference = 'Continue'
    $out = @(& (Join-Path ([Environment]::SystemDirectory) 'icacls.exe') $folder $Arguments /L /Q 2>&1 | ForEach-Object { "$_" })
    if ($LASTEXITCODE -ne 0) { throw ('icacls (' + $LASTEXITCODE + ') ' + ($out -join ' ')) }
}

try {
    [Console]::OutputEncoding = [Text.Encoding]::UTF8
    $folder = [string]$env:DOTFILES_HC_DENY_FOLDER
    $sid = [string]$env:DOTFILES_HC_DENY_SID
    switch ([string]$env:DOTFILES_HC_DENY_ACTION) {
        'status' { }
        'add' { Invoke-Icacls '/deny', ('*' + $sid + $env:DOTFILES_HC_DENY_RIGHTS) }
        'remove' { Invoke-Icacls '/remove:d', ('*' + $sid) }
        default { throw ('unknown action: ' + $env:DOTFILES_HC_DENY_ACTION) }
    }
    Write-Folder
    if ($env:DOTFILES_HC_DENY_CORE_PID) {
        $core = Get-Process -Id $env:DOTFILES_HC_DENY_CORE_PID -ErrorAction SilentlyContinue
        if ($core) { Write-Output ('core.session=' + $core.SessionId) }
    }
    exit 0
} catch {
    Write-Output ('error=' + $_.Exception.Message)
    exit 1
}
"#;

/// 付けた後に添える行 (失うもの)
const LOST_NOTE: &str = "だれもログオンしていない間は、ほかの PC の hc と Herdr のアプリからつながらなくなる (ただの ssh は使える。ログオンして core が起きればつながる)";
/// デスクトップの外で起きた core がもう動いていること (SSH の会話から起きた core と、管理者の権限で起きた core は、見分けられない)
const OUTSIDE: &str = "SSH の会話か管理者の権限で起きた core が動いている";
/// `OUTSIDE` のときに添える行
const OUTSIDE_NOTE: &str = "herdr-app はその core につなげない。この手順は core を止めないので、デスクトップにログオンして、管理者の PowerShell で hc server stop を打ってから (その core の端末は終わる)、普段の (管理者でない) 端末で hc server start を打つ";
/// `OUTSIDE` のために付けなかったときに添える行
const AGAIN_NOTE: &str =
    "起こし直したら、もう一度 dotfiles apply --steps hc-core-deny-ssh-start を流す";
/// 使わないホストの行の頭
const UNUSED: &str = "使わない ([herdr] denySshCoreStart が true でない)";

/// フォルダかファイルの権限の行 1 つ
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// 相手が `SID` か (ほかの相手は区別しない)
    network: bool,
    deny: bool,
    rights: u32,
    /// 継がせ方
    inherit: u32,
    /// 継がせ方の絞り (0 は、このフォルダにも、中の全部にも効く)
    limit: u32,
    /// 親のフォルダから継いだ行か
    inherited: bool,
}

impl Rule {
    fn parse(s: &str) -> Option<Rule> {
        let f: Vec<&str> = s.split(',').collect();
        let [who, access, rights, inherit, limit, from] = f[..] else {
            return None;
        };
        // 権限の数は符号つきの 32 bit で来る
        let rights = rights.parse::<i32>().ok()? as u32;
        Some(Rule {
            network: who == "network",
            deny: access == "Deny",
            rights,
            inherit: inherit.parse().ok()?,
            limit: limit.parse().ok()?,
            inherited: from == "inherited",
        })
    }

    /// 相手 `SID` の書き込みと追記を断る行か
    fn denies_write(&self) -> bool {
        self.network && self.deny && self.rights & WRITE == WRITE
    }

    /// フォルダの行として、このフォルダと中の全部への書き込みを断るか
    fn denies_folder(&self) -> bool {
        self.denies_write() && self.inherit & TO_CHILDREN == TO_CHILDREN && self.limit == 0
    }

    /// この手順が付ける形ちょうどか
    fn is_ours(&self) -> bool {
        self.denies_folder()
            && self.rights == WRITE
            && self.inherit == TO_CHILDREN
            && !self.inherited
    }
}

/// 行は上から順に効く。書き込みを許す行 (相手を問わない。SSH の会話の相手のどれかに当たりうる) より先に、`denies` の行があるか
fn denied_first(rules: &[Rule], denies: fn(&Rule) -> bool) -> bool {
    rules
        .iter()
        .filter(|r| r.limit & INHERIT_ONLY == 0 && r.rights & WRITE != 0)
        .take_while(|r| r.deny)
        .any(denies)
}

/// 状態のフォルダの様子
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// DACL が無い (だれでも全部できる)
    no_dacl: bool,
    /// フォルダの権限の行 (上から順)
    rules: Vec<Rule>,
    /// 中にある錠のファイルのうち、書き込みを断られていないもの
    open_locks: Vec<String>,
    /// 動いている core のセッションの番号 (pid を渡したときだけ)
    core_session: Option<u32>,
}

/// フォルダに直に付いた、相手 `SID` の行の形
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direct {
    None,
    /// この手順の形ちょうど 1 つ
    Ours,
    /// ほかの行がある (この手順の行と一緒でも)
    Other,
}

impl Seen {
    /// フォルダに、書き込みの拒否が効いているか
    fn denied(&self) -> bool {
        denied_first(&self.rules, Rule::denies_folder)
    }

    /// 拒否があるのに起こせるか。hc は錠のファイルを両方開くので、どちらかが断られれば起こせない (無い錠は、作るところでフォルダの拒否に当たる)
    fn locks_open(&self) -> bool {
        self.open_locks.len() == LOCKS.len()
    }

    fn direct(&self) -> Direct {
        let mut direct = self.rules.iter().filter(|r| r.network && !r.inherited);
        match (direct.next(), direct.next()) {
            (None, _) => Direct::None,
            (Some(r), None) if r.is_ours() => Direct::Ours,
            _ => Direct::Other,
        }
    }
}

/// `SCRIPT` の出力を読む。`dacl=` の行が無ければ、わけを Err で返す
pub fn parse_seen(lines: &[String]) -> Result<Seen, String> {
    let bad = |l: &str| format!("読めない行: {l}");
    let mut seen = Seen::default();
    let mut read = false;
    let mut files: Vec<(String, Vec<Rule>)> = Vec::new();
    for line in lines {
        let line = line.trim_end_matches('\r');
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key {
            "dacl" => (read, seen.no_dacl) = (true, value == "none"),
            "folder" => seen
                .rules
                .push(Rule::parse(value).ok_or_else(|| bad(line))?),
            "file" => files.push((value.to_string(), Vec::new())),
            "core.session" => seen.core_session = Some(value.parse().map_err(|_| bad(line))?),
            _ => {
                if let Some(name) = key.strip_prefix("file.") {
                    let rule = Rule::parse(value).ok_or_else(|| bad(line))?;
                    if let Some(f) = files.iter_mut().find(|(n, _)| n == name) {
                        f.1.push(rule);
                    }
                }
            }
        }
    }
    if !read {
        return Err(format!("フォルダの権限の行が無い: {}", lines.join(" / ")));
    }
    seen.open_locks = files
        .into_iter()
        .filter(|(_, rules)| !denied_first(rules, Rule::denies_write))
        .map(|(n, _)| n)
        .collect();
    Ok(seen)
}

/// 動いている hc の core
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Core {
    /// 無い・分からない
    Unknown,
    /// 動いているが、この権限からはつなげない (昇格した core)
    Closed,
    Pid(u32),
}

/// hc の状態のフォルダ (既定の session)
fn state_folder(ctx: &Ctx) -> PathBuf {
    join_segments(&ctx.roots.local_app_data, STATE_FOLDER)
}

/// 触ってよい (ふつうのフォルダか、まだ無い) か。だめならわけ。リンクは、自分と親 (`herdr-core`) を見る
fn check_folder(folder: &Path) -> Result<(), String> {
    for p in folder.parent().into_iter().chain([folder]) {
        let Ok(meta) = std::fs::symlink_metadata(p) else {
            return Ok(());
        };
        if is_reparse_point(&meta) {
            return Err(format!("{} がリンク (reparse point)", p.display()));
        }
        if !meta.is_dir() {
            return Err(format!("{} がフォルダでない", p.display()));
        }
    }
    Ok(())
}

/// リンク (Windows では reparse point の全部) か
fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

/// 前にこの手順が `folder` に付けた記録があるか
fn recorded(ctx: &Ctx, folder: &Path) -> bool {
    std::fs::read(ctx.state_dir.join(RECORD))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| Some(PathBuf::from(v.get("folder")?.as_str()?)))
        .is_some_and(|f| crate::link::same_path(&f, folder))
}

fn write_record(ctx: &Ctx, folder: &Path) -> std::io::Result<()> {
    let text = serde_json::json!({ "folder": folder.to_string_lossy() }).to_string() + "\n";
    crate::fsutil::write_atomic(&ctx.state_dir.join(RECORD), text.as_bytes())
}

/// 動いている core を hc に聞く (Windows の `server status` は core を起こさない)
fn running_core(ctx: &Ctx) -> Core {
    let exe = join_segments(&ctx.roots.local_app_data, CORE_EXE);
    if !exe.is_file() {
        return Core::Unknown;
    }
    // 見たいのは既定の session の core
    let spec = CommandSpec::new(exe)
        .arg("server")
        .arg("status")
        .arg("--json")
        .env_remove("HC_SESSION")
        .env_remove("HC_SOCKET")
        .timeout(Duration::from_secs(STATUS_SECS));
    let r = ctx.sys.run(&spec, &mut |_| {});
    match r.code() {
        Some(0) => r
            .output
            .iter()
            .find_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .and_then(|v| u32::try_from(v.get("pid")?.as_u64()?).ok())
            .map_or(Core::Unknown, Core::Pid),
        // pipe はあるのに、同じユーザーの普段の権限から開けない (Windows の「アクセスが拒否されました」は 5)
        Some(_) if r.output.iter().any(|l| l.contains("(os error 5)")) => Core::Closed,
        _ => Core::Unknown,
    }
}

/// `SCRIPT` の動き `action` を `folder` に流すコマンド (PSModulePath は外す。PowerShell 7 から起こした 5.1 が 7 の module を読まないように)
fn script(shell: PathBuf, action: &str, folder: &Path, core: Core) -> CommandSpec {
    let spec = encoded_command(shell, SCRIPT, Duration::from_secs(PS_SECS))
        .env_remove("PSModulePath")
        .env(ENV_ACTION, action)
        .env(ENV_FOLDER, folder)
        .env(ENV_SID, SID)
        .env(ENV_RIGHTS, RIGHTS)
        .env(ENV_LOCKS, LOCKS.join(","))
        .stdout_only();
    match core {
        Core::Pid(pid) => spec.env(ENV_CORE_PID, pid.to_string()),
        _ => spec.env_remove(ENV_CORE_PID),
    }
}

/// `script` を流した結果から、終わった後の様子を読む
fn read_result(r: &RunResult) -> Result<Seen, String> {
    if r.code() == Some(0) {
        return parse_seen(&r.output);
    }
    Err(r
        .output
        .iter()
        .find_map(|l| l.trim().strip_prefix("error=").map(str::to_string))
        .unwrap_or_else(|| format!("{:?}: {}", r.exit, r.output.join(" / "))))
}

fn run_script(ctx: &Ctx, action: &str, folder: &Path, core: Core) -> Result<Seen, String> {
    let shell = find_powershell(ctx)
        .ok_or_else(|| "PowerShell が見つからない (pwsh・powershell)".to_string())?;
    read_result(
        &ctx.sys
            .run(&script(shell, action, folder, core), &mut |_| {}),
    )
}

/// 手で外すコマンド
fn remove_command(folder: &Path) -> String {
    format!("icacls \"{}\" /remove:d \"*{SID}\"", folder.display())
}

pub struct HcCoreDenySshStart;

impl Step for HcCoreDenySshStart {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "hc-core-deny-ssh-start",
            // herdr-core.exe を入れる手順 herdr-app (97) の後
            order: 98,
            title: "SSH の会話からは hc の core を起こせないようにする ([herdr] denySshCoreStart を書いたホストだけ。外したら戻す)",
            gate: Gate::Always,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let mut o = if ctx.host.herdr.deny_ssh_core_start {
            place(ctx, mode)
        } else {
            clear(ctx, mode)
        };
        if matches!(mode, Mode::DryRun { .. }) {
            o.text = format!("[dry-run] {}", o.text);
        }
        ctx.say(&o.text);
        vec![o]
    }

    /// 使わないホストの info (読めなかった) でも流す。読み直して残っていれば外すため
    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_all_ok(check_outcomes)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["herdr-app"]
    }
}

/// `[herdr] denySshCoreStart = true` のホスト: 断られていなければ、拒否を 1 つ付ける
fn place(ctx: &mut Ctx, mode: Mode) -> Outcome {
    const DENIED: &str = "SSH の会話からは hc の core を起こせない";
    let failed = |what: &str, why: String| Outcome::new(Kind::Failed, format!("{what} ({why})"));
    let manual = |text: String| Outcome::new(Kind::Manual, text);
    let folder = state_folder(ctx);
    let untouched = |why: &str| {
        manual(format!(
            "hc の状態のフォルダに触らない ({why})。SSH の会話から hc の core を起こせるまま"
        ))
    };
    if ctx.sys.env("XDG_STATE_HOME").is_some_and(|v| !v.is_empty()) {
        return untouched("環境変数 XDG_STATE_HOME があり、hc の状態のフォルダが既定の場所でない");
    }
    if let Err(why) = check_folder(&folder) {
        return untouched(&why);
    }
    // フォルダの拒否が、中の錠のファイルに効いていない (親の権限を継がない設定か、明示の許可が先に効く)
    let locks_open = || {
        untouched(&format!(
            "書き込みの拒否はあるが、錠のファイル {} に効いていない",
            LOCKS.join("・")
        ))
        .note(format!(
            "錠のファイルを親の権限だけに戻してから dotfiles apply --steps hc-core-deny-ssh-start を打つ: icacls \"{}\" /reset",
            folder.join("*.lock").display()
        ))
    };
    if folder.is_dir() {
        let core = running_core(ctx);
        let seen = match run_script(ctx, "status", &folder, core) {
            Ok(s) => s,
            Err(e) => return failed("hc の状態のフォルダの権限を読めない", e),
        };
        let outside = core == Core::Closed || seen.core_session == Some(0);
        if seen.denied() {
            if seen.locks_open() {
                return locks_open();
            }
            if outside {
                return manual(format!("{DENIED}が、{OUTSIDE}")).note(OUTSIDE_NOTE);
            }
            let by = match seen.direct() {
                Direct::Ours => "",
                _ => " (断っているのは、この手順の形と違う拒否)",
            };
            return Outcome::new(Kind::Ok, format!("{DENIED}{by}"));
        }
        if seen.no_dacl {
            return untouched("DACL が無く、足すとだれも入れなくなる");
        }
        if seen.direct() != Direct::None {
            return untouched("NETWORK への別の権限があり、足すと変わりうる")
                .note(format!(
                    "icacls \"{}\" で見て、要らなければ外してから dotfiles apply --steps hc-core-deny-ssh-start を打つ",
                    folder.display()
                ));
        }
        if outside {
            return manual(format!(
                "{OUTSIDE}ので、SSH の会話からの起動を断る権限をまだ付けない (SSH から起きた core に付けると、その core が状態を書けず、新しい端末を起こせなくなる)"
            ))
            .note(OUTSIDE_NOTE)
            .note(AGAIN_NOTE);
        }
    }
    ctx.say(format!(
        "付ける権限: icacls \"{}\" /deny \"*{SID}{RIGHTS}\"",
        folder.display()
    ));
    if !mode.writes() {
        return Outcome::new(
            Kind::Missing,
            "SSH の会話から hc の core を起こせる → dotfiles apply で起こせないようにする",
        );
    }
    // 記録を先に書く。付けた後に書けないと、off に戻しても自分のものと分からない
    if let Err(e) = write_record(ctx, &folder) {
        return failed("付ける記録を書けないので、付けない", e.to_string());
    }
    if let Err(e) = std::fs::create_dir_all(&folder) {
        return failed("hc の状態のフォルダを作れない", e.to_string());
    }
    match run_script(ctx, "add", &folder, Core::Unknown) {
        Err(e) => failed("SSH の会話からの起動を断る権限を付けられない", e),
        Ok(seen) if !seen.denied() => failed(
            "SSH の会話からの起動を断る権限を付けたが、読み直すと効いていない",
            format!("{:?}", seen.rules),
        ),
        Ok(seen) if seen.locks_open() => locks_open(),
        Ok(_) => Outcome::new(Kind::Ok, format!("{DENIED}ようにした")).note(LOST_NOTE),
    }
}

/// `[herdr] denySshCoreStart` を書いていないホスト: 前にこの手順が付けた拒否だけを外す
fn clear(ctx: &mut Ctx, mode: Mode) -> Outcome {
    let folder = state_folder(ctx);
    let recorded = recorded(ctx, &folder);
    let unused = || Outcome::new(Kind::Ok, UNUSED);
    // 前に付けたのに、今は見分けきれない
    let unsure = |why: &str| {
        Outcome::new(
            Kind::Manual,
            format!("{UNUSED} が、前に付けた書き込みの拒否を外さない ({why})"),
        )
        .note(format!(
            "icacls \"{}\" で見て、要らなければ手で外す: {}",
            folder.display(),
            remove_command(&folder)
        ))
    };
    if let Err(why) = check_folder(&folder) {
        return if recorded { unsure(&why) } else { unused() };
    }
    let seen = if folder.is_dir() {
        match run_script(ctx, "status", &folder, Core::Unknown) {
            Ok(s) => s,
            // 使ったことの無い PC でも通るので、読めないだけでは直すことに数えない
            Err(e) => {
                return Outcome::new(
                    Kind::Info,
                    format!(
                        "{UNUSED}。hc の状態のフォルダの権限を読めず、前に付けた拒否が残っていないかは分からない ({e})"
                    ),
                );
            }
        }
    } else {
        Seen::default()
    };
    let (state, done) = match (seen.direct(), recorded) {
        (Direct::None | Direct::Other, false) => return unused(),
        (Direct::Ours, false) => {
            return Outcome::new(
                Kind::Info,
                format!(
                    "{UNUSED}。同じ形の書き込みの拒否があるが、この手順が付けた記録が無いので触らない (SSH の会話から hc の core を起こせないまま)"
                ),
            )
            .note(format!("要らなければ手で外す: {}", remove_command(&folder)));
        }
        (Direct::Other, true) => {
            return unsure("NETWORK への別の権限もあって見分けられない");
        }
        (Direct::Ours, true) => (
            "前に付けた書き込みの拒否が残っている",
            "前に付けた書き込みの拒否を外した (SSH の会話から hc の core を起こせる)",
        ),
        (Direct::None, true) => (
            "前に付けた記録だけが残っている (拒否はもう無い)",
            "前に付けた記録を消した",
        ),
    };
    if !mode.writes() {
        return Outcome::new(
            Kind::Fix,
            format!("{UNUSED} のに、{state} → dotfiles apply で片付ける"),
        );
    }
    if seen.direct() == Direct::Ours {
        let why = match run_script(ctx, "remove", &folder, Core::Unknown) {
            Ok(s) if s.direct() == Direct::None => None,
            Ok(_) => Some("外したが、まだ残っている".to_string()),
            Err(e) => Some(e),
        };
        if let Some(why) = why {
            return Outcome::new(
                Kind::Failed,
                format!("前に付けた書き込みの拒否を外せない ({why})"),
            );
        }
    }
    match std::fs::remove_file(ctx.state_dir.join(RECORD)) {
        Ok(()) => Outcome::new(Kind::Ok, format!("{UNUSED} ので、{done}")),
        Err(e) => Outcome::new(
            Kind::Failed,
            format!("{done}が、記録 {RECORD} を消せない ({e})"),
        ),
    }
}

#[cfg(test)]
mod tests;
