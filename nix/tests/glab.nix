# home/options.nix の dotfiles.glab.enable と、home/modules/packages.nix の pkgs.glab の入り方を評価時に確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、
# CI の `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。
# flake.nix の checks (glab-state) から呼ぶ。
#
# ## 確かめること
#
#   - minimum グループでは既定で dotfiles.glab.enable = false になり、home.packages に glab が入らない
#   - almost・all グループでは既定で dotfiles.glab.enable = true になり、home.packages に pkgs.glab が 1 つ入る
#   - minimum で dotfiles.glab.enable = true にすると home.packages に pkgs.glab が 1 つ入る
#   - all で dotfiles.glab.enable = false にすると home.packages に glab が入らない
#   - glab を有効にしても ~/.config/glab-cli/ の下を home.file で置かない (認証設定は glab auth login に任せる)
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  cfgWith =
    extra:
    (mkHome (
      {
        username = "tester";
        inherit system;
      }
      // extra
    )).config;

  minimum = cfgWith { group = "minimum"; };
  almost = cfgWith { group = "almost"; };
  all = cfgWith { group = "all"; };
  minimumOn = cfgWith {
    group = "minimum";
    modules = [ { dotfiles.glab.enable = true; } ];
  };
  allOff = cfgWith {
    group = "all";
    modules = [ { dotfiles.glab.enable = false; } ];
  };

  glabPkgs = cfg: builtins.filter (p: lib.getName p == "glab") cfg.home.packages;
  hasGlabConfigFile =
    cfg: builtins.any (lib.hasPrefix ".config/glab-cli/") (builtins.attrNames cfg.home.file);

  cases = [
    {
      name = "minimum では dotfiles.glab.enable が既定で false になり、glab が入らない";
      ok = !minimum.dotfiles.glab.enable && glabPkgs minimum == [ ];
    }
    {
      name = "almost では dotfiles.glab.enable が既定で true になり、pkgs.glab が 1 つ入る";
      ok =
        almost.dotfiles.glab.enable
        && builtins.length (glabPkgs almost) == 1
        && lib.getVersion (builtins.head (glabPkgs almost)) == lib.getVersion pkgs.glab;
    }
    {
      name = "all では dotfiles.glab.enable が既定で true になり、pkgs.glab が 1 つ入る";
      ok =
        all.dotfiles.glab.enable
        && builtins.length (glabPkgs all) == 1
        && lib.getVersion (builtins.head (glabPkgs all)) == lib.getVersion pkgs.glab;
    }
    {
      name = "minimum で dotfiles.glab.enable = true にすると pkgs.glab が 1 つ入る";
      ok = minimumOn.dotfiles.glab.enable && builtins.length (glabPkgs minimumOn) == 1;
    }
    {
      name = "all で dotfiles.glab.enable = false にすると glab が入らない";
      ok = !allOff.dotfiles.glab.enable && glabPkgs allOff == [ ];
    }
    {
      name = "glab を有効にしても ~/.config/glab-cli/ の下を home.file で管理しない";
      ok = !(hasGlabConfigFile almost) && !(hasGlabConfigFile all) && !(hasGlabConfigFile minimumOn);
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "glab-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "glab-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  touch $out
''
