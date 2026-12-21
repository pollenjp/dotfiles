# home/options.nix の dotfiles.herdrApp.enable と、それが入れる herdr-app (home/modules/herdr-app.nix・pkgs/herdr-app)、dotfiles のキーと mod を
# 配るかの dotfiles.herdrApp.mods.enable・hub.enable と、それを setup の手順 bootstrap-herdr-app に渡す状態のファイルを、評価時に確かめる。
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
#   - mods.enable・hub.enable はグループでは on にならない (all でも false)。herdr-app を入れるホストには、その値の状態のファイル
#     (~/.local/state/dotfiles/herdr-app.json。{"hub":…,"mods":…,"version":1}) を置き、入れないホストには置かない
#   - hub.enable だけを書くと mods.enable も true (従う)。mods.enable だけを書くと hub は false のまま
#   - module の assertion: mods・hub を herdr-app を入れないホストで書くと止め、hub = true で mods = false と書くと止める
#   - mods.enable のホスト (hub.enable だけを書いたホストも) は、GNOME のワークスペースの左右の移動 (dconf の
#     org/gnome/desktop/wm/keybindings) を GNOME 50.4 の既定の並びの Ctrl+Alt+←→ だけ Ctrl+Super+←→ に替えて書き、mods.enable でない
#     ホストと macOS では書かない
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

  # setup の手順 bootstrap-herdr-app に渡す状態のファイルの中身 (置かなければ null)
  stateOf = cfg: cfg.home.file.".local/state/dotfiles/herdr-app.json".text or null;

  # GNOME のワークスペースを左右へ移るキーの dconf の値を、dconf に書く GVariant の字で (書かなければ null)
  gnomeWorkspaceKeys =
    cfg:
    let
      keys = cfg.dconf.settings."org/gnome/desktop/wm/keybindings" or null;
    in
    if keys == null then null else lib.mapAttrs (_: toString) keys;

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
  # ハブを持つ desktop のホストの形: minimum に herdr-core・herdr-app と hub.enable を足す
  hubAdded = configWith "minimum" [
    {
      dotfiles.herdrCore.enable = true;
      dotfiles.herdrApp.enable = true;
      dotfiles.herdrApp.hub.enable = true;
    }
  ];
  modsAdded = configWith "minimum" [
    {
      dotfiles.herdrCore.enable = true;
      dotfiles.herdrApp.enable = true;
      dotfiles.herdrApp.mods.enable = true;
    }
  ];

  # module を直に読んだときの assertion (home-manager は落ちた assertion があると config を読む時点で throw するので、ここで見る)。
  # message の字で、どの assertion かを引く
  assertionsWith =
    {
      app ? true,
      core ? true,
      mods ? false,
      hub ? false,
    }:
    (import ../home/modules/herdr-app.nix {
      config.dotfiles = {
        herdrApp = {
          enable = app;
          mods.enable = mods;
          hub.enable = hub;
        };
        herdrCore.enable = core;
      };
      inherit lib pkgs;
    }).config.assertions;
  assertionOn =
    infix: args:
    (builtins.head (builtins.filter (a: lib.hasInfix infix a.message) (assertionsWith args))).assertion;
  linuxOnly = "Linux のホストだけ";
  needsApp = "herdr-app を入れないホストです";
  hubNeedsMods = "dotfiles.herdrApp.mods.enable が false です";

  shapeCases = [
    {
      name = "module の assertion は Linux でだけ通り、message は Linux のホストだけと言う";
      ok = assertionOn linuxOnly { } == isLinux;
    }
    {
      name = "mods・hub を herdr-app を入れないホストで書くと止め、入れるホストなら通す";
      ok =
        !(assertionOn needsApp {
          app = false;
          mods = true;
        })
        && !(assertionOn needsApp {
          core = false;
          hub = true;
          mods = true;
        })
        && assertionOn needsApp {
          mods = true;
          hub = true;
        }
        && assertionOn needsApp { app = false; };
    }
    {
      name = "hub = true で mods = false と書くと止め、mods も true なら通す";
      ok =
        !(assertionOn hubNeedsMods { hub = true; })
        && assertionOn hubNeedsMods {
          hub = true;
          mods = true;
        }
        && assertionOn hubNeedsMods { mods = true; };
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
      {
        name = "mods.enable・hub.enable は all でも false で、herdr-app.json は両方 false";
        ok =
          !byDefault.dotfiles.herdrApp.mods.enable
          && !byDefault.dotfiles.herdrApp.hub.enable
          && stateOf byDefault == "{\"hub\":false,\"mods\":false,\"version\":1}\n";
      }
      {
        name = "hub.enable だけを書くと mods.enable も true で、herdr-app.json は両方 true";
        ok =
          hubAdded.dotfiles.herdrApp.mods.enable
          && stateOf hubAdded == "{\"hub\":true,\"mods\":true,\"version\":1}\n";
      }
      {
        name = "mods.enable だけを書くと hub は false のまま";
        ok = stateOf modsAdded == "{\"hub\":false,\"mods\":true,\"version\":1}\n";
      }
      {
        name = "herdr-app を入れないホストには herdr-app.json を置かない";
        ok = stateOf minimum == null && stateOf noCore == null && stateOf disabled == null;
      }
      {
        name = "mods.enable のホストは GNOME のワークスペースの左右を Ctrl+Super+←→ に替え、Ctrl+Alt+←→ を空ける";
        ok =
          let
            want = {
              switch-to-workspace-left = "@as ['<Super>Page_Up','<Super>KP_Prior','<Super><Alt>Left','<Control><Super>Left']";
              switch-to-workspace-right = "@as ['<Super>Page_Down','<Super>KP_Next','<Super><Alt>Right','<Control><Super>Right']";
            };
          in
          gnomeWorkspaceKeys modsAdded == want && gnomeWorkspaceKeys hubAdded == want;
      }
      {
        name = "mods.enable でないホストは GNOME のキーを書かない";
        ok = builtins.all (cfg: gnomeWorkspaceKeys cfg == null) [
          byDefault
          minimum
          minimumAdded
          noCore
          disabled
        ];
      }
    ];

  darwinCases = [
    {
      name = "macOS では all でも既定で入らない";
      ok =
        !byDefault.dotfiles.herdrApp.enable
        && herdrApps byDefault == [ ]
        && stateOf byDefault == null
        && gnomeWorkspaceKeys byDefault == null;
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
