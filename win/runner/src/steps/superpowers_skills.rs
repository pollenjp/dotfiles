//! agy-superpowers・codex-superpowers (order 52): superpowers (obra/superpowers) の skill を、Antigravity (agy) と Codex CLI の skill の置き場
//! (`%USERPROFILE%\.gemini\config\skills`・`%USERPROFILE%\.codex\skills`) へ実体出力する。Linux の home-manager (`nix/pkgs/superpowers` を
//! `home/modules/agy.nix`・`codex.nix` が張る) に当たる。Claude Code には配らない (公式の plugin で入れる)。
//!
//! 1. 版・zip の sha256・配る skill の名前は、dotfiles の clone の `nix/pkgs/superpowers/release.json` (Linux と同じ 1 か所。runner が動くときに読む)
//! 2. 写しの置き場 `%LOCALAPPDATA%\dotfiles\superpowers\<版>-<sha256 の頭 12 字>\skills\` に、配る skill が全部 (SKILL.md つきで) あり、
//!    確かめた印 (`verified`) があれば、それを使う。無ければ (apply のときだけ) GitHub の tag の zip
//!    (`https://github.com/obra/superpowers/archive/refs/tags/v<版>.zip`) を落とし、SHA-256 を release.json と照らし、解いて
//!    `superpowers-<版>/skills/` の下の dir の名前が release.json の skills と同じかを確かめてから写しの置き場に移し、印を書く。ほかの版の写しは消す
//!    (zip の comment の commit は Linux の Nix の build が照らす。同じ sha256 の zip なので、ここでは照らさない)
//! 3. 写しの skill を `skill_deploy::sync_skills_verbatim` で、中身を変えずにエージェントの skill の置き場へ写す (記録
//!    `%LOCALAPPDATA%\dotfiles\state\<id>.deployed.json` で、版を上げて消えたファイルを片付け、記録の無い違う中身は衝突として触らない)。
//!    無効 skill (`agy_files::disabled_skills`) は配らない
//!
//! - check と dry-run は落とさない。写しが無ければ「apply で落とす」と知らせる (写しがあれば、配る差を出す)
//! - 落とせない (つながらない・HTTP の誤り)・SHA-256 や skill の名前が合わないときは ⚠ (前に配ったものはそのまま)
//! - PowerShell の本文 (`SCRIPT`) は `-EncodedCommand` で渡し、値は env で渡す (cc-pages と同じ形)

use super::agy_files::disabled_skills;
use super::linker::{Linker, Source};
use super::ps1::{encoded_command, find_powershell};
use super::release_bin::{Fetch, classify};
use super::skill_deploy;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_all_ok_with_record};
use crate::agent_render::Agent;
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::process::CommandSpec;
use crate::record::Records;
use crate::report::Kind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// 版・sha256・配る skill を固定したファイル (dotfiles の clone の中)
pub const PIN_REL: &str = "nix/pkgs/superpowers/release.json";
/// 写しの置き場 (`%LOCALAPPDATA%` からの相対)
pub const CACHE_REL: &str = "dotfiles/superpowers";
/// 写しを確かめた印のファイル名
pub const MARK: &str = "verified";
/// 落とす PowerShell の待ちの上限 (中で zip は 300 秒で切る)
const DOWNLOAD_SECS: u64 = 400;
/// 解く PowerShell の待ちの上限
const EXPAND_SECS: u64 = 120;

const ENV_ACTION: &str = "DOTFILES_SUPERPOWERS_ACTION";
const ENV_URL: &str = "DOTFILES_SUPERPOWERS_URL";
const ENV_OUT: &str = "DOTFILES_SUPERPOWERS_OUT";
const ENV_ZIP: &str = "DOTFILES_SUPERPOWERS_ZIP";
const ENV_DEST: &str = "DOTFILES_SUPERPOWERS_DEST";

/// 落とす (`download`)・解く (`expand`) PowerShell。落とせなければ `status=<HTTP の番号>`・`error=<文>` を出して 1 で終わる (`classify` が読む)
const SCRIPT: &str = r#"$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
try {
    switch ([string]$env:DOTFILES_SUPERPOWERS_ACTION) {
        'download' {
            if ($PSVersionTable.PSVersion.Major -lt 6) {
                [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
            }
            try {
                Invoke-WebRequest -Uri $env:DOTFILES_SUPERPOWERS_URL -OutFile $env:DOTFILES_SUPERPOWERS_OUT -UseBasicParsing -TimeoutSec 300
            } catch {
                $err = $_
                $status = 0
                try {
                    $p = $err.Exception.PSObject.Properties['Response']
                    if (($null -ne $p) -and ($null -ne $p.Value)) { $status = [int]$p.Value.StatusCode }
                } catch { $status = 0 }
                Write-Output ('status=' + $status)
                Write-Output ('error=' + $err.Exception.Message)
                exit 1
            }
        }
        'expand' {
            Expand-Archive -LiteralPath $env:DOTFILES_SUPERPOWERS_ZIP -DestinationPath $env:DOTFILES_SUPERPOWERS_DEST -Force
        }
        default { Write-Output ('error=知らない動き: ' + $env:DOTFILES_SUPERPOWERS_ACTION); exit 1 }
    }
} catch {
    Write-Output ('error=' + $_.Exception.Message)
    exit 1
}
"#;

/// release.json の中身
#[derive(Debug, Clone, PartialEq)]
pub struct Pin {
    pub version: String,
    pub sha256: String,
    pub skills: Vec<String>,
}

/// release.json を読む (版・64 字の小文字の sha256・空でない skill の名前の並び)
pub fn parse_pin(text: &str) -> Result<Pin, String> {
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("{PIN_REL} が JSON でない ({e})"))?;
    let version = v
        .get("version")
        .and_then(|x| x.as_str())
        .filter(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        })
        .ok_or_else(|| format!("{PIN_REL} の version が版の形でない"))?
        .to_string();
    let sha256 = v
        .get("sha256")
        .and_then(|x| x.as_str())
        .filter(|s| s.len() == 64 && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')))
        .ok_or_else(|| format!("{PIN_REL} の sha256 が 64 字の小文字の 16 進でない"))?
        .to_string();
    let skills: Vec<String> = v
        .get("skills")
        .and_then(|x| x.as_array())
        .ok_or_else(|| format!("{PIN_REL} の skills が配列でない"))?
        .iter()
        .map(|x| x.as_str().map(str::to_string))
        .collect::<Option<_>>()
        .ok_or_else(|| format!("{PIN_REL} の skills に文字列でないものがある"))?;
    if skills.is_empty()
        || skills.iter().any(|s| {
            s.is_empty() || !s.chars().all(crate::hooks::is_skill_name_char) || s.starts_with('.')
        })
    {
        return Err(format!(
            "{PIN_REL} の skills が空か、skill の名前の形でないものがある"
        ));
    }
    Ok(Pin {
        version,
        sha256,
        skills,
    })
}

/// 落とす zip の URL
pub fn zip_url(version: &str) -> String {
    format!("https://github.com/obra/superpowers/archive/refs/tags/v{version}.zip")
}

/// この版の写しの置き場 (`%LOCALAPPDATA%\dotfiles\superpowers\<版>-<sha256 の頭 12 字>`)
pub fn cache_dir(ctx: &Ctx, pin: &Pin) -> PathBuf {
    join_segments(&ctx.roots.local_app_data, CACHE_REL).join(format!(
        "{}-{}",
        pin.version,
        &pin.sha256[..12]
    ))
}

/// `skills_root` の下の dir の名前が `want` と同じで、どれにも SKILL.md があるか (違えばわけ)
pub fn check_skills(skills_root: &Path, want: &[String]) -> Result<(), String> {
    let mut have: Vec<String> = std::fs::read_dir(skills_root)
        .map_err(|e| format!("{} が読めない ({e})", skills_root.display()))?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    have.sort();
    let mut want_sorted = want.to_vec();
    want_sorted.sort();
    if have != want_sorted {
        let missing: Vec<&String> = want_sorted.iter().filter(|w| !have.contains(w)).collect();
        let extra: Vec<&String> = have.iter().filter(|h| !want_sorted.contains(h)).collect();
        return Err(format!(
            "skill の名前が {PIN_REL} の skills と違う (無い: {missing:?} / 余分: {extra:?})"
        ));
    }
    if let Some(n) = want
        .iter()
        .find(|n| !skills_root.join(n).join("SKILL.md").is_file())
    {
        return Err(format!("skills/{n} に SKILL.md が無い"));
    }
    Ok(())
}

/// 写しが使えるか (印があり、配る skill が揃っている)
pub fn ready(cache: &Path, pin: &Pin) -> bool {
    cache.join(MARK).is_file() && check_skills(&cache.join("skills"), &pin.skills).is_ok()
}

/// 落とした作業の dir を、抜けるときに消す
struct WorkDir(PathBuf);

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ps(shell: &Path, action: &str, secs: u64) -> CommandSpec {
    encoded_command(shell.to_path_buf(), SCRIPT, Duration::from_secs(secs))
        .env_remove("PSModulePath")
        .env(ENV_ACTION, action)
        .stdout_only()
}

fn ps_error(r: &crate::process::RunResult) -> String {
    r.output
        .iter()
        .find_map(|l| l.trim().strip_prefix("error=").map(str::to_string))
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| format!("{:?}: {}", r.exit, r.output.join(" / ")))
}

/// zip を落として確かめ、写しの置き場に置く。置いた写しの dir を返す (失敗は ⚠ の行)
fn fetch(ctx: &mut Ctx, pin: &Pin, cache: &Path) -> Result<(), Outcome> {
    let failed = |text: String| Outcome::new(Kind::Failed, text);
    let Some(shell) = find_powershell(ctx) else {
        return Err(failed(
            "PowerShell (pwsh・powershell) が見つからず、superpowers の zip を落とせない".into(),
        ));
    };
    let root = join_segments(&ctx.roots.local_app_data, CACHE_REL);
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let work = root.join(format!("download-{}-{nanos}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&work) {
        return Err(failed(format!(
            "落とす場所を作れない: {} ({e})",
            work.display()
        )));
    }
    let _cleanup = WorkDir(work.clone());
    let url = zip_url(&pin.version);
    let zip = work.join(format!("superpowers-{}.zip", pin.version));
    ctx.say(format!("+ 落とす: {url}"));
    let r = ctx.sys.run(
        &ps(&shell, "download", DOWNLOAD_SECS)
            .env(ENV_URL, &url)
            .env(ENV_OUT, &zip),
        &mut |_| {},
    );
    let why = match classify(&r) {
        Fetch::Done => None,
        Fetch::NotFound => Some("HTTP 404 (tag が無い)".to_string()),
        Fetch::Failed(why) => Some(why),
    };
    if let Some(why) = why {
        return Err(failed(format!("superpowers v{} の zip を落とせない ({why})", pin.version))
            .note("github.com に届くか (ネットワーク・プロキシ) を確かめて dotfiles apply を打ち直す。前に配った skill はそのまま"));
    }
    let have =
        fsutil::sha256_file(&zip).map_err(|e| failed(format!("落とした zip が読めない ({e})")))?;
    if have != pin.sha256 {
        return Err(failed(format!(
            "落とした zip の SHA-256 ({have}) が {PIN_REL} の値 ({}) と合わない。使わずに止めた",
            pin.sha256
        ))
        .note(format!(
            "GitHub が tag の zip を作り直したか、{PIN_REL} の値の写し違い → Linux で nix build して確かめる。前に配った skill はそのまま"
        )));
    }
    let dest = work.join("x");
    ctx.say(format!("SHA-256 が合う。解く: {}", dest.display()));
    let r = ctx.sys.run(
        &ps(&shell, "expand", EXPAND_SECS)
            .env(ENV_ZIP, &zip)
            .env(ENV_DEST, &dest),
        &mut |_| {},
    );
    if r.code() != Some(0) {
        return Err(failed(format!(
            "superpowers の zip を解けない ({})",
            ps_error(&r)
        )));
    }
    let skills = dest
        .join(format!("superpowers-{}", pin.version))
        .join("skills");
    check_skills(&skills, &pin.skills)
        .map_err(|why| failed(format!("superpowers v{} の zip: {why}", pin.version)))?;
    // 作業の dir の中で写しの形 (skills/ と印) を作ってから、写しの置き場へ名前を替える
    let staged = work.join("staged");
    let moved = std::fs::create_dir_all(&staged)
        .and_then(|_| std::fs::rename(&skills, staged.join("skills")))
        .and_then(|_| std::fs::write(staged.join(MARK), format!("{}\n", pin.sha256)));
    if let Err(e) = moved {
        return Err(failed(format!(
            "写しを作れない: {} ({e})",
            staged.display()
        )));
    }
    if cache.exists() {
        // 印の無い・揃っていない前の写し
        let _ = std::fs::remove_dir_all(cache);
    }
    if let Err(e) = std::fs::rename(&staged, cache) {
        return Err(failed(format!("写しを置けない: {} ({e})", cache.display())));
    }
    // ほかの版の写しと、止められた apply の作業の dir を消す (この手順のものだけ)
    if let Ok(entries) = std::fs::read_dir(&root) {
        for e in entries.flatten() {
            let p = e.path();
            if p != *cache && p != work && e.file_type().is_ok_and(|t| t.is_dir()) {
                let _ = std::fs::remove_dir_all(&p);
            }
        }
    }
    ctx.say(format!("写しを置いた: {}", cache.display()));
    Ok(())
}

/// superpowers の skill を配る手順 (`Agent::Agy` か `Agent::Codex`)
pub struct SuperpowersSkills(pub Agent);

impl SuperpowersSkills {
    fn id(&self) -> &'static str {
        match self.0 {
            Agent::Codex => "codex-superpowers",
            _ => "agy-superpowers",
        }
    }

    /// エージェントの設定の dir (`~/.gemini/config`・`~/.codex`)。`Linker` の置き先の根で、skill は `<これ>\skills`
    fn agent_dir(&self, ctx: &Ctx) -> PathBuf {
        match self.0 {
            Agent::Codex => ctx.roots.user_profile.join(".codex"),
            _ => ctx.roots.user_profile.join(".gemini").join("config"),
        }
    }
}

impl Step for SuperpowersSkills {
    fn info(&self) -> StepInfo {
        let (title, tool) = match self.0 {
            Agent::Codex => (
                "superpowers の skill (nix/pkgs/superpowers/release.json の版) を ~/.codex/skills/ へ配置する",
                "windowsCodex",
            ),
            _ => (
                "superpowers の skill (nix/pkgs/superpowers/release.json の版) を ~/.gemini/config/skills/ へ配置する",
                "windowsAgy",
            ),
        };
        StepInfo {
            id: self.id(),
            order: 52,
            title,
            gate: Gate::Tool(tool),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let pin_path = ctx.repo_path(PIN_REL);
        let pin = match std::fs::read_to_string(&pin_path)
            .map_err(|e| format!("{} が読めない ({e})", pin_path.display()))
            .and_then(|t| parse_pin(&t))
        {
            Ok(p) => p,
            Err(why) => {
                ctx.say(format!("!! {why}"));
                return vec![Outcome::new(Kind::Failed, why)];
            }
        };
        let cache = cache_dir(ctx, &pin);
        if !ready(&cache, &pin) {
            if !mode.writes() {
                let text = format!(
                    "superpowers v{} を落としていない ({}) → apply で落として配る",
                    pin.version,
                    cache.display()
                );
                ctx.say(&text);
                return vec![Outcome::new(Kind::Missing, text)];
            }
            if let Err(o) = fetch(ctx, &pin, &cache) {
                ctx.say(format!("!! {}", o.text));
                return vec![o];
            }
        }
        ctx.say(format!("superpowers v{}: {}", pin.version, cache.display()));
        let skip_skills = match disabled_skills(ctx) {
            Ok(v) => v,
            Err(why) => {
                ctx.say(format!("!! {why}"));
                return vec![Outcome::new(Kind::Failed, why)];
            }
        };
        let record_path = ctx.state_dir.join(format!("{}.deployed.json", self.id()));
        let records = match Records::load(&record_path) {
            Ok(r) => r,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![
                    Outcome::new(
                        Kind::Failed,
                        format!("{} のコピーの記録が壊れている", self.id()),
                    )
                    .note(e),
                ];
            }
        };
        let agent_dir = self.agent_dir(ctx);
        let src = Source {
            root: cache.clone(),
            prev: None,
            foreign_suffix: None,
            kinds: &[],
            skip_skills,
            select: None,
            origin: "superpowers の写し",
            absorb: "superpowers (upstream)",
            step: self.id(),
        };
        let mut w = Linker::new(src, agent_dir.clone(), mode, records);
        skill_deploy::sync_skills_verbatim(ctx, &mut w, &cache, &agent_dir.join("skills"));
        w.run(ctx);
        w.finish(ctx, &record_path, None)
    }

    fn apply_decision(&self, ctx: &Ctx, force: bool, check_outcomes: &[Outcome]) -> ApplyDecision {
        let record_path = ctx.state_dir.join(format!("{}.deployed.json", self.id()));
        skip_if_all_ok_with_record(force, check_outcomes, &record_path)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        match self.0 {
            Agent::Codex => &["agy-superpowers"],
            _ => &[],
        }
    }
}

#[cfg(test)]
mod tests;
