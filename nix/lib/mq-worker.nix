# dotfiles.mq.worker (pjp mq の release 専用ワーカーの、このホストだけの値。home/options.nix) から、~/.config/pjp/mq.host.toml の中身を作る。
#
#   hostToml <worker>     mq.host.toml の中身
#   values <at> <worker>  書いてある値を { name; value; } の list で (cli・level・model・effort の順)。書けない組なら、at を頭に付けた文で止める
#
# worker は { cli; } か { cli; level; } か { cli; model; effort; } (書かない値は null でもよい)。
#
# 見本 (読み手の pjp mq の試験が、読めることを確かめるファイル) の値の行だけを、宣言の値の行に替えて作る。コメントと形をここに写さない
# (頭のコメントは、pjp mq doctor が「dotfiles が配ったもの」と見分ける印でもある)。
{ lib }:

let
  sample = builtins.readFile ../pkgs/pjp-tools/crates/pjp-mq/assets/host-mq.toml;
  # 見本の、値の行より上
  table = "[release.worker]\n";
  top = builtins.head (lib.splitString table sample) + table;

  values =
    at: worker:
    let
      has = k: worker.${k} or null != null;
      beside = lib.findFirst has null [
        "model"
        "effort"
      ];
    in
    if !has "cli" then
      throw "${at} に cli がない"
    else if has "level" && beside != null then
      throw "${at} の level と ${beside} は一緒に書けない (level は、対応表から model と effort の両方を引く)"
    else if has "model" != has "effort" then
      throw "${at} に ${
        if has "model" then "effort" else "model"
      } がない (model と effort は、2 つとも書くか、2 つとも書かない)"
    else
      map (name: lib.nameValuePair name worker.${name}) (
        builtins.filter has [
          "cli"
          "level"
          "model"
          "effort"
        ]
      );
in
{
  inherit values;

  # 値の字は option の型が絞っている (" と \ を含まない) ので、そのまま囲める
  hostToml =
    worker:
    top + lib.concatMapStrings (v: "${v.name} = \"${v.value}\"\n") (values "dotfiles.mq.worker" worker);
}
