# home/options.nix の dotfiles.agents.videoOffer.autoStart.enable から作られる ~/.local/state/dotfiles/video-offer.json と、共通指示
# (~/.claude/CLAUDE.md・~/.gemini/AGENTS.md・~/.codex/AGENTS.md) の解説動画の節を確かめる。共通指示は pjp-render が build の
# ときに作るので、中身はこの check の build で確かめる (下の built)。ほかは評価時に確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、
# CI の `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。
# flake.nix の checks (claude-video-offer-state) から呼ぶ。
#
# ## 確かめること
#
#   - videoOffer.autoStart.enable の既定は false で、mkHome の claude 引数で true を渡せる
#   - video-offer.json は {"autoStart": <option の値>} で、改行で終わる。hook (video-offer-nudge.sh) がこれを読み、true のときだけ、
#     答えを待たずに作り始めるよう知らせる
#   - 共通指示の「解説動画を作るか聞く」の節はいつもある (作るかを聞く文を持つ)。答えを待たずに作り始める 1 行は、option が true の
#     ホストにだけあり (3 エージェントとも)、ほかの行は同じ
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

  # render した共通指示 (build の結果。中身は built で確かめる)
  md = cfg: cfg.home.file.".claude/CLAUDE.md".source;
  instructionFiles = [
    ".claude/CLAUDE.md"
    ".gemini/AGENTS.md"
    ".codex/AGENTS.md"
  ];
  state = cfg: cfg.home.file.".local/state/dotfiles/video-offer.json".text;
  overrides = cfg: cfg.home.file.".local/state/dotfiles/claude-skill-overrides.json".text;

  # 見出しの行があり、その前が空行 (shell の条件。build で流す)
  heading =
    h: file:
    "awk -v h=${lib.escapeShellArg h} 'prev == \"\" && $0 == h { f = 1 } { prev = $0 } END { exit !f }' ${file}";

  # 共通指示を 3 エージェントとも見るので、agy と Codex も入れる
  threeAgents = {
    modules = [
      {
        dotfiles.agy.enable = true;
        dotfiles.codex.enable = true;
      }
    ];
  };
  byDefault = configWith threeAgents;
  auto = configWith (threeAgents // { agents.videoOffer.autoStart.enable = true; });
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
  ];

  # render した CLAUDE.md (build の結果) の確かめ。script が 0 で終われば通る
  built = [
    {
      name = "3 エージェントの共通指示は、答えを待たずに作り始める 1 行を autoStart.enable = true のホストにだけ持ち、ほかの行は同じ";
      script = lib.concatMapStringsSep " && " (
        file:
        let
          off = byDefault.home.file.${file}.source;
          on = auto.home.file.${file}.source;
        in
        ''! grep -qF 答えを待たずに ${off} && test "$(grep -cF 答えを待たずに短尺を作り始める ${on})" = 1 && cmp ${off} <(grep -vF 答えを待たずに ${on})''
      ) instructionFiles;
    }
    {
      name = "どの組み合わせでも CLAUDE.md に「解説動画を作るか聞く」の節があり、作るかを聞く文を持つ";
      script =
        lib.concatMapStringsSep " && "
          (c: "${heading "## 解説動画を作るか聞く" (md c)} && grep -qF 解説動画を作るかを聞く ${md c}")
          [
            byDefault
            auto
            tracker
            noTracker
          ];
    }
    {
      name = "「タスク管理」の節は 3 択 (devTracker > ccPages > 無し)";
      script = ''
        ${heading "## タスク管理" (md tracker)} \
          && grep -qF pjp-dev-tracker ${md tracker} \
          && ! grep -qF pjp-cc-pages-tracker ${md tracker} \
          && ${heading "## タスク管理" (md trackerAndCcPages)} \
          && grep -qF pjp-dev-tracker ${md trackerAndCcPages} \
          && ! grep -qF pjp-cc-pages-tracker ${md trackerAndCcPages} \
          && ${heading "## タスク管理" (md ccPagesOnly)} \
          && grep -qF pjp-cc-pages-tracker ${md ccPagesOnly} \
          && ! grep -qF pjp-dev-tracker ${md ccPagesOnly} \
          && ! grep -qF '## タスク管理' ${md byDefault} \
          && ! grep -qF '## タスク管理' ${md noTracker}
      '';
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "claude-video-offer-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "claude-video-offer-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  ${lib.concatMapStrings (c: ''
    if { ${c.script}
    }; then
      echo ${lib.escapeShellArg "ok   ${c.name}"}
    else
      echo ${lib.escapeShellArg "FAIL ${c.name}"} >&2
      exit 1
    fi
  '') built}
  touch $out
''
