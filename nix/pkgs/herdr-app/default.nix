# herdr-app (herdr の desktop app) の Linux 版。窓を開き、terminal は手元の herdr-core (hc) に持たせる (herdr-core は
# pkgs/herdr-core。home/modules/herdr-app.nix は dotfiles.herdrCore.enable のホストでだけ入れる)。Windows へは
# win/herdr-app/Install-HerdrApp.ps1 が入れる。
#
# nixpkgs に無いので、公式の Linux 版 (https://releases.herdr.dev/app/<版>/herdr-app-<target>.tar.gz) を、Windows の app と同じ版で
# 入れる。版と sha256 は pkgs/herdr-core/releases.json の app (Windows の Install-HerdrApp.ps1 と CI の check-herdr-app-version.sh も
# 読む 1 か所)。sha256 は公式の app/<版>/manifest.json の値と同じ。tar の中身は herdr-app/ の下に herdr-app (動的リンクの単体の
# binary)・herdr-app.svg (アイコン)・LICENSE・THIRD-PARTY-NOTICES。
#
# ## ライブラリ
#
# binary の interpreter は /lib64/ld-linux-x86-64.so.2 で、NEEDED は libxcb・libxkbcommon・libgcc_s・libc・libm。窓を描くときに
# libvulkan・libEGL・libwayland-client・libwayland-egl・libxkbcommon-x11 を dlopen で読む (wgpu と winit)。autoPatchelfHook で
# interpreter と NEEDED を store のものにし、dlopen で読むものは runtimeDependencies で RUNPATH に足す (dlopen は呼んだ binary の
# RUNPATH を探す)。LD_LIBRARY_PATH は使わない: 窓が立てる core と、その terminal の子 (ユーザーの shell・agent) にまで写るため。
# GPU の driver (Vulkan の ICD・EGL の vendor・Mesa) は、nixpkgs の vulkan-loader と libglvnd が NixOS の /run/opengl-driver から読む
# (NixOS でない Linux では、そのホストの driver を読めない。nixGL などで包む。nix/README.md の「herdr-app (Linux) を Nix で入れる」)。
#
# ## 自己更新の取得元を、固定した版だけを載せたフィードにする
#
# app は自分で新しい版に上がる (src/update.rs。取得元は環境変数 HERDR_RELEASES_URL、無ければ https://releases.herdr.dev)。store の
# binary は書き換えられず、上がる先も dotfiles が決めたいので、Windows と同じく、固定した版だけを載せたフィード (app/latest.json・
# core/latest.json・core/<版>/manifest.json。成果物の URL は公式の版つき URL、sha256 は releases.json の値) を $out/share に置き、
# bin/herdr-app の包み (makeWrapper) が HERDR_RELEASES_URL をそこへの file:// の URL にして本物 (libexec/) を起こす。app は
# フィードに載った版 (= 今の版) にしか上がらず、「Up to date」になる。
#
#   - 包みの env は、app が立てる core (と、その terminal) にも写りうる。core も同じフィードを読み、同じ固定の版 (core の 3 つの
#     target) を見る。手元の core は nix のものとして `hc update` を断り、`hc machine add --install` が SSH 先に入れる core は、
#     固定した版を固定した sha256 で確かめる (Windows の herdr-app と同じ)
#   - ユーザーが自分で HERDR_RELEASES_URL を置いていても、フィードの URL に替える (Windows の Install-HerdrApp.ps1 と同じ)
{
  lib,
  stdenv,
  fetchurl,
  autoPatchelfHook,
  makeWrapper,
  copyDesktopItems,
  makeDesktopItem,
  writeText,
  libxcb,
  libxkbcommon,
  libglvnd,
  vulkan-loader,
  wayland,
}:

let
  releases = lib.importJSON ../herdr-core/releases.json;
  inherit (releases.app) version;
  base = "https://releases.herdr.dev";
  # system → 配布物の target (releases.json の app.sha256 の名前。公式の manifest の targets の名前と同じ)
  targets = {
    x86_64-linux = "linux-x86_64";
    aarch64-linux = "linux-aarch64";
  };
  system = stdenv.hostPlatform.system;
  target = targets.${system} or (throw "herdr-app ${version}: ${system} には入れない (Linux だけ)");

  appUrl = t: "${base}/app/${version}/herdr-app-${t}.tar.gz";
  coreUrl =
    t:
    if t == "windows-x86_64" then
      "${base}/core/${releases.core.version}/herdr-core-windows-x86_64.zip"
    else
      "${base}/core/${releases.core.version}/herdr-core-${t}.tar.gz";

  # フィードの中身 (公式の manifest と同じ形。冒頭の「自己更新の取得元を、固定した版だけを載せたフィードにする」)。app は Linux の
  # target だけ、core は releases.json の 3 つ (SSH 先の Linux・Windows の machine に core を入れるときの target も載せる)
  appFeed = builtins.toJSON {
    inherit version;
    targets = lib.genAttrs (builtins.attrValues targets) (t: {
      url = appUrl t;
      sha256 = releases.app.sha256.${t};
    });
  };
  coreFeed = builtins.toJSON {
    inherit (releases.core) version generation;
    targets = lib.mapAttrs (t: sha256: {
      url = coreUrl t;
      inherit sha256;
    }) releases.core.sha256;
  };
  appFeedFile = writeText "herdr-app-latest.json" appFeed;
  coreFeedFile = writeText "herdr-core-latest.json" coreFeed;

  # dlopen で読むライブラリ (冒頭の「ライブラリ」)。RUNPATH に足す
  runtimeLibs = [
    libglvnd
    vulkan-loader
    wayland
    libxkbcommon
  ];
in
stdenv.mkDerivation (finalAttrs: {
  pname = "herdr-app";
  inherit version;

  src = fetchurl {
    url = appUrl target;
    sha256 = releases.app.sha256.${target};
  };

  sourceRoot = "herdr-app";

  nativeBuildInputs = [
    autoPatchelfHook
    makeWrapper
    copyDesktopItems
  ];

  buildInputs = [
    libxcb
    libxkbcommon
    (lib.getLib stdenv.cc.cc)
  ];

  runtimeDependencies = runtimeLibs;

  dontConfigure = true;
  dontBuild = true;
  dontStrip = true;

  desktopItems = [
    (makeDesktopItem {
      name = "herdr-app";
      desktopName = "Herdr";
      comment = "herdr-core の terminal と agent を space と tab に並べて見る desktop app";
      exec = "herdr-app";
      icon = "herdr-app";
      categories = [
        "Development"
        "System"
        "TerminalEmulator"
      ];
      startupNotify = true;
    })
  ];

  installPhase = ''
    runHook preInstall

    install -Dm755 herdr-app $out/libexec/herdr-app/herdr-app
    install -Dm644 herdr-app.svg $out/share/icons/hicolor/scalable/apps/herdr-app.svg
    install -Dm644 LICENSE $out/share/doc/herdr-app/LICENSE
    install -Dm644 THIRD-PARTY-NOTICES $out/share/doc/herdr-app/THIRD-PARTY-NOTICES

    feed=$out/share/herdr-app/releases
    install -Dm644 ${appFeedFile} $feed/app/latest.json
    install -Dm644 ${coreFeedFile} $feed/core/latest.json
    # app を上げた後に app が打つ hc update --version <版> は、この版つきの manifest を読む (Windows のフィードと同じ)
    install -Dm644 ${coreFeedFile} $feed/core/${releases.core.version}/manifest.json

    makeWrapper $out/libexec/herdr-app/herdr-app $out/bin/herdr-app \
      --set HERDR_RELEASES_URL "file://$feed"

    runHook postInstall
  '';

  # autoPatchelfHook の後 (fixup の後) に、版と、RUNPATH・フィード・包みを確かめる。窓は開かない (build の sandbox に display が無い)
  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck

    actual=$(HOME=$TMPDIR $out/bin/herdr-app --version)
    echo "herdr-app --version: $actual"
    [[ $actual == "herdr-app ${version}" ]]

    rpath=$(patchelf --print-rpath $out/libexec/herdr-app/herdr-app)
    for lib in ${lib.concatMapStringsSep " " (p: "${lib.getLib p}/lib") runtimeLibs}; do
      if [[ :$rpath: != *:$lib:* ]]; then
        echo "RUNPATH に $lib が無い (dlopen で読めない): $rpath" >&2
        exit 1
      fi
    done
    echo "RUNPATH に dlopen で読むライブラリ (${lib.concatMapStringsSep "・" lib.getName runtimeLibs}) がある"

    feed=$out/share/herdr-app/releases
    grep -qF 'HERDR_RELEASES_URL' $out/bin/herdr-app
    grep -qF "file://$feed" $out/bin/herdr-app
    for f in app/latest.json core/latest.json core/${releases.core.version}/manifest.json; do
      [[ -s $feed/$f ]]
    done
    echo "包みは HERDR_RELEASES_URL を固定した版だけのフィード ($feed) にする"

    [[ -f $out/share/applications/herdr-app.desktop ]]
    [[ -f $out/share/icons/hicolor/scalable/apps/herdr-app.svg ]]

    runHook postInstallCheck
  '';

  # home の評価のテスト (tests/herdr-app.nix) がフィードの中身を照らす
  passthru = {
    inherit appFeed coreFeed;
    feedDir = "${placeholder "out"}/share/herdr-app/releases";
  };

  meta = {
    description = "herdr-app: herdr-core の terminal と agent を並べて見る desktop app (releases.herdr.dev の build 済みの binary)";
    homepage = "https://github.com/herdrdev/herdr-app";
    license = lib.licenses.asl20;
    platforms = builtins.attrNames targets;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    mainProgram = "herdr-app";
  };
})
