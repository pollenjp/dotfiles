# files/claude/hooks/bash-hooks.sh (Claude Code の Bash の tool の hook の入口) と、入口が並べる hook が ~/.claude/hooks/ に置かれることを、
# 評価時に確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、
# CI の `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。
# flake.nix の checks (claude-bash-hooks-state) から呼ぶ。
#
# ## 確かめること
#
#   - 入口は ~/.claude/hooks/bash-hooks.sh に、repo の script から実行できるファイルとして置かれる (option は無く、どのホストにも置く。
#     登録は bootstrap-claude-hook.sh)
#   - 入口が並べる hook (dotfiles_hook_names) は、どれも同じディレクトリに repo の script から置かれる (入口は隣の hook を source するので、
#     1 つでも欠けると、その守りだけが黙って外れる)
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  cfg =
    (mkHome {
      username = "tester";
      inherit system;
      # Claude Code 一式は minimum に入らない (使うホストが足す) ので、作り物のホストで足す
      claude.enable = true;
    }).config;

  hooks = ../files/claude/hooks;
  placed = name: cfg.home.file.".claude/hooks/${name}.sh" or null;
  isRepoScript = name: placed name != null && "${(placed name).source}" == "${hooks + "/${name}.sh"}";

  # 入口の dotfiles_hook_names=(…) に並ぶ名前 (event ごとの並びを合わせたもの)
  names = lib.unique (
    lib.concatMap
      (
        m: lib.filter (w: w != "") (lib.splitString " " (lib.replaceStrings [ "\n" ] [ " " ] (lib.head m)))
      )
      (
        lib.filter lib.isList (
          builtins.split "dotfiles_hook_names=\\(([^)]*)\\)" (builtins.readFile (hooks + "/bash-hooks.sh"))
        )
      )
  );

  cases = [
    {
      name = "入口は ~/.claude/hooks/bash-hooks.sh に、repo の script から、実行できるファイルとして置かれる";
      ok = isRepoScript "bash-hooks" && (placed "bash-hooks").executable;
    }
    {
      name = "入口が並べる hook を読み取れる (${toString (lib.length names)} 個)";
      ok = lib.length names >= 9;
    }
  ]
  ++ map (name: {
    name = "入口が並べる ${name}.sh が隣に置かれる";
    ok = isRepoScript name;
  }) names;

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "claude-bash-hooks-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "claude-bash-hooks-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  touch $out
''
