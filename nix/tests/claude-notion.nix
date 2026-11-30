# home/options.nix の dotfiles.claude.notion.{profile,routes,override} から作られる
# ~/.local/state/dotfiles/claude-notion.json の中身と warnings を、評価時に確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、
# CI の `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。
# flake.nix の checks (claude-notion-state) から呼ぶ。
#
# ## 確かめること
#
#   - 既定は {"override":{},"profile":null,"routes":{}}
#   - 値を入れると、そのまま JSON に入る (キーの意味は claude-skills の resolver が持つ)
#   - devTracker.enable = true で profile が null なら warnings が出る。routes や override
#     だけあっても出る (profile が無いと、規則に当たらない repo と repo の外で止まるため)
#   - profile があれば warnings は出ない。devTracker.enable が既定 (false) か false なら、profile が null でも出ない
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  configWith =
    args:
    (mkHome (
      {
        username = "tester";
        inherit system;
        # Claude Code 一式と privateSkills (Dev Tracker に要る) は minimum に入らない (使うホストが足す) ので、作り物のホストで足す
        claude.enable = true;
        privateSkills.enable = true;
      }
      // args
    )).config;

  stateOf = cfg: builtins.fromJSON cfg.home.file.".local/state/dotfiles/notion.json".text;
  warnsAboutProfile = cfg: builtins.any (lib.hasInfix "dotfiles.notion.profile") cfg.warnings;

  byDefault = configWith { };
  # Dev Tracker を使うマシン (profile は null のまま)
  tracker = configWith { devTracker.enable = true; };
  filled = configWith {
    devTracker.enable = true;
    notion = {
      profile = "personal";
      routes = {
        "pollenjp/*" = "work";
      };
      override = {
        work = {
          devTracker.linkFromRepo = true;
        };
      };
    };
  };
  # 後方互換の旧キー (claude.devTracker / claude.notion) でも同じ JSON になる
  legacyFilled =
    (mkHome {
      username = "tester";
      inherit system;
      claude = {
        enable = true;
        privateSkills.enable = true;
        devTracker.enable = true;
        notion = {
          profile = "personal";
          routes = {
            "pollenjp/*" = "work";
          };
          override = {
            work = {
              devTracker.linkFromRepo = true;
            };
          };
        };
      };
    }).config;
  # claude = false でも agy = true なら notion.json が置かれる
  agyOnly =
    (mkHome {
      username = "tester";
      inherit system;
      notion.profile = "personal";
      modules = [ { dotfiles.agy.enable = true; } ];
    }).config;

  # Dev Tracker を使い、profile を選ばないまま、routes か override だけを入れたマシン
  onlyRoutes = configWith {
    devTracker.enable = true;
    notion.routes = {
      "pollenjp/*" = "work";
    };
  };
  onlyOverride = configWith {
    devTracker.enable = true;
    notion.override = {
      work = {
        devTracker.linkFromRepo = true;
      };
    };
  };

  # Dev Tracker を使わないマシン (profile は null のまま)
  noTracker = configWith { devTracker.enable = false; };

  cases = [
    {
      name = "既定の JSON は profile が null、routes と override が空";
      ok =
        stateOf byDefault == {
          profile = null;
          routes = { };
          override = { };
        };
    }
    {
      name = "値を入れると profile・routes・override がそのまま入る";
      ok =
        stateOf filled == {
          profile = "personal";
          routes = {
            "pollenjp/*" = "work";
          };
          override = {
            work = {
              devTracker = {
                linkFromRepo = true;
              };
            };
          };
        };
    }
    {
      name = "後方互換の旧キー (claude.notion / claude.devTracker) でも同じ JSON になる";
      ok = stateOf legacyFilled == stateOf filled && legacyFilled.dotfiles.devTracker.enable;
    }
    {
      name = "claude = false でも agy = true なら notion.json を置く";
      ok =
        !agyOnly.dotfiles.claude.enable
        && agyOnly.dotfiles.agy.enable
        && (stateOf agyOnly).profile == "personal";
    }
    {
      name = "devTracker.enable = true で profile が null なら warnings が出る";
      ok = warnsAboutProfile tracker;
    }
    {
      name = "profile があれば warnings は出ない";
      ok = !(warnsAboutProfile filled);
    }
    {
      name = "profile が null なら、routes や override だけあっても warnings が出る";
      ok = warnsAboutProfile onlyRoutes && warnsAboutProfile onlyOverride;
    }
    {
      name = "devTracker.enable = false なら、profile が null でも warnings は出ない";
      ok = !(warnsAboutProfile noTracker);
    }
    {
      name = "既定 (devTracker.enable = false) では、profile が null でも warnings は出ない";
      ok = !byDefault.dotfiles.devTracker.enable && !(warnsAboutProfile byDefault);
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "claude-notion-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "claude-notion-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  touch $out
''
