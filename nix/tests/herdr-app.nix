# home/options.nix の dotfiles.herdrApp.enable と、それが入れる herdr-app (home/modules/herdr-app.nix・pkgs/herdr-app) を、評価時に確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、
# CI の `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。
# flake.nix の checks (herdr-app-state) から呼ぶ。package の build (公式の Linux 版を落として autoPatchelfHook で直し、`herdr-app --version`
# を照らし、RUNPATH とフィードと包みを見る) は checks の herdr-app-test (Linux だけ)。releases.json の形は tests/herdr-core.nix が見る。
#
# ## 確かめること
#
#   - グループ all の Linux では既定で入る: home.packages に releases.json の app の版の herdr-app が 1 つある
#   - package は、その system の公式の版つき URL (app/<版>/herdr-app-linux-<arch>.tar.gz) を、releases.json の sha256 で落とす
#   - 包みのフィード: app/latest.json は app の版と Linux の 2 つの target (公式の版つき URL と releases.json の sha256)、core/latest.json は
#     core の版・generation と releases.json の 3 つの target (Windows は zip、Linux は tar.gz)
#   - minimum では既定で入らず、minimum に herdrCore.enable と herdrApp.enable を足すと入る
#   - herdrCore.enable = false なら、herdrApp.enable = true でも入らない (効く条件)
#   - enable = false なら入らない
#   - macOS では all でも既定で入らない。module の assertion は Linux でだけ通り、message は Linux のホストだけと言う
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  releases = lib.importJSON ../pkgs/herdr-core/releases.json;
  isLinux = pkgs.stdenv.hostPlatform.isLinux;

  configWith =
    group: modules:
    (mkHome {
      username = "tester";
      inherit system modules group;
    }).config;

  herdrApps = cfg: builtins.filter (p: (p.pname or "") == "herdr-app") cfg.home.packages;

  byDefault = configWith "all" [ ];
  minimum = configWith "minimum" [ ];
  minimumAdded = configWith "minimum" [
    {
      dotfiles.herdrCore.enable = true;
      dotfiles.herdrApp.enable = true;
    }
  ];
  noCore = configWith "all" [
    {
      dotfiles.herdrCore.enable = false;
      dotfiles.herdrApp.enable = true;
    }
  ];
  disabled = configWith "all" [ { dotfiles.herdrApp.enable = false; } ];

  # module を直に読んだときの assertion (home-manager は落ちた assertion があると config を読む時点で throw するので、ここで見る)
  moduleAssertions =
    (import ../home/modules/herdr-app.nix {
      config.dotfiles.herdrApp.enable = true;
      config.dotfiles.herdrCore.enable = true;
      inherit lib pkgs;
    }).config.content.assertions;

  shapeCases = [
    {
      name = "module の assertion は Linux でだけ通り、message は Linux のホストだけと言う";
      ok = builtins.all (
        a: a.assertion == isLinux && lib.hasInfix "Linux のホストだけ" a.message
      ) moduleAssertions;
    }
  ];

  linuxCases =
    let
      pkg = builtins.head (herdrApps byDefault);
      target = if system == "aarch64-linux" then "linux-aarch64" else "linux-x86_64";
      base = "https://releases.herdr.dev";
      appFeed = builtins.fromJSON pkg.appFeed;
      coreFeed = builtins.fromJSON pkg.coreFeed;
    in
    [
      {
        name = "Linux の all では既定で入る";
        ok = byDefault.dotfiles.herdrApp.enable;
      }
      {
        name = "home.packages に releases.json の app の版の herdr-app が 1 つある";
        ok = builtins.length (herdrApps byDefault) == 1 && pkg.version == releases.app.version;
      }
      {
        name = "package は、この system の公式の版つき URL を releases.json の sha256 で落とす";
        ok =
          pkg.src.urls == [ "${base}/app/${releases.app.version}/herdr-app-${target}.tar.gz" ]
          && pkg.src.outputHash == releases.app.sha256.${target};
      }
      {
        name = "フィードの app/latest.json は app の版と Linux の 2 つの target (公式の版つき URL と releases.json の sha256)";
        ok =
          appFeed.version == releases.app.version
          &&
            builtins.attrNames appFeed.targets == [
              "linux-aarch64"
              "linux-x86_64"
            ]
          && builtins.all (
            t:
            appFeed.targets.${t} == {
              url = "${base}/app/${releases.app.version}/herdr-app-${t}.tar.gz";
              sha256 = releases.app.sha256.${t};
            }
          ) (builtins.attrNames appFeed.targets);
      }
      {
        name = "フィードの core/latest.json は core の版・generation と releases.json の 3 つの target (Windows は zip)";
        ok =
          coreFeed.version == releases.core.version
          && coreFeed.generation == releases.core.generation
          && builtins.attrNames coreFeed.targets == builtins.attrNames releases.core.sha256
          &&
            coreFeed.targets.windows-x86_64.url
            == "${base}/core/${releases.core.version}/herdr-core-windows-x86_64.zip"
          &&
            coreFeed.targets.linux-x86_64.url
            == "${base}/core/${releases.core.version}/herdr-core-linux-x86_64.tar.gz"
          && builtins.all (t: coreFeed.targets.${t}.sha256 == releases.core.sha256.${t}) (
            builtins.attrNames releases.core.sha256
          );
      }
      {
        name = "包みは HERDR_RELEASES_URL をフィードの file:// の URL にする";
        ok =
          lib.hasInfix "--set HERDR_RELEASES_URL" pkg.installPhase
          && lib.hasInfix "file://$feed" pkg.installPhase;
      }
      {
        name = "minimum では既定で入らず、herdrCore.enable と herdrApp.enable を足すと入る";
        ok =
          !minimum.dotfiles.herdrApp.enable
          && herdrApps minimum == [ ]
          && builtins.length (herdrApps minimumAdded) == 1;
      }
      {
        name = "herdrCore.enable = false なら、herdrApp.enable = true でも入らない";
        ok = herdrApps noCore == [ ];
      }
      {
        name = "enable = false なら入らない";
        ok = herdrApps disabled == [ ];
      }
    ];

  darwinCases = [
    {
      name = "macOS では all でも既定で入らない";
      ok = !byDefault.dotfiles.herdrApp.enable && herdrApps byDefault == [ ];
    }
  ];

  cases = shapeCases ++ (if isLinux then linuxCases else darwinCases);

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "herdr-app-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "herdr-app-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  touch $out
''
