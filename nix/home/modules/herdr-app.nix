# herdr-app (herdr の desktop app) の Linux 版を入れる (dotfiles.herdrApp.enable。herdrCore.enable も true のときだけ)。
#
# - package は pkgs/herdr-app (公式の Linux 版。版と sha256 は pkgs/herdr-core/releases.json の app で、Windows の herdr-app と同じ版)
# - home.packages に入れる。bin/herdr-app と、profile の share/applications/herdr-app.desktop・share/icons/hicolor/scalable/apps/herdr-app.svg
#   を desktop のアプリの一覧が拾う
# - 窓の terminal は手元の herdr-core (home/modules/herdr-core.nix) が持つ。app は PATH・~/.local/bin などから herdr-core を探す。core が
#   入らないホストでは、app が公式の install.sh を勧めて ~/.local/bin に入れようとするので、herdrCore.enable の無いホストには入れない
# - app の自己更新の取得元は、package の包みが固定した版だけのフィードにする (pkgs/herdr-app の冒頭)。版は releases.json を上げる PR で、
#   Windows と一緒に上げる
# - dotfiles のキー (keys.json) と自作の mod は、ホストのファイルで明示したときだけ配る (herdrApp.mods.enable・herdrApp.hub.enable。どちらも
#   グループでは on にならない)。配るのは setup の手順 bootstrap-herdr-app (nix/scripts/bootstrap-herdr-app.sh) で、ここはその値を
#   ~/.local/state/dotfiles/herdr-app.json に置くだけ。~/.config/herdr-app は app が書くので、Nix の store のファイルにしない
#   (mod のフォルダには app が gpui-kit.d.ts・jsconfig.json を書き、keys.json と layouts/ は app も書き換える)
# - mods.enable のホストでは、GNOME のワークスペースを左右へ移るキー (org.gnome.desktop.wm.keybindings の switch-to-workspace-left・
#   -right) の Ctrl+Alt+←→ を Ctrl+Super+←→ (Windows の仮想デスクトップの Ctrl+Win+←→ と同じ手) に替える。GNOME の既定のままだと、
#   layout pjp-main の Ctrl+Alt+←→ (サイドパネルのタブを左右へ送る) を GNOME が取り、herdr-app に届かない。dconf のキーは並び全体で
#   書くので、GNOME 50.4 の既定の並びのうち Ctrl+Alt の 1 つだけを替えて書く (GNOME が後で既定の並びを変えても追わない)。GNOME 50.4 の
#   既定では Ctrl+Super+←→ はどこにも当たっていない (Super+Ctrl は 1〜9 だけ)。GNOME でないデスクトップは、この値を読まない。
#   mods.enable を外すと、home-manager の dconf が値を消して GNOME の既定に戻す
#
#   ~/.local/state/dotfiles/herdr-app.json   {"hub":<bool>,"mods":<bool>,"version":1}。herdr-app を入れるホスト (下の on) にだけ置く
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
  config = {
    assertions = [
      {
        assertion = on -> pkgs.stdenv.hostPlatform.isLinux;
        message = "dotfiles.herdrApp.enable は Linux のホストだけ (herdr-app の公式の Linux 版を入れる。Windows は win/herdr-app/Install-HerdrApp.ps1)";
      }
      {
        assertion = (cfg.mods.enable || cfg.hub.enable) -> on;
        message = ''
          dotfiles.herdrApp.mods.enable か dotfiles.herdrApp.hub.enable が true ですが、herdr-app を入れないホストです
          (dotfiles.herdrApp.enable と dotfiles.herdrCore.enable の両方が true のホストで、dotfiles のキーと mod を配ります)。
          dotfiles.herdrApp.enable = true; と dotfiles.herdrCore.enable = true; も書くか、mods.enable・hub.enable を外してください。
        '';
      }
      {
        assertion = cfg.hub.enable -> cfg.mods.enable;
        message = ''
          dotfiles.herdrApp.hub.enable が true ですが dotfiles.herdrApp.mods.enable が false です。
          ハブの layout pjp-main は、mods.enable が配る mod (pjp-sidebar-tabs・pjp-convo-tree) とキーと組で使うので、mods.enable = false; を
          外してください (書かなければ hub.enable に従って true になります)。
        '';
      }
    ];

    home.packages = lib.mkIf on [ (pkgs.callPackage ../../pkgs/herdr-app { }) ];

    # dotfiles-ref.LINT.IfChange(herdr-app-state)
    home.file.".local/state/dotfiles/herdr-app.json" = lib.mkIf on {
      text =
        builtins.toJSON {
          version = 1;
          mods = cfg.mods.enable;
          hub = cfg.hub.enable;
        }
        + "\n";
    };
    # dotfiles-ref.LINT.ThenChange(nix/scripts/bootstrap-herdr-app.sh:herdr-app-state)

    dconf.settings = lib.mkIf (on && cfg.mods.enable) {
      "org/gnome/desktop/wm/keybindings" = {
        switch-to-workspace-left = [
          "<Super>Page_Up"
          "<Super>KP_Prior"
          "<Super><Alt>Left"
          "<Control><Super>Left"
        ];
        switch-to-workspace-right = [
          "<Super>Page_Down"
          "<Super>KP_Next"
          "<Super><Alt>Right"
          "<Control><Super>Right"
        ];
      };
    };
  };
}
