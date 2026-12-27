//! agy-hooks (order 50): Windows の Antigravity (`agy`) の `%USERPROFILE%\.gemini\config\hooks.json` に、
//! runner が写した `dotfiles-agy.exe` (`agy-hook <名前>…`) の guard (`REGISTRATIONS`) と念押しの hook (nudge) を `dotfiles-*` トップレベルキーで
//! 部分管理する。Linux の `nix/scripts/bootstrap-agy-hooks.sh` に当たる。
//!
//! agy は合う hook を 1 本ずつ順に起こすので、キー `dotfiles-hooks` 1 つにまとめ、tool を 1 回使うたびに exe が 1 回だけ起きる形で登録する
//! (`super::hook_groups`。dotfiles-private の ADR 176)。キーの名前の順で dotfiles-ask-reason の後ろ、dotfiles-op-reason の前に流れる (guard は、
//! op-reason の hook が頭に理由を足す前のコマンドを見る。Linux と同じ)。まとめた登録を前の版の exe に渡すと、名前を 1 つしか受けず、どの守りも
//! 流れない。そこで口の exe がこの runner と同じ中身のときだけまとめ、違えば (agy-files がまだ写していない・写せなかった) 1 本ずつ登録して知らせる。
//!
//! 念押しは Windows の Claude Code に写したもののうち agy に場面のあるもの (`NUDGE_REGISTRATIONS`): PostToolUse に `agy-hook <名前>`
//! (pr-assignee-nudge・lang-nudge は matcher `run_command`、video-offer-nudge は `run_command|write_file|write_to_file`、run-through-nudge は
//! `read_file|view_file`。agy に Skill tool は無く、skill の SKILL.md をこの道具で読む。どれも文を会話ごとの控えに書く) を、PreInvocation に
//! `agy-hook nudge-inject` (控えを次のモデルの呼び出しの前に injectSteps で差し込む) を置く (agy の PostToolUse・PreToolUse には文脈に文を
//! 差し込む口が無い。`crate::hooks::agy`)。superpowers の skill は手順 agy-superpowers が配る。
//!
//! 既存のユーザー定義キーと順序は `ojson` で保持し、古い `dotfiles-*` キーは掃除する。
//! 変更があるときだけ前の中身を `%LOCALAPPDATA%\dotfiles\state\agy-hooks\backup\` へ退避してから原子的に書き換える。
//!
//! op-reason の SSH の理由の hook (`op-reason.exe --hook agy`。0.10.0 から。`super::op_reason_hook`) も、SSH の中継を使うホストでだけ
//! キー `dotfiles-op-reason` に置く (matcher `run_command`、`<op-reason.exe> --hook agy`、timeout 10)。理由の無いコマンドの頭に agy の
//! コマンドの要約を理由として付け、ssh が見えるコマンドに理由が無ければ止め、hc exec に `--env` で理由を渡す。Linux の
//! bootstrap-agy-hooks.sh に当たる。agy は `cmd /c` で command を流し、二重引用符を含められない (guard と同じ) ので、op-reason.exe の
//! パスも引用符を付けずに書く (空白などがあれば 8.3 の短いパスか hooks.json からの相対パス。`resolve_hook_exe`。op-reason の README の
//! 引用符で囲んだ形は使わない)。どちらにもできなければ置かずに締めの行に知らせる。中継を使わないホストでは置かない (上の掃除で外れる)。
//!
//! ask-reason の hook (`ask-reason.exe hook agy`。`super::ask_reason_hook`) も、ask-reason を入れたホスト (`[tools] windowsAskReason`) で
//! ask-reason.exe が起きるときだけ、キー `dotfiles-ask-reason` の PreToolUse (timeout 90) と PostToolUse (timeout 30) に置く (matcher
//! `run_command`、`<ask-reason.exe> hook agy`。op-reason と同じく引用符を付けず、空白などがあれば 8.3 の短いパス。取れなければ置かずに締めの行に
//! 知らせる)。Linux の bootstrap-agy-hooks.sh に当たる。agy は hook をキーの名前の順に流すので、dotfiles の guard と dotfiles-op-reason より
//! 前に流れる: ask-reason は、op-reason の hook が頭に理由を足す前のコマンドを見る (ask-reason は「続ける」の後に OPREASON_ の変数だけを頭に
//! 足して打ち直された同じコマンドに、前の窓を引き継がせる。その照合は、書き換える前のコマンドを先に見た前提で組まれている)。

use super::agy_files::{hook_exe, is_safe_unquoted_cmd_path, resolve_hook_exe};
use super::ask_reason_hook;
use super::claude_accounts::BIN_DIR_REL;
use super::claude_hook::{ENTRY_TIMEOUT_SECS, exe_is_current};
use super::hook_groups;
use super::op_reason_hook;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::ojson::OValue;
use crate::report::Kind;
use std::path::{Path, PathBuf};

/// バックアップの保持数
const BACKUPS: usize = 10;

/// まとめた登録のキー (Linux の bootstrap-agy-hooks.sh と同じ)
pub const HOOKS_KEY: &str = "dotfiles-hooks";

/// 登録する guard: `(1 本ずつ登録するときのキー, matcher, guard 名)`。キーは `dotfiles-<guard 名>`
pub const REGISTRATIONS: &[(&str, &str, &str)] = &[
    (
        "dotfiles-docs-guard",
        "write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content",
        "docs-guard",
    ),
    ("dotfiles-xref-guard", "run_command", "xref-guard"),
    (
        "dotfiles-gist-guard",
        "run_command|mcp_.*[Gg]ist.*|.*gist.*",
        "gist-guard",
    ),
    (
        "dotfiles-install-iac-guard",
        "run_command",
        "install-iac-guard",
    ),
    ("dotfiles-op-guard", "run_command", "op-guard"),
    (
        "dotfiles-public-vocab-guard",
        "run_command",
        "public-vocab-guard",
    ),
    ("dotfiles-ref-review-gate", "run_command", "ref-review-gate"),
];

/// 念押しの hook: `(1 本ずつ登録するときのキー, PostToolUse の matcher, hook 名)`
pub const NUDGE_REGISTRATIONS: &[(&str, &str, &str)] = &[
    (
        "dotfiles-pr-assignee-nudge",
        "run_command",
        "pr-assignee-nudge",
    ),
    (
        "dotfiles-video-offer-nudge",
        "run_command|write_file|write_to_file",
        "video-offer-nudge",
    ),
    ("dotfiles-lang-nudge", "run_command", "lang-nudge"),
    (
        "dotfiles-run-through-nudge",
        "read_file|view_file",
        "run-through-nudge",
    ),
];

/// 念押しの控えを差し込む PreInvocation の hook の、1 本ずつ登録するときのキー
pub const INJECT_KEY: &str = "dotfiles-nudge-inject";

// dotfiles-ref.LINT.IfChange(compact-guard-key)
/// 長大コンテキスト早期警告・反復ブレーキ (PreInvocation) とハブ自動 `/compact` (Stop) の hook キー
pub const COMPACT_GUARD_KEY: &str = "dotfiles-compact-guard";
/// compact-guard の hook timeout (秒。同期実行の安全上限)
pub const COMPACT_GUARD_TIMEOUT_SECS: u64 = 10;
// dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-agy-hooks.sh:compact-guard-key)

// dotfiles-ref.LINT.IfChange(child-watch-key)
/// agy ハブ向けの子完了通知取りこぼし防止 (Stop 時のハブ側切り離し裏監視起動) の hook キー
pub const CHILD_WATCH_KEY: &str = "dotfiles-child-watch";
/// child-watch の hook timeout (秒。同期実行の安全上限)
pub const CHILD_WATCH_TIMEOUT_SECS: u64 = 10;
// dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-agy-hooks.sh:child-watch-key)

/// 手順 `pjp-tools` が置く `pjp-hub.exe` (`%LOCALAPPDATA%\dotfiles\bin\pjp-hub.exe`)
pub fn pjp_hub_exe(ctx: &Ctx) -> PathBuf {
    join_segments(&ctx.roots.local_app_data, BIN_DIR_REL).join("pjp-hub.exe")
}

/// compact-guard の hook の command (`<pjp-hub.exe> compact-guard <subcommand>`。引用符を付けない)。
pub fn compact_guard_command(exe: &Path, sub: &str) -> Result<String, String> {
    if !is_safe_unquoted_cmd_path(exe) {
        return Err(format!(
            "hooks.json の command に空白や cmd 特殊文字を含むパスはそのまま書けない: {}",
            exe.display()
        ));
    }
    Ok(format!("{} compact-guard {sub}", exe.display()))
}

/// child-watch の hook の command (`<pjp-hub.exe> child-watch <subcommand>`。引用符を付けない)。
pub fn child_watch_command(exe: &Path, sub: &str) -> Result<String, String> {
    if !is_safe_unquoted_cmd_path(exe) {
        return Err(format!(
            "hooks.json の command に空白や cmd 特殊文字を含むパスはそのまま書けない: {}",
            exe.display()
        ));
    }
    Ok(format!("{} child-watch {sub}", exe.display()))
}

/// op-reason の SSH の理由の hook のキー (dotfiles-* の名前空間。キーの名前の順で dotfiles-hooks の後ろに流れる)
pub const OP_REASON_KEY: &str = "dotfiles-op-reason";

/// op-reason の SSH の理由の hook の command (`<op-reason.exe> --hook agy`。`hook_command` と同じく引用符を付けない)。空白や cmd の特殊な
/// 字を含むパスはそのまま書けないので `Err` (呼ぶ側が `resolve_hook_exe` で短いパスか相対パスにしてから渡す)
pub fn op_reason_command(exe: &Path) -> Result<String, String> {
    if !is_safe_unquoted_cmd_path(exe) {
        return Err(format!(
            "hooks.json の command に空白や cmd 特殊文字を含むパスはそのまま書けない: {}",
            exe.display()
        ));
    }
    Ok(format!("{} --hook agy", exe.display()))
}

// dotfiles-ref.LINT.IfChange(ask-reason-key)
/// ask-reason の hook のキー (dotfiles-* の名前空間。キーの名前の順で dotfiles の guard と dotfiles-op-reason より前に流れる)
pub const ASK_REASON_KEY: &str = "dotfiles-ask-reason";
/// ask-reason の hook の組の matcher (agy のシェルのコマンドの tool)
pub const ASK_REASON_MATCHER: &str = "run_command";
// dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-agy-hooks.sh:ask-reason-key)

/// ask-reason の hook の command (`<ask-reason.exe> hook agy`。`hook_command` と同じく引用符を付けない)。空白や cmd の特殊な字を含むパスは
/// そのまま書けないので `Err` (呼ぶ側が `resolve_hook_exe` で短いパスにしてから渡す)
pub fn ask_reason_command(exe: &Path) -> Result<String, String> {
    if !is_safe_unquoted_cmd_path(exe) {
        return Err(format!(
            "hooks.json の command に空白や cmd 特殊文字を含むパスはそのまま書けない: {}",
            exe.display()
        ));
    }
    Ok(format!("{} hook agy", exe.display()))
}

/// hooks.json の置き場
pub fn path(ctx: &Ctx) -> PathBuf {
    ctx.roots
        .user_profile
        .join(".gemini")
        .join("config")
        .join("hooks.json")
}

/// Go 製 `agy` の `exec.Command("cmd", "/c", command)` で安全に実行できる hook コマンド文字列を組み立てる。
/// Go の `syscall.EscapeArg` は `"` を `\"` へエスケープして `cmd.exe` がコマンドを認識できなくなるため、
/// 二重引用符を付けずに組み立てる。空白や cmd 特殊文字を含むパスはそのまま書かず `Err` を返す。`guard` は hook の名前 (2 つ以上なら空白で並べる)
pub fn hook_command(exe: &Path, guard: &str) -> Result<String, String> {
    if !is_safe_unquoted_cmd_path(exe) {
        return Err(format!(
            "hooks.json の command に空白や cmd 特殊文字を含むパスはそのまま書けない: {}",
            exe.display()
        ));
    }
    Ok(format!("{} agy-hook {guard}", exe.display()))
}

/// hooks.json を読み、object であることを検証する。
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

/// `dotfiles-*` 以外のキーと順序を保持し、guard と念押しの `dotfiles-*` エントリ (と、`op` があれば op-reason の hook、`ask` が
/// あれば ask-reason の hook) を反映した JSON を返す。
/// `op` は置く op-reason の hook の op-reason.exe、`ask` は置く ask-reason の hook の ask-reason.exe (どちらも引用符なしで書けるパス。None
/// なら置かない)。`grouped` なら guard と念押しをキー `HOOKS_KEY` 1 つにまとめ、でなければ 1 本ずつのキーにする
pub fn with_hooks(
    before: &OValue,
    exe: &Path,
    pjp_hub: &Path,
    op: Option<&Path>,
    ask: Option<&Path>,
    grouped: bool,
) -> Result<OValue, String> {
    let OValue::Object(entries) = before else {
        return Err("object でない (中身が {…} でない)".to_string());
    };
    let mut out: Vec<(String, OValue)> = entries
        .iter()
        .filter(|(k, _)| !k.starts_with("dotfiles-"))
        .cloned()
        .collect();
    let one_by_one = |list: &'static [(&str, &str, &str)]| if grouped { &[] } else { list };
    for (key, matcher, guard) in one_by_one(REGISTRATIONS) {
        let cmd = hook_command(exe, guard)?;
        let hook = OValue::Object(vec![
            ("type".to_string(), OValue::String("command".to_string())),
            ("command".to_string(), OValue::String(cmd)),
        ]);
        let group = OValue::Object(vec![
            (
                "matcher".to_string(),
                OValue::String((*matcher).to_string()),
            ),
            ("hooks".to_string(), OValue::Array(vec![hook])),
        ]);
        let body = OValue::Object(vec![("PreToolUse".to_string(), OValue::Array(vec![group]))]);
        out.push(((*key).to_string(), body));
    }
    for (key, matcher, nudge) in one_by_one(NUDGE_REGISTRATIONS) {
        let hook = OValue::Object(vec![
            ("type".to_string(), OValue::String("command".to_string())),
            (
                "command".to_string(),
                OValue::String(hook_command(exe, nudge)?),
            ),
        ]);
        let group = OValue::Object(vec![
            (
                "matcher".to_string(),
                OValue::String((*matcher).to_string()),
            ),
            ("hooks".to_string(), OValue::Array(vec![hook])),
        ]);
        let body = OValue::Object(vec![(
            "PostToolUse".to_string(),
            OValue::Array(vec![group]),
        )]);
        out.push(((*key).to_string(), body));
    }
    // PreInvocation は matcher の組を持たない (handler を直に並べる)
    let inject = OValue::Object(vec![
        ("type".to_string(), OValue::String("command".to_string())),
        (
            "command".to_string(),
            OValue::String(hook_command(exe, crate::hooks::agy::INJECT)?),
        ),
    ]);
    let inject = ("PreInvocation".to_string(), OValue::Array(vec![inject]));
    if grouped {
        out.push((
            HOOKS_KEY.to_string(),
            OValue::Object(vec![
                ("PreToolUse".to_string(), groups(exe, REGISTRATIONS)?),
                ("PostToolUse".to_string(), groups(exe, NUDGE_REGISTRATIONS)?),
                inject,
            ]),
        ));
    } else {
        out.push((INJECT_KEY.to_string(), OValue::Object(vec![inject])));
    }
    // compact-guard: PreInvocation (全会話警告・反復ブレーキ) と Stop (ハブ自動 /compact)
    let compact_pre = OValue::Object(vec![
        ("type".to_string(), OValue::String("command".to_string())),
        (
            "command".to_string(),
            OValue::String(compact_guard_command(pjp_hub, "pre-invocation")?),
        ),
        (
            "timeout".to_string(),
            OValue::Number(COMPACT_GUARD_TIMEOUT_SECS.into()),
        ),
    ]);
    let compact_stop = OValue::Object(vec![
        ("type".to_string(), OValue::String("command".to_string())),
        (
            "command".to_string(),
            OValue::String(compact_guard_command(pjp_hub, "stop")?),
        ),
        (
            "timeout".to_string(),
            OValue::Number(COMPACT_GUARD_TIMEOUT_SECS.into()),
        ),
    ]);
    out.push((
        COMPACT_GUARD_KEY.to_string(),
        OValue::Object(vec![
            (
                "PreInvocation".to_string(),
                OValue::Array(vec![compact_pre]),
            ),
            ("Stop".to_string(), OValue::Array(vec![compact_stop])),
        ]),
    ));
    // child-watch: Stop (ハブ側切り離し裏監視起動によるリモート子完了通知取りこぼし防止)
    let child_watch_stop = OValue::Object(vec![
        ("type".to_string(), OValue::String("command".to_string())),
        (
            "command".to_string(),
            OValue::String(child_watch_command(pjp_hub, "stop")?),
        ),
        (
            "timeout".to_string(),
            OValue::Number(CHILD_WATCH_TIMEOUT_SECS.into()),
        ),
    ]);
    out.push((
        CHILD_WATCH_KEY.to_string(),
        OValue::Object(vec![(
            "Stop".to_string(),
            OValue::Array(vec![child_watch_stop]),
        )]),
    ));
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
        let group = OValue::Object(vec![
            (
                "matcher".to_string(),
                OValue::String("run_command".to_string()),
            ),
            ("hooks".to_string(), OValue::Array(vec![hook])),
        ]);
        let body = OValue::Object(vec![("PreToolUse".to_string(), OValue::Array(vec![group]))]);
        out.push((OP_REASON_KEY.to_string(), body));
    }
    if let Some(ask_exe) = ask {
        let command = ask_reason_command(ask_exe)?;
        let group = |timeout: u64| {
            OValue::Array(vec![OValue::Object(vec![
                (
                    "matcher".to_string(),
                    OValue::String(ASK_REASON_MATCHER.to_string()),
                ),
                (
                    "hooks".to_string(),
                    OValue::Array(vec![OValue::Object(vec![
                        ("type".to_string(), OValue::String("command".to_string())),
                        ("command".to_string(), OValue::String(command.clone())),
                        ("timeout".to_string(), OValue::Number(timeout.into())),
                    ])]),
                ),
            ])])
        };
        out.push((
            ASK_REASON_KEY.to_string(),
            OValue::Object(vec![
                (
                    "PreToolUse".to_string(),
                    group(ask_reason_hook::PRE_TIMEOUT_SECS),
                ),
                (
                    "PostToolUse".to_string(),
                    group(ask_reason_hook::POST_TIMEOUT_SECS),
                ),
            ]),
        ));
    }
    Ok(OValue::Object(out))
}

/// 登録の表 `list` の matcher と hook の名前を、1 本ずつ登録したときに agy が流す順 (キーの名前の順) に並べる (止めるわけは最初の 1 つが返るので、
/// 順が変わると返す文が変わる)
fn by_name(list: &[(&str, &'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
    let mut rows: Vec<_> = list.iter().map(|(_, m, name)| (*m, *name)).collect();
    rows.sort_by_key(|(_, name)| *name);
    rows
}

/// `list` をまとめた登録の組の並び。2 つ以上を流す組には、検査 1 つの時間切れより長い timeout を付ける (agy の既定は 30 秒で、切れると
/// guard が全部外れて通る)
fn groups(exe: &Path, list: &[(&str, &'static str, &'static str)]) -> Result<OValue, String> {
    let groups = hook_groups::grouped(&by_name(list)).into_iter().map(|g| {
        let mut hook = vec![
            ("type".to_string(), OValue::String("command".to_string())),
            (
                "command".to_string(),
                OValue::String(hook_command(exe, &g.names.join(" "))?),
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
    });
    Ok(OValue::Array(groups.collect::<Result<_, String>>()?))
}

pub struct AgyHooks;

impl Step for AgyHooks {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "agy-hooks",
            order: 50,
            title: "Antigravity (agy) の ~/.gemini/config/hooks.json の dotfiles-* キーへ guard と念押しの hook を登録する",
            gate: Gate::Tool("windowsAgy"),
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
        let hooks_dir = p.parent().unwrap_or(Path::new(""));
        let resolved_exe = match resolve_hook_exe(hooks_dir, &exe, ctx.sys) {
            Ok(v) => v,
            Err(why) => {
                ctx.say(format!("!! {shown}: {why}"));
                return vec![Outcome::new(Kind::Failed, format!("{shown}: {why}"))];
            }
        };
        // op-reason の hook (中継を使うホストだけ)。引用符なしで書けるパスにできなければ置かずに知らせる
        let mut op_note = None;
        let op_exe = op_reason_hook::wanted(ctx);
        let resolved_op = match &op_exe {
            None => None,
            Some(op) => match resolve_hook_exe(hooks_dir, op, ctx.sys) {
                Ok(v) => Some(v),
                Err(why) => {
                    op_note = Some(format!("op-reason の SSH の理由の hook を置かない: {why}"));
                    None
                }
            },
        };
        // ask-reason の hook (ask-reason を入れたホストで ask-reason.exe が起きるときだけ)。引用符なしで書けるパスにできなければ置かずに知らせる
        let ask = ask_reason_hook::wanted(ctx);
        let mut ask_note = ask.note();
        let resolved_ask = match ask.exe() {
            None => None,
            Some(a) => match resolve_hook_exe(hooks_dir, a, ctx.sys) {
                Ok(v) => Some(v),
                Err(why) => {
                    ask_note = Some(format!(
                        "ask-reason の hook を置かない (前に置いたものは外す): {why}"
                    ));
                    None
                }
            },
        };
        let pjp_hub = pjp_hub_exe(ctx);
        // 空白入りホームかつ 8.3 短縮不可時は PATH 上の pjp-hub.exe (pjp-tools がユーザー PATH へ追加) へフォールバック
        let resolved_pjp_hub = resolve_hook_exe(hooks_dir, &pjp_hub, ctx.sys)
            .unwrap_or_else(|_| PathBuf::from("pjp-hub.exe"));
        // 口の exe が前の版のままなら 1 本ずつ (この file の頭)。書かない check と dry-run は、同じ apply の中で agy-files が写した後に落ち着く、
        // まとめた形と比べる
        let current = exe_is_current(ctx, &exe);
        let after = match with_hooks(
            &before,
            &resolved_exe,
            &resolved_pjp_hub,
            resolved_op.as_deref(),
            resolved_ask.as_deref(),
            current || !mode.writes(),
        ) {
            Ok(v) => v,
            Err(why) => {
                ctx.say(format!("!! {shown}: {why}"));
                return vec![Outcome::new(Kind::Failed, format!("{shown}: {why}"))];
            }
        };
        let mut o = if existed && before.to_value() == after.to_value() {
            ctx.say(format!("登録済みです: {shown} の dotfiles-* フック"));
            Outcome::new(Kind::Ok, "hooks.json の dotfiles-* フックは登録済み")
        } else {
            let kind = if existed { Kind::Fix } else { Kind::Missing };
            match mode {
                Mode::Check => {
                    ctx.say(format!("dotfiles-* フックを書く (apply で): {shown}"));
                    Outcome::new(
                        kind,
                        "hooks.json の dotfiles-* フックが無い・違う → apply で書く",
                    )
                }
                Mode::DryRun { .. } => {
                    ctx.say(format!("[dry-run] dotfiles-* フックを書く: {shown}"));
                    Outcome::new(kind, "[dry-run] hooks.json の dotfiles-* フックを書く")
                }
                Mode::Apply { .. } => {
                    if existed {
                        let dir = ctx.state_dir.join("agy-hooks").join("backup");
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
                            ctx.say(format!("登録しました: {shown} の dotfiles-* フック"));
                            Outcome::new(Kind::Ok, "hooks.json の dotfiles-* フックを書いた")
                        }
                        Err(e) => Outcome::new(Kind::Failed, format!("{shown} を書けない ({e})")),
                    }
                }
            }
        };
        if !exe.is_file() {
            o = o.note(format!(
                "hook の口 {} が無い。agy-files の手順が写す (dotfiles apply)",
                exe.display()
            ));
        } else if !current {
            let how = if mode.writes() {
                "hook を 1 本ずつ登録した。agy-files の手順が写した後に流れ直して、1 つにまとめる"
            } else {
                "agy-files の手順が写した後に、hook を 1 つにまとめて登録する"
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
        if let Some(note) = op_note {
            o = o.note(note);
        }
        if let Some(note) = ask_note {
            o = o.note(note);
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
        &["ask-reason", "agy-files"]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 登録する guard と念押しの名前は口 (hooks::agy) が受ける名前と同じで、1 本ずつのキーは dotfiles-<名前>
    //! - まとめた形: キー dotfiles-hooks 1 つに、PreToolUse・PostToolUse の tool ごとに 1 件だけが当たる組 (hook の名前はキーの名前の順。2 つ以上なら
    //!   timeout 付き) と、PreInvocation の `agy-hook nudge-inject` を、二重引用符なしで書く。2 回目は登録済みでバックアップを作らない
    //! - 道具ごとに流す hook とその順は、Linux の入口の表 (agy-hooks.sh) と同じ
    //! - 口の exe がこの runner と同じ中身のときだけまとめ、違えば 1 本ずつ登録して知らせ、流し直させる。どちらの形からも、もう一方の形へ移れる
    //! - ユーザー定義キーと順序を維持し、古い dotfiles-* キーや旧引用符付き形式を差し替え、変更時にバックアップを作成する
    //! - 空白入りホームでは 8.3 短縮パスを使い、8.3 取得不可時は hooks\dotfiles-agy.exe 相対パスへフォールバックする
    //! - 壊れた JSON は上書きせず Failed になる
    //! - Windows 上で Go の exec.Command("cmd", "/c", cmd) 相当 (引数エスケープ付き) で hook コマンド (通常パス・相対パス・8.3 短縮パス) が実行でき、旧二重引用符形式が失敗することを再現できる
    //! - op-reason の SSH の理由の hook: 中継を使うホストでは dotfiles-op-reason に run_command の `<op-reason.exe> --hook agy` (引用符なし・
    //!   timeout 10) を guard の後ろに置き (2 回目は同じ)、中継を使わないホストでは外す。空白のあるパスは 8.3 の短いパスにし、それも取れなければ
    //!   置かずに締めの行に知らせる (guard は置く)。置き場所に op-reason.exe が無ければ知らせる
    //! - ask-reason の hook: 置くと dotfiles-ask-reason に run_command の `<ask-reason.exe> hook agy` (引用符なし) を PreToolUse (timeout 90) と
    //!   PostToolUse (timeout 30) で置き (2 回目は同じ)、置かないときは外す。キーの名前の順で dotfiles の guard と dotfiles-op-reason より前に
    //!   流れる。空白や cmd の特殊な字を含むパスはそのまま書けない。ask-reason を入れたホストでも ask-reason.exe が無ければ置かずに知らせ、
    //!   --version に答えれば置く。空白のあるホームで 8.3 の短いパスが取れなければ、ask-reason の hook は置かずに知らせる (guard は置く)

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir};

    /// まとめた形の `super::with_hooks`
    fn with_hooks(
        before: &OValue,
        exe: &Path,
        pjp_hub: &Path,
        op: Option<&Path>,
        ask: Option<&Path>,
    ) -> Result<OValue, String> {
        super::with_hooks(before, exe, pjp_hub, op, ask, true)
    }

    /// 登録する名前と、口 (`hooks::agy`) が受ける名前が同じ (口は知らない名前を黙って通すので、食い違うと guard が効かない)。キーは
    /// `dotfiles-<名前>`
    #[test]
    fn registered_names_are_what_the_adapter_takes() {
        let guards: Vec<&str> = REGISTRATIONS.iter().map(|r| r.2).collect();
        let mut want = crate::hooks::agy::NAMES.to_vec();
        let mut got = guards.clone();
        want.sort_unstable();
        got.sort_unstable();
        assert_eq!(got, want);
        let mut nudges: Vec<&str> = NUDGE_REGISTRATIONS.iter().map(|r| r.2).collect();
        let mut want = crate::hooks::agy::NUDGES.to_vec();
        nudges.sort_unstable();
        want.sort_unstable();
        assert_eq!(nudges, want);
        for (key, _, name) in REGISTRATIONS.iter().chain(NUDGE_REGISTRATIONS) {
            assert_eq!(*key, format!("dotfiles-{name}"));
        }
    }

    #[test]
    fn manages_dotfiles_keys_and_preserves_user_keys() {
        let before = OValue::parse(
            r#"{
  "z-user": {"PreToolUse": []},
  "dotfiles-obsolete": {"PreToolUse": []},
  "a-user": {"PostToolUse": []}
}"#,
        )
        .unwrap();
        let exe = Path::new(r"C:\Users\alice\.gemini\config\hooks\dotfiles-agy.exe");
        let pjp_hub = Path::new(r"C:\Users\alice\AppData\Local\dotfiles\bin\pjp-hub.exe");
        let after = with_hooks(&before, exe, pjp_hub, None, None).unwrap();
        let pretty = after.to_pretty();
        assert!(pretty.find("\"z-user\"").unwrap() < pretty.find("\"a-user\"").unwrap());
        assert!(pretty.find("\"a-user\"").unwrap() < pretty.find("\"dotfiles-hooks\"").unwrap());
        let v = after.to_value();
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            [
                "a-user",
                CHILD_WATCH_KEY,
                COMPACT_GUARD_KEY,
                HOOKS_KEY,
                "z-user"
            ]
        );
        let hook = |names: &str| {
            serde_json::json!({"type": "command", "command":
                format!(r"C:\Users\alice\.gemini\config\hooks\dotfiles-agy.exe agy-hook {names}")})
        };
        let many = |names: &str| {
            let mut h = hook(names);
            h["timeout"] = serde_json::json!(ENTRY_TIMEOUT_SECS);
            h
        };
        assert_eq!(
            v[HOOKS_KEY],
            serde_json::json!({
                "PreToolUse": [
                    {"matcher": "write_file|edit_file|write_to_file|replace_file_content|multi_replace_file_content", "hooks": [hook("docs-guard")]},
                    {"matcher": "run_command", "hooks": [many("gist-guard install-iac-guard op-guard public-vocab-guard ref-review-gate xref-guard")]},
                    {"matcher": "mcp_.*[Gg]ist.*|.*gist.*", "hooks": [hook("gist-guard")]}
                ],
                "PostToolUse": [
                    {"matcher": "run_command", "hooks": [many("lang-nudge pr-assignee-nudge video-offer-nudge")]},
                    {"matcher": "read_file|view_file", "hooks": [hook("run-through-nudge")]},
                    {"matcher": "write_file|write_to_file", "hooks": [hook("video-offer-nudge")]}
                ],
                "PreInvocation": [hook("nudge-inject")]
            })
        );
        assert_eq!(
            with_hooks(&after, exe, pjp_hub, None, None)
                .unwrap()
                .to_value(),
            v
        );

        assert_eq!(
            v[COMPACT_GUARD_KEY],
            serde_json::json!({
                "PreInvocation": [{"type": "command", "command": r"C:\Users\alice\AppData\Local\dotfiles\bin\pjp-hub.exe compact-guard pre-invocation", "timeout": 10}],
                "Stop": [{"type": "command", "command": r"C:\Users\alice\AppData\Local\dotfiles\bin\pjp-hub.exe compact-guard stop", "timeout": 10}]
            })
        );
        assert_eq!(
            v[CHILD_WATCH_KEY],
            serde_json::json!({
                "Stop": [{"type": "command", "command": r"C:\Users\alice\AppData\Local\dotfiles\bin\pjp-hub.exe child-watch stop", "timeout": 10}]
            })
        );

        // 空白や cmd 特殊文字を含むパスはそのまま書けない
        assert!(
            hook_command(
                Path::new(r"C:\Users\John Doe\.gemini\config\hooks\dotfiles-agy.exe"),
                "docs-guard"
            )
            .is_err()
        );
        assert!(hook_command(Path::new(r"C:\Users\a&b\dotfiles-agy.exe"), "docs-guard").is_err());
    }

    /// 道具ごとに流す hook とその順が、Linux の入口の表と同じ (片方の OS にしか無い hook を除く)
    #[test]
    fn groups_follow_linux() {
        for (arm, tool, list) in [
            ("PreToolUse:Bash", "run_command", REGISTRATIONS),
            (
                "PreToolUse:Write | PreToolUse:Edit",
                "write_to_file",
                REGISTRATIONS,
            ),
            ("PreToolUse:*", ".*gist.*", REGISTRATIONS),
            ("PostToolUse:Bash", "run_command", NUDGE_REGISTRATIONS),
            ("PostToolUse:Write", "write_file", NUDGE_REGISTRATIONS),
            ("PostToolUse:Write", "write_to_file", NUDGE_REGISTRATIONS),
            ("PostToolUse:Skill", "read_file", NUDGE_REGISTRATIONS),
        ] {
            assert_eq!(
                hook_groups::linux::ours(&by_name(list), tool),
                hook_groups::linux::names("agy", arm),
                "{arm}"
            );
        }
    }

    #[test]
    fn single_keys_turn_into_the_grouped_one_and_back() {
        let exe = Path::new(r"C:\h\dotfiles-agy.exe");
        let hub = Path::new(r"C:\b\pjp-hub.exe");
        let form = |from: &OValue, grouped: bool| {
            super::with_hooks(from, exe, hub, None, None, grouped).unwrap()
        };
        let empty = OValue::parse("{}").unwrap();
        let (single, grouped) = (form(&empty, false), form(&empty, true));
        let v = single.to_value();
        for (key, matcher, name) in REGISTRATIONS {
            assert_eq!(
                v[key],
                serde_json::json!({"PreToolUse": [{"matcher": matcher, "hooks": [{"type": "command", "command": hook_command(exe, name).unwrap()}]}]})
            );
        }
        for (key, matcher, name) in NUDGE_REGISTRATIONS {
            assert_eq!(
                v[key],
                serde_json::json!({"PostToolUse": [{"matcher": matcher, "hooks": [{"type": "command", "command": hook_command(exe, name).unwrap()}]}]})
            );
        }
        assert_eq!(
            v[INJECT_KEY],
            serde_json::json!({"PreInvocation": [{"type": "command", "command": hook_command(exe, "nudge-inject").unwrap()}]})
        );
        assert!(v.get(HOOKS_KEY).is_none(), "{v}");
        assert_eq!(form(&single, true).to_value(), grouped.to_value());
        assert_eq!(form(&grouped, false).to_value(), v);
    }

    #[test]
    fn groups_only_when_the_hook_exe_is_current() {
        let t = TempDir::new("agy-hooks-exe");
        let runner = t.write("runner.exe", "new");
        t.write("home/AppData/Local/dotfiles/bin/pjp-hub.exe", "x");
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
        for (have, grouped) in [("old", false), ("new", true), ("old", false)] {
            t.write("home/.gemini/config/hooks/dotfiles-agy.exe", have);
            let o = AgyHooks
                .run(&mut ctx, Mode::Apply { force: false })
                .remove(0);
            assert_eq!(o.kind, Kind::Ok, "{o:?}");
            assert_eq!(o.notes.is_empty(), grouped, "{o:?}");
            // 知らせがあれば、agy-files の後にもう一度流す
            let again = AgyHooks.apply_decision(&ctx, false, std::slice::from_ref(&o));
            assert_eq!(matches!(again, ApplyDecision::Run), !grouped);
            let text =
                std::fs::read_to_string(t.path().join("home/.gemini/config/hooks.json")).unwrap();
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(v.get(HOOKS_KEY).is_some(), grouped, "{text}");
            assert_eq!(v.get("dotfiles-docs-guard").is_some(), !grouped, "{text}");
            // 書かないときは、agy-files が写した後に変わることを出す (「登録した」とは言わない)
            for mode in [Mode::Check, Mode::DryRun { force: false }] {
                let o = AgyHooks.run(&mut ctx, mode).remove(0);
                assert_eq!(o.kind == Kind::Ok, grouped, "{o:?}");
                assert!(!o.notes.iter().any(|n| n.contains("登録した")), "{o:?}");
            }
        }
    }

    #[test]
    fn places_and_removes_the_op_reason_hook() {
        let exe = Path::new(r"C:\Users\alice\.gemini\config\hooks\dotfiles-agy.exe");
        let pjp_hub = Path::new(r"C:\Users\alice\AppData\Local\dotfiles\bin\pjp-hub.exe");
        let op = Path::new(r"C:\Users\alice\AppData\Local\Programs\op-reason\op-reason.exe");
        let before = OValue::parse(r#"{"z-user": {"PreToolUse": []}}"#).unwrap();
        let after = with_hooks(&before, exe, pjp_hub, Some(op), None).unwrap();
        let v = after.to_value();
        assert_eq!(
            v[OP_REASON_KEY],
            serde_json::json!({"PreToolUse": [{"matcher": "run_command", "hooks": [{"type": "command", "command": r"C:\Users\alice\AppData\Local\Programs\op-reason\op-reason.exe --hook agy", "timeout": 10}]}]})
        );
        // キーの順 (to_value は名前の順に並べ直すので、OValue の並びで見る): ユーザーのキー → guard → dotfiles-op-reason
        let OValue::Object(entries) = &after else {
            panic!("object でない")
        };
        assert_eq!(entries.first().map(|(k, _)| k.as_str()), Some("z-user"));
        assert_eq!(entries.last().map(|(k, _)| k.as_str()), Some(OP_REASON_KEY));
        assert_eq!(
            with_hooks(&after, exe, pjp_hub, Some(op), None)
                .unwrap()
                .to_value(),
            v
        );
        // 中継を使わないホストでは外す
        let removed = with_hooks(&after, exe, pjp_hub, None, None)
            .unwrap()
            .to_value();
        assert!(removed.get(OP_REASON_KEY).is_none(), "{removed}");
        assert_eq!(
            removed,
            with_hooks(&before, exe, pjp_hub, None, None)
                .unwrap()
                .to_value()
        );
        // 空白や cmd 特殊文字を含むパスはそのまま書けない
        assert!(op_reason_command(Path::new(r"C:\Users\John Doe\op-reason.exe")).is_err());
        assert!(
            with_hooks(
                &before,
                exe,
                pjp_hub,
                Some(Path::new(r"C:\a&b\op-reason.exe")),
                None
            )
            .is_err()
        );
    }

    /// 中継を使うホスト: dotfiles-op-reason を置き、op-reason.exe が無ければ知らせる。空白のあるホームで 8.3 の短いパスが取れなければ、
    /// op-reason の hook は置かずに知らせる (guard は相対パスで置く)
    #[test]
    fn step_places_op_reason_hook_on_relay_hosts() {
        let host = || {
            crate::host::parse(
                "[tools]\nonePassword = true\nopReasonSshRelay = true\npjpPrivateRepos = true\nwindowsGh = true\n",
                Path::new("h.toml"),
                Groups::embedded().unwrap(),
            )
            .unwrap()
        };
        let t = TempDir::new("agy-hooks-op");
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("dotfiles"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host: host(),
            sys: &sys,
            out: &mut out,
        };
        let o = AgyHooks
            .run(&mut ctx, Mode::Apply { force: false })
            .remove(0);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains("op-reason.exe")), "{o:?}");
        let text =
            std::fs::read_to_string(t.path().join("home/.gemini/config/hooks.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let op = op_reason_hook::exe(&ctx);
        assert_eq!(
            v[OP_REASON_KEY]["PreToolUse"][0]["hooks"][0]["command"],
            format!("{} --hook agy", op.display())
        );

        let spaced = TempDir::new("agy-hooks-op-spaced");
        let spaced_home = spaced.path().join("John Doe");
        std::fs::create_dir_all(&spaced_home).unwrap();
        let sys = FakeSys::new(|_| RunResult {
            exit: Exit::Code(1),
            output: vec![],
        })
        .with_program("pwsh", "pwsh");
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: spaced.path().join("dotfiles"),
            roots: Roots::from_home(&spaced_home),
            state_dir: spaced.path().join("state"),
            host: host(),
            sys: &sys,
            out: &mut out,
        };
        let o = AgyHooks
            .run(&mut ctx, Mode::Apply { force: false })
            .remove(0);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(
            o.notes
                .iter()
                .any(|n| n.contains("op-reason の SSH の理由の hook を置かない")),
            "{o:?}"
        );
        let text = std::fs::read_to_string(spaced_home.join(".gemini/config/hooks.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(v.get(OP_REASON_KEY).is_none(), "{text}");
        assert!(v.get("dotfiles-docs-guard").is_some(), "{text}");
    }

    #[test]
    fn step_backs_up_and_rejects_broken_json() {
        let t = TempDir::new("agy-hooks");
        let runner = t.write("runner.exe", "x");
        t.write("home/.gemini/config/hooks/dotfiles-agy.exe", "x");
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
            AgyHooks.run(&mut ctx, mode).remove(0)
        };
        assert_eq!(run(Mode::Check).kind, Kind::Missing);
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        assert_eq!(run(Mode::Check).kind, Kind::Ok);
        assert!(!t.path().join("state/agy-hooks/backup").exists());

        // 旧形式 (1 本ずつ・二重引用符付き) は Check で Fix になり、Apply で引用符なしのまとめた形へ差し替えられバックアップされる
        let hooks_path = t.path().join("home/.gemini/config/hooks.json");
        std::fs::write(
            &hooks_path,
            "{\n  \"dotfiles-docs-guard\": {\n    \"PreToolUse\": [{\"matcher\": \"write_file\", \"hooks\": [{\"type\": \"command\", \"command\": \"\\\"C:\\\\Users\\\\polle\\\\.gemini\\\\config\\\\hooks\\\\dotfiles-agy.exe\\\" agy-hook docs-guard\"}]}]\n  }\n}\n",
        )
        .unwrap();
        assert_eq!(run(Mode::Check).kind, Kind::Fix);
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Ok);
        let upgraded: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&hooks_path).unwrap()).unwrap();
        assert!(upgraded.get("dotfiles-docs-guard").is_none(), "{upgraded}");
        let cmd = upgraded[HOOKS_KEY]["PreToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        assert!(
            cmd.ends_with("dotfiles-agy.exe agy-hook docs-guard"),
            "{cmd}"
        );
        assert!(!cmd.contains('"'), "{cmd}");
        assert_eq!(
            std::fs::read_dir(t.path().join("state/agy-hooks/backup"))
                .unwrap()
                .count(),
            1
        );

        // 壊れた JSON は失敗して上書きしない
        t.write("home/.gemini/config/hooks.json", "{broken");
        assert_eq!(run(Mode::Apply { force: false }).kind, Kind::Failed);
        assert_eq!(
            std::fs::read_to_string(t.path().join("home/.gemini/config/hooks.json")).unwrap(),
            "{broken"
        );
    }

    #[test]
    fn falls_back_to_relative_hook_path_when_spaced_home_has_no_short_path() {
        let t = TempDir::new("agy-hooks-spaced");
        let spaced_home = t.path().join("John Doe");
        std::fs::create_dir_all(&spaced_home).unwrap();
        let sys = FakeSys::new(|_| RunResult {
            exit: Exit::Code(1),
            output: vec![],
        })
        .with_program("pwsh", "pwsh");
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("dotfiles"),
            roots: Roots::from_home(&spaced_home),
            state_dir: t.path().join("state"),
            host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            sys: &sys,
            out: &mut out,
        };
        assert_eq!(
            AgyHooks
                .run(&mut ctx, Mode::Apply { force: false })
                .remove(0)
                .kind,
            Kind::Ok
        );
        let text = std::fs::read_to_string(spaced_home.join(".gemini/config/hooks.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            v["dotfiles-docs-guard"]["PreToolUse"][0]["hooks"][0]["command"],
            r"hooks\dotfiles-agy.exe agy-hook docs-guard"
        );
        assert_eq!(
            v[COMPACT_GUARD_KEY]["PreInvocation"][0]["command"],
            "pjp-hub.exe compact-guard pre-invocation"
        );
        assert_eq!(
            v[COMPACT_GUARD_KEY]["Stop"][0]["command"],
            "pjp-hub.exe compact-guard stop"
        );
        assert_eq!(
            v[CHILD_WATCH_KEY]["Stop"][0]["command"],
            "pjp-hub.exe child-watch stop"
        );
    }

    /// Windows 上で Go の `exec.Command("cmd", "/c", command)` 相当 (引数エスケープあり) を実 `cmd` で検証する:
    /// - 旧二重引用符形式は `\"` へエスケープされて失敗する (障害再現)
    /// - 通常パス・空白入り親配下の相対パス (`hooks\dotfiles-agy.cmd`)・解決済みパスが
    ///   `Command::args(["/d", "/c", &cmd])` と Go `EscapeArg` 厳密再現の両方で成功する
    #[cfg(windows)]
    #[test]
    fn cmd_c_executes_hook_command_with_go_escape() {
        use super::super::agy_files::go_escape_arg;
        use crate::process::RealSys;
        use std::os::windows::process::CommandExt;

        let t = TempDir::new("agy-hooks-cmd-c");
        let plain_dir = t.path().join("plain");
        std::fs::create_dir_all(&plain_dir).unwrap();
        let bat = plain_dir.join("dotfiles-agy.cmd");
        std::fs::write(&bat, "@echo off\r\necho %1:%2\r\n").unwrap();

        // 障害再現: 二重引用符付き旧形式は Go の syscall.EscapeArg で \" に化けて失敗する
        let legacy = format!("\"{}\" agy-hook docs-guard", bat.display());
        let legacy_out = std::process::Command::new("cmd")
            .raw_arg(format!("/d /c {}", go_escape_arg(&legacy)))
            .output()
            .unwrap();
        assert!(
            !legacy_out.status.success(),
            "旧引用符形式が Go EscapeArg 経由で失敗するはず: {legacy_out:?}"
        );

        // 通常パス: 引数エスケープ付き args 渡しと Go EscapeArg 厳密再現の両方で成功
        let resolved_plain = resolve_hook_exe(&plain_dir, &bat, &RealSys).unwrap();
        let plain_cmd = hook_command(&resolved_plain, "docs-guard").unwrap();
        for out in [
            std::process::Command::new("cmd")
                .args(["/d", "/c", &plain_cmd])
                .output()
                .unwrap(),
            std::process::Command::new("cmd")
                .raw_arg(format!("/d /c {}", go_escape_arg(&plain_cmd)))
                .output()
                .unwrap(),
        ] {
            assert!(out.status.success(), "{plain_cmd} -> {out:?}");
            assert_eq!(
                String::from_utf8_lossy(&out.stdout).trim(),
                "agy-hook:docs-guard"
            );
        }

        // 空白入り親ディレクトリ (hooks.json の cwd 仕様): 相対パスおよび resolve_hook_exe 結果が両方成功
        let spaced_cfg = t.path().join("dir with space");
        let hooks_sub = spaced_cfg.join("hooks");
        std::fs::create_dir_all(&hooks_sub).unwrap();
        let spaced_bat = hooks_sub.join("dotfiles-agy.cmd");
        std::fs::write(&spaced_bat, "@echo off\r\necho %1:%2\r\n").unwrap();

        let rel_cmd = hook_command(Path::new(r"hooks\dotfiles-agy.cmd"), "docs-guard").unwrap();
        let resolved_spaced = resolve_hook_exe(&spaced_cfg, &spaced_bat, &RealSys).unwrap();
        let resolved_cmd = hook_command(&resolved_spaced, "docs-guard").unwrap();
        for cmd_str in [rel_cmd, resolved_cmd] {
            for out in [
                std::process::Command::new("cmd")
                    .current_dir(&spaced_cfg)
                    .args(["/d", "/c", &cmd_str])
                    .output()
                    .unwrap(),
                std::process::Command::new("cmd")
                    .current_dir(&spaced_cfg)
                    .raw_arg(format!("/d /c {}", go_escape_arg(&cmd_str)))
                    .output()
                    .unwrap(),
            ] {
                assert!(out.status.success(), "{cmd_str} -> {out:?}");
                assert_eq!(
                    String::from_utf8_lossy(&out.stdout).trim(),
                    "agy-hook:docs-guard"
                );
            }
        }
    }
    #[test]
    fn places_and_removes_the_ask_reason_hook() {
        let exe = Path::new(r"C:\Users\alice\.gemini\config\hooks\dotfiles-agy.exe");
        let pjp_hub = Path::new(r"C:\Users\alice\AppData\Local\dotfiles\bin\pjp-hub.exe");
        let op = Path::new(r"C:\Users\alice\AppData\Local\Programs\op-reason\op-reason.exe");
        let ask = Path::new(r"C:\Users\alice\AppData\Local\Programs\ask-reason\ask-reason.exe");
        let before = OValue::parse(r#"{"z-user": {"PreToolUse": []}}"#).unwrap();
        let after = with_hooks(&before, exe, pjp_hub, Some(op), Some(ask)).unwrap();
        let v = after.to_value();
        let cmd = r"C:\Users\alice\AppData\Local\Programs\ask-reason\ask-reason.exe hook agy";
        assert_eq!(
            v[ASK_REASON_KEY],
            serde_json::json!({
                "PreToolUse": [{"matcher": "run_command", "hooks": [{"type": "command", "command": cmd, "timeout": 90}]}],
                "PostToolUse": [{"matcher": "run_command", "hooks": [{"type": "command", "command": cmd, "timeout": 30}]}]
            })
        );
        assert!(v.get(OP_REASON_KEY).is_some(), "{v}");
        // agy はキーの名前の順に流す: ask-reason → guard と念押し → op-reason
        let OValue::Object(entries) = &after else {
            panic!("object でない")
        };
        let mut names: Vec<&str> = entries
            .iter()
            .map(|(k, _)| k.as_str())
            .filter(|k| k.starts_with("dotfiles-"))
            .collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                ASK_REASON_KEY,
                CHILD_WATCH_KEY,
                COMPACT_GUARD_KEY,
                HOOKS_KEY,
                OP_REASON_KEY
            ]
        );
        assert_eq!(
            with_hooks(&after, exe, pjp_hub, Some(op), Some(ask))
                .unwrap()
                .to_value(),
            v
        );
        // 置かないホストでは外す
        let removed = with_hooks(&after, exe, pjp_hub, Some(op), None)
            .unwrap()
            .to_value();
        assert!(removed.get(ASK_REASON_KEY).is_none(), "{removed}");
        assert_eq!(
            removed,
            with_hooks(&before, exe, pjp_hub, Some(op), None)
                .unwrap()
                .to_value()
        );
        // 空白や cmd 特殊文字を含むパスはそのまま書けない
        assert!(ask_reason_command(Path::new(r"C:\Users\John Doe\ask-reason.exe")).is_err());
        assert!(
            with_hooks(
                &before,
                exe,
                pjp_hub,
                None,
                Some(Path::new(r"C:\a&b\ask-reason.exe"))
            )
            .is_err()
        );
    }

    /// ask-reason を入れたホスト: ask-reason.exe が無ければ置かずに知らせ、--version に答えれば置く。空白のあるホームで 8.3 の短いパスが
    /// 取れなければ、ask-reason の hook は置かずに知らせる (guard は相対パスで置く)
    #[test]
    fn step_places_ask_reason_hook_only_when_the_exe_answers() {
        let host = || {
            crate::host::parse(
                super::ask_reason_hook::test_support::HOST,
                Path::new("h.toml"),
                Groups::embedded().unwrap(),
            )
            .unwrap()
        };
        let t = TempDir::new("agy-hooks-ask");
        let run = |home: &Path, sys: &FakeSys| {
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(home),
                state_dir: t.path().join("state"),
                host: host(),
                sys,
                out: &mut out,
            };
            AgyHooks
                .run(&mut ctx, Mode::Apply { force: false })
                .remove(0)
        };
        let read = |home: &Path| -> serde_json::Value {
            serde_json::from_str(
                &std::fs::read_to_string(home.join(".gemini/config/hooks.json")).unwrap(),
            )
            .unwrap()
        };
        let home = t.path().join("home");
        let o = run(&home, &FakeSys::new(|_| unreachable!()));
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(
            o.notes
                .iter()
                .any(|n| n.contains("ask-reason の hook を登録しない")),
            "{o:?}"
        );
        assert!(read(&home).get(ASK_REASON_KEY).is_none());

        let exe = t.write("home/AppData/Local/Programs/ask-reason/ask-reason.exe", "x");
        let o = run(
            &home,
            &FakeSys::new(super::ask_reason_hook::test_support::answer),
        );
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(!o.notes.iter().any(|n| n.contains("ask-reason")), "{o:?}");
        assert_eq!(
            read(&home)[ASK_REASON_KEY]["PreToolUse"][0]["hooks"][0]["command"],
            format!("{} hook agy", exe.display())
        );

        // 空白のあるホームで 8.3 の短いパスが取れない (pwsh が 1 で返る)
        let spaced_home = t.path().join("John Doe");
        let spaced_exe = spaced_home.join("AppData/Local/Programs/ask-reason/ask-reason.exe");
        std::fs::create_dir_all(spaced_exe.parent().unwrap()).unwrap();
        std::fs::write(&spaced_exe, "x").unwrap();
        let sys = FakeSys::new(|spec| {
            if spec.program.ends_with(super::ask_reason_hook::EXE_NAME) {
                super::ask_reason_hook::test_support::answer(spec)
            } else {
                RunResult {
                    exit: Exit::Code(1),
                    output: vec![],
                }
            }
        })
        .with_program("pwsh", "pwsh");
        let o = run(&spaced_home, &sys);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(
            o.notes
                .iter()
                .any(|n| n.contains("ask-reason の hook を置かない")),
            "{o:?}"
        );
        let v = read(&spaced_home);
        assert!(v.get(ASK_REASON_KEY).is_none(), "{v}");
        assert!(v.get("dotfiles-docs-guard").is_some(), "{v}");
    }
}
