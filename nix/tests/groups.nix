# 設定グループ (dotfiles.group。道具の集合) と道具の switch の既定を、lib/groups.nix の表と突き合わせて評価時に確かめる
# (dotfiles-private の docs/adr/109_host_groups_minimum_all_*)。
#
# 合わなければ assert で評価が止まり、外れた項目の名前が出る。評価で止まるので、CI の
# `nix flake check --all-systems --no-build` (全 system の評価) でも落ちる。flake.nix の checks (groups-state) から呼ぶ。
#
# ## 確かめること
#
#   - 表の各道具の既定が、環境の組 4 つ (WSL・WSL で Windows のユーザー名を書かない・WSL でない Linux・macOS) と 3 つのグループ
#     (minimum・almost・all) のどれでも「グループに入る && 全部の環境の条件 && 全部の効く条件の値」になる (従う道具 (follows) は、
#     従う先の道具の値)。options.nix の既定の式と表がずれたら、ここで落ちる
#   - almost・all を選んだホストは、4 つの組のどれでも世代の derivation (activationPackage の drvPath) まで評価できる (グループの既定から
#     来た値で assertion が起きず、その system に無い package も入らない)
#   - 表の minimum に入る道具は osCaBundle・cleanup で、minimum ではどのマシンでもその 2 つが on。runner だけの道具は groups.json の
#     minimum で全部 off (Windows の Chrome (windowsChrome) も all だけ)
#   - 表の option が全部ホストの options.dotfiles にあり、bool の option
#   - グループを書かないホストと group = "minimum" のホストで、表の全 option の値が同じ
#   - group.json は version 2・group・表の key を全部持つ tools だけで、改行で終わる (段の tiers は無い)
#   - 道具を 1 つ足せる (group = "minimum" と claude.enable = true で、claude だけが minimum の外で on)
#   - linger は herdrCore に従う: minimum に herdrCore だけを足すと linger も on、all で herdrCore を外すと off。linger だけを書くこともできる
#   - 依存の assertion は今のまま: minimum で devTracker.enable = true だけを書くと評価で止まり、claude.enable と claude.privateSkills.enable
#     も書けば通る。herdr.hub.enable (Windows の runner だけが読む) は何も要らない (minimum に herdr.hub.enable だけを書いても通る)
#   - やめた switch (herdr.enable・devTracker.inbox.enable と、その旧名 claude.devTracker.inbox.enable) は、書いても評価が止まらず、
#     書いた switch ごとに「はやめました」の警告が 1 つ出る。書かなければ出ない
#   - やめた dotfiles.wsl.windowsFiles (WSL から win/ を配る仕組み) は、下のどの名前を書いても評価が止まらず、警告が 1 つ出る
#   - ホストが素の値で書いた環境の誤り (WSL でないのに wsl.exeExecTrace.enable = true) は、今までどおり評価で止まる
#   - やめたグループの名前 (personal・company・client)・知らないグループ ("customer")・やめた段の switch (aiTools.enable・
#     personalAccounts.enable) は評価で止まる
#   - runnerTools は全部が表の道具か runner だけの道具 (runnerOnlyTools) で、表の runner の印と runner だけの道具の数の和 (54)
#   - runner の groups.json (lib.windowsGroups) は、表の道具と runner だけの道具 (windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval・windowsVsCode・windowsPjpd・pjpPrivateRepos・windowsGh など) を持つ。
#     minimum は全部 false、almost は windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval・windowsVsCode だけ false でほかは true、all は全部 true (group.json の tools には入らない)
#   - groups.json は version 4 で、runner の止める条件 (requires) は privateSkills・opReasonSshRelay が pjpPrivateRepos、pjpPrivateRepos が
#     windowsGh、herdrHub が windowsHerdr、devTracker が privateSkills、windowsAgy が windowsChrome (並びは名前の順)。わけ (requiresWhy) は同じ組を持ち、文が空でない。
#     pjpPrivateRepos に頼る道具に herdrHub は無い。止める条件の道具と要る道具は全部 runnerTools にある
#   - herdrHub の runner の側の依存は Linux の既定を変えない: all の Linux のホストで herdr.hub.enable は on、minimum では off (Nix の
#     requires は持たない)
#   - groups.json の skills は、ハブと子の土台の skill 4 つ (pjp-hc-child・pjp-hc-hub・pjp-hc-hub-panel・pjp-hc-hub-panel-qa) と hc の pack の入口 (pjp-pack-hc)
#     が Windows は herdrHub、Linux は herdrCore。Orca のハブの skill (pjp-orca-hub) は Windows は windowsOrca と herdrHub、Linux は herdrCore。
#     Windows 画面設定レシピ (pjp-dotfiles-gui-setup) は Windows は windowsCuaDriver、Linux は空 (Linux ホストでは出さない)。
#     表の windows の key は runnerTools に、linux の key は表 (tools) にある。linuxSkillOn は herdrCore の値に従い、Windows 専用は false、表に無い skill はいつも true
{
  lib,
  pkgs,
  mkHome,
  system,
  windowsGroups,
}:

let
  groups = import ../lib/groups.nix;

  hostWith =
    args:
    mkHome (
      {
        username = "tester";
        inherit system;
      }
      // args
    );
  cfgOf = args: (hostWith args).config;
  optionsOf = args: (hostWith args).options;

  valueOf = cfg: t: lib.getAttrFromPath t.option cfg.dotfiles;
  values = cfg: map (t: valueOf cfg t) groups.tools;
  toolNamed = key: builtins.head (builtins.filter (t: t.key == key) groups.tools);

  # 環境の組 (グループのほかは書かない)。system はどの組も書く (WSL と Linux の組は x86_64-linux。check の system が macOS でも、
  # WSL の組を macOS で組まない)。system が違う組も評価だけなら、どの system のランナーでも流せる
  envs = {
    wsl = {
      system = "x86_64-linux";
      wsl = {
        enable = true;
        windowsUserName = "user";
      };
    };
    wsl-nouser = {
      system = "x86_64-linux";
      wsl.enable = true;
    };
    linux = {
      system = "x86_64-linux";
    };
    darwin = {
      system = "aarch64-darwin";
    };
  };

  # 表から決まる既定: グループに入る && 全部の環境の条件 && 全部の効く条件の値 (従う道具は従う先の値)
  expected =
    group: cfg: isLinux: t:
    if t.follows != null then
      valueOf cfg (toolNamed t.follows)
    else
      groups.inGroup group t
      && builtins.all (groups.envHolds {
        cfg = cfg.dotfiles;
        inherit isLinux;
      }) t.env
      && builtins.all (p: lib.getAttrFromPath p cfg.dotfiles) t.requires;

  combos = lib.concatMap (
    envName:
    map (group: {
      inherit envName group;
      args = envs.${envName} // {
        inherit group;
      };
    }) groups.groupNames
  ) (builtins.attrNames envs);

  mismatches = lib.concatMap (
    c:
    let
      h = hostWith c.args;
      isLinux = lib.hasSuffix "-linux" (c.args.system or system);
    in
    map (t: "${t.key} (${c.group}・${c.envName})") (
      builtins.filter (t: valueOf h.config t != expected c.group h.config isLinux t) groups.tools
    )
  ) combos;

  # home-manager は assertion が落ちていると config を読んだ時点で throw する ("Failed assertions")
  evaluates = args: (builtins.tryEval (cfgOf args).home.username).success;
  throwsOn = v: !(builtins.tryEval (builtins.deepSeq v true)).success;

  # 世代の derivation まで評価できるか (assertion のほか、その system に無い package の誤りも見る。build はしない)
  drvEvaluates =
    args: (builtins.tryEval (builtins.seq (hostWith args).activationPackage.drvPath true)).success;

  allStops = builtins.filter (n: !(drvEvaluates (envs.${n} // { group = "all"; }))) (
    builtins.attrNames envs
  );
  almostStops = builtins.filter (n: !(drvEvaluates (envs.${n} // { group = "almost"; }))) (
    builtins.attrNames envs
  );

  unset = cfgOf { };
  minimum = cfgOf { group = "minimum"; };
  all = cfgOf { group = "all"; };

  json = cfg: builtins.fromJSON cfg.home.file.".local/state/dotfiles/group.json".text;
  jsonText = cfg: cfg.home.file.".local/state/dotfiles/group.json".text;

  onIn = cfg: map (t: t.key) (builtins.filter (t: valueOf cfg t) groups.tools);
  minimumKeys = map (t: t.key) (builtins.filter (t: t.minimum) groups.tools);

  missingOptions = builtins.filter (
    t:
    let
      o = lib.attrByPath t.option null (optionsOf { }).dotfiles;
    in
    !(lib.isOption o && o.type.name == "bool")
  ) groups.tools;

  cases = [
    {
      name =
        "表の各道具の既定が、環境の組 4 つと 3 つのグループ (minimum・almost・all) で「グループに入る && 環境の条件 && 効く条件」になる"
        + lib.optionalString (mismatches != [ ]) " (ずれ: ${lib.concatStringsSep "・" mismatches})";
      ok = mismatches == [ ];
    }
    {
      name =
        "almost・all を選んだホストは、環境の組 4 つのどれでも世代の derivation まで評価できる"
        + lib.optionalString (allStops != [ ]) " (all 止まる組: ${lib.concatStringsSep "・" allStops})"
        + lib.optionalString (almostStops != [ ]) " (almost 止まる組: ${lib.concatStringsSep "・" almostStops})";
      ok = allStops == [ ] && almostStops == [ ];
    }
    {
      name = "表の minimum に入る道具は osCaBundle・cleanup で、minimum ではどのマシンでもその 2 つが on (runner だけの道具は groups.json の minimum で全部 off)";
      ok =
        minimumKeys == [
          "osCaBundle"
          "cleanup"
        ]
        && onIn minimum == minimumKeys
        && onIn (cfgOf (envs.wsl // { group = "minimum"; })) == minimumKeys
        && builtins.all (r: !windowsGroups.groups.minimum.tools.${r.key}) groups.runnerOnlyTools;
    }
    {
      name =
        "表の option が全部ホストにあり、bool"
        +
          lib.optionalString (missingOptions != [ ])
            " (無い・bool でない: ${lib.concatMapStringsSep "・" (t: t.key) missingOptions})";
      ok = missingOptions == [ ];
    }
    {
      name = "グループを書かないホストと group = \"minimum\" で、グループは minimum、表の全 option の値が同じ";
      ok = unset.dotfiles.group == "minimum" && values unset == values minimum;
    }
    {
      name = "group.json は version 2・group・表の key (と互換の claudePrivateSkills) を持つ tools だけで、改行で終わる";
      ok =
        let
          j = json all;
        in
        builtins.attrNames j == [
          "group"
          "tools"
          "version"
        ]
        && j.version == 2
        && j.group == "all"
        &&
          builtins.attrNames j.tools
          == lib.sort (a: b: a < b) (map (t: t.key) groups.tools ++ [ "claudePrivateSkills" ])
        && j.tools.claudePrivateSkills == j.tools.privateSkills
        && lib.hasSuffix "\n" (jsonText all);
    }
    {
      name = "group = \"minimum\" と claude.enable = true で、minimum の外の道具は claude だけが on";
      ok =
        onIn (cfgOf {
          group = "minimum";
          claude.enable = true;
        }) == onIn minimum ++ [ "claude" ];
    }
    {
      name = "linger は herdrCore に従う (minimum に herdrCore を足すと on、all で herdrCore を外すと off、linger だけも書ける)";
      ok =
        let
          # herdr-core は Linux のホストだけ (macOS で on にすると assertion で止まる)。評価だけなので、どの system の check でも Linux で組む
          coreOnly = cfgOf {
            system = "x86_64-linux";
            group = "minimum";
            modules = [ { dotfiles.herdrCore.enable = true; } ];
          };
          allNoCore = cfgOf {
            system = "x86_64-linux";
            group = "all";
            modules = [ { dotfiles.herdrCore.enable = false; } ];
          };
          lingerOnly = cfgOf {
            system = "x86_64-linux";
            group = "minimum";
            modules = [ { dotfiles.linger.enable = true; } ];
          };
        in
        (toolNamed "linger").follows == "herdrCore"
        && !minimum.dotfiles.linger.enable
        && coreOnly.dotfiles.linger.enable
        && !allNoCore.dotfiles.linger.enable
        && lingerOnly.dotfiles.linger.enable
        && !lingerOnly.dotfiles.herdrCore.enable;
    }
    {
      name = "minimum で devTracker.enable = true だけを書くと評価で止まる";
      ok =
        !(evaluates {
          group = "minimum";
          devTracker.enable = true;
        });
    }
    {
      name = "minimum でも claude.enable・privateSkills.enable と書けば devTracker.enable = true が通る";
      ok = evaluates {
        group = "minimum";
        claude.enable = true;
        privateSkills.enable = true;
        devTracker.enable = true;
        notion.profile = "work";
      };
    }
    {
      name = "herdr.hub.enable は何も要らない (minimum に herdr.hub.enable だけを書いても通る)";
      ok = evaluates {
        group = "minimum";
        modules = [ { dotfiles.herdr.hub.enable = true; } ];
      };
    }
    {
      name = "やめた switch (herdr.enable・devTracker.inbox.enable と旧名) は書いても評価が止まらず、書いた switch ごとに警告が 1 つ出る";
      ok =
        let
          retired = args: builtins.filter (lib.hasInfix "はやめました") (cfgOf args).warnings;
        in
        drvEvaluates {
          group = "all";
          devTracker.inbox.enable = true;
          modules = [ { dotfiles.herdr.enable = true; } ];
        }
        &&
          builtins.length (retired {
            group = "all";
            devTracker.inbox.enable = false;
            modules = [ { dotfiles.herdr.enable = false; } ];
          }) == 2
        &&
          builtins.length (retired {
            group = "minimum";
            modules = [ { dotfiles.claude.devTracker.inbox.enable = true; } ];
          }) == 1
        && retired { group = "all"; } == [ ]
        && retired { group = "minimum"; } == [ ];
    }
    {
      name = "やめた dotfiles.wsl.windowsFiles は書いても評価が止まらず、警告が 1 つ出る (書かなければ出ない)";
      ok =
        let
          retired =
            args: builtins.filter (lib.hasInfix "dotfiles.wsl.windowsFiles はやめました") (cfgOf args).warnings;
          withFiles = envs.wsl // {
            group = "all";
            wsl = envs.wsl.wsl // {
              windowsFiles = {
                enable = true;
                claudeCode.enable = false;
                sshd.authorizedKeys = [ "ssh-ed25519 AAAA test" ];
              };
            };
          };
        in
        drvEvaluates withFiles
        && builtins.length (retired withFiles) == 1
        && retired (envs.wsl // { group = "all"; }) == [ ];
    }
    {
      name = "ホストが素の値で書いた環境の誤り (WSL でないのに exeExecTrace) は、今までどおり評価で止まる";
      ok = !(evaluates { wsl.exeExecTrace.enable = true; });
    }
    {
      name = "やめたグループ (personal・company・client)・知らないグループ・やめた段の switch は評価で止まる";
      ok =
        builtins.all (g: throwsOn (cfgOf { group = g; }).dotfiles.group) [
          "personal"
          "company"
          "client"
          "customer"
        ]
        && !(evaluates {
          modules = [ { dotfiles.aiTools.enable = true; } ];
        })
        && !(evaluates {
          modules = [ { dotfiles.personalAccounts.enable = false; } ];
        });
    }
    {
      name = "runnerTools は全部が表の道具か runner だけの道具で、表の runner の印と runner だけの道具の数の和 (54)";
      ok =
        builtins.all (
          k: builtins.any (t: t.key == k) (groups.tools ++ groups.runnerOnlyTools)
        ) groups.runnerTools
        &&
          builtins.length (builtins.filter (t: t.runner) groups.tools)
          + builtins.length groups.runnerOnlyTools == builtins.length groups.runnerTools
        && builtins.length groups.runnerTools == 54
        && builtins.all (r: builtins.elem r.key groups.runnerTools) groups.runnerOnlyTools
        && builtins.all (r: !(builtins.any (t: t.key == r.key) groups.tools)) groups.runnerOnlyTools;
    }
    {
      name = "runner の groups.json は表の道具と runnerOnlyTools (windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval・windowsVsCode・windowsPjpd・pjpPrivateRepos・windowsGh など) を持ち、minimum は全部 false、almost は windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval・windowsVsCode だけ false、all は全部 true (group.json には入らない)";
      ok =
        let
          keys = lib.sort (a: b: a < b) (map (t: t.key) (groups.tools ++ groups.runnerOnlyTools));
          isAllOnly =
            k:
            k == "windowsClaudeDesktop"
            || k == "windowsCuaDriver"
            || k == "windowsOneDriveRemoval"
            || k == "windowsVsCode";
        in
        builtins.attrNames windowsGroups.groups.minimum.tools == keys
        && builtins.attrNames windowsGroups.groups.almost.tools == keys
        && builtins.attrNames windowsGroups.groups.all.tools == keys
        && windowsGroups.groups.minimum.tools.pjpPrivateRepos == false
        && windowsGroups.groups.almost.tools.pjpPrivateRepos
        && windowsGroups.groups.all.tools.pjpPrivateRepos
        && windowsGroups.groups.minimum.tools.windowsGh == false
        && windowsGroups.groups.almost.tools.windowsGh
        && windowsGroups.groups.all.tools.windowsGh
        && windowsGroups.groups.minimum.tools.windowsClaudeDesktop == false
        && windowsGroups.groups.almost.tools.windowsClaudeDesktop == false
        && windowsGroups.groups.all.tools.windowsClaudeDesktop
        && windowsGroups.groups.minimum.tools.windowsCuaDriver == false
        && windowsGroups.groups.almost.tools.windowsCuaDriver == false
        && windowsGroups.groups.all.tools.windowsCuaDriver
        && windowsGroups.groups.minimum.tools.windowsOneDriveRemoval == false
        && windowsGroups.groups.almost.tools.windowsOneDriveRemoval == false
        && windowsGroups.groups.all.tools.windowsOneDriveRemoval
        && windowsGroups.groups.minimum.tools.windowsVsCode == false
        && windowsGroups.groups.almost.tools.windowsVsCode == false
        && windowsGroups.groups.all.tools.windowsVsCode
        && windowsGroups.groups.minimum.tools.windowsPjpd == false
        && windowsGroups.groups.almost.tools.windowsPjpd
        && windowsGroups.groups.all.tools.windowsPjpd
        && builtins.all (k: isAllOnly k || windowsGroups.groups.almost.tools.${k}) keys
        && !((json all).tools ? windowsClaudeDesktop)
        && !((json all).tools ? windowsCuaDriver)
        && !((json all).tools ? windowsOneDriveRemoval)
        && !((json all).tools ? windowsVsCode)
        && !((json all).tools ? windowsPjpd)
        && !((json all).tools ? pjpPrivateRepos)
        && !((json all).tools ? windowsGh);
    }
    {
      name = "groups.json は version 4 で、runner の止める条件 (requires・requiresAny) とそのわけ (requiresWhy) を持ち、pjpPrivateRepos に頼る道具に herdrHub は無い";
      ok =
        windowsGroups.version == 4
        &&
          windowsGroups.requires == {
            devTracker = [ "privateSkills" ];
            herdrHub = [ "windowsHerdr" ];
            opReasonSshRelay = [ "pjpPrivateRepos" ];
            pjpPrivateRepos = [ "windowsGh" ];
            privateSkills = [ "pjpPrivateRepos" ];
            windowsAgy = [
              "windowsChrome"
            ];
          }
        && lib.mapAttrs (_: builtins.attrNames) windowsGroups.requiresWhy == windowsGroups.requires
        && builtins.all (
          deps: builtins.all (why: builtins.isString why && why != "") (builtins.attrValues deps)
        ) (builtins.attrValues windowsGroups.requiresWhy)
        &&
          (lib.mapAttrs (_: map (g: g.tools)) windowsGroups.requiresAny) == {
            herdrHub = [
              [
                "windowsClaudeCode"
                "windowsAgy"
                "windowsCodex"
              ]
            ];
            privateSkills = [
              [
                "windowsClaudeCode"
                "windowsAgy"
                "windowsCodex"
              ]
            ];
          }
        && builtins.all (gs: builtins.all (g: builtins.isString g.why && g.why != "") gs) (
          builtins.attrValues windowsGroups.requiresAny
        )
        && !(builtins.elem "herdrHub" (
          builtins.attrNames
            (builtins.head (builtins.filter (r: r.key == "pjpPrivateRepos") groups.runnerOnlyTools)).requiredBy
        ))
        && builtins.all (k: builtins.elem k groups.runnerTools) (
          builtins.attrNames windowsGroups.requires
          ++ lib.concatLists (builtins.attrValues windowsGroups.requires)
          ++ builtins.attrNames windowsGroups.requiresAny
          ++ lib.concatLists (
            lib.concatMap (gs: map (g: g.tools) gs) (builtins.attrValues windowsGroups.requiresAny)
          )
        );
    }
    {
      name = "herdrHub の runner の側の依存は Linux の既定を変えない (all の Linux で herdr.hub.enable は on、minimum では off)";
      ok =
        (toolNamed "herdrHub").requires == [ ]
        && (cfgOf {
          system = "x86_64-linux";
          group = "all";
        }).dotfiles.herdr.hub.enable
        && !(cfgOf {
          system = "x86_64-linux";
          group = "minimum";
        }).dotfiles.herdr.hub.enable;
    }
    {
      name = "groups.json の skills は土台の skill 4 つと hc の pack の入口が Windows は herdrHub・Linux は herdrCore、Orca のハブの skill が Windows は windowsOrca と herdrHub・Linux は herdrCore、pjp-dotfiles-gui-setup が Windows は windowsCuaDriver・Linux は空で、key は表にあり、linuxSkillOn は herdrCore に従い Windows 専用は false";
      ok =
        let
          hubAndChild = {
            linux = [ "herdrCore" ];
            windows = [ "herdrHub" ];
          };
          core = cfgOf {
            system = "x86_64-linux";
            group = "minimum";
            modules = [ { dotfiles.herdrCore.enable = true; } ];
          };
        in
        windowsGroups.skills == {
          pjp-dotfiles-gui-setup = {
            linux = [ ];
            windows = [ "windowsCuaDriver" ];
          };
          pjp-hc-child = hubAndChild;
          pjp-hc-hub = hubAndChild;
          pjp-hc-hub-panel = hubAndChild;
          pjp-hc-hub-panel-qa = hubAndChild;
          pjp-orca-hub = {
            linux = [ "herdrCore" ];
            windows = [
              "windowsOrca"
              "herdrHub"
            ];
          };
          pjp-pack-hc = hubAndChild;
        }
        && builtins.all (s: builtins.all (k: builtins.elem k groups.runnerTools) s.windows) (
          builtins.attrValues groups.skills
        )
        && builtins.all (s: builtins.all (k: builtins.any (t: t.key == k) groups.tools) s.linux) (
          builtins.attrValues groups.skills
        )
        && groups.linuxSkillOn core.dotfiles "pjp-hc-hub"
        && !(groups.linuxSkillOn minimum.dotfiles "pjp-hc-hub")
        && !(groups.linuxSkillOn all.dotfiles "pjp-dotfiles-gui-setup")
        && groups.linuxSkillOn minimum.dotfiles "pjp-secrets";
    }
  ];

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "groups-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "groups-state" { } ''
  echo ${lib.escapeShellArg (lib.concatMapStringsSep "\n" (c: "ok   ${c.name}") cases)}
  touch $out
''
