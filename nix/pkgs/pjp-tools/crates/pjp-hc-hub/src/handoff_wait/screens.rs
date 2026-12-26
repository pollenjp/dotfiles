//! 試験に使う、端末の画面の見本。
//!
//! 信頼の確認と、似ているが押してはいけない画面。頭に版のあるものは、その版を隔離した hc の中で起こして `hc read --lines 0` で
//! 読んだ画面 (codex の狭い画面と前の版は upstream の snapshot) で、パスとモデルの名前だけを架空の値に替えた。版の無いものは、
//! 前の版か upstream の文言から起こした形。

/// agy 1.6.4。信頼の確認の下に statusline が出て、確認の間も書き換わる。
pub const AGY_TRUST: &str = "\
Accessing workspace:

/home/u/.herdr/worktrees/h/hc-calm-cedar-0a1b

Do you trust the contents of this project?

Antigravity CLI requires permission to read, edit, and execute files here.

> Yes, I trust this folder
  No, exit

  ↑/↓ Navigate · enter Confirm
Model A (High) · hc-calm-cedar-0a1b · hc/calm-cedar-0a1b · 100% left
";

/// agy 1.6.4。ログインしていないとき (`status.kind` は auth)。
pub const AGY_SIGN_IN: &str = "
     ▄▀▀▄
    ▀▀▀▀▀▀
   ▀▀▀▀▀▀▀▀
  ▄▀▀    ▀▀▄
 ▄▀▀      ▀▀▄

 Welcome to the Antigravity CLI. You are currently not signed in.

 Select login method:
 > 1. Continue with Google
   2. Use enterprise SSO

   ↑/↓ Navigate · enter Select
";

/// agy が動き出した画面 (全画面でなく普通の画面に描くので、答えた信頼の確認が上に残る)。
pub const AGY_WORKING: &str = "\
Do you trust the contents of this project?

Antigravity CLI requires permission to read, edit, and execute files here.

> Yes, I trust this folder
  No, exit

  ↑/↓ Navigate · enter Confirm

> 背景を読んで進める

⣯ Generating... (esc to cancel)
────────────────────────────────────────
>
────────────────────────────────────────
Model A (High) · hc-calm-cedar-0a1b · hc/calm-cedar-0a1b · 99% left
";

/// Claude Code 2.1.354。git の worktree で起こしたとき。初めに選んでいるのは No。
pub const CLAUDE_REPOSITORY: &str = "
────────────────────────────────────────────────────────────────────────────────
 Trust this repository?

 /home/u/h
 Opened from /home/u/.herdr/worktrees/h/hc-calm-cedar-0a1b

 Files here can run code without asking. Learn more

 ❯ No, exit
   Yes, I trust this repository

 enter to confirm · esc to cancel
";

/// [`CLAUDE_REPOSITORY`] で `down` を 1 回押した後。
pub const CLAUDE_REPOSITORY_ON_YES: &str = "
────────────────────────────────────────────────────────────────────────────────
 Trust this repository?

 /home/u/h
 Opened from /home/u/.herdr/worktrees/h/hc-calm-cedar-0a1b

 Files here can run code without asking. Learn more

   No, exit
 ❯ Yes, I trust this repository

 enter to confirm · esc to cancel
";

/// Claude Code 2.1.354。worktree でないフォルダ。
pub const CLAUDE_FOLDER: &str = "
────────────────────────────────────────────────────────────────────────────────
 Trust this folder?

 /home/u/plain

 Files here can run code without asking. Learn more

 ❯ No, exit
   Yes, I trust this folder

 enter to confirm · esc to cancel
";

/// Claude Code 2.1.354 を 28 桁 × 12 行で。空行が消え、選択肢と下の案内が折り返す。
pub const CLAUDE_NARROW: &str = " Trust this repository?
 /home… [+31 chars] …e/u/h
 Opened from /…chars] …0a1b
 Files here can run code
 without asking.
 Learn more
 ❯ No, exit
   Yes, I trust this
   repository
 enter to confirm · esc to
 cancel
 Trusting: /ho…chars] …/u/h
";

/// Claude Code の前の形 (枠と番号つき。初めに選んでいるのは Yes)。
pub const CLAUDE_BOXED: &str = "\
╭──────────────────────────────────────────────────────────────────────────────╮
│                                                                              │
│ Do you trust the files in this folder?                                       │
│                                                                              │
│ /home/u/.herdr/worktrees/h/hc-calm-cedar-0a1b                                │
│                                                                              │
│ Claude Code may read, write, or execute files contained in this directory.   │
│                                                                              │
│ ❯ 1. Yes, proceed                                                            │
│   2. No, exit                                                                │
│                                                                              │
╰──────────────────────────────────────────────────────────────────────────────╯
   Enter to confirm · Esc to exit
";

/// Claude Code の前の形で、bypass permissions の注意書きが一緒に出ているもの。
pub const CLAUDE_SAFETY_CHECK_WITH_BYPASS: &str = "\
────────────────────────────────────────────────────────────────────────────────
 Accessing workspace:

 /home/u/.herdr/worktrees/h/hc-calm-cedar-0a1b

 Quick safety check: Is this a project you created or one you trust? (Like your
 own code, a well-known open source project, or work from your team). If not,
 take a moment to review what's in this folder first.

 Claude Code'll be able to read, edit, and execute files here.

 WARNING: Claude Code running in Bypass Permissions mode

 In Bypass Permissions mode, Claude Code will not ask for your approval before
 running potentially dangerous commands.

 ❯ 1. No, exit
   2. Yes, I trust this folder

 Enter to confirm · Esc to cancel
";

/// Claude Code 2.1.354。信頼を通った後に別の画面で出る、bypass permissions の注意書き (フォルダの信頼ではない)。答えを待っているのに
/// 状態を何も報せず (`status` は null)、初めに選んでいるのは No。
pub const CLAUDE_BYPASS_ONLY: &str = "
────────────────────────────────────────────────────────────────────────────────
  WARNING: Claude Code running in Bypass Permissions mode

  In Bypass Permissions mode, Claude Code will not ask for your approval before running potentially dangerous commands.
  This mode should only be used in a sandboxed container/VM that has restricted internet access and can easily be restored if damaged.

  By proceeding, you accept all responsibility for actions taken while running in Bypass Permissions mode.

  https://code.claude.com/docs/en/security

  ❯ No, exit
    Yes, I accept

  enter to confirm · esc to cancel
";

/// Claude Code の、道具を使う許可の確認。
pub const CLAUDE_PERMISSION: &str = "\
● Bash(rm -rf build)

────────────────────────────────────────────────────────────────────────────────
 Bash command

   rm -rf build
   Remove the build directory

 Do you want to proceed?
 ❯ 1. Yes
   2. Yes, and don't ask again for rm commands in /home/u/h
   3. No

 Esc to cancel · Tab to amend
";

/// Claude Code 2.1.354。信頼を通った後、ログインしていなくて止まったとき (`status.kind` は auth)。
pub const CLAUDE_NOT_LOGGED_IN: &str = " ▐▛███▛█   Claude Code v2.1.354
▝▜██████▀  Model A with high effort
 ▝▝   ▝▝   ~/.herdr/worktrees/h/hc-calm-cedar-0a1b

❯ 背景を読んで進める
  ⎿  Not logged in · Please run /login

────────────────────────────────────────────────────────────────────────────────
❯ Once fixed, send a message
────────────────────────────────────────────────────────────────────────────────
  ⚠ Not logged in · run /login
";

/// Claude Code 2.1.354 が動き出した画面。
pub const CLAUDE_WORKING: &str = " ▐▛███▛█   Claude Code v2.1.354
▝▜██████▀  Model A with high effort
 ▝▝   ▝▝   ~/.herdr/worktrees/h/hc-calm-cedar-0a1b

❯ 背景を読んで進める

✻ Working…

────────────────────────────────────────────────────────────────────────────────
❯
────────────────────────────────────────────────────────────────────────────────
  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt
";

/// Codex 0.177.3。git の worktree で起こしたとき (信頼は repo の root に付く)。
pub const CODEX_FOLDER: &str = "
  Folder access
  /home/u/.herdr/worktrees/h/hc-calm-cedar-0a1b

  Note: You’re in a subdirectory of a Git project. Trusting will apply to the repository root:
  /home/u/h

  Trust this folder? Codex can read, edit, and run files here, subject to your permission settings.
  Folder settings can run code automatically, even without a model request. Continue only if you
  trust these files. Your trust decision will be saved.

› 1. Trust and continue
  2. Back to Agent Command Center

  enter continue · esc back · ^c quit
";

/// Codex 0.177.3 を 40 桁で (upstream の snapshot。空行が消える)。
pub const CODEX_NARROW: &str = "  Folder access
  workspace/…/repository/checkout
  Note: You’re in a subdirectory of a
  Git project. Trusting will apply to
  the repository root:
  workspace/…/repository
  Trust this folder? Codex can read,
  edit, and run files here, subject to
  your permission settings. Folder
  settings can run code automatically,
  even without a model request.
  Continue only if you trust these
  files. Your trust decision will be
  saved.
› 1. Trust and continue
  2. Quit
  enter continue · esc quit
";

/// Codex 0.120 から 0.150 の頃の形。頭の `> You are in` は選択のカーソルではない。
pub const CODEX_DIRECTORY: &str = "\
> You are in /home/u/.herdr/worktrees/h/hc-calm-cedar-0a1b

  Do you trust the contents of this directory? Working with untrusted contents
  comes with higher risk of prompt injection.

› 1. Yes, continue
  2. No, quit

  Press enter to continue
";

/// Codex 0.50 から 0.90 の頃の、git の repo での形。
pub const CODEX_ALLOW: &str = "\
> You are running Codex in /home/u/.herdr/worktrees/h/hc-calm-cedar-0a1b

  Since this folder is version controlled, you may wish to allow Codex to work in
  this folder without asking for approval.

› 1. Yes, allow Codex to work in this folder without asking for approval
  2. No, ask me to approve edits and commands

  Press enter to continue
";

/// Codex 0.177.3。信頼を通った直後に出る、hook の見直し (`records` の `startup/hooks`)。
pub const CODEX_HOOKS: &str = "
  Hooks need review
  3 hooks are new or changed.

  Hooks can run outside the sandbox after you trust them.

› 1. Review hooks
  2. Trust all and continue
  3. Continue without trusting (hooks won't run)

  enter confirm · esc skip
";

/// Codex 0.177.3。信頼しないと決めてあるフォルダを、制限つきで開くかの確認 (upstream の snapshot)。
pub const CODEX_RESTRICTED: &str = "
  Folder access
  /home/u/h

  Config, hooks, and exec policies from untrusted folders stay
  disabled. Trusted project folders can still contribute settings.
  Skills still load, and tools follow your permission settings.
  Opening will not change saved trust.

› 1. Open restricted
  2. Back to Agent Command Center

  enter continue · esc back
";

/// Codex 0.177.3 が動き出した画面。
pub const CODEX_WORKING: &str = "  >_ OpenAI Codex (v0.177.3)
     ~/.herdr/worktrees/h/hc-calm-cedar-0a1b

› 背景を読んで進める

• Working (3s • esc to interrupt)

› Ask Codex to do anything

  model-a default · ~/.herdr/worktrees/h/hc-calm-cedar-0a1b
";

/// Codex 0.177.3 が画面を切り替える間の表紙 (状態は何も報せていない)。
pub const CODEX_SPLASH: &str = "                         ⠙⠛⠛⠛⠻⠛⢿⣿⣿⣿⣿⣷⣾⣿⣿⣿⡿⠏

› Ask Codex to do anything

  ? for shortcuts
";

/// mise の shim が、エージェントを起こす前に出す確認 (フォルダの信頼ではない)。
pub const MISE_TRUST: &str = "\
mise config files in ~/.herdr/worktrees/h/hc-calm-cedar-0a1b are not trusted. Trust them?

  Yes      No      All

←/→ toggle • y/n/a/enter submit
";
