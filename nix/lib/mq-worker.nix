# dotfiles.mq.worker (pjp mq の release 専用ワーカーの、このホストだけの値。home/options.nix) から、~/.config/pjp/mq.host.toml の中身を作る。
# home/modules/pjp-tools.nix が使う。
#
#   hostToml <{ cli; model; effort; }>   mq.host.toml の中身
#
# 見本 (読み手の pjp mq の試験が、読めることを確かめるファイル) の値の行だけを、宣言の値に替えて作る。コメントと形をここに写さない
# (頭のコメントは、pjp mq doctor が「dotfiles が配ったもの」と見分ける印でもある)。
{ lib }:

let
  sample = builtins.readFile ../pkgs/pjp-tools/crates/pjp-mq/assets/host-mq.toml;
in
{
  hostToml =
    worker:
    lib.concatMapStringsSep "\n" (
      line:
      let
        key = builtins.head (lib.splitString " = " line);
      in
      # 値の字は option の型が絞っている (" と \ を含まない) ので、そのまま囲める
      if worker ? ${key} then ''${key} = "${worker.${key}}"'' else line
    ) (lib.splitString "\n" sample);
}
