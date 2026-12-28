# ハブと子の道具 (pjp hub・pjp child・pjp mark・pjp pack・pjp mq)・skill と共通指示の render (pjp render) と入口 pjp (dotfiles-private の ADR 124)。使い方は nix/README.md・win/README.md の
# 「ハブと子の道具 (pjp-tools)」と、この dir の README.md。
#
# Linux と Windows の両方に、この 1 つの workspace を置く: Linux はこの package (home には modules/pjp-tools.nix が、hc が入るホスト
# (dotfiles.herdrCore.enable)・claude-skills の道具を使うホスト (dotfiles.privateSkills.enable)・エージェントを使うホストに入れる)、Windows は CI
# (.github/workflows/pjp-tools-release.yml) が workspace の git の tree の hash ごとの Release に置いた exe を、runner の手順 pjp-tools が
# 確かめて %LOCALAPPDATA%\dotfiles\bin\ に置く。形は claude-selector と同じ:
#
#   - rustPlatform.buildRustPackage と Cargo.lock (cargoLock.lockFile)。crate の版は公開から 7 日以上経ったものに限る
#   - この package (home と packages.pjp-tools) の build では cargo test を流さない (doCheck = false。各 PC の switch の build の
#     6 割が試験だったため)。試験は flake の checks の pjp-tools-test (この package を doCheck = true に戻したもの。CI と
#     nix flake check) だけで流す (何を確かめるかは各 crate の試験の先頭)。pjp-tools-lint は cargo fmt --check と cargo clippy
#     -D warnings。Windows の側は CI の pjp-tools が windows-latest で clippy と test を流す
#   - 直すときの道具は flake の devShells.pjp-tools (cargo・rustc・clippy・rustfmt・git)
#
# src は nix/ を root にし、workspace と、pjp-hc-hub の試験が読む skill の図の雛形 (files/claude/skills/pjp-hc-hub/assets/panel) と、
# 雛形の細かさの倍率を書いた panel-figures.md と、pjp-mq の試験が読む agent-selector の選択肢 (pkgs/agent-selector/src/choice.rs。CLI の
# 並びと既定の model を突き合わせる) だけを入れる (cargoRoot・buildAndTestSubdir で workspace に入って作る)。workspace の外のものと git
# (ハブを一時ディレクトリに作る) は試験 (pjp-tools-test) だけが使う
#
# crate を渡すと、その crate (と、それが読む crate) だけを作り・試験する package になる (cargo の -p。exe もその crate のものだけ。workspace の
# ほかの crate の試験 (git を打つ) を待たない)。pname と mainProgram は crate の名前になる
{
  lib,
  rustPlatform,
  git,
  crate ? null,
}:

rustPlatform.buildRustPackage {
  pname = if crate == null then "pjp-tools" else crate;
  version = "0.1.0";

  src = lib.fileset.toSource {
    root = ../..;
    fileset = lib.fileset.unions [
      ./Cargo.toml
      ./Cargo.lock
      ./crates
      ../agent-selector/src/choice.rs
      ../../files/claude/skills/pjp-hc-hub/assets/panel
      ../../files/claude/skills/pjp-hc-hub/references/panel-figures.md
    ];
  };
  cargoRoot = "pkgs/pjp-tools";
  buildAndTestSubdir = "pkgs/pjp-tools";

  cargoLock.lockFile = ./Cargo.lock;

  cargoBuildFlags = lib.optionals (crate != null) [
    "-p"
    crate
  ];
  cargoTestFlags = lib.optionals (crate != null) [
    "-p"
    crate
  ];

  # 試験は flake の checks の pjp-tools-test だけで流す (上の頭のコメント)
  doCheck = false;
  nativeCheckInputs = [ git ];

  meta = {
    description =
      if crate == null then
        "ハブと子の道具 (pjp hub・child・mark・pack・render・mq・agent) と入口 pjp"
      else
        "pjp-tools の crate ${crate}";
    mainProgram = if crate == null then "pjp" else crate;
    platforms = lib.platforms.unix;
  };
}
