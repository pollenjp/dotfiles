//! codex-hooks (order 50): Windows の Codex CLI の `%USERPROFILE%\.codex\hooks.json` に、
//! runner が写した `dotfiles-codex.exe` (`codex-hook <名前>…`) の guard (`REGISTRATIONS`) を `hooks.PreToolUse` 内へ、念押しの hook (nudge) を
//! `hooks.PreToolUse`・`hooks.PostToolUse` 内へ部分管理する。Linux の `nix/scripts/bootstrap-codex-hooks.sh` に当たる。
//!
//! tool を 1 回使うたびに exe が 1 回だけ起きるよう、同じ tool に合う hook を 1 件の登録にまとめる (`super::hook_groups`。dotfiles-private の
//! ADR 176)。まとめた登録を前の版の exe に渡すと、名前を 1 つしか受けず、どの守りも流れない。そこで口の exe がこの runner と同じ中身のときだけ
//! まとめ、違えば (codex-files がまだ写していない・写せなかった) 1 本ずつ登録して知らせる。
//!
//! 念押しは Windows の Claude Code に写したもののうち Codex に場面のあるもの。Claude Code と同じ event に置く: PreToolUse に lang-nudge
//! (`PRE_NUDGE_REGISTRATIONS`)、PostToolUse に pr-assignee-nudge・video-offer-nudge (シェルと apply_patch)・run-through-nudge
//! (`POST_REGISTRATIONS`)。Codex の PreToolUse・PostToolUse は additionalContext で文脈に文を足せる (`crate::hooks::codex`)。run-through-nudge は、
//! シェルのコマンドが superpowers の skill (手順 codex-superpowers が配る) の SKILL.md を読んだとき。
//!
//! ユーザー定義の PreToolUse エントリや他イベントは `ojson` で保持し、dotfiles 管理エントリだけを差し替える。
//! 変更があるときだけ前の中身を `%LOCALAPPDATA%\dotfiles\state\codex-hooks\backup\` へ退避してから原子的に書き換える。
//!
//! op-reason の SSH の理由の hook (`op-reason.exe --hook codex`。0.10.0 から。`super::op_reason_hook`) も、SSH の中継を使うホストでだけ
//! matcher `Bash` に置く (`& '<op-reason.exe>' '--hook' 'codex'` に `EXIT_SUFFIX`、timeout 10)。ssh が見えるコマンドに理由が無ければ止め、
//! hc exec に `--env` で理由を渡す (Codex の呼び出しには説明の欄が無いので、説明を理由にはしない)。Linux の bootstrap-codex-hooks.sh に当たる。
//! 前に置いたもの (別の場所の exe も) は dotfiles の管理として差し替え、中継を使わないホストでは外す。Codex は hook ごとに中身の hash で
//! 信頼を覚えるので、足したとき (と中身を変えたとき) は Codex の `/hooks` で信頼し直す。
//!
//! ask-reason の hook (`ask-reason.exe hook codex`。`super::ask_reason_hook`) も、ask-reason を入れたホスト (`[tools] windowsAskReason`) で
//! ask-reason.exe が起きるときだけ、matcher `Bash` の PreToolUse (timeout 90) と PostToolUse (timeout 30) に置く (`& '<ask-reason.exe>' 'hook'
//! 'codex'` に `EXIT_SUFFIX`)。どちらも dotfiles の登録の末尾 (op-reason の hook と念押しの後ろ)。Codex の呼び出しには説明の欄が無いので、
//! 理由はコマンドの ASK_REASON だけ。Codex は落ちた hook のコマンドを止めない。Linux の bootstrap-codex-hooks.sh に当たる。前に置いたもの
//! (別の場所の exe も) は dotfiles の管理として差し替え、置かないホストでは外す。

use super::agy_hooks::pjp_hub_exe;
use super::ask_reason_hook;
use super::claude_hook::{ENTRY_TIMEOUT_SECS, exe_is_current};
use super::codex_files::hook_exe;
use super::hook_groups;
use super::op_reason_hook;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::fsutil;
use crate::ojson::OValue;
use crate::report::Kind;
use std::path::{Path, PathBuf};

const BACKUPS: usize = 10;

/// 登録する guard: `(matcher, guard 名)`。編集の guard の matcher には Codex のファイル編集の道具 `apply_patch` も入れる (アダプタが patch の
/// 触るファイルごとに Write・Edit に直す。`crate::hooks::codex::to_claude_inputs`)
pub const REGISTRATIONS: &[(&str, &str)] = &[
    (
        "apply_patch|Write|Edit|MultiEdit|NotebookEdit|write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content",
        "docs-guard",
    ),
    (
        "Bash|PowerShell|shell|exec_command|shell_command",
        "xref-guard",
    ),
    (
        "Bash|PowerShell|shell|exec_command|shell_command|mcp__.*[Gg]ist.*|mcp_.*[Gg]ist.*|.*gist.*",
        "gist-guard",
    ),
    (
        "Bash|PowerShell|shell|exec_command|shell_command",
        "install-iac-guard",
    ),
    (
        "Bash|PowerShell|shell|exec_command|shell_command",
        "op-guard",
    ),
    (
        "Bash|PowerShell|shell|exec_command|shell_command",
        "public-vocab-guard",
    ),
    (
        "Bash|PowerShell|shell|exec_command|shell_command",
        "ref-review-gate",
    ),
];

/// PreToolUse の念押しの hook: `(matcher, hook 名)`。guard (と op-reason の hook) の後ろに置く (Linux の bootstrap-codex-hooks.sh と同じ)
pub const PRE_NUDGE_REGISTRATIONS: &[(&str, &str)] = &[(
    "Bash|PowerShell|shell|exec_command|shell_command",
    "lang-nudge",
)];

/// 念押しの hook: `(PostToolUse の matcher, hook 名)`
pub const POST_REGISTRATIONS: &[(&str, &str)] = &[
    (
        "Bash|PowerShell|shell|exec_command|shell_command",
        "pr-assignee-nudge",
    ),
    (
        "Bash|PowerShell|shell|exec_command|shell_command|apply_patch|Write|Edit",
        "video-offer-nudge",
    ),
    (
        "Bash|PowerShell|shell|exec_command|shell_command",
        "run-through-nudge",
    ),
];

pub fn path(ctx: &Ctx) -> PathBuf {
    ctx.roots.user_profile.join(".codex").join("hooks.json")
}

/// hooks.json に書くコマンド文字列を組み立てる:
/// `& '<exe>' 'codex-hook' '<guard>'; if ($?) { exit 0 }; …; exit 1` (winquote の `powershell::join` の形に `EXIT_SUFFIX` を足す)。
///
/// Windows の Codex CLI は hook の command を、ユーザーの shell (pwsh。無ければ Windows PowerShell 5.1) に
/// `-NoProfile -Command <command>` で渡す (Codex の `codex-rs/core/src/shell.rs` の `derive_exec_args` と
/// `codex-rs/hooks/src/engine/command_runner.rs` の `build_command`)。前の形のうち `"<exe>" codex-hook …` は
/// PowerShell が頭の引用符つきのパスを文字列の値と読んで ParserError になり、`cmd.exe /d /c "<exe>" codex-hook …` は
/// プロファイルのパスの `% ! & ^` や `/c` の後ろの引用符の外し方で壊れる。winquote は呼び出し演算子 `&` と一重引用符
/// (PowerShell が何も展開しない) で組み、ASCII でない字は `$('…'+[char]0x…)` の形にする (5.1 が BOM の無い文字列を
/// ANSI の code page で読んでも崩れない)。パスに ``[ ] ` * ?`` があると、`&` がパスをワイルドカードとして読むので、exe の部分を
/// `$(if ($PSVersionTable.PSVersion.Major -lt 6) {'<escape したパス>'} else {Microsoft.PowerShell.Management\Get-Item -LiteralPath '<パス>'})`
/// の形にする (winquote 0.1.1 から)。組めないパス (NUL を含むなど) は `Err` で断る。
///
/// 後ろの `; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1` (`EXIT_SUFFIX`) は、Codex の source が
/// 2026-11-25 から `-Command` の後ろに足すのと同じ形 (それより前の版は足さない)。`-Command` で起こされた PowerShell は exe が
/// 0 以外で終わると終了コードを 1 に潰すので、exe の終了コードをそのまま返す。exe が起きない (パスが無いなど) ときは
/// `$LASTEXITCODE` が空のままなので、`exit $LASTEXITCODE` だけだと 0 (hook が通った) になる。この形なら 1 で返り、Codex は
/// hook の失敗として扱う。
pub fn hook_command(exe: &Path, guard: &str) -> Result<String, String> {
    hook_command_all(exe, &[guard])
}

/// `hook_command` の、1 回の起動で `names` の hook を全部流すもの
pub fn hook_command_all(exe: &Path, names: &[&str]) -> Result<String, String> {
    let program = exe.to_str().ok_or_else(|| {
        format!(
            "hook の口のパス {} が UTF-8 でないので、hooks.json の command に書けない",
            exe.display()
        )
    })?;
    let args = std::iter::once("codex-hook").chain(names.iter().copied());
    let code = winquote::powershell::join(program, args).map_err(|e| {
        format!(
            "hook の口のパス {program} と引数 (codex-hook {}) を、PowerShell の command に組めない (winquote が断った: {e})",
            names.join(" ")
        )
    })?;
    Ok(format!("{code}{EXIT_SUFFIX}"))
}

/// hook の command の後ろに足す、exe の終了コードを返す行 (`hook_command` の説明)
pub const EXIT_SUFFIX: &str =
    "; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1";

/// op-reason の SSH の理由の hook の command: `& '<op-reason.exe>' '--hook' 'codex'` に `EXIT_SUFFIX` を足したもの (`hook_command` と同じく
/// winquote の `powershell::join` で組む)。op-reason.exe が起きない (Smart App Control に止められた・まだ入っていない) と 1 で返り、Codex は
/// hook の失敗として元のコマンドを流す
pub fn op_reason_command(exe: &Path) -> Result<String, String> {
    let program = exe.to_str().ok_or_else(|| {
        format!(
            "op-reason.exe のパス {} が UTF-8 でないので、hooks.json の command に書けない",
            exe.display()
        )
    })?;
    let code = winquote::powershell::join(program, ["--hook", "codex"]).map_err(|e| {
        format!(
            "op-reason.exe のパス {program} と引数 (--hook codex) を、PowerShell の command に組めない (winquote が断った: {e})"
        )
    })?;
    Ok(format!("{code}{EXIT_SUFFIX}"))
}

/// op-reason の hook の組の matcher (Codex はシェルのコマンドを Bash の名で渡す。op-reason も Bash だけを読む)
pub const OP_REASON_MATCHER: &str = "Bash";

/// ask-reason の hook の command: `& '<ask-reason.exe>' 'hook' 'codex'` に `EXIT_SUFFIX` を足したもの (`hook_command` と同じく winquote の
/// `powershell::join` で組む)。ask-reason.exe が起きないと 1 で返り、Codex は hook の失敗として元のコマンドを流す
pub fn ask_reason_command(exe: &Path) -> Result<String, String> {
    let program = exe.to_str().ok_or_else(|| {
        format!(
            "ask-reason.exe のパス {} が UTF-8 でないので、hooks.json の command に書けない",
            exe.display()
        )
    })?;
    let code = winquote::powershell::join(program, ["hook", "codex"]).map_err(|e| {
        format!(
            "ask-reason.exe のパス {program} と引数 (hook codex) を、PowerShell の command に組めない (winquote が断った: {e})"
        )
    })?;
    Ok(format!("{code}{EXIT_SUFFIX}"))
}

/// ask-reason の hook の組の matcher (Codex はシェルのコマンドを Bash の名で渡す。ask-reason も Bash だけを読む)
// dotfiles-ref.LINT.IfChange(ask-reason-matcher)
pub const ASK_REASON_MATCHER: &str = "Bash";
// dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-codex-hooks.sh:ask-reason-matcher)

// dotfiles-ref.LINT.IfChange(codex-child-watch)
/// `~/h` ハブ向け子完了通知監視 (`pjp-hub.exe child-watch stop --agent codex`) の timeout (秒)
pub const CHILD_WATCH_TIMEOUT_SECS: u64 = 10;
// dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-codex-hooks.sh:codex-child-watch)

/// child-watch の Stop hook の command: `& '<pjp-hub.exe>' 'child-watch' 'stop' '--agent' 'codex'` に `EXIT_SUFFIX` を足したもの。
pub fn child_watch_command(exe: &Path) -> Result<String, String> {
    let program = exe.to_str().ok_or_else(|| {
        format!(
            "pjp-hub.exe のパス {} が UTF-8 でないので、hooks.json の command に書けない",
            exe.display()
        )
    })?;
    let code = winquote::powershell::join(program, ["child-watch", "stop", "--agent", "codex"])
        .map_err(|e| {
            format!(
                "pjp-hub.exe のパス {program} と引数 (child-watch stop --agent codex) を、PowerShell の command に組めない (winquote が断った: {e})"
            )
        })?;
    Ok(format!("{code}{EXIT_SUFFIX}"))
}

/// dotfiles の登録か。runner が書いてきた 3 つの形のどれも dotfiles の登録と認め、apply で今の形に置き換える:
///
/// - 最初の形: `"<exe>" codex-hook <guard>`
/// - 2 つ目の形: `cmd.exe /d /c "<exe>" codex-hook <guard>`
/// - 今の形: `& '<exe>' 'codex-hook' '<guard>'; if ($?) { exit 0 }; …` (パスに ASCII でない字があると
///   `& $('…'+[char]0x…+'…\dotfiles-codex.exe') 'codex-hook' …`、``[ ] ` * ?`` があると
///   `& $(if (…) {'…'} else {…\Get-Item -LiteralPath '…\dotfiles-codex.exe'}) 'codex-hook' …`。両方あると
///   `… -LiteralPath $('…'+[char]0x…+'…\dotfiles-codex.exe')}) 'codex-hook' …`)
///
/// どれも「exe の名前の直後に引数の codex-hook」の並びを含む。ユーザーが自分で書いた hook はこの並びを含まないので触らない。
///
/// op-reason の hook (`op_reason_command` の形。パスの字で exe の部分の形が変わるのは同じ) も dotfiles の登録と認める: 「op-reason.exe の名前の
/// 直後に引数の '--hook' 'codex'」の並び。ask-reason の hook (`ask_reason_command` の形) も同じく「ask-reason.exe の名前の直後に引数の
/// 'hook' 'codex'」の並び。
fn is_managed_cmd(cmd: &str) -> bool {
    const MARKERS: &[&str] = &[
        "dotfiles-codex.exe\" codex-hook ",
        "dotfiles-codex\" codex-hook ",
        "dotfiles-codex.exe' 'codex-hook' ",
        "dotfiles-codex.exe') 'codex-hook' ",
        "dotfiles-codex.exe'}) 'codex-hook' ",
        "dotfiles-codex.exe')}) 'codex-hook' ",
        "op-reason.exe' '--hook' 'codex'",
        "op-reason.exe') '--hook' 'codex'",
        "op-reason.exe'}) '--hook' 'codex'",
        "op-reason.exe')}) '--hook' 'codex'",
        "ask-reason.exe' 'hook' 'codex'",
        "ask-reason.exe') 'hook' 'codex'",
        "ask-reason.exe'}) 'hook' 'codex'",
        "ask-reason.exe')}) 'hook' 'codex'",
        "pjp-hub.exe' 'child-watch' 'stop' '--agent' 'codex'",
        "pjp-hub.exe') 'child-watch' 'stop' '--agent' 'codex'",
        "pjp-hub.exe'}) 'child-watch' 'stop' '--agent' 'codex'",
        "pjp-hub.exe')}) 'child-watch' 'stop' '--agent' 'codex'",
    ];
    MARKERS.iter().any(|m| cmd.contains(m))
}

fn load(p: &Path) -> Result<(OValue, bool), String> {
    let shown = p.display();
    match std::fs::read_to_string(p) {
        Ok(text) => match OValue::parse(&text) {
            Ok(v @ OValue::Object(_)) => Ok((v, true)),
            Ok(_) => Err(format!(
                "{shown} が object でない (中身が {{…}} でない) → 手で直す"
            )),
            Err(e) => Err(format!("{shown} が JSON として壊れている → 手で直す ({e})")),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok((OValue::Object(Vec::new()), false))
        }
        Err(e) => Err(format!("{shown} が読めない ({e})")),
    }
}

/// event の組の並び (`hooks.<event>` の値) から、dotfiles の登録 (`is_managed_cmd`) の hook を外す。hook が残らなくなった組は消し、
/// hooks の配列を持たない組と object でない組はそのまま残す。配列でなければ `Err` (`what` は誤りの文に出す名前)。
fn without_managed(val: &OValue, what: &str) -> Result<Vec<OValue>, String> {
    let OValue::Array(groups) = val else {
        return Err(format!("{what} が配列でない"));
    };
    let mut kept = Vec::new();
    for group in groups {
        let OValue::Object(gmap) = group else {
            kept.push(group.clone());
            continue;
        };
        let mut new_gmap = Vec::with_capacity(gmap.len());
        let mut remaining_hooks = 0usize;
        let mut had_hooks_arr = false;
        for (gk, gv) in gmap {
            if gk == "hooks"
                && let OValue::Array(items) = gv
            {
                had_hooks_arr = true;
                let filtered: Vec<OValue> = items
                    .iter()
                    .filter(|item| {
                        let cmd = match item {
                            OValue::Object(im) => im.iter().find_map(|(ik, iv)| {
                                if ik == "command"
                                    && let OValue::String(s) = iv
                                {
                                    Some(s.as_str())
                                } else {
                                    None
                                }
                            }),
                            _ => None,
                        };
                        !cmd.is_some_and(is_managed_cmd)
                    })
                    .cloned()
                    .collect();
                remaining_hooks = filtered.len();
                new_gmap.push((gk.clone(), OValue::Array(filtered)));
            } else {
                new_gmap.push((gk.clone(), gv.clone()));
            }
        }
        if !had_hooks_arr || remaining_hooks > 0 {
            kept.push(OValue::Object(new_gmap));
        }
    }
    Ok(kept)
}

/// 既存の他キー・他イベント・ユーザー定義 PreToolUse・PostToolUse・Stop を保持し、dotfiles 管理の guard・念押し・child-watch (と、`op` があれば op-reason の hook、`ask` が
/// あれば ask-reason の hook) を反映した JSON を返す。`op` は置く op-reason の hook の op-reason.exe、`ask` は置く ask-reason の hook の
/// ask-reason.exe (どちらも None なら前に置いたものを外すだけ)。`grouped` なら同じ tool に合う guard と念押しを 1 件にまとめ、でなければ 1 本ずつ登録する
pub fn with_hooks(
    before: &OValue,
    exe: &Path,
    pjp_hub: &Path,
    op: Option<&Path>,
    ask: Option<&Path>,
    grouped: bool,
) -> Result<OValue, String> {
    let OValue::Object(top_entries) = before else {
        return Err("object でない (中身が {…} でない)".to_string());
    };

    let mut existing_hooks_obj: Vec<(String, OValue)> = Vec::new();
    let mut has_hooks = false;
    for (k, v) in top_entries {
        if k == "hooks" {
            has_hooks = true;
            match v {
                OValue::Object(m) => existing_hooks_obj = m.clone(),
                _ => return Err("hooks が object でない".to_string()),
            }
        }
    }

    let mut kept_pre: Vec<OValue> = Vec::new();
    let mut has_pre = false;
    let mut kept_post: Vec<OValue> = Vec::new();
    let mut has_post = false;
    let mut kept_stop: Vec<OValue> = Vec::new();
    let mut has_stop = false;
    for (ev, val) in &existing_hooks_obj {
        if ev == "PreToolUse" {
            has_pre = true;
            kept_pre = without_managed(val, "hooks.PreToolUse")?;
        } else if ev == "PostToolUse" {
            has_post = true;
            kept_post = without_managed(val, "hooks.PostToolUse")?;
        } else if ev == "Stop" {
            has_stop = true;
            kept_stop = without_managed(val, "hooks.Stop")?;
        }
    }

    if grouped {
        let all: Vec<_> = REGISTRATIONS
            .iter()
            .chain(PRE_NUDGE_REGISTRATIONS)
            .copied()
            .collect();
        kept_pre.extend(groups(exe, &all, true)?);
    } else {
        kept_pre.extend(groups(exe, REGISTRATIONS, false)?);
    }
    if let Some(op_exe) = op {
        let hook = OValue::Object(vec![
            ("type".to_string(), OValue::String("command".to_string())),
            (
                "command".to_string(),
                OValue::String(op_reason_command(op_exe)?),
            ),
            (
                "timeout".to_string(),
                OValue::Number(op_reason_hook::TIMEOUT_SECS.into()),
            ),
        ]);
        kept_pre.push(OValue::Object(vec![
            (
                "matcher".to_string(),
                OValue::String(OP_REASON_MATCHER.to_string()),
            ),
            ("hooks".to_string(), OValue::Array(vec![hook])),
        ]));
    }
    if !grouped {
        kept_pre.extend(groups(exe, PRE_NUDGE_REGISTRATIONS, false)?);
    }

    kept_post.extend(groups(exe, POST_REGISTRATIONS, grouped)?);
    // ask-reason の hook は、コマンドの前と後のそれぞれの末尾に置く
    if let Some(ask_exe) = ask {
        let command = ask_reason_command(ask_exe)?;
        for (list, timeout) in [
            (&mut kept_pre, ask_reason_hook::PRE_TIMEOUT_SECS),
            (&mut kept_post, ask_reason_hook::POST_TIMEOUT_SECS),
        ] {
            let hook = OValue::Object(vec![
                ("type".to_string(), OValue::String("command".to_string())),
                ("command".to_string(), OValue::String(command.clone())),
                ("timeout".to_string(), OValue::Number(timeout.into())),
            ]);
            list.push(OValue::Object(vec![
                (
                    "matcher".to_string(),
                    OValue::String(ASK_REASON_MATCHER.to_string()),
                ),
                ("hooks".to_string(), OValue::Array(vec![hook])),
            ]));
        }
    }

    // child-watch: Stop の末尾に 1 件置く (matcher なし)
    let child_watch_hook = OValue::Object(vec![
        ("type".to_string(), OValue::String("command".to_string())),
        (
            "command".to_string(),
            OValue::String(child_watch_command(pjp_hub)?),
        ),
        (
            "timeout".to_string(),
            OValue::Number(CHILD_WATCH_TIMEOUT_SECS.into()),
        ),
    ]);
    kept_stop.push(OValue::Object(vec![(
        "hooks".to_string(),
        OValue::Array(vec![child_watch_hook]),
    )]));

    let mut next_hooks_obj = Vec::new();
    for (ev, val) in existing_hooks_obj {
        if ev == "PreToolUse" {
            next_hooks_obj.push((ev, OValue::Array(kept_pre.clone())));
        } else if ev == "PostToolUse" {
            next_hooks_obj.push((ev, OValue::Array(kept_post.clone())));
        } else if ev == "Stop" {
            next_hooks_obj.push((ev, OValue::Array(kept_stop.clone())));
        } else {
            next_hooks_obj.push((ev, val));
        }
    }
    if !has_pre {
        next_hooks_obj.push(("PreToolUse".to_string(), OValue::Array(kept_pre)));
    }
    if !has_post {
        next_hooks_obj.push(("PostToolUse".to_string(), OValue::Array(kept_post)));
    }
    if !has_stop {
        next_hooks_obj.push(("Stop".to_string(), OValue::Array(kept_stop)));
    }

    let mut next_top = Vec::new();
    for (k, v) in top_entries {
        if k == "hooks" {
            next_top.push((k.clone(), OValue::Object(next_hooks_obj.clone())));
        } else {
            next_top.push((k.clone(), v.clone()));
        }
    }
    if !has_hooks {
        next_top.push(("hooks".to_string(), OValue::Object(next_hooks_obj)));
    }

    Ok(OValue::Object(next_top))
}

/// `list` (matcher と hook の名前) の登録の組の並び。`grouped` なら同じ tool に合う hook を 1 件にまとめ (2 つ以上を流す組には、検査 1 つの
/// 時間切れより長い timeout を付ける)、でなければ 1 本ずつ
fn groups(
    exe: &Path,
    list: &[(&'static str, &'static str)],
    grouped: bool,
) -> Result<Vec<OValue>, String> {
    let groups = if grouped {
        hook_groups::grouped(list)
    } else {
        list.iter()
            .map(|(matcher, name)| hook_groups::Group {
                matcher: (*matcher).to_string(),
                names: vec![name],
            })
            .collect()
    };
    groups
        .into_iter()
        .map(|g| {
            let mut hook = vec![
                ("type".to_string(), OValue::String("command".to_string())),
                (
                    "command".to_string(),
                    OValue::String(hook_command_all(exe, &g.names)?),
                ),
            ];
            if g.names.len() > 1 {
                hook.push((
                    "timeout".to_string(),
                    OValue::Number(ENTRY_TIMEOUT_SECS.into()),
                ));
            }
            Ok(OValue::Object(vec![
                ("matcher".to_string(), OValue::String(g.matcher)),
                (
                    "hooks".to_string(),
                    OValue::Array(vec![OValue::Object(hook)]),
                ),
            ]))
        })
        .collect()
}

pub struct CodexHooks;

impl Step for CodexHooks {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "codex-hooks",
            order: 50,
            title: "Codex CLI の ~/.codex/hooks.json の hooks.PreToolUse へ guard、hooks.PreToolUse・PostToolUse へ念押しの hook を登録する",
            gate: Gate::Tool("windowsCodex"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let p = path(ctx);
        let shown = p.display().to_string();
        let (before, existed) = match load(&p) {
            Ok(v) => v,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![Outcome::new(Kind::Failed, e)];
            }
        };
        let exe = hook_exe(ctx);
        let pjp_hub = pjp_hub_exe(ctx);
        let op_exe = op_reason_hook::wanted(ctx);
        let ask = ask_reason_hook::wanted(ctx);
        // 口の exe が前の版のままなら 1 本ずつ (この file の頭)。書かない check と dry-run は、同じ apply の中で codex-files が写した後に落ち着く、
        // まとめた形と比べる
        let current = exe_is_current(ctx, &exe);
        let after = match with_hooks(
            &before,
            &exe,
            &pjp_hub,
            op_exe.as_deref(),
            ask.exe(),
            current || !mode.writes(),
        ) {
            Ok(v) => v,
            Err(why) => {
                ctx.say(format!("!! {shown}: {why}"));
                return vec![Outcome::new(Kind::Failed, format!("{shown}: {why}"))];
            }
        };
        let unchanged = existed && before.to_value() == after.to_value();
        let mut o = if unchanged {
            ctx.say(format!("登録済みです: {shown} の dotfiles フック"));
            Outcome::new(Kind::Ok, "hooks.json の dotfiles フックは登録済み")
        } else {
            let kind = if existed { Kind::Fix } else { Kind::Missing };
            match mode {
                Mode::Check => {
                    ctx.say(format!("dotfiles フックを書く (apply で): {shown}"));
                    Outcome::new(
                        kind,
                        "hooks.json の dotfiles フックが無い・違う → apply で書く",
                    )
                }
                Mode::DryRun { .. } => {
                    ctx.say(format!("[dry-run] dotfiles フックを書く: {shown}"));
                    Outcome::new(kind, "[dry-run] hooks.json の dotfiles フックを書く")
                }
                Mode::Apply { .. } => {
                    if existed {
                        let dir = ctx.state_dir.join("codex-hooks").join("backup");
                        match fsutil::backup_copy(&p, &dir, "hooks", BACKUPS) {
                            Ok(copied) => {
                                ctx.say(format!("前の中身を写しました: {}", copied.display()));
                            }
                            Err(e) => {
                                return vec![Outcome::new(
                                    Kind::Failed,
                                    format!("{shown} を控えに写せないので書かない ({e})"),
                                )];
                            }
                        }
                    }
                    match fsutil::write_atomic(&p, after.to_pretty().as_bytes()) {
                        Ok(()) => {
                            ctx.say(format!("登録しました: {shown} の dotfiles フック"));
                            Outcome::new(Kind::Ok, "hooks.json の dotfiles フックを書いた")
                        }
                        Err(e) => Outcome::new(Kind::Failed, format!("{shown} を書けない ({e})")),
                    }
                }
            }
        };
        if !exe.is_file() {
            o = o.note(format!(
                "hook の口 {} が無い。codex-files の手順が写す (dotfiles apply)",
                exe.display()
            ));
        } else if !current {
            let how = if mode.writes() {
                "hook を 1 本ずつ登録した。codex-files の手順が写した後に流れ直して、1 件にまとめる"
            } else {
                "codex-files の手順が写した後に、hook を 1 件にまとめて登録する"
            };
            o = o.note(format!(
                "hook の口 {} がこの runner と違う。{how}",
                exe.display()
            ));
        }
        if !pjp_hub.is_file() {
            o = o.note(format!(
                "pjp-hub.exe が無い ({})。手順 pjp-tools が置く (dotfiles apply --steps pjp-tools)",
                pjp_hub.display()
            ));
        }
        if let Some(op) = op_exe.as_ref().filter(|p| !p.is_file()) {
            o = o.note(op_reason_hook::missing_note(op));
        }
        if let Some(n) = ask.note() {
            o = o.note(n);
        }
        if ask.exe().is_some() && !unchanged && o.kind != Kind::Failed {
            o = o.note(
                "ask-reason の hook は、Codex の /hooks で信頼すると動く (足したとき・中身を変えたときだけ。念押しの hook なども同じ)".to_string(),
            );
        } else if op_exe.is_some() && !unchanged && o.kind != Kind::Failed {
            o = o.note(
                "op-reason の SSH の理由の hook は、Codex の /hooks で信頼すると動く (足したとき・中身を変えたときだけ)".to_string(),
            );
        } else if !unchanged && o.kind != Kind::Failed {
            o = o.note(
                "足した・中身を変えた hook (念押しの hook も) は、Codex の /hooks で信頼すると動く"
                    .to_string(),
            );
        }
        vec![o]
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        // ask-reason / op-reason / hook の口の不備注記が Phase 1 の一時失敗に起因する可能性があるため、注記ありなら Phase 2 で再確認する
        if check_outcomes.iter().all(|o| o.notes.is_empty()) {
            skip_if_no_action(check_outcomes)
        } else {
            ApplyDecision::Run
        }
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        &["ask-reason", "codex-files"]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 登録する guard と念押しの名前は口 (hooks::codex) が受ける名前と同じ
    //! - まとめた形: tool ごとに 1 件だけが当たる組を、PreToolUse (guard と lang-nudge) と PostToolUse (ほかの念押し) に置く (hook の名前は登録の表の
    //!   順。2 つ以上なら timeout 付き)。2 回目は無変更でバックアップを作らない。ユーザーの登録は残し、前に置いた dotfiles の登録は差し替える
    //! - 道具ごとに流す hook とその順は、Linux の入口の表 (codex-hooks.sh) と同じ
    //! - 口の exe がこの runner と同じ中身のときだけまとめ、違えば 1 本ずつ登録して知らせ、流し直させる。どちらの形からも、もう一方の形へ移れる
    //! - 登録するコマンドは `& '<exe>' 'codex-hook' '<guard>'` (winquote の `powershell::join`) の後ろに `EXIT_SUFFIX` を足した形。
    //!   プロファイルのパスに空白・`$ % & ( ) ^ @ !`・バッククォート・`'`・ASCII でない字があっても、PowerShell が展開しない形になる。
    //!   ``[ ] ` * ?`` があると、exe の部分が PowerShell の版で分けた形 (winquote 0.1.1) になる
    //! - パスが UTF-8 でない・winquote が断るパス (NUL を含む) は `Err` (古い形に戻さない)。誤りの文に何が断られたかが出る
    //! - 前の 2 つの形 (`"<exe>" codex-hook <guard>`・`cmd.exe /d /c "<exe>" codex-hook <guard>`) と、別のパスの今の形
    //!   (`[ ]` のあるパスの版で分けた形と、winquote 0.1.0 がそのパスに出していた形も) の dotfiles の登録は今の形に置き換わり、ユーザーの登録は残る。
    //!   `[ ]` のあるパスで書いた登録は、打ち直しても変わらない
    //! - ユーザー定義 PreToolUse・他イベントを保持し、古い dotfiles-codex エントリを掃除してバックアップを作る
    //! - 壊れた JSON は上書きせず Failed になる
    //! - op-reason の SSH の理由の hook: 中継を使うホストでは matcher Bash に `& '<op-reason.exe>' '--hook' 'codex'` と `EXIT_SUFFIX` を
    //!   timeout 10 で 1 件置き (2 回目は同じ)、別の場所の exe のものは今の形に差し替え、中継を使わないホストでは外す (ユーザーの hook は残す)。
    //!   置き場所に op-reason.exe が無ければ締めの行に知らせ、書き換えたら /hooks で信頼し直すよう添える
    //! - ask-reason の hook: 置くと matcher Bash に `& '<ask-reason.exe>' 'hook' 'codex'` と `EXIT_SUFFIX` を、PreToolUse (timeout 90) と
    //!   PostToolUse (timeout 30) のそれぞれの末尾 (op-reason の hook・念押しの後ろ) に 1 件ずつ置き (2 回目は同じ)、別の場所の exe のものは
    //!   今の形に差し替え、置かないときは外す (ユーザーの hook は残す)。ask-reason を入れたホストでも ask-reason.exe が無ければ置かずに
    //!   知らせ、--version に答えれば置いて /hooks で信頼し直すよう添える
    //!
    //! 本物の PowerShell (pwsh と Windows PowerShell 5.1) に `-Command` で渡して exe に届く argv と終了コードを見る試験は
    //! `tests/codex_hook_powershell.rs` (Windows だけ)。

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};

    const HUB: &str = r"C:\Users\a b\AppData\Local\dotfiles\bin\pjp-hub.exe";

    /// まとめた形の `super::with_hooks`
    fn with_hooks(
        before: &OValue,
        exe: &Path,
        op: Option<&Path>,
        ask: Option<&Path>,
    ) -> Result<OValue, String> {
        super::with_hooks(before, exe, Path::new(HUB), op, ask, true)
    }

    const SHELLS: &str = "Bash|PowerShell|shell|exec_command|shell_command";

    /// まとめた形の登録 (PreToolUse の組と PostToolUse の組)
    fn grouped_wanted(exe: &Path) -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
        let group = |matcher: &str, names: &[&str]| {
            let mut hook = serde_json::json!({"type": "command", "command": hook_command_all(exe, names).unwrap()});
            if names.len() > 1 {
                hook["timeout"] = serde_json::json!(ENTRY_TIMEOUT_SECS);
            }
            serde_json::json!({"matcher": matcher, "hooks": [hook]})
        };
        (
            vec![
                group(REGISTRATIONS[0].0, &["docs-guard"]),
                group(
                    SHELLS,
                    &[
                        "xref-guard",
                        "gist-guard",
                        "install-iac-guard",
                        "op-guard",
                        "public-vocab-guard",
                        "ref-review-gate",
                        "lang-nudge",
                    ],
                ),
                group("mcp__.*[Gg]ist.*|mcp_.*[Gg]ist.*|.*gist.*", &["gist-guard"]),
            ],
            vec![
                group(
                    SHELLS,
                    &[
                        "pr-assignee-nudge",
                        "video-offer-nudge",
                        "run-through-nudge",
                    ],
                ),
                group("apply_patch|Write|Edit", &["video-offer-nudge"]),
            ],
        )
    }

    const EXE: &str = r"C:\Users\a b\.codex\hooks\dotfiles-codex.exe";
    const OP: &str = r"C:\Users\a b\AppData\Local\Programs\op-reason\op-reason.exe";

    /// PreToolUse の op-reason の hook (op-reason.exe の '--hook' 'codex') を、組の matcher・timeout と一緒に並べる
    fn op_hooks(v: &serde_json::Value) -> Vec<(String, String, serde_json::Value)> {
        let mut found = Vec::new();
        for g in v["hooks"]["PreToolUse"].as_array().into_iter().flatten() {
            for h in g["hooks"].as_array().into_iter().flatten() {
                let cmd = h["command"].as_str().unwrap_or("");
                if cmd.contains("'--hook' 'codex'") {
                    found.push((
                        g["matcher"].as_str().unwrap_or("").to_string(),
                        cmd.to_string(),
                        h["timeout"].clone(),
                    ));
                }
            }
        }
        found
    }

    /// 登録する名前と、口 (`hooks::codex`) が受ける名前が同じ (口は知らない名前を黙って通すので、食い違うと guard が効かない)
    #[test]
    fn registered_names_are_what_the_adapter_takes() {
        let mut guards: Vec<&str> = REGISTRATIONS.iter().map(|r| r.1).collect();
        let mut want = crate::hooks::codex::NAMES.to_vec();
        guards.sort_unstable();
        want.sort_unstable();
        assert_eq!(guards, want);
        let mut nudges: Vec<&str> = PRE_NUDGE_REGISTRATIONS
            .iter()
            .chain(POST_REGISTRATIONS)
            .map(|r| r.1)
            .collect();
        let mut want = crate::hooks::codex::NUDGES.to_vec();
        nudges.sort_unstable();
        want.sort_unstable();
        assert_eq!(nudges, want);
    }

    #[test]
    fn op_reason_command_is_powershell_call_with_exit_code() {
        let cmd = op_reason_command(Path::new(OP)).unwrap();
        assert_eq!(
            cmd,
            r"& 'C:\Users\a b\AppData\Local\Programs\op-reason\op-reason.exe' '--hook' 'codex'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1"
        );
        assert!(is_managed_cmd(&cmd), "{cmd}");
        for exe in [
            r"C:\Users\café\AppData\Local\Programs\op-reason\op-reason.exe",
            r"C:\Users\a[1]\AppData\Local\Programs\op-reason\op-reason.exe",
            r"C:\Users\café[\AppData\Local\Programs\op-reason\op-reason.exe",
        ] {
            let cmd = op_reason_command(Path::new(exe)).unwrap();
            assert!(cmd.is_ascii(), "{cmd}");
            assert!(is_managed_cmd(&cmd), "{cmd}");
        }
        // ユーザーが自分で書いた op-reason の hook (引数の形が違う) には触らない
        assert!(!is_managed_cmd(r"& 'C:\t\op-reason.exe' --hook codex"));
        assert!(!is_managed_cmd(r"op-reason --hook codex"));
        let err = op_reason_command(Path::new("C:\\a\0b\\op-reason.exe")).unwrap_err();
        assert!(
            err.contains("winquote が断った") && err.contains("--hook codex"),
            "{err}"
        );
    }

    #[test]
    fn places_moves_and_removes_the_op_reason_hook() {
        let exe = Path::new(EXE);
        let before = OValue::parse(
            r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "my-custom"}]}]}}"#,
        )
        .unwrap();
        let after = with_hooks(&before, exe, Some(Path::new(OP)), None).unwrap();
        let v = after.to_value();
        let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(pre.len(), 2 + grouped_wanted(exe).0.len(), "{v}");
        assert_eq!(pre[0]["hooks"][0]["command"], "my-custom");
        assert_eq!(
            op_hooks(&v),
            vec![(
                "Bash".to_string(),
                op_reason_command(Path::new(OP)).unwrap(),
                serde_json::json!(10)
            )]
        );
        assert_eq!(
            with_hooks(&after, exe, Some(Path::new(OP)), None)
                .unwrap()
                .to_value(),
            v
        );
        // 別の場所の op-reason.exe へ移ると、前のものは差し替わって 1 件のまま
        let moved = Path::new(r"D:\op\op-reason.exe");
        let v2 = with_hooks(&after, exe, Some(moved), None)
            .unwrap()
            .to_value();
        assert_eq!(op_hooks(&v2).len(), 1, "{v2}");
        assert_eq!(op_hooks(&v2)[0].1, op_reason_command(moved).unwrap());
        // 中継を使わないホストでは外す (ユーザーの hook と guard は残る)
        let v3 = with_hooks(&after, exe, None, None).unwrap().to_value();
        assert!(op_hooks(&v3).is_empty(), "{v3}");
        assert_eq!(v3, with_hooks(&before, exe, None, None).unwrap().to_value());
    }

    #[test]
    fn step_places_op_reason_hook_on_relay_hosts() {
        let t = TempDir::new("codex-hooks-op");
        let runner = t.write("runner.exe", "x");
        t.write("home/.codex/hooks/dotfiles-codex.exe", "x");
        let sys = FakeSys::new(|_| unreachable!()).with_exe(&runner);
        let mut out = Vec::new();
        let host = crate::host::parse(
            "[tools]\nonePassword = true\nopReasonSshRelay = true\npjpPrivateRepos = true\nwindowsGh = true\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let mut ctx = Ctx {
            repo: t.path().join("dotfiles"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host,
            sys: &sys,
            out: &mut out,
        };
        let o = CodexHooks
            .run(&mut ctx, Mode::Apply { force: false })
            .remove(0);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(
            o.notes.iter().any(|n| n.contains("Codex の /hooks")),
            "{o:?}"
        );
        assert!(o.notes.iter().any(|n| n.contains("op-reason.exe")), "{o:?}");
        let text = std::fs::read_to_string(t.path().join("home/.codex/hooks.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(op_hooks(&v).len(), 1, "{text}");
        // 2 回目は書き換えないので、信頼し直しの知らせも出ない
        let o = CodexHooks.run(&mut ctx, Mode::Check).remove(0);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(
            !o.notes.iter().any(|n| n.contains("Codex の /hooks")),
            "{o:?}"
        );
    }

    #[test]
    fn manages_pretooluse_and_preserves_user_entries() {
        let before = OValue::parse(
            r#"{
  "hooks": {
    "PreToolUse": [
      {"matcher": "Bash", "hooks": [{"type": "command", "command": "my-custom"}]},
      {"matcher": "Bash", "hooks": [{"type": "command", "command": "\"C:\\old\\dotfiles-codex.exe\" codex-hook old-guard"}]}
    ],
    "Stop": [{"matcher": "", "hooks": [{"type": "command", "command": "my-stop"}]}]
  }
}"#,
        )
        .unwrap();
        let exe = Path::new(EXE);
        let after = with_hooks(&before, exe, None, None).unwrap();
        let v = after.to_value();
        let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
        let (want_pre, want_post) = grouped_wanted(exe);
        assert_eq!(pre[0]["hooks"][0]["command"], "my-custom");
        assert_eq!(pre[1..], want_pre);
        assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["command"], "my-stop");
        assert_eq!(
            v["hooks"]["Stop"][1],
            serde_json::json!({"hooks": [{"type": "command", "command": child_watch_command(Path::new(HUB)).unwrap(), "timeout": 10}]})
        );
        assert!(!after.to_pretty().contains("old-guard"));
        assert_eq!(with_hooks(&after, exe, None, None).unwrap().to_value(), v);
        // PostToolUse は無ければ作る
        assert_eq!(*v["hooks"]["PostToolUse"].as_array().unwrap(), want_post);
    }

    /// 道具ごとに流す hook とその順が、Linux の入口の表と同じ (片方の OS にしか無い hook を除く)
    #[test]
    fn groups_follow_linux() {
        let pre: Vec<_> = REGISTRATIONS
            .iter()
            .chain(PRE_NUDGE_REGISTRATIONS)
            .copied()
            .collect();
        for (arm, tool, list) in [
            ("PreToolUse:Bash", "Bash", &pre[..]),
            ("PreToolUse:Write | PreToolUse:Edit", "apply_patch", &pre),
            ("PreToolUse:*", ".*gist.*", &pre),
            ("PostToolUse:Bash", "Bash", POST_REGISTRATIONS),
            ("PostToolUse:Write", "apply_patch", POST_REGISTRATIONS),
        ] {
            assert_eq!(
                hook_groups::linux::ours(list, tool),
                hook_groups::linux::names("codex", arm),
                "{arm}"
            );
        }
    }

    #[test]
    fn single_entries_turn_into_the_grouped_one_and_back() {
        let exe = Path::new(EXE);
        let form = |from: &OValue, grouped: bool| {
            super::with_hooks(from, exe, Path::new(HUB), None, None, grouped).unwrap()
        };
        let empty = OValue::parse("{}").unwrap();
        let (single, grouped) = (form(&empty, false), form(&empty, true));
        let v = single.to_value();
        let one = |(matcher, name): &(&str, &str)| serde_json::json!({"matcher": matcher, "hooks": [{"type": "command", "command": hook_command(exe, name).unwrap()}]});
        let pre: Vec<_> = REGISTRATIONS
            .iter()
            .chain(PRE_NUDGE_REGISTRATIONS)
            .map(one)
            .collect();
        let post: Vec<_> = POST_REGISTRATIONS.iter().map(one).collect();
        assert_eq!(*v["hooks"]["PreToolUse"].as_array().unwrap(), pre);
        assert_eq!(*v["hooks"]["PostToolUse"].as_array().unwrap(), post);
        assert_eq!(form(&single, true).to_value(), grouped.to_value());
        assert_eq!(form(&grouped, false).to_value(), v);
    }

    #[test]
    fn groups_only_when_the_hook_exe_is_current() {
        let t = TempDir::new("codex-hooks-exe");
        let runner = t.write("runner.exe", "new");
        let sys = FakeSys::new(|_| unreachable!()).with_exe(&runner);
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("dotfiles"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            sys: &sys,
            out: &mut out,
        };
        t.write("home/AppData/Local/dotfiles/bin/pjp-hub.exe", "x");
        for (have, grouped) in [("old", false), ("new", true), ("old", false)] {
            t.write("home/.codex/hooks/dotfiles-codex.exe", have);
            let o = CodexHooks
                .run(&mut ctx, Mode::Apply { force: false })
                .remove(0);
            assert_eq!(o.kind, Kind::Ok, "{o:?}");
            assert_eq!(
                o.notes.iter().any(|n| n.contains("1 本ずつ登録した")),
                !grouped,
                "{o:?}"
            );
            let text = std::fs::read_to_string(t.path().join("home/.codex/hooks.json")).unwrap();
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            let count = v["hooks"]["PreToolUse"].as_array().unwrap().len();
            assert_eq!(count, if grouped { 3 } else { 8 }, "{text}");
            // 書かないときは、codex-files が写した後に変わることを出す (「登録した」とは言わない)。知らせがあれば、codex-files の後にもう一度流す
            for mode in [Mode::Check, Mode::DryRun { force: false }] {
                let o = CodexHooks.run(&mut ctx, mode).remove(0);
                assert_eq!(o.kind == Kind::Ok, grouped, "{o:?}");
                assert!(!o.notes.iter().any(|n| n.contains("登録した")), "{o:?}");
                let again = CodexHooks.apply_decision(&ctx, false, std::slice::from_ref(&o));
                assert_eq!(matches!(again, ApplyDecision::Run), !grouped, "{o:?}");
            }
        }
    }

    #[test]
    fn manages_posttooluse_and_preserves_user_entries() {
        let before = OValue::parse(
            r#"{
  "hooks": {
    "PostToolUse": [
      {"matcher": "Bash", "hooks": [{"type": "command", "command": "my-post"}]},
      {"matcher": "Bash", "hooks": [{"type": "command", "command": "& 'C:\\old\\dotfiles-codex.exe' 'codex-hook' 'old-nudge'; if ($?) { exit 0 }"}]}
    ]
  }
}"#,
        )
        .unwrap();
        let exe = Path::new(EXE);
        let after = with_hooks(&before, exe, None, None).unwrap();
        let v = after.to_value();
        let post = v["hooks"]["PostToolUse"].as_array().unwrap();
        let (want_pre, want_post) = grouped_wanted(exe);
        assert_eq!(post[0]["hooks"][0]["command"], "my-post");
        assert_eq!(post[1..], want_post);
        assert!(!after.to_pretty().contains("old-nudge"));
        assert_eq!(*v["hooks"]["PreToolUse"].as_array().unwrap(), want_pre);
        assert_eq!(with_hooks(&after, exe, None, None).unwrap().to_value(), v);
        // PostToolUse が配列でなければ断る
        let broken = OValue::parse(r#"{"hooks": {"PostToolUse": {}}}"#).unwrap();
        assert!(with_hooks(&broken, exe, None, None).is_err());
    }

    #[test]
    fn hook_command_is_powershell_call_with_exit_code() {
        let cases = [
            (
                EXE,
                r"& 'C:\Users\a b\.codex\hooks\dotfiles-codex.exe' 'codex-hook' 'gist-guard'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1",
            ),
            // PowerShell の一重引用符の中では `$` が展開されない。`'` は `''` に重ねる
            (
                r"C:\Users\a b$%&()^@!'\.codex\hooks\dotfiles-codex.exe",
                r"& 'C:\Users\a b$%&()^@!''\.codex\hooks\dotfiles-codex.exe' 'codex-hook' 'gist-guard'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1",
            ),
            // バッククォートはワイルドカードの escape の字なので、`[ ]` と同じく版で分けた形になる (5.1 の側は `` に重ねる)
            (
                r"C:\Users\a`'\.codex\hooks\dotfiles-codex.exe",
                r"& $(if ($PSVersionTable.PSVersion.Major -lt 6) {'C:\Users\a``''\.codex\hooks\dotfiles-codex.exe'} else {Microsoft.PowerShell.Management\Get-Item -LiteralPath 'C:\Users\a`''\.codex\hooks\dotfiles-codex.exe'}) 'codex-hook' 'gist-guard'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1",
            ),
            // ASCII でない字は [char] の足し算にして、文字列を ASCII だけにする
            (
                r"C:\Users\café\.codex\hooks\dotfiles-codex.exe",
                r"& $('C:\Users\caf'+[char]0x00E9+'\.codex\hooks\dotfiles-codex.exe') 'codex-hook' 'gist-guard'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1",
            ),
            (
                r"C:\Users\ユーザー\.codex\hooks\dotfiles-codex.exe",
                r"& $('C:\Users\'+[char]0x30E6+[char]0x30FC+[char]0x30B6+[char]0x30FC+'\.codex\hooks\dotfiles-codex.exe') 'codex-hook' 'gist-guard'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1",
            ),
            // `[ ] ` * ?` は & がワイルドカードとして読むので、5.1 にはバッククォートで escape したパス、7 には
            // Get-Item -LiteralPath を渡す (winquote 0.1.1 から)
            (
                r"C:\Users\a[1]\.codex\hooks\dotfiles-codex.exe",
                r"& $(if ($PSVersionTable.PSVersion.Major -lt 6) {'C:\Users\a`[1`]\.codex\hooks\dotfiles-codex.exe'} else {Microsoft.PowerShell.Management\Get-Item -LiteralPath 'C:\Users\a[1]\.codex\hooks\dotfiles-codex.exe'}) 'codex-hook' 'gist-guard'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1",
            ),
            (
                r"C:\Users\café[\.codex\hooks\dotfiles-codex.exe",
                r"& $(if ($PSVersionTable.PSVersion.Major -lt 6) {$('C:\Users\caf'+[char]0x00E9+'`[\.codex\hooks\dotfiles-codex.exe')} else {Microsoft.PowerShell.Management\Get-Item -LiteralPath $('C:\Users\caf'+[char]0x00E9+'[\.codex\hooks\dotfiles-codex.exe')}) 'codex-hook' 'gist-guard'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1",
            ),
        ];
        for (exe, want) in cases {
            let cmd = hook_command(Path::new(exe), "gist-guard").unwrap();
            assert_eq!(cmd, want);
            assert!(cmd.is_ascii(), "{cmd}");
            assert!(is_managed_cmd(&cmd), "{cmd}");
        }
    }

    #[test]
    fn hook_command_refuses_paths_winquote_cannot_quote() {
        let err = hook_command(
            Path::new("C:\\Users\\a\0b\\dotfiles-codex.exe"),
            "docs-guard",
        )
        .unwrap_err();
        assert!(err.contains("winquote が断った"), "{err}");
        assert!(err.contains("NUL"), "{err}");
        assert!(err.contains("codex-hook docs-guard"), "{err}");

        // with_hooks も誤りを返す (古い形で書かない)
        let before = OValue::parse("{}").unwrap();
        let err = with_hooks(
            &before,
            Path::new("C:\\a\0b\\dotfiles-codex.exe"),
            None,
            None,
        )
        .unwrap_err();
        assert!(err.contains("winquote が断った"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn hook_command_refuses_non_utf8_path() {
        use std::os::unix::ffi::OsStrExt;
        let exe = Path::new(std::ffi::OsStr::from_bytes(
            b"/home/a\xffb/dotfiles-codex.exe",
        ));
        let err = hook_command(exe, "docs-guard").unwrap_err();
        assert!(err.contains("UTF-8 でない"), "{err}");
    }

    #[cfg(windows)]
    #[test]
    fn hook_command_refuses_non_utf8_path() {
        use std::os::windows::ffi::OsStringExt;
        // 対になっていないサロゲート (UTF-16 として壊れている名前は Windows のファイル名に使える)
        let mut wide: Vec<u16> = r"C:\Users\a".encode_utf16().collect();
        wide.push(0xD800);
        wide.extend(r"\dotfiles-codex.exe".encode_utf16());
        let exe = PathBuf::from(std::ffi::OsString::from_wide(&wide));
        let err = hook_command(&exe, "docs-guard").unwrap_err();
        assert!(err.contains("UTF-8 でない"), "{err}");
    }

    #[test]
    fn is_managed_cmd_knows_every_runner_form_and_leaves_user_hooks() {
        for cmd in [
            r#""C:\Users\a b\.codex\hooks\dotfiles-codex.exe" codex-hook gist-guard"#,
            r#""C:\Users\a b\.codex\hooks\dotfiles-codex" codex-hook gist-guard"#,
            r#"cmd.exe /d /c "C:\Users\a b\.codex\hooks\dotfiles-codex.exe" codex-hook gist-guard"#,
            r"& 'C:\Users\a b\.codex\hooks\dotfiles-codex.exe' 'codex-hook' 'gist-guard'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1",
            r"& $('C:\Users\caf'+[char]0x00E9+'\.codex\hooks\dotfiles-codex.exe') 'codex-hook' 'gist-guard'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1",
            r"& $(if ($PSVersionTable.PSVersion.Major -lt 6) {'C:\Users\a`[1`]\.codex\hooks\dotfiles-codex.exe'} else {Microsoft.PowerShell.Management\Get-Item -LiteralPath 'C:\Users\a[1]\.codex\hooks\dotfiles-codex.exe'}) 'codex-hook' 'gist-guard'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1",
            r"& $(if ($PSVersionTable.PSVersion.Major -lt 6) {$('C:\Users\caf'+[char]0x00E9+'`[\.codex\hooks\dotfiles-codex.exe')} else {Microsoft.PowerShell.Management\Get-Item -LiteralPath $('C:\Users\caf'+[char]0x00E9+'[\.codex\hooks\dotfiles-codex.exe')}) 'codex-hook' 'gist-guard'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1",
        ] {
            assert!(is_managed_cmd(cmd), "{cmd}");
        }
        for cmd in [
            "my-custom",
            r#"cmd.exe /d /c "C:\tools\other.exe" codex-hook x"#,
            r"& 'C:\tools\other.exe' 'codex-hook' 'x'",
            r"& 'C:\tools\dotfiles-codex.exe' 'my-hook'",
            r"& $(Get-Item -LiteralPath 'C:\tools[1]\other.exe') 'codex-hook' 'x'",
            r"& $(if ($PSVersionTable.PSVersion.Major -lt 6) {'C:\t`[1`]\dotfiles-codex.exe'} else {Microsoft.PowerShell.Management\Get-Item -LiteralPath 'C:\t[1]\dotfiles-codex.exe'}) 'my-hook'",
            r"C:\tools\dotfiles-codex.exe codex-hook x",
        ] {
            assert!(!is_managed_cmd(cmd), "{cmd}");
        }
    }

    #[test]
    fn replaces_earlier_forms_and_keeps_user_entries() {
        let exe = Path::new(EXE);
        let moved = r"C:\Users\old\.codex\hooks\dotfiles-codex.exe";
        let moved_wild = r"C:\Users\old[1]\.codex\hooks\dotfiles-codex.exe";
        let earlier: [&dyn Fn(&str) -> String; 6] = [
            &|guard| format!("\"{EXE}\" codex-hook {guard}"),
            &|guard| format!("cmd.exe /d /c \"{EXE}\" codex-hook {guard}"),
            // プロファイルのパスが変わった今の形も、新しいパスで書き直す
            &|guard| hook_command(Path::new(moved), guard).unwrap(),
            // `[ ]` のあるパスの今の形 (winquote 0.1.1 の版で分けた形) も
            &|guard| hook_command(Path::new(moved_wild), guard).unwrap(),
            // まとめた形も
            &|guard| hook_command_all(Path::new(moved), &[guard, "lang-nudge"]).unwrap(),
            // winquote 0.1.0 が `[ ]` のあるパスに出していた形 (5.1 で exe が起きない) も
            &|guard| format!("& '{moved_wild}' 'codex-hook' '{guard}'{EXIT_SUFFIX}"),
        ];
        let user = serde_json::json!({
            "matcher": "Bash",
            "hooks": [{"type": "command", "command": "my-custom"}]
        });
        for form in earlier {
            let mut groups = vec![user.clone()];
            for (matcher, guard) in REGISTRATIONS {
                groups.push(serde_json::json!({
                    "matcher": matcher,
                    "hooks": [{"type": "command", "command": form(guard)}]
                }));
            }
            let before =
                OValue::parse(&serde_json::json!({"hooks": {"PreToolUse": groups}}).to_string())
                    .unwrap();
            let after = with_hooks(&before, exe, None, None).unwrap();
            let v = after.to_value();
            let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
            assert_eq!(pre[0], user);
            assert_eq!(pre[1..], grouped_wanted(exe).0);
            assert_ne!(before.to_value(), v);
            assert_eq!(with_hooks(&after, exe, None, None).unwrap().to_value(), v);
        }
    }

    #[test]
    fn hooks_at_a_wildcard_path_stay_and_move() {
        let wild = Path::new(r"C:\Users\a[1] b]\.codex\hooks\dotfiles-codex.exe");
        let first = with_hooks(&OValue::parse("{}").unwrap(), wild, None, None).unwrap();
        let v = first.to_value();
        let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(*pre, grouped_wanted(wild).0);
        for group in pre {
            let cmd = group["hooks"][0]["command"].as_str().unwrap();
            assert!(cmd.contains("-LiteralPath"), "{cmd}");
        }
        // 同じパスで打ち直しても変わらない
        assert_eq!(with_hooks(&first, wild, None, None).unwrap().to_value(), v);
        // 別のパスへは置き換わる (`[ ]` の形を残さない)
        let moved = with_hooks(&first, Path::new(EXE), None, None)
            .unwrap()
            .to_value();
        let pre = moved["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(*pre, grouped_wanted(Path::new(EXE)).0);
        assert!(!moved.to_string().contains("LiteralPath"), "{moved}");
    }

    #[test]
    fn step_backs_up_and_rejects_broken_json() {
        let t = TempDir::new("codex-hooks");
        let runner = t.write("runner.exe", "x");
        t.write("home/.codex/hooks/dotfiles-codex.exe", "x");
        let run = |mode: Mode| {
            let sys = FakeSys::new(|_| unreachable!()).with_exe(&runner);
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                sys: &sys,
                out: &mut out,
            };
            CodexHooks.run(&mut ctx, mode).remove(0)
        };
        assert_eq!(run(Mode::Check).kind, Kind::Missing);
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        assert_eq!(run(Mode::Check).kind, Kind::Ok);
        assert!(!t.path().join("state/codex-hooks/backup").exists());
        let text = std::fs::read_to_string(t.path().join("home/.codex/hooks.json")).unwrap();
        assert!(text.contains("'codex-hook'"), "{text}");
        assert!(text.contains("; if ($?) { exit 0 }"), "{text}");

        t.write("home/.codex/hooks.json", "{broken");
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Failed);
        assert_eq!(
            std::fs::read_to_string(t.path().join("home/.codex/hooks.json")).unwrap(),
            "{broken"
        );
    }
    const ASK: &str = r"C:\Users\a b\AppData\Local\Programs\ask-reason\ask-reason.exe";

    /// ask-reason の hook (ask-reason.exe の 'hook' 'codex') を、event・組の matcher・timeout と一緒に並べる
    fn ask_hooks(v: &serde_json::Value) -> Vec<(String, String, String, serde_json::Value)> {
        let mut found = Vec::new();
        for ev in ["PreToolUse", "PostToolUse"] {
            for g in v["hooks"][ev].as_array().into_iter().flatten() {
                for h in g["hooks"].as_array().into_iter().flatten() {
                    let cmd = h["command"].as_str().unwrap_or("");
                    if cmd.contains("'hook' 'codex'") {
                        found.push((
                            ev.to_string(),
                            g["matcher"].as_str().unwrap_or("").to_string(),
                            cmd.to_string(),
                            h["timeout"].clone(),
                        ));
                    }
                }
            }
        }
        found
    }

    fn ask_wanted(exe: &Path) -> Vec<(String, String, String, serde_json::Value)> {
        let cmd = ask_reason_command(exe).unwrap();
        vec![
            (
                "PreToolUse".to_string(),
                "Bash".to_string(),
                cmd.clone(),
                serde_json::json!(90),
            ),
            (
                "PostToolUse".to_string(),
                "Bash".to_string(),
                cmd,
                serde_json::json!(30),
            ),
        ]
    }

    #[test]
    fn ask_reason_command_is_powershell_call_with_exit_code() {
        let cmd = ask_reason_command(Path::new(ASK)).unwrap();
        assert_eq!(
            cmd,
            r"& 'C:\Users\a b\AppData\Local\Programs\ask-reason\ask-reason.exe' 'hook' 'codex'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1"
        );
        assert!(is_managed_cmd(&cmd), "{cmd}");
        for exe in [
            r"C:\Users\café\AppData\Local\Programs\ask-reason\ask-reason.exe",
            r"C:\Users\a[1]\AppData\Local\Programs\ask-reason\ask-reason.exe",
            r"C:\Users\café[\AppData\Local\Programs\ask-reason\ask-reason.exe",
        ] {
            let cmd = ask_reason_command(Path::new(exe)).unwrap();
            assert!(cmd.is_ascii(), "{cmd}");
            assert!(is_managed_cmd(&cmd), "{cmd}");
        }
        // ユーザーが自分で書いた ask-reason の hook (README の形の `ask-reason hook codex` など) には触らない
        assert!(!is_managed_cmd(r"ask-reason hook codex"));
        assert!(!is_managed_cmd(r"& 'C:\t\ask-reason.exe' hook codex"));
        let err = ask_reason_command(Path::new("C:\\a\0b\\ask-reason.exe")).unwrap_err();
        assert!(
            err.contains("winquote が断った") && err.contains("hook codex"),
            "{err}"
        );
    }

    #[test]
    fn places_moves_and_removes_the_ask_reason_hook() {
        let exe = Path::new(EXE);
        let before = OValue::parse(
            r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "my-custom"}]}], "PostToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "my-post"}]}]}}"#,
        )
        .unwrap();
        let after = with_hooks(&before, exe, Some(Path::new(OP)), Some(Path::new(ASK))).unwrap();
        let v = after.to_value();
        assert_eq!(ask_hooks(&v), ask_wanted(Path::new(ASK)), "{v}");
        // それぞれの末尾 (op-reason の hook・念押しの後ろ)。ユーザーの hook は先頭に残る
        let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
        let post = v["hooks"]["PostToolUse"].as_array().unwrap();
        let (want_pre, want_post) = grouped_wanted(exe);
        assert_eq!(pre.len(), 1 + want_pre.len() + 2, "{v}");
        assert_eq!(post.len(), 1 + want_post.len() + 1, "{v}");
        assert_eq!(pre[0]["hooks"][0]["command"], "my-custom");
        assert_eq!(post[0]["hooks"][0]["command"], "my-post");
        let ask_cmd = ask_reason_command(Path::new(ASK)).unwrap();
        assert_eq!(pre.last().unwrap()["hooks"][0]["command"], ask_cmd.as_str());
        assert_eq!(
            post.last().unwrap()["hooks"][0]["command"],
            ask_cmd.as_str()
        );
        assert_eq!(op_hooks(&v).len(), 1, "{v}");
        assert_eq!(
            with_hooks(&after, exe, Some(Path::new(OP)), Some(Path::new(ASK)))
                .unwrap()
                .to_value(),
            v
        );
        // 別の場所の ask-reason.exe へ移ると、前のものは差し替わって 1 件ずつのまま
        let moved = Path::new(r"D:\tools\ask-reason.exe");
        let v2 = with_hooks(&after, exe, None, Some(moved))
            .unwrap()
            .to_value();
        assert_eq!(ask_hooks(&v2), ask_wanted(moved), "{v2}");
        // 置かないホストでは外す (ユーザーの hook・guard・念押しは残る)
        let v3 = with_hooks(&after, exe, None, None).unwrap().to_value();
        assert!(ask_hooks(&v3).is_empty(), "{v3}");
        assert_eq!(v3, with_hooks(&before, exe, None, None).unwrap().to_value());
    }

    /// ask-reason を入れたホスト: ask-reason.exe が無ければ置かずに知らせ、--version に答えれば置いて /hooks で信頼し直すよう添える
    #[test]
    fn step_places_ask_reason_hook_only_when_the_exe_answers() {
        let t = TempDir::new("codex-hooks-ask");
        let runner = t.write("runner.exe", "x");
        t.write("home/.codex/hooks/dotfiles-codex.exe", "x");
        let run = |sys: &FakeSys, mode: Mode| {
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: crate::host::parse(
                    super::ask_reason_hook::test_support::HOST,
                    Path::new("h.toml"),
                    Groups::embedded().unwrap(),
                )
                .unwrap(),
                sys,
                out: &mut out,
            };
            CodexHooks.run(&mut ctx, mode).remove(0)
        };
        let read = || -> serde_json::Value {
            serde_json::from_str(
                &std::fs::read_to_string(t.path().join("home/.codex/hooks.json")).unwrap(),
            )
            .unwrap()
        };
        let o = run(
            &FakeSys::new(|_| unreachable!()),
            Mode::Apply { force: false },
        );
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(
            o.notes
                .iter()
                .any(|n| n.contains("ask-reason の hook を登録しない")),
            "{o:?}"
        );
        assert!(ask_hooks(&read()).is_empty());

        let exe = t.write("home/AppData/Local/Programs/ask-reason/ask-reason.exe", "x");
        let answers = FakeSys::new(super::ask_reason_hook::test_support::answer).with_exe(&runner);
        let o = run(&answers, Mode::Apply { force: false });
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(
            o.notes
                .iter()
                .any(|n| n.contains("ask-reason の hook は、Codex の /hooks で信頼すると動く")),
            "{o:?}"
        );
        assert_eq!(ask_hooks(&read()), ask_wanted(&exe));
        // 2 回目は書き換えないので、信頼し直しの知らせも出ない
        let o = run(&answers, Mode::Check);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(
            !o.notes.iter().any(|n| n.contains("Codex の /hooks")),
            "{o:?}"
        );
    }

    #[test]
    fn child_watch_command_is_powershell_call_with_exit_code() {
        let cmd = child_watch_command(Path::new(HUB)).unwrap();
        assert_eq!(
            cmd,
            r"& 'C:\Users\a b\AppData\Local\dotfiles\bin\pjp-hub.exe' 'child-watch' 'stop' '--agent' 'codex'; if ($?) { exit 0 }; if ($LASTEXITCODE) { exit $LASTEXITCODE }; exit 1"
        );
        assert!(is_managed_cmd(&cmd), "{cmd}");
        for exe in [
            r"C:\Users\café\AppData\Local\dotfiles\bin\pjp-hub.exe",
            r"C:\Users\a[1]\AppData\Local\dotfiles\bin\pjp-hub.exe",
            r"C:\Users\café[\AppData\Local\dotfiles\bin\pjp-hub.exe",
        ] {
            let cmd = child_watch_command(Path::new(exe)).unwrap();
            assert!(cmd.is_ascii(), "{cmd}");
            assert!(is_managed_cmd(&cmd), "{cmd}");
        }
        assert!(!is_managed_cmd("pjp hub child-watch stop --agent codex"));
    }
}
