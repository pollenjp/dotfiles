# home/options.nix の dotfiles.agents.prAssignee (このホストで PR を作るときの既定 Assignee) から作られる
# ~/.local/state/dotfiles/pr-assignee.json、および各エージェント (claude-env.json・agy-git・codex-git・herdr-core) への
# 環境変数 PJP_PR_ASSIGNEE の受け渡しと、書けない値で評価が止まることを、評価時に確かめる。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、
# CI の `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。
# flake.nix の checks (pr-assignee-state) から呼ぶ。
#
# ## 確かめること
#
#   - 既定 (null) では pr-assignee.json は {"assignee":null} と改行だけ。claude-env.json の managedVars に PJP_PR_ASSIGNEE が
#     入り vars には入らない。agy-git・codex-git・herdr-core には PJP_PR_ASSIGNEE を渡さない
#   - mkHome の agents 引数 (agents.prAssignee) でも modules (dotfiles.agents.prAssignee) でも同じ設定を書ける
#   - 設定時 ("alice"・"@me") は pr-assignee.json にその値が入り、claude-env.json の vars・agy-git・codex-git・herdr-core
#     (Linux だけ。wrapper と HC_LOGIN_CAPTURE の bash/fish login 初期化。gitViaGh.enable = false でも) に PJP_PR_ASSIGNEE が入る
#   - 境界値 ("a"・"1"・"a-b"・39 字・"@me"・"Alice-1") は通り、不正な値 (""・"-alice"・"alice-"・"a_b"・"@other"・40 字・空白あり) は
#     評価で止まる (エージェントを入れない minimum のホストでも assertion で止まる)
#   - エージェントを入れない minimum には pr-assignee.json を置かず、agy 単独・codex 単独のホストには置く
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  homeWith =
    agents: modules:
    mkHome {
      username = "tester";
      inherit system modules agents;
      claude.enable = true;
    };
  configWith = agents: (homeWith agents [ ]).config;

  file = ".local/state/dotfiles/pr-assignee.json";
  claudeEnvFile = ".local/state/dotfiles/claude-env.json";
  text = cfg: cfg.home.file.${file}.text;
  claudeEnvOf = cfg: builtins.fromJSON cfg.home.file.${claudeEnvFile}.text;
  isLinux = pkgs.stdenv.hostPlatform.isLinux;

  rejects =
    prAssignee:
    !(builtins.tryEval (
      builtins.deepSeq (text (configWith {
        inherit prAssignee;
      })) true
    )).success;

  byDefault = configWith { };
  alice = configWith { prAssignee = "alice"; };
  atMe = configWith { prAssignee = "@me"; };
  viaModules = (homeWith { } [ { dotfiles.agents.prAssignee = "alice"; } ]).config;

  allWithAlice =
    (mkHome {
      username = "tester";
      inherit system;
      group = "all";
      notion.profile = "personal";
      agents.prAssignee = "alice";
    }).config;

  allNoGitViaGhWithAlice =
    (mkHome {
      username = "tester";
      inherit system;
      group = "all";
      notion.profile = "personal";
      agents = {
        gitViaGh.enable = false;
        prAssignee = "alice";
      };
    }).config;

  allDefault =
    (mkHome {
      username = "tester";
      inherit system;
      group = "all";
      notion.profile = "personal";
    }).config;

  minimumNoAgent =
    (mkHome {
      username = "tester";
      inherit system;
      group = "minimum";
    }).config;

  agyOnly =
    (mkHome {
      username = "tester";
      inherit system;
      group = "minimum";
      agents.prAssignee = "alice";
      modules = [ { dotfiles.agy.enable = true; } ];
    }).config;

  codexOnly =
    (mkHome {
      username = "tester";
      inherit system;
      group = "minimum";
      agents.prAssignee = "alice";
      modules = [ { dotfiles.codex.enable = true; } ];
    }).config;

  pkgByName = cfg: name: lib.findFirst (p: (p.pname or p.name or "") == name) null cfg.home.packages;

  pkgText =
    cfg: name:
    let
      p = pkgByName cfg name;
    in
    if p == null then "" else p.text or "";

  cases = [
    {
      name = "既定 (null) では pr-assignee.json は {\"assignee\":null} と改行だけ";
      ok = text byDefault == "{\"assignee\":null}\n";
    }
    {
      name = "既定 (null) では claude-env.json の managedVars に PJP_PR_ASSIGNEE が入り vars には入らない";
      ok =
        let
          e = claudeEnvOf byDefault;
        in
        builtins.elem "PJP_PR_ASSIGNEE" e.managedVars && !(e.vars ? PJP_PR_ASSIGNEE);
    }
    {
      name = "mkHome の agents.prAssignee = \"alice\" で pr-assignee.json と claude-env.json に値が入る";
      ok =
        text alice == "{\"assignee\":\"alice\"}\n" && (claudeEnvOf alice).vars.PJP_PR_ASSIGNEE == "alice";
    }
    {
      name = "agents.prAssignee = \"@me\" で pr-assignee.json と claude-env.json に \"@me\" が入る";
      ok = text atMe == "{\"assignee\":\"@me\"}\n" && (claudeEnvOf atMe).vars.PJP_PR_ASSIGNEE == "@me";
    }
    {
      name = "modules の dotfiles.agents.prAssignee でも mkHome の引数と同じになる";
      ok = text viaModules == text alice && (claudeEnvOf viaModules).vars.PJP_PR_ASSIGNEE == "alice";
    }
    {
      name = "agy-git・codex-git は設定時のみ PJP_PR_ASSIGNEE を export する";
      ok =
        !(lib.hasInfix "PJP_PR_ASSIGNEE" (pkgText allDefault "agy-git"))
        && !(lib.hasInfix "PJP_PR_ASSIGNEE" (pkgText allDefault "codex-git"))
        && lib.hasInfix "export PJP_PR_ASSIGNEE=${lib.escapeShellArg "alice"}" (
          pkgText allWithAlice "agy-git"
        )
        && lib.hasInfix "export PJP_PR_ASSIGNEE=${lib.escapeShellArg "alice"}" (
          pkgText allWithAlice "codex-git"
        );
    }
    {
      name = "minimum (エージェントなし) には pr-assignee.json を置かず、agy 単独・codex 単独には置く";
      ok =
        !(minimumNoAgent.home.file ? ${file})
        && text agyOnly == "{\"assignee\":\"alice\"}\n"
        && text codexOnly == "{\"assignee\":\"alice\"}\n";
    }
    {
      name = "境界値 (1 字・39 字・ハイフン含む・大文字含む・@me) は通る";
      ok = builtins.all (v: !(rejects v)) [
        "@me"
        "a"
        "1"
        "a-b"
        "Alice-1"
        "a23456789012345678901234567890123456789"
      ];
    }
    {
      name = "不正な値 (空・先頭/末尾ハイフン・アンダースコア・@other・40 字・空白) は評価で止まる";
      ok = builtins.all rejects [
        ""
        "-alice"
        "alice-"
        "a_b"
        "@other"
        "a234567890123456789012345678901234567890"
        "alice bob"
      ];
    }
    {
      name = "エージェントを入れない minimum のホストでも不正な prAssignee は評価で止まる";
      ok =
        !(builtins.tryEval (
          builtins.deepSeq
            (mkHome {
              username = "tester";
              inherit system;
              group = "minimum";
              agents.prAssignee = "bad_user";
            }).config.home.file.".local/state/dotfiles/git-via-gh.json".text
            true
        )).success;
    }
  ]
  ++ lib.optionals isLinux [
    {
      name = "herdr-core は既定では PJP_PR_ASSIGNEE を渡さず、設定時は wrapper と HC_LOGIN_CAPTURE の bash/fish 初期化に渡す";
      ok =
        let
          hcDefault = pkgByName allDefault "herdr-core";
          hcAlice = pkgByName allWithAlice "herdr-core";
          hcNoGhAlice = pkgByName allNoGitViaGhWithAlice "herdr-core";
        in
        hcDefault.prAssignee == null
        && !(lib.hasInfix "PJP_PR_ASSIGNEE" hcDefault.installPhase)
        && !(lib.hasInfix "PJP_PR_ASSIGNEE" allDefault.programs.bash.profileExtra)
        && !(lib.hasInfix "PJP_PR_ASSIGNEE" allDefault.programs.fish.loginShellInit)
        && hcAlice.prAssignee == "alice"
        && lib.hasInfix "--set PJP_PR_ASSIGNEE" hcAlice.installPhase
        && lib.hasInfix "export PJP_PR_ASSIGNEE=${lib.escapeShellArg "alice"}" allWithAlice.programs.bash.profileExtra
        && lib.hasInfix "set -gx PJP_PR_ASSIGNEE ${lib.escapeShellArg "alice"}" allWithAlice.programs.fish.loginShellInit
        && hcNoGhAlice.prAssignee == "alice"
        && lib.hasInfix "HC_LOGIN_CAPTURE" allNoGitViaGhWithAlice.programs.bash.profileExtra
        && lib.hasInfix "export PJP_PR_ASSIGNEE=${lib.escapeShellArg "alice"}" allNoGitViaGhWithAlice.programs.bash.profileExtra
        && lib.hasInfix "HC_LOGIN_CAPTURE" allNoGitViaGhWithAlice.programs.fish.loginShellInit
        && lib.hasInfix "set -gx PJP_PR_ASSIGNEE ${lib.escapeShellArg "alice"}" allNoGitViaGhWithAlice.programs.fish.loginShellInit;
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "pr-assignee-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "pr-assignee-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  touch $out
''
