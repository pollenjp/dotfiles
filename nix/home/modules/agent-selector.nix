# claude・agy・codex のコマンドと option を矢印キーで選んで起こす単一バイナリ agent-selector
# (pkgs/agent-selector。略語 c・cs・a・x と別名 claude-selector・agy-selector・codex-selector は
# modules/fish.nix の abbr・modules/bash.nix の alias。dotfiles-private の ADR 132)。
#
# dotfiles.claude.enable・dotfiles.agy.enable・dotfiles.codex.enable のいずれかが true のホストに入れる
# (3 つとも false の minimum には入れない)。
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
  };
}
