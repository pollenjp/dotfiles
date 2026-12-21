//! discord-settings (order 98): Windows の Discord (道具の switch `windowsDiscord`) の「起動時に自動で開く」(Automatically open Discord when your
//! computer starts up) と「システムトレイに最小化」(Minimize Discord to System Tray) を off にする。どちらも Discord の設定 (System → General) の
//! トグルで、既定は on。Windows にしか無い手順で、Discord を入れるのは手順 discord (order 97。`Install-WingetApp.ps1 -Id Discord.Discord`)。
//! 置き場所は Discord 本体 (app-1.0.9271 の `resources\app.asar` と `discord_desktop_core` の `core.asar`) を読んで確かめた。
//!
//! ## 起動時に自動で開く
//!
//! settings.json の値ではなく、このユーザーのレジストリの値。Discord はトグルを on にすると `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
//! に値 `Discord` (Squirrel の `Update.exe --processStart Discord.exe …`) を書き、off にすると、その値と
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run` の値 `Discord` (タスク マネージャーのスタートアップ アプリの
//! 有効・無効) を消す。この手順も off と同じく 2 つを消す (あるものだけ)。両方とも無ければ揃っている。
//!
//! - Discord が Run の値を足すのは入れたとき (Squirrel の install) で、起動のたびには「値があれば書き直す」だけなので、一度消せば戻さない
//! - 動いている Discord とは関わらないので、Discord が動いていても消す
//! - PowerShell の本文 (`Microsoft.Win32.Registry` の CurrentUser) で読み・消す (runner は OS の API を外のコマンドで呼ぶ)。鍵・値・プロセスの
//!   名前は env で渡し、本文は ASCII だけにする (Windows の試験は、使い捨ての鍵で本物の読み書きを確かめる)
//!
//! ## システムトレイに最小化
//!
//! `%APPDATA%\discord\settings.json` のキー `MINIMIZE_TO_TRAY` (無ければ true とみなされる)。false にする (ほかのキーとその順は残す)。
//!
//! - Discord は起動したときに settings.json を読み、窓を閉じるたびにこの値を見る。書き戻すのは終えるときなどで、読んだときから mtime が
//!   変わっていれば書かない。動いている間に外から書くと、Discord はその後に画面で変えた値を保存しなくなり、書いた値も次に起動するまで効かない。
//!   そのため Discord が動いていれば (この PC のどのセッションでも。`Get-Process -Name Discord`) 書かず、Discord を終えてから apply を流し直す
//!   よう ※ で知らせる (自動起動の値は消す)。動いているかを確かめられなければ、書かない側に倒す
//! - 無ければ (Discord をまだ一度も起動していない) `MINIMIZE_TO_TRAY` だけで作る (Discord は起動したときに読み、ほかのキーを足して書く)
//! - 書く形は Discord と同じ (`JSON.stringify(settings, null, 2)`。2 字下げ・末尾の改行なし・BOM なし)。書く前に前の中身を
//!   `%LOCALAPPDATA%\dotfiles\state\discord-settings\backup\` に写す (いちばん古いものと、新しい方から 10 個)
//! - 壊れている・object でないなら書かない
//! - 「最小化して起動」(`START_MINIMIZED`) には触らない
//!
//! check と dry-run は読むだけ (レジストリも settings.json も書かない)。

use super::ps1::{encoded_command, find_powershell, plain_lines};
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::fsutil;
use crate::ojson::OValue;
use crate::process::{Exit, Sys};
use crate::report::Kind;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 手順の名前
pub const ID: &str = "discord-settings";

/// システムトレイに最小化の、settings.json のキー
pub const TRAY_KEY: &str = "MINIMIZE_TO_TRAY";

/// 書く前の settings.json を写す数
const BACKUPS: usize = 10;

/// PowerShell を待つ上限
const PS_SECS: u64 = 60;

/// Discord が動いているときの ※ の行 (終えるのは人が画面でする)
pub const QUIT_NOTE: &str = "[段 2: 画面] タスクトレイ (通知領域) の Discord のアイコンを右クリックして「Discord を終了」(Quit Discord) で終える (× で閉じてもトレイに残って動き続ける)。終えたら dotfiles apply --steps discord-settings を流し直す";

/// 読み・消すレジストリの値と、動いているかを見るプロセス。本物は [`DISCORD`] (試験は使い捨ての鍵を渡す)。
#[derive(Clone, Copy, Debug)]
pub struct Target<'a> {
    /// HKCU の下の Run の鍵
    pub run_key: &'a str,
    /// HKCU の下の StartupApproved\Run の鍵
    pub approved_key: &'a str,
    /// 2 つの鍵の値の名前
    pub value: &'a str,
    /// 動いているかを見るプロセスの名前 (`Get-Process -Name`)
    pub process: &'a str,
}

/// Discord の自動起動の値と、Discord のプロセス
pub const DISCORD: Target<'static> = Target {
    run_key: r"Software\Microsoft\Windows\CurrentVersion\Run",
    approved_key: r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
    value: "Discord",
    process: "Discord",
};

/// レジストリの 2 つの値と、動いているプロセスの数を読む PowerShell の本文。`DOTFILES_DISCORD_DELETE` が 1 なら、先に 2 つの値を消す (あるもの
/// だけ)。出す行は `deleted run|approved` (消したもの)・`run none`・`run value <値>`・`approved none`・`approved value <16 進>`・
/// `running <数>` で、誤りなら `error: <わけ>` を出して終了コード 1。鍵の無いのは値が無いのと同じ。ASCII だけで書く
const SCRIPT: &str = r#"[Console]::OutputEncoding = [Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'
try {
  $name = [string]$env:DOTFILES_DISCORD_VALUE
  $keys = [ordered]@{ run = [string]$env:DOTFILES_DISCORD_RUN_KEY; approved = [string]$env:DOTFILES_DISCORD_APPROVED_KEY }
  if ($env:DOTFILES_DISCORD_DELETE -eq '1') {
    foreach ($tag in @($keys.Keys)) {
      $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($keys[$tag], $true)
      if ($null -eq $k) { continue }
      try {
        if (@($k.GetValueNames()) -contains $name) { $k.DeleteValue($name); 'deleted ' + $tag }
      } finally { $k.Close() }
    }
  }
  foreach ($tag in @($keys.Keys)) {
    $line = $tag + ' none'
    $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($keys[$tag])
    if ($null -ne $k) {
      try {
        if (@($k.GetValueNames()) -contains $name) {
          $v = $k.GetValue($name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
          if ($v -is [byte[]]) { $v = ($v | ForEach-Object { $_.ToString('X2') }) -join ' ' }
          $line = $tag + ' value ' + (([string]$v) -replace '[\r\n]+', ' ')
        }
      } finally { $k.Close() }
    }
    $line
  }
  'running ' + @(Get-Process -Name ([string]$env:DOTFILES_DISCORD_PROCESS) -ErrorAction SilentlyContinue).Count
  exit 0
} catch {
  'error: ' + $_.Exception.Message
  exit 1
}"#;

/// 本文が出した状態
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Startup {
    /// Run の値 (無ければ None)
    pub run: Option<String>,
    /// StartupApproved\Run の値 (16 進。無ければ None)
    pub approved: Option<String>,
    /// 動いているプロセスの数 (この PC のどのセッションでも)
    pub running: usize,
    /// 消した値 (`run`・`approved`。消す本文のときだけ)
    pub deleted: Vec<String>,
}

impl Startup {
    /// 残っている値 (表に出す名前, 値)
    fn present(&self, t: Target) -> Vec<(String, String)> {
        let mut v = Vec::new();
        if let Some(run) = &self.run {
            v.push((format!("HKCU\\{} の {}", t.run_key, t.value), run.clone()));
        }
        if let Some(approved) = &self.approved {
            v.push((
                format!("HKCU\\{} の {}", t.approved_key, t.value),
                approved.clone(),
            ));
        }
        v
    }
}

/// 本文の行を読む。`error: ` の行があればそのわけ、行が足りなければ誤り
fn parse(lines: &[String]) -> Result<Startup, String> {
    let mut run: Option<Option<String>> = None;
    let mut approved: Option<Option<String>> = None;
    let mut running: Option<usize> = None;
    let mut deleted = Vec::new();
    for line in lines {
        let l = line.trim_end_matches('\r');
        if let Some(e) = l.strip_prefix("error: ") {
            return Err(e.to_string());
        }
        for (tag, slot) in [("run", &mut run), ("approved", &mut approved)] {
            let Some(rest) = l.strip_prefix(tag).and_then(|r| r.strip_prefix(' ')) else {
                continue;
            };
            if rest == "none" {
                *slot = Some(None);
            } else if let Some(v) = rest.strip_prefix("value") {
                // 値の前の空白は区切り (値が空の文字列なら、PowerShell の出し方で空白が残らないことがある)
                *slot = Some(Some(v.strip_prefix(' ').unwrap_or(v).to_string()));
            }
        }
        if let Some(n) = l.strip_prefix("running ") {
            running = n.trim().parse().ok();
        }
        if let Some(tag) = l.strip_prefix("deleted ") {
            deleted.push(tag.to_string());
        }
    }
    match (run, approved, running) {
        (Some(run), Some(approved), Some(running)) => Ok(Startup {
            run,
            approved,
            running,
            deleted,
        }),
        _ => Err(format!(
            "run・approved・running の行がそろっていない: {}",
            lines.join(" / ")
        )),
    }
}

/// 本文を流して状態を読む (`delete` なら先に 2 つの値を消す)
pub fn read(sys: &dyn Sys, shell: &Path, t: Target, delete: bool) -> Result<Startup, String> {
    let spec = encoded_command(shell.to_path_buf(), SCRIPT, Duration::from_secs(PS_SECS))
        .env("DOTFILES_DISCORD_RUN_KEY", t.run_key)
        .env("DOTFILES_DISCORD_APPROVED_KEY", t.approved_key)
        .env("DOTFILES_DISCORD_VALUE", t.value)
        .env("DOTFILES_DISCORD_PROCESS", t.process)
        // 外の env に 1 が残っていても、読むだけのときは消さない
        .env("DOTFILES_DISCORD_DELETE", if delete { "1" } else { "0" });
    let r = sys.run(&spec, &mut |_| {});
    let lines = plain_lines(&r.output);
    match &r.exit {
        Exit::Code(0) => parse(&lines),
        Exit::TimedOut => Err(format!("PowerShell が {PS_SECS} 秒たっても終わらなかった")),
        Exit::SpawnFailed(e) => Err(format!("PowerShell を起こせなかった: {e}")),
        other => {
            // 本文が受け止めた誤り (error: の行) なら、そのわけ
            if let Some(e) = lines.iter().find_map(|l| l.strip_prefix("error: ")) {
                return Err(e.to_string());
            }
            Err(format!(
                "PowerShell が落ちた ({other:?}): {}",
                lines.join(" / ")
            ))
        }
    }
}

/// settings.json の置き場
pub fn settings_path(ctx: &Ctx) -> PathBuf {
    ctx.roots.app_data.join("discord").join("settings.json")
}

/// Discord と同じ形の JSON (`JSON.stringify(settings, null, 2)`。2 字下げ・末尾の改行なし)
pub fn discord_json(v: &OValue) -> String {
    serde_json::to_string_pretty(v).expect("OValue は JSON にいつも書ける")
}

pub struct DiscordSettings;

impl Step for DiscordSettings {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: ID,
            order: 98,
            title: "Discord の「起動時に自動で開く」と「システムトレイに最小化」を off にする (HKCU の Run の値を消し、settings.json の MINIMIZE_TO_TRAY を false にする)",
            gate: Gate::Tool("windowsDiscord"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let shell = find_powershell(ctx);
        let state = match &shell {
            Some(sh) => read(ctx.sys, sh, DISCORD, false),
            None => Err("PowerShell が見つからない (pwsh・powershell)".to_string()),
        };
        let autostart = autostart_row(ctx, mode, shell.as_deref(), &state);
        let tray = tray_row(ctx, mode, state.as_ref().ok().map(|s| s.running));
        vec![autostart, tray]
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["discord"]
    }
}

/// 起動時に自動で開く: レジストリの 2 つの値を消す (check と dry-run は消さない)
fn autostart_row(
    ctx: &mut Ctx,
    mode: Mode,
    shell: Option<&Path>,
    state: &Result<Startup, String>,
) -> Outcome {
    let (s, shell) = match (state, shell) {
        (Ok(s), Some(sh)) => (s, sh),
        (Err(e), _) => {
            return Outcome::new(
                Kind::Failed,
                format!("Discord の自動起動 (レジストリの値) を確かめられない ({e})"),
            );
        }
        (Ok(_), None) => unreachable!("PowerShell が無ければ読めていない"),
    };
    let found = s.present(DISCORD);
    if found.is_empty() {
        ctx.say(format!(
            "登録済みです: Discord の自動起動は off (HKCU\\{} に値 {} が無い)",
            DISCORD.run_key, DISCORD.value
        ));
        return Outcome::new(
            Kind::Ok,
            "Discord の自動起動 (起動時に自動で開く) は off (Run に値が無い)",
        );
    }
    let names: Vec<&str> = found.iter().map(|(n, _)| n.as_str()).collect();
    let what = names.join("・");
    let head = if s.run.is_some() {
        "Discord の自動起動 (起動時に自動で開く) が on"
    } else {
        "Discord の自動起動は off だが、StartupApproved の値が残っている"
    };
    match mode {
        Mode::Check => {
            ctx.say(format!("消す (apply で): {what}"));
            Outcome::new(Kind::Fix, format!("{head} → apply で値を消す"))
        }
        Mode::DryRun { .. } => {
            ctx.say(format!("[dry-run] 消す: {what}"));
            Outcome::new(Kind::Fix, format!("[dry-run] {head} → 値を消す ({what})"))
        }
        Mode::Apply { .. } => match read(ctx.sys, shell, DISCORD, true) {
            Ok(after) => {
                let left = after.present(DISCORD);
                if !left.is_empty() {
                    let left: Vec<&str> = left.iter().map(|(n, _)| n.as_str()).collect();
                    return Outcome::new(
                        Kind::Failed,
                        format!("{} を消せなかった (消した後も残っている)", left.join("・")),
                    );
                }
                for (name, value) in &found {
                    ctx.say(format!("消しました: {name} ({value})"));
                }
                Outcome::new(
                    Kind::Ok,
                    "Discord の自動起動 (起動時に自動で開く) を off にした (Run・StartupApproved の値を消した)",
                )
            }
            Err(e) => Outcome::new(Kind::Failed, format!("{what} を消せない ({e})")),
        },
    }
}

/// システムトレイに最小化: settings.json の `MINIMIZE_TO_TRAY` を false にする (check と dry-run は書かない)。`running` は動いている Discord の
/// 数 (確かめられなければ None)
fn tray_row(ctx: &mut Ctx, mode: Mode, running: Option<usize>) -> Outcome {
    let path = settings_path(ctx);
    let shown = path.display().to_string();
    let (before, existed) = match std::fs::read_to_string(&path) {
        Ok(text) => match OValue::parse(&text) {
            Ok(v @ OValue::Object(_)) => (v, true),
            Ok(_) => {
                return Outcome::new(
                    Kind::Failed,
                    format!("{shown} が object でない (中身が {{…}} でない) → 手で直す"),
                );
            }
            Err(e) => {
                return Outcome::new(
                    Kind::Failed,
                    format!("{shown} が JSON として壊れている → 手で直す ({e})"),
                );
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (OValue::Object(Vec::new()), false),
        Err(e) => return Outcome::new(Kind::Failed, format!("{shown} が読めない ({e})")),
    };
    let now = before.get(TRAY_KEY);
    if now == Some(&OValue::Bool(false)) {
        ctx.say(format!("登録済みです: {shown} の {TRAY_KEY} は false"));
        return Outcome::new(
            Kind::Ok,
            "Discord のシステムトレイに最小化は off (settings.json の MINIMIZE_TO_TRAY が false)",
        );
    }
    let state = match now {
        _ if !existed => "settings.json が無い".to_string(),
        None => format!("{TRAY_KEY} が無い。既定は true"),
        Some(v) => format!(
            "{TRAY_KEY} が {}",
            serde_json::to_string(v).expect("OValue は JSON にいつも書ける")
        ),
    };
    let head = format!("Discord のシステムトレイに最小化が on ({state})");
    match running {
        None => {
            return Outcome::new(
                Kind::Failed,
                format!(
                    "{head}。Discord が動いているかを確かめられないので、settings.json は書かない"
                ),
            );
        }
        Some(n) if n > 0 => {
            ctx.say(format!(
                "!! Discord が動いている (プロセス {n} 個) ので、{shown} は書きません。動いている間に書くと、Discord がその後に画面で変えた値を保存しなくなり、書いた値も次に起動するまで効かないためです。"
            ));
            return Outcome::new(
                Kind::Manual,
                format!(
                    "{head}。Discord が動いているので settings.json は書かない → ※ の手順で直す"
                ),
            )
            .note(QUIT_NOTE);
        }
        Some(_) => {}
    }
    let mut after = before.clone();
    after.set(TRAY_KEY, OValue::Bool(false));
    let kind = if existed { Kind::Fix } else { Kind::Missing };
    let todo = if existed {
        format!("{TRAY_KEY} を false にする")
    } else {
        format!("{TRAY_KEY}: false だけで作る")
    };
    match mode {
        Mode::Check => {
            ctx.say(format!("{todo} (apply で): {shown}"));
            Outcome::new(kind, format!("{head} → apply で {todo}"))
        }
        Mode::DryRun { .. } => {
            ctx.say(format!("[dry-run] {todo}: {shown}"));
            Outcome::new(kind, format!("[dry-run] {head} → {todo}"))
        }
        Mode::Apply { .. } => {
            if existed {
                let dir = ctx.state_dir.join(ID).join("backup");
                match fsutil::backup_copy(&path, &dir, "settings", BACKUPS) {
                    Ok(copied) => ctx.say(format!("前の中身を写しました: {}", copied.display())),
                    Err(e) => {
                        return Outcome::new(
                            Kind::Failed,
                            format!("{shown} を控えに写せないので書かない ({e})"),
                        );
                    }
                }
            }
            match fsutil::write_atomic(&path, discord_json(&after).as_bytes()) {
                Ok(()) => {
                    ctx.say(format!("書きました: {shown} の {TRAY_KEY} を false"));
                    Outcome::new(
                        Kind::Ok,
                        "Discord のシステムトレイに最小化を off にした (settings.json の MINIMIZE_TO_TRAY を false。次に Discord を起動すると効く)",
                    )
                }
                Err(e) => Outcome::new(Kind::Failed, format!("{shown} を書けない ({e})")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 名札: id・order 98 (手順 discord (97) の後)・道具の switch windowsDiscord
    //! - 本文: 鍵・値・プロセスの名前を env で渡し、読むだけのときは消す印を 0 にする (外の env に 1 が残っていても消さない)。行の読み方
    //!   (`run none`・`run value …`・`approved …`・`running …`・`deleted …`・`error: …`・行の欠け)
    //! - 自動起動: 値が無ければ揃っている。あれば check・dry-run は消さずに知らせ、apply は消す本文を流して、消えたことを読み直して確かめる。
    //!   StartupApproved だけ残っていても消す。消した後も残る・読めない・PowerShell が無いのは誤り
    //! - トレイに最小化: false なら書かない。true・無い・型が違うなら、Discord が動いていなければ apply で false にする (ほかのキーと順と形を残し、
    //!   Discord と同じ形で書く。前の中身を写す)。settings.json が無ければ MINIMIZE_TO_TRAY だけで作る (写さない)。check と dry-run は書かない。
    //!   Discord が動いていれば、どの mode でも書かずに ※ (段 2) で知らせる。動いているかを確かめられなければ書かない。壊れた JSON・object で
    //!   ないものは書かない
    //! - 2 回目の apply は何もしない (消す本文も流さず、書かない)
    //! - Windows: 本物の PowerShell が、使い捨ての鍵で値を読み・消す (日本語の値も UTF-8 で届く)・鍵が無くても値が無いと読む・プロセスを数える

    use super::*;
    use crate::host::Groups;
    use crate::manifest::Roots;
    use crate::process::{CommandSpec, RunResult};
    use crate::steps::ps1::decode_command;
    use crate::testutil::TrackedMutex;
    use crate::testutil::{FakeSys, TempDir};
    use std::sync::Arc;

    const APPLY: Mode = Mode::Apply { force: false };
    const DRY: Mode = Mode::DryRun { force: false };
    const ON: &str = "[tools]\nwindowsDiscord = true\n";

    const RUN_VALUE: &str = r#""C:\Users\a\AppData\Local\Discord\Update.exe" --processStart Discord.exe --process-start-args "--start-inactive""#;
    const APPROVED_VALUE: &str = "02 00 00 00 00 00 00 00 00 00 00 00";

    /// 偽のレジストリと Discord (PowerShell の本文の答え)。消す本文が来たら値を消す
    #[derive(Clone, Debug)]
    struct Reg {
        run: Option<String>,
        approved: Option<String>,
        running: usize,
        /// 消す本文で消さない (消した後も残る)
        sticky: bool,
        /// 本文が落ちる (error: の行と終了コード 1)
        broken: bool,
    }

    impl Reg {
        fn on() -> Self {
            Reg {
                run: Some(RUN_VALUE.to_string()),
                approved: Some(APPROVED_VALUE.to_string()),
                running: 0,
                sticky: false,
                broken: false,
            }
        }

        fn off() -> Self {
            Reg {
                run: None,
                approved: None,
                ..Reg::on()
            }
        }
    }

    fn line(tag: &str, v: &Option<String>) -> String {
        match v {
            Some(v) => format!("{tag} value {v}"),
            None => format!("{tag} none"),
        }
    }

    /// 偽の pwsh。本文に env で渡したものを確かめ、偽のレジストリの状態を答える
    fn pwsh(reg: Arc<TrackedMutex<Reg>>) -> FakeSys {
        FakeSys::new(move |c: &CommandSpec| {
            assert_eq!(decode_command(c).as_deref(), Some(SCRIPT));
            assert_eq!(
                c.env_value("DOTFILES_DISCORD_RUN_KEY").as_deref(),
                Some(DISCORD.run_key)
            );
            assert_eq!(
                c.env_value("DOTFILES_DISCORD_APPROVED_KEY").as_deref(),
                Some(DISCORD.approved_key)
            );
            assert_eq!(
                c.env_value("DOTFILES_DISCORD_VALUE").as_deref(),
                Some("Discord")
            );
            assert_eq!(
                c.env_value("DOTFILES_DISCORD_PROCESS").as_deref(),
                Some("Discord")
            );
            let mut r = reg.lock();
            if r.broken {
                return RunResult {
                    exit: Exit::Code(1),
                    output: vec!["error: Requested registry access is not allowed.".into()],
                };
            }
            let mut output = Vec::new();
            match c.env_value("DOTFILES_DISCORD_DELETE").as_deref() {
                Some("1") => {
                    if !r.sticky {
                        if r.run.take().is_some() {
                            output.push("deleted run".to_string());
                        }
                        if r.approved.take().is_some() {
                            output.push("deleted approved".to_string());
                        }
                    }
                }
                Some("0") => {}
                other => panic!("DOTFILES_DISCORD_DELETE が 0 か 1 でない: {other:?}"),
            }
            output.push(line("run", &r.run));
            output.push(line("approved", &r.approved));
            output.push(format!("running {}", r.running));
            RunResult {
                exit: Exit::Code(0),
                output,
            }
        })
        .with_program("pwsh", "C:/pwsh/pwsh.exe")
    }

    fn settings_file(t: &TempDir) -> PathBuf {
        t.path()
            .join("home")
            .join("AppData")
            .join("Roaming")
            .join("discord")
            .join("settings.json")
    }

    fn backup_dir(t: &TempDir) -> PathBuf {
        t.path().join("state").join(ID).join("backup")
    }

    fn run_step(t: &TempDir, sys: &FakeSys, mode: Mode) -> (Vec<Outcome>, String) {
        let mut out = Vec::new();
        let host =
            crate::host::parse(ON, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let outcomes = {
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host,
                sys,
                out: &mut out,
            };
            DiscordSettings.run(&mut ctx, mode)
        };
        (outcomes, String::from_utf8(out).unwrap())
    }

    /// 打たれた本文のうち、消す本文の数
    fn deletes(sys: &FakeSys) -> usize {
        sys.calls()
            .iter()
            .filter(|c| c.env_value("DOTFILES_DISCORD_DELETE").as_deref() == Some("1"))
            .count()
    }

    /// Discord が書く形の settings.json (`JSON.stringify(settings, null, 2)`)
    const SETTINGS_ON: &str = "{\n  \"BACKGROUND_COLOR\": \"#202225\",\n  \"IS_MAXIMIZED\": false,\n  \"IS_MINIMIZED\": false,\n  \"WINDOW_BOUNDS\": {\n    \"x\": 312,\n    \"y\": 81,\n    \"width\": 1296,\n    \"height\": 878\n  },\n  \"chromiumSwitches\": {},\n  \"START_MINIMIZED\": true,\n  \"MINIMIZE_TO_TRAY\": true,\n  \"offloadAdmControls\": true\n}";

    #[test]
    fn info_runs_after_the_discord_install() {
        let i = DiscordSettings.info();
        assert_eq!(i.id, "discord-settings");
        assert_eq!(i.order, 98);
        assert_eq!(i.gate, Gate::Tool("windowsDiscord"));
        assert!(i.ported);
        let install = crate::steps::ensure::SPECS
            .iter()
            .find(|s| s.id == "discord")
            .unwrap();
        assert!(install.order < i.order);
        assert_eq!(install.gate, i.gate);
    }

    #[test]
    fn script_is_ascii_and_takes_names_from_env() {
        assert!(SCRIPT.is_ascii());
        for name in [
            "DOTFILES_DISCORD_RUN_KEY",
            "DOTFILES_DISCORD_APPROVED_KEY",
            "DOTFILES_DISCORD_VALUE",
            "DOTFILES_DISCORD_PROCESS",
            "DOTFILES_DISCORD_DELETE",
        ] {
            assert!(SCRIPT.contains(&format!("$env:{name}")), "{name}");
        }
        // 鍵と値の名前を本文に書き込まない (試験は使い捨ての鍵を env で渡す)
        assert!(!SCRIPT.contains("CurrentVersion"));
        assert!(!SCRIPT.contains("'Discord'"));
    }

    #[test]
    fn parse_reads_the_lines() {
        let lines = |ls: &[&str]| ls.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse(&lines(&[
                "deleted run",
                &format!("run value {RUN_VALUE}"),
                "approved none\r",
                "running 3",
            ])),
            Ok(Startup {
                run: Some(RUN_VALUE.to_string()),
                approved: None,
                running: 3,
                deleted: vec!["run".to_string()],
            })
        );
        // 値が空の文字列でも、ある (空白は PowerShell が付けた区切り)
        assert_eq!(
            parse(&lines(&["run value", "approved value ", "running 0"]))
                .unwrap()
                .run,
            Some(String::new())
        );
        assert_eq!(
            parse(&lines(&["run none", "approved none", "error: denied"])),
            Err("denied".to_string())
        );
        let e = parse(&lines(&["run none", "approved none"])).unwrap_err();
        assert!(e.contains("そろっていない"), "{e}");
        assert!(parse(&lines(&["run none", "approved none", "running x"])).is_err());
    }

    #[test]
    fn autostart_values_are_deleted_only_in_apply() {
        let t = TempDir::new("discord-autostart");
        // トレイの側はそろえておく
        t.write(
            "home/AppData/Roaming/discord/settings.json",
            "{\n  \"MINIMIZE_TO_TRAY\": false\n}",
        );
        let reg = Arc::new(TrackedMutex::new(Reg::on()));
        let sys = pwsh(reg.clone());
        for mode in [Mode::Check, DRY] {
            let (o, _) = run_step(&t, &sys, mode);
            assert_eq!(o.len(), 2);
            assert_eq!(o[0].kind, Kind::Fix, "{mode:?}: {o:?}");
            assert!(
                o[0].text.contains("自動起動 (起動時に自動で開く) が on"),
                "{o:?}"
            );
            assert_eq!(o[1].kind, Kind::Ok, "{o:?}");
        }
        assert_eq!(deletes(&sys), 0, "check と dry-run は消さない");
        assert!(reg.lock().run.is_some());

        let (o, out) = run_step(&t, &sys, APPLY);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}");
        assert!(o[0].text.contains("off にした"), "{o:?}");
        assert_eq!(deletes(&sys), 1);
        assert!(reg.lock().run.is_none() && reg.lock().approved.is_none());
        assert!(out.contains(&format!(
            "消しました: HKCU\\{} の Discord ({RUN_VALUE})",
            DISCORD.run_key
        )));
        assert!(out.contains(&format!(
            "消しました: HKCU\\{} の Discord ({APPROVED_VALUE})",
            DISCORD.approved_key
        )));

        // 2 回目は読むだけ
        let (o, out) = run_step(&t, &sys, APPLY);
        assert_eq!(
            o[0],
            Outcome::new(
                Kind::Ok,
                "Discord の自動起動 (起動時に自動で開く) は off (Run に値が無い)"
            )
        );
        assert!(out.contains("登録済みです: Discord の自動起動は off"));
        assert_eq!(deletes(&sys), 1);
    }

    /// Run の値が無くても、StartupApproved の値が残っていれば消す (Discord がトグルを off にしたときと同じく、2 つとも無い形にする)
    #[test]
    fn leftover_startup_approved_value_is_deleted() {
        let t = TempDir::new("discord-approved");
        let reg = Arc::new(TrackedMutex::new(Reg {
            run: None,
            ..Reg::on()
        }));
        let sys = pwsh(reg.clone());
        let (o, _) = run_step(&t, &sys, Mode::Check);
        assert_eq!(o[0].kind, Kind::Fix);
        assert!(
            o[0].text.contains("StartupApproved の値が残っている"),
            "{o:?}"
        );
        let (o, _) = run_step(&t, &sys, APPLY);
        assert_eq!(o[0].kind, Kind::Ok, "{o:?}");
        assert!(reg.lock().approved.is_none());
    }

    #[test]
    fn autostart_failures_are_reported() {
        // 消した後も残る
        let t = TempDir::new("discord-autostart-sticky");
        let reg = Arc::new(TrackedMutex::new(Reg {
            sticky: true,
            ..Reg::on()
        }));
        let (o, _) = run_step(&t, &pwsh(reg), APPLY);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(
            o[0].text.contains("消せなかった (消した後も残っている)"),
            "{o:?}"
        );

        // 本文が落ちる: 自動起動は確かめられず、トレイは Discord が動いているか分からないので書かない
        let t = TempDir::new("discord-autostart-broken");
        let reg = Arc::new(TrackedMutex::new(Reg {
            broken: true,
            ..Reg::on()
        }));
        let (o, _) = run_step(&t, &pwsh(reg), APPLY);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(
            o[0].text
                .contains("確かめられない (Requested registry access is not allowed.)"),
            "{o:?}"
        );
        assert_eq!(o[1].kind, Kind::Failed);
        assert!(
            o[1].text.contains("動いているかを確かめられないので"),
            "{o:?}"
        );
        assert!(!settings_file(&t).exists());
        // トレイが揃っていれば、動いているかが分からなくても揃っている
        t.write(
            "home/AppData/Roaming/discord/settings.json",
            "{\n  \"MINIMIZE_TO_TRAY\": false\n}",
        );
        let reg = Arc::new(TrackedMutex::new(Reg {
            broken: true,
            ..Reg::on()
        }));
        let (o, _) = run_step(&t, &pwsh(reg), APPLY);
        assert_eq!(o[1].kind, Kind::Ok, "{o:?}");

        // PowerShell が無い
        let t = TempDir::new("discord-autostart-no-pwsh");
        let sys = FakeSys::new(|_| panic!("打たない"));
        let (o, _) = run_step(&t, &sys, APPLY);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(o[0].text.contains("PowerShell が見つからない"), "{o:?}");
        assert_eq!(o[1].kind, Kind::Failed);
        assert!(!settings_file(&t).exists());

        // 時間切れ
        let sys = FakeSys::new(|_| RunResult {
            exit: Exit::TimedOut,
            output: vec![],
        })
        .with_program("pwsh", "C:/pwsh/pwsh.exe");
        let (o, _) = run_step(&t, &sys, Mode::Check);
        assert!(o[0].text.contains("60 秒たっても終わらなかった"), "{o:?}");
    }

    /// settings.json が無い (Discord をまだ起動していない) なら、MINIMIZE_TO_TRAY だけで作る。check と dry-run は作らない
    #[test]
    fn tray_creates_settings_when_missing() {
        let t = TempDir::new("discord-tray-missing");
        let sys = pwsh(Arc::new(TrackedMutex::new(Reg::off())));
        let p = settings_file(&t);
        for mode in [Mode::Check, DRY] {
            let (o, _) = run_step(&t, &sys, mode);
            assert_eq!(o[0].kind, Kind::Ok);
            assert_eq!(o[1].kind, Kind::Missing, "{mode:?}: {o:?}");
            assert!(o[1].text.contains("settings.json が無い"), "{o:?}");
            assert!(
                o[1].text.contains("MINIMIZE_TO_TRAY: false だけで作る"),
                "{o:?}"
            );
            assert!(!p.exists());
        }
        let (o, _) = run_step(&t, &sys, APPLY);
        assert_eq!(o[1].kind, Kind::Ok, "{o:?}");
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            "{\n  \"MINIMIZE_TO_TRAY\": false\n}"
        );
        assert!(!backup_dir(&t).exists(), "無かったものは写さない");
    }

    /// true を false にする。ほかのキー・順・形 (Discord の JSON.stringify(…, null, 2)) を残し、前の中身を写す。2 回目は書かない
    #[test]
    fn tray_sets_false_and_keeps_the_rest() {
        let t = TempDir::new("discord-tray-true");
        let p = t.write("home/AppData/Roaming/discord/settings.json", SETTINGS_ON);
        let sys = pwsh(Arc::new(TrackedMutex::new(Reg::off())));
        for mode in [Mode::Check, DRY] {
            let (o, _) = run_step(&t, &sys, mode);
            assert_eq!(o[1].kind, Kind::Fix, "{mode:?}: {o:?}");
            assert!(o[1].text.contains("(MINIMIZE_TO_TRAY が true)"), "{o:?}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), SETTINGS_ON);
        }
        let (o, out) = run_step(&t, &sys, APPLY);
        assert_eq!(o[1].kind, Kind::Ok, "{o:?}");
        assert!(out.contains("前の中身を写しました"), "{out}");
        let want = SETTINGS_ON.replace("\"MINIMIZE_TO_TRAY\": true", "\"MINIMIZE_TO_TRAY\": false");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
        let copies: Vec<_> = std::fs::read_dir(backup_dir(&t)).unwrap().collect();
        assert_eq!(copies.len(), 1);
        let copy = copies[0].as_ref().unwrap().path();
        assert_eq!(std::fs::read_to_string(copy).unwrap(), SETTINGS_ON);

        // 2 回目は書かない (写しも増えない)
        let (o, out) = run_step(&t, &sys, APPLY);
        assert_eq!(o[1].kind, Kind::Ok);
        assert!(out.contains("登録済みです"), "{out}");
        assert_eq!(std::fs::read_dir(backup_dir(&t)).unwrap().count(), 1);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
    }

    /// キーが無ければ末尾に足す (Discord の settings[key] = value と同じ場所)。型が違う値 (文字列の "false" は Discord では on) も false にする
    #[test]
    fn tray_appends_or_replaces_odd_values() {
        let t = TempDir::new("discord-tray-append");
        let sys = pwsh(Arc::new(TrackedMutex::new(Reg::off())));
        let p = t.write(
            "home/AppData/Roaming/discord/settings.json",
            "{\n  \"BACKGROUND_COLOR\": \"#202225\",\n  \"chromiumSwitches\": {}\n}",
        );
        let (o, _) = run_step(&t, &sys, Mode::Check);
        assert!(
            o[1].text.contains("(MINIMIZE_TO_TRAY が無い。既定は true)"),
            "{o:?}"
        );
        run_step(&t, &sys, APPLY);
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            "{\n  \"BACKGROUND_COLOR\": \"#202225\",\n  \"chromiumSwitches\": {},\n  \"MINIMIZE_TO_TRAY\": false\n}"
        );

        std::fs::write(
            &p,
            "{\"MINIMIZE_TO_TRAY\":\"false\",\"a\":[1,2.5,\"日本語\"]}",
        )
        .unwrap();
        let (o, _) = run_step(&t, &sys, Mode::Check);
        assert!(
            o[1].text.contains("(MINIMIZE_TO_TRAY が \"false\")"),
            "{o:?}"
        );
        run_step(&t, &sys, APPLY);
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            "{\n  \"MINIMIZE_TO_TRAY\": false,\n  \"a\": [\n    1,\n    2.5,\n    \"日本語\"\n  ]\n}"
        );
    }

    /// Discord が動いていれば、どの mode でも書かずに段 2 の ※ で知らせる (自動起動の値は apply で消す)。false なら動いていても揃っている
    #[test]
    fn tray_is_left_alone_while_discord_runs() {
        let t = TempDir::new("discord-tray-running");
        let p = t.write("home/AppData/Roaming/discord/settings.json", SETTINGS_ON);
        let reg = Arc::new(TrackedMutex::new(Reg {
            running: 4,
            ..Reg::on()
        }));
        let sys = pwsh(reg.clone());
        for mode in [Mode::Check, DRY, APPLY] {
            let (o, out) = run_step(&t, &sys, mode);
            assert_eq!(o[1].kind, Kind::Manual, "{mode:?}: {o:?}");
            assert!(
                o[1].text
                    .contains("Discord が動いているので settings.json は書かない → ※ の手順で直す"),
                "{o:?}"
            );
            assert_eq!(o[1].notes, vec![QUIT_NOTE.to_string()]);
            assert!(
                out.contains("!! Discord が動いている (プロセス 4 個)"),
                "{out}"
            );
            assert_eq!(std::fs::read_to_string(&p).unwrap(), SETTINGS_ON);
        }
        assert!(!backup_dir(&t).exists());
        assert!(reg.lock().run.is_none(), "自動起動の値は動いていても消す");

        // 無いときも、動いていれば作らない (Discord は読んだときに無かったファイルを、保存するときに上書きする)
        std::fs::remove_file(&p).unwrap();
        let (o, _) = run_step(&t, &sys, APPLY);
        assert_eq!(o[1].kind, Kind::Manual, "{o:?}");
        assert!(!p.exists());

        std::fs::write(&p, "{\n  \"MINIMIZE_TO_TRAY\": false\n}").unwrap();
        let (o, _) = run_step(&t, &sys, APPLY);
        assert_eq!(o[1].kind, Kind::Ok, "{o:?}");
    }

    #[test]
    fn tray_refuses_broken_settings() {
        let t = TempDir::new("discord-tray-broken");
        let sys = pwsh(Arc::new(TrackedMutex::new(Reg::off())));
        for (text, want) in [
            (
                "{\"MINIMIZE_TO_TRAY\": tru",
                "JSON として壊れている → 手で直す",
            ),
            ("[]", "object でない"),
        ] {
            let p = t.write("home/AppData/Roaming/discord/settings.json", text);
            let (o, _) = run_step(&t, &sys, APPLY);
            assert_eq!(o[1].kind, Kind::Failed, "{text}: {o:?}");
            assert!(o[1].text.contains(want), "{o:?}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
        }
        assert!(!backup_dir(&t).exists());
    }

    /// ※ の行は段の印で始め、頭に ※ を書かない (締めの表が付ける)
    #[test]
    fn quit_note_carries_a_tier() {
        assert_eq!(crate::report::note_tier(QUIT_NOTE), Some(2));
        assert!(!QUIT_NOTE.starts_with('※'));
        assert!(QUIT_NOTE.contains(&format!("dotfiles apply --steps {ID}")));
    }

    /// 本物の PowerShell が、使い捨ての鍵 (HKCU\Software\dotfiles-test-discord-…) で値を読み・消す (Windows だけ。本物の Run の鍵には触らない)。
    /// 日本語の値も UTF-8 で届き、鍵が無くても値が無いと読む。プロセスは名前で数える (本文を流している PowerShell 自身)。pwsh が PATH に
    /// 無ければ飛ばす
    #[cfg(windows)]
    #[test]
    fn real_pwsh_reads_and_deletes_scratch_values() {
        use crate::process::RealSys;

        /// 使い捨ての鍵 (HKCU の下の 1 段。落ちても drop で丸ごと消す)
        struct Scratch {
            pwsh: PathBuf,
            root: String,
            run_key: String,
            approved_key: String,
        }
        impl Scratch {
            /// 鍵の名前を env (T_ROOT・T_RUN・T_APPROVED) で渡して本文を流す
            fn ps(&self, script: &str) -> RunResult {
                let spec = encoded_command(self.pwsh.clone(), script, Duration::from_secs(60))
                    .env("T_ROOT", &self.root)
                    .env("T_RUN", &self.run_key)
                    .env("T_APPROVED", &self.approved_key);
                RealSys.run(&spec, &mut |_| {})
            }
            fn ok(&self, script: &str) {
                let r = self.ps(script);
                assert_eq!(r.exit, Exit::Code(0), "{script}: {:?}", r.output);
            }
            fn target(&self) -> Target<'_> {
                Target {
                    run_key: &self.run_key,
                    approved_key: &self.approved_key,
                    value: "Discord",
                    process: "dotfiles-no-such-process",
                }
            }
        }
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = self.ps(
                    "[Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($env:T_ROOT, $false)",
                );
            }
        }

        let Some(pwsh) = RealSys.which("pwsh") else {
            return;
        };
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = format!(
            r"Software\dotfiles-test-discord-{}-{nanos}",
            std::process::id()
        );
        let scratch = Scratch {
            pwsh: pwsh.clone(),
            run_key: format!(r"{root}\Run"),
            approved_key: format!(r"{root}\StartupApproved\Run"),
            root,
        };
        let jp = r#""C:\Users\山田\AppData\Local\Discord\Update.exe" --processStart Discord.exe"#;
        scratch.ok(&format!(
            "$k = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($env:T_RUN); $k.SetValue('Discord', '{}', 'String'); $k.SetValue('Other', 'x', 'String'); $k.Close()\n$a = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($env:T_APPROVED); $a.SetValue('Discord', [byte[]](2,0,0,0,0,0,0,0,0,0,0,0), 'Binary'); $a.Close()",
            jp.replace('\'', "''")
        ));
        let target = scratch.target();
        let s = read(&RealSys, &pwsh, target, false).unwrap();
        assert_eq!(s.run.as_deref(), Some(jp));
        assert_eq!(s.approved.as_deref(), Some(APPROVED_VALUE));
        assert_eq!(s.running, 0);
        assert!(s.deleted.is_empty());

        // 本文を流している PowerShell 自身を数える
        let me = pwsh.file_stem().unwrap().to_string_lossy().into_owned();
        let s = read(
            &RealSys,
            &pwsh,
            Target {
                process: &me,
                ..target
            },
            false,
        )
        .unwrap();
        assert!(s.running >= 1, "{s:?}");

        // 消す: 2 つの Discord だけを消し、ほかの値は残す
        let s = read(&RealSys, &pwsh, target, true).unwrap();
        assert_eq!(s.run, None);
        assert_eq!(s.approved, None);
        assert_eq!(s.deleted, vec!["run".to_string(), "approved".to_string()]);
        let s = read(&RealSys, &pwsh, target, true).unwrap();
        assert!(s.deleted.is_empty(), "無ければ何も消さない: {s:?}");
        scratch.ok("$k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($env:T_RUN); if ($k.GetValue('Other') -ne 'x') { exit 1 }; $k.Close(); exit 0");

        // 鍵が無くても値が無いと読む (消す本文も落ちない)
        scratch.ok("[Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree($env:T_ROOT, $false)");
        let s = read(&RealSys, &pwsh, target, false).unwrap();
        assert_eq!((s.run, s.approved), (None, None));
        let s = read(&RealSys, &pwsh, target, true).unwrap();
        assert!(s.deleted.is_empty(), "{s:?}");
    }
}
