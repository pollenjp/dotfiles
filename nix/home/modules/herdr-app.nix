# herdr-app (herdr の desktop app) の Linux 版を入れる (dotfiles.herdrApp.enable。herdrCore.enable も true のときだけ)。
#
# - package は pkgs/herdr-app (公式の Linux 版。版と sha256 は pkgs/herdr-core/releases.json の app で、Windows の herdr-app と同じ版)
# - home.packages に入れる。bin/herdr-app と、profile の share/applications/herdr-app.desktop・share/icons/hicolor/scalable/apps/herdr-app.svg
#   を desktop のアプリの一覧が拾う
# - 窓の terminal は手元の herdr-core (home/modules/herdr-core.nix) が持つ。app は PATH・~/.local/bin などから herdr-core を探す。core が
#   入らないホストでは、app が公式の install.sh を勧めて ~/.local/bin に入れようとするので、herdrCore.enable の無いホストには入れない
# - app の自己更新の取得元は、package の包みが固定した版だけのフィードにする (pkgs/herdr-app の冒頭)。版は releases.json を上げる PR で、
#   Windows と一緒に上げる
# - Windows に配っている mod (pjp-spaces など) と keys.json は、Linux には配らない (~/.config/herdr-app は app が作る既定のまま)
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.dotfiles.herdrApp;
  on = cfg.enable && config.dotfiles.herdrCore.enable;
in
{
  config = lib.mkIf on {
    assertions = [
      {
        assertion = pkgs.stdenv.hostPlatform.isLinux;
        message = "dotfiles.herdrApp.enable は Linux のホストだけ (herdr-app の公式の Linux 版を入れる。Windows は win/herdr-app/Install-HerdrApp.ps1)";
      }
    ];

    home.packages = [ (pkgs.callPackage ../../pkgs/herdr-app { }) ];
  };
}
