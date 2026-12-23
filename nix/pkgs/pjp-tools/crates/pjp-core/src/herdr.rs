//! herdr-app (画面の app。Windows と、dotfiles が mod を配った Linux のハブ) の home と、ハブの panel (herdr-app の mod `pjp-hub-panel`) を使えるか。hc
//! (herdr-core の CLI) と herdr-app の CLI の起こし方 ([`command`])。
//!
//! ハブの道具 (`pjp hub hello` の panel の行・`pjp hub panel open`) と、子の道具の hook (`pjp mark hook prompt|stop` が panel を
//! 開いていない会話に開かせる) が、同じ決まりで見る (pjp-hc-hub の `references/panel.md` の「いつ使うか」)。

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::process::Cmd;
use crate::{Result, paths};

/// hc (herdr-core の CLI) と herdr-app の CLI を起こす Cmd。今のフォルダはホーム (`HOME`・`USERPROFILE` がディレクトリのとき。
/// 無ければ道具の今のフォルダを受け継ぐ)。
///
/// hc は core が止まっていると core を自動で起こし (`hc connect` も)、core は起こした hc の今のフォルダを受け継ぐ (upstream の
/// herdr-core の Windows の `spawn_detached` は `CreateProcessW` に `lpCurrentDirectory` を渡さない。Linux の systemd の起こし方も
/// 今のフォルダを渡す)。core と、core が起こす hold・machine のつなぎはそのフォルダを握り続けるので、Windows ではそのフォルダ
/// (ハブや子の worktree) を消せなくなり、hold は core を起こし直しても残る。herdr-app の CLI も、app が動いていなければ app を
/// 起こしうる (app はつなぐときに core を起こす)。道具の今のフォルダを渡さないため、hc と herdr-app はいつもここで起こす。
///
/// 今のフォルダが変わると、`hc run`・`hc exec`・`hc file` は `--on` も `--cwd` も無いとき、その端末・コマンドをホームで起こす
/// (hc は自分の今のフォルダを既定の cwd として送る。相対の `--cwd` もそこから解く)。呼ぶ側は、フォルダに頼るなら絶対パスの
/// `--cwd` (か `git -C <絶対パス>` のような絶対パス) を渡す。
pub fn command(program: impl AsRef<OsStr>) -> Cmd {
    command_in(program, paths::home_dir().ok().as_deref())
}

/// [`command`] の今のフォルダを `home` にする形 (`home` がディレクトリでなければ付けない)。
pub fn command_in(program: impl AsRef<OsStr>, home: Option<&Path>) -> Cmd {
    let cmd = Cmd::new(program);
    match home.filter(|h| h.is_dir()) {
        Some(home) => cmd.cwd(home),
        None => cmd,
    }
}

/// ハブの panel の mod の名前 (herdr-app の home の `mods/<名前>/`)。
pub const PANEL_MOD: &str = "pjp-hub-panel";

/// panel の図の置き場所 (herdr-app の home の下のフォルダ。mod の `MEDIA`)。mod の `image()` は home の外を読めないので、panel の図は
/// ここから読む (src はここからの相対パス。`mods/` で始まれば home から)。
pub const PANEL_MEDIA: &str = "pjp-hub-panel-media";

/// [`PANEL_MEDIA`] の下の、正本を出す道具が正本の図を写すフォルダ。その下に正本ごとのフォルダを切る
/// (`push/<正本の鍵>/<中身の指紋>-<名前>.<拡張子>`)。中は道具だけが書き、写しが指さない図は道具が消す。ハブの会話が前の形で書いた図の
/// フォルダ (`<会話の名前>/`) とは分ける。
pub const PANEL_MEDIA_PUSH: &str = "push";

/// 正本 (ハブの会話が書く panel.json) の隣の、道具が herdr-app の panel の写しを書くフォルダの名前。mod のペインはこの写しを読み、
/// 消す印・段を押した印・開け閉めの覚えもこのフォルダにできる。
pub const PANEL_COPY_DIR: &str = "herdr-app";

/// 正本 `source` (`<scratchpad>/hub-panel/panel.json`) の、herdr-app の panel の写し (`<scratchpad>/hub-panel/herdr-app/panel.json`)。
/// mod は写しのフォルダを見張るので、正本と図 (`fig/`) を書いても写しのペインは読み直さず、道具が写しを書いたときだけ読み直す。
pub fn panel_copy_of(source: &Path) -> PathBuf {
    let name = source
        .file_name()
        .map_or_else(|| "panel.json".into(), std::ffi::OsStr::to_os_string);
    source
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .join(PANEL_COPY_DIR)
        .join(name)
}

/// 正本を書き換える道具 (`pjp hub panel qa`・`memo`・`push`) どうしの鍵のファイル。正本のフォルダの隣の `<フォルダの名前>.lock`
/// (フォルダの中には置かない。mod が見張る写しと、図のファイルに混ざる)。
pub fn panel_lock_file(source: &Path) -> PathBuf {
    let dir = source.parent().unwrap_or_else(|| Path::new(""));
    let name = dir
        .file_name()
        .map_or_else(|| "panel".into(), std::ffi::OsStr::to_string_lossy);
    dir.with_file_name(format!("{name}.lock"))
}

/// panel のペインが読むファイル `panel` (写し) の隣の、mod のペインが書く印のファイル (名前の `.json` を `.<kind>.json` に替えたもの。
/// `dismiss` は消す印・`steps` は段を押した印・`view` は開け閉めの覚え)。
pub fn panel_mark_file(panel: &Path, kind: &str) -> PathBuf {
    let name = panel
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = name.strip_suffix(".json").unwrap_or(&name);
    panel.with_file_name(format!("{stem}.{kind}.json"))
}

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

/// panel の mod の `main.js` (dotfiles の Windows の runner の手順 herdr-app-mods と、Linux の setup の手順 bootstrap-herdr-app が配る)。
pub fn panel_mod_main(app_home: &Path) -> PathBuf {
    app_home.join("mods").join(PANEL_MOD).join("main.js")
}

/// panel を使えないわけ (使えれば None)。mod の `main.js` (herdr-app の home が分からなければそれも)・PATH の `herdr-app`・
/// Windows (`windows`) では PATH の `pwsh` (PowerShell 7。Windows のハブは panel の手を PowerShell 7.3 以降で打つ。Windows PowerShell 5.1 は
/// 外のコマンドに渡す引数の中の `"` を落とす) の順に見る。Linux・macOS のハブは panel の手を Bash で打つので、pwsh を見ない。`has` は PATH に
/// あるか (Runner の which)、`windows` はこのマシンが Windows か (Runner の windows)。
pub fn panel_blocker(
    app_home: Option<&Path>,
    has: &dyn Fn(&str) -> bool,
    windows: bool,
) -> Option<String> {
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
    if windows && !has("pwsh") {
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

    /// hc・herdr-app の CLI はホームを今のフォルダにして起こす (自動で起きる core に、道具の今のフォルダを受け継がせない)。
    /// ホームがディレクトリでなければ (Nix の build の砂場の /homeless-shelter など) 付けない
    #[test]
    fn command_starts_in_home() {
        let dir = TempDir::new("herdr-command");
        let c = command_in("hc", Some(dir.path()));
        assert_eq!(c.program(), "hc");
        assert_eq!(c.get_cwd(), Some(dir.path()));
        assert_eq!(
            command_in("herdr-app", Some(&dir.path().join("missing"))).get_cwd(),
            None
        );
        assert_eq!(command_in("hc", None).get_cwd(), None);
        // 本物のホームで (テストを流す所のホームがディレクトリなら、それを付ける)
        let home = paths::home_dir().ok().filter(|h| h.is_dir());
        assert_eq!(command("hc").get_cwd(), home.as_deref());
    }

    #[test]
    fn copy_sits_in_its_own_folder_next_to_the_source() {
        let source = Path::new("/s/hub-panel/panel.json");
        assert_eq!(
            panel_copy_of(source),
            Path::new("/s/hub-panel")
                .join("herdr-app")
                .join("panel.json")
        );
        assert_eq!(
            panel_copy_of(Path::new("/s/x/other.json")),
            Path::new("/s/x").join("herdr-app").join("other.json")
        );
    }

    #[test]
    fn lock_sits_next_to_the_folder_of_the_source() {
        assert_eq!(
            panel_lock_file(Path::new("/s/hub-panel/panel.json")),
            Path::new("/s").join("hub-panel.lock")
        );
        assert_eq!(
            panel_lock_file(Path::new("/s/v1.2/other.json")),
            Path::new("/s").join("v1.2.lock")
        );
    }

    /// mod → herdr-app → (Windows だけ) pwsh の順に見る。Linux・macOS のハブは pwsh が無くても使える
    #[test]
    fn blocker_checks_mod_then_herdr_app_then_pwsh_on_windows() {
        let dir = TempDir::new("herdr-blocker");
        let home = dir.path().join("app");
        let all = |_: &str| true;
        for windows in [true, false] {
            assert!(
                panel_blocker(None, &all, windows)
                    .unwrap()
                    .contains("home が分からない")
            );
            let why = panel_blocker(Some(&home), &all, windows).unwrap();
            assert!(
                why.starts_with("mod pjp-hub-panel の無いハブ") && why.contains("main.js"),
                "{why}"
            );
        }
        let main = panel_mod_main(&home);
        std::fs::create_dir_all(main.parent().unwrap()).unwrap();
        std::fs::write(&main, "// pjp-hub-panel\n").unwrap();
        let without = |missing: &'static str| move |name: &str| name != missing;
        for windows in [true, false] {
            assert_eq!(panel_blocker(Some(&home), &all, windows), None);
            assert!(
                panel_blocker(Some(&home), &without("herdr-app"), windows)
                    .unwrap()
                    .contains("herdr-app が PATH に無い")
            );
        }
        assert!(
            panel_blocker(Some(&home), &without("pwsh"), true)
                .unwrap()
                .contains("pwsh (PowerShell 7.3 以降)")
        );
        assert_eq!(panel_blocker(Some(&home), &without("pwsh"), false), None);
    }
}
