# Google 日本語入力の設定 (config1.db) とユーザー辞書 (user_dictionary.db) を、repo のテキストと
# 行き来させる CLI (ADR 015)。Windows には触らない (置くのと変換サーバーを落とすのは
# Windows の runner の手順 google-ime。runner の試験は、この CLI と同じバイト列になるかを突き合わせる)。
#
# Go の標準ライブラリだけで書き、cgo も使わない。Mozc の .proto の写し (proto/) を実行ファイルに埋め込み、
# 起動のたびに読んで protobuf の型の表を作る (protoc も、生成したコードも要らない)。
#
# この package の build ではテストを流さない。テストは flake の checks の pjp-google-ime-unittest
# (この package を doCheck = true に戻したもの) と、静的解析もする CI の go (.github/workflows/go.yml) が流す。
{
  lib,
  buildGoModule,
}:

buildGoModule {
  pname = "pjp-google-ime";
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./go.mod
      (lib.fileset.fileFilter (file: file.hasExt "go" || file.hasExt "proto") ./.)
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
    description = "Google 日本語入力の設定とユーザー辞書を、テキストと行き来させる";
    mainProgram = "pjp-google-ime";
    platforms = lib.platforms.linux;
  };
}
