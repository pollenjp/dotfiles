# home/options.nix の dotfiles.claude.gitViaGh.enable から作られるものと、Claude Code の Bash tool の
# shell (CLAUDE_CODE_SHELL) を、評価時に確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、
# CI の `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。
# flake.nix の checks (claude-env-state) から呼ぶ。
#
# ## 確かめること
#
#   - 既定は true
#   - ~/.local/state/dotfiles/claude-env.json の中身 (true / false それぞれ)。
#     nix/scripts/bootstrap-claude-env.sh がこれを ~/.claude/settings.json の env へ写す。
#     CLAUDE_CODE_SHELL は option によらず profile の bash (<home>/.nix-profile/bin/bash)。
#     CLAUDE_CODE_PLUGIN_PREFER_HTTPS は true のときだけ vars に "1" で入り、managedVars には
#     どちらでも載る (false にしたとき bootstrap が env から消す)。
#     Claude の会話からの feedback の送信を止める 2 つ (CLAUDE_CODE_SEND_FEEDBACK=0・DISABLE_FEEDBACK_COMMAND=1) と、
#     Claude Code の自動更新を止める 3 つ (DISABLE_AUTOUPDATER=1・DISABLE_INSTALLATION_CHECKS=1・FORCE_AUTOUPDATE_PLUGINS=1) は
#     option によらず vars に入る
#   - ~/.local/state/dotfiles/git-via-gh.json の中身 (true / false それぞれ)。setup の取得の git_github
#     (nix/scripts/) が jq を使わずに読むので、空白の無い {"enable":true} / {"enable":false} で、改行で終わる
#   - home.packages に gh が入る (true の前提)
#   - home.packages に bash が入る (CLAUDE_CODE_SHELL が指す profile の bin/bash の元)。
#     programs.bash.enable を false にしても、programs.bash.package を null にしても評価で止まる
#   - home.packages の claude-code は 1 つだけで、pkgs/claude-code (公式の release の build 済みの binary。版は
#     pkgs/claude-code/releases.json) のものになる。claude.enable = false (グループ minimum の既定) のホストには入らない
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  # modules は mkHome にそのまま渡す (option 以外の設定を足して確かめるとき)
  homeWith =
    args: modules:
    mkHome (
      {
        username = "tester";
        inherit system modules;
        # Claude Code 一式は minimum に入らない (使うホストが足す) ので、作り物のホストで足す
        claude.enable = true;
      }
      // args
    );
  configWith = args: (homeWith args [ ]).config;
  # Claude Code 一式を入れないホスト (グループ minimum の既定)
  minimum =
    (mkHome {
      username = "tester";
      inherit system;
      group = "minimum";
    }).config;
  # home.packages の claude-code。pkgs/claude-code は公式の build 済みの binary (sourceProvenance が binaryNativeCode)
  claudeCodePkgs = cfg: builtins.filter (p: lib.getName p == "claude-code") cfg.home.packages;
  claudeCodeReleases = lib.importJSON ../pkgs/claude-code/releases.json;
  isReleaseClaudeCode =
    p:
    lib.getVersion p == claudeCodeReleases.version
    && builtins.elem lib.sourceTypes.binaryNativeCode (p.meta.sourceProvenance or [ ]);

  textOf = cfg: cfg.home.file.".local/state/dotfiles/claude-env.json".text;
  viaGhOf = cfg: cfg.home.file.".local/state/dotfiles/git-via-gh.json".text;

  managed = [
    "commit.gpgsign"
    "tag.gpgsign"
    "url.https://github.com/.insteadOf"
    "credential.https://github.com.helper"
  ];
  base = [
    {
      k = "commit.gpgsign";
      v = "false";
    }
    {
      k = "tag.gpgsign";
      v = "false";
    }
  ];
  gh = [
    {
      k = "url.https://github.com/.insteadOf";
      v = "git@github.com:";
    }
    {
      k = "url.https://github.com/.insteadOf";
      v = "ssh://git@github.com/";
    }
    {
      k = "credential.https://github.com.helper";
      v = "!gh auth git-credential";
    }
  ];

  # dotfiles が持つ env の名前 (option によらず同じ)
  managedVars = [
    "CLAUDE_CODE_SHELL"
    "CLAUDE_CODE_PLUGIN_PREFER_HTTPS"
    "CLAUDE_CODE_SEND_FEEDBACK"
    "DISABLE_FEEDBACK_COMMAND"
    "DISABLE_AUTOUPDATER"
    "DISABLE_INSTALLATION_CHECKS"
    "FORCE_AUTOUPDATE_PLUGINS"
    "PJP_PR_ASSIGNEE"
  ];
  # option によらない vars
  vars = {
    # Bash tool の shell。mkHome の既定の home (/home/<名前>、darwin は /Users/<名前>) の profile の bash
    CLAUDE_CODE_SHELL =
      if lib.hasSuffix "darwin" system then
        "/Users/tester/.nix-profile/bin/bash"
      else
        "/home/tester/.nix-profile/bin/bash";
    # Claude の会話からの feedback の送信 (Claude が下書きする feedback と /feedback・/bug・/share) を止める
    CLAUDE_CODE_SEND_FEEDBACK = "0";
    DISABLE_FEEDBACK_COMMAND = "1";
    # Claude Code の自動更新を止め (版は nix/pkgs/claude-code/releases.json)、native の置き場所の警告を出さず、plugin の自動更新は続ける
    DISABLE_AUTOUPDATER = "1";
    DISABLE_INSTALLATION_CHECKS = "1";
    FORCE_AUTOUPDATE_PLUGINS = "1";
  };
  # true のときだけ足す (plugin の marketplace と plugin を https で取る)
  varsGh = vars // {
    CLAUDE_CODE_PLUGIN_PREFER_HTTPS = "1";
  };

  byDefault = configWith { };
  disabled = configWith { agents.gitViaGh.enable = false; };
  disabledLegacy =
    (mkHome {
      username = "tester";
      inherit system;
      claude = {
        enable = true;
        gitViaGh.enable = false;
      };
    }).config;

  # programs.bash.package を null にした設定と、programs.bash を止めた設定 (bash.nix が enable = true と
  # 書いているので mkForce で上書きする)。どちらも profile に bash が入らない。
  # 評価 (.config を読む) で止まれば success が false になる
  noBashPackage = builtins.tryEval (
    (homeWith { } [ { programs.bash.package = null; } ]).config.home.username
  );
  noBashEnable = builtins.tryEval (
    (homeWith { } [ { programs.bash.enable = lib.mkForce false; } ]).config.home.username
  );

  cases = [
    {
      name = "gitViaGh.enable の既定は true (旧 claude.gitViaGh.enable も互換動作)";
      ok = byDefault.dotfiles.agents.gitViaGh.enable && !disabledLegacy.dotfiles.agents.gitViaGh.enable;
    }
    {
      name = "既定 (true) の状態ファイルは無署名の 2 組と HTTPS の 3 組で、管理キーは 4 つ。CLAUDE_CODE_SHELL は profile の bash、CLAUDE_CODE_PLUGIN_PREFER_HTTPS は 1、CLAUDE_CODE_SEND_FEEDBACK は 0、DISABLE_FEEDBACK_COMMAND は 1、自動更新を止める 3 つは 1";
      ok =
        builtins.fromJSON (textOf byDefault) == {
          inherit managed managedVars;
          gitConfig = base ++ gh;
          vars = varsGh;
        };
    }
    {
      name = "false の状態ファイルは無署名の 2 組だけで、管理キーは 4 つのまま。CLAUDE_CODE_SHELL と feedback を止める 2 つと自動更新を止める 3 つは変わらず、CLAUDE_CODE_PLUGIN_PREFER_HTTPS は vars に無い (managedVars には残る)";
      ok =
        builtins.fromJSON (textOf disabled) == {
          inherit managed managedVars vars;
          gitConfig = base;
        };
    }
    {
      name = "状態ファイルは改行で終わる";
      ok = lib.hasSuffix "\n" (textOf byDefault);
    }
    {
      name = "git-via-gh.json は既定 (true) で {\"enable\":true}、false で {\"enable\":false}。改行で終わる";
      ok = viaGhOf byDefault == "{\"enable\":true}\n" && viaGhOf disabled == "{\"enable\":false}\n";
    }
    {
      name = "home.packages に gh が入る";
      ok = builtins.any (p: lib.getName p == "gh") byDefault.home.packages;
    }
    {
      name = "home.packages に bash (bash-interactive) が入る";
      ok = builtins.any (p: lib.getName p == "bash-interactive") byDefault.home.packages;
    }
    {
      name = "claude-code の package は pkgs/claude-code (公式の release の build 済みの binary。版は releases.json) の 1 つだけで、minimum には入らない";
      ok =
        claudeCodePkgs minimum == [ ]
        && builtins.length (claudeCodePkgs byDefault) == 1
        && builtins.all isReleaseClaudeCode (claudeCodePkgs byDefault);
    }
    {
      name = "programs.bash.package を null にすると評価で止まる";
      ok = !noBashPackage.success;
    }
    {
      name = "programs.bash.enable を false にすると評価で止まる";
      ok = !noBashEnable.success;
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "claude-env-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "claude-env-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  touch $out
''
