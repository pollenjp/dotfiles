# agent-selector (略語 c・cs・a・x、別名 claude-selector・agy-selector・codex-selector):
# 組み立てるコマンド行をいつも見せ、その項目 (コマンド / アカウントと option) を矢印キーで選んで
# claude・agy・codex を起こす単一バイナリ。使い方は nix/README.md・win/README.md の「agent-selector」。
# 設計は dotfiles-private の docs/adr/132_agent_selector_* (前身は 087_claude_selector_*・
# 116_claude_selector_command_line_ui_*・131_claude_selector_as_c_effort_high_*)。
#
# 呼び出し:
#
#   agent-selector [OPTIONS] [<claude|agy|codex>] [EXTRA_ARGS...]
#   agent-selector [OPTIONS] -- [EXTRA_ARGS...]
#
# サブコマンド (<agent>) または -- とその前の option だけを解釈し、後ろは一切パースせずそのまま起動コマンドの末尾に付ける。
# サブコマンドを省略すると先頭に「エージェント」項目を出し、--yes で TUI を挟まない即起動、--prompt で初期プロンプトの差異吸収、
# --account / --permission / --effort / --model で初期値上書きもできる (dotfiles-private の ADR 173)。
# effort・model の既定は値を明示する (claude は --effort high --model claude-opus-5-6、codex は -c model_reasoning_effort="high"
# -m gpt-6.3-astra、agy は --model gemini-4-neon-high だけ。dotfiles-private の ADR 143)。「付けない」も選べ、選ぶと灰色の括弧
# ([--effort]・[--model] など) で出る。選択肢のモデルの一覧は repo skill pjp-agent-models-check で月 1 回点検する。
#
# 対話の shell では、選んだコマンド行を shell の history に入れる (上矢印で打ち直せる)。shell ごとの function agent-selector
# (fish・bash は shell/ の 2 つで、home には modules/agent-selector.nix が置く。PowerShell は win/powershell/dotfiles.ps1) が --emit-line <一時ファイル> を付けて呼び、
# selector は起こさずに組み立てた 1 行 (unix は bash・fish、Windows は PowerShell の書き方。src/quote.rs) を書いて 0 で終わる。
# function はその行を history に入れてから eval (PowerShell は Invoke-Expression) で打つ。設計は dotfiles-private の
# docs/adr/137_agent_selector_shell_history_* (ADR 132 の後続)。
#
#   claude: アカウント → effort → モデル → 権限 (--dangerously-skip-permissions) → Remote Control → 追加引数 ([+ args])
#   agy:    コマンド (agy-git / agy) → effort → モデル → 権限 (--dangerously-skip-permissions) → Remote Control → 追加引数 ([+ args])
#   codex:  コマンド (codex-git / codex) → effort → モデル → 権限 / サンドボックス (--dangerously-bypass-approvals-and-sandbox) → デーモン (--no-daemon) → Web 検索 → 追加引数 ([+ args])
#
# ←→ (h l) で項目を移り、↑↓ (j k) で値を選ぶと、すぐコマンド行に出る (+ キーでどの項目からでも追加引数入力へ移る)。Enter でどの項目からでも今のコマンド行のまま起こす
# (Esc・Ctrl+C でやめる)。unix は exec で置き換わる。
#
# Linux と Windows の両方に、この 1 つの crate を置く: Linux はこの package (home には modules/agent-selector.nix が
# claude.enable || agy.enable || codex.enable のホストに入れる)、Windows は CI (.github/workflows/agent-selector-release.yml) が
# crate の git の tree の hash ごとの Release に置いた exe を、runner の手順 agent-selector (win/runner/src/steps/agent_selector.rs) が
# 確かめて %LOCALAPPDATA%\dotfiles\bin\ に置く (無ければ同じ Cargo.lock で cargo build)。
#
#   - rustPlatform.buildRustPackage と Cargo.lock (cargoLock.lockFile)。crate の版は公開から 7 日以上経ったものに限る
#   - この package (home と packages.agent-selector) の build では cargo test を流さない (doCheck = false。各 PC の switch の build を
#     軽くするため)。試験は flake の checks の agent-selector-test (この package を doCheck = true に戻したもの。CI と nix flake check)
#     だけで流す (何を確かめるかは tests/*.rs の先頭)。agent-selector-lint は cargo fmt --check と cargo clippy -D warnings。
#     Windows の側は CI の win-runner が windows-latest で clippy と test を流す
#   - 直すときの道具は flake の devShells.agent-selector (cargo・rustc・clippy・rustfmt)
#   - 1 行を本物の bash・fish に読ませる試験 (tests/shell_line.rs) のために、fish を nativeCheckInputs に置き、shell が無ければ落ちるように
#     AGENT_SELECTOR_SHELL_TESTS=require を付ける (bash は stdenv にある)
{
  lib,
  rustPlatform,
  fish,
}:

rustPlatform.buildRustPackage {
  pname = "agent-selector";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./Cargo.toml
      ./Cargo.lock
      ./src
      ./tests
    ];
  };

  cargoLock.lockFile = ./Cargo.lock;

  # 試験は flake の checks の agent-selector-test だけで流す (上の頭のコメント)
  doCheck = false;
  nativeCheckInputs = [ fish ];
  env.AGENT_SELECTOR_SHELL_TESTS = "require";

  meta = {
    description = "claude・agy・codex のコマンドと option を矢印キーで選んで起こす (c / cs / a / x)";
    mainProgram = "agent-selector";
    platforms = lib.platforms.unix;
  };
}
