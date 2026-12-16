# home/options.nix の dotfiles.claude.videoOffer.autoStart.enable から作られる
# ~/.local/state/dotfiles/claude-video-offer.json と、~/.claude/CLAUDE.md の解説動画の節を、評価時に確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、
# CI の `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。
# flake.nix の checks (claude-video-offer-state) から呼ぶ。
#
# ## 確かめること
#
#   - videoOffer.autoStart.enable の既定は false で、mkHome の claude 引数で true を渡せる
#   - claude-video-offer.json は {"autoStart": <option の値>} で、改行で終わる。hook (video-offer-nudge.sh) と
#     claude-skills の pjp-video-explainer-offer がこれを読み、true のときだけ答えを待たずに作り始める
#   - CLAUDE.md の「解説動画を作るか聞く」の節は option によらず同じで、いつもある (作るかを聞く文を持つ)
#   - claude-skill-overrides.json は pjp-cc-pages-tracker・pjp-dev-tracker・pjp-t3-hub だけを持ち、解説動画の skill を隠さない。
#     pjp-dev-tracker は既定 (devTracker.enable が false) で "off"、true で "on"。pjp-cc-pages-tracker は devTracker.enable = false かつ
#     ccPages.enable = true のときだけ "on"、それ以外は "off"。pjp-t3-hub はいつも "off" (Windows の T3 Code の会話だけが
#     T3 の Launch arguments の --settings で on にする)。「タスク管理」の節は devTracker.enable = true なら dev-tracker、
#     devTracker.enable = false && ccPages.enable = true なら cc-pages-tracker、どちらも false なら連結しない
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

  md = cfg: cfg.home.file.".claude/CLAUDE.md".text;
  state = cfg: cfg.home.file.".local/state/dotfiles/video-offer.json".text;
  overrides = cfg: cfg.home.file.".local/state/dotfiles/claude-skill-overrides.json".text;

  # 見出しの行があり、その前が空行
  heading = h: text: lib.hasInfix "\n\n${h}\n" text;

  byDefault = configWith { };
  auto = configWith { agents.videoOffer.autoStart.enable = true; };
  autoLegacy =
    (mkHome {
      username = "tester";
      inherit system;
      claude = {
        enable = true;
        privateSkills.enable = true;
        videoOffer.autoStart.enable = true;
      };
    }).config;
  tracker = configWith { devTracker.enable = true; };
  trackerAndCcPages = configWith {
    devTracker.enable = true;
    modules = [ { dotfiles.ccPages.enable = true; } ];
  };
  ccPagesOnly = configWith {
    devTracker.enable = false;
    modules = [ { dotfiles.ccPages.enable = true; } ];
  };
  noTracker = configWith { devTracker.enable = false; };

  cases = [
    {
      name = "videoOffer.autoStart.enable の既定は false";
      ok = !byDefault.dotfiles.agents.videoOffer.autoStart.enable;
    }
    {
      name = "mkHome の agents 引数 (および旧 claude 引数) で videoOffer.autoStart.enable = true を渡せる";
      ok =
        auto.dotfiles.agents.videoOffer.autoStart.enable
        && autoLegacy.dotfiles.agents.videoOffer.autoStart.enable;
    }
    {
      name = "既定の video-offer.json は autoStart が false";
      ok = builtins.fromJSON (state byDefault) == { autoStart = false; };
    }
    {
      name = "autoStart.enable = true の video-offer.json は autoStart が true";
      ok = builtins.fromJSON (state auto) == { autoStart = true; };
    }
    {
      name = "video-offer.json は改行で終わる";
      ok = lib.hasSuffix "\n" (state byDefault);
    }
    {
      name = "CLAUDE.md は autoStart.enable によらず同じ";
      ok = md byDefault == md auto;
    }
    {
      name = "どの組み合わせでも CLAUDE.md に「解説動画を作るか聞く」の節があり、作るかを聞く文を持つ";
      ok = builtins.all (c: heading "## 解説動画を作るか聞く" (md c) && lib.hasInfix "解説動画を作るかを聞く" (md c)) [
        byDefault
        auto
        tracker
        noTracker
      ];
    }
    {
      name = "claude-skill-overrides.json は pjp-cc-pages-tracker・pjp-dev-tracker・pjp-t3-hub だけで、解説動画の skill を隠さない";
      ok =
        builtins.fromJSON (overrides byDefault) == {
          "pjp-cc-pages-tracker" = "off";
          "pjp-dev-tracker" = "off";
          "pjp-t3-hub" = "off";
        }
        &&
          builtins.fromJSON (overrides tracker) == {
            "pjp-cc-pages-tracker" = "off";
            "pjp-dev-tracker" = "on";
            "pjp-t3-hub" = "off";
          }
        &&
          builtins.fromJSON (overrides trackerAndCcPages) == {
            "pjp-cc-pages-tracker" = "off";
            "pjp-dev-tracker" = "on";
            "pjp-t3-hub" = "off";
          }
        &&
          builtins.fromJSON (overrides ccPagesOnly) == {
            "pjp-cc-pages-tracker" = "on";
            "pjp-dev-tracker" = "off";
            "pjp-t3-hub" = "off";
          };
    }
    {
      name = "「タスク管理」の節は 3 択 (devTracker > ccPages > 無し)";
      ok =
        heading "## タスク管理" (md tracker)
        && lib.hasInfix "pjp-dev-tracker" (md tracker)
        && !lib.hasInfix "pjp-cc-pages-tracker" (md tracker)
        && heading "## タスク管理" (md trackerAndCcPages)
        && lib.hasInfix "pjp-dev-tracker" (md trackerAndCcPages)
        && !lib.hasInfix "pjp-cc-pages-tracker" (md trackerAndCcPages)
        && heading "## タスク管理" (md ccPagesOnly)
        && lib.hasInfix "pjp-cc-pages-tracker" (md ccPagesOnly)
        && !lib.hasInfix "pjp-dev-tracker" (md ccPagesOnly)
        && !lib.hasInfix "## タスク管理" (md byDefault)
        && !lib.hasInfix "## タスク管理" (md noTracker);
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "claude-video-offer-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "claude-video-offer-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  touch $out
''
