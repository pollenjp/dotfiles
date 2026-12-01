# agent-selector (略語 c・cs・a・x、別名 claude-selector・agy-selector・codex-selector):
# 組み立てるコマンド行をいつも見せ、その項目 (コマンド / アカウントと option) を矢印キーで選んで
# claude・agy・codex を起こす単一バイナリ。使い方は nix/README.md・win/README.md の「agent-selector」。
# 設計は dotfiles-private の docs/adr/132_agent_selector_* (前身は 087_claude_selector_*・
# 116_claude_selector_command_line_ui_*・131_claude_selector_as_c_effort_high_*)。
#
# 呼び出し:
#
#   agent-selector <claude|agy|codex> [EXTRA_ARGS...]
#
# 第 1 引数 (<agent>) のみを解釈し、第 2 引数以降は一切パースせずそのまま起動コマンドの末尾に付ける。
# 3 エージェントとも effort・model の既定は「付けない」(CLI 側の既定に任せる) とし、先頭付近に灰色の括弧
# ([--effort]・[--model] など) で並べてすぐ選べるようにする。
#
#   claude: アカウント → effort → モデル → 権限 (--dangerously-skip-permissions) → Remote Control
#   agy:    コマンド (agy-git / agy) → effort → モデル → 権限 (--dangerously-skip-permissions) → Remote Control
#   codex:  コマンド (codex-git / codex) → effort → モデル → 権限 / サンドボックス (--dangerously-bypass-approvals-and-sandbox) → デーモン (--no-daemon) → Web 検索
#
# ←→ (h l) で項目を移り、↑↓ (j k) で値を選ぶと、すぐコマンド行に出る。Enter でどの項目からでも今のコマンド行のまま起こす
# (Esc・Ctrl+C でやめる)。unix は exec で置き換わる。
#
# Linux と Windows の両方に、この 1 つの crate を置く: Linux はこの package (home には modules/agent-selector.nix が
# claude.enable || agy.enable || codex.enable のホストに入れる)、Windows は CI (.github/workflows/agent-selector-release.yml) が
# crate の git の tree の hash ごとの Release に置いた exe を、runner の手順 agent-selector (win/runner/src/steps/agent_selector.rs) が
# 確かめて %LOCALAPPDATA%\dotfiles\bin\ に置く (無ければ同じ Cargo.lock で cargo build)。
#
#   - rustPlatform.buildRustPackage と Cargo.lock (cargoLock.lockFile)。crate の版は公開から 7 日以上経ったものに限る
#   - build の中で cargo test を流す (何を確かめるかは tests/*.rs の先頭)。flake の checks の agent-selector-test はこの package
#     そのもの、agent-selector-lint は cargo fmt --check と cargo clippy -D warnings。Windows の側は CI の win-runner が
#     windows-latest で clippy と test を流す
#   - 直すときの道具は flake の devShells.agent-selector (cargo・rustc・clippy・rustfmt)
{
  lib,
  rustPlatform,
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

  meta = {
    description = "claude・agy・codex のコマンドと option を矢印キーで選んで起こす (c / cs / a / x)";
    mainProgram = "agent-selector";
    platforms = lib.platforms.unix;
  };
}
