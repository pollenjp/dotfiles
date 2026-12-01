# claude・agy・codex のコマンドと option を矢印キーで選んで起こす単一バイナリ agent-selector
# (pkgs/agent-selector。略語 c・cs・a・x と別名 claude-selector・agy-selector・codex-selector は
# modules/fish.nix の abbr・modules/bash.nix の alias。dotfiles-private の ADR 132)。
#
# dotfiles.claude.enable・dotfiles.agy.enable・dotfiles.codex.enable のいずれかが true のホストに入れる
# (3 つとも false の minimum には入れない)。
#
# 対話の fish・bash で選んだコマンド行を history に入れる (上矢印で打ち直せる) ため、shell ごとに function agent-selector を置く
# (略語はどれも agent-selector <claude|agy|codex> に広がり、この function を呼ぶ)。function は selector に --emit-line を付けて
# 組み立てた 1 行を受け取り、history に入れてから打つ。中身と、何を history に入れないかは pkgs/agent-selector/shell/ の 2 つの
# ファイルの頭 (PowerShell の同じ function は win/powershell/dotfiles.ps1)。設計は dotfiles-private の ADR 137。
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.dotfiles;
  agentSelector = pkgs.callPackage ../../pkgs/agent-selector { };
in
{
  config = lib.mkIf (cfg.claude.enable || cfg.agy.enable || cfg.codex.enable) {
    home.packages = [ agentSelector ];

    # fish は ~/.config/fish/functions/<名前>.fish を、その名前のコマンドを打ったときに読む (PATH の agent-selector より先)
    xdg.configFile."fish/functions/agent-selector.fish".source =
      ../../pkgs/agent-selector/shell/agent-selector.fish;

    # bash の initExtra は ~/.bashrc の対話の bash だけが読む所に入る (shellAliases の alias c などと同じ所)
    programs.bash.initExtra = builtins.readFile ../../pkgs/agent-selector/shell/agent-selector.sh;
  };
}
