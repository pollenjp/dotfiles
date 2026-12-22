# 3 エージェント (claude / agy / codex) 向けの skill と共通指示を、build のときに pjp-render (pkgs/pjp-tools/crates/pjp-render。render の
# 1 つの実装) で render する derivation を作る。Nix の評価では render しない。
#
# - どの skill を置くか (home.file の名前) は評価で決める (lib/skill-targets.nix の supportsTarget。pjp-targets の小さな読み手)。中身は
#   build の結果 (derivation の中のファイル) を source で張る。評価で build の結果を読まない (import from derivation にしない。
#   `nix flake check --all-systems --no-build` で全 system を評価するため)。なので、render した中身を確かめる試験は build のときに見る
#   (tests/*.nix の runCommand)
# - home.file の名前は前と同じ (SKILL.md・references/** のファイルごと。pjp-env.txt と references の .md でないものは元を張る)
# - dotfiles の skill と共通指示は public なので、公開範囲は public (`<!-- @private -->` は出ない)
{ lib, pkgs }:

let
  skillTargets = import ./skill-targets.nix { inherit lib; };

  # skill と共通指示の render (pjp-render の crate だけを作る。pkgs/pjp-tools の workspace の 1 つの crate)
  pjpRender = pkgs.callPackage ../pkgs/pjp-tools { crate = "pjp-render"; };

  # @host: に書ける条件の名前 (pjp-render の Host::FEATURES と同じ並び)
  hostFeatures = [
    "onePassword"
    "privateSkills"
    "devTracker"
  ];

  # ホストの値 ({ onePassword = <bool>; privateSkills = <bool>; devTracker = <bool>; }) を --host の字にする (on の名前を空白で並べる)
  hostArg =
    host: lib.concatStringsSep " " (builtins.filter (name: host.${name} or false) hostFeatures);

  # ディレクトリ配下の全通常ファイルの相対パスを再帰列挙
  walkFiles =
    dir: prefix:
    let
      entries = builtins.readDir dir;
    in
    lib.concatMap (
      name:
      let
        ty = entries.${name};
        rel = if prefix == "" then name else "${prefix}/${name}";
      in
      if ty == "directory" then
        walkFiles (dir + "/${name}") rel
      else if ty == "regular" || ty == "symlink" then
        [ rel ]
      else
        [ ]
    ) (builtins.attrNames entries);

  # skill の dir の並び ([ { name; srcDir; } ]) を target 向けに render した derivation ($out/<名前>/SKILL.md・references/**)。
  # @SKILL_DIR@ は各 skill の dir の store のパス
  renderedSkills =
    {
      target,
      host,
      skills,
    }:
    pkgs.runCommandLocal "agent-skills-${target}" { nativeBuildInputs = [ pjpRender ]; } ''
      pjp-render build-public-skills --agent ${target} --dest "$out" \
        --host ${lib.escapeShellArg (hostArg host)} --visibility public \
        ${lib.concatMapStringsSep " " (s: lib.escapeShellArg "${s.name}=${s.srcDir}") skills}
    '';

  # 公開 skill を target 向けに render し、home.file の attrset にする。
  # - target が metadata.pjp-targets に含まれない skill は置かない
  # - target == "claude" かつ .claude-plugin/plugin.json がある skill は、ディレクトリごと source で張る (render しない)
  # - ほかは SKILL.md・references/** (.md は render したもの、ほかは元)・pjp-env.txt (元) をファイルごとに張る。target == "codex" で
  #   frontmatter に disable-model-invocation: true がある skill は、pjp-render が作った agents/openai.yaml も張る
  buildPublicSkills =
    {
      target,
      destPrefix,
      skillsDir,
      names,
      host,
    }:
    let
      supported = builtins.filter (
        name: skillTargets.supportsTarget target (builtins.readFile (skillsDir + "/${name}/SKILL.md"))
      ) names;
      isPlugin =
        name: target == "claude" && builtins.pathExists (skillsDir + "/${name}/.claude-plugin/plugin.json");
      renderNames = builtins.filter (name: !(isPlugin name)) supported;
      rendered = renderedSkills {
        inherit target host;
        skills = map (name: {
          inherit name;
          srcDir = skillsDir + "/${name}";
        }) renderNames;
      };
      pluginFiles = lib.listToAttrs (
        map (name: lib.nameValuePair "${destPrefix}/${name}" { source = skillsDir + "/${name}"; }) (
          builtins.filter isPlugin supported
        )
      );
      # Codex は frontmatter の disable-model-invocation を読まないので、pjp-render が agents/openai.yaml (暗黙に呼ばない) を作る
      noImplicitInvocation =
        srcDir:
        target == "codex"
        && skillTargets.disablesModelInvocation (builtins.readFile (srcDir + "/SKILL.md"));
      filesOf =
        name:
        let
          srcDir = skillsDir + "/${name}";
          refsDir = srcDir + "/references";
        in
        {
          "${destPrefix}/${name}/SKILL.md".source = "${rendered}/${name}/SKILL.md";
        }
        // lib.optionalAttrs (noImplicitInvocation srcDir) {
          "${destPrefix}/${name}/agents/openai.yaml".source = "${rendered}/${name}/agents/openai.yaml";
        }
        // lib.optionalAttrs (builtins.pathExists (srcDir + "/pjp-env.txt")) {
          "${destPrefix}/${name}/pjp-env.txt".source = srcDir + "/pjp-env.txt";
        }
        // lib.optionalAttrs (builtins.pathExists refsDir) (
          builtins.listToAttrs (
            map (
              rel:
              lib.nameValuePair "${destPrefix}/${name}/references/${rel}" {
                source =
                  if lib.hasSuffix ".md" rel then "${rendered}/${name}/references/${rel}" else refsDir + "/${rel}";
              }
            ) (walkFiles refsDir "")
          )
        );
    in
    lib.foldl' (acc: name: acc // filesOf name) pluginFiles renderNames;

  # OS・エージェント別の冒頭 (agentsDir/<head>) + 共通指示 (agentsDir/INSTRUCTIONS.md) (+ tracker が非 null なら agentsDir/<tracker>) を
  # target 向けに render した derivation (ファイル)。agentsDir は dir ごと store に入れ、@include は agentsDir の中だけを読む。
  # maxBytes を渡せば、render した中身がそれを超えたら build を止める (止める文は maxBytesMessage)
  composeInstructions =
    {
      target,
      agentsDir,
      head,
      tracker ? null,
      host,
      maxBytes ? null,
      maxBytesMessage ? "",
    }:
    pkgs.runCommandLocal "${target}-instructions.md" { nativeBuildInputs = [ pjpRender ]; } (
      ''
        pjp-render compose-instructions --agent ${target} \
          --head "${agentsDir}/${head}" --common "${agentsDir}/INSTRUCTIONS.md" \
          ${lib.optionalString (tracker != null) ''--dev-tracker "${agentsDir}/${tracker}"''} \
          --include-root "${agentsDir}" \
          --host ${lib.escapeShellArg (hostArg host)} --visibility public >"$out"
      ''
      + lib.optionalString (maxBytes != null) ''
        size=$(wc -c <"$out")
        if [ "$size" -gt ${toString maxBytes} ]; then
          printf '%s (%s bytes)\n' ${lib.escapeShellArg maxBytesMessage} "$size" >&2
          exit 1
        fi
      ''
    );
in
{
  inherit (skillTargets)
    validAgents
    skillTargets
    supportsTarget
    disablesModelInvocation
    ;
  inherit
    hostFeatures
    pjpRender
    buildPublicSkills
    composeInstructions
    ;
}
