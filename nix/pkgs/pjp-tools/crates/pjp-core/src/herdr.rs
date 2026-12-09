//! herdr-app (画面の app。今は Windows のハブだけ) の home と、ハブの panel (herdr-app の mod `pjp-hub-panel`) を使えるか。
//!
//! ハブの道具 (`pjp hub hello` の panel の行・`pjp hub panel open`) と、子の道具の hook (`pjp mark hook prompt|stop` が panel を
//! 開いていない会話に開かせる) が、同じ決まりで見る (pjp-hc-hub の `references/panel.md` の「いつ使うか」)。

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::{Result, paths};

/// ハブの panel の mod の名前 (herdr-app の home の `mods/<名前>/`)。
pub const PANEL_MOD: &str = "pjp-hub-panel";

/// panel のまとめを開くコマンド (hook と `pjp hub hello` が出す形。`<…>` は会話が自分の scratchpad の絶対パスに置き換える)。
pub const OPEN_COMMAND: &str =
    "pjp hub panel open --scratchpad '<この会話の scratchpad の絶対パス>'";

/// herdr-app の home: `HERDR_APP_HOME` (空でなければ) → `<XDG_CONFIG_HOME>/herdr-app` (絶対パスのときだけ) →
/// `<home>/.config/herdr-app` (herdr-app と dotfiles の `Install-HerdrApp.ps1` と同じ順)。
pub fn app_home_from(
    app_home: Option<&OsStr>,
    xdg_config_home: Option<&OsStr>,
    home: &Path,
) -> PathBuf {
    if let Some(v) = app_home.filter(|v| !v.is_empty()) {
        return PathBuf::from(v);
    }
    paths::resolve_xdg(home, xdg_config_home, ".config").join("herdr-app")
}

/// この process の env で決めた herdr-app の home ([`app_home_from`])。
pub fn app_home() -> Result<PathBuf> {
    Ok(app_home_from(
        std::env::var_os("HERDR_APP_HOME").as_deref(),
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        &paths::home_dir()?,
    ))
}

/// panel の mod の `main.js` (dotfiles の Windows の runner の手順 herdr-app-mods が配る)。
pub fn panel_mod_main(app_home: &Path) -> PathBuf {
    app_home.join("mods").join(PANEL_MOD).join("main.js")
}

/// panel を使えないわけ (使えれば None)。mod の `main.js` (herdr-app の home が分からなければそれも)・PATH の `herdr-app`・
/// PATH の `pwsh` (PowerShell 7。panel の手は PowerShell 7.3 以降で打つ形で書いてある。Windows PowerShell 5.1 は外の
/// コマンドに渡す引数の中の `"` を落とす) の順に見る。`has` は PATH にあるか (Runner の which)。
pub fn panel_blocker(app_home: Option<&Path>, has: &dyn Fn(&str) -> bool) -> Option<String> {
    let Some(home) = app_home else {
        return Some("herdr-app の home が分からない (HOME・USERPROFILE が空)".to_owned());
    };
    let main = panel_mod_main(home);
    if !main.is_file() {
        return Some(format!(
            "mod {PANEL_MOD} の無いハブ ({} が無い)",
            main.display()
        ));
    }
    if !has("herdr-app") {
        return Some("herdr-app が PATH に無い".to_owned());
    }
    if !has("pwsh") {
        return Some(
            "pwsh (PowerShell 7.3 以降) が PATH に無い (Windows PowerShell 5.1 は外のコマンドに渡す引数の \" を落とす)"
                .to_owned(),
        );
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn app_home_order() {
        let home = Path::new("/home/u");
        // その OS の絶対パス (Windows の `/cfg` はドライブが無く、絶対パスでない)
        let cfg = if cfg!(windows) { r"C:\cfg" } else { "/cfg" };
        // HERDR_APP_HOME が先
        assert_eq!(
            app_home_from(Some(OsStr::new("/x/app")), Some(OsStr::new(cfg)), home),
            PathBuf::from("/x/app")
        );
        // 空の HERDR_APP_HOME は無いとみる。XDG_CONFIG_HOME は絶対パスのときだけ
        assert_eq!(
            app_home_from(Some(OsStr::new("")), Some(OsStr::new(cfg)), home),
            PathBuf::from(cfg).join("herdr-app")
        );
        assert_eq!(
            app_home_from(None, Some(OsStr::new("rel")), home),
            home.join(".config").join("herdr-app")
        );
        assert_eq!(
            app_home_from(None, None, home),
            home.join(".config").join("herdr-app")
        );
    }

    #[test]
    fn blocker_checks_mod_then_herdr_app_then_pwsh() {
        let dir = TempDir::new("herdr-blocker");
        let home = dir.path().join("app");
        let all = |_: &str| true;
        assert!(
            panel_blocker(None, &all)
                .unwrap()
                .contains("home が分からない")
        );
        let why = panel_blocker(Some(&home), &all).unwrap();
        assert!(
            why.starts_with("mod pjp-hub-panel の無いハブ") && why.contains("main.js"),
            "{why}"
        );
        let main = panel_mod_main(&home);
        std::fs::create_dir_all(main.parent().unwrap()).unwrap();
        std::fs::write(&main, "// pjp-hub-panel\n").unwrap();
        assert_eq!(panel_blocker(Some(&home), &all), None);
        let without = |missing: &'static str| move |name: &str| name != missing;
        assert!(
            panel_blocker(Some(&home), &without("herdr-app"))
                .unwrap()
                .contains("herdr-app が PATH に無い")
        );
        assert!(
            panel_blocker(Some(&home), &without("pwsh"))
                .unwrap()
                .contains("pwsh (PowerShell 7.3 以降)")
        );
    }
}
