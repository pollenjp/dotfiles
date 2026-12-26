//! claude-hook (order 50): Windows の Claude Code の settings.json の `hooks` に、runner が写した hook の口 (`%USERPROFILE%\.claude\hooks\
//! dotfiles-claude.exe`。claude-files が写す) を登録する。Linux の `nix/scripts/bootstrap-claude-hook.sh` に当たる。
//!
//! Windows に入れる hook は、Linux の hook のうち Rust に写したもの (`crate::hooks`) だけ。どれを入れ、どれを入れないかとわけは
//! dotfiles-private の docs/adr/065_win_claude_config_* と win/README.md の「Claude Code の設定」。
//!
//! 登録は exec form (`command` に exe のパス、`args` に引数。shell を通さない。Claude Code 2.1.139 から)。shell form にすると、Git Bash が
//! 見つからない Windows では PowerShell が command を読み、PreToolUse の hook の失敗が tool を止めうる。exec form は exe を直に起こすので、
//! どちらの shell にも頼らない。
//!
//! 同じ event・matcher・if の hook は 1 件にまとめ、args に名前を並べる (`claude-hook xref-guard gist-guard …`。1 回の起動でまとめて流す。
//! `crate::hooks::entry`。dotfiles-private の ADR 174)。まとめた登録を前の版の exe に渡すと、名前を 1 つしか受けず、どの守りも流れない。そこで
//! 口の exe がこの runner と同じ中身のときだけまとめ、違えば (claude-files がまだ写していない・写せなかった) 1 本ずつ登録して知らせる。
//!
//! Linux と同じく、同じ event・matcher・if・command (と args) の組が既にあれば足さない。Linux と違い、この手順の口 (command の名前が
//! `dotfiles-claude.exe`) の登録で、今は入れない組 (前の版で入れた hook・別の場所の exe) は外す (この手順が持つ口なので)。ほかの hook と
//! キーの順は残す。
//!
//! op-reason の SSH の理由の hook (`op-reason.exe --hook claude`。0.10.0 から。`super::op_reason_hook`) も、SSH の中継を使うホストでだけ
//! PreToolUse の matcher `Bash|PowerShell` に exec form で 1 件置く ({type, command: op-reason.exe のフルパス, args: [--hook, claude],
//! timeout: 10, onFailure: continue})。Linux の bootstrap-claude-hook.sh の sync_op_reason_hook に当たる (Linux は matcher Bash で、
//! onFailure を書かない)。前に置いた op-reason の hook (command の名前が op-reason.exe で args が --hook claude の組。別の場所の exe も) は、
//! 今の形でなければ外し、中継を使わないホストでは外す。onFailure を continue にするのは、op-reason.exe が起きない (Smart App Control に
//! 止められた・まだ入っていない) ときに tool を止めないため (exec form では既定も止めないが、op-reason の README の Windows の形に合わせる。
//! Claude Code 2.1.295 から)。
//!
//! ask-reason の hook (`ask-reason.exe hook claude`。`super::ask_reason_hook`) は、ask-reason を入れたホスト (`[tools] windowsAskReason`) で
//! ask-reason.exe が起きるときだけ、PreToolUse・PostToolUse・PostToolUseFailure の matcher `Bash|PowerShell` に exec form で 1 件ずつ置く
//! (PreToolUse は {type, command: ask-reason.exe のフルパス, args: [hook, claude], timeout: 90, onFailure: block}、Post の 2 つは timeout 30)。
//! Linux の bootstrap-claude-hook.sh の sync_ask_reason_hook に当たる (Linux は matcher Bash)。PreToolUse を onFailure block にするのは、
//! 窓が答えを待つ間に hook が落ちる・時間切れになったとき、コマンドを通さないため (ask-reason の README の「Hooks」)。そのため起きない
//! ask-reason.exe を登録すると全部の shell のコマンドが止まるので、起きなければ置かず、前に置いたもの (command の名前が ask-reason.exe で
//! args が hook claude の組。別の場所の exe も) も外す。今の形でないものも外して置き直す。op-reason の hook と並べて置く (どれも event の
//! 末尾の組。Claude Code は合う hook を並べて流すので、並びは効かない)。

use super::agy_hooks::pjp_hub_exe;
use super::ask_reason_hook;
use super::claude_settings::{self, HOOK_EXE, hook_exe};
use super::op_reason_hook;
use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::Ctx;
use crate::ojson::OValue;
use crate::report::Kind;

/// 登録する組 (event・matcher (空なら付けない)・if (空なら付けない)・hook の名前)。Linux で同じ hook を流す組 (bootstrap-claude-hook.sh の `register` の
/// 行と、入口 bash-hooks.sh の並び) と同じ形。settings.json には、同じ event・matcher・if の組を 1 件にまとめて書く (`wanted`)
///
/// Windows では PowerShell の tool が主の shell になり、Bash だけの matcher の hook は走らない (Claude Code の hooks の docs)。そこでコマンドを読む
/// hook は PowerShell も読む: Linux の matcher が Bash だけのもの (guard・lang-nudge・ntn-auth-nudge) は matcher を `Bash|PowerShell` にし、if で絞る hook は
/// 1 つの if が 1 つの tool しか名指せないので、PowerShell の組を別に足す (dotfiles-private の docs/adr/067_win_hook_guards_*。試験
/// `powershell_is_registered_with_bash` が確かめる)
pub const REGISTRATIONS: &[(&str, &str, &str, &str)] = &[
    (
        "PreToolUse",
        "Write|Edit|MultiEdit|NotebookEdit",
        "",
        "docs-guard",
    ),
    ("PostToolUse", "Skill", "", "run-through-nudge"),
    (
        "PostToolUse",
        "Bash",
        "Bash(gh pr create *)",
        "pr-assignee-nudge",
    ),
    (
        "PostToolUseFailure",
        "Bash",
        "Bash(gh pr create *)",
        "pr-assignee-nudge",
    ),
    (
        "PostToolUse",
        "PowerShell",
        "PowerShell(gh pr create *)",
        "pr-assignee-nudge",
    ),
    (
        "PostToolUseFailure",
        "PowerShell",
        "PowerShell(gh pr create *)",
        "pr-assignee-nudge",
    ),
    ("PreToolUse", "Bash|PowerShell", "", "xref-guard"),
    ("PreToolUse", "Bash|PowerShell", "", "gist-guard"),
    ("PreToolUse", "mcp__.*[Gg]ist.*", "", "gist-guard"),
    ("PreToolUse", "Bash|PowerShell", "", "install-iac-guard"),
    ("PreToolUse", "Bash|PowerShell", "", "public-vocab-guard"),
    (
        "PostToolUse",
        "Bash",
        "Bash(gh pr create *)",
        "video-offer-nudge",
    ),
    ("PostToolUse", "Write", "", "video-offer-nudge"),
    (
        "PostToolUse",
        "PowerShell",
        "PowerShell(gh pr create *)",
        "video-offer-nudge",
    ),
    ("PreToolUse", "Bash|PowerShell", "", "lang-nudge"),
    ("PreToolUse", "Bash|PowerShell", "", "ntn-auth-nudge"),
    ("PostToolUse", "Bash|PowerShell", "", "ntn-auth-nudge"),
    (
        "PostToolUseFailure",
        "Bash|PowerShell",
        "",
        "ntn-auth-nudge",
    ),
    // repo の ref-review の skill の pr_gate (Go) の写し (Linux は repo の .claude/settings.json が起こす。hooks::WINDOWS_ONLY)
    ("PreToolUse", "Bash|PowerShell", "", "ref-review-gate"),
    // op・op.exe の直打ちを止める Windows の guard (Linux の op-reason-guard.sh の「打つ前」に当たる。hooks::WINDOWS_ONLY)
    ("PreToolUse", "Bash|PowerShell", "", "op-guard"),
];

/// Linux の組の形に戻す (matcher の `Bash|PowerShell` は `Bash`。PowerShell だけの組 (if の PowerShell(…)) は None)。Linux の
/// bootstrap-claude-hook.sh と突き合わせるため (Linux に bash の版の無い hook (`hooks::WINDOWS_ONLY`) は突き合わせない)
pub fn linux_form(matcher: &str, cond: &str) -> Option<(String, String)> {
    if matcher == "PowerShell" {
        return None;
    }
    let m = if matcher == "Bash|PowerShell" {
        "Bash"
    } else {
        matcher
    };
    Some((m.to_string(), cond.to_string()))
}

pub struct ClaudeHook;

impl Step for ClaudeHook {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "claude-hook",
            order: 50,
            title: "Claude Code の settings.json の hooks に、runner が写した hook の口 (dotfiles-claude.exe) を登録する",
            gate: Gate::Tool("windowsClaudeCode"),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let path = claude_settings::path(ctx);
        let (before, existed) = match claude_settings::load(&path) {
            Ok(v) => v,
            Err(e) => {
                ctx.say(format!("!! {e}"));
                return vec![Outcome::new(Kind::Failed, e)];
            }
        };
        let exe = hook_exe(ctx);
        let pjp_hub = pjp_hub_exe(ctx);
        let pjp_hub_cmd = pjp_hub.to_string_lossy().into_owned();
        let op_exe = op_reason_hook::wanted(ctx);
        let op_cmd = op_exe.as_ref().map(|p| p.to_string_lossy().into_owned());
        let ask = ask_reason_hook::wanted(ctx);
        let ask_cmd = ask.exe().map(|p| p.to_string_lossy().into_owned());
        let ask_mine = ask_reason_hook::exe(ctx).to_string_lossy().into_owned();
        let ask_hooks = match ask {
            ask_reason_hook::Wanted::Off => AskHooks::Off { mine: &ask_mine },
            _ => AskHooks::On {
                want: ask_cmd.as_deref(),
            },
        };
        // 口の exe が前の版のままなら 1 本ずつ (この file の頭)。書かない check と dry-run は、同じ apply の中で claude-files が写した後に落ち着く、
        // まとめた形と比べる
        let current = exe_is_current(ctx, &exe);
        let after = match with_entries(
            &before,
            &exe.to_string_lossy(),
            &pjp_hub_cmd,
            &wanted(current || !mode.writes()),
            op_cmd.as_deref(),
            ask_hooks,
        ) {
            Ok(v) => v,
            Err(why) => {
                ctx.say(format!("!! {}: {why}", path.display()));
                return vec![Outcome::new(
                    Kind::Failed,
                    format!("{}: {why} → 手で直す", path.display()),
                )];
            }
        };
        let mut o = claude_settings::apply_change(
            ctx,
            mode,
            &path,
            (&before, existed),
            &after,
            "hooks",
            "Claude Code を起動し直すと効く",
        );
        if !exe.is_file() {
            o = o.note(format!(
                "hook の口 {} が無い。claude-files の手順が写す (dotfiles apply)",
                exe.display()
            ));
        } else if !current {
            let how = if mode.writes() {
                "hook を 1 本ずつ登録した。claude-files の手順が写した後に流れ直して、1 件にまとめる"
            } else {
                "claude-files の手順が写した後に、hook を 1 件にまとめて登録する"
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
        if let Some(op) = op_exe.filter(|p| !p.is_file()) {
            o = o.note(op_reason_hook::missing_note(&op));
        }
        if let Some(n) = ask.note() {
            o = o.note(n);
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
        &["ask-reason", "claude-files"]
    }
}

/// 口の exe が、この runner の exe と同じ中身か (claude-files が写した後か)
pub(super) fn exe_is_current(ctx: &Ctx, exe: &std::path::Path) -> bool {
    let Some(own) = ctx.sys.current_exe() else {
        return false;
    };
    matches!((std::fs::read(own), std::fs::read(exe)), (Ok(a), Ok(b)) if a == b)
}

// dotfiles-ref.LINT.IfChange(claude-child-watch)
/// `~/h` ハブ向け子完了通知監視 (`pjp-hub.exe child-watch stop --agent claude`) の timeout (秒)
pub const CHILD_WATCH_TIMEOUT_SECS: u64 = 10;
// dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-claude-hook.sh:claude-child-watch)

/// child-watch を置く event
pub const CHILD_WATCH_EVENT: &str = "Stop";

/// child-watch の hook に渡す引数
pub const CHILD_WATCH_ARGS: &[&str] = &["child-watch", "stop", "--agent", "claude"];

const PJP_HUB_EXE_NAME: &str = "pjp-hub.exe";

fn child_watch_args_val() -> OValue {
    OValue::Array(
        CHILD_WATCH_ARGS
            .iter()
            .map(|a| OValue::String((*a).to_string()))
            .collect(),
    )
}

/// child-watch の hook の登録の 1 件 (`{type, command, args, timeout, onFailure}`)
fn child_watch_entry(exe: &str) -> OValue {
    OValue::Object(vec![
        ("type".to_string(), OValue::String("command".to_string())),
        ("command".to_string(), OValue::String(exe.to_string())),
        ("args".to_string(), child_watch_args_val()),
        (
            "timeout".to_string(),
            OValue::Number(CHILD_WATCH_TIMEOUT_SECS.into()),
        ),
        (
            "onFailure".to_string(),
            OValue::String("continue".to_string()),
        ),
    ])
}

/// child-watch の hook の登録か (command の名前が pjp-hub.exe で args の先頭が `["child-watch", "stop"]`)
fn is_child_watch(h: &OValue) -> bool {
    let command = str_of(h, "command");
    let name = command.rsplit(['/', '\\']).next().unwrap_or(command);
    if !name.eq_ignore_ascii_case(PJP_HUB_EXE_NAME) {
        return false;
    }
    matches!(
        h.get("args"),
        Some(OValue::Array(args))
            if matches!(args.first(), Some(OValue::String(s)) if s == "child-watch")
                && matches!(args.get(1), Some(OValue::String(s)) if s == "stop")
    )
}

fn is_wanted_child_watch(event: &str, matcher: &str, h: &OValue, pjp_hub: &str) -> bool {
    event == CHILD_WATCH_EVENT && matcher.is_empty() && *h == child_watch_entry(pjp_hub)
}

/// op-reason の SSH の理由の hook の組の matcher (コマンドを読むほかの hook と同じく、PowerShell の tool も読む。Linux は Bash)
pub const OP_REASON_MATCHER: &str = "Bash|PowerShell";

/// op-reason の hook に渡す引数 (`--hook claude`)
fn op_reason_args() -> OValue {
    OValue::Array(vec![
        OValue::String("--hook".to_string()),
        OValue::String("claude".to_string()),
    ])
}

/// op-reason の hook の登録の 1 件 (`{type, command, args, timeout, onFailure}`)
fn op_reason_entry(exe: &str) -> OValue {
    OValue::Object(vec![
        ("type".to_string(), OValue::String("command".to_string())),
        ("command".to_string(), OValue::String(exe.to_string())),
        ("args".to_string(), op_reason_args()),
        (
            "timeout".to_string(),
            OValue::Number(op_reason_hook::TIMEOUT_SECS.into()),
        ),
        (
            "onFailure".to_string(),
            OValue::String("continue".to_string()),
        ),
    ])
}

/// op-reason の hook の登録か (command の名前が op-reason.exe で、args が `--hook claude`。別の場所の exe も)
fn is_op_reason(h: &OValue) -> bool {
    let command = str_of(h, "command");
    let name = command.rsplit(['/', '\\']).next().unwrap_or(command);
    name.eq_ignore_ascii_case(op_reason_hook::EXE_NAME) && h.get("args") == Some(&op_reason_args())
}

/// この組 (`event` の `matcher` の組) の hook `h` が、置きたい op-reason の hook そのものか
fn is_wanted_op_reason(event: &str, matcher: &str, h: &OValue, op: Option<&str>) -> bool {
    op.is_some_and(|exe| {
        event == "PreToolUse" && matcher == OP_REASON_MATCHER && *h == op_reason_entry(exe)
    })
}

/// ask-reason の hook の組の matcher (コマンドを読むほかの hook と同じく、PowerShell の tool も読む。Linux は Bash)
pub const ASK_REASON_MATCHER: &str = "Bash|PowerShell";

/// ask-reason の hook を置く event (コマンドの前と後。0 以外で終わったコマンドの後は PostToolUseFailure にだけ来るので、後は 2 つ)
pub const ASK_REASON_EVENTS: &[&str] = &["PreToolUse", "PostToolUse", "PostToolUseFailure"];

/// ask-reason の hook に渡す引数 (`hook claude`)
fn ask_reason_args() -> OValue {
    OValue::Array(vec![
        OValue::String("hook".to_string()),
        OValue::String("claude".to_string()),
    ])
}

/// ask-reason の hook の登録の 1 件 (`{type, command, args, timeout}`。PreToolUse は `onFailure: block` も)
fn ask_reason_entry(event: &str, exe: &str) -> OValue {
    let pre = event == "PreToolUse";
    let timeout = if pre {
        ask_reason_hook::PRE_TIMEOUT_SECS
    } else {
        ask_reason_hook::POST_TIMEOUT_SECS
    };
    let mut e = vec![
        ("type".to_string(), OValue::String("command".to_string())),
        ("command".to_string(), OValue::String(exe.to_string())),
        ("args".to_string(), ask_reason_args()),
        ("timeout".to_string(), OValue::Number(timeout.into())),
    ];
    if pre {
        e.push(("onFailure".to_string(), OValue::String("block".to_string())));
    }
    OValue::Object(e)
}

/// ask-reason の hook の登録か (command の名前が ask-reason.exe で、args が `hook claude`。別の場所の exe も)
fn is_ask_reason(h: &OValue) -> bool {
    let command = str_of(h, "command");
    let name = command.rsplit(['/', '\\']).next().unwrap_or(command);
    name.eq_ignore_ascii_case(ask_reason_hook::EXE_NAME)
        && h.get("args") == Some(&ask_reason_args())
}

/// この組 (`event` の `matcher` の組) の hook `h` が、置きたい ask-reason の hook そのものか
fn is_wanted_ask_reason(event: &str, matcher: &str, h: &OValue, ask: Option<&str>) -> bool {
    ask.is_some_and(|exe| {
        ASK_REASON_EVENTS.contains(&event)
            && matcher == ASK_REASON_MATCHER
            && *h == ask_reason_entry(event, exe)
    })
}

/// ask-reason の hook の揃え方 (`with_hooks` の引数)
#[derive(Clone, Copy, Debug)]
enum AskHooks<'a> {
    /// switch が off: dotfiles が置いた hook (command が既定の置き場所の exe `mine`) だけを外す。手で登録したもの (別の場所の exe・PATH の
    /// ask-reason) は残す
    Off { mine: &'a str },
    /// switch が on: ask-reason の hook (手で登録した形も) を、`want` があればその 1 つに置き直し、無ければ (exe が答えない) 外す
    On { want: Option<&'a str> },
}

impl<'a> AskHooks<'a> {
    /// 置く ask-reason.exe (on で exe が答えるときだけ)
    fn want(self) -> Option<&'a str> {
        match self {
            AskHooks::Off { .. } => None,
            AskHooks::On { want } => want,
        }
    }

    /// ask-reason の hook `h` を揃える相手にするか (off なら command が既定の置き場所の exe のものだけ)
    fn manages(self, h: &OValue) -> bool {
        match self {
            AskHooks::Off { mine } => same_path(str_of(h, "command"), mine),
            AskHooks::On { .. } => true,
        }
    }
}

/// Windows のパスとして同じか (大文字と小文字、区切りの `/` と `\` を区別しない)
fn same_path(a: &str, b: &str) -> bool {
    a.replace('/', "\\")
        .eq_ignore_ascii_case(&b.replace('/', "\\"))
}

/// command の名前が hook の口か (この手順の登録か。別の場所の口も)。
fn is_ours(command: &str) -> bool {
    let name = command.rsplit(['/', '\\']).next().unwrap_or(command);
    name.eq_ignore_ascii_case(HOOK_EXE)
}

/// まとめた登録の timeout (秒)。Claude Code の既定と同じ値を書いておく。検査 1 つの時間切れ (`hooks::entry::CHECK_LIMIT`) より長くする
pub const ENTRY_TIMEOUT_SECS: u64 = 600;

/// settings.json に書く登録の 1 件 (event・matcher・if と、1 回の起動で流す hook の名前)
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    event: &'static str,
    matcher: &'static str,
    cond: &'static str,
    names: Vec<&'static str>,
}

/// 書く登録 (`REGISTRATIONS` の順)。`grouped` なら同じ event・matcher・if の hook を 1 件にまとめ、でなければ 1 本ずつ
fn wanted(grouped: bool) -> Vec<Entry> {
    let mut list: Vec<Entry> = Vec::new();
    for &(event, matcher, cond, name) in REGISTRATIONS {
        let same = list
            .iter_mut()
            .find(|e| grouped && (e.event, e.matcher, e.cond) == (event, matcher, cond));
        match same {
            Some(e) => e.names.push(name),
            None => list.push(Entry {
                event,
                matcher,
                cond,
                names: vec![name],
            }),
        }
    }
    list
}

impl Entry {
    /// hook の口に渡す引数 (`claude-hook <名前>…`)
    fn args(&self) -> OValue {
        let words = std::iter::once("claude-hook").chain(self.names.iter().copied());
        OValue::Array(words.map(|w| OValue::String(w.to_string())).collect())
    }

    /// 登録の 1 件 (`{type, command, args, if?, timeout?}`)
    fn value(&self, exe: &str) -> OValue {
        let mut e = vec![
            ("type".to_string(), OValue::String("command".to_string())),
            ("command".to_string(), OValue::String(exe.to_string())),
            ("args".to_string(), self.args()),
        ];
        if !self.cond.is_empty() {
            e.push(("if".to_string(), OValue::String(self.cond.to_string())));
        }
        if self.names.len() > 1 {
            e.push((
                "timeout".to_string(),
                OValue::Number(ENTRY_TIMEOUT_SECS.into()),
            ));
        }
        OValue::Object(e)
    }

    /// 組 (`event` の `matcher`) の hook `h` が、この登録そのものか
    fn is(&self, event: &str, matcher: &str, h: &OValue, exe: &str) -> bool {
        self.event == event && self.matcher == matcher && *h == self.value(exe)
    }
}

fn str_of<'a>(v: &'a OValue, key: &str) -> &'a str {
    match v.get(key) {
        Some(OValue::String(s)) => s,
        _ => "",
    }
}

/// この登録が済んでいるか
fn registered(hooks: &OValue, want: &Entry, exe: &str) -> bool {
    let Some(OValue::Array(groups)) = hooks.get(want.event) else {
        return false;
    };
    groups.iter().any(|g| {
        let matcher = str_of(g, "matcher");
        matches!(g.get("hooks"), Some(OValue::Array(hs)) if hs.iter().any(|h| want.is(want.event, matcher, h, exe)))
    })
}

/// settings.json に、この手順の登録 `entries` と child-watch (`pjp_hub`) を入れたもの (ほかの hook とキーの順は残す)。`op` は置く op-reason の hook の op-reason.exe (None なら
/// 前に置いたものを外すだけ)、`ask` は ask-reason の hook の揃え方
fn with_entries(
    settings: &OValue,
    exe: &str,
    pjp_hub: &str,
    entries: &[Entry],
    op: Option<&str>,
    ask: AskHooks,
) -> Result<OValue, String> {
    let mut hooks = match settings.get("hooks") {
        None | Some(OValue::Null) => OValue::Object(Vec::new()),
        Some(v @ OValue::Object(_)) => v.clone(),
        Some(_) => return Err("hooks が object でない".to_string()),
    };
    // 1. この手順の口の登録と child-watch・op-reason・ask-reason の hook で、今は入れない組を外す。外して空になった組と event は消す (もとから空の
    //    ものは残す)
    let keep = |event: &str, matcher: &str, h: &OValue| -> bool {
        if is_child_watch(h) {
            return is_wanted_child_watch(event, matcher, h, pjp_hub);
        }
        if is_op_reason(h) {
            return is_wanted_op_reason(event, matcher, h, op);
        }
        if is_ask_reason(h) && ask.manages(h) {
            return is_wanted_ask_reason(event, matcher, h, ask.want());
        }
        !is_ours(str_of(h, "command")) || entries.iter().any(|e| e.is(event, matcher, h, exe))
    };
    if let OValue::Object(events) = &mut hooks {
        events.retain_mut(|(event, groups)| {
            let OValue::Array(gs) = groups else {
                return true;
            };
            let had_groups = !gs.is_empty();
            gs.retain_mut(|g| {
                let matcher = str_of(g, "matcher").to_string();
                let Some(OValue::Array(hs)) = g.get("hooks").cloned() else {
                    return true;
                };
                let before = hs.len();
                let kept: Vec<OValue> = hs
                    .into_iter()
                    .filter(|h| keep(event, &matcher, h))
                    .collect();
                let emptied = kept.len() < before && kept.is_empty();
                g.set("hooks", OValue::Array(kept));
                !emptied
            });
            !(had_groups && gs.is_empty())
        });
    }
    // 2. 無い組を足す (event の配列の末尾に、1 件だけの組として。Linux の bootstrap-claude-hook.sh と同じ形)
    for want in entries {
        if registered(&hooks, want, exe) {
            continue;
        }
        let event = want.event;
        let mut group = Vec::new();
        if !want.matcher.is_empty() {
            group.push((
                "matcher".to_string(),
                OValue::String(want.matcher.to_string()),
            ));
        }
        group.push(("hooks".to_string(), OValue::Array(vec![want.value(exe)])));
        let mut list = match hooks.get(event) {
            Some(OValue::Array(a)) => a.clone(),
            None | Some(OValue::Null) => Vec::new(),
            Some(_) => return Err(format!("hooks.{event} が配列でない")),
        };
        list.push(OValue::Object(group));
        hooks.set(event, OValue::Array(list));
    }
    // 2b. child-watch の Stop hook が無ければ足す (matcher なし・末尾に 1 件だけの組として)
    {
        let mut list = match hooks.get(CHILD_WATCH_EVENT) {
            Some(OValue::Array(a)) => a.clone(),
            None | Some(OValue::Null) => Vec::new(),
            Some(_) => return Err(format!("hooks.{CHILD_WATCH_EVENT} が配列でない")),
        };
        let present = list.iter().any(|g| {
            let matcher = str_of(g, "matcher");
            matches!(g.get("hooks"), Some(OValue::Array(hs)) if hs
                .iter()
                .any(|h| is_wanted_child_watch(CHILD_WATCH_EVENT, matcher, h, pjp_hub)))
        });
        if !present {
            list.push(OValue::Object(vec![(
                "hooks".to_string(),
                OValue::Array(vec![child_watch_entry(pjp_hub)]),
            )]));
            hooks.set(CHILD_WATCH_EVENT, OValue::Array(list));
        }
    }
    // 3. op-reason の hook が無ければ足す (PreToolUse の末尾に、1 件だけの組として)
    if let Some(op_exe) = op {
        let mut list = match hooks.get("PreToolUse") {
            Some(OValue::Array(a)) => a.clone(),
            None | Some(OValue::Null) => Vec::new(),
            Some(_) => return Err("hooks.PreToolUse が配列でない".to_string()),
        };
        let present = list.iter().any(|g| {
            let matcher = str_of(g, "matcher");
            matches!(g.get("hooks"), Some(OValue::Array(hs)) if hs
                .iter()
                .any(|h| is_wanted_op_reason("PreToolUse", matcher, h, op)))
        });
        if !present {
            list.push(OValue::Object(vec![
                (
                    "matcher".to_string(),
                    OValue::String(OP_REASON_MATCHER.to_string()),
                ),
                (
                    "hooks".to_string(),
                    OValue::Array(vec![op_reason_entry(op_exe)]),
                ),
            ]));
            hooks.set("PreToolUse", OValue::Array(list));
        }
    }
    // 4. ask-reason の hook が無ければ足す (event ごとに、末尾に 1 件だけの組として)
    if let Some(ask_exe) = ask.want() {
        for event in ASK_REASON_EVENTS {
            let mut list = match hooks.get(event) {
                Some(OValue::Array(a)) => a.clone(),
                None | Some(OValue::Null) => Vec::new(),
                Some(_) => return Err(format!("hooks.{event} が配列でない")),
            };
            let present = list.iter().any(|g| {
                let matcher = str_of(g, "matcher");
                matches!(g.get("hooks"), Some(OValue::Array(hs)) if hs
                    .iter()
                    .any(|h| is_wanted_ask_reason(event, matcher, h, Some(ask_exe))))
            });
            if !present {
                list.push(OValue::Object(vec![
                    (
                        "matcher".to_string(),
                        OValue::String(ASK_REASON_MATCHER.to_string()),
                    ),
                    (
                        "hooks".to_string(),
                        OValue::Array(vec![ask_reason_entry(event, ask_exe)]),
                    ),
                ]));
                hooks.set(event, OValue::Array(list));
            }
        }
    }
    let mut result = settings.clone();
    result.set("hooks", hooks);
    Ok(result)
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 無ければ登録する組 (`REGISTRATIONS`) を exec form (command・args) で足し、2 回目は登録済み。ほかの hook・キーの順は残す
    //! - 同じ event・matcher・if の hook は 1 件にまとめる (どの hook も落ちず、二重にもならない。timeout は検査 1 つの時間切れより長い)。
    //!   1 本ずつの前の登録からも、まとめた登録に置き換わる
    //! - 口の exe がこの runner と違う・無いときは 1 本ずつ登録して知らせ、同じになればまとめる。check と dry-run は、まとめた形との差を出す
    //! - 前の版の口の登録 (今は入れない hook・別の場所の exe) は外し、外して空になった組・event は消す (もとから空のものは残す)
    //! - hooks が object でない・event が配列でない settings.json は failed (書かない)
    //! - 登録する組 (event・matcher・if) は Linux の bootstrap-claude-hook.sh の同じ hook の行と同じ (matcher の Bash|PowerShell は Bash と読み、
    //!   PowerShell だけの組は除く)。コマンドを読む hook は PowerShell の tool でも走る
    //! - Linux に bash の版の無い hook (ref-review-gate) は、PreToolUse の Bash|PowerShell に 1 件だけ置き、Linux の登録には無い
    //! - op-reason の SSH の理由の hook: 中継を使うホストでは PreToolUse の Bash|PowerShell に exec form で 1 件置き (op-reason.exe のフルパス・
    //!   args の --hook claude・timeout 10・onFailure continue)、2 回目は同じ。前に置いたもの (別の場所の exe・別の timeout) は今の形の
    //!   1 件に差し替え、同じ組のほかの hook は残す。中継を使わないホストでは外し、外して空になった組は消す。Linux の
    //!   bootstrap-claude-hook.sh の登録と、event・args・timeout が同じ (matcher は Bash を Bash|PowerShell と読む)
    //! - 中継を使うホストで op-reason.exe が無ければ、登録して締めの行に知らせる
    //! - ask-reason の hook: 置くと PreToolUse (timeout 90・onFailure block)・PostToolUse・PostToolUseFailure (timeout 30) の Bash|PowerShell に
    //!   exec form で 1 件ずつ、event の末尾の組として置き (op-reason の hook と並ぶ)、2 回目は同じ。前に置いたもの (別の場所の exe・onFailure の
    //!   無いもの・別の timeout・手で登録したもの) は今の形に差し替え、同じ組のほかの hook は残す。exe が答えないときは (手で登録したものも)
    //!   外し、外して空になった組は消す。switch が off なら、既定の置き場所の exe (大文字と小文字・区切りの違いは同じと見る) の hook だけを
    //!   外し、手で登録したもの (別の場所の exe・PATH の ask-reason.exe) は残す。args の違う ask-reason.exe の登録には触らない。Linux の
    //!   bootstrap-claude-hook.sh の登録と、event・args・timeout・onFailure が同じ (matcher は Bash を Bash|PowerShell と読む)
    //! - ask-reason を入れたホスト (windowsAskReason) でも、ask-reason.exe が無い・--version に答えないなら置かずに知らせ (onFailure block の
    //!   わけも)、答えれば置き、また答えなくなれば外す

    use super::*;
    use crate::hooks;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    const EXE: &str = "C:\\Users\\u\\.claude\\hooks\\dotfiles-claude.exe";
    const HUB: &str = "C:\\Users\\u\\AppData\\Local\\dotfiles\\bin\\pjp-hub.exe";
    const OP: &str = "C:\\Users\\u\\AppData\\Local\\Programs\\op-reason\\op-reason.exe";

    /// まとめた登録を入れる
    fn with_hooks(
        settings: &OValue,
        exe: &str,
        op: Option<&str>,
        ask: AskHooks,
    ) -> Result<OValue, String> {
        with_entries(settings, exe, HUB, &wanted(true), op, ask)
    }

    /// PreToolUse の op-reason の hook (command の名前が op-reason.exe で args が --hook claude) を、組の matcher と一緒に並べる
    fn op_hooks(v: &serde_json::Value) -> Vec<(String, serde_json::Value)> {
        v["hooks"]["PreToolUse"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|g| {
                let m = g["matcher"].as_str().unwrap_or("").to_string();
                g["hooks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|h| {
                        h["command"]
                            .as_str()
                            .is_some_and(|c| c.to_ascii_lowercase().ends_with("op-reason.exe"))
                            && h["args"] == serde_json::json!(["--hook", "claude"])
                    })
                    .map(move |h| (m.clone(), h.clone()))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn op_wanted() -> (String, serde_json::Value) {
        (
            "Bash|PowerShell".to_string(),
            serde_json::json!({"type": "command", "command": OP, "args": ["--hook", "claude"], "timeout": 10, "onFailure": "continue"}),
        )
    }

    #[test]
    fn places_and_removes_the_op_reason_hook() {
        // 中継を使うホスト: 1 件置き、2 回目は同じ
        let before = OValue::parse("{\"hooks\": {\"PreToolUse\": [{\"matcher\": \"Write\", \"hooks\": [{\"type\": \"command\", \"command\": \"pjp hub guard\"}]}]}}").unwrap();
        let after = with_hooks(&before, EXE, Some(OP), ASK_OFF).unwrap();
        let v = after.to_value();
        assert_eq!(op_hooks(&v), vec![op_wanted()], "{v}");
        let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(pre.last().unwrap()["matcher"], "Bash|PowerShell");
        assert_eq!(pre[0]["hooks"][0]["command"], "pjp hub guard");
        assert_eq!(
            with_hooks(&after, EXE, Some(OP), ASK_OFF)
                .unwrap()
                .to_value(),
            v
        );

        // 前に置いたもの (別の場所の exe・別の timeout。同じ組にほかの hook) は、今の形の 1 件に差し替わり、ほかの hook は残る
        let mut stale = v.clone();
        stale["hooks"]["PreToolUse"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"matcher": "Bash", "hooks": [
                {"type": "command", "command": "mine.exe"},
                {"type": "command", "command": "D:/old/OP-REASON.EXE", "args": ["--hook", "claude"], "timeout": 5}
            ]}));
        let after2 = with_hooks(
            &OValue::parse(&stale.to_string()).unwrap(),
            EXE,
            Some(OP),
            ASK_OFF,
        )
        .unwrap()
        .to_value();
        assert_eq!(op_hooks(&after2), vec![op_wanted()], "{after2}");
        assert!(after2.to_string().contains("mine.exe"), "{after2}");
        assert!(!after2.to_string().contains("D:/old"), "{after2}");

        // 中継を使わないホスト: 外し、外して空になった組は消す (ほかの登録は残る)
        let removed = with_hooks(&after, EXE, None, ASK_OFF).unwrap().to_value();
        assert!(op_hooks(&removed).is_empty(), "{removed}");
        assert_eq!(
            removed["hooks"]["PreToolUse"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|g| g["hooks"].as_array().is_some_and(|h| h.is_empty()))
                .count(),
            0,
            "{removed}"
        );
        assert_eq!(
            removed,
            with_hooks(&before, EXE, None, ASK_OFF).unwrap().to_value()
        );

        // args の違う op-reason.exe の登録 (ほかの道具が置いたもの) には触らない
        let other = OValue::parse("{\"hooks\": {\"PreToolUse\": [{\"matcher\": \"Bash\", \"hooks\": [{\"type\": \"command\", \"command\": \"C:\\\\x\\\\op-reason.exe\", \"args\": [\"--hook\", \"codex\"]}]}]}}").unwrap();
        let kept = with_hooks(&other, EXE, None, ASK_OFF).unwrap().to_value();
        assert!(kept.to_string().contains("\"codex\""), "{kept}");
    }

    /// Linux の bootstrap-claude-hook.sh の sync_op_reason_hook が置く形と、event・args・timeout が同じ
    #[test]
    fn op_reason_hook_follows_linux() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../nix/scripts/bootstrap-claude-hook.sh"),
        )
        .unwrap();
        assert!(
            text.contains(".hooks.PreToolUse += [{matcher: \"Bash\", hooks: [{type: \"command\", command: $cmd, args: [\"--hook\", \"claude\"], timeout: 10}]}]"),
            "Linux の登録の形が変わった (event・matcher・args・timeout をここと揃える)"
        );
        assert_eq!(
            linux_form(OP_REASON_MATCHER, ""),
            Some(("Bash".to_string(), String::new()))
        );
        assert_eq!(op_reason_hook::TIMEOUT_SECS, 10);
    }

    #[test]
    fn adds_exec_form_entries_and_keeps_others() {
        let before = OValue::parse(
            "{\"theme\": \"dark\", \"hooks\": {\"PreToolUse\": [{\"matcher\": \"Write\", \"hooks\": [{\"type\": \"command\", \"command\": \"pjp hub guard\"}]}]}, \"env\": {}}",
        )
        .unwrap();
        let after = with_hooks(&before, EXE, None, ASK_OFF).unwrap();
        let text = after.to_pretty();
        assert!(text.find("\"theme\"").unwrap() < text.find("\"hooks\"").unwrap());
        assert!(text.find("\"hooks\"").unwrap() < text.find("\"env\"").unwrap());
        let v = after.to_value();
        let pre = v["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(pre.len(), 4);
        assert_eq!(pre[0]["hooks"][0]["command"], "pjp hub guard");
        assert_eq!(pre[1]["matcher"], "Write|Edit|MultiEdit|NotebookEdit");
        assert_eq!(
            pre[1]["hooks"],
            serde_json::json!([{"type": "command", "command": EXE, "args": ["claude-hook", "docs-guard"]}])
        );
        assert_eq!(pre[2]["matcher"], "Bash|PowerShell");
        assert_eq!(
            pre[2]["hooks"],
            serde_json::json!([{
                "type": "command",
                "command": EXE,
                "args": [
                    "claude-hook", "xref-guard", "gist-guard", "install-iac-guard", "public-vocab-guard", "lang-nudge",
                    "ntn-auth-nudge", "ref-review-gate", "op-guard"
                ],
                "timeout": 600
            }])
        );
        assert_eq!(pre[3]["matcher"], "mcp__.*[Gg]ist.*");
        let post = v["hooks"]["PostToolUse"].as_array().unwrap();
        assert_eq!(post[1]["hooks"][0]["if"], "Bash(gh pr create *)");
        assert_eq!(
            post[1]["hooks"][0]["args"],
            serde_json::json!(["claude-hook", "pr-assignee-nudge", "video-offer-nudge"])
        );
        assert_eq!(
            v["hooks"]["PostToolUseFailure"][0]["hooks"][0]["args"][1],
            "pr-assignee-nudge"
        );
        // 2 回目は同じ
        assert_eq!(
            with_hooks(&after, EXE, None, ASK_OFF).unwrap().to_value(),
            v
        );
    }

    /// 登録を (event, matcher, if, hook の名前) に開いて並べる
    fn rows(entries: &[Entry]) -> Vec<(&str, &str, &str, &str)> {
        let mut all: Vec<_> = entries
            .iter()
            .flat_map(|e| e.names.iter().map(|n| (e.event, e.matcher, e.cond, *n)))
            .collect();
        all.sort_unstable();
        all
    }

    #[test]
    fn grouping_loses_no_hook() {
        let mut table = REGISTRATIONS.to_vec();
        table.sort_unstable();
        for grouped in [true, false] {
            assert_eq!(rows(&wanted(grouped)), table, "grouped: {grouped}");
        }
        let keys = |grouped| {
            let mut k: Vec<_> = wanted(grouped)
                .iter()
                .map(|e| (e.event, e.matcher, e.cond))
                .collect();
            let all = k.len();
            k.sort_unstable();
            k.dedup();
            (all, k.len())
        };
        let (all, kinds) = keys(true);
        assert_eq!(all, kinds, "同じ event・matcher・if が 2 件に分かれている");
        assert_eq!(keys(false).0, REGISTRATIONS.len());
        assert!(ENTRY_TIMEOUT_SECS > hooks::entry::CHECK_LIMIT.as_secs());
    }

    #[test]
    fn single_entries_turn_into_the_grouped_one_and_back() {
        let empty = OValue::parse("{}").unwrap();
        let form = |from: &OValue, grouped: bool| {
            with_entries(from, EXE, HUB, &wanted(grouped), None, ASK_OFF).unwrap()
        };
        let (single, grouped) = (form(&empty, false), form(&empty, true));
        // 前の版の形 (1 本ずつ・timeout なし。Stop の child-watch は除く) から
        assert_eq!(
            single.to_value()["hooks"]["PreToolUse"]
                .as_array()
                .unwrap()
                .len(),
            10
        );
        for ev in ["PreToolUse", "PostToolUse", "PostToolUseFailure"] {
            assert!(
                !single.to_value()["hooks"][ev]
                    .to_string()
                    .contains("timeout"),
                "{ev}"
            );
        }
        let sorted = |v: &OValue| {
            let mut v = v.to_value();
            for groups in v["hooks"].as_object_mut().unwrap().values_mut() {
                groups
                    .as_array_mut()
                    .unwrap()
                    .sort_by_key(|g| g.to_string());
            }
            v
        };
        assert_eq!(sorted(&form(&single, true)), sorted(&grouped));
        assert_eq!(sorted(&form(&grouped, false)), sorted(&single));
    }

    #[test]
    fn groups_only_when_the_hook_exe_is_current() {
        let t = TempDir::new("claude-hook-exe");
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
        let place = "home/.claude/hooks/dotfiles-claude.exe";
        t.write("home/AppData/Local/dotfiles/bin/pjp-hub.exe", "x");
        for (have, grouped) in [("old", false), ("new", true), ("old", false)] {
            t.write(place, have);
            let o = ClaudeHook
                .run(&mut ctx, Mode::Apply { force: false })
                .remove(0);
            assert_eq!(o.kind, Kind::Ok, "{o:?}");
            assert_eq!(o.notes.is_empty(), grouped, "{o:?}");
            // 知らせがあれば、claude-files の後にもう一度流す
            let again = ClaudeHook.apply_decision(&ctx, false, std::slice::from_ref(&o));
            assert_eq!(matches!(again, ApplyDecision::Run), !grouped);
            let text =
                std::fs::read_to_string(t.path().join("home/.claude/settings.json")).unwrap();
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            let count = v["hooks"]["PreToolUse"].as_array().unwrap().len();
            assert_eq!(count, if grouped { 3 } else { 10 }, "{text}");
            // 書かないときは、claude-files が写した後に変わることを出す (「登録した」とは言わない)
            for mode in [Mode::Check, Mode::DryRun { force: false }] {
                let o = ClaudeHook.run(&mut ctx, mode).remove(0);
                assert_eq!(o.kind == Kind::Ok, grouped, "{o:?}");
                assert!(!o.notes.iter().any(|n| n.contains("登録した")), "{o:?}");
            }
        }
    }

    #[test]
    fn removes_stale_entries_of_ours() {
        let before = OValue::parse(&format!(
            "{{\"hooks\": {{\"PreToolUse\": [{{\"matcher\": \"Bash\", \"hooks\": [{{\"type\": \"command\", \"command\": \"{old}\", \"args\": [\"claude-hook\", \"xref-guard\"]}}]}}, {{\"matcher\": \"Bash\", \"hooks\": [{{\"type\": \"command\", \"command\": \"mine.sh\"}}, {{\"type\": \"command\", \"command\": \"{old}\", \"args\": [\"claude-hook\", \"x\"]}}]}}], \"Stop\": [], \"SessionStart\": [{{\"hooks\": [{{\"type\": \"command\", \"command\": \"{old}\", \"args\": [\"claude-hook\", \"y\"]}}]}}]}}}}",
            old = "D:/old/dotfiles-claude.exe"
        ))
        .unwrap();
        let after = with_hooks(&before, EXE, None, ASK_OFF).unwrap().to_value();
        let pre = after["hooks"]["PreToolUse"].as_array().unwrap();
        // 前の口だけの組は消え、ほかの hook がある組は残る
        assert_eq!(
            pre[0]["hooks"],
            serde_json::json!([{"type": "command", "command": "mine.sh"}])
        );
        assert!(
            pre.iter()
                .all(|g| g["hooks"][0]["command"] != "D:/old/dotfiles-claude.exe")
        );
        // Stop には child-watch が 1 件入り、外して空になった SessionStart は消す
        assert_eq!(
            after["hooks"]["Stop"],
            serde_json::json!([{"hooks": [{"type": "command", "command": HUB, "args": ["child-watch", "stop", "--agent", "claude"], "timeout": 10, "onFailure": "continue"}]}])
        );
        assert!(after["hooks"].get("SessionStart").is_none());
    }

    #[test]
    fn places_and_replaces_the_child_watch_hook() {
        let before = OValue::parse(
            r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "mine.exe"}]}, {"hooks": [{"type": "command", "command": "D:/old/PJP-HUB.EXE", "args": ["child-watch", "stop"], "timeout": 5}]}]}}"#,
        )
        .unwrap();
        let after = with_hooks(&before, EXE, None, ASK_OFF).unwrap().to_value();
        let stop = after["hooks"]["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 2, "{after}");
        assert_eq!(stop[0]["hooks"][0]["command"], "mine.exe");
        assert_eq!(
            stop[1]["hooks"][0],
            serde_json::json!({
                "type": "command",
                "command": HUB,
                "args": ["child-watch", "stop", "--agent", "claude"],
                "timeout": 10,
                "onFailure": "continue"
            })
        );
    }

    #[test]
    fn child_watch_hook_follows_linux() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../nix/scripts/bootstrap-claude-hook.sh"),
        )
        .unwrap();
        assert!(
            text.contains(&format!("child_watch_timeout={CHILD_WATCH_TIMEOUT_SECS}")),
            "Linux の child-watch timeout が変わった"
        );
        assert!(
            text.contains(r#"args: ["hub", "child-watch", "stop", "--agent", "claude"]"#),
            "Linux の child-watch args が変わった"
        );
    }

    #[test]
    fn rejects_odd_shapes() {
        assert!(
            with_hooks(
                &OValue::parse("{\"hooks\": []}").unwrap(),
                EXE,
                None,
                ASK_OFF
            )
            .is_err()
        );
        assert!(
            with_hooks(
                &OValue::parse("{\"hooks\": {\"PostToolUse\": {}}}").unwrap(),
                EXE,
                None,
                ASK_OFF
            )
            .is_err()
        );
        assert!(
            with_hooks(
                &OValue::parse("{\"hooks\": {\"PreToolUse\": {}}}").unwrap(),
                EXE,
                Some(OP),
                ASK_OFF
            )
            .is_err()
        );
    }

    #[test]
    fn step_writes_and_notes_missing_exe() {
        let t = TempDir::new("claude-hook");
        let sys = FakeSys::new(|_| unreachable!());
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().join("dotfiles"),
            roots: Roots::from_home(&t.path().join("home")),
            state_dir: t.path().join("state"),
            host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            sys: &sys,
            out: &mut out,
        };
        let o = ClaudeHook.run(&mut ctx, Mode::Check).remove(0);
        assert_eq!(o.kind, Kind::Missing, "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains("claude-files")), "{o:?}");
        let o = ClaudeHook
            .run(&mut ctx, Mode::Apply { force: false })
            .remove(0);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        // 口が無い間は 1 本ずつなので、まとまるまで check は差を出す
        let o = ClaudeHook.run(&mut ctx, Mode::Check).remove(0);
        assert_eq!(o.kind, Kind::Fix, "{o:?}");
        // 中継を使わないホストには op-reason の hook を置かない
        let text = std::fs::read_to_string(t.path().join("home/.claude/settings.json")).unwrap();
        assert!(!text.contains("op-reason"), "{text}");
    }

    /// 中継を使うホスト: op-reason の hook を置き、op-reason.exe が無ければ締めの行に知らせる。入っていれば知らせない
    #[test]
    fn step_places_op_reason_hook_on_relay_hosts() {
        let t = TempDir::new("claude-hook-op");
        // 口の exe は写してある
        let sys = FakeSys::new(|_| unreachable!()).with_exe(&t.write("runner.exe", "x"));
        t.write("home/.claude/hooks/dotfiles-claude.exe", "x");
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
        let o = ClaudeHook
            .run(&mut ctx, Mode::Apply { force: false })
            .remove(0);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(o.notes.iter().any(|n| n.contains("op-reason.exe")), "{o:?}");
        let op = op_reason_hook::exe(&ctx);
        let text = std::fs::read_to_string(t.path().join("home/.claude/settings.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(op_hooks(&v).len(), 1, "{text}");
        assert_eq!(op_hooks(&v)[0].1["command"], op.to_string_lossy().as_ref());
        t.write("home/AppData/Local/Programs/op-reason/op-reason.exe", "x");
        let o = ClaudeHook.run(&mut ctx, Mode::Check).remove(0);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(
            !o.notes.iter().any(|n| n.contains("op-reason.exe")),
            "{o:?}"
        );
    }

    /// Linux で流す組 (event・matcher・if・hook の名前): bootstrap-claude-hook.sh の `register <event> <matcher> <if> "${…}"` の行と、入口
    /// bash-hooks.sh が event ごとに並べる hook (matcher は Bash・if なし)
    fn linux_rows() -> Vec<(String, String, String, String)> {
        // Windows の checkout は CRLF なので、LF に揃えて読む
        let read = |rel: &str| {
            std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(rel),
            )
            .unwrap()
            .replace("\r\n", "\n")
        };
        let script = read("nix/scripts/bootstrap-claude-hook.sh");
        // hooks_dir の下の変数 (guard="${hooks_dir}/nix-managed-guard.sh" の形)
        let name_of = |var: &str| -> String {
            let head = format!("{var}=\"${{hooks_dir}}/");
            script
                .lines()
                .find_map(|l| l.strip_prefix(&head)?.strip_suffix(".sh\""))
                .unwrap_or_else(|| panic!("{var} の hook が分からない"))
                .to_string()
        };
        assert!(
            script.contains(&format!("\nentry_timeout={ENTRY_TIMEOUT_SECS}\n")),
            "まとめた登録の timeout が Linux と違う"
        );
        let mut rows: Vec<_> = script
            .lines()
            .filter_map(|l| l.strip_prefix("register "))
            .map(|l| {
                let q: Vec<&str> = l.split('"').collect();
                let var = q[5].trim_start_matches("${").trim_end_matches('}');
                (
                    q[0].trim().to_string(),
                    q[1].to_string(),
                    q[3].to_string(),
                    name_of(var),
                )
            })
            .collect();
        let entry = read("nix/files/claude/hooks/bash-hooks.sh");
        for (event, arm) in [
            ("PreToolUse", "  claude:PreToolUse)"),
            (
                "PostToolUse",
                "  claude:PostToolUse | claude:PostToolUseFailure)",
            ),
            (
                "PostToolUseFailure",
                "  claude:PostToolUse | claude:PostToolUseFailure)",
            ),
        ] {
            assert!(
                script.contains(&format!("\nregister_entry {event}\n")),
                "{event} の入口を登録していない"
            );
            let (_, rest) = entry.split_once(arm).expect(arm);
            let (_, rest) = rest.split_once("dotfiles_hook_names=(").expect(arm);
            let (names, _) = rest.split_once(')').expect(arm);
            for name in names.split_whitespace() {
                rows.push((
                    event.to_string(),
                    "Bash".to_string(),
                    String::new(),
                    name.to_string(),
                ));
            }
        }
        rows
    }

    #[test]
    fn registrations_follow_linux() {
        let linux = linux_rows();
        for name in hooks::NAMES {
            if hooks::WINDOWS_ONLY.contains(&name) {
                continue; // Linux に bash の版が無い (windows_only_hooks_are_registered_once)
            }
            let mut theirs: Vec<(String, String, String)> = linux
                .iter()
                .filter(|r| r.3 == name)
                .map(|(e, m, c, _)| (e.clone(), m.clone(), c.clone()))
                .collect();
            let mut ours: Vec<(String, String, String)> = REGISTRATIONS
                .iter()
                .filter(|r| r.3 == name)
                .filter_map(|(e, m, c, _)| linux_form(m, c).map(|(m, c)| (e.to_string(), m, c)))
                .collect();
            theirs.sort();
            ours.sort();
            assert!(!ours.is_empty(), "{name} を登録していない");
            assert_eq!(ours, theirs, "{name}");
        }
    }

    /// Linux に bash の版の無い hook は、PreToolUse の Bash|PowerShell に if なしで 1 件だけ置き、Linux の bootstrap-claude-hook.sh には名前が無い
    #[test]
    fn windows_only_hooks_are_registered_once() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../nix/scripts/bootstrap-claude-hook.sh"),
        )
        .unwrap();
        for name in hooks::WINDOWS_ONLY {
            assert!(hooks::NAMES.contains(&name), "{name} が NAMES に無い");
            let ours: Vec<_> = REGISTRATIONS.iter().filter(|r| r.3 == name).collect();
            assert_eq!(
                ours,
                vec![&("PreToolUse", "Bash|PowerShell", "", name)],
                "{name}"
            );
            assert!(
                !text.contains(name),
                "{name} は Linux にもある (WINDOWS_ONLY から外す)"
            );
        }
    }

    /// コマンドを読む hook は PowerShell の tool も読む: matcher が Bash だけの組は、if で絞る hook (1 つの if は 1 つの tool しか名指せない) に
    /// 限り、PowerShell の組 (if は PowerShell(…)) を対に持つ。ほかは matcher を Bash|PowerShell にする
    #[test]
    fn powershell_is_registered_with_bash() {
        for (event, matcher, cond, name) in REGISTRATIONS {
            if *matcher != "Bash" {
                continue;
            }
            assert!(
                cond.starts_with("Bash("),
                "{name}: matcher Bash だけでは PowerShell の tool で走らない (Bash|PowerShell にする)"
            );
            let want = cond.replacen("Bash(", "PowerShell(", 1);
            assert!(
                REGISTRATIONS
                    .iter()
                    .any(|r| r.0 == *event && r.1 == "PowerShell" && r.2 == want && r.3 == *name),
                "{name}: {event} {cond} の PowerShell の組が無い"
            );
        }
    }
    const ASK: &str = "C:\\Users\\u\\AppData\\Local\\Programs\\ask-reason\\ask-reason.exe";
    /// switch が off のホスト (既定の置き場所は ASK)
    const ASK_OFF: AskHooks<'static> = AskHooks::Off { mine: ASK };
    /// switch が on で、ASK が答えるホスト
    const ASK_ON: AskHooks<'static> = AskHooks::On { want: Some(ASK) };

    /// ask-reason の hook (command の名前が ask-reason.exe で args が hook claude) を、event と組の matcher と一緒に並べる (event の名前の順)
    fn ask_hooks(v: &serde_json::Value) -> Vec<(String, String, serde_json::Value)> {
        let mut found = Vec::new();
        for (ev, groups) in v["hooks"].as_object().into_iter().flatten() {
            for g in groups.as_array().into_iter().flatten() {
                let m = g["matcher"].as_str().unwrap_or("").to_string();
                for h in g["hooks"].as_array().into_iter().flatten() {
                    if h["command"]
                        .as_str()
                        .is_some_and(|c| c.to_ascii_lowercase().ends_with("ask-reason.exe"))
                        && h["args"] == serde_json::json!(["hook", "claude"])
                    {
                        found.push((ev.clone(), m.clone(), h.clone()));
                    }
                }
            }
        }
        found
    }

    fn ask_wanted(exe: &str) -> Vec<(String, String, serde_json::Value)> {
        let post = serde_json::json!({"type": "command", "command": exe, "args": ["hook", "claude"], "timeout": 30});
        vec![
            (
                "PostToolUse".to_string(),
                "Bash|PowerShell".to_string(),
                post.clone(),
            ),
            (
                "PostToolUseFailure".to_string(),
                "Bash|PowerShell".to_string(),
                post,
            ),
            (
                "PreToolUse".to_string(),
                "Bash|PowerShell".to_string(),
                serde_json::json!({"type": "command", "command": exe, "args": ["hook", "claude"], "timeout": 90, "onFailure": "block"}),
            ),
        ]
    }

    #[test]
    fn places_replaces_and_removes_the_ask_reason_hook() {
        let before = OValue::parse("{\"hooks\": {\"PreToolUse\": [{\"matcher\": \"Write\", \"hooks\": [{\"type\": \"command\", \"command\": \"pjp hub guard\"}]}]}}").unwrap();
        let after = with_hooks(&before, EXE, Some(OP), ASK_ON).unwrap();
        let v = after.to_value();
        assert_eq!(ask_hooks(&v), ask_wanted(ASK), "{v}");
        // event の末尾の 1 件だけの組 (op-reason の hook の後ろ)。op-reason の hook はそのまま
        for ev in ASK_REASON_EVENTS {
            let last = v["hooks"][*ev].as_array().unwrap().last().unwrap().clone();
            assert_eq!(last["hooks"].as_array().unwrap().len(), 1, "{ev}: {last}");
            assert_eq!(last["hooks"][0]["command"], ASK, "{ev}: {last}");
        }
        assert_eq!(op_hooks(&v), vec![op_wanted()], "{v}");
        assert_eq!(
            with_hooks(&after, EXE, Some(OP), ASK_ON)
                .unwrap()
                .to_value(),
            v
        );

        // 前に置いたもの (別の場所の exe・onFailure の無いもの・別の timeout。同じ組にほかの hook) は今の形に差し替わる
        let mut stale = v.clone();
        stale["hooks"]["PreToolUse"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"matcher": "Bash", "hooks": [
                {"type": "command", "command": "mine.exe"},
                {"type": "command", "command": "D:/old/ASK-REASON.EXE", "args": ["hook", "claude"], "timeout": 90}
            ]}));
        stale["hooks"]["PostToolUse"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"matcher": "Bash", "hooks": [
                {"type": "command", "command": "D:/old/ask-reason.exe", "args": ["hook", "claude"], "timeout": 5}
            ]}));
        let after2 = with_hooks(
            &OValue::parse(&stale.to_string()).unwrap(),
            EXE,
            Some(OP),
            ASK_ON,
        )
        .unwrap()
        .to_value();
        assert_eq!(ask_hooks(&after2), ask_wanted(ASK), "{after2}");
        assert!(after2.to_string().contains("mine.exe"), "{after2}");
        assert!(!after2.to_string().contains("D:/old"), "{after2}");
        assert!(
            after2["hooks"]["PostToolUse"]
                .as_array()
                .unwrap()
                .iter()
                .all(|g| g["hooks"].as_array().is_some_and(|h| !h.is_empty())),
            "{after2}"
        );

        // 置かないホスト (switch が off・ask-reason.exe が起きない): 外し、外して空になった組は消す (op-reason とほかの登録は残る)
        let removed = with_hooks(&after, EXE, Some(OP), ASK_OFF)
            .unwrap()
            .to_value();
        assert!(ask_hooks(&removed).is_empty(), "{removed}");
        assert_eq!(op_hooks(&removed), vec![op_wanted()], "{removed}");
        assert_eq!(
            removed,
            with_hooks(&before, EXE, Some(OP), ASK_OFF)
                .unwrap()
                .to_value()
        );
        let not_ready = AskHooks::On { want: None };
        assert_eq!(
            with_hooks(&after, EXE, Some(OP), not_ready)
                .unwrap()
                .to_value(),
            removed
        );

        // 手で登録したもの (別の場所の exe・PATH の ask-reason.exe) は、off なら残し、既定の置き場所の exe (大文字と小文字・区切りの違う書き方も)
        // だけを外す。on で exe が答えないなら手で登録したものも外し、答えるなら今の形 1 つに置き直す
        let manual = serde_json::json!({"matcher": "Bash", "hooks": [
            {"type": "command", "command": "ask-reason.exe", "args": ["hook", "claude"], "timeout": 90, "onFailure": "block"},
            {"type": "command", "command": "D:/tools/ask-reason.exe", "args": ["hook", "claude"], "timeout": 90}
        ]});
        let mut with_manual = v.clone();
        with_manual["hooks"]["PreToolUse"]
            .as_array_mut()
            .unwrap()
            .push(manual.clone());
        with_manual["hooks"]["PostToolUse"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"matcher": "Bash", "hooks": [
                {"type": "command", "command": "c:/users/u/appdata/local/programs/ask-reason/ASK-REASON.EXE", "args": ["hook", "claude"], "timeout": 30}
            ]}));
        let with_manual = OValue::parse(&with_manual.to_string()).unwrap();
        let off = with_hooks(&with_manual, EXE, Some(OP), ASK_OFF)
            .unwrap()
            .to_value();
        let manual_left: Vec<_> = ask_hooks(&off).into_iter().map(|(_, _, h)| h).collect();
        assert_eq!(
            manual_left,
            manual["hooks"].as_array().unwrap().clone(),
            "{off}"
        );
        assert_eq!(op_hooks(&off), vec![op_wanted()], "{off}");
        let gone = with_hooks(&with_manual, EXE, Some(OP), not_ready)
            .unwrap()
            .to_value();
        assert!(ask_hooks(&gone).is_empty(), "{gone}");
        let on = with_hooks(&with_manual, EXE, Some(OP), ASK_ON)
            .unwrap()
            .to_value();
        assert_eq!(ask_hooks(&on), ask_wanted(ASK), "{on}");

        // args の違う ask-reason.exe の登録 (ほかの道具が置いたもの) には触らない
        let other = OValue::parse("{\"hooks\": {\"PreToolUse\": [{\"matcher\": \"Bash\", \"hooks\": [{\"type\": \"command\", \"command\": \"C:\\\\x\\\\ask-reason.exe\", \"args\": [\"hook\", \"codex\"]}]}]}}").unwrap();
        let kept = with_hooks(&other, EXE, None, ASK_OFF).unwrap().to_value();
        assert!(kept.to_string().contains("\"codex\""), "{kept}");
    }

    /// Linux の bootstrap-claude-hook.sh の sync_ask_reason_hook が置く形と、event・args・timeout・onFailure が同じ
    #[test]
    fn ask_reason_hook_follows_linux() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../nix/scripts/bootstrap-claude-hook.sh"),
        )
        .unwrap();
        for want in [
            "then {type: \"command\", command: $cmd, args: [\"hook\", \"claude\"], timeout: 90, onFailure: \"block\"}",
            "else {type: \"command\", command: $cmd, args: [\"hook\", \"claude\"], timeout: 30}",
            "| sync(\"PreToolUse\")",
            "| sync(\"PostToolUse\")",
            "| sync(\"PostToolUseFailure\")",
            ".hooks[$ev] += [{matcher: \"Bash\", hooks: [wanted($ev)]}]",
        ] {
            assert!(
                text.contains(want),
                "Linux の ask-reason の登録の形が変わった (event・matcher・args・timeout・onFailure をここと揃える): {want}"
            );
        }
        assert_eq!(
            linux_form(ASK_REASON_MATCHER, ""),
            Some(("Bash".to_string(), String::new()))
        );
        assert_eq!(ask_reason_hook::PRE_TIMEOUT_SECS, 90);
        assert_eq!(ask_reason_hook::POST_TIMEOUT_SECS, 30);
        assert_eq!(
            ASK_REASON_EVENTS,
            &["PreToolUse", "PostToolUse", "PostToolUseFailure"]
        );
    }

    /// ask-reason を入れたホスト: ask-reason.exe が無ければ置かずに知らせ、--version に答えれば置き、また無くなれば外す
    #[test]
    fn step_places_ask_reason_hook_only_when_the_exe_answers() {
        let t = TempDir::new("claude-hook-ask");
        let host = || {
            crate::host::parse(
                ask_reason_hook::test_support::HOST,
                Path::new("h.toml"),
                Groups::embedded().unwrap(),
            )
            .unwrap()
        };
        let settings = t.path().join("home/.claude/settings.json");
        let read = || -> serde_json::Value {
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap()
        };
        // 口の exe は写してある
        let runner = t.write("runner.exe", "x");
        t.write("home/.claude/hooks/dotfiles-claude.exe", "x");
        let never = FakeSys::new(|_| unreachable!()).with_exe(&runner);
        let answers = FakeSys::new(ask_reason_hook::test_support::answer).with_exe(&runner);
        let run = |sys: &FakeSys, mode: Mode| {
            let mut out = Vec::new();
            let mut ctx = Ctx {
                repo: t.path().join("dotfiles"),
                roots: Roots::from_home(&t.path().join("home")),
                state_dir: t.path().join("state"),
                host: host(),
                sys,
                out: &mut out,
            };
            ClaudeHook.run(&mut ctx, mode).remove(0)
        };
        let not_placed = |o: &Outcome| {
            o.notes.iter().any(|n| {
                n.contains("ask-reason の hook を登録しない") && n.contains("onFailure block")
            })
        };

        // 置き場所に ask-reason.exe が無い: 起こさずに、置かずに知らせる (ほかの hook は書く)
        let o = run(&never, Mode::Apply { force: false });
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(not_placed(&o), "{o:?}");
        assert!(ask_hooks(&read()).is_empty());

        // 置き場所にあり --version に答える: 3 件置き、2 回目 (check) は揃っている
        let exe = t.write("home/AppData/Local/Programs/ask-reason/ask-reason.exe", "x");
        let o = run(&answers, Mode::Apply { force: false });
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(!not_placed(&o), "{o:?}");
        assert_eq!(ask_hooks(&read()), ask_wanted(&exe.to_string_lossy()));
        let o = run(&answers, Mode::Check);
        assert_eq!(o.kind, Kind::Ok, "{o:?}");

        // ask-reason.exe が無くなった (外した): check は揃っていないと出し、apply で外す
        std::fs::remove_file(&exe).unwrap();
        let o = run(&never, Mode::Check);
        assert_eq!(o.kind, Kind::Fix, "{o:?}");
        assert!(not_placed(&o), "{o:?}");
        let o = run(&never, Mode::Apply { force: false });
        assert_eq!(o.kind, Kind::Ok, "{o:?}");
        assert!(ask_hooks(&read()).is_empty(), "{}", read());
    }
}
