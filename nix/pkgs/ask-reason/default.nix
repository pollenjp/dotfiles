# ask-reason (AI のコーディング エージェントが人に何かを求めるコマンドを打つ直前に、理由の窓を出す自作の OSS。pollenjp/ask-reason) の
# Linux と WSL の側。
#
# GitHub の Release に置いた静的な実行ファイル (musl。ask-reason-<arch>-linux) を、版と system ごとの SHA-256 で固定して入れる。
# SHA-256 は Release の隣の .sha256 の値。WSL の実行ファイルは規則を読み、hook に答え、記録を書き、窓は Windows の ask-reason.exe
# (win/ask-reason/Install-AskReason.ps1 が同じ版の MSI で入れる) に出させる。WSL の側が渡す依頼の形 (版。0.1.0 から 0.2.0 まで同じ 1) が
# 変わった版どうしでは窓が出ないので、版を上げるときは version とこの表を、Install-AskReason.ps1 の表と同じ PR で上げる (手順は
# nix/README.md の「ask-reason の新しい版を出したとき」)。
#
# ask-reason の flake (packages.ask-reason) を input にしないのは、op-reason (pkgs/op-reason) と同じく、flake-lock-age.sh が github の
# input に commit から 7 日の猶予を課すため (公開したばかりの版では update が止まり、CI の lock-age が落ちる。release-age.nix の例外は
# nixpkgs にしか効かない)。input にすると、各マシンで ask-reason の Rust を build することにもなる。自作のアプリの Release なので、
# 公開からの猶予は置かず、中身を SHA-256 で固定する。依存の更新 (.claude/skills/pjp-dotfiles-deps) も、ここは見ない (deps.toml の skip)。
#
# マシンごとの既定 (Windows の ask-reason.exe の場所 ASK_REASON_EXE) は、ここには入れず home/modules/ask-reason.nix が包む。
{
  lib,
  stdenvNoCC,
  fetchurl,
}:

let
  version = "0.2.0";
  # system → Release の asset の名前と、その .sha256 の値
  # (https://github.com/pollenjp/ask-reason/releases/download/v<version>/<name>.sha256)
  assets = {
    x86_64-linux = {
      name = "ask-reason-x86_64-linux";
      sha256 = "e37029a9eb317fa9b426a916c5899b2ae97f30f9b86f32a8fa6123f6c77a2c92";
    };
    aarch64-linux = {
      name = "ask-reason-aarch64-linux";
      sha256 = "d973be82dedc7a037be00e05404bd08038f34c74d76731a5deec0e1b326bf93a";
    };
  };
  system = stdenvNoCC.hostPlatform.system;
  asset =
    assets.${system}
      or (throw "ask-reason ${version}: ${system} の配布物は無い (Linux の x86_64 と aarch64 だけ)");
in
stdenvNoCC.mkDerivation {
  pname = "ask-reason";
  inherit version;

  src = fetchurl {
    url = "https://github.com/pollenjp/ask-reason/releases/download/v${version}/${asset.name}";
    inherit (asset) sha256;
  };

  # 静的リンクの実行ファイルを、そのまま置く
  dontUnpack = true;
  dontConfigure = true;
  dontBuild = true;
  dontStrip = true;
  dontPatchELF = true;

  installPhase = ''
    runHook preInstall

    install -Dm755 "$src" "$out/bin/ask-reason"

    runHook postInstall
  '';

  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck

    # 記録と規則を build の一時ディレクトリに向ける (hook は呼び出しの記録を書く)
    export HOME=$TMPDIR XDG_STATE_HOME=$TMPDIR/state XDG_CONFIG_HOME=$TMPDIR/config
    unset WSL_DISTRO_NAME ASK_REASON_EXE ASK_REASON_RULES ASK_REASON_LANG

    got=$("$out/bin/ask-reason" --version)
    if [[ $got != "ask-reason ${version}" ]]; then
      echo "ask-reason --version が「ask-reason ${version}」でなく「$got」 (Release の asset と version が食い違う)" >&2
      exit 1
    fi

    # hook claude は、規則に当たらないコマンドには何も返さない (コマンドを止めない)
    got=$("$out/bin/ask-reason" hook claude \
      <<<'{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_use_id":"t1","session_id":"s1","tool_input":{"command":"make","description":"Build it"}}')
    if [[ -n $got ]]; then
      echo "ask-reason hook claude が、規則に当たらないコマンドに答えを返した: $got" >&2
      exit 1
    fi

    # 理由の無い gh auth login (規則 gh-auth-login は理由を要る) は、理由の付け方を添えて断る。止めるのは JSON の答えで、終了コードは 0
    rc=0
    got=$("$out/bin/ask-reason" hook claude \
      <<<'{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_use_id":"t2","session_id":"s1","tool_input":{"command":"gh auth login --web"}}') || rc=$?
    if [[ $rc != 0 ]] || [[ $got != *'"permissionDecision":"deny"'* ]] || [[ $got != *ASK_REASON* ]]; then
      echo "ask-reason hook claude が、理由の無い gh auth login を ASK_REASON の書き方を添えて断らない (rc=$rc): $got" >&2
      exit 1
    fi

    runHook postInstallCheck
  '';

  meta = {
    description = "Shows why an AI coding agent asks for your approval, before it asks";
    homepage = "https://github.com/pollenjp/ask-reason";
    license = with lib.licenses; [
      mit
      asl20
    ];
    mainProgram = "ask-reason";
    platforms = builtins.attrNames assets;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
