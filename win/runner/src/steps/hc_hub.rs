//! hc-hub (order 60): herdr-app と hc のハブ `~/h` (`C:\Users\<名前>\h`) を、公開のハブの道具 `pjp-hub.exe init` で作る (作り済みなら雛形との
//! 差だけ直す)。Linux の `nix/scripts/bootstrap-herdr-hub.sh` (旧 herdr のハブを hub-init.sh で作る) に当たる。
//!
//! 道具は公開の dotfiles の `nix/pkgs/pjp-tools` の `pjp-hub` (入口 `pjp` が `pjp hub …` で起こすもの) で、手順 pjp-tools (order 54) が
//! `%LOCALAPPDATA%\dotfiles\bin\pjp-hub.exe` に置く。runner はそれを絶対パスで打ち (PATH に足すのは pjp-tools。今の端末の PATH に頼らない)、
//! shim を使わない (privateRepos・claudePrivateSkills が off のハブのホストでも動く。dotfiles-private の ADR 124)。
//!
//! 雛形の settings.json に重ねる skillOverrides (足し分の skill pjp-hc-hub-private の `assets/hub/settings.overlay.json`) は `pjp-hub` が自分で
//! 読む (無ければ重ねない)。`pjp-hub` は `~/.claude/skills/pjp-hc-hub-private/assets/hub/settings.overlay.json`、無ければ private skills の clone の
//! `skills/pjp-hc-hub-private/assets/hub/settings.overlay.json` を読む。手順 claude-skills (order 50) は skill の `SKILL.md`・`references/`・
//! `pjp-env.txt` だけを写して `assets/` を写さないので (dotfiles-private の ADR 129)、重ねは clone の側にある。claudePrivateSkills のホストでは、
//! clone を手順 claude-skills と同じ決まり ([`clone_dir`]。env・新旧の名前・state の控え) で求め、`PJP_SKILLS_DIR` で `pjp-hub.exe` に渡す
//! (`pjp-hub.exe` が自分で clone を探す順 (`PJP_SKILLS_DIR` → state の控え → ghq) によらず、runner が見たのと同じ重ねを読む)。runner の決め方:
//!
//! - `pjp-hub.exe` が無い → 手順 pjp-tools が置いていない (apply は ⚠ で止まり、ほかの手順は進む。check と dry-run は「無い」)
//! - `pjp-hub.exe check` で差を見て、差があれば apply で `pjp-hub.exe init` を引数なしで打つ (既定の `~/h`)。既にあるものを壊さない決まりは
//!   `pjp-hub init` が持つ (まだハブでない場所に雛形の外のものがあれば、何も書かずに止まる。ほかの skill のハブ・別の repo の中も止まる)。
//!   runner は止まったわけを出し、init を打たない
//! - 終了コード 2 (雛形の重ねのファイルが壊れている・git が無いなど設定の誤り) は、道具の文を添えて止まる
//! - claudePrivateSkills のホストで雛形の重ねのファイルがホームの skill の下にも clone の側にも無く (clone が足し分を持つ版に進んでいない)、
//!   作り済みのハブの `.claude\settings.json` に skillOverrides があれば、`pjp-hub.exe` を打たずに ※ で clone を進めるよう知らせる (init すると
//!   重ねの無い雛形で書き直し、skillOverrides が消えて commit される。check・dry-run も同じ行)。`pjp-hub.exe` は Rust の道具を持つ clone
//!   (`Cargo.toml` と `rust-toolchain.toml` がある) だけを clone とみるので、持たない clone の重ねは数えず、`PJP_SKILLS_DIR` も渡さない。
//!   claudePrivateSkills が off のホストは、重ねが無いのが正しいので見ない (clone も渡さない)
//! - init の後に、読むはずの重ねの skillOverrides がハブの settings.json に無ければ failed にし、`dotfiles apply --steps pjp-tools,hc-hub` を
//!   添える (置かれた `pjp-hub.exe` が clone の重ねを読めない古い版のとき。同じ apply の手順 pjp-tools が落ちた・`--steps` で外した)
//!
//! dotfiles-private の docs/adr/064_win_w02_claude_skills_hub_*・docs/adr/124_*・docs/adr/129_*。

use super::claude_accounts::BIN_DIR_REL;
use super::claude_skills::clone_dir;
use super::pjp_tools::exe_name;
use super::ps1::run_streaming;
use super::{Gate, Mode, Outcome, Step, StepInfo};
use crate::context::{Ctx, join_segments};
use crate::process::{CommandSpec, Exit};
use crate::report::Kind;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// pjp-hub.exe check・init の待ちの上限 (init は git init と commit をする)
const HUB_SECS: u64 = 300;
/// pjp hub init が止まる差の印 (pjp-hc-hub の init.rs の diffs が書く)
const STOPS: &str = "このままでは pjp hub init は止まる";
/// 足し分の skill の雛形の重ねのファイル (`%USERPROFILE%` からの相対。pjp-hc-hub の templates.rs の OVERLAY_REL と同じ)。`pjp-hub` が最初に
/// 見る所。前の手順 claude-skills が skill を clone へ junction で張っていた形・手で張った形では、ここにある
const OVERLAY_REL: &str = ".claude/skills/pjp-hc-hub-private/assets/hub/settings.overlay.json";
/// clone の中の雛形の重ねのファイル (clone からの相対。pjp-hc-hub の templates.rs の clone_overlay_path と同じ所)。`pjp-hub` が次に見る所。
/// 今の手順 claude-skills は skill の `assets/` を写さないので、重ねはここにある
const CLONE_OVERLAY_REL: &str = "skills/pjp-hc-hub-private/assets/hub/settings.overlay.json";
/// 重ねの無い clone では init を打たない行の文 (check・dry-run・apply とも)
const NO_OVERLAY: &str = "agent-skills-private (旧 claude-skills) が足し分 (pjp-hc-hub-private) の雛形の重ねを持つ版になっていない。dotfiles --self-update で clone を進めてから apply する (このままだとハブの skillOverrides が消える)";

pub struct HcHub;

/// 打つ道具 (手順 pjp-tools が置く `%LOCALAPPDATA%\dotfiles\bin\pjp-hub.exe`)。
fn hub_exe(ctx: &Ctx) -> PathBuf {
    join_segments(&ctx.roots.local_app_data, BIN_DIR_REL).join(exe_name("pjp-hub"))
}

/// ハブ (`pjp-hub.exe init` の既定の `%USERPROFILE%\h`)。
fn hub_dir(ctx: &Ctx) -> PathBuf {
    ctx.roots.user_profile.join("h")
}

/// settings.json の中身 `text` に、空でない skillOverrides (object) があるか。JSON として読めなければ無いとみる (Claude Code も読めないので、
/// init で消えるものが無い)
fn has_skill_overrides(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}'))
        .ok()
        .and_then(|v| {
            v.get("skillOverrides")
                .and_then(serde_json::Value::as_object)
                .map(|m| !m.is_empty())
        })
        .unwrap_or(false)
}

/// 手順 claude-skills と同じ決まり ([`clone_dir`]) で求めた private skills の clone (agent-skills-private、旧 claude-skills)
struct SkillsClone {
    dir: PathBuf,
    /// `pjp-hub.exe` が clone とみるか (Rust の道具を持つ: `Cargo.toml` と `rust-toolchain.toml` がある。pjp-core の extras::is_skills_clone と
    /// 同じ見方。`PJP_SKILLS_DIR` が clone でなければ、`pjp-hub.exe` はそこの重ねを読まない)
    usable: bool,
}

impl SkillsClone {
    /// claudePrivateSkills のホストの clone。ほかのホストは None (足し分を使わないので、重ねは無いのが正しい)
    fn of(ctx: &Ctx) -> Option<SkillsClone> {
        if !ctx.host.tool("claudePrivateSkills") {
            return None;
        }
        let dir = clone_dir(ctx);
        let usable = dir.join("Cargo.toml").is_file() && dir.join("rust-toolchain.toml").is_file();
        Some(SkillsClone { dir, usable })
    }

    /// `pjp-hub.exe` に `PJP_SKILLS_DIR` で渡す clone (`pjp-hub.exe` が clone とみるものだけ)
    fn for_hub(&self) -> Option<&Path> {
        self.usable.then_some(self.dir.as_path())
    }

    /// 重ねを読めない clone のわけ (読めるなら None)
    fn unusable(&self) -> Option<String> {
        if self.usable {
            None
        } else if !self.dir.is_dir() {
            Some(format!(
                "手順 claude-skills の clone が無い ({}。-Private の bootstrap (Install-Bootstrap.ps1 -Private) が clone する)",
                self.dir.display()
            ))
        } else {
            Some(format!(
                "手順 claude-skills の clone {} に Cargo.toml・rust-toolchain.toml が無い (Rust の道具を持たない古い clone。pjp-hub.exe は clone とみないので、そこの重ねを読まない)",
                self.dir.display()
            ))
        }
    }
}

/// 雛形の重ねのファイルを探す所 (`pjp-hub.exe` と同じ順: ホームの skill の下、次に `pjp-hub.exe` に渡す clone の側)
fn overlay_places(ctx: &Ctx, clone: Option<&Path>) -> Vec<PathBuf> {
    let mut places = vec![join_segments(&ctx.roots.user_profile, OVERLAY_REL)];
    if let Some(c) = clone {
        places.push(join_segments(c, CLONE_OVERLAY_REL));
    }
    places
}

/// claudePrivateSkills のホストで雛形の重ねのファイルがどこにも無いのに、作り済みのハブの `.claude\settings.json` に skillOverrides があるとき、
/// init を打たない行 (init すると重ねの無い雛形で settings.json を書き直し、skillOverrides が消えて commit される)。ほかは None (`clone` が None の
/// claudePrivateSkills が off のホストは、重ねが無いのが正しい)
fn overrides_at_risk(ctx: &Ctx, clone: Option<&SkillsClone>) -> Option<Outcome> {
    let clone = clone?;
    let places = overlay_places(ctx, clone.for_hub());
    if places.iter().any(|p| p.exists()) {
        return None;
    }
    let settings = hub_dir(ctx).join(".claude").join("settings.json");
    let text = std::fs::read_to_string(&settings).ok()?;
    has_skill_overrides(&text).then(|| {
        let shown: Vec<String> = places.iter().map(|p| p.display().to_string()).collect();
        let o = Outcome::new(Kind::Manual, NO_OVERLAY).note(format!(
            "雛形の重ねのファイルが無い: {} (足し分の skill pjp-hc-hub-private の assets。手順 claude-skills は assets を写さないので、clone の側を読む)",
            shown.join("・")
        ));
        let o = match clone.unusable() {
            Some(why) => o.note(why),
            None => o,
        };
        o.note(format!(
            "ハブの {} に skillOverrides がある。runner は pjp-hub.exe init を打たない (足し分を使わないなら、その skillOverrides を消してから apply する)",
            settings.display()
        ))
    })
}

/// init が雛形の重ね (`overlay`) を読まずに書いたとき (重ねに空でない skillOverrides があるのに、init の後のハブの settings.json に無い) の行。
/// 置かれた `pjp-hub.exe` が clone の重ねを読めない古い版 (`PJP_SKILLS_DIR` を見ない) だと起きる。ほかは None
fn dropped_overlay(ctx: &Ctx, overlay: &Path) -> Option<Outcome> {
    let want = std::fs::read_to_string(overlay).is_ok_and(|t| has_skill_overrides(&t));
    let settings = hub_dir(ctx).join(".claude").join("settings.json");
    let have = std::fs::read_to_string(&settings).is_ok_and(|t| has_skill_overrides(&t));
    (want && !have).then(|| {
        Outcome::new(
            Kind::Failed,
            "pjp-hub.exe init が雛形の重ねを読まずに書いた (重ねの skillOverrides がハブの settings.json に入っていない)",
        )
        .note(format!(
            "重ね: {}。置かれた pjp-hub.exe が clone の重ねを読めない古い版のとき (同じ apply の手順 pjp-tools が落ちた・--steps で外した) に起きる",
            overlay.display()
        ))
        .note("dotfiles apply --steps pjp-tools,hc-hub で pjp-hub.exe を新しくして init し直すと、重ねの skillOverrides が戻る")
    })
}

/// `pjp-hub.exe check` の答えの読み方。
enum State {
    Same,
    /// ハブが無い・git repo でない (apply で作る)
    Missing,
    /// 雛形との差 (apply で直す)
    Differs,
    /// init が止まる (人が直す)。添える行
    Stops(Vec<String>),
    /// 確かめられなかった。わけと添える行
    Failed(String, Vec<String>),
}

/// `pjp-hub.exe <sub>` を打つコマンド。`clone` (claudePrivateSkills のホストの、手順 claude-skills の clone) があれば `PJP_SKILLS_DIR` で渡す
/// (`pjp-hub.exe` は重ねをホームの skill の下に無ければ、そこから読む)。ほかのホストでは渡さない
fn pjp_hub(exe: &Path, sub: &str, clone: Option<&Path>) -> CommandSpec {
    let spec = CommandSpec::new(exe)
        .arg(sub)
        .timeout(Duration::from_secs(HUB_SECS));
    match clone {
        Some(c) => spec.env("PJP_SKILLS_DIR", c.as_os_str()),
        None => spec,
    }
}

/// 打つ行の表示 (`+ <exe> <sub>`。clone を渡すなら `(PJP_SKILLS_DIR=<clone>)` を添える)
fn shown(exe: &Path, sub: &str, clone: Option<&Path>) -> String {
    match clone {
        Some(c) => format!("+ {} {sub} (PJP_SKILLS_DIR={})", exe.display(), c.display()),
        None => format!("+ {} {sub}", exe.display()),
    }
}

/// pjp-hc-hub の道具自身が出した行か (`pjp hub check: …`・`pjp hub init: …`)
fn from_hub(line: &str) -> bool {
    let l = line.trim();
    l.starts_with("pjp hub check:") || l.starts_with("pjp hub init:")
}

/// 添える行 (空でない行の最後の 5 行)
fn tail(lines: &[String]) -> Vec<String> {
    let kept: Vec<String> = lines
        .iter()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    kept[kept.len().saturating_sub(5)..].to_vec()
}

/// 道具の行 (`pjp hub …:` で始まる行)。無ければ、最後の 5 行
fn reason(lines: &[String]) -> Vec<String> {
    let own: Vec<String> = lines
        .iter()
        .filter(|l| from_hub(l))
        .map(|l| l.trim().to_string())
        .collect();
    if own.is_empty() { tail(lines) } else { own }
}

/// 差の行 (`差: ` の後ろ) が、ハブそのものが無い・git repo でないことか (`<絶対パス> が無い`・`<絶対パス> は git repo でない`)。雛形の
/// ファイルが無い (`CLAUDE.md が無い`) は違う。
fn hub_absent(diff: &str) -> bool {
    let absolute = diff.contains(":\\") || diff.starts_with('/') || diff.starts_with('\\');
    absolute && (diff.ends_with(" が無い") || diff.ends_with(" は git repo でない"))
}

fn classify(exit: &Exit, lines: &[String]) -> State {
    let diffs: Vec<String> = lines
        .iter()
        .filter_map(|l| l.trim().strip_prefix("差: ").map(str::to_string))
        .collect();
    let hub_said = lines.iter().any(|l| from_hub(l));
    match exit {
        Exit::Code(0) => State::Same,
        Exit::Code(1) if diffs.iter().any(|d| d.contains(STOPS)) => State::Stops(diffs),
        // 差の行が無く、道具が自分で断った (別の repo の中など)
        Exit::Code(1) if diffs.is_empty() && hub_said => State::Stops(tail(lines)),
        // 差の行も道具の行も無い: 道具が自分の文を出さずに落ちた
        Exit::Code(1) if diffs.is_empty() => State::Failed(
            "pjp-hub.exe check が差も止まるわけも出さずに 1 で終わった (上の出力)".to_string(),
            tail(lines),
        ),
        Exit::Code(1) if diffs.iter().any(|d| hub_absent(d)) => State::Missing,
        Exit::Code(1) => State::Differs,
        Exit::Code(2) => State::Failed(
            "pjp-hub.exe check が動けない (設定の誤り。雛形の重ねのファイルが壊れている・git が無いなど。※ の文を直す)".to_string(),
            reason(lines),
        ),
        Exit::TimedOut => State::Failed(
            format!("pjp-hub.exe check が {HUB_SECS} 秒たっても終わらなかった"),
            Vec::new(),
        ),
        Exit::SpawnFailed(e) => State::Failed(
            format!(
                "pjp-hub.exe を起こせない ({e}) → dotfiles apply --steps pjp-tools で置き直す (起こせない exe はわけを出して止まる)"
            ),
            Vec::new(),
        ),
        other => State::Failed(
            format!("pjp-hub.exe check で確かめられなかった ({other:?})"),
            tail(lines),
        ),
    }
}

/// 行に添える文を足す
fn with_notes(mut o: Outcome, notes: Vec<String>) -> Outcome {
    for n in notes {
        o = o.note(n);
    }
    o
}

impl Step for HcHub {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "hc-hub",
            order: 60,
            title: "herdr-app と hc のハブ ~/h を公開の pjp-hub.exe init で作る (作り済みなら雛形との差だけ直す)",
            // pjp-hub.exe を置く pjp-tools (54) と、足し分の skill の clone を決めて控える claude-skills (50) の後
            gate: Gate::Tool("herdrHub"),
            ported: true,
            windows_only: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let exe = hub_exe(ctx);
        let clone = SkillsClone::of(ctx);
        let hub_clone = clone.as_ref().and_then(SkillsClone::for_hub);
        // 重ねの無い clone のまま init すると、ハブの skillOverrides が消える。pjp-hub.exe を打たず、check・dry-run・apply とも同じ行
        if let Some(o) = overrides_at_risk(ctx, clone.as_ref()) {
            ctx.say(format!("!! {NO_OVERLAY}"));
            let o = if exe.is_file() {
                o
            } else {
                o.note(format!(
                    "pjp-hub.exe が無い ({}。手順 pjp-tools が置く: dotfiles apply --steps pjp-tools)",
                    exe.display()
                ))
            };
            return vec![o];
        }
        if !exe.is_file() {
            return vec![match mode {
                Mode::Apply { .. } => Outcome::new(
                    Kind::Failed,
                    format!(
                        "pjp-hub.exe が無い ({}) → 手順 pjp-tools が置いていない (dotfiles apply --steps pjp-tools)。上の pjp-tools の行を見る",
                        exe.display()
                    ),
                ),
                Mode::Check => Outcome::new(
                    Kind::Missing,
                    format!(
                        "pjp-hub.exe が無いので確かめられない ({}。手順 pjp-tools が置く) → apply で pjp-tools が置いた後に pjp-hub.exe init を流す",
                        exe.display()
                    ),
                ),
                Mode::DryRun { .. } => {
                    // 同じ apply の pjp-tools の手順 (order 54) が pjp-hub.exe を置いてから、この手順が流れる
                    ctx.say("[dry-run] (pjp-tools の手順が pjp-hub.exe を置いた後に) pjp-hub.exe check で差を見て、差があれば pjp-hub.exe init を流す");
                    Outcome::new(
                        Kind::Missing,
                        "[dry-run] pjp-hub.exe が無い → 手順 pjp-tools が置いた後に pjp-hub.exe check で差を見て、差があれば pjp-hub.exe init を流す",
                    )
                }
            }];
        }
        ctx.say(format!(
            "ハブ: {} (pjp-hub.exe init の既定)",
            hub_dir(ctx).display()
        ));
        // claudePrivateSkills のホスト: どの重ねを読むか (pjp-hub.exe と同じ順で、最初にあるもの)
        let overlay = if clone.is_some() {
            let places = overlay_places(ctx, hub_clone);
            let found = places.iter().find(|p| p.exists()).cloned();
            match &found {
                Some(p) => ctx.say(format!("雛形の重ね: {}", p.display())),
                None => ctx.say(format!(
                    "雛形の重ね: 無い ({})",
                    places
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join("・")
                )),
            }
            found
        } else {
            None
        };
        ctx.say(shown(&exe, "check", hub_clone));
        let r = run_streaming(ctx, &pjp_hub(&exe, "check", hub_clone));
        let (kind, text) = match classify(&r.exit, &r.output) {
            State::Same => return vec![Outcome::new(Kind::Ok, "ハブは雛形どおり")],
            State::Failed(why, notes) => {
                return vec![with_notes(Outcome::new(Kind::Failed, why), notes)];
            }
            State::Stops(notes) => {
                return vec![with_notes(
                    Outcome::new(
                        Kind::Manual,
                        "pjp hub init は止まる (※ のわけを直す。runner は init を打たない)",
                    ),
                    notes,
                )];
            }
            State::Missing => (Kind::Missing, "ハブが無い"),
            State::Differs => (Kind::Fix, "ハブに雛形との差がある"),
        };
        match mode {
            Mode::Check => vec![Outcome::new(
                kind,
                format!("{text} → apply で pjp-hub.exe init"),
            )],
            Mode::DryRun { .. } => {
                ctx.say("[dry-run] pjp-hub.exe init を流す");
                vec![Outcome::new(
                    kind,
                    format!("[dry-run] {text} → pjp-hub.exe init"),
                )]
            }
            Mode::Apply { .. } => {
                ctx.say(shown(&exe, "init", hub_clone));
                let r = run_streaming(ctx, &pjp_hub(&exe, "init", hub_clone));
                vec![match r.exit {
                    // 重ねを読まずに書いていないか (古い pjp-hub.exe が残っていると、ハブの skillOverrides が消える)
                    Exit::Code(0) => overlay
                        .as_deref()
                        .and_then(|p| dropped_overlay(ctx, p))
                        .unwrap_or_else(|| {
                            Outcome::new(Kind::Ok, format!("{text}ので pjp-hub.exe init で揃えた"))
                        }),
                    Exit::Code(1) => Outcome::new(
                        Kind::Manual,
                        "pjp-hub.exe init が止まった・落ちた (上の出力のわけを直す。止まる場所なら何も書いていない。commit で落ちたなら書いた後)",
                    ),
                    Exit::Code(2) => with_notes(
                        Outcome::new(
                            Kind::Failed,
                            "pjp-hub.exe init が動けない (設定の誤り。雛形の重ねのファイルが壊れている・git が無いなど。※ の文を直す)",
                        ),
                        reason(&r.output),
                    ),
                    other => Outcome::new(
                        Kind::Failed,
                        format!("pjp-hub.exe init が落ちた ({other:?}。上の出力)"),
                    ),
                }]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 打つのは手順 pjp-tools が置いた公開の `%LOCALAPPDATA%\dotfiles\bin\pjp-hub.exe` (絶対パス) の `check`・`init`。claudePrivateSkills が
    //!   off のホストでは env に PJP_SKILLS_DIR を渡さない (clone があっても)。privateRepos・claudePrivateSkills が off で claude-skills の clone が
    //!   無いハブのホストでも打つ
    //! - pjp-hub.exe が無い → check と dry-run は missing (手順 pjp-tools が置いた後に)、apply は failed (「手順 pjp-tools が置いていない」)
    //! - pjp-hub.exe check が 0 → ok。ハブが無い・git repo でない → missing、ほかの差 → fix (apply で pjp-hub.exe init)。init が止まる差・差の
    //!   行の無い 1 で道具の行がある → manual で init を打たない。終了コード 2 (雛形の重ねのファイルが壊れているなど) → failed で道具の文を添え、
    //!   init を打たない。道具の行も差の行も無い 1 → failed。init が 1 → manual、2 → failed で道具の文を添える
    //! - claudePrivateSkills のホストでは、雛形の重ねをホームの skill の下 (前の junction の形)、無ければ手順 claude-skills と同じ決まりで求めた
    //!   clone (sibling の agent-skills-private・旧 claude-skills・state の控え 新旧・env) の側から探し、Rust の道具を持つ clone を PJP_SKILLS_DIR で
    //!   pjp-hub.exe の check・init に渡す (assets を写さない今の手順 claude-skills の後でも、clone の重ねで init する)。読む重ねと渡す clone を出す
    //! - claudePrivateSkills のホストで雛形の重ねのファイルがどこにも無く、作り済みのハブの settings.json に空でない skillOverrides がある →
    //!   pjp-hub.exe check も init も打たずに manual (clone を進めてから。check・dry-run・apply とも同じ行。探した所を並べ、pjp-hub.exe が無ければ、
    //!   それも添える)。Rust の道具を持たない clone の重ねは数えず (pjp-hub.exe が読まない)、わけを添える。重ねが置かれたら init する。ハブが
    //!   無い・skillOverrides が無い・空・JSON として読めない・claudePrivateSkills が off なら今までどおり
    //! - init の後に、重ねの skillOverrides がハブの settings.json に無ければ (clone の重ねを読めない古い pjp-hub.exe) → failed で、重ねの
    //!   パスと `dotfiles apply --steps pjp-tools,hc-hub` を添える
    //! - 手順の並び: claude-skills (足し分の skill の clone を決めて控える)・pjp-tools (pjp-hub.exe を置く) の後に流れる

    use super::*;
    use crate::host::{Groups, HostValues, parse};
    use crate::manifest::Roots;
    use crate::process::{CommandSpec, Exit, RunResult};
    use crate::report::Kind;
    use crate::steps::claude_skills::{STATE_FILE_NEW_REL, STATE_FILE_REL};
    use crate::testutil::{FakeSys, TempDir};
    use std::path::{Path, PathBuf};

    const APPLY: Mode = Mode::Apply { force: false };

    struct World {
        t: TempDir,
    }

    impl World {
        /// pjp-tools が pjp-hub.exe を置いた後 (claude-skills の clone は無い)
        fn new() -> Self {
            let t = TempDir::new("hc-hub");
            std::fs::create_dir_all(t.path().join("g").join("dotfiles")).unwrap();
            let w = World { t };
            std::fs::create_dir_all(w.hub_exe().parent().unwrap()).unwrap();
            std::fs::write(w.hub_exe(), "pjp-hub").unwrap();
            w
        }

        fn hub_exe(&self) -> PathBuf {
            self.t
                .path()
                .join("home")
                .join("AppData")
                .join("Local")
                .join("dotfiles")
                .join("bin")
                .join(format!("pjp-hub{}", std::env::consts::EXE_SUFFIX))
        }

        /// 作り済みのハブ (`%USERPROFILE%\h`) の `.claude\settings.json` を書く
        fn hub_settings(&self, text: &str) {
            self.t.write("home/h/.claude/settings.json", text);
        }

        /// 足し分の skill の雛形の重ね (`%USERPROFILE%\.claude\skills\pjp-hc-hub-private\assets\hub\settings.overlay.json`) を書く
        fn overlay(&self, text: &str) {
            self.t.write(
                "home/.claude/skills/pjp-hc-hub-private/assets/hub/settings.overlay.json",
                text,
            );
        }

        /// 手順 claude-skills が実体で写した足し分の skill (`SKILL.md` と `references/` だけ。`assets/` は写さない)
        fn rendered_skill(&self) {
            self.t.write(
                "home/.claude/skills/pjp-hc-hub-private/SKILL.md",
                "---\nname: pjp-hc-hub-private\ndescription: x\n---\n",
            );
            self.t.write(
                "home/.claude/skills/pjp-hc-hub-private/references/a.md",
                "a\n",
            );
        }

        /// private skills の clone (`rel` は一時ディレクトリからの相対)。`rust` なら Rust の道具の印 (`Cargo.toml`・`rust-toolchain.toml`)、
        /// `overlay` なら足し分の skill の雛形の重ね (`skills/pjp-hc-hub-private/assets/hub/settings.overlay.json`) を置く
        fn clone_at(&self, rel: &str, rust: bool, overlay: Option<&str>) -> PathBuf {
            self.t.write(&format!("{rel}/README.md"), "clone\n");
            if rust {
                self.t.write(&format!("{rel}/Cargo.toml"), "[workspace]\n");
                self.t
                    .write(&format!("{rel}/rust-toolchain.toml"), "[toolchain]\n");
            }
            if let Some(text) = overlay {
                self.t.write(
                    &format!("{rel}/skills/pjp-hc-hub-private/assets/hub/settings.overlay.json"),
                    text,
                );
            }
            join_segments(self.t.path(), rel)
        }

        /// `pjp-hub.exe check` と `pjp-hub.exe init` の答え (`check`・`init` の終了コードと行)
        fn sys(&self, check: (i32, Vec<&str>), init: (i32, Vec<&str>)) -> FakeSys {
            let lines = |v: Vec<&str>| -> Vec<String> { v.iter().map(|s| s.to_string()).collect() };
            let (check_code, check_lines) = (check.0, lines(check.1));
            let (init_code, init_lines) = (init.0, lines(init.1));
            let exe = self.hub_exe();
            FakeSys::new(move |c: &CommandSpec| {
                assert_eq!(c.program, exe, "公開の pjp-hub.exe を絶対パスで打つ");
                match c.args_lossy().as_slice() {
                    [sub] if sub == "check" => RunResult {
                        exit: Exit::Code(check_code),
                        output: check_lines.clone(),
                    },
                    [sub] if sub == "init" => RunResult {
                        exit: Exit::Code(init_code),
                        output: init_lines.clone(),
                    },
                    other => panic!("思わぬコマンド: {other:?}"),
                }
            })
        }

        fn run_on(&self, sys: &FakeSys, mode: Mode, host: HostValues) -> Outcome {
            self.run_out(sys, mode, host).0
        }

        /// 行と、手順が出した文
        fn run_out(&self, sys: &FakeSys, mode: Mode, host: HostValues) -> (Outcome, String) {
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: self.t.path().join("g").join("dotfiles"),
                    roots: Roots::from_home(&self.t.path().join("home")),
                    state_dir: self.t.path().join("state"),
                    host,
                    sys,
                    out: &mut out,
                };
                HcHub.run(&mut ctx, mode).remove(0)
            };
            (o, String::from_utf8(out).unwrap())
        }

        fn run(&self, sys: &FakeSys, mode: Mode) -> Outcome {
            self.run_on(
                sys,
                mode,
                HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            )
        }
    }

    fn inits(sys: &FakeSys) -> usize {
        sys.call_args().iter().filter(|a| *a == "init").count()
    }

    /// 打った pjp-hub.exe ごとの PJP_SKILLS_DIR
    fn skills_dirs(sys: &FakeSys) -> Vec<Option<String>> {
        sys.calls
            .borrow()
            .iter()
            .map(|c| c.env_value("PJP_SKILLS_DIR"))
            .collect()
    }

    /// 足し分の重ね (形は pjp-hc-hub の templates.rs の read_overlay が読むもの)
    const OVERLAY: &str = "{\"skillOverrides\": {\"pjp-x\": \"on\"}}\n";

    /// herdrHub だけのホスト (privateRepos・claudePrivateSkills が off。claude-skills を使わないので、雛形の重ねは無いのが正しい)
    fn hub_only_host() -> HostValues {
        parse(
            "[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap()
    }

    /// claudePrivateSkills も on のハブのホスト (足し分の skill が雛形の重ねを持つはず)
    fn private_skills_host() -> HostValues {
        parse(
            "[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\nprivateRepos = true\nclaudePrivateSkills = true\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap()
    }

    /// 前に重ねて作ったハブの settings.json (skillOverrides がある)
    const WITH_OVERRIDES: &str =
        "{\n  \"hooks\": {},\n  \"skillOverrides\": {\n    \"pjp-x\": \"on\"\n  }\n}\n";

    /// 止める行の文 (指揮する側の決めた字。clone の新しい名前 agent-skills-private を足した)
    const NO_OVERLAY: &str = "agent-skills-private (旧 claude-skills) が足し分 (pjp-hc-hub-private) の雛形の重ねを持つ版になっていない。dotfiles --self-update で clone を進めてから apply する (このままだとハブの skillOverrides が消える)";

    #[test]
    fn ok_when_the_hub_matches() {
        let w = World::new();
        let sys = w.sys((0, vec!["C:\\Users\\user\\h: 差は無い"]), (0, vec![]));
        let o = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert_eq!(inits(&sys), 0);
        let calls = sys.calls.borrow();
        assert_eq!(calls[0].program, w.hub_exe());
        assert_eq!(calls[0].args_lossy(), ["check"]);
        assert!(
            calls[0].envs.iter().all(|(k, _)| k != "PJP_SKILLS_DIR"),
            "PJP_SKILLS_DIR を渡さない: {:?}",
            calls[0].envs
        );
    }

    /// privateRepos・claudePrivateSkills が off で claude-skills の clone も無いハブのホストでも、公開の pjp-hub.exe でハブを作る
    #[test]
    fn works_without_the_private_repos() {
        let w = World::new();
        let host = hub_only_host;
        assert!(!host().tool("privateRepos") && !host().tool("claudePrivateSkills"));
        assert_eq!(HcHub.info().gate.off_reason(&host()), None);
        assert!(!w.t.path().join("g").join("claude-skills").exists());
        let sys = w.sys((1, vec!["差: C:\\Users\\user\\h が無い"]), (0, vec![]));
        let o = w.run_on(&sys, APPLY, host());
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert_eq!(sys.call_args(), ["check", "init"]);
        for c in sys.calls.borrow().iter() {
            assert!(c.envs.iter().all(|(k, _)| k != "PJP_SKILLS_DIR"), "{c:?}");
        }
    }

    #[test]
    fn creates_a_missing_hub() {
        let w = World::new();
        for diff in [
            "差: C:\\Users\\user\\h は git repo でない",
            "差: C:\\Users\\user\\h が無い",
        ] {
            let sys = w.sys((1, vec![diff]), (0, vec![]));
            let o = w.run(&sys, Mode::Check);
            assert_eq!(o.kind, Kind::Missing, "{diff}: {o:?}");
            assert!(o.text.contains("pjp-hub.exe init"), "{o:?}");
            let o = w.run(&sys, Mode::DryRun { force: false });
            assert_eq!(o.kind, Kind::Missing, "{diff}: {o:?}");
            assert_eq!(inits(&sys), 0);
            let o = w.run(&sys, APPLY);
            assert_eq!(o.kind, Kind::Ok, "{diff}: {o:?}");
            assert_eq!(inits(&sys), 1);
        }
    }

    #[test]
    fn template_differences_are_fix() {
        let w = World::new();
        let sys = w.sys(
            (
                1,
                vec!["差: CLAUDE.md が雛形と違う", "差: .gitignore が無い"],
            ),
            (0, vec![]),
        );
        assert_eq!(w.run(&sys, Mode::Check).kind, Kind::Fix);
        assert_eq!(w.run(&sys, APPLY).kind, Kind::Ok);
        assert_eq!(inits(&sys), 1);
    }

    #[test]
    fn stops_where_init_would_stop() {
        let w = World::new();
        for lines in [
            vec![
                "差: まだハブでない。雛形の外のものがある: notes.txt。このままでは pjp hub init は止まる",
            ],
            vec![
                "pjp hub check: C:\\Users\\user\\h は repo C:\\Users\\user の中。ハブは repo の外に作る",
            ],
        ] {
            let sys = w.sys((1, lines.clone()), (0, vec![]));
            let o = w.run(&sys, APPLY);
            assert_eq!(o.kind, Kind::Manual, "{lines:?}: {o:?}");
            assert_eq!(inits(&sys), 0);
        }
        let sys = w.sys((1, vec!["差: CLAUDE.md が無い"]), (1, vec![]));
        let o = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Manual, "{o:?}");
        assert!(
            o.text.contains("pjp-hub.exe init が止まった・落ちた"),
            "{o:?}"
        );
    }

    /// 終了コード 2 (雛形の重ねのファイルが壊れている・git が無いなど) は、道具の文を添えて止まる (init を打たない)
    #[test]
    fn exit_2_shows_the_reason() {
        let w = World::new();
        let why = "pjp hub check: C:\\Users\\user\\.claude\\skills\\pjp-hc-hub-private\\assets\\hub\\settings.overlay.json が JSON として読めません (expected value at line 1 column 1)";
        let sys = w.sys((2, vec![why]), (0, vec![]));
        for mode in [Mode::Check, Mode::DryRun { force: false }, APPLY] {
            let o = w.run(&sys, mode);
            assert_eq!(o.kind, Kind::Failed, "{mode:?} {o:?}");
            assert!(o.notes.iter().any(|n| n == why), "{mode:?} {o:?}");
        }
        assert_eq!(inits(&sys), 0);
        let init_why = "pjp hub init: git が見つかりません (PATH)";
        let sys = w.sys((1, vec!["差: CLAUDE.md が無い"]), (2, vec![init_why]));
        let o = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Failed, "{o:?}");
        assert!(o.notes.iter().any(|n| n == init_why), "{o:?}");
    }

    /// 道具の行も差の行も無い 1 (pjp-hub.exe が自分の文を出さずに落ちた) は failed (init を打たない)
    #[test]
    fn a_silent_failure_is_failed() {
        let w = World::new();
        let sys = w.sys(
            (1, vec!["thread 'main' panicked at src/x.rs:1:1"]),
            (0, vec![]),
        );
        for mode in [Mode::Check, APPLY] {
            let o = w.run(&sys, mode);
            assert_eq!(o.kind, Kind::Failed, "{mode:?} {o:?}");
            assert!(o.notes.iter().any(|n| n.contains("panicked")), "{o:?}");
        }
        assert_eq!(inits(&sys), 0);
    }

    /// pjp-hub.exe が無い: 手順 pjp-tools が置いていない (check・dry-run は missing、apply は failed)。何も打たない
    #[test]
    fn needs_pjp_hub_from_pjp_tools() {
        let w = World::new();
        std::fs::remove_file(w.hub_exe()).unwrap();
        let sys = w.sys((0, vec![]), (0, vec![]));
        let o = w.run(&sys, Mode::Check);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(o.text.contains("pjp-tools"), "{o:?}");
        // dry-run は、同じ apply の pjp-tools の手順が置いた後にすることを [dry-run] の形で出す
        let o = w.run(&sys, Mode::DryRun { force: false });
        assert_eq!(o.kind, Kind::Missing);
        assert!(o.text.starts_with("[dry-run] "), "{o:?}");
        assert!(
            o.text
                .contains("pjp-hub.exe check で差を見て、差があれば pjp-hub.exe init を流す"),
            "{o:?}"
        );
        let o = w.run(&sys, APPLY);
        assert_eq!(o.kind, Kind::Failed, "{o:?}");
        assert!(
            o.text
                .contains("手順 pjp-tools が置いていない (dotfiles apply --steps pjp-tools)"),
            "{o:?}"
        );
        assert!(sys.calls.borrow().is_empty());
    }

    /// claudePrivateSkills のホストで雛形の重ねのファイルが無く (clone も無い)、作り済みのハブの settings.json に skillOverrides があれば、
    /// pjp-hub.exe init を打たずに manual で clone を進めるよう知らせる (init すると重ねの無い雛形で書き直し、skillOverrides が消えて commit
    /// される)。check・dry-run も同じ行。pjp-hub.exe がまだ無い (手順 pjp-tools の前) ときも同じ行で、無いことを添える。ホームの skill の下に重ねが
    /// あれば (前の junction の形)、init する
    #[test]
    fn keeps_the_hubs_skill_overrides_without_the_overlay() {
        for settings in [
            WITH_OVERRIDES.to_string(),
            format!("\u{feff}{WITH_OVERRIDES}"),
        ] {
            let w = World::new();
            w.hub_settings(&settings);
            let sys = w.sys(
                (1, vec!["差: .claude/settings.json が雛形と違う"]),
                (0, vec![]),
            );
            for mode in [Mode::Check, Mode::DryRun { force: false }, APPLY] {
                let o = w.run_on(&sys, mode, private_skills_host());
                assert_eq!(o.kind, Kind::Manual, "{mode:?} {o:?}");
                assert_eq!(o.text, NO_OVERLAY, "{mode:?}");
                assert!(
                    o.notes
                        .iter()
                        .any(|n| n.contains("pjp-hc-hub-private")
                            && n.contains("settings.overlay.json")),
                    "{mode:?} {o:?}"
                );
                assert!(
                    o.notes.iter().any(|n| n.contains("skillOverrides")
                        && n.contains(&*w.t.path().join("home").join("h").to_string_lossy())),
                    "{mode:?} {o:?}"
                );
                assert!(
                    o.notes
                        .iter()
                        .any(|n| n.contains("手順 claude-skills の clone が無い")),
                    "{mode:?} {o:?}"
                );
            }
            assert_eq!(inits(&sys), 0, "{:?}", sys.call_args());

            // pjp-hub.exe がまだ無い: 同じ行で、無いことも添える
            let exe = std::fs::read(w.hub_exe()).unwrap();
            std::fs::remove_file(w.hub_exe()).unwrap();
            for mode in [Mode::Check, Mode::DryRun { force: false }, APPLY] {
                let o = w.run_on(&sys, mode, private_skills_host());
                assert_eq!(o.kind, Kind::Manual, "{mode:?} {o:?}");
                assert_eq!(o.text, NO_OVERLAY, "{mode:?}");
                assert!(
                    o.notes
                        .iter()
                        .any(|n| n.contains("pjp-hub.exe が無い") && n.contains("pjp-tools")),
                    "{mode:?} {o:?}"
                );
            }
            assert!(sys.calls.borrow().is_empty(), "{:?}", sys.call_args());
            std::fs::write(w.hub_exe(), exe).unwrap();

            // ホームの skill の下に重ねのファイルがあれば (前の手順 claude-skills が skill を clone へ junction で張っていた形)、差を見て init する
            // (clone が無いので PJP_SKILLS_DIR は渡さない)
            w.overlay(OVERLAY);
            let o = w.run_on(&sys, APPLY, private_skills_host());
            assert_eq!(o.kind, Kind::Ok, "{o:?}");
            assert_eq!(sys.call_args(), ["check", "init"]);
            assert_eq!(skills_dirs(&sys), [None, None]);
        }
    }

    /// 手順 claude-skills は足し分の skill を実体で写し (SKILL.md と references だけ)、assets を写さない。雛形の重ねは手順 claude-skills と同じ
    /// 決まりで求めた clone (新しい名前 agent-skills-private・旧 claude-skills・state の控え・env) の側から読み、pjp-hub.exe にも PJP_SKILLS_DIR で
    /// その clone を渡す (pjp-hub.exe が同じ重ねを読む)。check・dry-run・apply とも同じ
    #[test]
    fn reads_the_overlay_from_the_clone() {
        for (rel, how) in [
            ("g/agent-skills-private", "sibling"),
            ("g/claude-skills", "sibling"),
            ("elsewhere/agent-skills-private", STATE_FILE_NEW_REL),
            ("elsewhere/claude-skills", STATE_FILE_REL),
            ("custom/my-skills", "AGENT_SKILLS_PRIVATE_DIR"),
        ] {
            let w = World::new();
            w.hub_settings(WITH_OVERRIDES);
            w.rendered_skill();
            let clone = w.clone_at(rel, true, Some(OVERLAY));
            let mut sys = w.sys(
                (1, vec!["差: .claude/settings.json が雛形と違う"]),
                (0, vec![]),
            );
            match how {
                "sibling" => {}
                "AGENT_SKILLS_PRIVATE_DIR" => {
                    sys = sys.with_env(how, &clone.display().to_string());
                }
                state => {
                    w.t.write(&format!("home/{state}"), &format!("{}\n", clone.display()));
                }
            }
            let want = Some(clone.display().to_string());
            let o = w.run_on(&sys, Mode::Check, private_skills_host());
            assert_eq!(o.kind, Kind::Fix, "{rel}: {o:?}");
            let o = w.run_on(&sys, Mode::DryRun { force: false }, private_skills_host());
            assert_eq!(o.kind, Kind::Fix, "{rel}: {o:?}");
            assert_eq!(inits(&sys), 0, "{rel}");
            let (o, out) = w.run_out(&sys, APPLY, private_skills_host());
            assert_eq!(o.kind, Kind::Ok, "{rel}: {o:?}");
            assert_eq!(
                sys.call_args(),
                ["check", "check", "check", "init"],
                "{rel}"
            );
            assert_eq!(skills_dirs(&sys), vec![want; 4], "{rel}");
            // どの重ねを読むかと、clone を渡して打つことを出す
            let overlay = join_segments(&clone, CLONE_OVERLAY_REL);
            assert!(
                out.contains(&format!("雛形の重ね: {}", overlay.display())),
                "{rel}: {out}"
            );
            for sub in ["check", "init"] {
                assert!(
                    out.contains(&format!(
                        "+ {} {sub} (PJP_SKILLS_DIR={})",
                        w.hub_exe().display(),
                        clone.display()
                    )),
                    "{rel}: {out}"
                );
            }
        }
    }

    /// clone も足し分の重ねを持たない (clone を進めていない) なら、今までどおり init を打たずに止まる。探した所 (ホームの skill の下と clone の
    /// 側) を添える
    #[test]
    fn stops_when_neither_place_has_the_overlay() {
        let w = World::new();
        w.hub_settings(WITH_OVERRIDES);
        w.rendered_skill();
        let clone = w.clone_at("g/agent-skills-private", true, None);
        let at = |base: &Path| -> String {
            join_segments(base, "pjp-hc-hub-private/assets/hub/settings.overlay.json")
                .display()
                .to_string()
        };
        let home_overlay = at(&w.t.path().join("home").join(".claude").join("skills"));
        let clone_overlay = at(&clone.join("skills"));
        let sys = w.sys(
            (1, vec!["差: .claude/settings.json が雛形と違う"]),
            (0, vec![]),
        );
        for mode in [Mode::Check, Mode::DryRun { force: false }, APPLY] {
            let o = w.run_on(&sys, mode, private_skills_host());
            assert_eq!(o.kind, Kind::Manual, "{mode:?} {o:?}");
            assert_eq!(o.text, NO_OVERLAY, "{mode:?}");
            assert!(
                o.notes
                    .iter()
                    .any(|n| n.contains(&clone_overlay) && n.contains(&home_overlay)),
                "{mode:?} {o:?}"
            );
        }
        assert!(sys.calls.borrow().is_empty(), "{:?}", sys.call_args());
    }

    /// pjp-hub.exe は Rust の道具を持つ clone (`Cargo.toml` と `rust-toolchain.toml` がある) だけを clone とみて重ねを読む。持たない clone の重ねは
    /// 数えず (init すると重ねの無い雛形で書き直してしまう)、PJP_SKILLS_DIR も渡さない
    #[test]
    fn a_clone_without_the_rust_tools_is_not_read() {
        let w = World::new();
        w.hub_settings(WITH_OVERRIDES);
        let clone = w.clone_at("g/agent-skills-private", false, Some(OVERLAY));
        let sys = w.sys(
            (1, vec!["差: .claude/settings.json が雛形と違う"]),
            (0, vec![]),
        );
        let o = w.run_on(&sys, APPLY, private_skills_host());
        assert_eq!(o.kind, Kind::Manual, "{o:?}");
        assert_eq!(o.text, NO_OVERLAY);
        assert!(
            o.notes.iter().any(|n| n.contains(&*clone.to_string_lossy())
                && n.contains("Cargo.toml")
                && n.contains("rust-toolchain.toml")),
            "{o:?}"
        );
        assert!(sys.calls.borrow().is_empty(), "{:?}", sys.call_args());

        // skillOverrides の無いハブは、今までどおり差を見て init する (重ねを読まない clone は渡さない)
        w.hub_settings("{\n  \"hooks\": {}\n}\n");
        let o = w.run_on(&sys, APPLY, private_skills_host());
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert_eq!(skills_dirs(&sys), [None, None]);
    }

    /// 置かれた pjp-hub.exe が clone の重ねを読めない古い版 (同じ apply の手順 pjp-tools が落ちた・--steps で外した) だと、init は重ねの無い
    /// 雛形で書き、ハブの skillOverrides が消える。init の後に重ねの skillOverrides がハブの settings.json に無ければ failed にし、直し方を添える
    #[test]
    fn an_init_that_drops_the_overlay_is_failed() {
        let w = World::new();
        w.hub_settings(WITH_OVERRIDES);
        let clone = w.clone_at("g/agent-skills-private", true, Some(OVERLAY));
        let exe = w.hub_exe();
        let settings =
            w.t.path()
                .join("home")
                .join("h")
                .join(".claude")
                .join("settings.json");
        // 古い pjp-hub.exe の形: PJP_SKILLS_DIR を見ず、重ねの無い雛形で settings.json を書く
        let sys = FakeSys::new(move |c: &CommandSpec| {
            assert_eq!(c.program, exe);
            match c.args_lossy().as_slice() {
                [sub] if sub == "check" => RunResult {
                    exit: Exit::Code(1),
                    output: vec!["差: .claude/settings.json が雛形と違う".to_string()],
                },
                [sub] if sub == "init" => {
                    std::fs::write(&settings, "{\n  \"hooks\": {}\n}\n").unwrap();
                    RunResult {
                        exit: Exit::Code(0),
                        output: Vec::new(),
                    }
                }
                other => panic!("思わぬコマンド: {other:?}"),
            }
        });
        let o = w.run_on(&sys, APPLY, private_skills_host());
        assert_eq!(o.kind, Kind::Failed, "{o:?}");
        assert!(o.text.contains("skillOverrides"), "{o:?}");
        let overlay = join_segments(&clone, CLONE_OVERLAY_REL)
            .display()
            .to_string();
        assert!(o.notes.iter().any(|n| n.contains(&overlay)), "{o:?}");
        assert!(
            o.notes
                .iter()
                .any(|n| n.contains("dotfiles apply --steps pjp-tools,hc-hub")),
            "{o:?}"
        );
        assert_eq!(sys.call_args(), ["check", "init"]);
    }

    /// claudePrivateSkills が off のホストは、clone があっても PJP_SKILLS_DIR を渡さない (足し分を使わないホスト。dotfiles-private の ADR 124)
    #[test]
    fn hub_only_hosts_do_not_pass_the_clone() {
        let w = World::new();
        w.hub_settings(WITH_OVERRIDES);
        w.clone_at("g/agent-skills-private", true, Some(OVERLAY));
        let sys = w.sys(
            (1, vec!["差: .claude/settings.json が雛形と違う"]),
            (0, vec![]),
        );
        let o = w.run_on(&sys, APPLY, hub_only_host());
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert_eq!(skills_dirs(&sys), [None, None]);
    }

    /// 重ねが無くても、消える skillOverrides が無い (ハブが無い・settings.json に skillOverrides が無い・空・JSON として読めない) なら、今までどおり
    /// 差を見て init する。claudePrivateSkills が off のホスト (重ねは無いのが正しい) も、skillOverrides の有無によらず今までどおり
    #[test]
    fn inits_when_no_skill_overrides_are_at_risk() {
        for settings in [
            None,
            Some("{\n  \"hooks\": {}\n}\n"),
            Some("{\n  \"hooks\": {},\n  \"skillOverrides\": {}\n}\n"),
            Some("not json"),
        ] {
            let w = World::new();
            if let Some(s) = settings {
                w.hub_settings(s);
            }
            let sys = w.sys((1, vec!["差: CLAUDE.md が雛形と違う"]), (0, vec![]));
            let o = w.run_on(&sys, APPLY, private_skills_host());
            assert_eq!(o.kind, Kind::Ok, "{settings:?} {o:?}");
            assert_eq!(sys.call_args(), ["check", "init"], "{settings:?}");
        }
        let w = World::new();
        w.hub_settings(WITH_OVERRIDES);
        for host in [
            hub_only_host(),
            HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
        ] {
            assert!(!host.tool("claudePrivateSkills"));
            let sys = w.sys(
                (1, vec!["差: .claude/settings.json が雛形と違う"]),
                (0, vec![]),
            );
            assert_eq!(w.run_on(&sys, Mode::Check, host.clone()).kind, Kind::Fix);
            let o = w.run_on(&sys, APPLY, host);
            assert_eq!(o.kind, Kind::Ok, "{o:?}");
            assert_eq!(inits(&sys), 1);
        }
    }

    /// pjp-hub.exe は手順 pjp-tools (54) が置き、雛形の重ねのファイルのある clone は claude-skills の手順 (50) が決めて控えるので、その後に流れる
    #[test]
    fn runs_after_pjp_tools_and_claude_skills() {
        let ids: Vec<&str> = crate::steps::all().iter().map(|s| s.info().id).collect();
        let at = |id: &str| ids.iter().position(|x| *x == id).unwrap();
        assert!(at("claude-skills") < at("hc-hub"), "{ids:?}");
        assert!(at("pjp-tools") < at("hc-hub"), "{ids:?}");
    }

    #[test]
    fn step_info() {
        let i = HcHub.info();
        assert_eq!(
            (i.id, i.order, i.gate),
            ("hc-hub", 60, Gate::Tool("herdrHub"))
        );
        assert!(i.ported && i.windows_only);
    }
}
