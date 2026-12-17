# skill の SKILL.md の YAML frontmatter から metadata.pjp-targets (対象のエージェント) を、Nix の評価で読む小さな読み手。
#
# render そのものは pjp-render (pkgs/pjp-tools/crates/pjp-render) の 1 つの実装が build のときに行う (lib/agent-render.nix)。
# home-manager は、どの skill を ~/.claude/skills/ などに置くか (home.file の名前) を評価のときに決めるので、ここだけは評価で読む
# (build の結果を評価で読む import from derivation にしない。`nix flake check --all-systems --no-build` で全 system を評価するため)。
# 読み方は pjp-render の skill_targets と同じ (win/runner/tests/claude_parity.rs が突き合わせる): 「metadata:」の下に字下げした
# 「pjp-targets: <エージェント>…」の 1 行。省けば全 3 エージェント。空・知らない名前・重複は評価で止める。
{ lib }:

let
  validAgents = [
    "claude"
    "agy"
    "codex"
  ];

  trimWs =
    s:
    let
      m = builtins.match "[ \t]*(.*[^ \t])[ \t]*" s;
    in
    if m == null then "" else builtins.head m;

  trimStartWs =
    s:
    let
      m = builtins.match "[ \t]*(.*)" s;
    in
    if m == null then "" else builtins.head m;

  trimEndWs =
    s:
    let
      m = builtins.match "(.*[^ \t])[ \t]*" s;
    in
    if m == null then "" else builtins.head m;

  # 行に分ける (CRLF を LF に、末尾の改行 1 つで空行を足さない)
  splitLines =
    input:
    let
      lf = builtins.replaceStrings [ "\r\n" ] [ "\n" ] input;
    in
    if lf == "" then
      [ ]
    else
      lib.splitString "\n" (if lib.hasSuffix "\n" lf then lib.removeSuffix "\n" lf else lf);

  # SKILL.md の metadata.pjp-targets を読む (省略時は全 3 エージェント)
  skillTargets =
    skillMd:
    let
      lines = splitLines skillMd;
      first = if lines == [ ] then "" else trimEndWs (builtins.head lines);
    in
    if first != "---" then
      validAgents
    else
      let
        step =
          acc: line:
          let
            lineNo = acc.lineNo + 1;
          in
          if acc.done then
            acc
          else if trimEndWs line == "---" then
            acc // { done = true; }
          else if
            line != "" && !(lib.hasPrefix " " line) && !(lib.hasPrefix "\t" line) && !(lib.hasPrefix "#" line)
          then
            acc
            // {
              inherit lineNo;
              inMeta =
                lib.hasPrefix "metadata:" line
                && (
                  let
                    r = trimStartWs (lib.removePrefix "metadata:" line);
                  in
                  r == "" || lib.hasPrefix "#" r
                );
              depth = null;
            }
          else if !acc.inMeta then
            acc // { inherit lineNo; }
          else
            let
              t = trimWs line;
            in
            if t == "" || lib.hasPrefix "#" t then
              acc // { inherit lineNo; }
            else
              let
                mIndent = builtins.match "([ \t]*)(.*)" line;
                indent = builtins.stringLength (builtins.elemAt mIndent 0);
                rest = builtins.elemAt mIndent 1;
                depth = if acc.depth == null then indent else acc.depth;
              in
              if indent != depth || !lib.hasPrefix "pjp-targets:" rest then
                acc // { inherit lineNo depth; }
              else
                let
                  val0 = trimStartWs (lib.removePrefix "pjp-targets:" rest);
                  # 末尾の ` #...` / `\t#...` のコメントを除く
                  mComment = builtins.match "(.*[^ \t])[ \t]+#.*" val0;
                  val1 = trimEndWs (if mComment != null then builtins.elemAt mComment 0 else val0);
                  val2 =
                    if
                      builtins.stringLength val1 >= 2
                      && (
                        (lib.hasPrefix "\"" val1 && lib.hasSuffix "\"" val1)
                        || (lib.hasPrefix "'" val1 && lib.hasSuffix "'" val1)
                      )
                    then
                      builtins.substring 1 (builtins.stringLength val1 - 2) val1
                    else
                      val1;
                  tokens = builtins.filter (x: x != "") (
                    lib.splitString " " (builtins.replaceStrings [ "\t" ] [ " " ] val2)
                  );
                  unknown = builtins.filter (x: !(builtins.elem x validAgents)) tokens;
                  hasDup = builtins.length tokens != builtins.length (lib.unique tokens);
                in
                if tokens == [ ] then
                  throw "skill-targets.nix: ${toString lineNo} 行目: metadata.pjp-targets が空です"
                else if unknown != [ ] then
                  throw "skill-targets.nix: ${toString lineNo} 行目: metadata.pjp-targets に未知のエージェント名 '${builtins.head unknown}' があります"
                else if hasDup then
                  throw "skill-targets.nix: ${toString lineNo} 行目: metadata.pjp-targets に重複があります"
                else
                  acc
                  // {
                    inherit lineNo depth;
                    done = true;
                    result = tokens;
                  };

        final = builtins.foldl' step {
          lineNo = 1;
          done = false;
          inMeta = false;
          depth = null;
          result = null;
        } (builtins.tail lines);
      in
      if final.result == null then validAgents else final.result;

  supportsTarget = target: skillMd: builtins.elem target (skillTargets skillMd);
in
{
  inherit validAgents skillTargets supportsTarget;
}
