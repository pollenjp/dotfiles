# 3 エージェント (claude / agy / codex) 向けの薄い条件ブロックレンダラと公開 skill ビルド関数。
#
# Windows の win/runner/src/agent_render.rs・Linux の nix/scripts/agent-render.sh と同じ契約・同じバイト列を出力する。
# 純粋 Nix 評価で動作するため、`nix flake check --all-systems --no-build` の評価時アサーション
# (AGENTS.md の 24,000 / 32,768 bytes 上限検査・pjp-targets 除外・@SKILL_DIR@ 置換) をビルド無しで検証できる。
{ lib }:

let
  validAgents = [
    "claude"
    "agy"
    "codex"
  ];

  # 前後の半角スペースとタブを取り除く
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

  # @SKILL_DIR@ 用パス正規化 (スラッシュ区切り・末尾スラッシュ除去)
  normalizeSkillDir =
    raw:
    let
      stripped =
        if lib.hasPrefix "\\\\?\\UNC\\" raw then
          "//" + lib.removePrefix "\\\\?\\UNC\\" raw
        else if lib.hasPrefix "\\\\?\\" raw then
          lib.removePrefix "\\\\?\\" raw
        else
          raw;
      slashed = builtins.replaceStrings [ "\\" ] [ "/" ] stripped;
      stripTrailing =
        s:
        if builtins.stringLength s > 1 && lib.hasSuffix "/" s then
          stripTrailing (lib.removeSuffix "/" s)
        else
          s;
    in
    stripTrailing slashed;

  # 行が fenced code block の開始か判定。開始なら { ch; len; }、そうでなければ null
  fenceOpen =
    line:
    let
      mBack = builtins.match " {0,3}(`{3,})(.*)" line;
      mTilde = builtins.match " {0,3}(~{3,})(.*)" line;
    in
    if mBack != null then
      let
        ticks = builtins.elemAt mBack 0;
        info = builtins.elemAt mBack 1;
      in
      if lib.hasInfix "`" info then
        null
      else
        {
          ch = "`";
          len = builtins.stringLength ticks;
        }
    else if mTilde != null then
      let
        tildes = builtins.elemAt mTilde 0;
      in
      {
        ch = "~";
        len = builtins.stringLength tildes;
      }
    else
      null;

  fenceClose =
    line: fence:
    let
      re = if fence.ch == "`" then " {0,3}(`{3,})[ \t]*" else " {0,3}(~{3,})[ \t]*";
      m = builtins.match re line;
    in
    m != null && builtins.stringLength (builtins.elemAt m 0) >= fence.len;

  # カンマまたは空白区切りのエージェント一覧を検証して返す
  parseAgentList =
    raw: lineNo:
    let
      replaced = builtins.replaceStrings [ "," "\t" ] [ " " " " ] raw;
      tokens = builtins.filter (t: t != "") (lib.splitString " " replaced);
      unknown = builtins.filter (t: !(builtins.elem t validAgents)) tokens;
    in
    if tokens == [ ] then
      throw "agent-render.nix: ${toString lineNo} 行目: エージェント名が指定されていません"
    else if unknown != [ ] then
      throw "agent-render.nix: ${toString lineNo} 行目: 未知のエージェント名 '${builtins.head unknown}'"
    else
      tokens;

  # @host: に書ける条件の名前。名前を足すときは 3 つの実装 (sh・Nix・Rust) に同じく足す (parity の試験が展開を突き合わせる)
  hostFeatures = [ "onePassword" ];

  # @host: の条件 (onePassword・!onePassword) を 1 つだけ読む
  parseHostCond =
    raw: lineNo:
    let
      replaced = builtins.replaceStrings [ "," "\t" ] [ " " " " ] raw;
      tokens = builtins.filter (t: t != "") (lib.splitString " " replaced);
      tok = builtins.head tokens;
      negate = lib.hasPrefix "!" tok;
      name = if negate then lib.removePrefix "!" tok else tok;
    in
    if tokens == [ ] then
      throw "agent-render.nix: ${toString lineNo} 行目: ホストの条件が指定されていません"
    else if builtins.length tokens > 1 then
      throw "agent-render.nix: ${toString lineNo} 行目: ホストの条件は 1 つだけ書けます"
    else if !(builtins.elem name hostFeatures) then
      throw "agent-render.nix: ${toString lineNo} 行目: 未知のホストの条件 '${name}' (onePassword のみ指定できます)"
    else
      { inherit name negate; };

  hasBoundary = s: s == "" || lib.hasPrefix " " s || lib.hasPrefix "\t" s || lib.hasPrefix ":" s;

  parseDirective =
    line: lineNo:
    let
      t = trimWs line;
    in
    if builtins.stringLength t >= 7 && lib.hasPrefix "<!--" t && lib.hasSuffix "-->" t then
      let
        inner = trimWs (lib.removeSuffix "-->" (lib.removePrefix "<!--" t));
      in
      if lib.hasPrefix "@agent:" inner then
        {
          kind = "agent";
          list = parseAgentList (lib.removePrefix "@agent:" inner) lineNo;
        }
      else if lib.hasPrefix "@elif-agent:" inner then
        {
          kind = "elif";
          list = parseAgentList (lib.removePrefix "@elif-agent:" inner) lineNo;
        }
      else if lib.hasPrefix "@host:" inner then
        { kind = "host"; } // parseHostCond (lib.removePrefix "@host:" inner) lineNo
      else if inner == "@else" then
        { kind = "else"; }
      else if inner == "@end" then
        { kind = "end"; }
      else if
        (lib.hasPrefix "@agent" inner && hasBoundary (lib.removePrefix "@agent" inner))
        || (lib.hasPrefix "@elif-agent" inner && hasBoundary (lib.removePrefix "@elif-agent" inner))
        || (lib.hasPrefix "@host" inner && hasBoundary (lib.removePrefix "@host" inner))
        || (lib.hasPrefix "@else" inner && hasBoundary (lib.removePrefix "@else" inner))
        || (lib.hasPrefix "@end" inner && hasBoundary (lib.removePrefix "@end" inner))
      then
        throw "agent-render.nix: ${toString lineNo} 行目: 不正な条件ディレクティブ構文です: ${t}"
      else
        null
    else
      null;

  # 入力文字列を行配列へ分割 (CRLF 正規化、末尾の単一 LF で空行を増やさない)
  splitLines =
    input:
    let
      lf = builtins.replaceStrings [ "\r\n" ] [ "\n" ] input;
    in
    if lf == "" then
      [ ]
    else
      lib.splitString "\n" (if lib.hasSuffix "\n" lf then lib.removeSuffix "\n" lf else lf);

  # 薄い条件ブロックと @SKILL_DIR@ を展開して対象エージェント向け Markdown を返す。
  # host はホストの値 ({ onePassword = <bool>; }) で、<!-- @host: … --> を出し分ける。null のときに @host があれば throw
  # (ホストの値を知らない呼び手が黙ってどちらかに倒さない)
  renderMarkdown =
    {
      target,
      text,
      skillDir ? null,
      host ? null,
    }:
    assert lib.assertMsg (builtins.elem target validAgents) "agent-render.nix: 未知の target: ${target}";
    let
      lines = splitLines text;
      normSd = if skillDir == null then null else normalizeSkillDir skillDir;

      step =
        acc: line:
        let
          lineNo = acc.lineNo + 1;
          keep = acc.block == null || acc.block.active;
          pushIfActive = if keep then acc.out ++ [ line ] else acc.out;
        in
        if acc.fence != null then
          acc
          // {
            inherit lineNo;
            fence = if fenceClose line acc.fence then null else acc.fence;
            out = pushIfActive;
          }
        else
          let
            opened = fenceOpen line;
          in
          if opened != null then
            acc
            // {
              inherit lineNo;
              fence = opened;
              out = pushIfActive;
            }
          else
            let
              dir = parseDirective line lineNo;
            in
            if dir == null then
              acc
              // {
                inherit lineNo;
                out = pushIfActive;
              }
            else if dir.kind == "agent" then
              if acc.block != null then
                throw "agent-render.nix: ${toString lineNo} 行目: @agent ブロックはネストできません"
              else
                let
                  hit = builtins.elem target dir.list;
                in
                acc
                // {
                  inherit lineNo;
                  block = {
                    isHost = false;
                    matched = hit;
                    active = hit;
                    seenElse = false;
                  };
                }
            else if dir.kind == "host" then
              if acc.block != null then
                throw "agent-render.nix: ${toString lineNo} 行目: @host ブロックはネストできません"
              else if host == null then
                throw "agent-render.nix: ${toString lineNo} 行目: @host ブロックを展開するホストの値が渡されていません (host)"
              else
                let
                  hit = (host.${dir.name} or false) != dir.negate;
                in
                acc
                // {
                  inherit lineNo;
                  block = {
                    isHost = true;
                    matched = hit;
                    active = hit;
                    seenElse = false;
                  };
                }
            else if dir.kind == "elif" then
              if acc.block == null then
                throw "agent-render.nix: ${toString lineNo} 行目: 対応する @agent が無い @elif-agent です"
              else if acc.block.isHost then
                throw "agent-render.nix: ${toString lineNo} 行目: @host ブロックに @elif-agent は書けません"
              else if acc.block.seenElse then
                throw "agent-render.nix: ${toString lineNo} 行目: @else の後に @elif-agent は書けません"
              else if acc.block.matched then
                acc
                // {
                  inherit lineNo;
                  block = acc.block // {
                    active = false;
                  };
                }
              else
                let
                  hit = builtins.elem target dir.list;
                in
                acc
                // {
                  inherit lineNo;
                  block = acc.block // {
                    matched = hit;
                    active = hit;
                  };
                }
            else if dir.kind == "else" then
              if acc.block == null then
                throw "agent-render.nix: ${toString lineNo} 行目: 対応する @agent・@host が無い @else です"
              else if acc.block.seenElse then
                throw "agent-render.nix: ${toString lineNo} 行目: @else が重複しています"
              else
                acc
                // {
                  inherit lineNo;
                  block = acc.block // {
                    matched = true;
                    active = !acc.block.matched;
                    seenElse = true;
                  };
                }
            else if dir.kind == "end" then
              if acc.block == null then
                throw "agent-render.nix: ${toString lineNo} 行目: 対応する @agent・@host が無い @end です"
              else
                acc
                // {
                  inherit lineNo;
                  block = null;
                }
            else
              throw "agent-render.nix: 未知のディレクティブ";

      final = builtins.foldl' step {
        lineNo = 0;
        fence = null;
        block = null;
        out = [ ];
      } lines;

      replaced =
        if final.block != null then
          throw "agent-render.nix: EOF: ${
            if final.block.isHost then "@host" else "@agent"
          } ブロックが @end で閉じられていません"
        else if normSd == null then
          final.out
        else
          map (l: builtins.replaceStrings [ "@SKILL_DIR@" ] [ normSd ] l) final.out;

      # 先頭・末尾の空行を落とし、途中の連続空行を 1 行に圧縮する
      dropLeading =
        xs: if xs != [ ] && builtins.head xs == "" then dropLeading (builtins.tail xs) else xs;
      trimmed = lib.reverseList (dropLeading (lib.reverseList (dropLeading replaced)));
      collapsed =
        (builtins.foldl'
          (
            st: l:
            if l == "" && st.prevBlank then
              st
            else
              {
                prevBlank = l == "";
                lines = st.lines ++ [ l ];
              }
          )
          {
            prevBlank = false;
            lines = [ ];
          }
          trimmed
        ).lines;
    in
    if collapsed == [ ] then "" else lib.concatStringsSep "\n" collapsed + "\n";

  # SKILL.md の YAML frontmatter から metadata.pjp-targets を読む (省略時は全 3 エージェント)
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
        body = builtins.tail lines;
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
            let
              isMeta =
                lib.hasPrefix "metadata:" line
                && (
                  let
                    r = trimStartWs (lib.removePrefix "metadata:" line);
                  in
                  r == "" || lib.hasPrefix "#" r
                );
            in
            acc
            // {
              inherit lineNo;
              inMeta = isMeta;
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
              if indent != depth then
                acc // { inherit lineNo depth; }
              else if !lib.hasPrefix "pjp-targets:" rest then
                acc // { inherit lineNo depth; }
              else
                let
                  val0 = trimStartWs (lib.removePrefix "pjp-targets:" rest);
                  # 末尾の ` #...` / `\t#...` コメントを除去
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
                  throw "agent-render.nix: ${toString lineNo} 行目: metadata.pjp-targets が空です"
                else if unknown != [ ] then
                  throw "agent-render.nix: ${toString lineNo} 行目: metadata.pjp-targets に未知のエージェント名 '${builtins.head unknown}' があります"
                else if hasDup then
                  throw "agent-render.nix: ${toString lineNo} 行目: metadata.pjp-targets に重複があります"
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
        } body;
      in
      if final.result == null then validAgents else final.result;

  supportsTarget = target: skillMd: builtins.elem target (skillTargets skillMd);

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

  # 公開 skill 1 つ分の home.file attrset を作る。
  # - target が metadata.pjp-targets に含まれなければ空の attrset
  # - target == "claude" かつ .claude-plugin/plugin.json があればディレクトリごと source で張る
  # - それ以外は SKILL.md・references/** (.md はレンダリング、その他は source)・pjp-env.txt のみを実体配置
  buildSkillHomeFiles =
    {
      target,
      destPrefix,
      name,
      srcDir,
      host ? null,
    }:
    let
      skillMdPath = srcDir + "/SKILL.md";
      skillMdRaw = builtins.readFile skillMdPath;
      skillDir = "${srcDir}";
      isClaudePlugin = target == "claude" && builtins.pathExists (srcDir + "/.claude-plugin/plugin.json");
    in
    if !(supportsTarget target skillMdRaw) then
      { }
    else if isClaudePlugin then
      {
        "${destPrefix}/${name}".source = srcDir;
      }
    else
      let
        baseFiles = {
          "${destPrefix}/${name}/SKILL.md".text = renderMarkdown {
            inherit target skillDir host;
            text = skillMdRaw;
          };
        };
        envFile = lib.optionalAttrs (builtins.pathExists (srcDir + "/pjp-env.txt")) {
          "${destPrefix}/${name}/pjp-env.txt".source = srcDir + "/pjp-env.txt";
        };
        refsDir = srcDir + "/references";
        refFiles =
          if builtins.pathExists refsDir then
            builtins.listToAttrs (
              map (
                rel:
                let
                  f = refsDir + "/${rel}";
                in
                lib.nameValuePair "${destPrefix}/${name}/references/${rel}" (
                  if lib.hasSuffix ".md" rel then
                    {
                      text = renderMarkdown {
                        inherit target skillDir host;
                        text = builtins.readFile f;
                      };
                    }
                  else
                    {
                      source = f;
                    }
                )
              ) (walkFiles refsDir "")
            )
          else
            { };
      in
      baseFiles // envFile // refFiles;

  # 複数の公開 skill をまとめて home.file attrset にする
  buildPublicSkills =
    {
      target,
      destPrefix,
      skillsDir,
      names,
      host ? null,
    }:
    lib.foldl' (
      acc: name:
      acc
      // buildSkillHomeFiles {
        inherit
          target
          destPrefix
          name
          host
          ;
        srcDir = skillsDir + "/${name}";
      }
    ) { } names;

  # OS・エージェント別冒頭 + 共通指示コア (+ devTracker 節) を組み立てて target 向けにレンダリングする
  composeInstructions =
    {
      target,
      headFile,
      commonFile,
      devTrackerFile ? null,
      host,
    }:
    let
      head = builtins.readFile headFile;
      common = builtins.readFile commonFile;
      combined =
        head
        + "\n"
        + common
        + lib.optionalString (devTrackerFile != null) ("\n" + builtins.readFile devTrackerFile);
    in
    renderMarkdown {
      inherit target host;
      text = combined;
    };
in
{
  inherit
    validAgents
    hostFeatures
    normalizeSkillDir
    renderMarkdown
    skillTargets
    supportsTarget
    buildSkillHomeFiles
    buildPublicSkills
    composeInstructions
    ;
}
