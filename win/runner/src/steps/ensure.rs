//! 確かめて揃える ps1 の手順 (`SPECS` の表。order 97・98・99)。版を固定しないアプリを、入っていなければ入れる手順 (winget のアプリと 1Password CLI)・
//! 字体 (MesloLGM Nerd Font) を入れる手順と、Windows の設定を揃える手順 (Alt+Tab のタブ表示・電源・日本語の入力方式・既定の文字コード・OneDrive・プライバシー・Tailscale の
//! 無人運転のポリシー) の型。どれも Windows にしか無い手順 (WSL の setup に同じ手順は無い) で、版を固定した道具の手順 (`ps1`) と違い WSL の wrapper の分かれ道を
//! 写さず、1 つの約束で ps1 を流す:
//!
//! | `-Check` の終了コード | 意味 | apply がすること |
//! | --- | --- | --- |
//! | 0 | 揃っている | 何もしない |
//! | 3 | 入っていない | `-IfMissing` を付けて流す |
//! | 1 | 差がある | 締めの行が「→ <command> で揃える」なら引数なしで流す。「→ ※ の手順で直す」だけなら知らせる (締めの行の → の前 (揃えないわけ) を行に出し、出力の ※ の行を添える) |
//! | 2・ほか | 確かめられない | 何もしない |
//!
//! - ps1 は状態の表の見出し (`header`) を出す。1 と 3 は、見出しが無ければ確かめられなかった扱い (ps1 が動いていない)
//! - 手順ごとの引数は `params` (いつも渡す) と `host_params` (ホストの値から作る) で、-Check にも揃える流れにも渡す。値は PowerShell の
//!   一重引用符で囲む (`ps1::ps_quote`)
//! - 再起動で効くもの (ps1 が印 [`REBOOT_MARK`] の行を出したとき) は、check でも apply でも ⚠ の行を足す。`reboot` の手順 (入れた後に
//!   再起動が要るアプリ) は、apply で入れた・揃えた後にも同じ行を足す。runner は再起動しない
//! - apply で入れた・揃えた (0 で終わった) 後にも ps1 が ※ の行を出していれば (揃えられないものが残った・サインインし直すなど)、その行を添えた
//!   ⚠ (manual) の行を足す (揃えたことだけを出して、残った手を落とさない)。check・dry-run で入れる・揃えるときも、-Check が ※ の行を
//!   出していれば (揃えても残るもの: 組織の管理で決まっている値・画面でだけ切れる値など)、同じく ⚠ の行に添える (apply の後に残る手を前にも見せる)
//! - ps1 の締めの行の文言 (「→ <command> で入れる」「→ <command> で揃える」「→ ※ の手順で直す」) と見出しを変えるときは、ここも直す
//!   (試験が ps1 の字と突き合わせる)

use super::prompt_notice::{self, Ask, Decision, Prompt};
use super::ps1::{UAC_LEFT, find_powershell, powershell_command, ps_quote, run_streaming};
use super::{
    ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, WingetNeeds, changed_unless_same,
    skip_if_no_action,
};
use crate::cache::WINGET_CACHE_ENV;
use crate::context::Ctx;
use crate::host::HostValues;
use crate::process::Exit;
use crate::report::Kind;
use std::time::Duration;

/// ps1 が「再起動で効く」ときに出す行の印 (この字を含む行)
pub const REBOOT_MARK: &str = "再起動で効く";
/// 再起動で効くときに足す行
const REBOOT_TEXT: &str = "再起動で効く (Windows を再起動する。runner は再起動しない)";
/// 再起動で効くときの行に添える ※ の行 (再起動は人がする。段 3)
const REBOOT_NOTE: &str = "[段 3: 人] Windows を再起動し、サインインし直してから dotfiles apply を流し直す (揃ったかを見る)";

/// 再起動で効くときに足す ⚠ の行
fn reboot_outcome() -> Outcome {
    Outcome::new(Kind::Manual, REBOOT_TEXT).note(REBOOT_NOTE)
}

/// winget のアプリの ps1 (版を固定しないアプリを、入っていなければ入れる。win/README.md の「winget のアプリ」)
const WINGET_APP: &str = "win/winget-app/Install-WingetApp.ps1";

/// プライバシーの設定の ps1 (-Scope User と -Scope Machine の 2 つの手順で流す。win/README.md の「プライバシーの設定」)
const PRIVACY: &str = "win/privacy/Set-Privacy.ps1";

/// ホストの値から ps1 の引数 (名前, 値) を作る関数
pub type HostParams = fn(&HostValues) -> Vec<(&'static str, String)>;

/// 表の 1 行。
///
/// 新しい `EnsureSpec` を追加するときは、`impl Step for EnsureStep` の:
/// - `winget_needs()` (`WINGET_APP` 以外で winget を使うなら追加)
/// - `apply_after_steps()` (他手順が入れる・揃えるもので `-Check` の答えが変わるなら追加。その手順が変えたら確かめ直す)
/// - `apply_decision()` (`Check` で一時失敗が `Manual` に化け得る手順や `Ok` でも副作用がある手順でないか)
///
/// を確認すること (`steps::tests::ps1_and_ensure_winget_needs_match_apply_after_steps` で整合を検証する)。
#[derive(Clone, Copy, Debug)]
pub struct EnsureSpec {
    pub id: &'static str,
    pub order: u16,
    pub title: &'static str,
    pub gate: Gate,
    /// repo からの ps1 のパス (`/` 区切り)
    pub script: &'static str,
    /// ps1 にいつも渡す引数 (名前, 値)。値は一重引用符で囲んで渡す
    pub params: &'static [(&'static str, &'static str)],
    /// ホストの値から作る引数 (名前, 値)。`params` の後ろに足す
    pub host_params: Option<HostParams>,
    /// 締めの行と直し方に出す、PowerShell で手で打つ形 (`Install-WingetApp -Id voidtools.Everything`)
    pub command: &'static str,
    /// 揃える前に出す行 (後ろに「(<ps1>。<秒> 秒まで待ちます)。」を足す。1 (差がある) で揃えるときだけ。入れるだけの手順は空)
    pub sync_notice: &'static str,
    /// 出力の状態の表の見出し (どこかの行がこれを含む)
    pub header: &'static str,
    pub check_secs: u64,
    pub apply_secs: u64,
    /// 入れる・揃えるときに UAC の確認が出る (出ることがある)。先に知らせ、時間切れなら UAC の見込みを添える
    pub uac: bool,
    /// 入れた・揃えた後は再起動で効く (⚠ の行を足す)
    pub reboot: bool,
    /// 揃っているときの 1 行
    pub ok_text: &'static str,
    /// 入れる前に出す行 (後ろに「(<ps1> -IfMissing。<秒> 秒まで待ちます)。」を足す)
    pub install_notice: &'static str,
    /// 1 (差がある) の行の頭 (「固定した版と揃っていない」の代わり。「電源の設定がホストの値と違う」)。※ の手順で直すときは ps1 の締めの行の
    /// わけを使い、締めの行が無ければこれを使う
    pub drift: &'static str,
    /// 入れた・揃えた後に添える行
    pub done: &'static [&'static str],
    /// 入れられなかった・揃えられなかったときの直し方
    pub fix: &'static [&'static str],
}

/// winget のアプリの 1 行 (`Install-WingetApp.ps1` に -Id・-Name を渡す)。`$id` は手順の名前、`$gate` は道具の switch、`$name` は表に出す名前、
/// `$package` は winget の ID。UAC の確認が出るか (machine スコープのインストーラー) と、入れた後に再起動が要るかを添える。winget の source
/// (winget-pkgs) に無いアプリは `source: "msstore"` を足し、ps1 に -Source を渡す (省けば ps1 の既定の winget。手で打つ形にも -Source を添えない)
macro_rules! winget_app {
    ($id:literal, $gate:literal, $name:literal, $package:literal, $(source: $source:literal,)? uac: $uac:literal, reboot: $reboot:literal) => {
        EnsureSpec {
            id: $id,
            order: 97,
            title: concat!(
                $name,
                " を入っていなければ入れる (winget の ",
                $($source, " の ",)?
                $package,
                "。版は固定しない)"
            ),
            gate: Gate::Tool($gate),
            script: WINGET_APP,
            params: &[("Id", $package), ("Name", $name) $(, ("Source", $source))?],
            host_params: None,
            command: concat!("Install-WingetApp -Id ", $package $(, " -Source ", $source)?),
            sync_notice: "",
            header: concat!($name, " (winget の ", $package),
            check_secs: 120,
            // インストーラーを落として入れる。UAC の確認を押すまでの間も待つ
            apply_secs: 1200,
            uac: $uac,
            reboot: $reboot,
            ok_text: concat!(
                "Windows の ",
                $name,
                " は入っています (版はアプリか winget upgrade で上げる)。"
            ),
            install_notice: concat!(
                "Windows に ",
                $name,
                " (winget の ",
                $($source, " の ",)?
                $package,
                ") が入っていないので、そのときの最新版を入れます"
            ),
            drift: "揃っていない",
            done: &[concat!(
                "Windows に ",
                $name,
                " を入れました (版はアプリか winget upgrade で上げる)。"
            )],
            fix: &[concat!(
                "[段 1: コマンド] 入れるには PowerShell で Install-WingetApp -Id ",
                $package,
                $(" -Source ", $source,)?
                " を打つか、dotfiles apply --steps ",
                $id,
                " を流し直す"
            )],
        }
    };
}

/// 手順の表。並びは order と名前の順に関係しない (`steps::all` が並べる)。
pub const SPECS: &[EnsureSpec] = &[
    // winget のアプリ (道具の switch はアプリごと。windowsVsCode は all だけ既定 on (almost・minimum では off)、ほかは almost・all で既定 on・
    // minimum では off。版は固定しない)。machine スコープのインストーラー (wix・nullsoft・exe) のものは、入れるときに UAC の確認が出る。
    // user スコープ (Notion・Discord・Slack・Gemini・TreeSize Free・LINE・Visual Studio Code) は出ない
    winget_app!("everything", "windowsEverything", "Everything", "voidtools.Everything", uac: true, reboot: false),
    winget_app!("7zip", "windowsSevenZip", "7-Zip", "7zip.7zip", uac: true, reboot: false),
    winget_app!("notion-app", "windowsNotionApp", "Notion", "Notion.Notion", uac: false, reboot: false),
    winget_app!("discord", "windowsDiscord", "Discord", "Discord.Discord", uac: false, reboot: false),
    winget_app!("obs-studio", "windowsObsStudio", "OBS Studio", "OBSProject.OBSStudio", uac: true, reboot: false),
    winget_app!("slack", "windowsSlack", "Slack", "SlackTechnologies.Slack", uac: false, reboot: false),
    // Firefox (日本語版)。manifest は InstallerType が nullsoft で Scope が machine だけなので、入れるときに UAC の確認が出る。入れた後は Firefox が自分で上がる
    winget_app!("firefox", "windowsFirefox", "Firefox", "Mozilla.Firefox.ja", uac: true, reboot: false),
    // Google Drive for desktop。manifest は InstallerType が exe で Scope が machine だけ (user スコープのインストーラーは無い) なので、入れるときに
    // UAC の確認が出る。manifest の SilentWithProgress の switch (--silent --skip_launch_new --gsuite_shortcuts=false) を winget が渡すので、
    // 入れ終えても Drive は起動せず、Google ドキュメント・スプレッドシート・スライドのショートカットも置かない。入れた後は Drive が自分で上がる
    winget_app!("google-drive", "windowsGoogleDrive", "Google Drive", "Google.GoogleDrive", uac: true, reboot: false),
    // Gemini のデスクトップ版。manifest は InstallerType が nullsoft で Scope が user なので、このユーザーに入る (UAC は出ない)。入れた後は
    // Gemini が自分で上がる
    winget_app!("gemini-desktop", "windowsGeminiDesktop", "Gemini", "Google.GeminiDesktop", uac: false, reboot: false),
    // wix (machine スコープ) と MSIX があり、winget がどちらを選ぶかで UAC の確認が出るかが変わる (出ることがある、と知らせる)
    winget_app!("screentogif", "windowsScreenToGif", "ScreenToGif", "NickeManarin.ScreenToGif", uac: true, reboot: false),
    // 仮想の音声の機器 (ドライバー) を入れるので、使えるのは Windows を再起動した後
    winget_app!("voicemeeter", "windowsVoicemeeter", "Voicemeeter Banana", "VB-Audio.Voicemeeter.Banana", uac: true, reboot: true),
    // Rufus (USB にイメージを書く道具)。manifest は InstallerType が portable の exe で Scope を書かないので、このユーザーに入り (UAC は出ない。
    // 昇格した PowerShell の winget 1.30 以降は断る)、Commands の rufus を WinGet\Links に置いて PATH で引ける。1Password CLI と同じく -Command rufus を
    // 渡し、PATH で rufus が引ければ winget 以外で置いたものも入っているとみる。UAC の確認は Rufus を起こすたびに出る (Rufus が管理者を求める)。
    // winget の portable はスタートメニューのショートカットを作らないので、-Shortcut Rufus でこのユーザーのスタートメニューに Rufus.lnk を置く
    // (WinGet\Packages の rufus.exe を指す。無い・指す先が違えば -Check が 1 と「→ <command> で揃える」を出し、apply が引数なしで流して作り直す)
    EnsureSpec {
        id: "rufus",
        order: 97,
        title: "Rufus を入っていなければ入れる (winget の Rufus.Rufus。版は固定しない)",
        gate: Gate::Tool("windowsRufus"),
        script: WINGET_APP,
        params: &[
            ("Id", "Rufus.Rufus"),
            ("Name", "Rufus"),
            ("Command", "rufus"),
            ("Shortcut", "Rufus"),
        ],
        host_params: None,
        command: "Install-WingetApp -Id Rufus.Rufus -Command rufus -Shortcut Rufus",
        sync_notice: "Windows の Rufus のスタートメニューのショートカット (このユーザーの Start Menu\\Programs\\Rufus.lnk) が無いか、指す先が今の rufus.exe と違うので、作り直します",
        header: "Rufus (winget の Rufus.Rufus",
        check_secs: 120,
        apply_secs: 600,
        uac: false,
        reboot: false,
        ok_text: "Windows の Rufus は入っています (版は winget upgrade で上げる)。",
        install_notice: "Windows に Rufus (winget の Rufus.Rufus) が入っていないので、そのときの最新版を入れます",
        drift: "スタートメニューのショートカットが無いか、指す先が違う",
        done: &[
            "Windows の Rufus とスタートメニューのショートカット (Rufus) を揃えました (版は winget upgrade で上げる)。スタートメニューで「Rufus」を検索すると出る。新しく開いた端末では rufus を打っても起きる (winget が PATH に足す)。どちらも起こすたびに UAC の確認が出る",
        ],
        fix: &[
            "[段 1: コマンド] 入れるには PowerShell で Install-WingetApp -Id Rufus.Rufus -Command rufus -Shortcut Rufus を打つか、dotfiles apply --steps rufus を流し直す (昇格した PowerShell では winget が portable を入れない。普通の PowerShell で流す)",
        ],
    },
    // TreeSize Free (ディスクのどこが場所を取っているかを見る道具。有料版の JAMSoftware.TreeSize は入れない)。manifest は InstallerType が inno で、
    // 同じ exe を Scope が user (/CurrentUser) と machine (/AllUsers) の 2 つのインストーラーとして持つ。winget は既定 (設定の
    // installBehavior.preferences.scope が無いとき) で user を選ぶので、このユーザーに入る (UAC は出ない)。manifest の ElevationRequirement が
    // elevatesSelf なので winget は「管理者として実行するように要求します」と出すが、/CurrentUser の setup は管理者でない入れ方で昇格を求めない
    winget_app!("treesize", "windowsTreeSize", "TreeSize Free", "JAMSoftware.TreeSize.Free", uac: false, reboot: false),
    // LINE は winget の source (winget-pkgs) に無く、Microsoft Store の source (msstore) にだけある (XPFCC4CD725961)。ps1 に -Source msstore を
    // 渡し、list と install の --source にする (msstore の source の同意とパッケージの同意も、ps1 がいつも渡す引数で済ませる)。インストーラーは exe で、
    // x64 は requestedExecutionLevel が asInvoker の NSIS、x86 は manifest の Scope が user なので、このユーザーに入る (UAC は出ない)。入れた後は
    // LINE が自分で上がる
    winget_app!("line", "windowsLine", "LINE", "XPFCC4CD725961", source: "msstore", uac: false, reboot: false),
    // Visual Studio Code。manifest は InstallerType が inno で、Scope が user (VSCodeUserSetup-x64-*.exe) と machine
    // (VSCodeSetup-x64-*.exe) の 2 つのインストーラーを持つ。winget は既定で user を選ぶので、このユーザーに入り UAC は出ない。
    // 入れた後は VS Code 自身が自動更新するため版は固定しない (設定ファイルや拡張機能の同期は行わず、インストールのみ)
    winget_app!("vscode", "windowsVsCode", "Visual Studio Code", "Microsoft.VisualStudioCode", uac: false, reboot: false),
    // MesloLGM Nerd Font (Nerd Fonts の Release の Meslo.zip の 4 つ)。starship のプロンプトの記号に要り、starship はいつも入るので、どのホストでも
    // (minimum でも) このユーザーに入れる (UAC は出ない)。Windows Terminal の字体にするのは手順 terminal (win/windows-terminal/managed.json の
    // profiles.defaults.font.face。order 99 で、この手順の後)。版と SHA-256 (zip と中の 4 つ) は ps1 の表に固定する
    EnsureSpec {
        id: "nerd-font",
        order: 97,
        title: "MesloLGM Nerd Font を入っていなければこのユーザーに入れる (Nerd Fonts の Release の Meslo.zip。SHA-256 を固定)",
        gate: Gate::Always,
        script: "win/nerd-font/Install-NerdFont.ps1",
        params: &[],
        host_params: None,
        command: "Install-NerdFont",
        sync_notice: "",
        header: "MesloLGM Nerd Font (Nerd Fonts の Meslo.zip",
        check_secs: 60,
        // zip は約 116 MB
        apply_secs: 900,
        uac: false,
        reboot: false,
        ok_text: "MesloLGM Nerd Font は入っています。",
        install_notice: "このユーザーに MesloLGM Nerd Font が入っていないので、固定した版の Nerd Fonts の Meslo.zip (約 116 MB) を落として入れます",
        drift: "揃っていない",
        done: &[
            "MesloLGM Nerd Font をこのユーザーに入れました。Windows Terminal を開き直すと使える (字体の設定は手順 terminal が書く)。",
        ],
        fix: &[
            "[段 1: コマンド] 入れるには PowerShell で Install-NerdFont を打つか、dotfiles apply --steps nerd-font を流し直す",
        ],
    },
    // 1Password CLI (op)。WSL の op の wrapper (op-reason) が Windows の op.exe を起こすので、1Password を使う設定の switch (onePassword) で
    // on/off する (op-reason の手順と同じ)。zip の portable で、このユーザーに入る (UAC は出ない。昇格した PowerShell の winget 1.30 以降は
    // 断る)。PATH で op が引ければ、winget 以外で入れたものも入っているとみる
    EnsureSpec {
        id: "op-cli",
        order: 97,
        title: "1Password CLI (op) を入っていなければ入れる (winget の AgileBits.1Password.CLI。版は固定しない)",
        gate: Gate::Tool("onePassword"),
        script: WINGET_APP,
        params: &[
            ("Id", "AgileBits.1Password.CLI"),
            ("Name", "1Password CLI"),
            ("Command", "op"),
        ],
        host_params: None,
        command: "Install-WingetApp -Id AgileBits.1Password.CLI -Command op",
        sync_notice: "",
        header: "1Password CLI (winget の AgileBits.1Password.CLI",
        check_secs: 120,
        apply_secs: 600,
        uac: false,
        reboot: false,
        ok_text: "Windows の 1Password CLI (op) は入っています (版は winget upgrade で上げる)。",
        install_notice: "Windows に 1Password CLI (winget の AgileBits.1Password.CLI) が入っていないので、そのときの最新版を入れます",
        drift: "揃っていない",
        done: &[
            "Windows に 1Password CLI (op) を入れました。op は新しく開いた端末から引ける (winget が PATH に足す)。1Password のアプリの「開発者」の設定で「1Password CLI と連携」を on にする",
        ],
        fix: &[
            "[段 1: コマンド] 入れるには PowerShell で Install-WingetApp -Id AgileBits.1Password.CLI -Command op を打つか、dotfiles apply --steps op-cli を流し直す (昇格した PowerShell では winget が portable を入れない。普通の PowerShell で流す)",
        ],
    },
    // Windows の設定 (新しい PC の手順の手作業を移したもの。alt-tab はどのホストでも (Gate::Always)、windowsOneDriveRemoval は all だけ既定 on (almost・minimum では off)、ほかは almost・all で既定 on・minimum では off)。
    // 差があれば 1 を返し、締めの行が「→ <command> で揃える」なら apply が引数なし (と手順ごとの引数) で揃える
    //
    // Alt+Tab に Microsoft Edge のタブを表示しない設定 (HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced の
    // MultiTaskingAltTabFilter = 3)。どのホストでも (minimum でも) 揃える (管理者の権限は要らない)。組織の管理 (グループ ポリシー
    // BrowserAltTabBlowout / MDM) が別の値に決めているときは書かずに ※ で知らせる。書く前の値は ps1 が
    // %LOCALAPPDATA%\dotfiles\state\alt-tab.previous.json に残す
    EnsureSpec {
        id: "alt-tab",
        order: 99,
        title: "Alt+Tab に Microsoft Edge のタブを表示しない設定 (MultiTaskingAltTabFilter = 3) に揃える",
        gate: Gate::Always,
        script: "win/alt-tab/Set-AltTab.ps1",
        params: &[],
        host_params: None,
        command: "Set-AltTab",
        sync_notice: "Alt+Tab に Microsoft Edge のタブが表示される設定になっているので、表示しない設定 (MultiTaskingAltTabFilter = 3) に揃えます",
        header: "Alt+Tab の設定 (Edge のタブを表示しない)",
        check_secs: 60,
        apply_secs: 120,
        uac: false,
        reboot: false,
        ok_text: "Alt+Tab の設定はタブを表示しない (MultiTaskingAltTabFilter = 3) に揃っています。",
        install_notice: "",
        drift: "Edge のタブが表示される設定になっている",
        done: &[
            "Alt+Tab の設定をタブを表示しない (MultiTaskingAltTabFilter = 3) に揃えました。書く前の値は %LOCALAPPDATA%\\dotfiles\\state\\alt-tab.previous.json にある (戻し方は win/README.md の「Alt+Tab のタブ表示」)。",
        ],
        fix: &[
            "[段 1: コマンド] 揃えるには PowerShell で Set-AltTab を打つか、dotfiles apply --steps alt-tab を流し直す",
        ],
    },
    //
    // 電源とスクリーンセーバー。値はホストの値の [power] (書かなければ画面を消すまで 120 分・スリープ 300 分・休止状態にしない・スクリーンセーバーなし)。今の電源プランの AC の値を powercfg /change で、
    // スクリーンセーバーを HKCU で書く (管理者の権限は要らない)
    EnsureSpec {
        id: "power",
        order: 99,
        title: "電源 (電源につないだときの画面を消す・スリープ・休止状態) とスクリーンセーバーを、ホストの値の [power] に揃える",
        gate: Gate::Tool("windowsPower"),
        script: "win/power/Set-Power.ps1",
        params: &[],
        host_params: Some(power_params),
        command: "Set-Power",
        sync_notice: "Windows の電源とスクリーンセーバーがホストの値の [power] と違うので、揃えます",
        header: "電源とスクリーンセーバー (電源につないだとき",
        check_secs: 60,
        apply_secs: 120,
        uac: false,
        reboot: false,
        ok_text: "Windows の電源とスクリーンセーバーは、ホストの値の [power] と揃っています。",
        install_notice: "",
        drift: "ホストの値の [power] と違う",
        done: &["Windows の電源とスクリーンセーバーを、ホストの値の [power] に揃えました。"],
        fix: &[
            "[段 1: コマンド] 揃えるには dotfiles apply --steps power を流し直す (PowerShell の Set-Power には、ホストの値と同じ値を -MonitorOffMinutes・-SleepMinutes・-HibernateMinutes・-ScreenSaver で渡す)。組織の管理 (グループ ポリシー・MDM) で決まっている値は揃わない",
        ],
    },
    // 日本語の入力方式を Google 日本語入力だけにする (Microsoft IME を外す)。Google 日本語入力を入れる google-ime-install (95)・設定を置く
    // google-ime (98) の後。Google 日本語入力が入っていなければ外さない (ps1 が ※ の手順で直すと出す)
    EnsureSpec {
        id: "google-ime-only",
        order: 99,
        title: "日本語の入力方式を Google 日本語入力だけにする (Microsoft IME を外す。Google 日本語入力が入っていなければ外さない)",
        gate: Gate::Tool("windowsGoogleImeOnly"),
        script: "win/google-japanese-input/Set-GoogleImeOnly.ps1",
        params: &[],
        host_params: None,
        command: "Set-GoogleImeOnly",
        sync_notice: "日本語の入力方式に Google 日本語入力でないものがあるので、Google 日本語入力だけにします",
        header: "日本語の入力方式 (Google 日本語入力だけにする)",
        check_secs: 60,
        apply_secs: 120,
        uac: false,
        reboot: false,
        ok_text: "日本語の入力方式は Google 日本語入力だけです。",
        install_notice: "",
        drift: "Google 日本語入力でない入力方式がある",
        done: &[
            "日本語の入力方式を Google 日本語入力だけにしました (開いているアプリには、開き直すまで前の入力方式が残ることがある)。",
        ],
        fix: &[
            "[段 1: コマンド] 揃えるには PowerShell で Set-GoogleImeOnly を打つか、dotfiles apply --steps google-ime-only を流し直す",
        ],
    },
    // 既定の文字コード (システム ロケールの ACP・OEMCP・MACCP) を UTF-8 にする。HKLM を書くので、ps1 が System32 の Windows PowerShell を UAC で
    // 昇格させる (確認が 1 回出る)。効くのは再起動の後で、ps1 が「再起動で効く」と出す (runner は再起動しない)。書く前の値は ps1 が
    // %LOCALAPPDATA%\dotfiles\state\utf8-locale.previous.json に残す
    EnsureSpec {
        id: "utf8-locale",
        order: 99,
        title: "既定の文字コード (システム ロケールの ACP・OEMCP・MACCP) を UTF-8 にする (UAC の確認が出る。効くのは再起動の後)",
        gate: Gate::Tool("windowsUtf8Locale"),
        script: "win/utf8-locale/Set-Utf8Locale.ps1",
        params: &[],
        host_params: None,
        command: "Set-Utf8Locale",
        sync_notice: "既定の文字コードが UTF-8 でないので、UTF-8 (65001) にします",
        header: "既定の文字コード (システム ロケール",
        check_secs: 60,
        // UAC の確認を押すまでの間も待つ
        apply_secs: 600,
        uac: true,
        reboot: false,
        ok_text: "既定の文字コードは UTF-8 (65001) です。",
        install_notice: "",
        drift: "UTF-8 でない",
        done: &[
            "既定の文字コードを UTF-8 (65001) にしました。書く前の値は %LOCALAPPDATA%\\dotfiles\\state\\utf8-locale.previous.json にある (戻し方は win/README.md の「UTF-8 の既定の文字コード」)。",
            "再起動の後は、Windows PowerShell 5.1 のメッセージと UI カルチャが英語になる (コンソールの文字コードが 65001 になるため。画面と PowerShell 7 は日本語のまま)。",
        ],
        fix: &[
            "[段 1: コマンド] 揃えるには PowerShell で Set-Utf8Locale を打つか、dotfiles apply --steps utf8-locale を流し直す (UAC の確認で「はい」を押す。SSH の会話では出せないので、デスクトップの端末で流す)",
        ],
    },
    // OneDrive を外す。アカウントをリンクしている・フォルダーのバックアップを使っているときは、ファイルを失わないよう外さない (ps1 が ※ の
    // 手順で直すと出す。リンクの解除は OneDrive の画面の手作業)。外すのはこのユーザーに入ったものだけ (UAC は出ない)。PC 全体に入って
    // いれば、外すとほかのユーザーにも効くので外さず、※ の手順で知らせる
    EnsureSpec {
        id: "onedrive-removal",
        order: 99,
        title: "OneDrive を外す (このユーザーに入ったものだけ。アカウントをリンクしている・フォルダーをバックアップしているときは外さずに知らせる)",
        gate: Gate::Tool("windowsOneDriveRemoval"),
        script: "win/onedrive/Remove-OneDrive.ps1",
        params: &[],
        host_params: None,
        command: "Remove-OneDrive",
        sync_notice: "OneDrive が入っていて、リンクしていないので、外します",
        header: "OneDrive (外す。リンクしていれば外さない)",
        check_secs: 60,
        apply_secs: 600,
        uac: false,
        reboot: false,
        ok_text: "Windows の OneDrive は入っていません。",
        install_notice: "",
        drift: "OneDrive が入っている",
        done: &[
            "Windows の OneDrive を外しました (%USERPROFILE%\\OneDrive の中のファイルは消していない)。",
        ],
        fix: &[
            "[段 1: コマンド] 外すには PowerShell で Remove-OneDrive を打つか、dotfiles apply --steps onedrive-removal を流し直す (Windows の「設定」→「アプリ」から外してもよい)",
        ],
    },
    // プライバシーの設定 (新しい PC のセットアップ (OOBE) の「デバイスのプライバシー設定の選択」で選ぶもの) を、共有しない側に揃える。1 つの ps1 を、
    // このユーザーの値 (HKCU。UAC は出ない) と PC 全体の値 (HKLM。ps1 が System32 の Windows PowerShell を UAC で昇格させる) の 2 つの手順に分けて
    // 流す (SSH の会話でも、このユーザーの値は揃う)。組織の管理 (グループ ポリシー・MDM) が共有する側に決めた値は書かずに、ps1 が ※ の手順で直すと
    // 出す。書く前の値は ps1 が %LOCALAPPDATA%\dotfiles\state\privacy.previous.json に残す
    EnsureSpec {
        id: "privacy-user",
        order: 99,
        title: "このユーザーのプライバシーの設定 (手書き入力とタイピングの改善・エクスペリエンスのカスタマイズ・広告 ID・オンライン音声認識) を共有しない側に揃える",
        gate: Gate::Tool("windowsPrivacy"),
        script: PRIVACY,
        params: &[("Scope", "User")],
        host_params: None,
        command: "Set-Privacy -Scope User",
        sync_notice: "このユーザーのプライバシーの設定に共有する側のものがあるので、共有しない側に揃えます",
        header: "プライバシーの設定 (このユーザー",
        check_secs: 60,
        apply_secs: 120,
        uac: false,
        reboot: false,
        ok_text: "このユーザーのプライバシーの設定は、共有しない側に揃っています。",
        install_notice: "",
        drift: "共有する側の設定がある",
        done: &[
            "このユーザーのプライバシーの設定を共有しない側に揃えました (「設定」を開いていれば、開き直すと新しい値が出る)。書く前の値は %LOCALAPPDATA%\\dotfiles\\state\\privacy.previous.json にある (戻し方は win/README.md の「プライバシーの設定」)。",
        ],
        fix: &[
            "[段 1: コマンド] 揃えるには PowerShell で Set-Privacy -Scope User を打つか、dotfiles apply --steps privacy-user を流し直す",
        ],
    },
    EnsureSpec {
        id: "privacy-machine",
        order: 99,
        title: "PC 全体のプライバシーの設定 (位置情報・デバイスの検索・診断データ) を共有しない側に揃える (UAC の確認が出る)",
        gate: Gate::Tool("windowsPrivacy"),
        script: PRIVACY,
        params: &[("Scope", "Machine")],
        host_params: None,
        command: "Set-Privacy -Scope Machine",
        sync_notice: "PC 全体のプライバシーの設定に共有する側のものがあるので、共有しない側に揃えます",
        header: "プライバシーの設定 (PC 全体",
        check_secs: 60,
        // UAC の確認を押すまでの間も待つ
        apply_secs: 600,
        uac: true,
        reboot: false,
        ok_text: "PC 全体のプライバシーの設定は、共有しない側に揃っています。",
        install_notice: "",
        drift: "共有する側の設定がある",
        done: &[
            "PC 全体のプライバシーの設定を共有しない側に揃えました。書く前の値は %LOCALAPPDATA%\\dotfiles\\state\\privacy.previous.json にある (戻し方は win/README.md の「プライバシーの設定」)。",
        ],
        fix: &[
            "[段 1: コマンド] 揃えるには PowerShell で Set-Privacy -Scope Machine を打つか、dotfiles apply --steps privacy-machine を流し直す (UAC の確認で「はい」を押す。管理者でない SSH の会話では出せないので、デスクトップの端末で流す)。組織の管理 (グループ ポリシー・MDM) で決まっている値は揃わない",
        ],
    },
    // WSL と distro (ホストの値の [wsl]。書かなければ Ubuntu-24.04 を u24 の名前で)。WSL の機能が無ければ (%ProgramFiles%\WSL に無い) ps1 が
    // System32 の wsl.exe を UAC で昇格させて wsl --install --no-distribution を流し (確認が 1 回出る)、効くのは再起動の後 (ps1 が入れた印を置き、
    // 「再起動で効く」と出す。runner は再起動しない。再起動の後の apply で distro を入れる)。WSL が無いのに、ほかのわけで再起動を待っていれば
    // 入れずに ※ の手順で知らせる。distro は昇格せずに --no-launch で入れ、初めてのユーザーを作る対話は手作業 (ps1 が次にすることを出す)
    EnsureSpec {
        id: "wsl",
        order: 99,
        title: "WSL と distro (ホストの値の [wsl]) を入っていなければ入れる (WSL の機能は UAC の確認が出て、効くのは再起動の後)",
        gate: Gate::Tool("windowsWsl"),
        script: "win/wsl/Install-Wsl.ps1",
        params: &[],
        host_params: Some(wsl_params),
        command: "Install-Wsl",
        sync_notice: "",
        header: "WSL (distro ",
        check_secs: 60,
        // distro を落として登録する (数百 MB)。UAC の確認を押すまでの間も待つ
        apply_secs: 1800,
        uac: true,
        reboot: false,
        ok_text: "WSL と distro (ホストの値の [wsl]) は入っています。",
        install_notice: "WSL か distro (ホストの値の [wsl]) が入っていないので、入れます",
        drift: "揃っていない",
        done: &[
            "上の出力のとおり入れました (再起動を待っていれば、再起動の後にもう一度流すと distro を入れる。distro の初めてのユーザーは「次にすること」のとおり手で作る)。",
        ],
        fix: &[
            "[段 1: コマンド] 入れるには dotfiles apply --steps wsl を流し直す (PowerShell の Install-Wsl には、ホストの値と同じ -Distribution・-Name を渡す。WSL の機能は UAC の確認で「はい」を押す。SSH の会話では出せないので、デスクトップの端末で流す)",
        ],
    },
    // Tailscale の無人運転 (Run unattended) のシステムポリシー。ホストの値の [tailscale] unattended が true (書かなければ true) なら
    // HKLM\SOFTWARE\Policies\Tailscale の UnattendedMode を always にし (値が無いときだけ書く。ps1 が System32 の Windows PowerShell を UAC で
    // 昇格させる)、false なら dotfiles が書いた always だけを外す (書いた記録は ps1 が
    // %LOCALAPPDATA%\dotfiles\state\tailscale-unattended.previous.json に置く)。書いた・外した後は ps1 が tailscale syspolicy reload で
    // Tailscale に読み直させる (サービスは再起動しないので、Tailscale 越しの接続は切れない)。Tailscale を入れる手順 tailscale (96) の後に流す
    EnsureSpec {
        id: "tailscale-unattended",
        order: 98,
        title: "Tailscale の無人運転 (Run unattended) のポリシーを、ホストの値の [tailscale] unattended に揃える (HKLM に書くので UAC の確認が出る)",
        gate: Gate::Tool("windowsTailscale"),
        script: "win/tailscale/Set-TailscaleUnattended.ps1",
        params: &[],
        host_params: Some(tailscale_unattended_params),
        command: "Set-TailscaleUnattended",
        sync_notice: "Tailscale の無人運転のポリシーがホストの値の [tailscale] unattended と違うので、揃えます",
        header: "Tailscale の無人運転のポリシー (HKLM",
        check_secs: 60,
        // UAC の確認を押すまでの間と、書いた後に Tailscale が無人運転に切り替わるのを ps1 が待つ間 (10 秒まで)
        apply_secs: 600,
        uac: true,
        reboot: false,
        ok_text: "Tailscale の無人運転のポリシーは、ホストの値の [tailscale] unattended と揃っています。",
        install_notice: "",
        drift: "ホストの値の [tailscale] unattended と違う",
        done: &[
            "Tailscale の無人運転のポリシーを、ホストの値の [tailscale] unattended に揃えました (Tailscale のサービスは再起動していない。今の無人運転は上の表の「今の無人運転」)。",
        ],
        fix: &[
            "[段 1: コマンド] 揃えるには dotfiles apply --steps tailscale-unattended を流し直す (UAC の確認で「はい」を押す。管理者でない SSH の会話では出せないので、デスクトップの端末で流す。PowerShell の Set-TailscaleUnattended には、ホストの値と同じ -Unattended always か unset を渡す)",
        ],
    },
];

/// 手順 tailscale-unattended に渡す、ホストの値の [tailscale] unattended (書かなければ・true なら always、false なら unset。unset は dotfiles が
/// 書いた always だけを外す)
fn tailscale_unattended_params(h: &HostValues) -> Vec<(&'static str, String)> {
    let value = if h.tailscale_unattended {
        "always"
    } else {
        "unset"
    };
    vec![("Unattended", value.to_string())]
}

/// 手順 wsl に渡す、ホストの値の [wsl] の値 (どちらも英数字と . _ - だけ。host.rs が確かめる)
fn wsl_params(h: &HostValues) -> Vec<(&'static str, String)> {
    vec![
        ("Distribution", h.wsl.distribution.clone()),
        ("Name", h.wsl.name.clone()),
    ]
}

/// 手順 power に渡す、ホストの値の [power] の値
fn power_params(h: &HostValues) -> Vec<(&'static str, String)> {
    let p = h.power;
    vec![
        ("MonitorOffMinutes", p.monitor_off_minutes.to_string()),
        ("SleepMinutes", p.sleep_minutes.to_string()),
        ("HibernateMinutes", p.hibernate_minutes.to_string()),
        (
            "ScreenSaver",
            if p.screen_saver { "keep" } else { "off" }.to_string(),
        ),
    ]
}

pub struct EnsureStep(pub &'static EnsureSpec);

/// `-Check` の後に apply がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    Ok,
    /// 入れる (`-IfMissing`)
    Install,
    /// 引数なしで揃える
    Sync,
    /// runner では揃えない (※ の手順)
    Manual,
    /// 確かめられなかった
    CheckFailed,
}

impl Step for EnsureStep {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: self.0.id,
            order: self.0.order,
            title: self.0.title,
            gate: self.0.gate,
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        let s = self.0;
        let script = ctx.repo_path(s.script);
        if !script.is_file() {
            ctx.say(format!("!! {} がありません", script.display()));
            return vec![Outcome::new(
                Kind::Failed,
                format!("{} が clone に無い", s.script),
            )];
        }
        let Some(shell) = find_powershell(ctx) else {
            ctx.say("!! pwsh も powershell も PATH に見つかりません");
            return vec![
                Outcome::new(Kind::Failed, "PowerShell が見つからない (pwsh・powershell)")
                    .note(self.manual_command()),
            ];
        };
        let script_str = script.to_string_lossy().into_owned();
        let mut check = powershell_command(
            shell.clone(),
            &script_str,
            &self.args(&ctx.host, " -Check"),
            Duration::from_secs(s.check_secs),
        );
        if !mode.writes()
            && self.winget_needs().any_cache()
            && let Some(path) = ctx.sys.cache().and_then(|c| c.winget_cache_path(ctx.sys))
        {
            check = check.env(WINGET_CACHE_ENV, path.as_os_str());
        }
        let r = run_streaming(ctx, &check);
        if r.exit == Exit::TimedOut {
            return vec![
                Outcome::new(
                    Kind::Failed,
                    format!(
                        "{} -Check が {} 秒たっても終わらなかった (時間切れ。winget の応答が止まっているかもしれない)",
                        self.script_name(),
                        s.check_secs
                    ),
                )
                .note(self.manual_command()),
            ];
        }
        let header = r.output.iter().any(|l| l.contains(s.header));
        let plan = self.plan(r.code(), header, &r.output);
        let name = self.script_name();
        let mut out = match plan {
            Plan::Ok => {
                ctx.say(s.ok_text);
                vec![Outcome::new(Kind::Ok, "揃っている")]
            }
            Plan::CheckFailed => {
                let why = match &r.exit {
                    Exit::SpawnFailed(e) => format!("起こせなかった: {e}"),
                    Exit::Code(c) if !header => format!("終了コード {c}。状態の表が出ていない"),
                    Exit::Code(c) => format!("終了コード {c}"),
                    _ => "終了コードが無い".to_string(),
                };
                let mut o = Outcome::new(
                    Kind::Failed,
                    format!("{name} -Check で確かめられなかった ({why})"),
                );
                for n in manual_notes(&r.output) {
                    o = o.note(n);
                }
                vec![o.note(self.manual_command())]
            }
            Plan::Manual => {
                // ps1 の締めの行の → の前 (揃えないわけ。「OneDrive にリンクしているので外さない」) を出す。無ければ drift
                let reason = manual_reason(&r.output).unwrap_or_else(|| s.drift.to_string());
                let mut o = Outcome::new(
                    Kind::Manual,
                    format!("{reason} → ※ の手順で直す (runner は揃えない)"),
                );
                let notes = manual_notes(&r.output);
                if notes.is_empty() {
                    o = o.note(self.manual_command());
                }
                for n in notes {
                    o = o.note(n);
                }
                vec![o]
            }
            Plan::Install | Plan::Sync => {
                let (args, label) = if plan == Plan::Install {
                    (" -IfMissing", "入れる")
                } else {
                    ("", "揃える")
                };
                let shown = format!("{name}{args}");
                let mut rows = match mode {
                    Mode::Check => vec![self.pending(plan, &shown)],
                    Mode::DryRun { .. } => {
                        ctx.say(format!("[dry-run] {shown} を流す ({label})"));
                        vec![self.pending(plan, &shown)]
                    }
                    Mode::Apply { .. } => {
                        return self.act(ctx, shell, &script_str, plan, args);
                    }
                };
                // -Check が ※ の行も出していれば (揃えても残るもの)、apply の後と同じく ※ の行を添えた ⚠ の行を足す
                let notes = manual_notes(&r.output);
                if !notes.is_empty() {
                    let even = if plan == Plan::Install {
                        "入れても"
                    } else {
                        "揃えても"
                    };
                    let mut o =
                        Outcome::new(Kind::Manual, format!("{even}、※ の手順ですることが残る"));
                    for n in notes {
                        o = o.note(n);
                    }
                    rows.push(o);
                }
                rows
            }
        };
        if plan != Plan::CheckFailed && has_reboot_mark(&r.output) {
            out.push(reboot_outcome());
        }
        out
    }

    fn winget_needs(&self) -> WingetNeeds {
        if self.0.script != WINGET_APP {
            return WingetNeeds::default();
        }
        let msstore = self
            .0
            .params
            .iter()
            .any(|(k, v)| *k == "Source" && *v == "msstore");
        if msstore {
            WingetNeeds {
                list_msstore: true,
                ..WingetNeeds::default()
            }
        } else {
            WingetNeeds {
                list_winget: true,
                ..WingetNeeds::default()
            }
        }
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        // Set-Power.ps1 は一部の電源値が powercfg で一時的に読めないとき Kind::Manual になるため、power は全行 Ok のみ Skip とし
        // Manual 時は Phase 2 で再確認する
        if self.0.id == "power" {
            super::skip_if_all_ok(check_outcomes)
        } else {
            skip_if_no_action(check_outcomes)
        }
    }

    /// 書くのは -Check が入れる・揃えると出したとき (`act`) だけで、そのときの行は -Check と変わる。行が同じなら何も書いていない
    fn apply_changed(&self, checked: &[Outcome], applied: &[Outcome]) -> bool {
        changed_unless_same(checked, applied)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        if self.0.script == WINGET_APP {
            return &["winget"];
        }
        match self.0.id {
            "google-ime-only" => &["google-ime-install"],
            "tailscale-unattended" => &["tailscale"],
            _ => &[],
        }
    }
}

/// 出力のうち、ps1 が出した ※ の行 (人がする直し方)。頭の「※ 」は落とす
fn manual_notes(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|l| l.trim_start().strip_prefix("※ "))
        .map(|n| n.trim_end().to_string())
        .collect()
}

/// ※ の手順で直すときの締めの行 (「⚠️ <わけ> → ※ の手順で直す ⚠️」) のわけ。いちばん後ろの締めの行を見る。無ければ None
fn manual_reason(lines: &[String]) -> Option<String> {
    lines.iter().rev().find_map(|l| {
        let (head, _) = l.split_once("→ ※ の手順で直す")?;
        let reason = head
            .trim_start_matches(|c: char| c == '⚠' || c == '\u{fe0f}' || c.is_whitespace())
            .trim_end();
        (!reason.is_empty()).then(|| reason.to_string())
    })
}

/// 出力に「再起動で効く」の印の行があるか
fn has_reboot_mark(lines: &[String]) -> bool {
    lines.iter().any(|l| l.contains(REBOOT_MARK))
}

impl EnsureStep {
    fn script_name(&self) -> &'static str {
        self.0.script.rsplit('/').next().unwrap_or(self.0.script)
    }

    /// ps1 に渡す引数 (`params` と `host_params` を一重引用符で囲んで並べ、`base` (" -Check" など) を足す)
    fn args(&self, host: &HostValues, base: &str) -> String {
        let mut a = String::new();
        let host_params = self.0.host_params.map(|f| f(host)).unwrap_or_default();
        let fixed = self.0.params.iter().map(|(k, v)| (*k, v.to_string()));
        for (k, v) in fixed.chain(host_params) {
            a.push_str(&format!(" -{k} '{}'", ps_quote(&v)));
        }
        a.push_str(base);
        a
    }

    /// 手で打つ -Check
    fn manual_command(&self) -> String {
        format!(
            "[段 1: コマンド] PowerShell で {} -Check を打つと、同じことを確かめられる",
            self.0.command
        )
    }

    /// `-Check` が見せた状態から、apply がすること
    fn plan(&self, code: Option<i32>, header: bool, lines: &[String]) -> Plan {
        match (code, header) {
            (Some(0), _) => Plan::Ok,
            (Some(3), true) => Plan::Install,
            (Some(1), true) => {
                let sync = format!("→ {} で揃える", self.0.command);
                if lines.iter().any(|l| l.contains(&sync)) {
                    Plan::Sync
                } else {
                    Plan::Manual
                }
            }
            _ => Plan::CheckFailed,
        }
    }

    /// apply の前の行 (check・dry-run)
    fn pending(&self, plan: Plan, shown: &str) -> Outcome {
        if plan == Plan::Install {
            Outcome::new(
                Kind::Missing,
                format!("入っていない → apply で入れる ({shown})"),
            )
        } else {
            Outcome::new(
                Kind::Fix,
                format!("{} → apply で揃える ({shown})", self.0.drift),
            )
        }
    }

    /// apply で入れる・揃える。打った後の終了コードで行を決める
    fn act(
        &self,
        ctx: &mut Ctx,
        shell: std::path::PathBuf,
        script: &str,
        plan: Plan,
        args: &str,
    ) -> Vec<Outcome> {
        let s = self.0;
        let name = self.script_name();
        let installing = plan == Plan::Install;
        let wait = format!("{name}{args}。{} 秒まで待ちます", s.apply_secs);
        if installing {
            ctx.say(format!("{} ({wait})。", s.install_notice));
        } else {
            ctx.say(format!("{} ({wait})。", s.sync_notice));
        }
        let full_args = self.args(&ctx.host, args);
        let did = if installing { "入れ" } else { "揃え" };
        let shown = if s.uac {
            ctx.say(
                "Windows のデスクトップに UAC の確認が出ることがあります。出たら「はい」を押してください。",
            );
            // UAC の前に理由の窓を出し、「続ける」を待つ (prompt_notice)
            let ask = Ask {
                step: s.id,
                what: format!("{} ({}る)", s.title, did),
                command: format!("& '{script}'{full_args}"),
                prompt: Prompt::Uac,
            };
            match prompt_notice::before(ctx, &ask) {
                Decision::Go(shown) => Some(shown),
                Decision::Stop(why) => {
                    let kind = if installing { Kind::Missing } else { Kind::Fix };
                    return vec![prompt_notice::refused(kind, s.id, did, &why)];
                }
            }
        } else {
            None
        };
        let spec = powershell_command(shell, script, &full_args, Duration::from_secs(s.apply_secs));
        let r = run_streaming(ctx, &spec);
        if let Some(shown) = shown {
            shown.close(ctx);
        }
        if r.exit == Exit::TimedOut {
            let mut o = Outcome::new(
                Kind::Failed,
                format!("{did}られなかった ({} 秒待っても終わらない)", s.apply_secs),
            );
            if s.uac {
                o = o.note(UAC_LEFT);
            }
            for n in s.fix {
                o = o.note(*n);
            }
            return vec![o];
        }
        if r.code() == Some(0) {
            for l in s.done {
                ctx.say(*l);
            }
            let mut out = vec![Outcome::new(Kind::Ok, format!("{did}た"))];
            if s.reboot || has_reboot_mark(&r.output) {
                out.push(reboot_outcome());
            }
            let notes = manual_notes(&r.output);
            if !notes.is_empty() {
                let mut o = Outcome::new(
                    Kind::Manual,
                    format!("{did}たが、※ の手順ですることが残っている"),
                );
                for n in notes {
                    o = o.note(n);
                }
                out.push(o);
            }
            return out;
        }
        let why = match &r.exit {
            Exit::Code(c) => format!("終了コード {c}"),
            Exit::SpawnFailed(e) => format!("起こせなかった: {e}"),
            _ => "終了コードが無い".to_string(),
        };
        let mut o = Outcome::new(
            Kind::Failed,
            format!("{did}られなかった ({why}。上の出力を見る)"),
        );
        for n in manual_notes(&r.output) {
            o = o.note(n);
        }
        for n in s.fix {
            o = o.note(*n);
        }
        vec![o]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 0 は揃っている。check・dry-run・apply のどれも -Check だけを打つ
    //! - 3 は check で「入っていない → apply で入れる」、dry-run で打つはずのものを出し、apply で -IfMissing を打つ (UAC の手順は先に知らせる)。
    //!   入れた後が 0 なら「入れた」と添える行、ほかは落ちた行と直し方
    //! - 1 は、締めの行が「→ <command> で揃える」なら apply で引数なしで揃え、「→ ※ の手順で直す」だけなら ※ の行を添えて知らせるだけ
    //! - 見出しが無い・2・時間切れ・PowerShell が無い・ps1 が無いのは確かめられなかった (時間切れの UAC の手順には UAC の見込みを添える)
    //! - 「再起動で効く」の印は、check でも apply でも ⚠ の行を足す。reboot の手順は入れた後にも足す
    //! - 引数は名前と一重引用符で囲んだ値 (' を重ねる) で、-Check にも揃える流れにも同じものを渡す。ホストの値から作る引数も渡す
    //! - 表: id が重ならない・ps1 が repo にある・winget のアプリは Install-WingetApp.ps1 に -Id と -Name を渡し、道具の switch が
    //!   groups.json にある・見出しと締めの行は ps1 の字の形 (「<名前> (winget の <ID>」「→ Install-WingetApp -Id <ID> で入れる」)
    //! - 1Password CLI は onePassword で on/off し、-Command op を渡す。Rufus は windowsRufus で on/off し、-Command rufus と -Shortcut Rufus を渡す
    //!   (portable で UAC は出ない)。ショートカットが無い・指す先が違う (1 と「→ <command> で揃える」) なら、apply が引数なしで流して作り直す
    //! - LINE は windowsLine で on/off し、-Source msstore を -Check にも入れる流れにも渡す (Microsoft Store の source。このユーザーに入り UAC は
    //!   出ない)。題・入れる前の行・直し方は msstore の source と -Source を添えた手で打つ形を出す。source の欄の無いアプリは -Source を渡さない
    //! - 段の印: 新しい PC の流れの ps1 (OneDrive・プライバシー・電源・WSL) の ※ の行・手順の fix・再起動の行・manual_command は、頭に段の印を付ける

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::process::RunResult;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn spec(id: &str) -> &'static EnsureSpec {
        SPECS.iter().find(|s| s.id == id).unwrap()
    }

    /// 偽の pwsh。`-Check` には check の (終了コード, 行) を、ほかには act の (終了コード, 行) を返す (終了コードが負なら時間切れ)
    fn sys(check: (i32, Vec<String>), act: (i32, Vec<String>)) -> FakeSys {
        FakeSys::new(move |c| {
            let cmd = c.args_lossy().last().cloned().unwrap_or_default();
            let (code, lines) = if cmd.contains(" -Check;") {
                check.clone()
            } else {
                act.clone()
            };
            RunResult {
                exit: if code < 0 {
                    Exit::TimedOut
                } else {
                    Exit::Code(code)
                },
                output: lines,
            }
        })
        .with_program("pwsh", "C:/pwsh/pwsh.exe")
    }

    fn run_spec(
        s: &'static EnsureSpec,
        sys: &FakeSys,
        mode: Mode,
    ) -> (Vec<Outcome>, String, Vec<String>) {
        let t = TempDir::new("ensure");
        t.write(s.script, "# ps1\n");
        let mut out = Vec::new();
        let groups = Groups::embedded().unwrap();
        let outcomes = {
            let mut ctx = Ctx {
                repo: t.path().to_path_buf(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: t.path().join("state"),
                host: HostValues::missing(Path::new("h.toml"), groups),
                sys,
                out: &mut out,
            };
            EnsureStep(s).run(&mut ctx, mode)
        };
        let calls: Vec<String> = sys
            .calls()
            .iter()
            .map(|c| c.args_lossy().last().cloned().unwrap_or_default())
            .collect();
        (outcomes, String::from_utf8(out).unwrap(), calls)
    }

    fn run(id: &str, sys: &FakeSys, mode: Mode) -> (Vec<Outcome>, String, Vec<String>) {
        run_spec(spec(id), sys, mode)
    }

    const APPLY: Mode = Mode::Apply { force: false };
    const DRY: Mode = Mode::DryRun { force: false };

    /// 打った ps1 の後ろの引数のうち、-Check・-IfMissing か空 (揃える)
    fn ends(calls: &[String]) -> Vec<String> {
        calls
            .iter()
            .map(|c| {
                let after = c.rsplit_once(".ps1'").map(|(_, a)| a).unwrap_or("");
                let args = after.split(';').next().unwrap_or("");
                args.split_whitespace()
                    .filter(|w| *w == "-Check" || *w == "-IfMissing")
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    fn header_line(s: &EnsureSpec) -> String {
        format!("{}。版は固定しない)", s.header)
    }

    /// 設定の手順の作り物 (ホストの値から引数を作り、1 で揃える。UAC と再起動の印を出しうる)
    static SETTING: EnsureSpec = EnsureSpec {
        id: "fake-setting",
        order: 99,
        title: "作り物の設定",
        gate: Gate::Always,
        script: "win/fake/Set-Fake.ps1",
        params: &[("Mode", "it's")],
        host_params: Some(|h| vec![("Group", h.group.clone())]),
        command: "Set-Fake",
        sync_notice: "作り物の設定がホストの値と違うので、揃えます",
        header: "作り物の設定 (",
        check_secs: 30,
        apply_secs: 60,
        uac: true,
        reboot: false,
        ok_text: "作り物の設定は揃っています。",
        install_notice: "作り物を入れます",
        drift: "ホストの値と違う",
        done: &["作り物の設定を揃えました。"],
        fix: &["Set-Fake を打つ"],
    };

    /// UAC の手順は、apply で打つ直前に ask-reason の窓を出す (prompt_notice)。「続ける」なら打って窓を閉じ、「やめる」・答えが無いなら打たずに
    /// 打ち直し方を添えた行 (入れる手順は Missing、揃える手順は Fix)。ask-reason.exe が無い・窓を開けない・起こせないなら今までどおり打つ。
    /// UAC の出ない手順・check・dry-run は窓を出さない
    #[test]
    fn uac_steps_ask_through_ask_reason_before_running() {
        use super::super::prompt_notice::test_support::{
            CASES, Fake, HOST, answer, calls, is_ask_reason, put_exe, refused_why,
        };
        let s = spec("everything");
        assert!(s.uac);
        let missing = (
            3,
            vec![
                header_line(s),
                "⚠️ Everything が入っていない → Install-WingetApp -Id voidtools.Everything で入れる ⚠️"
                    .to_string(),
            ],
        );
        let fixable = (
            1,
            vec![
                "作り物の設定 (PC 全体)".to_string(),
                "⚠️ 違う → Set-Fake で揃える ⚠️".to_string(),
            ],
        );
        // (手順, -Check の答え, 打つ引数, 打たないときの行の種類と「<did>」)
        type Flow = (
            &'static EnsureSpec,
            (i32, Vec<String>),
            &'static str,
            Kind,
            &'static str,
        );
        let flows: [Flow; 2] = [
            (s, missing, "-IfMissing", Kind::Missing, "入れ"),
            (&SETTING, fixable, "", Kind::Fix, "揃え"),
        ];
        for (s, check, act_end, kind, did) in flows {
            for &(fake, runs) in CASES {
                for mode in [Mode::Check, DRY, APPLY] {
                    let t = TempDir::new("ensure-ask");
                    t.write(s.script, "# ps1\n");
                    let home = t.path().join("home");
                    if fake.is_some() {
                        put_exe(&home);
                    }
                    let check = check.clone();
                    let sys = FakeSys::new(move |c| {
                        if is_ask_reason(c) {
                            return answer(c, fake.unwrap());
                        }
                        let cmd = c.args_lossy().last().cloned().unwrap_or_default();
                        let (code, output) = if cmd.contains(" -Check;") {
                            check.clone()
                        } else {
                            (0, vec![])
                        };
                        RunResult {
                            exit: Exit::Code(code),
                            output,
                        }
                    })
                    .with_program("pwsh", "C:/pwsh/pwsh.exe");
                    let mut out = Vec::new();
                    let o = {
                        let mut ctx = Ctx {
                            repo: t.path().to_path_buf(),
                            roots: Roots::from_home(&home),
                            state_dir: t.path().join("state"),
                            host: crate::host::parse(
                                HOST,
                                Path::new("h.toml"),
                                Groups::embedded().unwrap(),
                            )
                            .unwrap(),
                            sys: &sys,
                            out: &mut out,
                        };
                        EnsureStep(s).run(&mut ctx, mode)
                    };
                    let out = String::from_utf8(out).unwrap();
                    let specs = sys.calls();
                    let asked = calls(&specs);
                    let ps1: Vec<String> = specs
                        .iter()
                        .filter(|c| !is_ask_reason(c))
                        .map(|c| c.args_lossy().last().cloned().unwrap_or_default())
                        .collect();
                    let case = format!("{} {fake:?} {mode:?}", s.id);
                    if mode != APPLY {
                        assert!(asked.is_empty(), "{case}");
                        assert_eq!(ends(&ps1), vec!["-Check"], "{case}");
                        continue;
                    }
                    // 端末の 1 行はいつも出す
                    assert!(
                        out.contains("UAC の確認が出ることがあります"),
                        "{case}: {out}"
                    );
                    let shows = if fake.is_some() { vec!["show"] } else { vec![] };
                    if runs {
                        assert_eq!(ends(&ps1), vec!["-Check", act_end], "{case}");
                        let did_line = if kind == Kind::Missing {
                            "入れた"
                        } else {
                            "揃えた"
                        };
                        assert_eq!(o[0], Outcome::new(Kind::Ok, did_line), "{case}");
                        let mut want = shows.clone();
                        if fake == Some(Fake::Continue) {
                            want.push("close");
                        }
                        assert_eq!(asked, want, "{case}");
                    } else {
                        let fake = fake.unwrap();
                        assert_eq!(ends(&ps1), vec!["-Check"], "{case}");
                        assert_eq!(
                            o,
                            vec![super::super::prompt_notice::refused(
                                kind,
                                s.id,
                                did,
                                refused_why(fake)
                            )],
                            "{case}"
                        );
                        assert!(
                            o[0].notes[0].contains(&format!("dotfiles apply --steps {}", s.id)),
                            "{case}"
                        );
                        assert_eq!(asked, shows, "{case}");
                    }
                    // 窓の理由は手順の名前と題
                    if let Some(show) = specs.iter().find(|c| is_ask_reason(c)) {
                        let a = show.args_lossy();
                        let reason = &a[a.iter().position(|x| x == "--reason").unwrap() + 1];
                        assert_eq!(
                            reason,
                            &format!("dotfiles apply の手順 {}: {} ({did}る)", s.id, s.title),
                            "{case}"
                        );
                    }
                }
            }
        }
        // UAC の出ない手順は窓を出さない
        let t = TempDir::new("ensure-ask");
        let s = spec("notion-app");
        assert!(!s.uac);
        t.write(s.script, "# ps1\n");
        let home = t.path().join("home");
        put_exe(&home);
        let missing = (
            3,
            vec![
                header_line(s),
                "⚠️ Notion が入っていない → Install-WingetApp -Id Notion.Notion で入れる ⚠️"
                    .to_string(),
            ],
        );
        let sys = FakeSys::new(move |c| {
            assert!(!is_ask_reason(c), "窓を出した");
            let cmd = c.args_lossy().last().cloned().unwrap_or_default();
            let (code, output) = if cmd.contains(" -Check;") {
                missing.clone()
            } else {
                (0, vec![])
            };
            RunResult {
                exit: Exit::Code(code),
                output,
            }
        })
        .with_program("pwsh", "C:/pwsh/pwsh.exe");
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: t.path().to_path_buf(),
            roots: Roots::from_home(&home),
            state_dir: t.path().join("state"),
            host: crate::host::parse(HOST, Path::new("h.toml"), Groups::embedded().unwrap())
                .unwrap(),
            sys: &sys,
            out: &mut out,
        };
        let o = EnsureStep(s).run(&mut ctx, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
    }

    #[test]
    fn ok_runs_only_check() {
        let s = spec("everything");
        for mode in [Mode::Check, DRY, APPLY] {
            let sys = sys((0, vec![header_line(s), "入っている".into()]), (9, vec![]));
            let (o, out, calls) = run("everything", &sys, mode);
            assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃っている")], "{mode:?}");
            assert_eq!(ends(&calls), vec!["-Check"], "{mode:?}");
            assert!(out.contains(s.ok_text), "{out}");
        }
    }

    #[test]
    fn missing_installs_with_if_missing_only_in_apply() {
        let s = spec("everything");
        let missing = (
            3,
            vec![
                header_line(s),
                "⚠️ Everything が入っていない → Install-WingetApp -Id voidtools.Everything で入れる ⚠️"
                    .to_string(),
            ],
        );
        let (o, _, calls) = run(
            "everything",
            &sys(missing.clone(), (0, vec![])),
            Mode::Check,
        );
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Missing,
                "入っていない → apply で入れる (Install-WingetApp.ps1 -IfMissing)"
            )]
        );
        assert_eq!(ends(&calls), vec!["-Check"]);

        let (o, out, calls) = run("everything", &sys(missing.clone(), (0, vec![])), DRY);
        assert_eq!(o[0].kind, Kind::Missing);
        assert!(out.contains("[dry-run] Install-WingetApp.ps1 -IfMissing を流す (入れる)"));
        assert_eq!(ends(&calls), vec!["-Check"]);

        let (o, out, calls) = run(
            "everything",
            &sys(missing.clone(), (0, vec!["入った".into()])),
            APPLY,
        );
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"]);
        assert!(out.contains("Windows に Everything (winget の voidtools.Everything) が入っていないので、そのときの最新版を入れます (Install-WingetApp.ps1 -IfMissing。1200 秒まで待ちます)。"), "{out}");
        assert!(out.contains("UAC の確認が出ることがあります"), "{out}");
        assert!(!out.contains("固定した版"), "{out}");
        for l in s.done {
            assert!(out.contains(l), "{out}");
        }

        // 入らなかった: 落ちた行と直し方 (ps1 の ※ の行も)
        let (o, _, _) = run(
            "everything",
            &sys(missing, (1, vec!["※ ネットワークを確かめる".into()])),
            APPLY,
        );
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Failed);
        assert_eq!(o[0].text, "入れられなかった (終了コード 1。上の出力を見る)");
        let mut want = vec!["ネットワークを確かめる".to_string()];
        want.extend(s.fix.iter().map(|n| n.to_string()));
        assert_eq!(o[0].notes, want);
    }

    #[test]
    fn user_scope_apps_do_not_announce_uac() {
        let s = spec("slack");
        assert!(!s.uac);
        let (_, out, _) = run("slack", &sys((3, vec![header_line(s)]), (0, vec![])), APPLY);
        assert!(!out.contains("UAC"), "{out}");
    }

    #[test]
    fn drift_syncs_without_arguments_or_reports_manual_steps() {
        let fixable = (
            1,
            vec![
                "作り物の設定 (ホストの値)".to_string(),
                "⚠️ 作り物の設定がホストの値と違う → Set-Fake で揃える ⚠️".to_string(),
            ],
        );
        let (o, _, calls) = run_spec(&SETTING, &sys(fixable.clone(), (0, vec![])), Mode::Check);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Fix,
                "ホストの値と違う → apply で揃える (Set-Fake.ps1)"
            )]
        );
        assert_eq!(ends(&calls), vec!["-Check"]);

        let (o, out, calls) = run_spec(&SETTING, &sys(fixable, (0, vec![])), APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")]);
        assert_eq!(ends(&calls), vec!["-Check", ""]);
        assert!(
            out.contains(
                "作り物の設定がホストの値と違うので、揃えます (Set-Fake.ps1。60 秒まで待ちます)。"
            ),
            "{out}"
        );
        assert!(out.contains("作り物の設定を揃えました。"), "{out}");

        // ※ の手順だけ: 揃えずに、※ の行を添えて知らせる (dry-run・apply も打たない)
        let manual = (
            1,
            vec![
                "作り物の設定 (ホストの値)".to_string(),
                "⚠️ 作り物の設定がホストの値と違う → ※ の手順で直す ⚠️".to_string(),
                "※ 方針で止められている。管理者に聞く".to_string(),
            ],
        );
        for mode in [Mode::Check, DRY, APPLY] {
            let (o, _, calls) = run_spec(&SETTING, &sys(manual.clone(), (0, vec![])), mode);
            assert_eq!(o.len(), 1, "{mode:?}");
            assert_eq!(o[0].kind, Kind::Manual, "{mode:?}");
            // 行には ps1 の締めの行のわけ (→ の前) を出す
            assert_eq!(
                o[0].text,
                "作り物の設定がホストの値と違う → ※ の手順で直す (runner は揃えない)"
            );
            assert_eq!(o[0].notes, vec!["方針で止められている。管理者に聞く"]);
            assert_eq!(ends(&calls), vec!["-Check"], "{mode:?}");
        }
        // 締めの行が無ければ drift を出す
        let bare = (
            1,
            vec![
                "作り物の設定 (ホストの値)".to_string(),
                "※ 方針で止められている。管理者に聞く".to_string(),
            ],
        );
        let (o, _, _) = run_spec(&SETTING, &sys(bare, (0, vec![])), Mode::Check);
        assert_eq!(
            o[0].text,
            "ホストの値と違う → ※ の手順で直す (runner は揃えない)"
        );
    }

    #[test]
    fn notes_left_after_sync_are_shown_before_apply() {
        // 揃えられる差と、揃えても残るもの (※) が両方あれば、check・dry-run は揃える行に加えて、※ を添えた ⚠ の行を出す
        let both = (
            1,
            vec![
                "作り物の設定 (ホストの値)".to_string(),
                "⚠️ 作り物の設定がホストの値と違う → Set-Fake で揃える ⚠️".to_string(),
                "※ 画面で切る".to_string(),
            ],
        );
        for mode in [Mode::Check, DRY] {
            let (o, _, calls) = run_spec(&SETTING, &sys(both.clone(), (0, vec![])), mode);
            assert_eq!(
                o,
                vec![
                    Outcome::new(
                        Kind::Fix,
                        "ホストの値と違う → apply で揃える (Set-Fake.ps1)"
                    ),
                    Outcome::new(Kind::Manual, "揃えても、※ の手順ですることが残る")
                        .note("画面で切る"),
                ],
                "{mode:?}"
            );
            assert_eq!(ends(&calls), vec!["-Check"], "{mode:?}");
        }
        // apply は、揃えた後に ps1 が出した ※ を添える (前からの形)
        let after = (0, vec!["※ 画面で切る".to_string()]);
        let (o, _, calls) = run_spec(&SETTING, &sys(both, after), APPLY);
        assert_eq!(
            o,
            vec![
                Outcome::new(Kind::Ok, "揃えた"),
                Outcome::new(Kind::Manual, "揃えたが、※ の手順ですることが残っている")
                    .note("画面で切る"),
            ]
        );
        assert_eq!(ends(&calls), vec!["-Check", ""]);
    }

    /// 段の印: 新しい PC の流れで出る ps1 (Alt+Tab・OneDrive・プライバシー・電源・WSL・Tailscale の無人運転) の ※ の行と、手順の fix・再起動の行・
    /// manual_command は、どれも頭に段の印 (report::TIERS) を付ける。印は ps1 の「※ 」のすぐ後ろで、runner は「※ 」を落として表に写す
    #[test]
    fn new_pc_notes_carry_a_tier() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        for id in [
            "alt-tab",
            "onedrive-removal",
            "privacy-user",
            "power",
            "wsl",
            "tailscale-unattended",
        ] {
            let text = std::fs::read_to_string(repo.join(spec(id).script)).unwrap();
            let mut seen = 0;
            for (i, line) in text.lines().enumerate() {
                if line.trim_start().starts_with('#') {
                    continue;
                }
                for q in ["'※ ", "\"※ "] {
                    for (at, _) in line.match_indices(q) {
                        seen += 1;
                        let rest = &line[at + q.len()..];
                        assert!(
                            crate::report::note_tier(rest).is_some(),
                            "{}:{}: {line}",
                            spec(id).script,
                            i + 1
                        );
                    }
                }
            }
            assert!(seen > 0, "{id}");
        }
        for s in SPECS {
            for n in s.fix {
                assert_eq!(crate::report::note_tier(n), Some(1), "{}: {n}", s.id);
            }
        }
        let step = EnsureStep(spec("power"));
        assert_eq!(crate::report::note_tier(&step.manual_command()), Some(1));
        assert_eq!(
            reboot_outcome().notes,
            vec![REBOOT_NOTE.to_string()],
            "再起動の行は段 3 の ※ を添える"
        );
        assert_eq!(crate::report::note_tier(REBOOT_NOTE), Some(3));
        assert_eq!(crate::report::note_tier(UAC_LEFT), Some(3));
    }

    /// onedrive-removal: リンク・バックアップで外さないときは、どれで外さないかを締めの表の行に出す (ps1 の締めの行の字)
    #[test]
    fn onedrive_manual_row_names_the_link_and_backup() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let text = std::fs::read_to_string(repo.join(spec("onedrive-removal").script)).unwrap();
        assert!(text.contains("\"⚠️ $(Get-OneDriveKeepReason -Folders $state.Folders -BackedUp $state.BackedUp) → ※ の手順で直す ⚠️\""));
        let linked = (
            1,
            vec![
                "OneDrive (外す。リンクしていれば外さない)".to_string(),
                "⚠ リンクしている     : C:\\Users\\a\\OneDrive (同期するフォルダー)".to_string(),
                "⚠️ OneDrive にリンクしていて、フォルダー (デスクトップ・ドキュメント・ピクチャ) もバックアップしているので外さない → ※ の手順で直す ⚠️".to_string(),
                "※ リンクを解除する: …".to_string(),
            ],
        );
        let (o, _, calls) = run("onedrive-removal", &sys(linked, (0, vec![])), APPLY);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Manual);
        assert_eq!(
            o[0].text,
            "OneDrive にリンクしていて、フォルダー (デスクトップ・ドキュメント・ピクチャ) もバックアップしているので外さない → ※ の手順で直す (runner は揃えない)"
        );
        assert_eq!(o[0].notes, vec!["リンクを解除する: …"]);
        assert_eq!(ends(&calls), vec!["-Check"]);
    }

    #[test]
    fn failures_are_reported_without_acting() {
        let s = spec("discord");
        // 見出しが無い 3・2・時間切れ
        for (check, want) in [
            (
                (3, vec!["なにか".to_string()]),
                "Install-WingetApp.ps1 -Check で確かめられなかった (終了コード 3。状態の表が出ていない)",
            ),
            (
                (2, vec![header_line(s), "※ winget を入れる".into()]),
                "Install-WingetApp.ps1 -Check で確かめられなかった (終了コード 2)",
            ),
            (
                (-1, vec![]),
                "Install-WingetApp.ps1 -Check が 120 秒たっても終わらなかった (時間切れ。winget の応答が止まっているかもしれない)",
            ),
        ] {
            let (o, _, calls) = run("discord", &sys(check, (0, vec![])), APPLY);
            assert_eq!(o.len(), 1);
            assert_eq!(o[0].kind, Kind::Failed);
            assert_eq!(o[0].text, want);
            assert_eq!(
                o[0].notes.last().unwrap(),
                "[段 1: コマンド] PowerShell で Install-WingetApp -Id Discord.Discord -Check を打つと、同じことを確かめられる"
            );
            assert_eq!(ends(&calls), vec!["-Check"]);
        }
        // 2 の ※ の行も添える
        let (o, _, _) = run(
            "discord",
            &sys(
                (2, vec![header_line(s), "※ winget を入れる".into()]),
                (0, vec![]),
            ),
            Mode::Check,
        );
        assert_eq!(o[0].notes[0], "winget を入れる");

        // 入れている途中の時間切れ: UAC の手順は UAC の見込みを添える
        let e = spec("everything");
        let (o, _, _) = run(
            "everything",
            &sys((3, vec![header_line(e)]), (-1, vec![])),
            APPLY,
        );
        assert_eq!(o[0].kind, Kind::Failed);
        assert_eq!(o[0].text, "入れられなかった (1200 秒待っても終わらない)");
        assert_eq!(o[0].notes[0], UAC_LEFT);
    }

    #[test]
    fn missing_script_and_powershell_fail() {
        let t = TempDir::new("ensure-none");
        let sys = FakeSys::new(|_| RunResult {
            exit: Exit::Code(0),
            output: vec![],
        });
        let mut out = Vec::new();
        let groups = Groups::embedded().unwrap();
        let mut ctx = Ctx {
            repo: t.path().to_path_buf(),
            roots: Roots::from_home(Path::new("/h")),
            state_dir: t.path().join("state"),
            host: HostValues::missing(Path::new("h.toml"), groups),
            sys: &sys,
            out: &mut out,
        };
        let o = EnsureStep(spec("slack")).run(&mut ctx, Mode::Check);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Failed,
                "win/winget-app/Install-WingetApp.ps1 が clone に無い"
            )]
        );
        t.write(WINGET_APP, "# ps1\n");
        let o = EnsureStep(spec("slack")).run(&mut ctx, Mode::Check);
        assert_eq!(o[0].kind, Kind::Failed);
        assert_eq!(o[0].text, "PowerShell が見つからない (pwsh・powershell)");
    }

    #[test]
    fn reboot_marks_add_a_manual_row() {
        // check: 揃っているが再起動待ち
        let pending = (
            0,
            vec![
                "作り物の設定 (ホストの値)".to_string(),
                "※ 再起動で効く (書いた値は、Windows を再起動すると使われる)".to_string(),
            ],
        );
        let (o, _, _) = run_spec(&SETTING, &sys(pending, (0, vec![])), Mode::Check);
        assert_eq!(
            o,
            vec![Outcome::new(Kind::Ok, "揃っている"), reboot_outcome(),]
        );
        // apply: 揃えた後に印があれば足す
        let fixable = (
            1,
            vec![
                "作り物の設定 (ホストの値)".to_string(),
                "→ Set-Fake で揃える".to_string(),
            ],
        );
        let (o, _, _) = run_spec(
            &SETTING,
            &sys(fixable.clone(), (0, vec!["再起動で効く".into()])),
            APPLY,
        );
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた"), reboot_outcome(),]);
        let (o, _, _) = run_spec(&SETTING, &sys(fixable, (0, vec![])), APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")]);

        // reboot の手順 (Voicemeeter) は、入れた後にいつも足す
        let v = spec("voicemeeter");
        assert!(v.reboot);
        let (o, _, _) = run(
            "voicemeeter",
            &sys((3, vec![header_line(v)]), (0, vec![])),
            APPLY,
        );
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた"), reboot_outcome(),]);
    }

    #[test]
    fn passes_quoted_parameters_to_check_and_apply() {
        let (_, _, calls) = run_spec(
            &SETTING,
            &sys(
                (
                    1,
                    vec!["作り物の設定 (".into(), "→ Set-Fake で揃える".into()],
                ),
                (0, vec![]),
            ),
            APPLY,
        );
        assert_eq!(calls.len(), 2);
        assert!(
            calls[0].contains("Set-Fake.ps1' -Mode 'it''s' -Group 'minimum' -Check;"),
            "{}",
            calls[0]
        );
        assert!(
            calls[1].contains("Set-Fake.ps1' -Mode 'it''s' -Group 'minimum';"),
            "{}",
            calls[1]
        );
        let (_, _, calls) = run(
            "op-cli",
            &sys(
                (0, vec![header_line(spec("op-cli")), "入っている".into()]),
                (0, vec![]),
            ),
            Mode::Check,
        );
        assert!(
            calls[0].contains(
                "Install-WingetApp.ps1' -Id 'AgileBits.1Password.CLI' -Name '1Password CLI' -Command 'op' -Check;"
            ),
            "{}",
            calls[0]
        );
        let (_, _, calls) = run(
            "rufus",
            &sys(
                (0, vec![header_line(spec("rufus")), "入っている".into()]),
                (0, vec![]),
            ),
            Mode::Check,
        );
        assert!(
            calls[0].contains(
                "Install-WingetApp.ps1' -Id 'Rufus.Rufus' -Name 'Rufus' -Command 'rufus' -Shortcut 'Rufus' -Check;"
            ),
            "{}",
            calls[0]
        );
        // msstore の source のアプリ (LINE) は -Source 'msstore' を、-Check にも入れる流れ (-IfMissing) にも渡す
        let line = spec("line");
        let (_, _, calls) = run(
            "line",
            &sys((3, vec![header_line(line)]), (0, vec!["入った".into()])),
            APPLY,
        );
        assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"]);
        assert!(
            calls[0].contains(
                "Install-WingetApp.ps1' -Id 'XPFCC4CD725961' -Name 'LINE' -Source 'msstore' -Check;"
            ),
            "{}",
            calls[0]
        );
        assert!(
            calls[1].contains(
                "Install-WingetApp.ps1' -Id 'XPFCC4CD725961' -Name 'LINE' -Source 'msstore' -IfMissing;"
            ),
            "{}",
            calls[1]
        );
    }

    /// line: 入っていなければ msstore の source から入れる。このユーザーに入るので UAC は知らせず、入れられなければ -Source を添えた手で打つ形を出す
    #[test]
    fn line_installs_from_msstore_without_uac() {
        let s = spec("line");
        let missing = (
            3,
            vec![
                header_line(s),
                "  source         : msstore (Microsoft Store)".to_string(),
                "⚠️ LINE が入っていない → Install-WingetApp -Id XPFCC4CD725961 -Source msstore で入れる ⚠️".to_string(),
            ],
        );
        let (o, _, _) = run("line", &sys(missing.clone(), (0, vec![])), Mode::Check);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Missing,
                "入っていない → apply で入れる (Install-WingetApp.ps1 -IfMissing)"
            )]
        );
        let (o, out, _) = run(
            "line",
            &sys(missing.clone(), (0, vec!["入った".into()])),
            APPLY,
        );
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert!(out.contains("Windows に LINE (winget の msstore の XPFCC4CD725961) が入っていないので、そのときの最新版を入れます (Install-WingetApp.ps1 -IfMissing。1200 秒まで待ちます)。"), "{out}");
        assert!(!out.contains("UAC"), "{out}");
        let (o, _, _) = run("line", &sys(missing, (1, vec![])), APPLY);
        assert_eq!(o[0].kind, Kind::Failed);
        assert_eq!(
            o[0].notes,
            vec![
                "[段 1: コマンド] 入れるには PowerShell で Install-WingetApp -Id XPFCC4CD725961 -Source msstore を打つか、dotfiles apply --steps line を流し直す"
                    .to_string()
            ]
        );
    }

    /// rufus: 入っていてスタートメニューのショートカットが無い (1 と「→ <command> で揃える」) なら、check は揃える行を出し、apply は引数なし
    /// (-Shortcut は渡す) で流して作り直す。portable なので UAC は知らせない
    #[test]
    fn rufus_missing_shortcut_is_synced_without_arguments() {
        let s = spec("rufus");
        let drift = (
            1,
            vec![
                header_line(s),
                "⚠ ショートカット : 無い → 作る (このユーザーのフォルダー。UAC は出ない)".to_string(),
                "⚠️ Rufus のスタートメニューのショートカットが無い → Install-WingetApp -Id Rufus.Rufus -Command rufus -Shortcut Rufus で揃える ⚠️".to_string(),
            ],
        );
        let (o, _, calls) = run("rufus", &sys(drift.clone(), (0, vec![])), Mode::Check);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Fix,
                "スタートメニューのショートカットが無いか、指す先が違う → apply で揃える (Install-WingetApp.ps1)"
            )]
        );
        assert_eq!(ends(&calls), vec!["-Check"]);

        let (o, out, calls) = run(
            "rufus",
            &sys(
                drift,
                (
                    0,
                    vec!["ショートカットを作った (スタートメニューで名前を検索すると出る)".into()],
                ),
            ),
            APPLY,
        );
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")]);
        assert_eq!(ends(&calls), vec!["-Check", ""]);
        assert!(
            calls[1].contains("-Command 'rufus' -Shortcut 'Rufus';"),
            "{}",
            calls[1]
        );
        assert!(out.contains(s.sync_notice), "{out}");
        assert!(!out.contains("UAC の確認が出ることがあります"), "{out}");
        for l in s.done {
            assert!(out.contains(l), "{out}");
        }

        // exe が見つからない (1 と「→ ※ の手順で直す」) なら揃えずに知らせる
        let manual = (
            1,
            vec![
                header_line(s),
                "⚠️ Rufus の rufus.exe が見つからず、スタートメニューのショートカットを作れない → ※ の手順で直す ⚠️".to_string(),
                "※ [段 1: コマンド] winget list --id Rufus.Rufus --exact で入っているかを見る".to_string(),
            ],
        );
        let (o, _, calls) = run("rufus", &sys(manual, (0, vec![])), APPLY);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Manual);
        assert_eq!(ends(&calls), vec!["-Check"]);
    }

    /// 表: id が重ならない・ps1 が repo にある・winget のアプリの形・道具の switch が groups.json にある・見出しと締めの行が ps1 の字の形
    #[test]
    fn table_matches_the_scripts_and_switches() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let groups = Groups::embedded().unwrap();
        let mut ids: Vec<&str> = SPECS.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), SPECS.len());
        for s in SPECS {
            assert!(repo.join(s.script).is_file(), "{}: {}", s.id, s.script);
            // 道具の switch は groups.json の tools の名前 (知らない名前はホストの値を読むときに止まる)
            if let Gate::Tool(key) = s.gate {
                let text = format!("[tools]\n{key} = true\n");
                let h = crate::host::parse(&text, Path::new("h.toml"), groups.clone());
                assert!(h.is_ok_and(|h| h.tool(key)), "{}: {key}", s.id);
            }
        }
        let text = std::fs::read_to_string(repo.join(WINGET_APP)).unwrap();
        // 見出しの字 (「<名前> (winget の <ID>。版は固定しない)」) と締めの行 (「→ <手で打つ形> で入れる」)・手で打つ形の組み方
        assert!(text.contains("\"$DisplayName (winget の $PackageId。版は固定しない)\""));
        assert!(text.contains("→ $self で入れる"));
        assert!(text.contains("\"Install-WingetApp -Id $PackageId\""));
        assert!(text.contains("\" -Command $CommandName\""));
        assert!(text.contains("\" -Shortcut $ShortcutName\""));
        assert!(text.contains("\" -Source $SourceName\""));
        assert!(text.contains("→ $Self で揃える"));
        // ps1 が受ける source (既定の winget と msstore)
        assert!(text.contains("$SourceName -in @('winget', 'msstore')"));
        let apps: Vec<&EnsureSpec> = SPECS.iter().filter(|s| s.script == WINGET_APP).collect();
        assert_eq!(apps.len(), 16);
        for s in apps {
            let get = |k: &str| {
                s.params
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| *v)
                    .unwrap()
            };
            let (package, name) = (get("Id"), get("Name"));
            assert_eq!(s.header, format!("{name} (winget の {package}"), "{}", s.id);
            let opt = |k: &str| {
                s.params
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, c)| format!(" -{k} {c}"))
                    .unwrap_or_default()
            };
            let (source, command, shortcut) = (opt("Source"), opt("Command"), opt("Shortcut"));
            // -Shortcut は -Command と組で渡す (exe の名前を <Command>.exe とみる)。揃える流れがあるので、揃える前の行も要る
            if !shortcut.is_empty() {
                assert!(!command.is_empty(), "{}", s.id);
                assert!(!s.sync_notice.is_empty(), "{}", s.id);
            }
            // -Source は既定 (winget) でないときだけ渡す (ps1 の手で打つ形も、既定のときは -Source を添えない)
            assert!(
                source.is_empty() || source == " -Source msstore",
                "{}: {source}",
                s.id
            );
            assert_eq!(
                s.command,
                format!("Install-WingetApp -Id {package}{source}{command}{shortcut}"),
                "{}",
                s.id
            );
            // 手順の題・入れる前の行・直し方は、どの source かと手で打つ形を出す
            if !source.is_empty() {
                assert!(s.title.contains("winget の msstore の "), "{}", s.id);
                assert!(
                    s.install_notice.contains("winget の msstore の "),
                    "{}",
                    s.id
                );
            }
            assert!(
                s.fix
                    .iter()
                    .any(|f| f.contains(&format!("{} を打つ", s.command))),
                "{}",
                s.id
            );
            assert_eq!(s.order, 97, "{}", s.id);
            assert!(s.host_params.is_none(), "{}", s.id);
        }
        assert_eq!(spec("op-cli").gate, Gate::Tool("onePassword"));
        // Google Drive は machine スコープの exe だけなので、入れるときに UAC の確認が出る (再起動は要らない)
        assert_eq!(spec("google-drive").gate, Gate::Tool("windowsGoogleDrive"));
        assert!(spec("google-drive").uac);
        assert!(!spec("google-drive").reboot);
        // Gemini のデスクトップ版は Scope が user の nullsoft なので、このユーザーに入る (UAC の確認は出ない)
        let gemini = spec("gemini-desktop");
        assert_eq!(gemini.gate, Gate::Tool("windowsGeminiDesktop"));
        assert_eq!(
            gemini.params,
            &[("Id", "Google.GeminiDesktop"), ("Name", "Gemini")]
        );
        assert_eq!(gemini.command, "Install-WingetApp -Id Google.GeminiDesktop");
        assert!(!gemini.uac);
        assert!(!gemini.reboot);
        // Rufus は portable (このユーザーに入る) なので UAC の確認は入れるときに出ない
        assert_eq!(spec("rufus").gate, Gate::Tool("windowsRufus"));
        assert!(!spec("rufus").uac);
        assert!(!spec("rufus").reboot);
        // TreeSize Free は inno で Scope が user と machine の 2 つ。winget は既定で user を選ぶので、このユーザーに入る (UAC の確認は出ない)
        let treesize = spec("treesize");
        assert_eq!(treesize.gate, Gate::Tool("windowsTreeSize"));
        assert_eq!(
            treesize.params,
            &[
                ("Id", "JAMSoftware.TreeSize.Free"),
                ("Name", "TreeSize Free")
            ]
        );
        assert_eq!(
            treesize.command,
            "Install-WingetApp -Id JAMSoftware.TreeSize.Free"
        );
        assert_eq!(
            treesize.header,
            "TreeSize Free (winget の JAMSoftware.TreeSize.Free"
        );
        assert!(!treesize.uac);
        assert!(!treesize.reboot);
        // LINE は winget の source に無く、Microsoft Store の source (msstore) の XPFCC4CD725961 から入れる。インストーラーは asInvoker の
        // NSIS (x64) と Scope が user の exe (x86) で、このユーザーに入る (UAC は出ない)
        let line = spec("line");
        assert_eq!(line.gate, Gate::Tool("windowsLine"));
        assert_eq!(
            line.params,
            &[
                ("Id", "XPFCC4CD725961"),
                ("Name", "LINE"),
                ("Source", "msstore")
            ]
        );
        assert_eq!(
            line.command,
            "Install-WingetApp -Id XPFCC4CD725961 -Source msstore"
        );
        assert_eq!(line.header, "LINE (winget の XPFCC4CD725961");
        assert!(!line.uac);
        assert!(!line.reboot);
        // Visual Studio Code は inno で Scope が user と machine の 2 つ。winget は既定で user を選ぶので、このユーザーに入る (UAC の確認は出ない)
        let vscode = spec("vscode");
        assert_eq!(vscode.gate, Gate::Tool("windowsVsCode"));
        assert_eq!(
            vscode.params,
            &[
                ("Id", "Microsoft.VisualStudioCode"),
                ("Name", "Visual Studio Code")
            ]
        );
        assert_eq!(
            vscode.command,
            "Install-WingetApp -Id Microsoft.VisualStudioCode"
        );
        assert_eq!(
            vscode.header,
            "Visual Studio Code (winget の Microsoft.VisualStudioCode"
        );
        assert!(!vscode.uac);
        assert!(!vscode.reboot);
        // Firefox (日本語版) は machine スコープの nullsoft だけなので、入れるときに UAC の確認が出る
        let firefox = spec("firefox");
        assert_eq!(firefox.gate, Gate::Tool("windowsFirefox"));
        assert_eq!(
            firefox.params,
            &[("Id", "Mozilla.Firefox.ja"), ("Name", "Firefox")]
        );
        assert_eq!(firefox.command, "Install-WingetApp -Id Mozilla.Firefox.ja");
        assert_eq!(firefox.header, "Firefox (winget の Mozilla.Firefox.ja");
        assert!(firefox.uac);
        assert!(!firefox.reboot);
        // source の欄の無い winget のアプリは -Source を渡さない (ps1 の既定の winget)
        assert!(
            spec("slack").params.iter().all(|(k, _)| *k != "Source"),
            "{:?}",
            spec("slack").params
        );
        // winget のアプリでない手順は、ps1 が見出しと「→ <command> で入れる」(か「で揃える」) の字を持つ
        for s in SPECS.iter().filter(|s| s.script != WINGET_APP) {
            let text = std::fs::read_to_string(repo.join(s.script)).unwrap();
            assert!(text.contains(s.header), "{}: {}", s.id, s.header);
            assert!(
                text.contains(&format!("→ {} で入れる", s.command))
                    || text.contains(&format!("→ {} で揃える", s.command)),
                "{}",
                s.id
            );
        }
        // 字体と Alt+Tab はどのホストでも (minimum でも) 揃える
        assert_eq!(spec("nerd-font").gate, Gate::Always);
        assert!(!spec("nerd-font").uac);
        let alt_tab = spec("alt-tab");
        assert_eq!(alt_tab.gate, Gate::Always);
        assert!(!alt_tab.uac);
        assert!(!alt_tab.reboot);
        assert_eq!(alt_tab.order, 99);
        assert!(!alt_tab.sync_notice.is_empty());
        // Windows の設定: 道具の switch・UAC (既定の文字コードとプライバシーの PC 全体の値は HKLM。OneDrive はこのユーザーのものだけを外すので
        // 出ない)・揃える前の行がある
        for (id, gate, uac) in [
            ("power", "windowsPower", false),
            ("google-ime-only", "windowsGoogleImeOnly", false),
            ("utf8-locale", "windowsUtf8Locale", true),
            ("onedrive-removal", "windowsOneDriveRemoval", false),
            ("privacy-user", "windowsPrivacy", false),
            ("privacy-machine", "windowsPrivacy", true),
        ] {
            let s = spec(id);
            assert_eq!(s.gate, Gate::Tool(gate), "{id}");
            assert_eq!(s.uac, uac, "{id}");
            assert_eq!(s.order, 99, "{id}");
            assert!(!s.sync_notice.is_empty(), "{id}");
        }
        // onedrive-removal・vscode は all だけ既定 on (almost・minimum では off。明示すれば on)
        let groups = Groups::embedded().unwrap();
        let host_of =
            |toml: &str| crate::host::parse(toml, Path::new("h.toml"), groups.clone()).unwrap();
        for (id, switch) in [
            ("onedrive-removal", "windowsOneDriveRemoval"),
            ("vscode", "windowsVsCode"),
        ] {
            let s = spec(id);
            assert!(s.gate.off_reason(&host_of("")).is_some(), "{id}");
            assert!(
                s.gate
                    .off_reason(&host_of("group = \"almost\"\n"))
                    .is_some(),
                "{id}"
            );
            assert!(
                s.gate.off_reason(&host_of("group = \"all\"\n")).is_none(),
                "{id}"
            );
            assert!(
                s.gate
                    .off_reason(&host_of(&format!(
                        "group = \"almost\"\n[tools]\n{switch} = true\n"
                    )))
                    .is_none(),
                "{id}"
            );
        }
    }

    /// wsl: ホストの値の [wsl] (書かなければ Ubuntu-24.04 を u24 で) を渡し、3 (入っていない) は -IfMissing で入れる (UAC を先に知らせる)。
    /// 出力に「再起動で効く」があれば ⚠ の行を足す
    #[test]
    fn wsl_passes_the_host_wsl_values_and_reports_reboots() {
        let groups = Groups::embedded().unwrap();
        let h = crate::host::parse(
            "[wsl]\ndistribution = \"Debian\"\nname = \"deb\"\n",
            Path::new("h.toml"),
            groups.clone(),
        )
        .unwrap();
        assert_eq!(
            wsl_params(&h),
            vec![
                ("Distribution", "Debian".to_string()),
                ("Name", "deb".to_string())
            ]
        );
        let s = spec("wsl");
        assert_eq!(s.gate, Gate::Tool("windowsWsl"));
        assert!(s.uac);
        let missing = (
            3,
            vec![
                "WSL (distro Ubuntu-24.04 を u24 の名前で)".to_string(),
                "⚠️ WSL が入っていない → Install-Wsl で入れる ⚠️".to_string(),
            ],
        );
        let (o, out, calls) = run(
            "wsl",
            &sys(missing, (0, vec!["再起動で効く: WSL の機能は…".into()])),
            APPLY,
        );
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた"), reboot_outcome(),]);
        assert!(out.contains("UAC の確認が出ることがあります"), "{out}");
        assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"]);
        for c in &calls {
            assert!(
                c.contains("Install-Wsl.ps1' -Distribution 'Ubuntu-24.04' -Name 'u24'"),
                "{c}"
            );
        }
    }

    /// power: ホストの値の [power] (書かなければ既定の値) を -Check にも揃える流れにも渡す。screenSaver = true は keep
    #[test]
    fn power_passes_the_host_power_values() {
        let groups = Groups::embedded().unwrap();
        let default = HostValues::missing(Path::new("h.toml"), groups.clone());
        assert_eq!(
            power_params(&default),
            vec![
                ("MonitorOffMinutes", "120".to_string()),
                ("SleepMinutes", "300".to_string()),
                ("HibernateMinutes", "0".to_string()),
                ("ScreenSaver", "off".to_string()),
            ]
        );
        let h = crate::host::parse(
            "[power]\nmonitorOffMinutes = 10\nscreenSaver = true\n",
            Path::new("h.toml"),
            groups,
        )
        .unwrap();
        assert_eq!(
            power_params(&h),
            vec![
                ("MonitorOffMinutes", "10".to_string()),
                ("SleepMinutes", "300".to_string()),
                ("HibernateMinutes", "0".to_string()),
                ("ScreenSaver", "keep".to_string()),
            ]
        );
        let (_, _, calls) = run(
            "power",
            &sys(
                (
                    1,
                    vec![
                        "電源とスクリーンセーバー (電源につないだとき。ホストの値の [power])"
                            .into(),
                        "⚠️ 電源の設定がホストの値と違う → Set-Power で揃える ⚠️".into(),
                    ],
                ),
                (0, vec![]),
            ),
            APPLY,
        );
        assert_eq!(calls.len(), 2);
        for c in &calls {
            assert!(
                c.contains("Set-Power.ps1' -MonitorOffMinutes '120' -SleepMinutes '300' -HibernateMinutes '0' -ScreenSaver 'off'"),
                "{c}"
            );
        }
        assert_eq!(ends(&calls), vec!["-Check", ""]);
    }

    /// tailscale-unattended: ホストの値の [tailscale] unattended (書かなければ true、false を明示したときだけ unset) を -Unattended always・unset にして、
    /// -Check にも揃える流れにも渡す。道具の switch は windowsTailscale (Tailscale を入れる手順 tailscale と同じ) で、order は入れる手順 (96) の後の 98。
    /// 書く・外す締めの行はどちらも「→ Set-TailscaleUnattended で揃える」を含むので、apply は ps1 を流し直す (UAC を先に知らせる)。dotfiles が書いていない値は揃えずに知らせる
    #[test]
    fn tailscale_unattended_passes_the_host_value_and_follows_the_closing_lines() {
        let groups = Groups::embedded().unwrap();
        let default = HostValues::missing(Path::new("h.toml"), groups.clone());
        assert_eq!(
            tailscale_unattended_params(&default),
            vec![("Unattended", "always".to_string())]
        );
        let on = crate::host::parse(
            "[tools]\nwindowsTailscale = true\n[tailscale]\nunattended = true\n",
            Path::new("h.toml"),
            groups.clone(),
        )
        .unwrap();
        assert_eq!(
            tailscale_unattended_params(&on),
            vec![("Unattended", "always".to_string())]
        );
        let off = crate::host::parse(
            "[tools]\nwindowsTailscale = true\n[tailscale]\nunattended = false\n",
            Path::new("h.toml"),
            groups.clone(),
        )
        .unwrap();
        assert_eq!(
            tailscale_unattended_params(&off),
            vec![("Unattended", "unset".to_string())]
        );
        // グループ all でも既定は always、unattended = false を明示すれば unset
        let all =
            crate::host::parse("group = \"all\"\n", Path::new("h.toml"), groups.clone()).unwrap();
        assert_eq!(
            tailscale_unattended_params(&all),
            vec![("Unattended", "always".to_string())]
        );
        let all_off = crate::host::parse(
            "group = \"all\"\n[tailscale]\nunattended = false\n",
            Path::new("h.toml"),
            groups,
        )
        .unwrap();
        assert_eq!(
            tailscale_unattended_params(&all_off),
            vec![("Unattended", "unset".to_string())]
        );

        let s = spec("tailscale-unattended");
        assert_eq!(s.gate, Gate::Tool("windowsTailscale"));
        assert!(s.uac);
        assert!(!s.reboot);
        assert_eq!(s.order, 98);
        assert_eq!(s.script, "win/tailscale/Set-TailscaleUnattended.ps1");
        assert!(!s.sync_notice.is_empty());

        // 締めの行は ps1 の字 (書く・外す・dotfiles が書いていない値)
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let text = std::fs::read_to_string(repo.join(s.script)).unwrap();
        let write = "⚠️ Tailscale の無人運転のポリシーが無い → Set-TailscaleUnattended で揃える (UAC の確認が出る) ⚠️";
        let remove = "⚠️ dotfiles が書いた Tailscale の無人運転のポリシーが残っている (ホストの値は書かない) → Set-TailscaleUnattended で揃える (-Unattended unset で外す。UAC の確認が出る) ⚠️";
        assert!(text.contains(write));
        assert!(text.contains(remove));
        assert!(text.contains(
            "\"⚠️ Tailscale の無人運転のポリシーに、dotfiles が書いていない値 ($(Format-TailscaleUnattendedValue -Value $Value -Kind $Kind)) がある → ※ の手順で直す ⚠️\""
        ));
        let header = "Tailscale の無人運転のポリシー (HKLM\\SOFTWARE\\Policies\\Tailscale の UnattendedMode。書く・外すときは UAC の確認が出る)";
        assert!(text.contains(header));
        // 渡す値 (always・unset) は、ps1 の -Unattended が受ける値
        assert!(text.contains("[ValidateSet('always', 'unset')][string]$Unattended"));

        for line in [write, remove] {
            let drift = (1, vec![header.to_string(), line.to_string()]);
            let (o, _, calls) = run(
                "tailscale-unattended",
                &sys(drift.clone(), (0, vec![])),
                Mode::Check,
            );
            assert_eq!(
                o,
                vec![Outcome::new(
                    Kind::Fix,
                    "ホストの値の [tailscale] unattended と違う → apply で揃える (Set-TailscaleUnattended.ps1)"
                )],
                "{line}"
            );
            assert_eq!(ends(&calls), vec!["-Check"]);

            let (o, out, calls) = run("tailscale-unattended", &sys(drift, (0, vec![])), APPLY);
            assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")], "{line}");
            assert_eq!(ends(&calls), vec!["-Check", ""]);
            // 書かないホスト (既定 true) の値を、-Check にも揃える流れにも渡す
            for c in &calls {
                assert!(
                    c.contains("Set-TailscaleUnattended.ps1' -Unattended 'always'"),
                    "{c}"
                );
            }
            assert!(out.contains("UAC の確認が出ることがあります"), "{out}");
            assert!(out.contains(s.sync_notice), "{out}");
        }

        // dotfiles が書いていない値: 揃えずに、ps1 の締めの行のわけと ※ の行を出す (apply も -Check だけ)
        let held = (
            1,
            vec![
                header.to_string(),
                "⚠️ Tailscale の無人運転のポリシーに、dotfiles が書いていない値 (never) がある → ※ の手順で直す ⚠️".to_string(),
                "※ [段 3: 人] 組織の管理なら管理者に聞く".to_string(),
            ],
        );
        let (o, _, calls) = run("tailscale-unattended", &sys(held, (0, vec![])), APPLY);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Manual);
        assert_eq!(
            o[0].text,
            "Tailscale の無人運転のポリシーに、dotfiles が書いていない値 (never) がある → ※ の手順で直す (runner は揃えない)"
        );
        assert_eq!(o[0].notes, vec!["[段 3: 人] 組織の管理なら管理者に聞く"]);
        assert_eq!(ends(&calls), vec!["-Check"]);

        // 揃えた後に ※ (Tailscale がまだ無人運転になっていない) が残れば、それを添えた ⚠ の行を足す
        let after = (
            0,
            vec![
                "※ [段 3: 人] ポリシーは書いたが、Tailscale はまだ無人運転になっていない"
                    .to_string(),
            ],
        );
        let (o, _, _) = run(
            "tailscale-unattended",
            &sys((1, vec![header.to_string(), write.to_string()]), after),
            APPLY,
        );
        assert_eq!(
            o,
            vec![
                Outcome::new(Kind::Ok, "揃えた"),
                Outcome::new(Kind::Manual, "揃えたが、※ の手順ですることが残っている")
                    .note("[段 3: 人] ポリシーは書いたが、Tailscale はまだ無人運転になっていない"),
            ]
        );
    }

    /// privacy-user・privacy-machine: 1 つの ps1 に -Scope User・-Scope Machine を渡す 2 つの手順 (同じ switch)。UAC を先に知らせるのは PC 全体の
    /// 値だけ。組織の管理で決まっていて揃えられないものだけなら、揃えにいかずに ※ の行を添えて知らせる
    #[test]
    fn privacy_splits_the_user_and_machine_values() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let text = std::fs::read_to_string(repo.join(PRIVACY)).unwrap();
        for (id, scope, uac) in [
            ("privacy-user", "User", false),
            ("privacy-machine", "Machine", true),
        ] {
            let s = spec(id);
            assert_eq!(s.gate, Gate::Tool("windowsPrivacy"), "{id}");
            assert_eq!(s.script, PRIVACY, "{id}");
            assert_eq!(s.params, &[("Scope", scope)], "{id}");
            assert_eq!(s.command, format!("Set-Privacy -Scope {scope}"), "{id}");
            assert_eq!(s.uac, uac, "{id}");
            assert!(s.host_params.is_none(), "{id}");
            // ps1 の手で打つ形 (Get-PrivacyCommand) と同じ字
            assert!(text.contains(&format!("'{}'", s.command)), "{id}");
            let fixable = (
                1,
                vec![
                    format!("{}。共有しない側に揃える)", s.header),
                    format!(
                        "⚠️ プライバシーの設定に、共有する側のものがある → {} で揃える ⚠️",
                        s.command
                    ),
                ],
            );
            let (o, out, calls) = run(id, &sys(fixable, (0, vec![])), APPLY);
            assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")], "{id}");
            assert_eq!(ends(&calls), vec!["-Check", ""], "{id}");
            for c in &calls {
                assert!(
                    c.contains(&format!("Set-Privacy.ps1' -Scope '{scope}'")),
                    "{c}"
                );
            }
            assert_eq!(out.contains("UAC の確認が出ることがあります"), uac, "{out}");
        }
        // 組織の管理が共有する側に決めたものだけ: 揃えにいかず、※ の行を添えて知らせる (ps1 の締めの行の字)
        let line = "⚠️ プライバシーの設定に、ここでは揃えられないものがある → ※ の手順で直す ⚠️";
        assert!(text.contains(line));
        let manual = (
            1,
            vec![
                "プライバシーの設定 (PC 全体。共有しない側に揃える。書くときは UAC の確認が出る)".to_string(),
                "⚠ デバイスの検索 : 組織の管理で共有する側に決まっている (runner は書かない)".to_string(),
                line.to_string(),
                "※ デバイスの検索は、組織の管理 (グループ ポリシーか MDM: …) が共有する側に決めている (runner は書かない)。外せるなら管理者に聞く".to_string(),
            ],
        );
        for mode in [Mode::Check, DRY, APPLY] {
            let (o, _, calls) = run("privacy-machine", &sys(manual.clone(), (0, vec![])), mode);
            assert_eq!(o.len(), 1, "{mode:?}");
            assert_eq!(o[0].kind, Kind::Manual, "{mode:?}");
            // 行には ps1 の締めの行のわけを出す
            assert_eq!(
                o[0].text,
                "プライバシーの設定に、ここでは揃えられないものがある → ※ の手順で直す (runner は揃えない)"
            );
            assert!(
                o[0].notes[0].starts_with("デバイスの検索は、組織の管理"),
                "{:?}",
                o[0].notes
            );
            assert_eq!(ends(&calls), vec!["-Check"], "{mode:?}");
        }
        // 揃えた後にも組織の管理で揃えられないものが残れば、揃えた行に加えて ※ の行を添えた manual の行を出す
        let fixable = (
            1,
            vec![
                "プライバシーの設定 (PC 全体。共有しない側に揃える。書くときは UAC の確認が出る)".to_string(),
                "⚠️ PC 全体のプライバシーの設定に、共有する側のものがある → Set-Privacy -Scope Machine で揃える (UAC の確認が出る) ⚠️".to_string(),
            ],
        );
        let after = (
            0,
            vec![
                "※ デバイスの検索は、組織の管理 (…) が共有する側に決めている (runner は書かない)。外せるなら管理者に聞く".to_string(),
                "揃えた".to_string(),
            ],
        );
        let (o, _, _) = run("privacy-machine", &sys(fixable, after), APPLY);
        assert_eq!(o.len(), 2);
        assert_eq!(o[0], Outcome::new(Kind::Ok, "揃えた"));
        assert_eq!(o[1].kind, Kind::Manual);
        assert_eq!(o[1].text, "揃えたが、※ の手順ですることが残っている");
        assert_eq!(
            o[1].notes,
            vec![
                "デバイスの検索は、組織の管理 (…) が共有する側に決めている (runner は書かない)。外せるなら管理者に聞く"
            ]
        );
    }

    /// privacy-machine: 位置情報サービスのトグルは書かない (書いても Windows が戻す)。on なら、どのモードでも「揃えた」と出さずに、
    /// ※ の手順 (「設定」の画面で切る) を添えた ⚠ の行を出す
    #[test]
    fn privacy_location_toggle_is_left_to_the_settings_screen() {
        let header =
            "プライバシーの設定 (PC 全体。共有しない側に揃える。書くときは UAC の確認が出る)";
        let note = "[段 2: 画面] 位置情報サービスのトグルは、「設定」→「プライバシーとセキュリティ」→「位置情報」で「位置情報サービス」をオフにし、確認の窓で「オフにする」を押す (runner がアプリへの許可を止めた後は、「プライバシーとセキュリティ」の一覧の「位置情報」の行とホームの「推奨の設定」が、トグルがオンでも「オフ」と出る。一覧に「オフ」と出ていても、位置情報の画面のトグルを見る。runner はトグルを直さない。値を書いても Windows が戻す)";
        let row = "⚠ 位置情報 (位置情報サービスのトグル) : on → 「設定」の画面で off にする (runner は書かない)";
        // トグルだけが on: ps1 を流さずに ⚠ の行 (行のわけは ps1 の締めの行の → の前)
        let only = (
            1,
            vec![
                header.to_string(),
                row.to_string(),
                "⚠️ 位置情報 (位置情報サービスのトグル)は、「設定」の画面でだけ off にできる → ※ の手順で直す ⚠️".to_string(),
                format!("※ {note}"),
            ],
        );
        for mode in [Mode::Check, DRY, APPLY] {
            let (o, _, calls) = run("privacy-machine", &sys(only.clone(), (0, vec![])), mode);
            assert_eq!(
                o,
                vec![
                    Outcome::new(
                        Kind::Manual,
                        "位置情報 (位置情報サービスのトグル)は、「設定」の画面でだけ off にできる → ※ の手順で直す (runner は揃えない)"
                    )
                    .note(note)
                ],
                "{mode:?}"
            );
            assert_eq!(ends(&calls), vec!["-Check"], "{mode:?}");
        }
        // ほかの値の差もある: check・dry-run は揃える行とトグルの ⚠ の行、apply は揃えた行とトグルの ⚠ の行
        let both = (
            1,
            vec![
                header.to_string(),
                "⚠ 位置情報 (位置情報サービス) : on → off にする (UAC の確認が出る)".to_string(),
                row.to_string(),
                "⚠️ PC 全体のプライバシーの設定に、共有する側のものがある → Set-Privacy -Scope Machine で揃える (UAC の確認が出る) ⚠️".to_string(),
                format!("※ {note}"),
            ],
        );
        for mode in [Mode::Check, DRY] {
            let (o, _, _) = run("privacy-machine", &sys(both.clone(), (0, vec![])), mode);
            assert_eq!(o.len(), 2, "{mode:?}");
            assert_eq!(o[0].kind, Kind::Fix, "{mode:?}");
            assert_eq!(
                o[1],
                Outcome::new(Kind::Manual, "揃えても、※ の手順ですることが残る").note(note),
                "{mode:?}"
            );
        }
        let after = (
            0,
            vec![
                row.to_string(),
                format!("※ {note}"),
                "書ける値は揃えた (※ の手順ですることが残っている)".to_string(),
            ],
        );
        let (o, _, calls) = run("privacy-machine", &sys(both, after), APPLY);
        assert_eq!(
            o,
            vec![
                Outcome::new(Kind::Ok, "揃えた"),
                Outcome::new(Kind::Manual, "揃えたが、※ の手順ですることが残っている").note(note),
            ]
        );
        assert_eq!(ends(&calls), vec!["-Check", ""]);
    }

    /// alt-tab: どのホストでも (Gate::Always・UAC なし) 揃え、適用後はエクスプローラー再起動等の案内を ※ で添える。
    /// 組織の管理で決まっていて書けないときは揃えにいかず ※ の手順で知らせる
    #[test]
    fn alt_tab_syncs_and_respects_policy() {
        let s = spec("alt-tab");
        assert_eq!(s.gate, Gate::Always);
        assert!(!s.uac);
        assert!(!s.reboot);
        assert_eq!(s.order, 99);

        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let text = std::fs::read_to_string(repo.join(s.script)).unwrap();
        let header = "Alt+Tab の設定 (Edge のタブを表示しない)";
        let sync_line =
            "⚠️ Alt+Tab に Edge のタブが表示される設定になっている → Set-AltTab で揃える ⚠️";
        let manual_line = "⚠️ Alt+Tab の設定は組織の管理で決まっている → ※ の手順で直す ⚠️";
        let apply_note = "[段 3: 人] 今のサインイン中にすぐ効かせるなら、タスク マネージャーでエクスプローラーを再起動するか、サインアウトしてサインインし直す (スクリプトも runner もエクスプローラーを終了しない)";
        assert!(text.contains(header));
        assert!(text.contains(sync_line));
        assert!(text.contains(manual_line));
        assert!(text.contains(&format!("※ {apply_note}")));

        let drift = (1, vec![header.to_string(), sync_line.to_string()]);
        let (o, _, calls) = run("alt-tab", &sys(drift.clone(), (0, vec![])), Mode::Check);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Fix,
                "Edge のタブが表示される設定になっている → apply で揃える (Set-AltTab.ps1)"
            )]
        );
        assert_eq!(ends(&calls), vec!["-Check"]);

        let after = (0, vec![format!("※ {apply_note}"), "揃えた".to_string()]);
        let (o, out, calls) = run("alt-tab", &sys(drift, after), APPLY);
        assert_eq!(
            o,
            vec![
                Outcome::new(Kind::Ok, "揃えた"),
                Outcome::new(Kind::Manual, "揃えたが、※ の手順ですることが残っている")
                    .note(apply_note),
            ]
        );
        assert_eq!(ends(&calls), vec!["-Check", ""]);
        assert!(!out.contains("UAC の確認が出ることがあります"), "{out}");
        assert!(out.contains(s.sync_notice), "{out}");

        let policy = (
            1,
            vec![
                header.to_string(),
                manual_line.to_string(),
                "※ [段 3: 人] Alt+Tab のタブ表示は、組織の管理 (グループ ポリシーまたは MDM: HKCU:\\Software\\Policies\\Microsoft\\Windows\\Explorer\\MultiTaskingAltTabFilter = 2) で決まっている (runner は書かない)。外せるなら管理者に聞く".to_string(),
            ],
        );
        for mode in [Mode::Check, DRY, APPLY] {
            let (o, _, calls) = run("alt-tab", &sys(policy.clone(), (0, vec![])), mode);
            assert_eq!(o.len(), 1, "{mode:?}");
            assert_eq!(o[0].kind, Kind::Manual, "{mode:?}");
            assert_eq!(
                o[0].text,
                "Alt+Tab の設定は組織の管理で決まっている → ※ の手順で直す (runner は揃えない)"
            );
            assert_eq!(ends(&calls), vec!["-Check"], "{mode:?}");
        }
    }
}
