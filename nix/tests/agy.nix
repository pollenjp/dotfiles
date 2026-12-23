# modules/agy.nix (dotfiles.agy.enable) が配置する ~/.gemini/ のファイル・agy-git・agent-selector・shell 略語 a / agy-selector を確かめる。
# flake.nix の checks (agy-state) から呼ぶ。
#
# ## 確かめること
#
#   評価時 (assert。CI の `nix flake check --all-systems --no-build` でも落ちる)。render した中身 (AGENTS.md・SKILL.md。pjp-render が
#   build のときに作る) は、評価ではなくこの check の build で確かめる (下の built)
#     - minimum グループ (既定で dotfiles.agy.enable = false) には ~/.gemini/ のファイル・agy-skills.json・
#       agy-git・agent-selector パッケージ・fish/bash の略語/alias a・agy-selector が一切入らない
#     - dotfiles.agy.enable = true かつ dotfiles.claude.enable = false の単独構成で評価でき、
#       ~/.gemini/AGENTS.md (24,000 bytes 以下・YAML frontmatter なし・共通節あり)・
#       ~/.gemini/antigravity-cli/{statusline-command.sh,hooks/bash-hooks.sh (入口),hooks/agy-hooks.sh,hooks/docs-guard.sh 等 7 本の guard と念押しの hook}・
#       ~/.local/state/dotfiles/{agy-skills.json,claude-iac-guard.json}・agy-git・agent-selector・略語/alias a・agy-selector が入る
#     - 入口の表 (agy-hooks.sh) に並ぶ hook が、全部入口の隣に置かれる (置き忘れると、その hook が流れない)
#     - 略語/alias a と agy-selector は "agent-selector agy" になり、`as` (/usr/bin/as と衝突) は作らない
#     - タスク管理節と disabledSkills の 3 択:
#         - devTracker = false, ccPages = false -> タスク管理節なし、disabledSkills に pjp-t3-hub・pjp-dev-tracker・pjp-cc-pages-tracker
#         - devTracker = false, ccPages = true -> cc-pages-tracker 節あり、disabledSkills に pjp-t3-hub・pjp-dev-tracker
#         - devTracker = true -> dev-tracker 節あり、disabledSkills に pjp-t3-hub・pjp-cc-pages-tracker
#     - 無効 skill (pjp-t3-hub) は ~/.gemini/config/skills/ に張られず、公開 skill (pjp-secrets) は張られる。hc が入り
#       privateSkills が off なら、土台 skill (pjp-hc-hub) も @SKILL_DIR@ を展開して張られる (Linux だけ)
#     - superpowers の skill (pkgs/superpowers/release.json の skills) が ~/.gemini/config/skills/<名前> に、pkgs/superpowers の skills/<名前> として張られる
#     - herdrCore.enable に応じて ~/.gemini/config/skills/hc が張られる (旧 herdr の skill ~/.gemini/config/skills/herdr はどの組でも張らない)
#     - privateSkills.enable = true のときは土台 skill と話題ごとの skill (metadata の pjp-pack) を ~/.gemini/config/skills/ に張らず
#       agy-base-skills.tsv に書く (off なら張る)
{
  lib,
  pkgs,
  mkHome,
  system,
}:

let
  groups = import ../lib/groups.nix;
  isLinux = pkgs.stdenv.hostPlatform.isLinux;
  gatedSkills = builtins.attrNames groups.skills;

  mkAgy =
    extra:
    (mkHome (
      {
        username = "tester";
        inherit system;
        group = "minimum";
      }
      // extra
    )).config;

  minimum = mkAgy { };
  agyOnly = mkAgy {
    modules = [
      {
        dotfiles.agy.enable = true;
        dotfiles.claude.enable = false;
      }
    ];
  };
  agyDevTracker = mkAgy {
    modules = [
      {
        dotfiles.agy.enable = true;
        dotfiles.claude.enable = true;
        dotfiles.privateSkills.enable = true;
        dotfiles.devTracker.enable = true;
        dotfiles.ccPages.enable = true;
        dotfiles.herdrCore.enable = isLinux;
      }
    ];
  };
  agyCcPagesTracker = mkAgy {
    modules = [
      {
        dotfiles.agy.enable = true;
        dotfiles.claude.enable = false;
        dotfiles.ccPages.enable = true;
      }
    ];
  };
  # hc が入り privateSkills が off: 土台 skill (pjp-hc-hub。@SKILL_DIR@ を書いた skill) を home-manager が張る
  agyHub = mkAgy {
    modules = [
      {
        dotfiles.agy.enable = true;
        dotfiles.claude.enable = false;
        dotfiles.herdrCore.enable = isLinux;
      }
    ];
  };
  agyPrivate = mkAgy {
    modules = [
      {
        dotfiles.agy.enable = true;
        dotfiles.claude.enable = true;
        dotfiles.privateSkills.enable = true;
        dotfiles.herdrCore.enable = isLinux;
      }
    ];
  };

  files = cfg: cfg.home.file;
  hasFile = cfg: path: (files cfg) ? ${path};
  hasPkg = cfg: name: builtins.any (p: lib.getName p == name) cfg.home.packages;
  # render した AGENTS.md (build の結果。中身は built で確かめる)
  agentsMd = cfg: (files cfg).".gemini/AGENTS.md".source;
  skillsJson = cfg: builtins.fromJSON (files cfg).".local/state/dotfiles/agy-skills.json".text;
  wantA = "agent-selector agy";

  guardFiles = [
    ".gemini/antigravity-cli/hooks/bash-hooks.sh"
    ".gemini/antigravity-cli/hooks/agy-hooks.sh"
    ".gemini/antigravity-cli/hooks/agy-pretool-adapter.sh"
    ".gemini/antigravity-cli/hooks/docs-guard.sh"
    ".gemini/antigravity-cli/hooks/xref-guard.sh"
    ".gemini/antigravity-cli/hooks/gist-guard.sh"
    ".gemini/antigravity-cli/hooks/install-iac-guard.sh"
    ".gemini/antigravity-cli/hooks/nix-managed-guard.sh"
    ".gemini/antigravity-cli/hooks/op-reason-guard.sh"
    ".gemini/antigravity-cli/hooks/public-vocab-guard.sh"
    # 念押しの hook (nudge) とアダプタ
    ".gemini/antigravity-cli/hooks/agy-nudge-adapter.sh"
    ".gemini/antigravity-cli/hooks/pr-assignee-nudge.sh"
    ".gemini/antigravity-cli/hooks/video-offer-nudge.sh"
    ".gemini/antigravity-cli/hooks/lang-nudge.sh"
    ".gemini/antigravity-cli/hooks/run-through-nudge.sh"
    ".gemini/antigravity-cli/hooks/ntn-auth-nudge.sh"
  ];

  # 入口が流す hook (agy-hooks.sh の表 dotfiles_hook_names=(…) に並ぶ名前)
  entryHooks = lib.unique (
    lib.concatMap
      (
        m:
        lib.filter (w: lib.hasSuffix "-guard" w || lib.hasSuffix "-nudge" w) (
          lib.splitString " " (lib.head m)
        )
      )
      (
        lib.filter lib.isList (
          builtins.split "dotfiles_hook_names[+]?=\\(([^)]*)\\)" (
            builtins.readFile ../files/agy/hooks/agy-hooks.sh
          )
        )
      )
  );

  cases = [
    {
      name = "minimum には ~/.gemini/ のファイル・agy-skills.json・agy-git・agent-selector・略語 a / agy-selector が入らない";
      ok =
        builtins.filter (lib.hasPrefix ".gemini/") (builtins.attrNames (files minimum)) == [ ]
        && !(hasFile minimum ".local/state/dotfiles/agy-skills.json")
        && !(hasPkg minimum "agy-git")
        && !(hasPkg minimum "agent-selector")
        && !(minimum.programs.fish.shellAbbrs ? a)
        && !(minimum.programs.fish.shellAbbrs ? agy-selector)
        && !(minimum.programs.bash.shellAliases ? a)
        && !(minimum.programs.bash.shellAliases ? agy-selector);
    }
    {
      name = "入口の表 (agy-hooks.sh) に並ぶ hook (${toString (lib.length entryHooks)} 個) が、全部入口の隣に置かれる";
      ok =
        lib.length entryHooks >= 10
        && builtins.all (h: hasFile agyOnly ".gemini/antigravity-cli/hooks/${h}.sh") entryHooks;
    }
    {
      name = "agy 単独 (claude.enable = false) で AGENTS.md・hooks・statusLine・iac-guard.json・notion.json・agy-git・agent-selector が配置される";
      ok =
        hasFile agyOnly ".gemini/AGENTS.md"
        && builtins.all (hasFile agyOnly) guardFiles
        && hasFile agyOnly ".gemini/antigravity-cli/statusline-command.sh"
        && hasFile agyOnly ".local/state/dotfiles/iac-guard.json"
        && hasFile agyOnly ".local/state/dotfiles/notion.json"
        && hasFile agyOnly ".local/state/dotfiles/heavy-jobs.json"
        && hasPkg agyOnly "agy-git"
        && hasPkg agyOnly "agent-selector";
    }
    {
      name = "fish の abbr と bash の alias の a・agy-selector は agent-selector agy になり、as は作らない";
      ok =
        agyOnly.programs.fish.shellAbbrs.a == wantA
        && agyOnly.programs.fish.shellAbbrs.agy-selector == wantA
        && agyOnly.programs.bash.shellAliases.a == wantA
        && agyOnly.programs.bash.shellAliases.agy-selector == wantA
        && !(agyOnly.programs.fish.shellAbbrs ? "as")
        && !(agyOnly.programs.bash.shellAliases ? "as");
    }
    {
      name = "devTracker = false かつ ccPages = false では disabledSkills に pjp-t3-hub・pjp-dev-tracker・pjp-cc-pages-tracker が入る";
      ok =
        (skillsJson agyOnly).disabledSkills == [
          "pjp-t3-hub"
          "pjp-dev-tracker"
          "pjp-cc-pages-tracker"
        ];
    }
    {
      name = "devTracker = false かつ ccPages = true では disabledSkills が pjp-t3-hub・pjp-dev-tracker になる";
      ok =
        (skillsJson agyCcPagesTracker).disabledSkills == [
          "pjp-t3-hub"
          "pjp-dev-tracker"
        ];
    }
    {
      name = "devTracker.enable = true では disabledSkills が pjp-t3-hub・pjp-cc-pages-tracker になる";
      ok =
        (skillsJson agyDevTracker).disabledSkills == [
          "pjp-t3-hub"
          "pjp-cc-pages-tracker"
        ];
    }
    {
      name = "公開 skill (pjp-secrets・話題ごとの pjp-dotfiles-register-host) は SKILL.md 実体配置され (@SKILL_DIR@ 展開済み)、hc の無いホストの pjp-pack-hc・無効 skill (pjp-t3-hub) は入らない";
      ok =
        hasFile agyOnly ".gemini/config/skills/pjp-secrets/SKILL.md"
        && hasFile agyOnly ".gemini/config/skills/pjp-dotfiles-register-host/SKILL.md"
        && !(hasFile agyOnly ".gemini/config/skills/pjp-pack-hc/SKILL.md")
        && !(hasFile agyOnly ".gemini/config/skills/pjp-t3-hub/SKILL.md")
        && !(hasFile agyOnly ".gemini/config/skills/README.md")
        && (
          !isLinux
          || builtins.all (n: hasFile agyHub ".gemini/config/skills/${n}/SKILL.md") [
            "pjp-hc-hub"
            "pjp-pack-hc"
          ]
        );
    }
    {
      name = "superpowers の skill (release.json の skills) が ~/.gemini/config/skills/<名前> に pkgs/superpowers の skills/<名前> として張られる";
      ok =
        let
          pin = lib.importJSON ../pkgs/superpowers/release.json;
        in
        builtins.all (
          n:
          hasFile agyOnly ".gemini/config/skills/${n}"
          && lib.hasSuffix "-superpowers-skills-${pin.version}/skills/${n}" (
            toString (files agyOnly).".gemini/config/skills/${n}".source
          )
        ) pin.skills
        && builtins.elem "brainstorming" pin.skills;
    }
    {
      name = "herdrCore.enable に応じて hc の skill が張られ、旧 herdr の skill はどの組でも張らない";
      ok =
        !(hasFile agyOnly ".gemini/config/skills/herdr")
        && !(hasFile agyOnly ".gemini/config/skills/hc")
        && !(hasFile agyDevTracker ".gemini/config/skills/herdr")
        && (!isLinux || hasFile agyDevTracker ".gemini/config/skills/hc");
    }
    {
      name = "privateSkills.enable = true のときは土台 skill と話題ごとの skill を配置せず agy-base-skills.tsv に書く (ほかの公開 skill は張る)";
      ok =
        let
          tsv = (files agyPrivate).".local/state/dotfiles/agy-base-skills.tsv".text;
          inTsv = n: lib.hasInfix "${n}\t${builtins.storeDir}/" tsv;
          topics = [ "pjp-dotfiles-register-host" ];
        in
        !(builtins.any (n: hasFile agyPrivate ".gemini/config/skills/${n}/SKILL.md") (
          gatedSkills ++ topics
        ))
        && builtins.all inTsv topics
        && !(inTsv "pjp-secrets")
        && hasFile agyPrivate ".gemini/config/skills/pjp-secrets/SKILL.md"
        && (
          !isLinux
          || builtins.all inTsv [
            "pjp-hc-hub"
            "pjp-pack-hc"
          ]
        );
    }
  ];

  # render した中身 (build の結果) の確かめ。script が 0 で終われば通る
  built = [
    {
      name = "agy 単独の AGENTS.md は 24,000 bytes 以下で、YAML frontmatter が無く、共通節があり、条件ブロックを展開してある";
      script = ''
        f=${agentsMd agyOnly}
        [ "$(wc -c <"$f")" -le 24000 ] && [ "$(head -c 3 "$f")" != "---" ] && grep -qF '## ' "$f" && ! grep -qF '<!-- @agent:' "$f"
      '';
    }
    {
      name = "devTracker = false かつ ccPages = false の AGENTS.md にタスク管理節が入らない";
      script = "! grep -qF '## タスク管理' ${agentsMd agyOnly}";
    }
    {
      name = "devTracker = false かつ ccPages = true の AGENTS.md は 24,000 bytes 以下で、cc-pages-tracker 節が入る";
      script = ''
        f=${agentsMd agyCcPagesTracker}
        [ "$(wc -c <"$f")" -le 24000 ] && grep -qF pjp-cc-pages-tracker "$f" && ! grep -qF pjp-dev-tracker "$f"
      '';
    }
    {
      name = "devTracker.enable = true の AGENTS.md は 24,000 bytes 以下で、dev-tracker 節が入る";
      script = ''
        f=${agentsMd agyDevTracker}
        [ "$(wc -c <"$f")" -le 24000 ] && grep -qF pjp-dev-tracker "$f" && ! grep -qF pjp-cc-pages-tracker "$f"
      '';
    }
  ]
  ++ lib.optional isLinux {
    name = "土台 skill (pjp-hc-hub) の SKILL.md は @SKILL_DIR@ を展開してある";
    script = "! grep -qF @SKILL_DIR@ ${
      (files agyHub).".gemini/config/skills/pjp-hc-hub/SKILL.md".source
    }";
  };

  failed = builtins.filter (c: !c.ok) cases;
in
assert lib.assertMsg (failed == [ ])
  "agy-state: 合わない項目: ${lib.concatMapStringsSep " / " (c: c.name) failed}";
pkgs.runCommand "agy-state" { } ''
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
