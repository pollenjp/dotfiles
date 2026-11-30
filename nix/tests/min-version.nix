# ホスト定義の最小バージョン検査 (`minVersion`) を評価時に確かめる。
#
# flake.nix の checks (`min-version-state`) から呼ぶ。
#
# ## 確かめること
#
#   - `mkHome` に現在の版以下の `minVersion` (`version`) を渡すと評価が通り、`config.dotfiles.minVersion` に反映される
#   - `mkHome` に未来の `minVersion = "9.0.0"` と未知の引数 (`futureBrandNewArg`) を同時に渡すと、未知引数エラーより先に評価が止まる
#   - `mkHome` に不正な形式の `minVersion` (`"v1.0.0"`) を渡すと評価が止まる
#   - `modules` 経由で未来の `dotfiles.minVersion = "9.0.0"` を渡すと、`home-manager` の `assertions` が失敗して評価が止まる
{
  lib,
  pkgs,
  mkHome,
  version,
}:

let
  okHost = mkHome {
    username = "tester";
    system = "x86_64-linux";
    minVersion = version;
  };

  futureWithUnknown = builtins.tryEval (mkHome {
    username = "tester";
    system = "x86_64-linux";
    minVersion = "9.0.0";
    futureBrandNewArg = {
      enable = true;
    };
  });

  badFormat = builtins.tryEval (mkHome {
    username = "tester";
    system = "x86_64-linux";
    minVersion = "v1.0.0";
  });

  # home-manager は assertion が落ちていると config を読んだ時点で throw する ("Failed assertions")。
  moduleFuture = builtins.tryEval (
    (mkHome {
      username = "tester";
      system = "x86_64-linux";
      modules = [
        { dotfiles.minVersion = "9.0.0"; }
      ];
    }).config.dotfiles.minVersion
  );

  checks = [
    {
      name = "minVersion = version が config.dotfiles.minVersion に入る";
      ok = okHost.config.dotfiles.minVersion == version;
    }
    {
      name = "minVersion = version では全 assertion が通る";
      ok = builtins.all (a: a.assertion) okHost.config.assertions;
    }
    {
      name = "未来の minVersion + 未知引数は評価で止まる";
      ok = !futureWithUnknown.success;
    }
    {
      name = "不正な形式の minVersion (v1.0.0) は評価で止まる";
      ok = !badFormat.success;
    }
    {
      name = "modules 経由の未来の dotfiles.minVersion は assertions 失敗で評価が止まる";
      ok = !moduleFuture.success;
    }
  ];

  failed = map (c: c.name) (builtins.filter (c: !c.ok) checks);
in
assert lib.assertMsg (failed == [ ]) "min-version.nix failed: ${lib.concatStringsSep ", " failed}";
pkgs.runCommand "min-version-state" { } ''
  touch $out
''
