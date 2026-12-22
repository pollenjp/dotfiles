# Claude Code (Anthropic のコーディング エージェントの CLI) の、Linux と macOS の package。
#
# 公式の GitHub の release (anthropics/claude-code の tag v<版>) の claude-<platform>.tar.gz を、Windows と同じ版で入れる。版と sha256 は
# 隣の releases.json (Windows と同じ版にするための 1 か所)。sha256 は release の SHASUMS256.txt (Anthropic の鍵で署名した
# SHASUMS256.txt.sig つき。署名は CI の nix/scripts/check-claude-code-version.sh が確かめる) と、GitHub が asset に付ける digest と同じ値。
# 上げ方は win/README.md の「Claude Code の新しい版が出たとき」。
#
# 前は mise が claude@latest (猶予 1 日) を入れていた。版が手元ごとにずれ、Windows (winget の固定した版) とも揃わないので、この package に
# 替えた (nix/scripts/bootstrap-mise.sh が前の mise の claude を [tools] から外す)。
#
# ## 置き方
#
# tar の中身は最上位の claude 1 つ (Bun で build した単一の実行ファイル。Linux は glibc の動的な binary、macOS は署名済み)。
#
#   - 実体は libexec/claude-code/claude に置き、bin/claude はそれを起こす包み (makeWrapper) にする。包みの先の名前を claude にして、
#     動いている process の名前 (/proc/<pid>/comm) を claude のままにする (nixpkgs の wrapProgram の形だと .claude-wrapped になる)
#   - Linux は autoPatchelfHook で interpreter を store の glibc に向ける (NixOS には /lib64/ld-linux-x86-64.so.2 が無い)。strip はしない
#     (Bun の実行ファイルは .bun の section に JS を埋め込んでいて、strip すると Bun の runtime だけが動く。nixpkgs の claude-code と同じ)
#   - macOS は署名を変えないよう、実体に手を入れない (strip しない。patchelf は ELF だけ)
#
# ## 自動更新を止める (包みの env)
#
# Claude Code は、package manager の置き場所でない claude を native の install と読み、自分で新しい版を ~/.local/share/claude/versions に
# 落として ~/.local/bin/claude を張る (store の中でも同じ。claude doctor が Running: native・Auto-updates: enabled と出す)。~/.local/bin は
# PATH で profile より前にあるので、固定した版より新しい版が先に引かれてしまう。包みで次を立てる (nixpkgs の claude-code と同じ値):
#
#   DISABLE_AUTOUPDATER=1          裏の自動更新を止める (claude update を手で打てば上がるが、dotfiles は打たない)
#   DISABLE_INSTALLATION_CHECKS=1  native の置き場所の警告 (~/.local/bin が無い・claude install を勧める) を出さない
#   FORCE_AUTOUPDATE_PLUGINS=1     DISABLE_AUTOUPDATER が一緒に止める plugin の自動更新は続ける (既定。外から 0 を渡せば止まる)
#
# 同じ値は Claude Code の settings.json の env にも書く (home/modules/claude.nix の claude-env。Windows の settings.json と揃える)。
#
# license は書かない。Claude Code は Anthropic の商用の規約の下の配布物で、nixpkgs の unfree の印を付けると、allowUnfree を立てない
# dotfiles の pkgs が評価を断る (nixpkgs の claude-code は unfree)。
{
  lib,
  stdenvNoCC,
  fetchurl,
  makeWrapper,
  autoPatchelfHook,
}:

let
  releases = lib.importJSON ./releases.json;
  inherit (releases) version;
  # system → 配布物の platform (releases.json の sha256 の名前。asset の名前 claude-<platform>.tar.gz と同じ字)
  platforms = {
    x86_64-linux = "linux-x64";
    aarch64-linux = "linux-arm64";
    aarch64-darwin = "darwin-arm64";
  };
  inherit (stdenvNoCC) hostPlatform;
  platform =
    platforms.${hostPlatform.system}
      or (throw "claude-code ${version}: ${hostPlatform.system} の配布物は無い");
in
stdenvNoCC.mkDerivation {
  pname = "claude-code";
  inherit version;

  src = fetchurl {
    url = "https://github.com/anthropics/claude-code/releases/download/v${version}/claude-${platform}.tar.gz";
    sha256 = releases.sha256.${platform};
  };

  # tar の中身はディレクトリを持たず、最上位に claude だけが並ぶ
  sourceRoot = ".";

  nativeBuildInputs = [ makeWrapper ] ++ lib.optionals hostPlatform.isElf [ autoPatchelfHook ];

  dontConfigure = true;
  dontBuild = true;
  # strip すると埋め込んだ JS (.bun の section) が落ちる
  dontStrip = true;

  installPhase = ''
    runHook preInstall

    install -Dm755 claude $out/libexec/claude-code/claude
    makeWrapper $out/libexec/claude-code/claude $out/bin/claude \
      --inherit-argv0 \
      --set DISABLE_AUTOUPDATER 1 \
      --set DISABLE_INSTALLATION_CHECKS 1 \
      --set-default FORCE_AUTOUPDATE_PLUGINS 1

    runHook postInstall
  '';

  # 版と、包みが自動更新を止めること (claude doctor の Auto-updates の行) を照らす。claude は設定を ~/.claude と ~/.claude.json に置くので、
  # HOME を build の一時ディレクトリへ向けて打つ。doctor は API に届くかも見るが、届かなくても (Linux の sandbox) 終了コードは 0 で、行は出る。
  # doctor を照らすのは Linux だけ (macOS の sandbox で doctor がどう振る舞うかは確かめていない。落ちると Mac の switch が止まる。包みの字は同じ)
  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck

    export HOME=$TMPDIR
    actual=$($out/bin/claude --version </dev/null)
    echo "claude --version: $actual"
    [[ $actual == "${version} (Claude Code)" ]]
  ''
  + lib.optionalString hostPlatform.isLinux ''
    doctor=$(timeout 120 $out/bin/claude doctor </dev/null 2>&1 || true)
    if ! grep -q 'Auto-updates: disabled' <<<"$doctor"; then
      echo "claude doctor が自動更新を止めたと出さない (包みの DISABLE_AUTOUPDATER が効いていない):" >&2
      echo "$doctor" >&2
      exit 1
    fi
    echo "claude doctor: 自動更新は止まっている"
  ''
  + ''

    runHook postInstallCheck
  '';

  meta = {
    description = "Claude Code (Anthropic のコーディング エージェントの CLI。GitHub の release の build 済みの binary)";
    homepage = "https://github.com/anthropics/claude-code";
    changelog = "https://github.com/anthropics/claude-code/blob/v${version}/CHANGELOG.md";
    platforms = builtins.attrNames platforms;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    mainProgram = "claude";
  };
}
