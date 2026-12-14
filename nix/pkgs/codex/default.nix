# Codex CLI (OpenAI のコーディング エージェントの CLI)。home には home/modules/packages.nix が dotfiles.codex.enable のホストに入れ、
# Windows へは win/codex/Install-Codex.ps1 が入れる。
#
# nixpkgs の codex は使わない (dotfiles の nixpkgs の固定の版が遅れ、新しいモデルを使える版まで上げられない)。公式の GitHub の release
# (openai/codex の tag rust-v<版>) の codex-package-<target>.tar.gz を、Windows と同じ版で入れる。版と sha256 は隣の releases.json
# (Windows の Install-Codex.ps1 と CI の check-codex-version.sh も読む 1 か所)。sha256 は release の codex-package_SHA256SUMS と、
# GitHub が asset に付ける digest と同じ値。上げ方は win/README.md の「Codex CLI の新しい版が出たとき」。
#
# ## package の形のまま置く
#
# tar の中身は最上位に bin/ (codex と helper の codex-code-mode-host・codex-exec-server)・codex-path/ (同梱の rg)・codex-resources/
# (Linux は sandbox の bwrap、どれも voice の host と runtime)・codex-package.json (layoutVersion・version・target・entrypoint)。どの
# binary も公式の build のまま (Linux は static-pie、macOS は署名済み) なので、中身を変えずに libexec/codex/ に置き、bin/codex は
# libexec/codex/bin/codex への symlink にする (helper を PATH に並べない)。
#
#   - codex は自分の実体のパス (symlink をたどった先) の bin/ の親に codex-package.json があれば package の形と読み、同梱の rg・
#     helper・resources を使う (codex-rs の install-context の CodexPackageLayout)。symlink は実体をたどるので当たる。包み
#     (makeWrapper) にしないのは、codex の daemon が、置いた exe と動いている exe の中身を照らすため (nixpkgs の codex の注釈)
#   - store の中は codex の自己更新の対象にならない (置き場所が ~/.codex/packages/standalone でも Homebrew でもないので、更新の
#     手 (install script の latest) を出さない)。版は releases.json を上げる PR で、Windows と一緒に上げる
#   - fixup はしない (strip・patchelf・shebang の書き換えで公式の binary と macOS の署名を変えない)。Linux の voice の host
#     (codex-resources/voice/bin/codex-voice-host) は glibc の動的な binary のままで、NixOS では動かない (声の入力だけが使えない)
#
# 補完 (bash / fish / zsh) は、置いた codex に `codex completion <shell>` で出させる。
{
  lib,
  stdenvNoCC,
  fetchurl,
  installShellFiles,
  jq,
}:

let
  releases = lib.importJSON ./releases.json;
  inherit (releases) version;
  # system → 配布物の target (releases.json の sha256 の名前。asset の名前と codex-package.json の target と同じ)
  targets = {
    x86_64-linux = "x86_64-unknown-linux-musl";
    aarch64-linux = "aarch64-unknown-linux-musl";
    aarch64-darwin = "aarch64-apple-darwin";
  };
  system = stdenvNoCC.hostPlatform.system;
  target = targets.${system} or (throw "codex ${version}: ${system} の配布物は無い");
in
stdenvNoCC.mkDerivation {
  pname = "codex";
  inherit version;

  src = fetchurl {
    url = "https://github.com/openai/codex/releases/download/rust-v${version}/codex-package-${target}.tar.gz";
    sha256 = releases.sha256.${target};
  };

  # tar の中身はディレクトリを持たず最上位に並ぶので、展開した場所をそのまま使う
  sourceRoot = ".";

  nativeBuildInputs = [ installShellFiles ];

  dontConfigure = true;
  dontBuild = true;
  dontFixup = true;

  installPhase = ''
    runHook preInstall

    mkdir -p $out/libexec/codex $out/bin
    cp -R bin codex-path codex-resources codex-package.json $out/libexec/codex/
    ln -s ../libexec/codex/bin/codex $out/bin/codex
    # codex は設定とログを ~/.codex に置くので、HOME を build の一時ディレクトリへ向けて打つ
    export HOME=$TMPDIR
    installShellCompletion --cmd codex \
      --bash <($out/bin/codex completion bash) \
      --fish <($out/bin/codex completion fish) \
      --zsh <($out/bin/codex completion zsh)

    runHook postInstall
  '';

  # 版と、package の形 (codex が同梱の rg と helper を使う前提) を照らす
  doInstallCheck = true;
  nativeInstallCheckInputs = [ jq ];
  installCheckPhase = ''
    runHook preInstallCheck

    actual=$(HOME=$TMPDIR $out/bin/codex --version)
    echo "codex --version: $actual"
    [[ $actual == "codex-cli ${version}" ]]

    pkg=$out/libexec/codex
    jq -e --arg v ${version} --arg t ${target} \
      '.layoutVersion == 1 and .version == $v and .target == $t and .entrypoint == "bin/codex" and .pathDir == "codex-path"' \
      $pkg/codex-package.json
    for exe in bin/codex-code-mode-host bin/codex-exec-server codex-path/rg; do
      if [[ ! -x $pkg/$exe ]]; then
        echo "package に $exe が無い (codex が同梱の rg と helper を使えない)" >&2
        exit 1
      fi
    done
    echo "codex-package.json は ${version} の ${target} で、同梱の rg と helper がある"

    runHook postInstallCheck
  '';

  meta = {
    description = "Codex CLI (OpenAI のコーディング エージェントの CLI。GitHub の release の build 済みの package)";
    homepage = "https://github.com/openai/codex";
    changelog = "https://github.com/openai/codex/releases/tag/rust-v${version}";
    license = lib.licenses.asl20;
    platforms = builtins.attrNames targets;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    mainProgram = "codex";
  };
}
