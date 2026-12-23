# 1Password の承認ダイアログが出ている間に、要求元を Windows と Linux をまたいだ
# 1 本の木で出す (ADR 012)。root は要らない。
#
# Go の標準ライブラリだけで書き、cgo も使わない (閉包は、静的な実行ファイル 1 つと tzdata)。
# Windows 側は powershell.exe (WSL の interop) で、記録は system の journalctl で取るので、どちらも PATH から起こす。
#
# この package の build ではテストを流さない (各 PC の switch を軽くする)。テストは flake の checks の
# pjp-who-is-asking-unittest (この package を doCheck = true に戻したもの) と、静的解析もする CI の go
# (.github/workflows/go.yml) が流す。
{
  lib,
  buildGoModule,
}:

buildGoModule {
  pname = "pjp-who-is-asking";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./go.mod
      (lib.fileset.fileFilter (file: file.hasExt "go") ./.)
    ];
  };

  # 依存が無い
  vendorHash = null;

  env.CGO_ENABLED = 0;
  ldflags = [
    "-s"
    "-w"
  ];

  doCheck = false;

  meta = {
    description = "1Password の承認ダイアログの要求元を、Windows と Linux をまたいだ木で出す";
    mainProgram = "pjp-who-is-asking";
    platforms = lib.platforms.linux;
  };
}
