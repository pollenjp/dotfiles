# GitHub の token (PAT) の置き場の宣言 (dotfiles.github.tokens)。
#
# ~/.local/state/dotfiles/github-tokens.json に書き出す (宣言が無くても {"hosts":{}})。
# 値 (token) は持たない。gh は minimum の道具 (packages.nix) のため、どのホストでも常に書き出す。
# 中身の形と assertions は lib/github-tokens.nix。
{
  config,
  lib,
  ...
}:

let
  githubTokens = import ../../lib/github-tokens.nix { inherit lib; };
in
{
  assertions = githubTokens.assertions config.dotfiles.github.tokens;

  home.file.".local/state/dotfiles/github-tokens.json".text =
    githubTokens.stateText config.dotfiles.github.tokens;
}
