//! `win/*/Install-*.ps1` を `-Check` してから入れる・揃える手順 (order 95〜97。winget は 6、ask-reason は 49、op-reason は 90)。Windows にしか無い手順のほかは、もとは WSL の script (今は無い)
//! を写したもの。
//!
//! clone の中の ps1 を、PATH の pwsh (無ければ Windows PowerShell) の `-Command` で呼ぶ。出力は UTF-8 にしてから流し (捕まえると
//! PowerShell は端末の code page で書くため)、`$LASTEXITCODE` を 2 にしておく (ps1 が exit まで届かずに終わったとき、中の winget の 0 を
//! 返さないため)。どちらも WSL の wrapper の `pwsh_command` と同じ。
//!
//! 判断は手順ごとに WSL の wrapper と同じ (`SPECS` の表。dotfiles-private の docs/adr/060_win_runner_core_* の spec §6):
//!
//! - 0: 揃っている
//! - 3 (入っていない): `-IfMissing` で入れる (google-ime-install・tailscale は、固定した版が winget に無ければ打たずに知らせる。sshd は
//!   入れられないとき (OpenSSH が無いなど) は ps1 が 1 を返す。op-reason・ask-reason・link-picker は ps1 が `-IfMissing` を持たないので引数なし)
//! - 1 (揃っていない): 手順の `Policy` で、揃える (引数なし・`-IfMissing`)・知らせるだけ (※ の手順)。op-reason・ask-reason・link-picker は締めの
//!   行を見ずに引数なしで入れ替える (動いている op-reason.exe・ask-reason.exe・link-picker.exe があれば、ps1 が何も変えずに止まる)。claude-desktop は Policy より先に、ps1 も runner も直さない
//!   もの (`leftover`) の印を見て、締めの行が人の切り替える設定 (`alerts`) だけなら揃っている扱いにする (設定の行は後ろに足す)
//! - 出力に状態の表の見出しが無い・ほかの終了コード: ps1 が動いていない (確かめられなかった)
//!
//! sshd は、ps1 を流す前に鍵の写し (`sshd_keys`。ホストの値の `[sshd] authorizedKeys`) と、ユーザーと送り元の
//! 写し (`sshd_allow`。ホストの値の `[sshd] allowUsers`・`allowFrom`) と、tailnet から開けるポートの写し (`sshd_ports`。ホストの値の
//! `[sshd.tailnetTcpPorts]`) を置く。
//!
//! Windows にしか無い手順 (winget・ask-reason・link-picker・t3-code・claude-desktop・ghq・fzf・starship・mise・codex・agy・thorium・orca・glab・aws-cli・gcloud・mupdf・chrome・1password) は WSL の wrapper を持たなかったので、判断は同じ型の Policy で
//! 決め、ps1 の締めの行の文言と出力の印は試験が ps1 の字と突き合わせる。winget の portable の道具 (ntn・ghq・fzf・starship・mise) の ps1 は、
//! 締めの行と見張りの行を
//! 共通の枠 (`win/winget/WingetPortable.ps1`) が組むので、試験は枠の字に道具の表の値を入れてから突き合わせる。枠は、昇格した会話 (winget 1.30 以降) では
//! winget を打たずに止まり、入っていなくても 1 を返す (締めの行は「→ ※ の手順で直す」だけ)。その印 ([`elevated_fix!`]) で直し方を出す
//! (dotfiles-private の docs/adr/122_win_winget_portable_frame_*)。
//!
//! ps1 の締めの行の文言 (「→ Install-Ntn で揃える」など) を変えるときは、ここも直す (WSL の wrapper と同じ約束)。

use super::prompt_notice::{self, Ask, Decision, Prompt};
use super::{
    ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, WingetNeeds, changed_unless_same,
    skip_if_no_action,
};
use crate::cache::WINGET_CACHE_ENV;
use crate::context::Ctx;
use crate::host::HostValues;
use crate::process::{CommandSpec, Exit, RunResult, strip_ansi};
use crate::report::Kind;
use std::path::PathBuf;
use std::time::Duration;

/// 出力に状態の表の見出しがあるかの見方。
#[derive(Clone, Copy, Debug)]
pub enum Header {
    /// どこかの行がこれを含む
    Contains(&'static str),
    /// どこかの行がこれで始まる
    LineStartsWith(&'static str),
}

impl Header {
    fn found(self, lines: &[String]) -> bool {
        match self {
            Header::Contains(s) => lines.iter().any(|l| l.contains(s)),
            Header::LineStartsWith(s) => lines.iter().any(|l| l.starts_with(s)),
        }
    }
}

/// 1 (揃っていない) のときの扱い (`Replace` は、3 (入っていない) のときに `-IfMissing` を付けないことも決める)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// 知らせるだけ (※ の手順。入れ替えは人が決める)
    Warn,
    /// 締めの行が「→ <command> で揃える」なら引数なしで揃える。「→ ※ の手順で直す」だけ (PATH のずれ) なら知らせるだけ
    Sync,
    /// `-IfMissing` で揃える (herdr-app。入れる・上げる・フィードを書く。下げはしない)
    IfMissing,
    /// 締めの行を見ずに引数なしで揃え、3 (入っていない) も引数なしで入れる (op-reason。ps1 は `-IfMissing` を持たない。WSL の wrapper は
    /// 状態の表の見出しがあれば 1 も 3 も引数なしで流す。動いている op-reason.exe があれば ps1 が何も変えずに止まる)
    Replace,
}

/// ps1 の手順の表の 1 行。
///
/// 新しい `Ps1Spec` を追加するときは、必ず `impl Step for Ps1Step` の:
/// - `winget_needs()` (一括キャッシュ・セマフォ制御対象か)
/// - `apply_after_steps()` (`winget_needs` が非空なら `"winget"` を含める。他手順が入れる・揃えるもので `-Check` の答えが変わるなら、それも列挙)
/// - `apply_decision()` (`Check` が `Ok`/`Info`/`Manual` のときに `Apply` が独自副作用を持たないか)
///
/// を確認すること (`steps::tests::ps1_and_ensure_winget_needs_match_apply_after_steps` で整合を検証する)。
#[derive(Clone, Copy, Debug)]
pub struct Ps1Spec {
    pub id: &'static str,
    pub order: u16,
    pub title: &'static str,
    pub gate: Gate,
    /// repo からの ps1 のパス (`/` 区切り)
    pub script: &'static str,
    /// PowerShell の関数の名前 (`win/powershell/dotfiles.ps1`。締めの行と直し方に出る)
    pub command: &'static str,
    /// 確かめるもの (「Windows の ntn」)
    pub subject: &'static str,
    /// 入れるもの (「ntn (winget の Notion.ntn)」)
    pub package: &'static str,
    pub header: Header,
    pub check_secs: u64,
    pub install_secs: u64,
    pub policy: Policy,
    /// 入れるときに UAC の確認が出る (先に知らせ、時間切れなら UAC の見込みを添える)
    pub uac: bool,
    /// 揃っているときの 1 行
    pub ok_text: &'static str,
    /// 入れた後に添える行
    pub installed: &'static [&'static str],
    /// 揃えた後に添える行
    pub synced: &'static [&'static str],
    /// runner が揃えないとき (知らせるだけ) の直し方
    pub manual_fix: &'static [&'static str],
    /// 揃えられなかったときの直し方 (Sync・IfMissing)
    pub sync_fix: &'static [&'static str],
    /// `-ReleasesFile` に渡す、固定した版と sha256 のファイル (repo からのパス。`/` 区切り)。runner は clone のものを渡す (人が打つ ps1 は、
    /// manifest が隣に配った写しを読む)。None なら渡さない
    pub releases_file: Option<&'static str>,
    /// `-SshRelay` に、ホストの値の SSH の中継 (道具の switch opReasonSshRelay と `[opReason] sshRelayMode`) のモードを渡す。off なら
    /// `off` (残った task を止めて消す)。-Check にも揃える流れにも渡す (op-reason。WSL の script は渡さない)
    pub ssh_relay: bool,
    /// sshd の鍵の写し (`sshd_keys`)・ユーザーと送り元の写し (`sshd_allow`)・tailnet から開けるポートの写し (`sshd_ports`) を、ps1 を流す前に
    /// 揃える (Install-Sshd.ps1 は鍵・ユーザーと送り元・開けるポートの直し方を、TOML の値と dotfiles apply で案内する)。sshd だけ
    pub sshd_keys: bool,
    /// 1Password の SSH agent の鍵を確かめる手順か (openssh)。道具の switch `onePassword` が off のホストでは、ps1 に `-NoOnePassword` を渡し
    /// (-Check にも入れる・揃える流れにも。ps1 は `ssh-add -l` の行と 1Password の案内を出さない)、手で打つ直し方のコマンドにも添える。入れた後に
    /// 添える 1Password の行 ([`ONE_PASSWORD_INSTALLED`]) は、on のホストでだけ出す
    pub one_password: bool,
    /// ホストの値の `[linkPicker]` (導入方式と MSI の任意の部品) を、`-Method 'zip'`・`-DesktopShortcut`・`-UserPath` で渡す (既定の msi と、
    /// 足さない部品は渡さない)。-Check にも揃える流れにも、手で打つ -Check の案内と直し方のコマンドにも渡す
    pub link_picker: bool,
    /// ホストの値の `[pjpd]` (導入方式と `.json` ディスパッチャの登録) を、`-Method 'zip'`・`-JsonDispatcher $false` で渡す (既定の msi と
    /// `jsonDispatcher = true` は渡さない)。-Check にも揃える流れにも、手で打つ -Check の案内と直し方のコマンドにも渡す
    pub pjpd: bool,
    /// 3 でも、出力にこれがあれば入れられないので打たない (google-ime-install の「固定した版が winget に無い」)
    pub missing_blocked: Option<&'static str>,
    /// 出力の印ごとの直し方 (上から見て最初に当たったもの)。当たれば `manual_fix`・`sync_fix` の代わりに出す (google-ime-install の
    /// 「下げない」「winget に無い」「比べられない」。揃えるコマンドを打っても直らないとき)
    pub output_fixes: &'static [(&'static str, &'static str)],
    /// 入れる前に出す 1 行 (WSL の wrapper の字にするとき。無ければ「Windows に <package> が入っていないので、固定した版を入れます
    /// (<ps1><引数>。<秒> 秒まで待ちます)。」)
    pub install_notice: Option<&'static str>,
    /// 揃える前に出す 1 行 (同じく。無ければ「<subject> が固定した版と揃っていないので、揃えます (<ps1><引数>。<秒> 秒まで待ちます)。」)
    pub sync_notice: Option<&'static str>,
    /// `-Check` が時間切れのときに添える見込み (無ければ「winget の応答が止まっているかもしれない」)
    pub check_hang: Option<&'static str>,
    /// ps1 も runner も直さず、残っている間は揃わないもの (claude-desktop の旧来の exe の Claude)。ps1 は、それが残っているとき締めの行に
    /// `mark` を書いて 1 を返す (入っていなくても 3 にしない。入れられないので)。check も apply も、その 1 を「固定した版と揃っていない」の
    /// 代わりにこの行にし、何も打たない (人が外すまで知らせる)
    pub leftover: Option<Marked>,
    /// `-Check` の出力にあれば、知らせるだけの行 (·。終了コードに数えない) を足す印 (claude-desktop の仮想マシン プラットフォームが off・
    /// システムトレイとスタートアップ時に実行が読めない)。ps1 が動いて状態の表が出たときだけ見る (check・dry-run・apply のどれでも)
    pub notices: &'static [Marked],
    /// ps1 も runner も直さない、人が切り替える設定 (claude-desktop のシステムトレイ・スタートアップ時に実行が on)。ps1 は当たっているとき、
    /// 締めの行 (⚠️ で始まる行) に `mark` を書き、版が揃っていても 1 を返す。状態の表が出たとき、当たった印ごとに直すことがある行 (⚠。
    /// `Kind::Manual`) を足す (check・dry-run・apply のどれでも。何も打たない)。1 の締めの行がどれもこの印のものなら、版は揃っている扱い
    /// (入れた後の 1 も入った扱い)
    pub alerts: &'static [Marked],
}

/// ps1 の出力の印と、それが当たったときに締めの表へ出す行。
#[derive(Clone, Copy, Debug)]
pub struct Marked {
    /// 出力のどこかの行がこれを含めば当たり
    pub mark: &'static str,
    /// 行の文
    pub text: &'static str,
    /// 行の下に出す ※ の行
    pub notes: &'static [&'static str],
}

impl Marked {
    fn found(&self, lines: &[String]) -> bool {
        lines.iter().any(|l| l.contains(self.mark))
    }

    fn outcome(&self, kind: Kind) -> Outcome {
        self.notes
            .iter()
            .fold(Outcome::new(kind, self.text), |o, n| o.note(*n))
    }
}

/// SSH の中継を渡す手順 (`ssh_relay`。op-reason) で、版は揃っていて中継だけが違うときの ps1 の締めの行と、そのときの字
const RELAY_ONLY_MARK: &str = "⚠️ SSH の中継が揃っていない";
const RELAY_PENDING: &str = "SSH の中継が揃っていない";
const RELAY_NOTICE: &str = "Windows の op-reason の SSH の中継 (op-reason の task) が揃っていないので、揃えます (Install-OpReason.ps1)。";
const RELAY_SYNCED: &str = "Windows の op-reason の SSH の中継を揃えました。";

/// Install-Sshd.ps1 の締めの行「鍵の写しに読めない行がある」と、その直し方 (runner は TOML の読めない値を読む時点で止め、apply は -Check の
/// 前に写しを置き直すので、出るのは写しを手で書き換えた後の check)
const SSHD_BAD_KEYS: &str = "鍵の写しに読めない行がある";
const SSHD_BAD_KEYS_FIX: &str = "鍵の写し (%LOCALAPPDATA%\\dotfiles\\sshd\\authorized_keys) を手で書き換えていれば、dotfiles apply でホストの値 (dotfiles-private の win/hosts/<ユーザー>@<PC>.toml) の [sshd] authorizedKeys どおりに置き直す";

pub(super) const UAC_LEFT: &str = "[段 3: 人] Windows のデスクトップに UAC の確認が残っていれば、先に押すか閉じてから流し直す (残ったまま流し直すと、別のインストールが進行中 (1618) で落ちる)";

/// 1Password の鍵を確かめる手順 (`one_password`) で、入れた後に 1Password を使うホスト (道具の switch onePassword が on) にだけ添える行
pub const ONE_PASSWORD_INSTALLED: &str = "1Password の鍵は、1Password の SSH agent を有効にしてから PowerShell の Install-OpenSSH -Check で確かめる";

/// claude-desktop の、Claude の設定 > デスクトップアプリ の 2 つの切り替え (システムトレイ・スタートアップ時に実行) の行に添える、
/// 設定の開き方 (Windows 11 の VM で確かめた)。設定の窓は前に開いていた節で開くので、左の一覧で選ぶ一手が要る
const CLAUDE_DESKTOP_SETTINGS_HOW: &str = "[段 2: 画面] Claude の設定は、Claude の窓の ☰ → ファイル → 設定 (Ctrl+カンマ) で開き、左の一覧で「デスクトップアプリ」を選ぶ (設定の窓は前に開いていた節で開く)";

/// 1Password を使わないホストで、ps1 に渡す引数と、手で打つ直し方のコマンドに添える字
const NO_ONE_PASSWORD: &str = " -NoOnePassword";

/// winget の portable の道具 (共通の枠 `win/winget/WingetPortable.ps1`) が、昇格した会話で winget を打たずに止めたときの出力の印と直し方
/// (`output_fixes` の 1 組)。winget 1.30 は、昇格した会話から user スコープの portable を入れる・外すのを `0x8A15007D` で断る。`$name` は道具の表の
/// Name (印の字)、`$id` は手順の id
macro_rules! elevated_fix {
    ($name:literal, $id:literal) => {
        (
            concat!("昇格した PowerShell では winget が ", $name, " を入れない"),
            concat!(
                "winget 1.30 は、昇格した会話 (UAC で昇格した PowerShell・管理者として実行した端末) から user スコープの portable を入れる・外すのを断る。",
                "昇格していない PowerShell (デスクトップの普通の端末) で dotfiles apply --steps ",
                $id,
                " を流し直す (win/README.md の「winget の portable の道具」)"
            ),
        )
    };
}

pub const SPECS: &[Ps1Spec] = &[
    // winget 自身 (アプリ インストーラー。Windows にしか無い手順。WSL の setup には無い)。dotfiles の Windows の道具は winget 1.30 以降を前提に
    // するので (portable の入れ方が 1.30 で変わった。dotfiles-private の docs/adr/120_codex_cli_without_uac_*)、どのホストでも、winget を使う
    // ほかの手順より先 (order 6。bootstrap の次) に、固定した版以上に揃える。GitHub の microsoft/winget-cli の Release の msixbundle と依存を
    // 固定した sha256 で確かめ、Add-AppxPackage でこのユーザーに入れる (UAC は出ない。下げない。dotfiles-private の docs/adr/121_win_winget_pin_*)
    Ps1Spec {
        id: "winget",
        order: 6,
        title: "winget (アプリ インストーラー) を固定した版以上に揃える (GitHub の Release から。下げない)",
        gate: Gate::Always,
        script: "win/winget/Install-WinGet.ps1",
        command: "Install-WinGet",
        subject: "Windows の winget",
        package: "winget (アプリ インストーラー。GitHub の microsoft/winget-cli の Release)",
        header: Header::Contains("winget (アプリ インストーラー"),
        check_secs: 60,
        // msixbundle (約 220 MB) と依存の zip (約 100 MB) を落とす
        install_secs: 1800,
        policy: Policy::Sync,
        uac: false,
        ok_text: "Windows の winget は、dotfiles で固定した版以上です。",
        installed: &[
            "Windows に winget を入れました (固定した版)。新しい PowerShell から winget と打てます。",
        ],
        synced: &["Windows の winget を固定した版に上げました。"],
        manual_fix: &["上の ※ の行の手順で直す (win/README.md の「winget」)"],
        sync_fix: &[
            "揃えるには PowerShell で Install-WinGet を打つか、dotfiles apply --steps winget を流し直す (github.com に出られるかを確かめる。動いている winget は終わる)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[(
            "winget を入れられない",
            "この PC には dotfiles の手 (GitHub の Release) で winget を入れられない。上の ※ の行の手順で直してから dotfiles apply --steps winget を流し直す (win/README.md の「winget」)",
        )],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    Ps1Spec {
        id: "google-ime-install",
        order: 95,
        title: "Google 日本語入力を固定した版で入れる (ずれていても上げない)",
        gate: Gate::Always,
        script: "win/google-japanese-input/Install-GoogleJapaneseInput.ps1",
        command: "Install-GoogleJapaneseInput",
        subject: "Windows の Google 日本語入力",
        package: "Google 日本語入力 (winget の Google.JapaneseIME)",
        header: Header::Contains("Google.JapaneseIME"),
        check_secs: 120,
        install_secs: 600,
        policy: Policy::Warn,
        uac: true,
        ok_text: "Windows の Google 日本語入力は、dotfiles で固定した版に揃っています。",
        installed: &[
            "設定を置く手順 (google-ime) が「まだ使われていません」と出したら、Google 日本語入力で一度何か打ってから流し直す",
        ],
        synced: &[],
        manual_fix: &[
            "揃えるには PowerShell で Install-GoogleJapaneseInput を打つ (入れる・上げるときは Windows に UAC の確認が出る。上げる前に、日本語入力を使っているアプリをできるだけ閉じる。runner は上げない: 入れ替えるとアプリや Windows の再起動が要ることがある)",
        ],
        sync_fix: &[
            "入れるには PowerShell で Install-GoogleJapaneseInput を打つか、dotfiles apply --steps google-ime-install を流し直す (Windows に UAC の確認が出る)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: Some("winget show --versions に無い"),
        output_fixes: &[
            (
                "(下げない)",
                "入っている版の方が新しいので、下げはしない。上の ※ のとおり、repo の版 (Install-GoogleJapaneseInput.ps1 の -Version) を上げる",
            ),
            (
                "winget show --versions に無い",
                "固定した版が winget に無いので、入れることも上げることもできない。repo の版 (Install-GoogleJapaneseInput.ps1 の -Version) を winget show --id Google.JapaneseIME --versions にある版へ変える",
            ),
            (
                "比べられない",
                "入っている版が読めないので、揃えられない。上の ※ のとおり、PowerShell で winget list --id Google.JapaneseIME を打って入っている版を確かめる",
            ),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    Ps1Spec {
        id: "openssh",
        order: 96,
        title: "OpenSSH を固定した版で入れる (ずれていても揃えない)",
        // Windows には OpenSSH (System32) が初めから入っているので、固定した版に入れ替えるのは使うホストだけ (minimum では off)
        gate: Gate::Tool("windowsOpenssh"),
        script: "win/openssh/Install-OpenSSH.ps1",
        command: "Install-OpenSSH",
        subject: "Windows の OpenSSH",
        package: "OpenSSH (Microsoft.OpenSSH.Preview)",
        header: Header::Contains("Microsoft.OpenSSH.Preview"),
        check_secs: 120,
        install_secs: 600,
        policy: Policy::Warn,
        uac: true,
        ok_text: "Windows の OpenSSH は、dotfiles で固定した版に揃っています。",
        // 1Password の鍵の確かめ方の行は、1Password を使うホストでだけ後ろに足す (ONE_PASSWORD_INSTALLED)
        installed: &[
            "Windows の OpenSSH を入れました (固定した版。ssh-agent サービスは停止・無効、winget pin あり)。",
        ],
        synced: &[],
        manual_fix: &[
            "[段 1: コマンド] 揃えるには PowerShell で Install-OpenSSH を打つ (差があれば Windows に UAC が 1 回出る。runner は揃えない: UAC を押すまで止まり、動いている ssh も巻き込むため)",
        ],
        sync_fix: &[
            "[段 1: コマンド] 入れ直すには PowerShell で Install-OpenSSH -IfMissing を打つ (Windows に UAC が 1 回出る)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: true,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    Ps1Spec {
        id: "sshd",
        order: 96,
        title: "sshd を OpenSSH の MSI に足し、Tailscale と localhost からだけ鍵で入れる形に揃える (ずれていても揃えない)",
        gate: Gate::Tool("windowsSshd"),
        script: "win/openssh/Install-Sshd.ps1",
        command: "Install-Sshd",
        subject: "Windows の sshd",
        package: "sshd (OpenSSH Server。Microsoft.OpenSSH.Preview の MSI の Server の機能)",
        header: Header::Contains("sshd (OpenSSH Server"),
        check_secs: 120,
        install_secs: 600,
        // 揃えるには UAC の確認が要り (外から流すと押す人がいない)、sshd を起こし直すと、つないでいる SSH が切れることがある。
        // runner は WSL の wrapper と同じく、入っていないときだけ入れ、ずれは知らせるだけにする
        policy: Policy::Warn,
        uac: true,
        ok_text: "Windows の sshd は、dotfiles の形 (Tailscale と localhost からだけ、鍵でだけ入れる) に揃っています。",
        // Herdr を開いたままにする案内は ps1 の出力 (上に流れている) に入っている (重ねて出さない)
        installed: &[
            "Windows に sshd を入れて揃えました (Tailscale と localhost からだけ、鍵でだけ入れます)。",
        ],
        synced: &[],
        manual_fix: &[
            "揃えるには PowerShell で Install-Sshd を打つ (Windows に UAC の確認が 1 回出る。sshd を起こし直すと、つないでいる SSH が切れることがある。runner は揃えない)",
        ],
        // 入れかけで止まると ps1 は 1 (ずれ) を返し、-IfMissing は何もしないので、引数なしの Install-Sshd を案内する
        sync_fix: &[
            "揃えるには PowerShell で Install-Sshd を打つ (Windows に UAC の確認が 1 回出る。入れかけで止まったときも、これで続きを揃える)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: true,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        // 揃える前に人が直すこと (Install-Sshd.ps1 の締めの行の文言)。揃えるコマンドを打っても直らない
        output_fixes: &[
            (
                "OpenSSH が入っていない → 先に Install-OpenSSH",
                "sshd は dotfiles が固定した OpenSSH の MSI に足すので、先に OpenSSH を入れる (ホストの値の [tools] に windowsOpenssh = true を書いて dotfiles apply を流すか、PowerShell で Install-OpenSSH -IfMissing。Windows に UAC の確認が出る)",
            ),
            (
                "Windows の機能の OpenSSH Server が入っている",
                "二重にしないため、先に Windows の機能の OpenSSH Server を外す (管理者の PowerShell で Remove-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0)",
            ),
            (
                "AllowUsers に書けないユーザー名",
                "Windows のユーザー名を AllowUsers に書けないので、このユーザーでは dotfiles の sshd を使えない (英小文字・数字・. _ - の名前のユーザーだけ。win/README.md の「sshd」)",
            ),
            (
                "Windows Firewall が効いていないプロファイルがある",
                "拒否の規則が効かないので揃えない。管理者の PowerShell で Set-NetFirewallProfile -Profile Domain,Private,Public -Enabled True を打つ (グループ ポリシーがローカルの規則を止めている PC では、dotfiles の sshd は使えない)",
            ),
            (
                "sshd.exe はあるがサービス sshd が無い",
                "MSI の入り方が崩れている。win/README.md の「sshd を止める・外す」の手順で Server の機能を外してから、PowerShell で Install-Sshd を打つ",
            ),
            (SSHD_BAD_KEYS, SSHD_BAD_KEYS_FIX),
            // ユーザーと送り元の写しは runner だけが置く (runner は TOML の書けない値を読む時点で止め、apply は -Check の前に写しを置き直すので、
            // 出るのは写しを手で書き換えた後の check)
            (
                "ユーザーと送り元の写しに読めない値がある",
                "ユーザーと送り元の写し (%LOCALAPPDATA%\\dotfiles\\sshd\\allow.json) を手で書き換えていれば、dotfiles apply でホストの値 (dotfiles-private の win/hosts/<ユーザー>@<PC>.toml) の [sshd] allowUsers・allowFrom どおりに置き直す",
            ),
            // tailnet から開けるポートの写しも runner だけが置く (出るのは写しを手で書き換えた後の check)
            (
                "tailnet から開けるポートの写しに読めない値がある",
                "tailnet から開けるポートの写し (%LOCALAPPDATA%\\dotfiles\\sshd\\tailnet-tcp-ports.json) を手で書き換えていれば、dotfiles apply でホストの値 (dotfiles-private の win/hosts/<ユーザー>@<PC>.toml) の [sshd.tailnetTcpPorts] どおりに置き直す",
            ),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    Ps1Spec {
        id: "tailscale",
        order: 96,
        title: "Tailscale を固定した版で入れる (ずれていても上げない)",
        gate: Gate::Tool("windowsTailscale"),
        script: "win/tailscale/Install-Tailscale.ps1",
        command: "Install-Tailscale",
        subject: "Windows の Tailscale",
        package: "Tailscale (winget の Tailscale.Tailscale)",
        header: Header::Contains("Tailscale (winget の Tailscale.Tailscale"),
        check_secs: 120,
        install_secs: 600,
        // 入っている版の方が新しいとき (Tailscale の自動更新で上がった) は ps1 が 0 を返す。1 は古い・pin が無い・版が読めない
        policy: Policy::Warn,
        uac: true,
        ok_text: "Windows の Tailscale は、dotfiles で固定した版以上で入っています。",
        // tailnet へのログインは手でする、の案内は ps1 の出力 (上に流れている) に入っている (重ねて出さない)
        installed: &["Windows に Tailscale を入れました。"],
        synced: &[],
        manual_fix: &[
            "揃えるには PowerShell で Install-Tailscale を打つ (上げるときは Windows に UAC の確認が出て、上げる間 Tailscale の接続が少しの間切れる。pin を足すだけなら UAC は出ない。runner は上げない: Tailscale の自動更新を有効にしてあれば、自分で上がる)",
        ],
        sync_fix: &[
            "入れるには PowerShell で Install-Tailscale を打つか、dotfiles apply --steps tailscale を流し直す (Windows に UAC の確認が出る)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: Some("winget show --versions に無い"),
        output_fixes: &[
            (
                "winget show --versions に無い",
                "固定した版が winget に無いので、入れることも上げることもできない。repo の版 (Install-Tailscale.ps1 の -Version) を winget show --id Tailscale.Tailscale --versions にある版へ変える",
            ),
            (
                "比べられない",
                "入っている版が読めないので、揃えられない。上の ※ のとおり、PowerShell で winget list --id Tailscale.Tailscale を打って入っている版を確かめる",
            ),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // Claude Code (Anthropic のコーディング エージェントの CLI。Windows にしか無い手順。Linux・macOS は home-manager の nix/pkgs/claude-code)。道具の
    // switch windowsClaudeCode で on/off (minimum では off)。GitHub の release (anthropics/claude-code) の zip を、Linux と共通の固定した版 (clone の
    // nix/pkgs/claude-code/releases.json を -ReleasesFile で渡す) で %LOCALAPPDATA%\Programs\claude-code に入れ、版のずれも揃える (Policy::Sync)。
    // ps1 はユーザーの PATH に置き場所を足し、前に winget で入れた Claude Code (Anthropic.ClaudeCode の portable) があれば外す。UAC は出さない。
    // 昇格した会話では winget が前の Claude Code を外さないので、ps1 は外さずに 1 を返し、締めの行は「→ ※ の手順で直す」になる (winget の記録の
    // 無い残り・自動更新が止まっていない (手順 claude-env が settings.json の env に書く)・PATH で別の claude が先に引かれるも)。その行の印で直し方を出す
    Ps1Spec {
        id: "claude-code",
        order: 97,
        title: "Claude Code を固定した版 (GitHub の release の zip) に揃え、ユーザーの PATH に置く",
        gate: Gate::Tool("windowsClaudeCode"),
        script: "win/claude-code/Install-ClaudeCode.ps1",
        command: "Install-ClaudeCode",
        subject: "Windows の Claude Code",
        package: "Claude Code (GitHub の release の zip)",
        header: Header::Contains("Claude Code (GitHub の release の zip、"),
        check_secs: 120,
        // zip は約 160 MB (展開して約 330 MB の claude.exe 1 つ)。前に winget で入れたものを外すときは winget も打つ
        install_secs: 1800,
        policy: Policy::Sync,
        // 置き場所は %LOCALAPPDATA% の下で、前の winget のもの (user スコープの portable) は昇格せずに外す
        uac: false,
        ok_text: "Windows の Claude Code は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows に Claude Code を入れました (固定した版を %LOCALAPPDATA%\\Programs\\claude-code に置き、その置き場所をユーザーの PATH に足しました)。新しい PowerShell から claude と打てます (herdr-app の中の端末なら herdr-app を上げ直してから)。",
        ],
        synced: &[
            "Windows の Claude Code を揃えました (固定した版と、ユーザーの PATH の置き場所が揃っています。前に winget で入れた Claude Code があれば外しました)。",
        ],
        manual_fix: &[
            "PATH のずれ・前に winget で入れたものの残り・自動更新は、揃える手順では直らない。上の ※ の行の手順で直す (win/README.md の「Claude Code」)",
        ],
        sync_fix: &[
            "揃えるには、昇格していない PowerShell で Install-ClaudeCode を打つか、dotfiles apply --steps claude-code を流し直す (入れ替えるときは、Windows で開いている Claude Code の会話を先に閉じる)",
        ],
        releases_file: Some("nix/pkgs/claude-code/releases.json"),
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[
            (
                "昇格した PowerShell では winget が前の Claude Code (Anthropic.ClaudeCode) を外せない",
                "winget 1.30 は、昇格した会話 (UAC で昇格した PowerShell・管理者として実行した端末) から user スコープの portable を外すのを断る。昇格していない PowerShell (デスクトップの普通の端末) で dotfiles apply --steps claude-code を流し直す (win/README.md の「Claude Code」)",
            ),
            (
                "前に winget で入れた Claude Code の残りがある",
                "winget の記録の無い残り (WinGet\\Packages の Anthropic.ClaudeCode の置き場所か WinGet\\Links\\claude.exe) なので、Install-ClaudeCode は消さない。中身を見て、要らなければ消す (win/README.md の「Claude Code」)",
            ),
            (
                "Claude Code の自動更新が止まっていない",
                "dotfiles apply --steps claude-env を流す (settings.json の env に DISABLE_AUTOUPDATER=1 などを書く。止めないと Claude Code が自分を native の install と読んで上がり、%USERPROFILE%\\.local\\bin に固定した版より新しい版を入れる。win/README.md の「Claude Code」)",
            ),
            (
                "PATH で dotfiles の claude より先に別の claude が引かれる",
                "上の ※ の行の dir の claude を外す (native の installer・claude install・claude update が入れた %USERPROFILE%\\.local\\bin\\claude.exe と %USERPROFILE%\\.local\\share\\claude、npm の @anthropic-ai/claude-code) か、その dir をユーザーの PATH から外す (win/README.md の「Claude Code」)",
            ),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    Ps1Spec {
        id: "herdr-app",
        order: 97,
        title: "herdr-app と herdr-core を固定した版と取得元 (手元のフィード) に揃える",
        gate: Gate::Tool("windowsHerdr"),
        script: "win/herdr-app/Install-HerdrApp.ps1",
        command: "Install-HerdrApp",
        subject: "Windows の herdr-app",
        package: "herdr-app",
        header: Header::LineStartsWith("herdr-app ("),
        check_secs: 60,
        install_secs: 600,
        policy: Policy::IfMissing,
        uac: false,
        ok_text: "Windows の herdr-app と herdr-core は、固定した版と取得元 (手元のフィード) に揃っています。",
        installed: &["Windows に herdr-app を入れました。スタートメニューの Herdr から開けます。"],
        synced: &[
            "Windows の herdr-app を揃えました。開いている app は、閉じて開き直すと取得元の変更が効きます。",
        ],
        manual_fix: &[],
        sync_fix: &[
            "揃えるには PowerShell で Install-HerdrApp を打つか、dotfiles apply --steps herdr-app を流し直す (固定より新しい版が入っているときは下げない。上の出力を見る)",
        ],
        releases_file: Some("nix/pkgs/herdr-core/releases.json"),
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    Ps1Spec {
        id: "ntn",
        order: 97,
        title: "ntn (Notion の CLI) を固定した版に揃える",
        gate: Gate::Tool("windowsNtn"),
        script: "win/ntn/Install-Ntn.ps1",
        command: "Install-Ntn",
        subject: "Windows の ntn",
        package: "ntn (winget の Notion.ntn)",
        header: Header::Contains("ntn (winget の Notion.ntn"),
        check_secs: 120,
        install_secs: 600,
        policy: Policy::Sync,
        uac: false,
        ok_text: "Windows の ntn は、dotfiles で固定した版に揃っています。",
        installed: &["Windows の ntn を入れました (固定した版と pin が揃っています)。"],
        synced: &["Windows の ntn を揃えました (固定した版と pin が揃っています)。"],
        manual_fix: &[
            "PATH のずれは揃える手順では直らない。上の ※ の行の手順で直す (win/README.md の「ntn」)",
        ],
        sync_fix: &[
            "揃えるには PowerShell で Install-Ntn を打つか、dotfiles apply --steps ntn を流し直す (入れ替えるときは、動いている ntn を先に終わらせる)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[elevated_fix!("ntn", "ntn")],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    Ps1Spec {
        id: "op-reason",
        // WSL の script と同じ 90 (files の後・ssh-config (91) の前)。SSH の中継を使うホストでは、ここで起こした中継が答えるのを
        // 手順 ssh-config が見てから IdentityAgent を書く
        order: 90,
        title: "Windows の op-reason (既定 MSI・SAC 向け zip) を固定した版に揃える",
        // WSL の script の `# tool: onePassword`。WSL の script は、さらに WSL の op の wrapper を入れるマシン (claude-op-reason.json の enable。
        // wsl.enable と onePassword.enable が両方 true) に絞るが、runner は WSL の記録を読まず、ホストの値の onePassword で決める (Windows の
        // claude-<名前> の op の token も op-reason.exe で読む)
        gate: Gate::Tool("onePassword"),
        script: "win/op-reason/Install-OpReason.ps1",
        command: "Install-OpReason",
        subject: "Windows の op-reason",
        package: "op-reason (GitHub の Release)",
        header: Header::Contains("op-reason (GitHub の Release"),
        // -Check はネットワークを使わない。落とすのは 1 MB ほどの MSI (または zip) 1 つ (中の Invoke-WebRequest は 120 秒で切る)
        check_secs: 60,
        install_secs: 300,
        // WSL の op の実行ファイルは switch で上がり、呼び出しの取り決め (payload の版) が変わった版どうしでは断られるので、版のずれも
        // 入れ替える (type-clipboard と違う)。op-reason.exe は op の呼び出しの間しか動かない
        policy: Policy::Replace,
        uac: false,
        // 前に出す行・揃ったときの行・揃っているときの行は、もとの WSL の script と同じ字
        ok_text: "Windows の op-reason は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows に op-reason を入れました (%LOCALAPPDATA%\\Programs\\op-reason。新しい端末から op-reason を呼べ、WSL の op は OPREASON_EXE で使う)。",
        ],
        synced: &["Windows の op-reason を、dotfiles で固定した版に揃えました。"],
        manual_fix: &[],
        sync_fix: &[
            "揃えるには PowerShell で Install-OpReason を打つか、dotfiles apply --steps op-reason を流し直す (op-reason.exe が動いているときは、op の呼び出しが終わってから)",
        ],
        releases_file: None,
        ssh_relay: true,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[],
        install_notice: Some(
            "Windows に op-reason が入っていないので、GitHub の Release から固定した版を入れます (Install-OpReason.ps1)。",
        ),
        sync_notice: Some(
            "Windows の op-reason が dotfiles で固定した版と揃っていないので、入れ替えます (Install-OpReason.ps1)。",
        ),
        check_hang: Some("-Check はネットワークを使わないので、pwsh が止まっているかもしれない"),
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // ask-reason (エージェントが人に何かを求めるコマンドを打つ直前に、理由の窓を出す自作の OSS)。Windows にしか無い手順で、Linux・WSL の側は
    // home/modules/ask-reason.nix。per-user の MSI なので UAC は出ない
    Ps1Spec {
        id: "ask-reason",
        // hook の手順 (claude-hook・codex-hooks・agy-hooks。order 50) より先。hook の手順は ask-reason.exe が起きるときだけ登録するので、
        // 初めての apply でも、ここで入れた ask-reason.exe を見て登録まで進む
        order: 49,
        title: "Windows の ask-reason (per-user の MSI) を固定した版に揃える",
        gate: Gate::Tool("windowsAskReason"),
        script: "win/ask-reason/Install-AskReason.ps1",
        command: "Install-AskReason",
        subject: "Windows の ask-reason",
        package: "ask-reason (GitHub の Release)",
        header: Header::Contains("ask-reason (GitHub の Release"),
        // -Check はネットワークを使わない。落とすのは 1 MB に満たない MSI 1 つ (中の Invoke-WebRequest は 120 秒で切る)
        check_secs: 60,
        install_secs: 300,
        // WSL の ask-reason は switch で上がり、窓は Windows の ask-reason.exe が出すので、WSL と同じ版に揃える (版のずれも入れ替える。
        // op-reason と同じ)。動いている ask-reason.exe (開いている窓・hook の途中) があれば、ps1 が何も変えずに止まる
        policy: Policy::Replace,
        uac: false,
        ok_text: "Windows の ask-reason は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows に ask-reason を入れました (%LOCALAPPDATA%\\Programs\\ask-reason。新しい端末から ask-reason を呼べ、WSL の ask-reason は ASK_REASON_EXE で使う)。",
        ],
        synced: &["Windows の ask-reason を、dotfiles で固定した版に揃えました。"],
        manual_fix: &[],
        sync_fix: &[
            "揃えるには dotfiles apply --steps ask-reason,claude-hook,codex-hooks,agy-hooks を流し直す (入れ替えた後に、hook を登録してよいかも確かめ直す。PowerShell で Install-AskReason を打ったときも、続けて hook の手順を流す。ask-reason.exe が動いているときは、窓を閉じるか、そのコマンドが終わってから)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[],
        install_notice: Some(
            "Windows に ask-reason が入っていないので、GitHub の Release から固定した版を入れます (Install-AskReason.ps1)。",
        ),
        sync_notice: Some(
            "Windows の ask-reason が dotfiles で固定した版と揃っていないので、入れ替えます (Install-AskReason.ps1)。",
        ),
        check_hang: Some("-Check はネットワークを使わないので、pwsh が止まっているかもしれない"),
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // link-picker (リンクを押すたびに、開くブラウザの profile と仮想デスクトップを選ぶ窓を出す自作の OSS。Windows の既定のブラウザにして使う)。
    // Windows にしか無い手順で、per-user の MSI (既定) か zip の link-picker.exe install (Windows Installer を使えない PC 向け。ホストの値の
    // [linkPicker] installMethod) で入れる。UAC は出ない。既定のブラウザにするのは人で、runner も ps1 も替えない (ps1 が入っている exe の
    // --settings check で確かめ、違えば人の切り替える設定の締めの行を出す)
    Ps1Spec {
        id: "link-picker",
        order: 97,
        title: "Windows の link-picker (既定 MSI・zip も) を固定した版に揃える",
        gate: Gate::Tool("windowsLinkPicker"),
        script: "win/link-picker/Install-LinkPicker.ps1",
        command: "Install-LinkPicker",
        subject: "Windows の link-picker",
        package: "link-picker (GitHub の Release)",
        header: Header::Contains("link-picker (GitHub の Release"),
        // -Check はネットワークを使わない (入っている exe が固定した版なら、その exe の --settings check を打つ)。落とすのは 1 MB に満たない
        // MSI (か zip) 1 つ (中の Invoke-WebRequest は 120 秒で切る)
        check_secs: 60,
        install_secs: 300,
        // 同じ版の別の build (PR の CI の MSI など) と新しい版も、固定した build に入れ替える (op-reason・ask-reason と同じ)。動いている
        // link-picker.exe (選ぶ窓・設定の窓) があれば、ps1 が何も変えずに止まる
        policy: Policy::Replace,
        uac: false,
        ok_text: "Windows の link-picker は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows に link-picker を入れました (%LOCALAPPDATA%\\Programs\\link-picker。設定の窓はスタートメニューの Link Picker から開く)。",
        ],
        synced: &["Windows の link-picker を、dotfiles で固定した版に揃えました。"],
        manual_fix: &[],
        sync_fix: &[
            "[段 1: コマンド] 揃えるには PowerShell で Install-LinkPicker を打つか、dotfiles apply --steps link-picker を流し直す (link-picker の窓 (選ぶ窓・設定の窓) が開いているときは、閉じてから)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: true,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[],
        install_notice: Some(
            "Windows に link-picker が入っていないので、GitHub の Release から固定した版を入れます (Install-LinkPicker.ps1)。",
        ),
        sync_notice: Some(
            "Windows の link-picker が dotfiles で固定した版と揃っていないので、入れ替えます (Install-LinkPicker.ps1)。",
        ),
        check_hang: Some(
            "-Check はネットワークを使わないので、pwsh か link-picker.exe が止まっているかもしれない",
        ),
        leftover: None,
        // 入っている exe の --settings check を流せない (exe が起きない・答えを読めない)。版は揃っているので ⚠ にはしない
        notices: &[Marked {
            mark: "link-picker.exe で登録と既定のブラウザを確かめられない",
            text: "link-picker の登録と既定のブラウザを確かめられない (link-picker.exe --settings check。上の出力の ※ の行)",
            notes: &[
                "[段 1: コマンド] PowerShell で & \"$env:LOCALAPPDATA\\Programs\\link-picker\\link-picker.exe\" --settings check registered=on default-browser=on | Out-String を打ち、わけを見る (Smart App Control に止められていれば、この PC では link-picker を使えない。win/README.md の「link-picker」)",
            ],
        }],
        // 登録と既定のブラウザは人が切り替える (Windows はアプリに既定のブラウザを替えさせない)。版と部品が揃っていれば入れ直さない
        alerts: &[
            Marked {
                mark: "link-picker がこの置き場所の exe でブラウザとして登録されていない",
                text: "link-picker がブラウザとして登録されていない (置き場所の exe で) → link-picker の設定の窓の「登録し直す」を押す (runner は登録を書き換えない)",
                notes: &[
                    "[段 2: 画面] 設定の窓は、スタートメニューの Link Picker で開く (PowerShell なら & \"$env:LOCALAPPDATA\\Programs\\link-picker\\link-picker.exe\" --settings | Out-String)",
                    "[段 2: 画面] 登録し直したら、既定のアプリで Link Picker を選ぶ (次の行。win/README.md の「link-picker」)",
                ],
            },
            Marked {
                mark: "Link Picker が既定のブラウザでない",
                text: "Link Picker が既定のブラウザ (http・https) でない → 設定 → アプリ → 既定のアプリ で Link Picker を選ぶ (runner は既定のブラウザを替えない)",
                notes: &[
                    "[段 2: 画面] スタートメニューの Link Picker (設定の窓) の「既定のアプリの設定を開く」を押すと、その画面の Link Picker のページが開く。HTTP と HTTPS の既定を Link Picker にする",
                    "[段 3: 人] link-picker を既定のブラウザにしない PC なら、ホストの値の [tools] windowsLinkPicker を外す (runner は link-picker を消さない。win/README.md の「link-picker」)",
                ],
            },
        ],
    },
    // pJPD (回路基板風の直交自動配線を備えた構成図エディタのデスクトップアプリ。自作の OSS)。Windows にしか無い手順で、
    // per-user の MSI (既定) か zip (Smart App Control 等向けのフォールバック。ホストの値の [pjpd] installMethod) で入れ、
    // 既定で .json ディスパッチャも登録する ([pjpd] jsonDispatcher。既定 true)。UAC は出ない
    Ps1Spec {
        id: "pjpd",
        order: 97,
        title: "Windows の pJPD (既定 MSI・SAC 向け zip) を固定した版に揃える",
        gate: Gate::Tool("windowsPjpd"),
        script: "win/pjpd/Install-Pjpd.ps1",
        command: "Install-Pjpd",
        subject: "Windows の pJPD",
        package: "pJPD (GitHub の Release)",
        header: Header::Contains("pJPD (GitHub の Release"),
        // -Check はネットワークを使わない。落とすのは MSI / zip 1 つ (中の Invoke-WebRequest は 120 秒で切る)
        check_secs: 60,
        install_secs: 300,
        // 版・導入方式・JsonDispatcher のずれも揃える (op-reason・ask-reason・link-picker と同じ)。
        // 動いている pjpd-app.exe / pjpd-open.exe があれば、ps1 が何も変えずに止まる
        policy: Policy::Replace,
        uac: false,
        ok_text: "Windows の pJPD は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows に pJPD を入れました (%LOCALAPPDATA%\\Programs\\pJPD。スタートメニューの pJPD や .pjpdjson ファイルから開く)。",
        ],
        synced: &["Windows の pJPD を、dotfiles で固定した版に揃えました。"],
        manual_fix: &[],
        sync_fix: &[
            "[段 1: コマンド] 揃えるには PowerShell で Install-Pjpd を打つか、dotfiles apply --steps pjpd を流し直す (pJPD の窓 (pjpd-app.exe / pjpd-open.exe) が開いているときは、閉じてから)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: true,
        missing_blocked: None,
        output_fixes: &[],
        install_notice: Some(
            "Windows に pJPD が入っていないので、GitHub の Release から固定した版を入れます (Install-Pjpd.ps1)。",
        ),
        sync_notice: Some(
            "Windows の pJPD が dotfiles で固定した版と揃っていないので、入れ替えます (Install-Pjpd.ps1)。",
        ),
        check_hang: Some("-Check はネットワークを使わないので、pwsh が止まっているかもしれない"),
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    Ps1Spec {
        id: "type-clipboard",
        order: 97,
        title: "type-clipboard を固定した版で入れる (ずれていても入れ替えない)",
        gate: Gate::Tool("windowsTypeClipboard"),
        script: "win/type-clipboard/Install-TypeClipboard.ps1",
        command: "Install-TypeClipboard",
        subject: "Windows の type-clipboard",
        package: "type-clipboard (GitHub の Release)",
        header: Header::Contains("type-clipboard (GitHub の Release"),
        check_secs: 60,
        install_secs: 300,
        policy: Policy::Warn,
        uac: false,
        ok_text: "Windows の type-clipboard は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows に type-clipboard を入れました (スタートメニューの type-clipboard から起こす)。",
        ],
        synced: &[],
        manual_fix: &[
            "揃えるには PowerShell で Install-TypeClipboard を打つ (入れ替えるときは、先に type-clipboard の窓を閉じる。動いていると止まる)",
        ],
        sync_fix: &["入れ直すには PowerShell で Install-TypeClipboard -IfMissing を打つ"],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // T3 Code (Windows にしか無い手順。WSL の setup には無い。dotfiles-private の docs/adr/091_t3_code_opt_in_*)。テレメトリの環境変数と
    // settings.json は t3-code-settings が合わせる
    Ps1Spec {
        id: "t3-code",
        order: 97,
        title: "T3 Code を固定した版で入れる (ずれていても上げない)",
        gate: Gate::Tool("windowsT3Code"),
        script: "win/t3-code/Install-T3Code.ps1",
        command: "Install-T3Code",
        subject: "Windows の T3 Code",
        package: "T3 Code (winget の T3Tools.T3Code)",
        header: Header::Contains("T3 Code (winget の T3Tools.T3Code"),
        check_secs: 120,
        install_secs: 600,
        // 入っている版の方が新しいとき (T3 Code の自動更新で上がった) は ps1 が 0 を返す。1 は古い・pin が無い・版が読めない
        policy: Policy::Warn,
        // user スコープの nullsoft の installer で、UAC の確認は出ない
        uac: false,
        ok_text: "Windows の T3 Code は、dotfiles で固定した版以上で入っています。",
        // サインインとログインは手でする、の案内は ps1 の出力 (上に流れている) に入っている (重ねて出さない)
        installed: &["Windows に T3 Code を入れました。"],
        synced: &[],
        manual_fix: &[
            "揃えるには PowerShell で Install-T3Code を打つ (上げるときは先に T3 Code を閉じる。pin を足すだけなら閉じなくてよい。runner は上げない: T3 Code は自動更新で自分で上がる)",
        ],
        sync_fix: &[
            "入れるには PowerShell で Install-T3Code を打つか、dotfiles apply --steps t3-code を流し直す",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: Some("winget show --versions に無い"),
        output_fixes: &[
            (
                "winget show --versions に無い",
                "固定した版が winget に無いので、入れることも上げることもできない。repo の版 (Install-T3Code.ps1 の -Version と nix/pkgs/t3-code の version) を winget show --id T3Tools.T3Code --versions にある版へ変える",
            ),
            (
                "比べられない",
                "入っている版が読めないので、揃えられない。上の ※ のとおり、PowerShell で winget list --id T3Tools.T3Code を打って入っている版を確かめる",
            ),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // Claude Desktop (Windows にしか無い手順。WSL の setup には無い)。winget の Anthropic.Claude の MSIX を、昇格した Windows PowerShell の winget で
    // 入れる (Cowork の常駐 CoworkVMService は管理者の権限で入れたときだけ登録される。UAC の確認が 1 回出る)。版の扱いは T3 Code と同じ
    // (入っていないときだけ入れ、自動更新で上がった版は下げない)。旧来の exe の Claude が残っていれば、入れずに外し方を (ps1 は入っていなくても
    // 1 を返す)、仮想マシン プラットフォームが off なら Cowork が使えないことを知らせ、Claude の設定のシステムトレイ・スタートアップ時に実行が
    // on なら直すことがある行で off にする手を出す (dotfiles-private の docs/adr/099_win_claude_desktop_msix_*)
    Ps1Spec {
        id: "claude-desktop",
        order: 97,
        title: "Claude Desktop (MSIX) を固定した版で入れる (ずれていても上げない)",
        gate: Gate::Tool("windowsClaudeDesktop"),
        script: "win/claude-desktop/Install-ClaudeDesktop.ps1",
        command: "Install-ClaudeDesktop",
        subject: "Windows の Claude Desktop",
        package: "Claude Desktop (winget の Anthropic.Claude の MSIX)",
        header: Header::Contains("Claude Desktop (winget の Anthropic.Claude"),
        check_secs: 120,
        // MSIX は約 300 MB。UAC の確認を押すまでの間も待つ
        install_secs: 1800,
        // 入っている版の方が新しいとき (Claude Desktop の自動更新で上がった) は ps1 が 0 を返す。1 は古い・pin が無い・版が読めない・旧来の
        // exe の Claude が残っている (入っていなくても)
        policy: Policy::Warn,
        uac: true,
        ok_text: "Windows の Claude Desktop は、dotfiles で固定した版以上で入っています。",
        // サインインは手でする、の案内は ps1 の出力 (上に流れている) に入っている (重ねて出さない)
        installed: &["Windows に Claude Desktop (MSIX) を入れました。"],
        synced: &[],
        manual_fix: &[
            "[段 1: コマンド] 揃えるには PowerShell で Install-ClaudeDesktop を打つ (上げるときは先に Claude を終え (☰ > File > Exit)、UAC の確認が 1 回出る。pin を足すだけなら UAC は出ない。runner は上げない: Claude Desktop は自動更新で自分で上がる)",
        ],
        sync_fix: &[
            "[段 1: コマンド] 入れるには PowerShell で Install-ClaudeDesktop を打つか、dotfiles apply --steps claude-desktop を流し直す (Windows のデスクトップに UAC の確認が出る。SSH の会話では出せないので、デスクトップの端末で流す)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: Some("winget show --versions に無い"),
        output_fixes: &[
            (
                "winget show --versions に無い",
                "[段 1: コマンド] 固定した版が winget に無いので、入れることも上げることもできない。repo の版 (Install-ClaudeDesktop.ps1 の -Version) を winget show --id Anthropic.Claude --versions にある版 (7 日の猶予を過ぎたもの) へ変える",
            ),
            (
                "比べられない",
                "[段 1: コマンド] 入っている版が読めないので、揃えられない。上の ※ のとおり、PowerShell で Get-AppxPackage -Name Claude を打って入っている版を確かめる",
            ),
            (
                "UAC の確認を断った",
                "[段 1: コマンド] UAC の確認で「はい」を押さなかったか、出せなかった (SSH の会話など)。デスクトップの PowerShell で Install-ClaudeDesktop を打つか、dotfiles apply --steps claude-desktop を流し直して「はい」を押す",
            ),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: Some(Marked {
            mark: "旧来の exe の Claude が残っている",
            text: "旧来の exe の Claude (Squirrel。%LOCALAPPDATA%\\AnthropicClaude) が残っている → ※ の手順で外す (runner は外さない。MSIX が入っていなければ、外した後の dotfiles apply で入れる)",
            notes: &[
                "[段 1: コマンド] 旧来の exe の Claude を開くと Cowork が無い。外すには、Claude を終えてから (☰ > File > Exit)、管理者でない PowerShell で & \"$env:LOCALAPPDATA\\AnthropicClaude\\Update.exe\" --uninstall -s を打つ",
                "[段 1: コマンド] 終わったら %LOCALAPPDATA%\\AnthropicClaude と、スタートメニューの %APPDATA%\\Microsoft\\Windows\\Start Menu\\Programs\\Claude.lnk を消す (win/README.md の「Claude Desktop」)",
            ],
        }),
        notices: &[
            Marked {
                mark: "仮想マシン プラットフォーム (VirtualMachinePlatform) が off",
                text: "仮想マシン プラットフォーム (VirtualMachinePlatform) が off なので、Cowork は使えない (runner は on にしない)",
                notes: &[
                    "[段 1: コマンド] on にするには、管理者の PowerShell で Enable-WindowsOptionalFeature -Online -FeatureName VirtualMachinePlatform -All を打つ (UAC の確認が出る)",
                    "[段 3: 人] 続けて Windows を再起動する (シャットダウンでなく再起動。win/README.md の「Claude Desktop」)",
                ],
            },
            // 下の 2 つの設定が読めない (書いている途中など。⚠ にはしないが、締めの表で無事に見えないように知らせる)
            Marked {
                mark: "システムトレイの設定 (claude_desktop_config.json の preferences.menuBarEnabled) が読めない",
                text: "Claude Desktop のシステムトレイの設定が読めない (claude_desktop_config.json の preferences.menuBarEnabled)",
                notes: &[
                    "[段 2: 画面] Claude の設定 > デスクトップアプリ で確かめる (on なら off にする。runner は書き換えない)",
                    CLAUDE_DESKTOP_SETTINGS_HOW,
                ],
            },
            Marked {
                mark: "スタートアップ時に実行の状態 (startup task ClaudeStartup の State) が読めない",
                text: "Claude Desktop のスタートアップ時に実行の状態が読めない (startup task ClaudeStartup の State)",
                notes: &[
                    "[段 2: 画面] Claude の設定 > デスクトップアプリ で確かめる (on なら off にする。runner は書き換えない)",
                    CLAUDE_DESKTOP_SETTINGS_HOW,
                ],
            },
        ],
        // Claude の設定 > デスクトップアプリ の 2 つの切り替え。runner は書き換えない (システムトレイの値は、開いている Claude が自分で書き直す
        // ファイルにある)
        alerts: &[
            Marked {
                mark: "Claude Desktop のシステムトレイが on",
                text: "Claude Desktop のシステムトレイが on → Claude の設定 > デスクトップアプリ の「システムトレイ」を off にする (runner は設定を書き換えない)",
                notes: &[
                    "[段 2: 画面] 窓を閉じても Claude は終わらずにトレイで動き続ける。開いていないときにリモートから操作されないよう、off にしておく (win/README.md の「Claude Desktop」)",
                    CLAUDE_DESKTOP_SETTINGS_HOW,
                ],
            },
            Marked {
                mark: "Claude Desktop のスタートアップ時に実行が on",
                text: "Claude Desktop のスタートアップ時に実行が on → Claude の設定 > デスクトップアプリ の「スタートアップ時に実行」を off にする (runner は設定を書き換えない)",
                notes: &[
                    "[段 2: 画面] Windows にサインインしたときに Claude が起きる (win/README.md の「Claude Desktop」)",
                    CLAUDE_DESKTOP_SETTINGS_HOW,
                ],
            },
        ],
    },
    // ghq と fzf (Windows にしか無い手順。WSL の setup には無い。dotfiles.ps1 の cdrepo が使う。dotfiles-private の
    // docs/adr/092_win_cdrepo_ghq_fzf_*)。どちらも minimum の基本の道具の CLI で、Linux はどのグループでも入れるので、いつも on。ntn と同じく
    // 常駐も UAC も無いので、版のずれも揃える (Policy::Sync)
    Ps1Spec {
        id: "ghq",
        order: 97,
        title: "ghq (cdrepo が使う) を固定した版に揃える",
        gate: Gate::Always,
        script: "win/ghq/Install-Ghq.ps1",
        command: "Install-Ghq",
        subject: "Windows の ghq",
        package: "ghq (winget の x-motemen.ghq)",
        header: Header::Contains("ghq (winget の x-motemen.ghq"),
        check_secs: 120,
        install_secs: 600,
        policy: Policy::Sync,
        uac: false,
        ok_text: "Windows の ghq は、dotfiles で固定した版に揃っています。",
        installed: &["Windows の ghq を入れました (固定した版と pin が揃っています)。"],
        synced: &["Windows の ghq を揃えました (固定した版と pin が揃っています)。"],
        manual_fix: &[
            "PATH のずれは揃える手順では直らない。上の ※ の行の手順で直す (win/README.md の「ghq・fzf」)",
        ],
        sync_fix: &[
            "揃えるには PowerShell で Install-Ghq を打つか、dotfiles apply --steps ghq を流し直す (入れ替えるときは、動いている ghq を先に終わらせる)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[elevated_fix!("ghq", "ghq")],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // fzf は winget の既定の installer (machine スコープの MSI) を避けて portable を入れる。MSI の fzf が入っていれば、ps1 は portable を
    // 入れずに 1 を返し、締めの行は「→ ※ の手順で直す」だけになる (PATH のずれと同じく知らせるだけ)。その行の印で外し方を出す
    Ps1Spec {
        id: "fzf",
        order: 97,
        title: "fzf (cdrepo が使う) を固定した版 (portable) に揃える",
        gate: Gate::Always,
        script: "win/fzf/Install-Fzf.ps1",
        command: "Install-Fzf",
        subject: "Windows の fzf",
        package: "fzf (winget の junegunn.fzf)",
        header: Header::Contains("fzf (winget の junegunn.fzf"),
        check_secs: 120,
        install_secs: 600,
        policy: Policy::Sync,
        uac: false,
        ok_text: "Windows の fzf は、dotfiles で固定した版に揃っています。",
        installed: &["Windows の fzf を入れました (固定した版と pin が揃っています)。"],
        synced: &["Windows の fzf を揃えました (固定した版と pin が揃っています)。"],
        manual_fix: &[
            "PATH のずれは揃える手順では直らない。上の ※ の行の手順で直す (win/README.md の「ghq・fzf」)",
        ],
        sync_fix: &[
            "揃えるには PowerShell で Install-Fzf を打つか、dotfiles apply --steps fzf を流し直す (入れ替えるときは、動いている fzf を先に終わらせる)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[
            (
                "MSI の fzf (machine スコープ) が入っている",
                "MSI の fzf (winget の既定の installer) が入っているので、portable を入れない。PowerShell で winget uninstall --id junegunn.fzf --exact --scope machine を打って外し (UAC の確認が出る)、dotfiles apply --steps fzf を流し直す (win/README.md の「ghq・fzf」)",
            ),
            elevated_fix!("fzf", "fzf"),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // starship (プロンプト。Windows にしか無い手順。WSL の setup には無い。$PROFILE の init の 1 行は手順 starship-init が足す)。minimum の基本の
    // 道具で、Linux はどのグループでも home-manager が入れるので、いつも on。fzf と同じく winget の既定の installer (machine スコープの MSI) を
    // 避けて portable を入れ、版のずれも揃える (Policy::Sync)。MSI の starship が入っていれば、ps1 は portable を入れずに 1 を返し、締めの行は
    // 「→ ※ の手順で直す」だけになる。その行の印で外し方を出す
    Ps1Spec {
        id: "starship",
        order: 97,
        title: "starship (プロンプト) を固定した版 (portable) に揃える",
        gate: Gate::Always,
        script: "win/starship/Install-Starship.ps1",
        command: "Install-Starship",
        subject: "Windows の starship",
        package: "starship (winget の Starship.Starship)",
        header: Header::Contains("starship (winget の Starship.Starship"),
        check_secs: 120,
        install_secs: 600,
        policy: Policy::Sync,
        uac: false,
        ok_text: "Windows の starship は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows の starship を入れました (固定した版と pin が揃っています)。新しい PowerShell から starship のプロンプトになります (herdr-app の中の端末なら herdr-app を上げ直してから)。",
        ],
        synced: &["Windows の starship を揃えました (固定した版と pin が揃っています)。"],
        manual_fix: &[
            "PATH のずれは揃える手順では直らない。上の ※ の行の手順で直す (win/README.md の「starship」)",
        ],
        sync_fix: &[
            "揃えるには PowerShell で Install-Starship を打つか、dotfiles apply --steps starship を流し直す (入れ替えるときは、動いている starship を先に終わらせる)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[
            (
                "MSI の starship (machine スコープ) が入っている",
                "MSI の starship (winget の既定の installer) が入っているので、portable を入れない。PowerShell で winget uninstall --id Starship.Starship --exact --scope machine を打って外し (UAC の確認が出る)、続けて dotfiles apply --steps starship を流す (win/README.md の「starship」)",
            ),
            elevated_fix!("starship", "starship"),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // mise (言語のランタイムと道具の版を mise.toml で決めて入れる CLI。Windows にしか無い手順。WSL の setup には無い)。Linux はどのグループでも
    // home-manager が入れる基本の道具なので、いつも on。ghq と同じく常駐も UAC も無いので、版のずれも揃える (Policy::Sync)。winget の manifest の
    // 依存 (VCRedist) は ps1 が入れない (--skip-dependencies)。shims の置き場をユーザーの PATH の頭に置くのは別の手順 (mise-shims-path)
    Ps1Spec {
        id: "mise",
        order: 97,
        title: "mise (言語のランタイムを mise.toml で入れる) を固定した版 (portable) に揃える",
        gate: Gate::Always,
        script: "win/mise/Install-Mise.ps1",
        command: "Install-Mise",
        subject: "Windows の mise",
        package: "mise (winget の jdx.mise)",
        header: Header::Contains("mise (winget の jdx.mise"),
        check_secs: 120,
        install_secs: 600,
        policy: Policy::Sync,
        uac: false,
        ok_text: "Windows の mise は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows の mise を入れました (固定した版と pin が揃っています)。新しい PowerShell から mise と打てます (herdr-app の中の端末なら herdr-app を上げ直してから)。",
        ],
        synced: &["Windows の mise を揃えました (固定した版と pin が揃っています)。"],
        manual_fix: &[
            "PATH のずれは揃える手順では直らない。上の ※ の行の手順で直す (win/README.md の「mise」)",
        ],
        sync_fix: &[
            "揃えるには PowerShell で Install-Mise を打つか、dotfiles apply --steps mise を流し直す (入れ替えるときは、動いている mise を先に終わらせる。shims から起こした python などの下でも動いている)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[elevated_fix!("mise", "mise")],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // Codex CLI (OpenAI のコーディング エージェントの CLI。Windows にしか無い手順。WSL の setup には無い)。道具の switch windowsCodex で on/off
    // (minimum では off)。GitHub の release (openai/codex) の package を、Linux と共通の固定した版 (clone の nix/pkgs/codex/releases.json を
    // -ReleasesFile で渡す) で %LOCALAPPDATA%\Programs\codex に入れ、版のずれも揃える (Policy::Sync)。ps1 はユーザーの PATH に bin を足し、前に
    // winget で入れた Codex CLI (OpenAI.Codex の portable) があれば外す。UAC は出さない。昇格した会話では winget が前の Codex CLI を外さないので、
    // ps1 は外さずに 1 を返し、締めの行は「→ ※ の手順で直す」になる (winget の記録の無い残りも)。その行の印で直し方を出す
    Ps1Spec {
        id: "codex",
        order: 97,
        title: "Codex CLI を固定した版 (GitHub の release の package) に揃え、ユーザーの PATH に置く",
        gate: Gate::Tool("windowsCodex"),
        script: "win/codex/Install-Codex.ps1",
        command: "Install-Codex",
        subject: "Windows の Codex CLI",
        package: "Codex CLI (GitHub の release の package)",
        header: Header::Contains("Codex CLI (GitHub の release の package、"),
        check_secs: 120,
        // package は約 200 MB (展開して約 600 MB)。前に winget で入れたものを外すときは winget も打つ
        install_secs: 1800,
        policy: Policy::Sync,
        // 置き場所は %LOCALAPPDATA% の下で、前の winget のもの (user スコープの portable) は昇格せずに外す
        uac: false,
        ok_text: "Windows の Codex CLI は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows に Codex CLI を入れました (固定した版を %LOCALAPPDATA%\\Programs\\codex に置き、その bin をユーザーの PATH に足しました)。新しい PowerShell から codex と打てます (herdr-app の中の端末なら herdr-app を上げ直してから)。ログインは codex を起こして手でする。",
        ],
        synced: &[
            "Windows の Codex CLI を揃えました (固定した版と、ユーザーの PATH の bin が揃っています。前に winget で入れた Codex CLI があれば外しました)。",
        ],
        manual_fix: &[
            "PATH のずれと、前に winget で入れたものの残りは、揃える手順では直らない。上の ※ の行の手順で直す (win/README.md の「Codex CLI」)",
        ],
        sync_fix: &[
            "揃えるには、昇格していない PowerShell で Install-Codex を打つか、dotfiles apply --steps codex を流し直す (入れ替えるときは、動いている codex を先に終わらせる)",
        ],
        releases_file: Some("nix/pkgs/codex/releases.json"),
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[
            (
                "昇格した PowerShell では winget が前の Codex CLI (OpenAI.Codex) を外せない",
                "winget 1.30 は、昇格した会話 (UAC で昇格した PowerShell・管理者として実行した端末) から user スコープの portable を外すのを断る。昇格していない PowerShell (デスクトップの普通の端末) で dotfiles apply --steps codex を流し直す (win/README.md の「Codex CLI」)",
            ),
            (
                "前に winget で入れた Codex CLI の残りがある",
                "winget の記録の無い残り (WinGet\\Packages の OpenAI.Codex の置き場所か WinGet\\Links\\codex.exe) なので、Install-Codex は消さない。中身を見て、要らなければ消す (win/README.md の「Codex CLI」)",
            ),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // Antigravity (agy。Google のコーディング エージェントの CLI。Windows にしか無い手順。WSL の setup には無い)。道具の switch windowsAgy で
    // on/off (minimum では off)。winget の portable (Google.AntigravityCLI) を固定した版で入れる (UAC を出さない)。agy は自動更新で置き場の
    // agy.exe を自分で書き換えるため、入っている版の方が新しいときは ps1 が 0 を返し (下げない)、runner は入っていないときだけ -IfMissing で
    // 入れて上げない (Policy::Warn)。昇格した会話で winget が 1.30 以降なら入れずに知らせる
    Ps1Spec {
        id: "agy",
        order: 97,
        title: "Antigravity (agy) を固定した版 (portable) で入れる (ずれていても上げない)",
        gate: Gate::Tool("windowsAgy"),
        script: "win/agy/Install-Agy.ps1",
        command: "Install-Agy",
        subject: "Windows の Antigravity (agy)",
        package: "Antigravity (agy) (winget の Google.AntigravityCLI)",
        header: Header::Contains("Antigravity (agy) (winget の Google.AntigravityCLI"),
        check_secs: 120,
        install_secs: 1800,
        policy: Policy::Warn,
        uac: false,
        ok_text: "Windows の Antigravity (agy) は、dotfiles で固定した版以上で入っています。",
        installed: &["Windows に Antigravity (agy) を入れました。"],
        synced: &[],
        manual_fix: &[
            "揃えるには、昇格していない PowerShell で Install-Agy を打つ (入れ替えるときは、動いている agy を先に終わらせる。runner は上げない: agy は自動更新で自分で上がる)",
        ],
        sync_fix: &[
            "入れるには、昇格していない PowerShell で Install-Agy を打つか、dotfiles apply --steps agy を流し直す",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: Some("winget show --versions に無い"),
        output_fixes: &[
            elevated_fix!("Antigravity (agy)", "agy"),
            (
                "PATH の agy が winget の portable のものではない",
                "PATH のずれは揃える手順では直らない。上の ※ の行の手順で直す (win/README.md の「Antigravity (agy)」)",
            ),
            (
                "agy が PATH に見つからない",
                "PATH のずれは揃える手順では直らない。上の ※ の行の手順で直す (win/README.md の「Antigravity (agy)」)",
            ),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // Thorium Reader (EPUB リーダー。Windows にしか無い手順。WSL の setup には無い)。道具の switch windowsThorium で on/off
    // (minimum では off)。user スコープの nullsoft installer (winget の EDRLab.Thorium) で UAC は出ない。入っている版の方が
    // 固定版より新しいときは ps1 が 0 を返し (下げない)、runner は入っていないときだけ -IfMissing で入れて上げない (Policy::Warn)
    Ps1Spec {
        id: "thorium",
        order: 97,
        title: "Thorium Reader を固定した版で入れる (ずれていても上げない)",
        gate: Gate::Tool("windowsThorium"),
        script: "win/thorium/Install-Thorium.ps1",
        command: "Install-Thorium",
        subject: "Windows の Thorium Reader",
        package: "Thorium Reader (winget の EDRLab.Thorium)",
        header: Header::Contains("Thorium Reader (winget の EDRLab.Thorium"),
        check_secs: 120,
        install_secs: 600,
        policy: Policy::Warn,
        uac: false,
        ok_text: "Windows の Thorium Reader は、dotfiles で固定した版以上で入っています。",
        installed: &["Windows に Thorium Reader を入れました。"],
        synced: &[],
        manual_fix: &[
            "揃えるには PowerShell で Install-Thorium を打つ (上げるときは先に Thorium Reader を閉じる。pin を足すだけなら閉じなくてよい。runner は上げない)",
        ],
        sync_fix: &[
            "入れるには PowerShell で Install-Thorium を打つか、dotfiles apply --steps thorium を流し直す",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: Some("winget show --versions に無い"),
        output_fixes: &[
            (
                "winget show --versions に無い",
                "固定した版が winget に無いので、入れることも上げることもできない。repo の版 (Install-Thorium.ps1 の -Version) を winget show --id EDRLab.Thorium --versions にある版へ変える",
            ),
            (
                "比べられない",
                "入っている版が読めないので、揃えられない。上の ※ のとおり、PowerShell で winget list --id EDRLab.Thorium を打って入っている版を確かめる",
            ),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // Orca (stablyai/orca の desktop app。Windows にしか無い手順。WSL の setup には無い)。道具の switch windowsOrca で on/off
    // (minimum では off)。per-user の nullsoft installer (winget の StablyAI.Orca) で UAC は出ない。入れた後は Orca が自分で上げるので、入っている版の方が
    // 固定版より新しいときは ps1 が 0 を返し (下げない)、runner は入っていないときだけ -IfMissing で入れて上げない (Policy::Warn)
    Ps1Spec {
        id: "orca",
        order: 97,
        title: "Orca を固定した版で入れる (ずれていても上げない)",
        gate: Gate::Tool("windowsOrca"),
        script: "win/orca/Install-Orca.ps1",
        command: "Install-Orca",
        subject: "Windows の Orca",
        package: "Orca (winget の StablyAI.Orca)",
        header: Header::Contains("Orca (winget の StablyAI.Orca"),
        check_secs: 120,
        install_secs: 600,
        policy: Policy::Warn,
        uac: false,
        ok_text: "Windows の Orca は、dotfiles で固定した版以上で入っています。",
        installed: &["Windows に Orca を入れました。"],
        synced: &[],
        manual_fix: &[
            "揃えるには PowerShell で Install-Orca を打つ (上げるときは先に Orca を閉じる。pin を足すだけなら閉じなくてよい。runner は上げない)",
        ],
        sync_fix: &[
            "入れるには PowerShell で Install-Orca を打つか、dotfiles apply --steps orca を流し直す",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: Some("winget show --versions に無い"),
        output_fixes: &[
            (
                "winget show --versions に無い",
                "固定した版が winget に無いので、入れることも上げることもできない。repo の版 (Install-Orca.ps1 の -Version) を winget show --id StablyAI.Orca --versions にある版へ変える",
            ),
            (
                "比べられない",
                "入っている版が読めないので、揃えられない。上の ※ のとおり、PowerShell で winget list --id StablyAI.Orca を打って入っている版を確かめる",
            ),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // GitLab CLI (glab。Windows にしか無い手順。WSL の setup には無い)。道具の switch windowsGlab で on/off (almost・all で on、minimum で off)。
    // user スコープの Inno Setup installer (winget の GLab.GLab) で UAC は出ない。常駐しない CLI ツールのため版のずれも揃える (Policy::Sync)。
    // machine スコープが入っている・版が読めない・固定した版が winget に無いときは ps1 が「→ ※ の手順で直す」を出して 1 を返し、runner は直さない
    Ps1Spec {
        id: "glab",
        order: 97,
        title: "GitLab CLI (glab) を固定した版に揃える",
        gate: Gate::Tool("windowsGlab"),
        script: "win/glab/Install-Glab.ps1",
        command: "Install-Glab",
        subject: "Windows の GitLab CLI (glab)",
        package: "glab (winget の GLab.GLab)",
        header: Header::Contains("glab (winget の GLab.GLab"),
        check_secs: 120,
        install_secs: 600,
        policy: Policy::Sync,
        uac: false,
        ok_text: "Windows の GitLab CLI (glab) は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows に GitLab CLI (glab) を入れました (固定した版と pin が揃っています)。新しい PowerShell から glab と打てます。",
        ],
        synced: &["Windows の GitLab CLI (glab) を揃えました (固定した版と pin が揃っています)。"],
        manual_fix: &[
            "揃えるには PowerShell で Install-Glab を打つ (入れ替えるときは、動いている glab を先に終わらせる)",
        ],
        sync_fix: &[
            "揃えるには PowerShell で Install-Glab を打つか、dotfiles apply --steps glab を流し直す (入れ替えるときは、動いている glab を先に終わらせる)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: Some("winget show --versions に無い"),
        output_fixes: &[
            (
                "machine スコープの glab が入っている",
                "machine スコープの glab が入っているので、user スコープを入れない。PowerShell で winget uninstall --id GLab.GLab --exact --scope machine を打って外し (UAC の確認が出る)、dotfiles apply --steps glab を流し直す (win/README.md の「GitLab CLI (glab)」)",
            ),
            (
                "winget show --versions に無い",
                "固定した版が winget に無いので、入れることも揃えることもできない。repo の版 (Install-Glab.ps1 の -Version) を winget show --id GLab.GLab --versions にある版へ変える",
            ),
            (
                "比べられない",
                "入っている版が読めないので、揃えられない。上の ※ のとおり、PowerShell で winget list --id GLab.GLab を打って入っている版を確かめる",
            ),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // AWS CLI (aws。Windows にしか無い手順。WSL の setup には無い)。道具の switch windowsAwsCli で on/off (almost・all で on、minimum で off)。
    // user スコープの WiX MSI installer (winget の Amazon.AWSCLI) で UAC は出ない。常駐しない CLI ツールのため版のずれも揃える (Policy::Sync)。
    // machine スコープが入っている・版が読めない・固定した版が winget に無いときは ps1 が「→ ※ の手順で直す」を出して 1 を返し、runner は直さない
    Ps1Spec {
        id: "aws-cli",
        order: 97,
        title: "AWS CLI (aws) を固定した版に揃える",
        gate: Gate::Tool("windowsAwsCli"),
        script: "win/aws-cli/Install-AwsCli.ps1",
        command: "Install-AwsCli",
        subject: "Windows の AWS CLI",
        package: "AWS CLI (winget の Amazon.AWSCLI)",
        header: Header::Contains("aws-cli (winget の Amazon.AWSCLI"),
        check_secs: 120,
        install_secs: 600,
        policy: Policy::Sync,
        uac: false,
        ok_text: "Windows の AWS CLI は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows に AWS CLI を入れました (固定した版と pin が揃っています)。新しい PowerShell から aws と打てます。",
        ],
        synced: &["Windows の AWS CLI を揃えました (固定した版と pin が揃っています)。"],
        manual_fix: &[
            "揃えるには PowerShell で Install-AwsCli を打つ (入れ替えるときは、動いている aws を先に終わらせる)",
        ],
        sync_fix: &[
            "揃えるには PowerShell で Install-AwsCli を打つか、dotfiles apply --steps aws-cli を流し直す (入れ替えるときは、動いている aws を先に終わらせる)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: Some("winget show --versions に無い"),
        output_fixes: &[
            (
                "machine スコープの AWS CLI が入っている",
                "machine スコープの AWS CLI が入っているので、user スコープを入れない。PowerShell で winget uninstall --id Amazon.AWSCLI --exact --scope machine を打って外し (UAC の確認が出る)、dotfiles apply --steps aws-cli を流し直す (win/README.md の「AWS CLI」)",
            ),
            (
                "winget show --versions に無い",
                "固定した版が winget に無いので、入れることも揃えることもできない。repo の版 (Install-AwsCli.ps1 の -Version) を winget show --id Amazon.AWSCLI --versions にある版へ変える",
            ),
            (
                "比べられない",
                "入っている版が読めないので、揃えられない。上の ※ のとおり、PowerShell で winget list --id Amazon.AWSCLI を打って入っている版を確かめる",
            ),
        ],
        install_notice: None,
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // Google Cloud CLI (gcloud。Windows にしか無い手順。WSL の setup には無い)。道具の switch windowsGcloud で on/off (almost・all で on、minimum で off)。
    // GCS の bundled-python zip を curl.exe で取得し、dotfiles 側の固定 SHA-256 と照合してから %LOCALAPPDATA%\Programs\google-cloud-sdk へ展開・
    // bin をユーザー PATH へ追加する (UAC は出ない)。常駐しない CLI ツールのため版のずれも揃える (Policy::Sync)
    Ps1Spec {
        id: "gcloud",
        order: 97,
        title: "Google Cloud CLI (gcloud) を固定した版 (GCS zip + 固定 SHA-256) に揃える",
        gate: Gate::Tool("windowsGcloud"),
        script: "win/gcloud/Install-Gcloud.ps1",
        command: "Install-Gcloud",
        subject: "Windows の Google Cloud CLI (gcloud)",
        package: "Google Cloud CLI (GCS の bundled-python zip)",
        header: Header::Contains("Google Cloud CLI (gcloud、"),
        check_secs: 60,
        // 約 107 MB の zip ダウンロード + 約 34,000 ファイル展開
        install_secs: 1800,
        policy: Policy::Sync,
        uac: false,
        ok_text: "Windows の Google Cloud CLI (gcloud) は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows に Google Cloud CLI (gcloud) を入れました (%LOCALAPPDATA%\\Programs\\google-cloud-sdk に展開し、bin をユーザーの PATH に足しました)。新しい PowerShell から gcloud と打てます。",
        ],
        synced: &[
            "Windows の Google Cloud CLI (gcloud) を揃えました (固定した版とユーザーの PATH の bin が揃っています)。",
        ],
        manual_fix: &[
            "PATH のずれや非対応アーキテクチャは揃える手順では直らない。上の ※ の行の手順で直す (win/README.md の「Google Cloud CLI (gcloud)」)",
        ],
        sync_fix: &[
            "揃えるには PowerShell で Install-Gcloud を打つか、dotfiles apply --steps gcloud を流し直す (入れ替えるときは、動いている gcloud / gsutil / bq を先に終わらせる)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[(
            "PATH で dotfiles の gcloud より先に別の gcloud が引かれる",
            "上の ※ の行の dir の gcloud (公式インストーラなど) を外すか、その dir を PATH から外す (win/README.md の「Google Cloud CLI (gcloud)」)",
        )],
        install_notice: None,
        sync_notice: None,
        check_hang: Some("-Check はネットワークを使わないので、pwsh が止まっているかもしれない"),
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // MuPDF (mutool。Windows にしか無い手順。WSL の setup には無い)。道具の switch windowsMupdf で on/off (almost・all で on、minimum で off)。
    // 公式 Windows 配布 zip (mupdf-<版>-windows.zip) を curl.exe で取得し、dotfiles 側の固定 SHA-256 と照合してから
    // %LOCALAPPDATA%\Programs\mupdf へ展開・ユーザー PATH へ追加する (UAC・常駐プロセスなし)。常駐しない CLI ツールのため版のずれも揃える (Policy::Sync)
    Ps1Spec {
        id: "mupdf",
        order: 97,
        title: "MuPDF (mutool) を固定した版 (公式 Windows zip + 固定 SHA-256) に揃える",
        gate: Gate::Tool("windowsMupdf"),
        script: "win/mupdf/Install-MuPDF.ps1",
        command: "Install-MuPDF",
        subject: "Windows の MuPDF (mutool)",
        package: "MuPDF (公式 Windows 配布 zip)",
        header: Header::Contains("MuPDF (mutool、"),
        check_secs: 60,
        // 約 90 MB の zip ダウンロード + 展開
        install_secs: 600,
        policy: Policy::Sync,
        uac: false,
        ok_text: "Windows の MuPDF (mutool) は、dotfiles で固定した版に揃っています。",
        installed: &[
            "Windows に MuPDF (mutool) を入れました (%LOCALAPPDATA%\\Programs\\mupdf に展開し、ユーザーの PATH に足しました)。新しい PowerShell から mutool と打てます。",
        ],
        synced: &[
            "Windows の MuPDF (mutool) を揃えました (固定した版とユーザーの PATH が揃っています)。",
        ],
        manual_fix: &[
            "PATH のずれや非対応アーキテクチャは揃える手順では直らない。上の ※ の行の手順で直す (win/README.md の「MuPDF (mutool)」)",
        ],
        sync_fix: &[
            "揃えるには PowerShell で Install-MuPDF を打つか、dotfiles apply --steps mupdf を流し直す (入れ替えるときは、動いている mutool / mupdf を先に終わらせる)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[(
            "PATH で dotfiles の mutool より先に別の mutool が引かれる",
            "上の ※ の行の dir の mutool を外すか、その dir を PATH から外す (win/README.md の「MuPDF (mutool)」)",
        )],
        install_notice: None,
        sync_notice: None,
        check_hang: Some("-Check はネットワークを使わないので、pwsh が止まっているかもしれない"),
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // Google Chrome (Windows にしか無い手順。WSL の setup には無い)。道具の switch windowsChrome で on/off (all で on、minimum では off。
    // UAC の確認を通せない PC (会社の PC など) があるので minimum に入れない)。版は固定しない (Chrome が自分で上げる。winget の
    // Google.Chrome は最新版の MSI しか持たない)。chrome.exe が Program Files か %LOCALAPPDATA% にあれば (winget 以外で入れたものも)
    // ps1 は 0 を返し、入っていなければ 3 で、runner は -IfMissing で入れる。machine スコープの MSI なので、入れるときだけ UAC の確認が
    // 1 回出る。-Check は 0 か 3 か 2 (1 は返さない)
    Ps1Spec {
        id: "chrome",
        order: 97,
        title: "Google Chrome を入っていなければ入れる (版は固定しない。Chrome が自分で上げる)",
        gate: Gate::Tool("windowsChrome"),
        script: "win/chrome/Install-Chrome.ps1",
        command: "Install-Chrome",
        subject: "Windows の Google Chrome",
        package: "Google Chrome (winget の Google.Chrome)",
        header: Header::Contains("Google Chrome (winget の Google.Chrome"),
        check_secs: 120,
        // MSI は約 130 MB。UAC の確認を押すまでの間も待つ
        install_secs: 1800,
        policy: Policy::Warn,
        uac: true,
        ok_text: "Windows の Google Chrome は入っています (版は Chrome が自分で上げる)。",
        installed: &["Windows に Google Chrome を入れました (版は Chrome が自分で上げる)。"],
        synced: &[],
        manual_fix: &["上の出力を見て、PowerShell で Install-Chrome を打つ"],
        sync_fix: &[
            "入れるには PowerShell で Install-Chrome を打つか、dotfiles apply --steps chrome を流し直す (Windows のデスクトップに UAC の確認が出る。SSH の会話では出せないので、デスクトップの端末で流す)",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[],
        install_notice: Some(
            "Windows に Google Chrome (winget の Google.Chrome) が入っていないので、そのときの最新版を入れます (Install-Chrome.ps1 -IfMissing。1800 秒まで待ちます)。",
        ),
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
    // 1Password のデスクトップアプリ (Windows にしか無い手順。WSL の setup には無い)。道具の switch windowsOnePassword で on/off (minimum では
    // off)。版は固定しない (1Password が自分で上げる)。MSIX (Get-AppxPackage) か 1Password.exe (旧来の exe・machine スコープの MSI) があれば
    // ps1 は 0 を返し、入っていなければ 3 で、runner は -IfMissing で winget の MSIX を入れる (このユーザーに入るので UAC は出ない)。MSIX を
    // 読めず exe も無いときは 2 (入っているか分からないので入れにいかない)。-Check は 0 か 3 か 2 (1 は返さない)
    Ps1Spec {
        id: "1password",
        order: 97,
        title: "1Password のデスクトップアプリを入っていなければ入れる (MSIX。版は固定しない。1Password が自分で上げる)",
        gate: Gate::Tool("windowsOnePassword"),
        script: "win/1password/Install-1Password.ps1",
        command: "Install-1Password",
        subject: "Windows の 1Password",
        package: "1Password (winget の AgileBits.1Password の MSIX)",
        header: Header::Contains("1Password (winget の AgileBits.1Password"),
        check_secs: 120,
        // msixbundle は約 200 MB
        install_secs: 1200,
        policy: Policy::Warn,
        uac: false,
        ok_text: "Windows の 1Password は入っています (版は 1Password が自分で上げる)。",
        installed: &[
            // サインインは手でする、の案内は ps1 の出力 (上に流れている) に入っている (重ねて出さない)
            "Windows に 1Password (MSIX) を入れました (版は 1Password が自分で上げる)。",
        ],
        synced: &[],
        manual_fix: &["上の出力を見て、PowerShell で Install-1Password を打つ"],
        sync_fix: &[
            "入れるには PowerShell で Install-1Password を打つか、dotfiles apply --steps 1password を流し直す",
        ],
        releases_file: None,
        ssh_relay: false,
        sshd_keys: false,
        one_password: false,
        link_picker: false,
        pjpd: false,
        missing_blocked: None,
        output_fixes: &[],
        install_notice: Some(
            "Windows に 1Password (winget の AgileBits.1Password の MSIX) が入っていないので、そのときの最新版を入れます (Install-1Password.ps1 -IfMissing。1200 秒まで待ちます)。",
        ),
        sync_notice: None,
        check_hang: None,
        leftover: None,
        notices: &[],
        alerts: &[],
    },
];

/// ps1 の締めの行から読んだ、直すこと。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Verdict {
    install: bool,
    sync: bool,
    path: bool,
    /// 版は揃っていて、SSH の中継だけが違う (`ssh_relay` の手順の「⚠️ SSH の中継が揃っていない」)
    relay: bool,
}

fn read_verdict(spec: &Ps1Spec, lines: &[String]) -> Verdict {
    let has = |s: &str| lines.iter().any(|l| l.contains(s));
    Verdict {
        install: has(&format!("→ {} で入れる", spec.command)),
        sync: has(&format!("→ {} で揃える", spec.command)),
        path: has("→ ※ の手順で直す"),
        relay: spec.ssh_relay && has(RELAY_ONLY_MARK),
    }
}

pub struct Ps1Step(pub &'static Ps1Spec);

/// link-picker の手順 (`Ps1Spec::link_picker`) に渡す、ホストの値の `[linkPicker]` の引数。既定の msi と、足さない部品は渡さない。`quote` なら
/// 値を一重引用符で囲む (`-Command` の本文に入れる形。手で打つ -Check の案内には囲まない形)
fn link_picker_args(host: &HostValues, quote: bool) -> String {
    let mut a = String::new();
    if host.link_picker_install_method() == "zip" {
        a.push_str(if quote {
            " -Method 'zip'"
        } else {
            " -Method zip"
        });
    }
    if host.link_picker_desktop_shortcut() {
        a.push_str(" -DesktopShortcut");
    }
    if host.link_picker_user_path() {
        a.push_str(" -UserPath");
    }
    a
}

/// pJPD の手順 (`Ps1Spec::pjpd`) に渡す、ホストの値の `[pjpd]` の引数。既定の msi と `jsonDispatcher = true` は渡さない。`quote` なら
/// 値を一重引用符で囲む (`-Command` の本文に入れる形。手で打つ -Check の案内には囲まない形)
fn pjpd_args(host: &HostValues, quote: bool) -> String {
    let mut a = String::new();
    if host.pjpd_install_method() == "zip" {
        a.push_str(if quote {
            " -Method 'zip'"
        } else {
            " -Method zip"
        });
    }
    if !host.pjpd_json_dispatcher() {
        a.push_str(" -JsonDispatcher $false");
    }
    a
}

/// PowerShell の一重引用符の中に入れる。`'` と、PowerShell が `'` と同じに読む U+2018〜U+201B (‘ ’ ‚ ‛) は、どれも重ねる。
pub fn ps_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
    }
    out
}

// dotfiles-ref.LINT.IfChange(runner-command)
/// pwsh (無ければ Windows PowerShell) で ps1 を流すコマンド。`script_args` は ps1 に渡す引数 (`" -Check"` など。空なら揃える)。
pub fn powershell_command(
    shell: PathBuf,
    script: &str,
    script_args: &str,
    timeout: Duration,
) -> CommandSpec {
    let command = format!(
        "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $global:LASTEXITCODE = 2; & '{}'{script_args}; exit $LASTEXITCODE",
        ps_quote(script)
    );
    CommandSpec::new(shell)
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-Command")
        .arg(command)
        // 親プロセス環境に古い DOTFILES_WINGET_CACHE_FILE が残っていても Phase 2 Apply / --jobs 1 へ継承させない
        // (Phase 1 並列 Check でキャッシュを使う場合のみ、呼び出し側が後から .env(WINGET_CACHE_ENV, path) で上書きする)
        .env_remove(WINGET_CACHE_ENV)
        .timeout(timeout)
}
// dotfiles-ref.LINT.ThenChange(win/link-picker/Test-InstallLinkPicker.ps1:runner-command)

/// PowerShell の本文を `-EncodedCommand` に渡す形 (UTF-16LE の base64) にする。複数行で `"` を含む本文 (C# の `DllImport("user32.dll")` など) を、
/// コマンドラインの引用符の扱いに左右されずに渡すため (WSL の fancyzones・international も `-EncodedCommand`)。
pub fn encode_command(script: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.len();
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let v = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= n {
                out.push(TABLE[((v >> (18 - 6 * i)) & 0x3f) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Windows PowerShell (`powershell`。無ければ pwsh) で PowerShell の本文を流すコマンド (`-NoProfile -NonInteractive -OutputFormat Text
/// -EncodedCommand`。WSL の fancyzones と同じ引数)。`-OutputFormat Text` で pwsh はエラーを平文で出すが、Windows PowerShell 5.1 は
/// `-EncodedCommand` で起こして stderr を写すと、付けてもエラー・警告・進み具合を CLIXML で返す (Windows の CI で確かめた)。人に見せる行は
/// [`plain_lines`] で平文に直す。
pub fn encoded_command(shell: PathBuf, script: &str, timeout: Duration) -> CommandSpec {
    CommandSpec::new(shell)
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-OutputFormat")
        .arg("Text")
        .arg("-EncodedCommand")
        .arg(encode_command(script))
        .timeout(timeout)
}

/// PowerShell の出力の行のうち、Windows PowerShell 5.1 が stderr に返す CLIXML (`#< CLIXML` の行と、`<Objs …>` で始まる 1 行) を、平文の
/// 行に直す (`-Command` で起こしたときに出る形。WSL の PowerToys の `2>&1` の写しに近づける)。エラーの文はそのまま、警告などは
/// `WARNING: ` のような頭を付ける。進み具合 (`Preparing modules for first use.` など) は落とす (平文でも、写した出力には出ない)。ほかの行は
/// そのまま。
pub fn plain_lines(lines: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for line in lines {
        let t = line.trim_end_matches('\r');
        if t == "#< CLIXML" {
            continue;
        }
        if t.starts_with("<Objs ") && t.contains("schemas.microsoft.com/powershell") {
            let text = clixml_text(t);
            if text.is_empty() {
                continue;
            }
            let text = text.strip_suffix('\n').unwrap_or(&text);
            out.extend(
                text.split('\n')
                    .map(|l| l.trim_end_matches('\r').to_string()),
            );
            continue;
        }
        out.push(line.clone());
    }
    out
}

/// CLIXML の 1 行から、流れ (`<S S="Error">` など) の文をつなげて取り出す。進み具合などの `<Obj>` は飛ばす。
fn clixml_text(xml: &str) -> String {
    let mut text = String::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<S S=\"") {
        rest = &rest[i + "<S S=\"".len()..];
        let Some(q) = rest.find("\">") else { break };
        let stream = &rest[..q];
        rest = &rest[q + 2..];
        let end = rest.find("</S>").unwrap_or(rest.len());
        let mut s = clixml_unescape(&rest[..end]);
        rest = &rest[(end + "</S>".len()).min(rest.len())..];
        if !stream.eq_ignore_ascii_case("error") {
            s = format!("{}: {s}", stream.to_ascii_uppercase());
            if !s.ends_with('\n') {
                s.push('\n');
            }
        }
        text.push_str(&s);
    }
    text
}

/// CLIXML の文を戻す: XML の実体参照 (`&lt;`・`&#10;` など) と、PowerShell の `_xHHHH_` (UTF-16 の 1 単位。改行は `_x000D__x000A_`)。
fn clixml_unescape(s: &str) -> String {
    fn push(c: char, units: &mut Vec<u16>) {
        let mut buf = [0u16; 2];
        units.extend_from_slice(c.encode_utf16(&mut buf));
    }
    let mut units: Vec<u16> = Vec::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if c == '&' {
            let entity = rest[1..]
                .find(';')
                .filter(|&end| end <= 10)
                .and_then(|end| {
                    let name = &rest[1..1 + end];
                    let ch = match name {
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "amp" => Some('&'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        _ => name
                            .strip_prefix("#x")
                            .or_else(|| name.strip_prefix("#X"))
                            .filter(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_hexdigit()))
                            .and_then(|h| u32::from_str_radix(h, 16).ok())
                            .or_else(|| {
                                name.strip_prefix('#')
                                    .filter(|d| {
                                        !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())
                                    })
                                    .and_then(|d| d.parse::<u32>().ok())
                            })
                            .and_then(char::from_u32),
                    };
                    ch.map(|ch| (ch, end + 2))
                });
            if let Some((ch, len)) = entity {
                push(ch, &mut units);
                rest = &rest[len..];
                continue;
            }
        }
        let b = rest.as_bytes();
        if c == '_'
            && b.get(1) == Some(&b'x')
            && b.get(2..6)
                .is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit))
            && b.get(6) == Some(&b'_')
            && let Ok(u) = u16::from_str_radix(&rest[2..6], 16)
        {
            units.push(u);
            rest = &rest[7..];
            continue;
        }
        push(c, &mut units);
        rest = &rest[c.len_utf8()..];
    }
    String::from_utf16_lossy(&units)
}

/// Windows PowerShell 5.1 (`powershell`)、無ければ pwsh。WSL が `powershell.exe` で流す本文 (PowerToys の停止・起動・イベント、FancyZones の
/// ディスプレイ) を流す口。
pub fn find_windows_powershell(ctx: &Ctx) -> Option<PathBuf> {
    ctx.sys
        .which("powershell")
        .or_else(|| ctx.sys.which("pwsh"))
}

/// 試験で、`-EncodedCommand` の引数を本文に戻す。
#[cfg(test)]
pub fn decode_command(spec: &CommandSpec) -> Option<String> {
    let args = spec.args_lossy();
    let i = args.iter().position(|a| a == "-EncodedCommand")?;
    let text = args.get(i + 1)?;
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let mut bytes = Vec::new();
    for chunk in text.as_bytes().chunks(4) {
        let pad = chunk.iter().filter(|&&c| c == b'=').count();
        let mut v = 0u32;
        for &c in chunk {
            v = (v << 6) | if c == b'=' { 0 } else { val(c)? };
        }
        let three = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
        bytes.extend_from_slice(&three[..3 - pad]);
    }
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)]))
        .collect();
    String::from_utf16(&units).ok()
}

/// PATH の pwsh、無ければ Windows PowerShell。
pub fn find_powershell(ctx: &Ctx) -> Option<PathBuf> {
    ctx.sys
        .which("pwsh")
        .or_else(|| ctx.sys.which("powershell"))
}

/// コマンドを流し、出力を字下げして流しながら、色を落とした写しを返す。
pub fn run_streaming(ctx: &mut Ctx, spec: &CommandSpec) -> RunResult {
    let sys = ctx.sys;
    let out = &mut *ctx.out;
    let mut r = sys.run(spec, &mut |l| {
        let _ = writeln!(out, "    {}", strip_ansi(l));
    });
    r.output = r.output.iter().map(|l| strip_ansi(l)).collect();
    r
}

impl Ps1Step {
    fn script_name(&self) -> &'static str {
        self.0.script.rsplit('/').next().unwrap_or(self.0.script)
    }

    fn args(&self, ctx: &Ctx, base: &str) -> String {
        let mut a = base.to_string();
        if let Some(file) = self.0.releases_file {
            let rel = ctx.repo_path(file);
            a.push_str(&format!(
                " -ReleasesFile '{}'",
                ps_quote(&rel.to_string_lossy())
            ));
        }
        if self.0.ssh_relay {
            a.push_str(&format!(
                " -SshRelay '{}'",
                ctx.host.ssh_relay().unwrap_or("off")
            ));
            if ctx.host.op_reason_install_method() == "zip" {
                a.push_str(" -Method 'zip'");
            }
            if ctx.host.op_reason_powershell_entry() {
                a.push_str(" -PowerShellEntry");
            }
        }
        if self.0.link_picker {
            a.push_str(&link_picker_args(&ctx.host, true));
        }
        if self.0.pjpd {
            a.push_str(&pjpd_args(&ctx.host, true));
        }
        if self.without_one_password(&ctx.host) {
            a.push_str(NO_ONE_PASSWORD);
        }
        a
    }

    /// 1Password の鍵を確かめる手順 (`one_password`) で、このホストが 1Password を使わない (道具の switch onePassword が off) か
    fn without_one_password(&self, host: &HostValues) -> bool {
        self.0.one_password && !host.tool("onePassword")
    }

    /// 直し方: 出力の印 (`output_fixes`) に当たればそれ、無ければ `default`。1Password を使わないホストの openssh は、手で打つコマンド (`<command> を打つ`・
    /// `<command> -IfMissing を打つ`) に -NoOnePassword を添える。`link_picker` の手順は、手で打つコマンド (`<command> を打つ`) に、ホストの値の
    /// `[linkPicker]` の引数を添える (zip のホストに MSI の入れ方を案内しない)
    fn fixes(&self, host: &HostValues, lines: &[String], default: &[&'static str]) -> Vec<String> {
        let found = self
            .0
            .output_fixes
            .iter()
            .find(|(marker, _)| lines.iter().any(|l| l.contains(marker)));
        let mut picked: Vec<String> = match found {
            Some((_, fix)) => vec![fix.to_string()],
            None => default.iter().map(|n| n.to_string()).collect(),
        };
        if self.0.link_picker {
            let command = self.0.command;
            let args = link_picker_args(host, false);
            picked = picked
                .into_iter()
                .map(|n| {
                    n.replace(
                        &format!("{command} を打つ"),
                        &format!("{command}{args} を打つ"),
                    )
                })
                .collect();
        }
        if self.0.pjpd {
            let command = self.0.command;
            let args = pjpd_args(host, false);
            picked = picked
                .into_iter()
                .map(|n| {
                    n.replace(
                        &format!("{command} を打つ"),
                        &format!("{command}{args} を打つ"),
                    )
                })
                .collect();
        }
        if !self.without_one_password(host) {
            return picked;
        }
        let command = self.0.command;
        picked
            .into_iter()
            .map(|n| {
                n.replace(
                    &format!("{command} -IfMissing を打つ"),
                    &format!("{command} -IfMissing{NO_ONE_PASSWORD} を打つ"),
                )
                .replace(
                    &format!("{command} を打つ"),
                    &format!("{command}{NO_ONE_PASSWORD} を打つ"),
                )
            })
            .collect()
    }

    /// 締めの行 (⚠️ で始まる行) があり、どれも人が切り替える設定 (`alerts`) の印のものか (1 のわけが、それだけ)
    fn alerts_only(&self, lines: &[String]) -> bool {
        let mut verdicts = lines.iter().filter(|l| l.starts_with("⚠️")).peekable();
        verdicts.peek().is_some()
            && verdicts.all(|l| self.0.alerts.iter().any(|m| l.contains(m.mark)))
    }

    /// 出力に当たった、人が切り替える設定 (`alerts`) の印ごとの直すことがある行 (⚠)
    fn alert_outcomes(&self, lines: &[String]) -> Vec<Outcome> {
        self.0
            .alerts
            .iter()
            .filter(|m| m.found(lines))
            .map(|m| m.outcome(Kind::Manual))
            .collect()
    }

    /// 手で打つ -Check (SSH の中継を渡す手順で中継が on なら、そのモードも添える)
    fn manual_command(&self, ctx: &Ctx) -> String {
        let mut relay = match ctx.host.ssh_relay() {
            Some(m) if self.0.ssh_relay => format!(" -SshRelay {m}"),
            _ => String::new(),
        };
        if self.0.ssh_relay {
            if ctx.host.op_reason_install_method() == "zip" {
                relay.push_str(" -Method zip");
            }
            if ctx.host.op_reason_powershell_entry() {
                relay.push_str(" -PowerShellEntry");
            }
        }
        if self.0.link_picker {
            relay.push_str(&link_picker_args(&ctx.host, false));
        }
        if self.0.pjpd {
            relay.push_str(&pjpd_args(&ctx.host, false));
        }
        format!(
            "[段 1: コマンド] PowerShell で {} -Check{relay} を打つと、同じことを確かめられる",
            self.0.command
        )
    }

    /// `-Check` が見せた状態から、apply がすること (`None` は揃っている・知らせるだけ・確かめられない)。
    fn plan(&self, code: Option<i32>, header: bool, v: Verdict, lines: &[String]) -> Plan {
        let s = self.0;
        match (code, header) {
            (Some(0), _) => Plan::Ok,
            (Some(3), true) => {
                if let Some(marker) = s.missing_blocked
                    && lines.iter().any(|l| l.contains(marker))
                {
                    Plan::Blocked
                } else {
                    Plan::Install
                }
            }
            // ps1 も runner も直さないもの (claude-desktop の旧来の exe の Claude) が残っている。手順の Policy によらず、その行を出す
            (Some(1), true) if s.leftover.is_some_and(|m| m.found(lines)) => Plan::Leftover,
            // 1 のわけが、人が切り替える設定 (claude-desktop のシステムトレイ・スタートアップ時に実行) だけ。版は揃っている (設定の行は
            // run_ps1 が後ろに足す)
            (Some(1), true) if self.alerts_only(lines) => Plan::Ok,
            (Some(1), true) => match s.policy {
                Policy::Warn => Plan::Warn,
                Policy::IfMissing => Plan::SyncIfMissing,
                Policy::Replace => Plan::Sync,
                Policy::Sync => {
                    if v.sync {
                        Plan::Sync
                    } else {
                        Plan::PathOnly
                    }
                }
            },
            _ => Plan::CheckFailed,
        }
    }
}

/// `-Check` の後に apply がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    Ok,
    /// 入れる (`-IfMissing`。op-reason は引数なし)
    Install,
    /// 入っていないが、入れられない (固定した版が winget に無い)
    Blocked,
    /// 引数なしで揃える
    Sync,
    /// `-IfMissing` で揃える (herdr-app)
    SyncIfMissing,
    /// 知らせるだけ
    Warn,
    /// PATH のずれだけ (知らせるだけ)
    PathOnly,
    /// ps1 も runner も直さないもの (`Ps1Spec::leftover`) が残っている (知らせるだけ)
    Leftover,
    /// 確かめられなかった
    CheckFailed,
}

impl Step for Ps1Step {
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
        // sshd: ps1 を流す前に鍵の写し・ユーザーと送り元の写し・tailnet から開けるポートの写しを揃える (PowerShell が無いときも。WSL の wrapper と
        // 同じ)。-Check は写しの今の中身で確かめる
        let mut out = if self.0.sshd_keys {
            let mut o = super::sshd_keys::sync(ctx, mode);
            o.extend(super::sshd_allow::sync(ctx, mode));
            o.extend(super::sshd_ports::sync(ctx, mode));
            o
        } else {
            Vec::new()
        };
        out.extend(self.run_ps1(ctx, mode));
        out
    }

    fn winget_needs(&self) -> WingetNeeds {
        match self.0.id {
            "winget" => WingetNeeds {
                version: true,
                ..WingetNeeds::default()
            },
            "ntn" | "ghq" | "fzf" | "starship" | "mise" | "agy" => WingetNeeds {
                version: true,
                pins: true,
                direct_winget: true,
                ..WingetNeeds::default()
            },
            "google-ime-install" | "openssh" | "tailscale" | "t3-code" | "thorium" | "orca"
            | "glab" | "aws-cli" | "claude-desktop" => WingetNeeds {
                pins: true,
                direct_winget: true,
                ..WingetNeeds::default()
            },
            _ => WingetNeeds::default(),
        }
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }

    /// 書くのは -Check が入れる・揃えると出したとき (`act`) と、sshd の写しに差があるとき (写しの行は消える) だけで、どちらも行が
    /// -Check と変わる。行が同じなら何も書いていない
    fn apply_changed(&self, checked: &[Outcome], applied: &[Outcome]) -> bool {
        changed_unless_same(checked, applied)
    }

    fn apply_after_steps(&self) -> &'static [&'static str] {
        match self.0.id {
            "sshd" => &["openssh"],
            "google-ime-install" | "openssh" | "tailscale" | "claude-code" | "ntn" | "t3-code"
            | "claude-desktop" | "ghq" | "fzf" | "starship" | "mise" | "agy" | "thorium"
            | "orca" | "glab" | "aws-cli" | "codex" => &["winget"],
            _ => &[],
        }
    }
}

impl Ps1Step {
    fn run_ps1(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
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
                    .note(self.manual_command(ctx)),
            ];
        };
        let script_str = script.to_string_lossy().into_owned();
        let mut check = powershell_command(
            shell.clone(),
            &script_str,
            &self.args(ctx, " -Check"),
            Duration::from_secs(s.check_secs),
        );
        if !mode.writes()
            && self.winget_needs().any_cache()
            && let Some(path) = ctx.sys.cache().and_then(|c| c.winget_cache_path(ctx.sys))
        {
            check = check.env(WINGET_CACHE_ENV, path.as_os_str());
        }
        let r = run_streaming(ctx, &check);
        let header = s.header.found(&r.output);
        let v = read_verdict(s, &r.output);
        if r.exit == Exit::TimedOut {
            return vec![
                Outcome::new(
                    Kind::Failed,
                    format!(
                        "{} -Check が {} 秒たっても終わらなかった (時間切れ。{})",
                        self.script_name(),
                        s.check_secs,
                        s.check_hang
                            .unwrap_or("winget の応答が止まっているかもしれない")
                    ),
                )
                .note(self.manual_command(ctx)),
            ];
        }
        let plan = self.plan(r.code(), header, v, &r.output);
        let name = self.script_name();
        let mut out = match plan {
            Plan::Ok => {
                ctx.say(s.ok_text);
                vec![Outcome::new(Kind::Ok, "揃っている")]
            }
            Plan::Leftover => s
                .leftover
                .map_or_else(Vec::new, |m| vec![m.outcome(Kind::Manual)]),
            Plan::CheckFailed => {
                let why = match &r.exit {
                    Exit::SpawnFailed(e) => format!("起こせなかった: {e}"),
                    Exit::Code(c) if !header => format!("終了コード {c}。状態の表が出ていない"),
                    Exit::Code(c) => format!("終了コード {c}"),
                    _ => "終了コードが無い".to_string(),
                };
                vec![
                    Outcome::new(
                        Kind::Failed,
                        format!("{name} -Check で確かめられなかった ({why})"),
                    )
                    .note(self.manual_command(ctx)),
                ]
            }
            Plan::Blocked => {
                let mut o = Outcome::new(
                    Kind::Manual,
                    format!(
                        "入っていないが、固定した版が winget に無いので入れられない ({name} の -Version)"
                    ),
                );
                for n in self.fixes(
                    &ctx.host,
                    &r.output,
                    &["上の出力の ⚠️ の行の手順で -Version を winget にある版へ変える"],
                ) {
                    o = o.note(n);
                }
                vec![o]
            }
            Plan::Warn | Plan::PathOnly => self.warn(&ctx.host, plan, &r.output),
            Plan::Install | Plan::Sync | Plan::SyncIfMissing => {
                let (args, label) = match plan {
                    // Install-OpReason.ps1 は -IfMissing を持たない (引数なしで入れる)
                    Plan::Install if s.policy == Policy::Replace => ("", "入れる"),
                    Plan::Install => (" -IfMissing", "入れる"),
                    Plan::Sync => ("", "揃える"),
                    _ => (" -IfMissing", "揃える"),
                };
                let shown = format!("{name}{args}");
                // 版は揃っていて SSH の中継だけが違う (入れ替えずに task と中継を揃える)
                let relay_only = plan == Plan::Sync && v.relay;
                match mode {
                    Mode::Check => vec![self.pending_outcome(plan, relay_only, &shown)],
                    Mode::DryRun { .. } => {
                        ctx.say(format!("[dry-run] {shown} を流す ({label})"));
                        vec![self.pending_outcome(plan, relay_only, &shown)]
                    }
                    Mode::Apply { .. } => self.act(ctx, shell, &script_str, plan, relay_only, args),
                }
            }
        };
        // 人が切り替える設定 (claude-desktop のシステムトレイ・スタートアップ時に実行が on) と、知らせるだけの印 (仮想マシン プラットフォームが
        // off)。ps1 が動いて状態の表が出たときだけ。入れた・揃えたときの設定の行は、打った後の出力から act が足す
        if header && plan != Plan::CheckFailed {
            let acted = matches!(mode, Mode::Apply { .. })
                && matches!(plan, Plan::Install | Plan::Sync | Plan::SyncIfMissing);
            if !acted {
                out.extend(self.alert_outcomes(&r.output));
            }
            out.extend(
                s.notices
                    .iter()
                    .filter(|m| m.found(&r.output))
                    .map(|m| m.outcome(Kind::Info)),
            );
        }
        out
    }
}

impl Ps1Step {
    /// apply の前の行 (check・dry-run)
    fn pending_outcome(&self, plan: Plan, relay_only: bool, shown: &str) -> Outcome {
        match plan {
            Plan::Install => Outcome::new(
                Kind::Missing,
                format!("入っていない → apply で入れる ({shown})"),
            ),
            _ if relay_only => Outcome::new(
                Kind::Fix,
                format!("{RELAY_PENDING} → apply で揃える ({shown})"),
            ),
            _ => Outcome::new(
                Kind::Fix,
                format!("固定した版と揃っていない → apply で揃える ({shown})"),
            ),
        }
    }

    /// 知らせるだけの行
    fn warn(&self, host: &HostValues, plan: Plan, lines: &[String]) -> Vec<Outcome> {
        let s = self.0;
        // 出力の印 (fzf の「MSI の fzf (machine スコープ) が入っている」・winget の portable の道具の「昇格した PowerShell では winget が … を
        // 入れない」) に当たれば、その印を見出しにして直し方を出す
        let marker = s
            .output_fixes
            .iter()
            .find(|(m, _)| lines.iter().any(|l| l.contains(m)))
            .map(|(m, _)| *m);
        let marked = |m: &str| format!("{m} ({} -Check の ※ の行。runner は直さない)", s.command);
        match plan {
            Plan::PathOnly => {
                // 印が無ければ PATH のずれの見出しと manual_fix
                let text = match marker {
                    Some(m) => marked(m),
                    None => format!(
                        "PATH で引かれるものが winget のものではない ({} -Check の ※ の行)",
                        s.command
                    ),
                };
                let mut o = Outcome::new(Kind::Manual, text);
                for n in self.fixes(host, lines, s.manual_fix) {
                    o = o.note(n);
                }
                vec![o]
            }
            _ => {
                let mut o = Outcome::new(
                    Kind::Manual,
                    "固定した版と揃っていない → ※ の手順で直す (runner は揃えない)",
                );
                for n in self.fixes(host, lines, s.manual_fix) {
                    o = o.note(n);
                }
                vec![o]
            }
        }
    }

    /// apply で入れる・揃える。打った後の終了コードと締めの行で行を決める。
    fn act(
        &self,
        ctx: &mut Ctx,
        shell: PathBuf,
        script: &str,
        plan: Plan,
        relay_only: bool,
        args: &str,
    ) -> Vec<Outcome> {
        let s = self.0;
        let name = self.script_name();
        let installing = plan == Plan::Install;
        match (installing, s.install_notice, s.sync_notice) {
            _ if relay_only => ctx.say(RELAY_NOTICE),
            (true, Some(n), _) | (false, _, Some(n)) => ctx.say(n),
            (true, None, _) => ctx.say(format!(
                "Windows に {} が入っていないので、固定した版を入れます ({name}{args}。{} 秒まで待ちます)。",
                s.package, s.install_secs
            )),
            (false, _, None) => ctx.say(format!(
                "{} が固定した版と揃っていないので、揃えます ({name}{args}。{} 秒まで待ちます)。",
                s.subject, s.install_secs
            )),
        }
        let full_args = self.args(ctx, args);
        let did = if installing { "入れ" } else { "揃え" };
        let shown = if s.uac {
            ctx.say(
                "Windows のデスクトップに UAC の確認が出ます。出たら「はい」を押してください。",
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
        let spec = powershell_command(
            shell,
            script,
            &full_args,
            Duration::from_secs(s.install_secs),
        );
        let r = run_streaming(ctx, &spec);
        if let Some(shown) = shown {
            shown.close(ctx);
        }
        let v = read_verdict(s, &r.output);
        if r.exit == Exit::TimedOut {
            let mut o = Outcome::new(
                Kind::Failed,
                format!(
                    "{}られなかった ({} 秒待っても終わらない)",
                    did, s.install_secs
                ),
            );
            if s.uac {
                o = o.note(UAC_LEFT);
            }
            for n in self.fixes(&ctx.host, &r.output, s.sync_fix) {
                o = o.note(n);
            }
            return vec![o];
        }
        let code = r.code();
        // 1 のわけが人の切り替える設定 (`alerts`) だけなら入った扱い (claude-desktop の、まだ開いていない Claude のシステムトレイは既定で on)
        let alerts_only = code == Some(1) && self.alerts_only(&r.output);
        if code == Some(0) || alerts_only {
            if relay_only {
                ctx.say(RELAY_SYNCED);
            } else {
                for l in if installing { s.installed } else { s.synced } {
                    ctx.say(*l);
                }
                // 1Password の鍵の確かめ方は、1Password を使うホストでだけ添える
                if installing && s.one_password && !self.without_one_password(&ctx.host) {
                    ctx.say(ONE_PASSWORD_INSTALLED);
                }
            }
            let mut out = vec![Outcome::new(Kind::Ok, format!("{did}た"))];
            out.extend(self.alert_outcomes(&r.output));
            return out;
        }
        // Sync: 版と pin は揃ったが、PATH のずれだけが残った
        if s.policy == Policy::Sync && code == Some(1) && v.path && !v.sync && !v.install {
            let mut o = Outcome::new(
                Kind::Manual,
                format!(
                    "版と pin は揃ったが、PATH で引かれるものが winget のものではない ({} -Check の ※ の行)",
                    s.command
                ),
            );
            for n in self.fixes(&ctx.host, &r.output, s.manual_fix) {
                o = o.note(n);
            }
            return vec![o];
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
        for n in self.fixes(&ctx.host, &r.output, s.sync_fix) {
            o = o.note(n);
        }
        if v.path && s.policy == Policy::Sync {
            for n in s.manual_fix {
                o = o.note(*n);
            }
        }
        vec![o]
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること (もとの WSL の script の分かれ道と同じ)
    //!
    //! - 0 は揃っている。check と dry-run は -Check だけを打つ (dry-run は打つはずのものを出す)
    //! - 3 は apply で -IfMissing を打つ。google-ime-install・tailscale は、固定した版が winget に無ければ打たずに知らせる
    //! - 1 は手順ごと: ntn・claude-code は「→ … で揃える」なら引数なしで揃え、PATH のずれだけなら知らせる。herdr-app は -IfMissing で
    //!   揃える。openssh・sshd・tailscale・type-clipboard・google-ime-install は知らせるだけ
    //! - tailscale は道具の switch (windowsTailscale) で on/off し、入れた後にログインは手でと出す (入っている版の方が新しいときは ps1 が 0)
    //! - sshd は道具の switch (windowsSshd) で on/off し、3 は UAC を先に知らせて -IfMissing で入れる。1 は知らせるだけで、揃える前に人が
    //!   直すこと (OpenSSH が無い・Windows の機能の OpenSSH Server がある・書けないユーザー名・鍵の写しの読めない行・拒否の規則が効かない
    //!   プロファイル・サービスの無い sshd.exe) はその直し方を出す。入れかけで止まったら、引数なしの Install-Sshd を案内する
    //! - sshd は、ps1 を流す前にホストの値の [sshd] authorizedKeys から鍵の写しを置き (apply。PowerShell が無くても)、check は差の行を
    //!   前に足す。鍵の写しの読めない行の直し方は TOML と dotfiles apply。ps1 にも手で打つ -Check にも、写しを置く者の印 (前の -KeysFrom) は
    //!   渡さない (写しの置き方は `sshd_keys`)
    //! - sshd は、ps1 を流す前にホストの値の [sshd] allowUsers・allowFrom からユーザーと送り元の写しも置き
    //!   (apply。PowerShell が無くても。鍵の写しの後)、check は差の行を前に足す。写しの読めない値の直し方は、写しを置き直す dotfiles apply
    //!   (写しの置き方は `sshd_allow`)
    //! - link-picker は道具の switch (windowsLinkPicker) で on/off し、3 も 1 も引数なしで流す (ホストの値の [linkPicker] の -Method zip・
    //!   -DesktopShortcut・-UserPath だけ。-Check にも手で打つ -Check の案内にも)。締めの行が登録と既定のブラウザ (人の切り替える設定) だけなら
    //!   揃っている扱い (入れた後も入った扱い) で ⚠ を足し、確かめられない ※ の印は · にする
    //! - op-reason は道具の switch (onePassword) で on/off し、3 も 1 (締めの行を見ない) も -SshRelay だけで流す (ps1 は -IfMissing を持たない)。
    //!   -SshRelay は、-Check にも揃える流れにも、SSH の中継の switch (opReasonSshRelay) が on ならモード (per-call・show-only)、off なら off を
    //!   渡す (check も同じ)。ほかの手順には渡さない。版は揃っていて中継だけが違えば (ps1 の「SSH の中継が
    //!   揃っていない」)、行と前に出す行を中継の字にする。手で打つ -Check にも中継のモードを添える。前に出す行は手順の字 (無い手順は型の字と
    //!   待つ秒数)、-Check の時間切れに winget の見込みを添えない。本物の Install-OpReason.ps1 で流す試験は `op_reason_ps1`
    //! - openssh は道具の switch (windowsOpenssh) で on/off する (minimum では off。Windows に初めからある OpenSSH のまま)
    //! - openssh は、1Password を使わないホスト (道具の switch onePassword が off) では -Check にも入れる流れにも -NoOnePassword を渡し、入れた後の
    //!   1Password の行を出さず、手で打つ直し方のコマンドにも -NoOnePassword を添える。on のホストは渡さず、入れた後に 1Password の行を出す
    //! - ghq・fzf・starship・mise は Windows にしか無い手順で、いつも on。ntn と同じく 3 は -IfMissing で入れ、「→ … で揃える」なら引数なしで揃え、
    //!   PATH のずれだけなら知らせる。fzf・starship は MSI の締めの行 (「→ ※ の手順で直す」だけ) なら打たずに知らせ、MSI の外し方を出す
    //! - codex は Windows にしか無い手順で、道具の switch (windowsCodex) で on/off。-Check にも入れる・揃える流れにも clone の
    //!   nix/pkgs/codex/releases.json を -ReleasesFile で渡す。fzf と同じく 3 は -IfMissing で入れ、「→ Install-Codex で揃える」(版のずれ・
    //!   ユーザーの PATH・前に winget で入れたもの) なら引数なしで揃える。UAC は出さない。「→ ※ の手順で直す」だけ (PATH のずれ・昇格した会話で
    //!   前の winget のものを外せない・winget の記録の無い残り) なら打たずに知らせ、その印ごとの直し方を出す
    //! - chrome・1password は Windows にしか無い手順で、道具の switch (windowsChrome・windowsOnePassword) で on/off。版は固定しない。0 は
    //!   -Check だけ、3 は -IfMissing で入れ (chrome は UAC を先に知らせる)、入れる前の行は「そのときの最新版を入れます」。2 は確かめられなかった
    //! - claude-desktop は Windows にしか無い手順で、道具の switch (windowsClaudeDesktop) で on/off。3 は UAC を先に知らせて -IfMissing で
    //!   入れ (固定した版が winget に無ければ打たない)、1 は知らせるだけ。旧来の exe の Claude が残っている (締めの行。入っていなくても 1) なら、
    //!   check も apply もその外し方の行にして何も打たない。仮想マシン プラットフォームが off (出力の印) なら、状態の表が出たときだけ
    //!   知らせるだけの行 (·) を後ろに足す。Claude の設定のシステムトレイ・スタートアップ時に実行が on (締めの行の印。ps1 は版が揃って
    //!   いても 1 を返す) なら、印ごとの直すことがある行 (⚠) を足して何も打たず (dry-run も)、締めの行がそれだけなら揃っている扱い
    //!   (入れた後の 1 も入った扱い)。2 つの設定が読めなければ、知らせるだけの行 (·) を足す。ほかの手順は残りもの・知らせ・設定の印を
    //!   持たない
    //! - Windows にしか無い手順の ps1 は、runner が読む締めの行の文言 (Sync は「→ … で入れる」「→ … で揃える」「→ ※ の手順で直す」) と、
    //!   出力の印 (output_fixes・missing_blocked・leftover・notices・alerts) を持つ (WSL の wrapper との突き合わせの代わり)
    //! - 入れた後が 1 でも、ntn は PATH のずれだけなら知らせる
    //! - 見出しが無い・時間切れ・PowerShell が無い・ps1 が無いのは確かめられなかった
    //! - 2 フェーズ apply の「変えたか」: apply が何も打たなければ行は -Check と同じ (変えていない)、入れた・落ちたは違う行 (変えた)
    //! - PowerShell のコマンドの組み立て (UTF-8・$LASTEXITCODE = 2・' の重ね・herdr-app と codex の -ReleasesFile・pwsh が無ければ powershell)
    //! - -EncodedCommand の本文 (UTF-16LE の base64。PowerShell の [Convert]::ToBase64String と同じ字。本物の PowerShell が " と改行を含む本文を
    //!   そのまま流す (Windows))
    //! - 段の印: openssh・claude-desktop の ※ の行 (manual_fix・sync_fix・出力の印ごとの直し方・旧来の exe・知らせるだけの行・人が切り替える
    //!   設定) と UAC_LEFT は、頭に段の印を付ける

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::process::RunResult;
    use crate::testutil::{FakeSys, TempDir, ps1_code};
    use std::path::Path;

    fn spec(id: &str) -> &'static Ps1Spec {
        SPECS.iter().find(|s| s.id == id).unwrap()
    }

    /// 段の印: 新しい PC の流れで出る openssh・claude-desktop の ※ の行は、どれも頭に段の印 (report::TIERS) を付ける
    #[test]
    fn new_pc_ps1_notes_carry_a_tier() {
        for id in ["openssh", "claude-desktop"] {
            let s = spec(id);
            let mut notes: Vec<&str> = Vec::new();
            notes.extend(s.manual_fix.iter().copied());
            notes.extend(s.sync_fix.iter().copied());
            notes.extend(s.output_fixes.iter().map(|(_, f)| *f));
            for m in s.leftover.iter().chain(s.notices).chain(s.alerts) {
                notes.extend(m.notes.iter().copied());
            }
            assert!(!notes.is_empty(), "{id}");
            for n in notes {
                assert!(crate::report::note_tier(n).is_some(), "{id}: {n}");
            }
        }
        assert_eq!(crate::report::note_tier(UAC_LEFT), Some(3));
    }

    fn header_line(s: &Ps1Spec) -> String {
        match s.header {
            Header::Contains(h) => format!("  {h}) 0.1.0"),
            Header::LineStartsWith(h) => format!("{h}x) 0.1.0"),
        }
    }

    /// 偽の pwsh。`-Check` には check の (終了コード, 行) を、ほかには act の (終了コード, 行) を返す
    fn sys(check: (i32, Vec<String>), act: (i32, Vec<String>)) -> FakeSys {
        FakeSys::new(move |c| {
            let cmd = c.args_lossy().last().cloned().unwrap_or_default();
            let (code, lines) = if cmd.contains("' -Check") {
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

    fn run(id: &str, sys: &FakeSys, mode: Mode) -> (Vec<Outcome>, String, Vec<String>) {
        run_host(id, sys, mode, None)
    }

    /// `host` はホストの値の文 (None ならファイルが無いときの値)
    fn run_host(
        id: &str,
        sys: &FakeSys,
        mode: Mode,
        host: Option<&str>,
    ) -> (Vec<Outcome>, String, Vec<String>) {
        let t = TempDir::new("ps1");
        t.write(spec(id).script, "# ps1\n");
        let mut out = Vec::new();
        let groups = Groups::embedded().unwrap();
        let host = match host {
            Some(text) => crate::host::parse(text, Path::new("h.toml"), groups).unwrap(),
            None => HostValues::missing(Path::new("h.toml"), groups),
        };
        let outcomes = {
            let mut ctx = Ctx {
                repo: t.path().to_path_buf(),
                roots: Roots::from_home(Path::new("/h")),
                state_dir: t.path().join("state"),
                host,
                sys,
                out: &mut out,
            };
            Ps1Step(spec(id)).run(&mut ctx, mode)
        };
        let calls: Vec<String> = sys
            .calls()
            .iter()
            .map(|c| c.args_lossy().last().cloned().unwrap_or_default())
            .collect();
        (outcomes, String::from_utf8(out).unwrap(), calls)
    }

    const APPLY: Mode = Mode::Apply { force: false };

    fn ends(calls: &[String]) -> Vec<String> {
        calls
            .iter()
            .map(|c| {
                let after = c.rsplit_once(".ps1'").map(|(_, a)| a).unwrap_or("");
                after.split(';').next().unwrap_or("").trim().to_string()
            })
            .collect()
    }

    #[test]
    fn ok_runs_only_check() {
        let s = spec("ntn");
        let sys = sys(
            (0, vec![header_line(s), "※ winget に新しい版".into()]),
            (9, vec![]),
        );
        let (o, out, calls) = run("ntn", &sys, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃っている")]);
        assert_eq!(ends(&calls), vec!["-Check"]);
        assert!(out.contains("    ※ winget に新しい版"));
        assert!(out.contains("Windows の ntn は、dotfiles で固定した版に揃っています。"));
    }

    #[test]
    fn missing_installs_with_if_missing_only_in_apply() {
        let s = spec("ntn");
        let check = (
            3,
            vec![
                header_line(s),
                "⚠️ ntn が入っていない → Install-Ntn で入れる ⚠️".into(),
            ],
        );
        let sys1 = sys(check.clone(), (0, vec!["入れた".into()]));
        let (o, _, calls) = run("ntn", &sys1, Mode::Check);
        assert_eq!(o[0].kind, Kind::Missing);
        assert_eq!(
            o[0].text,
            "入っていない → apply で入れる (Install-Ntn.ps1 -IfMissing)"
        );
        assert_eq!(ends(&calls), vec!["-Check"]);

        let sys2 = sys(check.clone(), (0, vec![]));
        let (o, out, calls) = run("ntn", &sys2, Mode::DryRun { force: false });
        assert_eq!(o[0].kind, Kind::Missing);
        assert!(out.contains("[dry-run] Install-Ntn.ps1 -IfMissing を流す (入れる)"));
        assert_eq!(ends(&calls), vec!["-Check"]);

        let sys3 = sys(check, (0, vec!["入れた".into()]));
        let (o, out, calls) = run("ntn", &sys3, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"]);
        assert!(out.contains("Windows の ntn を入れました"));
    }

    /// 2 フェーズ apply の「変えたか」(`apply_changed`): -Check が揃っている・知らせるだけ・確かめられないなら、apply は何も打たずに -Check と
    /// 同じ行を返すので、変えていない (下流を確かめ直させない)。入れた・入れられなかった行は -Check の行と違い、変えたとみる
    #[test]
    fn apply_changes_only_when_it_acts() {
        let s = spec("ntn");
        let step = Ps1Step(s);
        let same = |check: (i32, Vec<String>)| {
            let sys = sys(check, (0, vec![]));
            let (checked, _, _) = run("ntn", &sys, Mode::Check);
            let (applied, _, calls) = run("ntn", &sys, APPLY);
            assert_eq!(
                ends(&calls),
                vec!["-Check", "-Check"],
                "apply も -Check だけ"
            );
            (checked, applied)
        };
        for check in [
            (0, vec![header_line(s)]),
            (
                1,
                vec![
                    header_line(s),
                    "⚠️ PATH の ntn が winget のものではない → ※ の手順で直す ⚠️".into(),
                ],
            ),
            (2, vec!["boom".into()]),
        ] {
            let (checked, applied) = same(check.clone());
            assert_eq!(checked, applied, "{check:?}");
            assert!(!step.apply_changed(&checked, &applied), "{check:?}");
        }
        let missing = (
            3,
            vec![
                header_line(s),
                "⚠️ ntn が入っていない → Install-Ntn で入れる ⚠️".into(),
            ],
        );
        for act in [
            (0, vec!["入れた".to_string()]),
            (1, vec!["落ちた".to_string()]),
        ] {
            let sys = sys(missing.clone(), act.clone());
            let (checked, _, _) = run("ntn", &sys, Mode::Check);
            let (applied, _, _) = run("ntn", &sys, APPLY);
            assert!(
                step.apply_changed(&checked, &applied),
                "{act:?}: {applied:?}"
            );
        }
    }

    #[test]
    fn sync_policy_syncs_drift_and_warns_path() {
        let s = spec("claude-code");
        let drift = (
            1,
            vec![
                header_line(s),
                "⚠️ Claude Code が固定した版・置き場所と揃っていない → Install-ClaudeCode で揃える ⚠️".into(),
            ],
        );
        // claude-code は clone の releases.json を -ReleasesFile で渡すので、その後ろを落として比べる
        let flags = |calls: &[String]| -> Vec<String> {
            ends(calls)
                .iter()
                .map(|e| match e.split_once("-ReleasesFile ") {
                    Some((head, _)) => head.trim().to_string(),
                    None => e.clone(),
                })
                .collect()
        };
        let sys1 = sys(drift.clone(), (0, vec![]));
        let (o, _, calls) = run("claude-code", &sys1, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")]);
        assert_eq!(flags(&calls), vec!["-Check", ""]);
        let sys1c = sys(drift, (0, vec![]));
        let (o, _, _) = run("claude-code", &sys1c, Mode::Check);
        assert_eq!(o[0].kind, Kind::Fix);
        assert_eq!(
            o[0].text,
            "固定した版と揃っていない → apply で揃える (Install-ClaudeCode.ps1)"
        );

        let path_only = (
            1,
            vec![
                header_line(s),
                "⚠️ PATH で dotfiles の claude より先に別の claude が引かれる → ※ の手順で直す ⚠️"
                    .into(),
            ],
        );
        let sys2 = sys(path_only, (0, vec![]));
        let (o, _, calls) = run("claude-code", &sys2, APPLY);
        assert_eq!(o[0].kind, Kind::Manual);
        assert_eq!(
            o[0].text,
            "PATH で dotfiles の claude より先に別の claude が引かれる (Install-ClaudeCode -Check の ※ の行。runner は直さない)"
        );
        assert!(
            o[0].notes[0].contains("%USERPROFILE%\\.local\\bin\\claude.exe"),
            "{:?}",
            o[0].notes
        );
        assert_eq!(flags(&calls), vec!["-Check"]);
    }

    #[test]
    fn sync_that_leaves_only_path_drift_is_manual() {
        let s = spec("ntn");
        let drift = (
            1,
            vec![
                header_line(s),
                "⚠️ 固定した版と揃っていない → Install-Ntn で揃える ⚠️".into(),
            ],
        );
        let after = (
            1,
            vec!["⚠️ PATH の ntn が winget のものではない → ※ の手順で直す ⚠️".into()],
        );
        let sys1 = sys(drift.clone(), after);
        let (o, _, _) = run("ntn", &sys1, APPLY);
        assert_eq!(o[0].kind, Kind::Manual);
        assert!(o[0].text.starts_with("版と pin は揃ったが"));
        let sys2 = sys(
            drift,
            (
                1,
                vec!["⚠️ ntn.exe が動いている → 止めてから Install-Ntn で揃える ⚠️".into()],
            ),
        );
        let (o, _, _) = run("ntn", &sys2, APPLY);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(o[0].text.starts_with("揃えられなかった (終了コード 1"));
        assert!(o[0].notes[0].contains("Install-Ntn"));
    }

    /// ghq・fzf・starship・mise: Windows にしか無い手順で、いつも on。ntn と同じく入れる・揃える・PATH のずれは知らせる
    #[test]
    fn ghq_fzf_starship_and_mise_sync_like_ntn() {
        for (id, command, name, path_owner, section) in [
            ("ghq", "Install-Ghq", "ghq", "winget のもの", "ghq・fzf"),
            (
                "fzf",
                "Install-Fzf",
                "fzf",
                "winget の portable のもの",
                "ghq・fzf",
            ),
            (
                "starship",
                "Install-Starship",
                "starship",
                "winget の portable のもの",
                "starship",
            ),
            (
                "mise",
                "Install-Mise",
                "mise",
                "winget の portable のもの",
                "mise",
            ),
        ] {
            let s = spec(id);
            assert_eq!(s.gate, Gate::Always, "{id}");
            assert_eq!(s.order, 97, "{id}");
            assert_eq!(s.policy, Policy::Sync, "{id}");
            // 3: -IfMissing で入れる (UAC は出ない)
            let sys1 = sys(
                (
                    3,
                    vec![
                        header_line(s),
                        format!("⚠️ {name} が入っていない → {command} で入れる ⚠️"),
                    ],
                ),
                (0, vec![]),
            );
            let (o, out, calls) = run(id, &sys1, APPLY);
            assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")], "{id}");
            assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"], "{id}");
            assert!(
                out.contains(&format!(
                    "Windows に {} が入っていないので、固定した版を入れます ({command}.ps1 -IfMissing。600 秒まで待ちます)。",
                    s.package
                )),
                "{out}"
            );
            assert!(!out.contains("UAC"), "{id}");
            assert!(
                out.contains(&format!("Windows の {name} を入れました")),
                "{id}"
            );
            // 1 (版か pin のずれ): 引数なしで揃える
            let sys2 = sys(
                (
                    1,
                    vec![
                        header_line(s),
                        format!("⚠️ 固定した版と揃っていない → {command} で揃える ⚠️"),
                    ],
                ),
                (0, vec![]),
            );
            let (o, out, calls) = run(id, &sys2, APPLY);
            assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")], "{id}");
            assert_eq!(ends(&calls), vec!["-Check", ""], "{id}");
            assert!(
                out.contains(&format!("Windows の {name} を揃えました")),
                "{id}"
            );
            // 1 (PATH のずれだけ): 知らせるだけ
            let sys3 = sys(
                (
                    1,
                    vec![
                        header_line(s),
                        format!("⚠️ PATH の {name} が {path_owner}ではない → ※ の手順で直す ⚠️"),
                    ],
                ),
                (0, vec![]),
            );
            let (o, _, calls) = run(id, &sys3, APPLY);
            assert_eq!(o[0].kind, Kind::Manual, "{id}");
            assert_eq!(ends(&calls), vec!["-Check"], "{id}");
            assert_eq!(
                o[0].text,
                format!("PATH で引かれるものが winget のものではない ({command} -Check の ※ の行)"),
                "{id}"
            );
            assert_eq!(
                o[0].notes,
                vec![format!(
                    "PATH のずれは揃える手順では直らない。上の ※ の行の手順で直す (win/README.md の「{section}」)"
                )],
                "{id}"
            );
        }
    }

    /// starship: fzf と同じく、MSI の starship が入っていると ps1 は portable を入れずに 1 を返す (締めの行は「→ ※ の手順で直す」だけ)。
    /// runner は打たずに知らせ、MSI の外し方を出す (PATH のずれの直し方の代わり)
    #[test]
    fn starship_msi_is_manual_with_the_uninstall_fix() {
        let s = spec("starship");
        let msi = (
            1,
            vec![
                header_line(s),
                "⚠ MSI の starship (machine スコープ。winget の既定の installer) が入っている: C:\\Program Files\\starship\\bin\\starship.exe".into(),
                "⚠️ MSI の starship (machine スコープ) が入っている → ※ の手順で直す ⚠️".into(),
            ],
        );
        for mode in [Mode::Check, APPLY] {
            let sys1 = sys(msi.clone(), (0, vec![]));
            let (o, _, calls) = run("starship", &sys1, mode);
            assert_eq!(o.len(), 1);
            assert_eq!(o[0].kind, Kind::Manual);
            assert_eq!(
                o[0].text,
                "MSI の starship (machine スコープ) が入っている (Install-Starship -Check の ※ の行。runner は直さない)"
            );
            assert_eq!(ends(&calls), vec!["-Check"]);
            assert_eq!(o[0].notes.len(), 1);
            assert!(
                o[0].notes[0]
                    .contains("winget uninstall --id Starship.Starship --exact --scope machine"),
                "{:?}",
                o[0].notes
            );
            assert!(
                o[0].notes[0].contains("dotfiles apply --steps starship"),
                "{:?}",
                o[0].notes
            );
        }
    }

    /// fzf: MSI の fzf が入っていると ps1 は portable を入れずに 1 を返す (締めの行は「→ ※ の手順で直す」だけ)。runner は打たずに
    /// 知らせ、MSI の外し方を出す (PATH のずれの直し方の代わり)
    #[test]
    fn fzf_msi_is_manual_with_the_uninstall_fix() {
        let s = spec("fzf");
        let msi = (
            1,
            vec![
                header_line(s),
                "⚠ MSI の fzf (machine スコープ。winget の既定の installer) が入っている: C:\\Program Files\\fzf\\bin\\fzf.exe".into(),
                "⚠️ MSI の fzf (machine スコープ) が入っている → ※ の手順で直す ⚠️".into(),
            ],
        );
        for mode in [Mode::Check, APPLY] {
            let sys1 = sys(msi.clone(), (0, vec![]));
            let (o, _, calls) = run("fzf", &sys1, mode);
            assert_eq!(o.len(), 1);
            assert_eq!(o[0].kind, Kind::Manual);
            assert_eq!(
                o[0].text,
                "MSI の fzf (machine スコープ) が入っている (Install-Fzf -Check の ※ の行。runner は直さない)"
            );
            assert_eq!(ends(&calls), vec!["-Check"]);
            assert_eq!(o[0].notes.len(), 1);
            assert!(
                o[0].notes[0]
                    .contains("winget uninstall --id junegunn.fzf --exact --scope machine"),
                "{:?}",
                o[0].notes
            );
        }
    }

    /// winget の portable の道具 (共通の枠): 昇格した会話 (winget 1.30 以降) では、ps1 は winget を打たずに 1 を返し (入っていなくても)、締めの行は
    /// 昇格の 1 行 (「→ ※ の手順で直す」) だけになる。runner は入れにいかず、印を見出しにして、昇格していない PowerShell で流し直す手を出す
    #[test]
    fn portable_tools_report_an_elevated_session_without_installing() {
        for (id, name, command) in [
            ("ntn", "ntn", "Install-Ntn"),
            ("ghq", "ghq", "Install-Ghq"),
            ("fzf", "fzf", "Install-Fzf"),
            ("starship", "starship", "Install-Starship"),
            ("mise", "mise", "Install-Mise"),
        ] {
            let s = spec(id);
            let elevated = (
                1,
                vec![
                    header_line(s),
                    "  入っている版    : 入っていない".into(),
                    format!(
                        "⚠ 昇格した PowerShell では winget が {name} を入れない (winget 1.30.310 は、昇格した会話から user スコープの portable を入れる・外すのを断る)。{command} は winget を打たない"
                    ),
                    format!(
                        "※ 昇格していない PowerShell (デスクトップの普通の端末) で {command} を打ち直す (win/README.md の「winget の portable の道具」)"
                    ),
                    format!(
                        "⚠️ 昇格した PowerShell では winget が {name} を入れない (winget 1.30 から) → ※ の手順で直す ⚠️"
                    ),
                ],
            );
            for mode in [Mode::Check, APPLY] {
                let sys1 = sys(elevated.clone(), (0, vec![]));
                let (o, _, calls) = run(id, &sys1, mode);
                assert_eq!(o.len(), 1, "{id}: {o:?}");
                assert_eq!(o[0].kind, Kind::Manual, "{id}");
                assert_eq!(
                    o[0].text,
                    format!(
                        "昇格した PowerShell では winget が {name} を入れない ({command} -Check の ※ の行。runner は直さない)"
                    )
                );
                assert_eq!(ends(&calls), vec!["-Check"], "{id}");
                assert_eq!(o[0].notes.len(), 1, "{id}");
                assert!(
                    o[0].notes[0].contains(&format!(
                        "昇格していない PowerShell (デスクトップの普通の端末) で dotfiles apply --steps {id} を流し直す"
                    )),
                    "{id}: {:?}",
                    o[0].notes
                );
            }
        }
    }

    /// codex: 道具の switch (windowsCodex) で on/off の Windows にしか無い手順。-Check にも入れる・揃える流れにも clone の
    /// nix/pkgs/codex/releases.json を -ReleasesFile で渡す。fzf と同じく 3 は -IfMissing で入れ、「→ Install-Codex で揃える」(版のずれ・ユーザーの
    /// PATH・前に winget で入れたもの) なら引数なしで揃える。UAC は知らせない。「→ ※ の手順で直す」だけ (PATH のずれ・昇格した会話で前の winget
    /// のものを外せない・winget の記録の無い残り) なら打たずに知らせ、印ごとの直し方を出す
    #[test]
    fn codex_installs_the_release_package_and_reports_what_it_cannot_fix() {
        let s = spec("codex");
        assert_eq!(s.gate, Gate::Tool("windowsCodex"));
        assert_eq!(s.order, 97);
        assert_eq!(s.policy, Policy::Sync);
        assert!(!s.uac);
        assert_eq!(s.releases_file, Some("nix/pkgs/codex/releases.json"));
        // minimum のホストでは off (使うホストが [tools] windowsCodex = true を書く)
        let minimum = crate::host::parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        assert_eq!(
            s.gate.off_reason(&minimum).unwrap(),
            "このホストでは off (windowsCodex = false。グループ minimum の既定)"
        );
        // -ReleasesFile に clone の nix/pkgs/codex/releases.json を渡す
        let releases_of = |c: &str| {
            c.split_once(" -ReleasesFile '")
                .map(|(_, rest)| rest.split('\'').next().unwrap_or("").to_string())
                .unwrap_or_default()
        };
        // 3: -IfMissing で入れ (UAC は知らせない)、新しい PowerShell から codex と打てると添える
        let sys1 = sys(
            (
                3,
                vec![
                    header_line(s),
                    "⚠️ Codex CLI が入っていない → Install-Codex で入れる ⚠️".into(),
                ],
            ),
            (0, vec![]),
        );
        let (o, out, calls) = run("codex", &sys1, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(calls.len(), 2);
        assert!(calls[0].contains("' -Check -ReleasesFile '"), "{calls:?}");
        assert!(
            calls[1].contains("' -IfMissing -ReleasesFile '"),
            "{calls:?}"
        );
        for c in &calls {
            let file = releases_of(c);
            assert!(
                file.ends_with("releases.json") && file.contains("codex") && file.contains("pkgs"),
                "{c}"
            );
        }
        assert!(
            out.contains("Windows に Codex CLI (GitHub の release の package) が入っていないので、固定した版を入れます (Install-Codex.ps1 -IfMissing。1800 秒まで待ちます)。"),
            "{out}"
        );
        assert!(!out.contains("UAC"), "{out}");
        assert!(
            out.contains("新しい PowerShell から codex と打てます"),
            "{out}"
        );
        // 1 (版のずれ・ユーザーの PATH・前に winget で入れたもの): 引数なしで揃える (ps1 が入れ替える・PATH に足す・前のものを外す)
        let sync_line =
            "⚠️ Codex CLI が固定した版・置き場所と揃っていない → Install-Codex で揃える ⚠️";
        let sys2 = sys((1, vec![header_line(s), sync_line.into()]), (0, vec![]));
        let (o, out, calls) = run("codex", &sys2, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")]);
        assert_eq!(calls.len(), 2);
        assert!(calls[1].contains(".ps1' -ReleasesFile '"), "{calls:?}");
        assert!(out.contains("Windows の Codex CLI を揃えました"), "{out}");
        assert!(!out.contains("UAC"), "{out}");
        // check と dry-run は -Check だけを打つ
        let sys2_check = sys((1, vec![header_line(s), sync_line.into()]), (0, vec![]));
        let (o, _, calls) = run("codex", &sys2_check, Mode::Check);
        assert_eq!(o[0].kind, Kind::Fix);
        assert_eq!(calls.len(), 1);
        assert!(calls[0].contains("' -Check -ReleasesFile '"), "{calls:?}");
        // 1 (PATH のずれだけ): 知らせるだけ
        let sys3 = sys(
            (
                1,
                vec![
                    header_line(s),
                    "⚠️ PATH で dotfiles の codex より先に別の codex が引かれる → ※ の手順で直す ⚠️".into(),
                ],
            ),
            (0, vec![]),
        );
        let (o, _, calls) = run("codex", &sys3, APPLY);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Manual);
        assert_eq!(calls.len(), 1);
        assert_eq!(
            o[0].notes,
            s.manual_fix
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>()
        );
        // 前に winget で入れたものを外せない (昇格した会話・winget の記録の無い残り): 打たずに知らせ、印ごとの直し方を出す (check も apply も)
        let cases = [
            (
                "⚠️ 昇格した PowerShell では winget が前の Codex CLI (OpenAI.Codex) を外せない → ※ の手順で直す ⚠️",
                "昇格した PowerShell では winget が前の Codex CLI (OpenAI.Codex) を外せない (Install-Codex -Check の ※ の行。runner は直さない)",
                "昇格していない PowerShell (デスクトップの普通の端末) で dotfiles apply --steps codex を流し直す",
            ),
            (
                "⚠️ 前に winget で入れた Codex CLI の残りがある → ※ の手順で直す ⚠️",
                "前に winget で入れた Codex CLI の残りがある (Install-Codex -Check の ※ の行。runner は直さない)",
                "Install-Codex は消さない",
            ),
        ];
        for (line, text, fix) in cases {
            for mode in [Mode::Check, APPLY] {
                let sys4 = sys((1, vec![header_line(s), line.into()]), (0, vec![]));
                let (o, _, calls) = run("codex", &sys4, mode);
                assert_eq!(o.len(), 1);
                assert_eq!(o[0].kind, Kind::Manual);
                assert_eq!(o[0].text, text);
                assert_eq!(calls.len(), 1);
                assert_eq!(o[0].notes.len(), 1);
                assert!(o[0].notes[0].contains(fix), "{:?}", o[0].notes);
            }
        }
    }

    /// claude-code: 道具の switch (windowsClaudeCode) で on/off の Windows にしか無い手順。-Check にも入れる・揃える流れにも clone の
    /// nix/pkgs/claude-code/releases.json を -ReleasesFile で渡す。3 は -IfMissing で入れ、「→ Install-ClaudeCode で揃える」(版のずれ・ユーザーの
    /// PATH・前に winget で入れたもの) なら引数なしで揃える。UAC は出さない。「→ ※ の手順で直す」だけ (PATH で別の claude が先・昇格した会話・
    /// winget の記録の無い残り・自動更新が止まっていない) なら打たずに知らせ、印ごとの直し方を出す
    #[test]
    fn claude_code_installs_the_release_zip_and_reports_what_it_cannot_fix() {
        let s = spec("claude-code");
        assert_eq!(s.gate, Gate::Tool("windowsClaudeCode"));
        assert_eq!(s.order, 97);
        assert_eq!(s.policy, Policy::Sync);
        assert!(!s.uac);
        assert_eq!(s.releases_file, Some("nix/pkgs/claude-code/releases.json"));
        // -Check は winget を打たない (前の winget のものを外すときだけ打つ。codex と同じ)
        assert_eq!(Ps1Step(s).winget_needs(), WingetNeeds::default());
        let releases_of = |c: &str| {
            c.split_once(" -ReleasesFile '")
                .map(|(_, rest)| rest.split('\'').next().unwrap_or("").to_string())
                .unwrap_or_default()
        };
        // 3: -IfMissing で入れ (UAC は知らせない)、新しい PowerShell から claude と打てると添える
        let sys1 = sys(
            (
                3,
                vec![
                    header_line(s),
                    "⚠️ Claude Code が入っていない → Install-ClaudeCode で入れる ⚠️".into(),
                ],
            ),
            (0, vec![]),
        );
        let (o, out, calls) = run("claude-code", &sys1, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(calls.len(), 2);
        assert!(calls[0].contains("' -Check -ReleasesFile '"), "{calls:?}");
        assert!(
            calls[1].contains("' -IfMissing -ReleasesFile '"),
            "{calls:?}"
        );
        for c in &calls {
            let file = releases_of(c);
            assert!(
                file.ends_with("releases.json")
                    && file.contains("claude-code")
                    && file.contains("pkgs"),
                "{c}"
            );
        }
        assert!(!out.contains("UAC"), "{out}");
        assert!(
            out.contains("新しい PowerShell から claude と打てます"),
            "{out}"
        );
        // 1 (版のずれ・ユーザーの PATH・前に winget で入れたもの): 引数なしで揃える
        let sync_line =
            "⚠️ Claude Code が固定した版・置き場所と揃っていない → Install-ClaudeCode で揃える ⚠️";
        let sys2 = sys((1, vec![header_line(s), sync_line.into()]), (0, vec![]));
        let (o, out, calls) = run("claude-code", &sys2, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")]);
        assert_eq!(calls.len(), 2);
        assert!(calls[1].contains(".ps1' -ReleasesFile '"), "{calls:?}");
        assert!(out.contains("Windows の Claude Code を揃えました"), "{out}");
        // 人が直すもの: 打たずに知らせ、印ごとの直し方を出す (check も apply も)
        let cases = [
            (
                "⚠️ 昇格した PowerShell では winget が前の Claude Code (Anthropic.ClaudeCode) を外せない → ※ の手順で直す ⚠️",
                "昇格した PowerShell では winget が前の Claude Code (Anthropic.ClaudeCode) を外せない (Install-ClaudeCode -Check の ※ の行。runner は直さない)",
                "昇格していない PowerShell (デスクトップの普通の端末) で dotfiles apply --steps claude-code を流し直す",
            ),
            (
                "⚠️ 前に winget で入れた Claude Code の残りがある → ※ の手順で直す ⚠️",
                "前に winget で入れた Claude Code の残りがある (Install-ClaudeCode -Check の ※ の行。runner は直さない)",
                "Install-ClaudeCode は消さない",
            ),
            (
                "⚠️ Claude Code の自動更新が止まっていない → ※ の手順で直す ⚠️",
                "Claude Code の自動更新が止まっていない (Install-ClaudeCode -Check の ※ の行。runner は直さない)",
                "dotfiles apply --steps claude-env を流す",
            ),
            (
                "⚠️ PATH で dotfiles の claude より先に別の claude が引かれる → ※ の手順で直す ⚠️",
                "PATH で dotfiles の claude より先に別の claude が引かれる (Install-ClaudeCode -Check の ※ の行。runner は直さない)",
                "npm の @anthropic-ai/claude-code",
            ),
        ];
        for (line, text, fix) in cases {
            for mode in [Mode::Check, APPLY] {
                let sys3 = sys((1, vec![header_line(s), line.into()]), (0, vec![]));
                let (o, _, calls) = run("claude-code", &sys3, mode);
                assert_eq!(o.len(), 1);
                assert_eq!(o[0].kind, Kind::Manual);
                assert_eq!(o[0].text, text);
                assert_eq!(calls.len(), 1);
                assert_eq!(o[0].notes.len(), 1);
                assert!(o[0].notes[0].contains(fix), "{:?}", o[0].notes);
            }
        }
    }

    /// winget: いつも on の Windows にしか無い手順で、winget を使うほかの手順より先 (order 6) に流す。3 は -IfMissing で入れ、「→ Install-WinGet
    /// で揃える」(固定した版より古い) なら引数なしで上げる。UAC は出さない。入れられない (CPU・curl.exe・表に無い版。締めの行は「→ ※ の手順で
    /// 直す」だけ) なら打たずに知らせ、その直し方を出す
    /// UAC の手順 (chrome) は、apply で打つ直前に ask-reason の窓を出す (prompt_notice)。「続ける」なら打って窓を閉じ、「やめる」・答えが無いなら
    /// 打たずに打ち直し方を添えた Missing の行。ask-reason.exe が無い・窓を開けない・起こせないなら今までどおり打つ。check・dry-run は窓を出さない
    #[test]
    fn uac_steps_ask_through_ask_reason_before_running() {
        use super::super::prompt_notice::test_support::{
            CASES, Fake, HOST, answer, calls, is_ask_reason, put_exe, refused_why,
        };
        let s = spec("chrome");
        assert!(s.uac);
        let missing = (
            3,
            vec![
                header_line(s),
                format!("⚠️ 入っていない → {} で入れる ⚠️", s.command),
            ],
        );
        for &(fake, runs) in CASES {
            for mode in [Mode::Check, Mode::DryRun { force: false }, APPLY] {
                let t = TempDir::new("ps1-ask");
                t.write(s.script, "# ps1\n");
                let home = t.path().join("home");
                if fake.is_some() {
                    put_exe(&home);
                }
                let check = missing.clone();
                let sys = FakeSys::new(move |c| {
                    if is_ask_reason(c) {
                        return answer(c, fake.unwrap());
                    }
                    let cmd = c.args_lossy().last().cloned().unwrap_or_default();
                    let (code, output) = if cmd.contains("' -Check") {
                        check.clone()
                    } else {
                        (0, vec!["入った".into()])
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
                    Ps1Step(s).run(&mut ctx, mode)
                };
                let out = String::from_utf8(out).unwrap();
                let specs = sys.calls();
                let asked = calls(&specs);
                let ps1: Vec<String> = specs
                    .iter()
                    .filter(|c| !is_ask_reason(c))
                    .map(|c| c.args_lossy().last().cloned().unwrap_or_default())
                    .collect();
                let case = format!("{fake:?} {mode:?}");
                if mode != APPLY {
                    assert!(asked.is_empty(), "{case}");
                    assert_eq!(ends(&ps1), vec!["-Check"], "{case}");
                    continue;
                }
                assert!(out.contains("UAC の確認が出ます"), "{case}: {out}");
                let shows = if fake.is_some() { vec!["show"] } else { vec![] };
                if runs {
                    assert_eq!(ends(&ps1), vec!["-Check", "-IfMissing"], "{case}");
                    assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")], "{case}");
                    let mut want = shows.clone();
                    if fake == Some(Fake::Continue) {
                        want.push("close");
                    }
                    assert_eq!(asked, want, "{case}");
                } else {
                    assert_eq!(ends(&ps1), vec!["-Check"], "{case}");
                    assert_eq!(
                        o,
                        vec![super::super::prompt_notice::refused(
                            Kind::Missing,
                            "chrome",
                            "入れ",
                            refused_why(fake.unwrap())
                        )],
                        "{case}"
                    );
                    assert!(
                        o[0].notes[0].contains("dotfiles apply --steps chrome"),
                        "{case}"
                    );
                    assert_eq!(asked, shows, "{case}");
                }
                if let Some(show) = specs.iter().find(|c| is_ask_reason(c)) {
                    let a = show.args_lossy();
                    let at = |k: &str| a[a.iter().position(|x| x == k).unwrap() + 1].clone();
                    assert_eq!(
                        at("--reason"),
                        format!("dotfiles apply の手順 chrome: {} (入れる)", s.title),
                        "{case}"
                    );
                    // 窓に見せるコマンドは、打つ ps1 と引数
                    let command = at("--command");
                    assert!(command.starts_with("& '"), "{command}");
                    assert!(command.ends_with(".ps1' -IfMissing"), "{command}");
                }
            }
        }
    }

    #[test]
    fn winget_runs_first_and_upgrades_without_uac() {
        let s = spec("winget");
        assert_eq!(s.gate, Gate::Always);
        assert_eq!(s.policy, Policy::Sync);
        assert!(!s.uac);
        // winget を使う ps1 の手順 (と bootstrap の次の手順) より先に流す
        let order = |id: &str| {
            super::super::all()
                .iter()
                .position(|st| st.info().id == id)
                .unwrap()
        };
        assert_eq!(order("winget"), order("bootstrap") + 1);
        for other in SPECS.iter().filter(|o| o.id != "winget") {
            assert!(s.order < other.order, "{} より先に流す", other.id);
        }
        // minimum のホストでも on
        let minimum = crate::host::parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        assert!(s.gate.off_reason(&minimum).is_none());
        // 3: -IfMissing で入れる (UAC は知らせない)
        let sys1 = sys(
            (
                3,
                vec![
                    header_line(s),
                    "⚠️ winget が入っていない → Install-WinGet で入れる ⚠️".into(),
                ],
            ),
            (0, vec![]),
        );
        let (o, out, calls) = run("winget", &sys1, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"]);
        assert!(!out.contains("UAC"), "{out}");
        assert!(
            out.contains("新しい PowerShell から winget と打てます"),
            "{out}"
        );
        // 1 (古い): apply は引数なしで上げ、check は -Check だけ
        let old = (
            1,
            vec![
                header_line(s),
                "⚠️ winget が固定した版より古い → Install-WinGet で揃える ⚠️".into(),
            ],
        );
        let (o, out, calls) = run("winget", &sys(old.clone(), (0, vec![])), APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")]);
        assert_eq!(ends(&calls), vec!["-Check", ""]);
        assert!(
            out.contains("Windows の winget を固定した版に上げました"),
            "{out}"
        );
        let (o, _, calls) = run("winget", &sys(old.clone(), (0, vec![])), Mode::Check);
        assert_eq!(o[0].kind, Kind::Fix);
        assert_eq!(ends(&calls), vec!["-Check"]);
        // 上げられなかった: 直し方を添える
        let (o, _, _) = run("winget", &sys(old, (1, vec![])), APPLY);
        assert!(
            o.iter()
                .flat_map(|x| x.notes.iter())
                .any(|n| n.contains("dotfiles apply --steps winget")),
            "{o:?}"
        );
        // 入れられない: 打たずに知らせ、直し方を出す (check も apply も)
        for mode in [Mode::Check, APPLY] {
            let blocked = sys(
                (
                    1,
                    vec![
                        header_line(s),
                        "⚠ winget を入れられない (curl.exe が無い (Windows 10 1803 以降に System32 にある))".into(),
                        "⚠️ winget を入れられない (上の ※ の行) → ※ の手順で直す ⚠️".into(),
                    ],
                ),
                (0, vec![]),
            );
            let (o, _, calls) = run("winget", &blocked, mode);
            assert_eq!(o.len(), 1);
            assert_eq!(o[0].kind, Kind::Manual);
            assert_eq!(ends(&calls), vec!["-Check"]);
            assert!(
                o[0].notes[0].contains("dotfiles apply --steps winget"),
                "{:?}",
                o[0].notes
            );
        }
    }

    /// 入口の ps1 の表の `<key> = '<値>'` の値 (winget の portable の道具の表の Name・Command)。無ければ止める
    fn table_value(text: &str, key: &str) -> String {
        text.lines()
            .find_map(|l| {
                let rest = l.trim().strip_prefix(key)?;
                let value = rest.trim_start().strip_prefix('=')?.trim();
                Some(value.strip_prefix('\'')?.strip_suffix('\'')?.to_string())
            })
            .unwrap_or_else(|| panic!("表に {key} = '<値>' の行が無い"))
    }

    /// runner が読む字を探す ps1 の字 (コメントを除く)。winget の portable の道具の入口 (共通の枠 win/winget/WingetPortable.ps1 を
    /// `. $frame` で読む) は、締めの行・見張りの行・状態の表の見出しを枠が組むので、枠の字の `$($Tool.Name)`・`$($Tool.Command)`・
    /// `$($Tool.PackageId)` を入口の表の値と `win/pins.json` の `package_id` に替えて足す
    fn script_text(repo: &Path, id: &str, script: &str) -> (String, bool) {
        let text = ps1_code(&std::fs::read_to_string(repo.join(script)).unwrap());
        if !text.lines().any(|l| l.trim() == ". $frame") {
            return (text, false);
        }
        let pins = crate::pins::load_root(&repo.join(crate::pins::PINS_REL)).unwrap();
        let pkg_id = crate::pins::tool_entry(&pins, id)
            .and_then(|t| t.get("package_id"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or_else(|| panic!("win/pins.json に tools.{id}.package_id が無い"));
        let frame =
            ps1_code(&std::fs::read_to_string(repo.join("win/winget/WingetPortable.ps1")).unwrap());
        let filled = frame
            .replace("$($Tool.Name)", &table_value(&text, "Name"))
            .replace("$($Tool.Command)", &table_value(&text, "Command"))
            .replace("$($Tool.PackageId)", pkg_id);
        (format!("{text}{filled}"), true)
    }

    #[test]
    fn table_value_reads_quoted_values() {
        let text = "$packageId = 'junegunn.fzf'\n    @{\n        Name           = 'fzf'\n        CommandName    = 'fzf'\n        Command        = 'Install-Fzf'\n";
        assert_eq!(table_value(text, "Name"), "fzf");
        assert_eq!(table_value(text, "Command"), "Install-Fzf");
        assert_eq!(table_value(text, "$packageId"), "junegunn.fzf");
    }

    /// どの手順の ps1 も、runner が読む締めの行の文言と出力の印を、コメントでない行に持つ (文言を変えたら両方を直す)。winget の portable の
    /// 道具の ps1 (締めの行と見張りの行を共通の枠が組む) は、枠の字に道具の表の値を入れてから見る。portable の道具は、状態の表の見出し
    /// (手順の出力と見分ける頭) と、昇格した会話で止めたときの印 (`elevated_fix!`) も見る
    #[test]
    fn scripts_carry_the_phrases_the_runner_reads() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let framed: Vec<&str> = SPECS
            .iter()
            .filter(|s| script_text(&repo, s.id, s.script).1)
            .map(|s| s.id)
            .collect();
        assert_eq!(framed, vec!["ntn", "ghq", "fzf", "starship", "mise"]);
        for s in SPECS {
            let (text, framed) = script_text(&repo, s.id, s.script);
            if framed {
                let header = match s.header {
                    Header::Contains(h) | Header::LineStartsWith(h) => h,
                };
                assert!(
                    text.contains(header),
                    "{} に見出し「{header}」が無い",
                    s.script
                );
                assert!(
                    s.output_fixes
                        .iter()
                        .any(|(m, _)| m.starts_with("昇格した PowerShell では winget が ")),
                    "{} の output_fixes に昇格の印が無い",
                    s.id
                );
            }
            if s.policy == Policy::Sync {
                for phrase in [
                    format!("→ {} で入れる", s.command),
                    format!("→ {} で揃える", s.command),
                    "→ ※ の手順で直す".to_string(),
                ] {
                    assert!(text.contains(&phrase), "{} に「{phrase}」が無い", s.script);
                }
            }
            for marker in s
                .output_fixes
                .iter()
                .map(|(m, _)| *m)
                .chain(s.missing_blocked)
                .chain(s.leftover.map(|m| m.mark))
                .chain(s.notices.iter().map(|m| m.mark))
                .chain(s.alerts.iter().map(|m| m.mark))
            {
                assert!(text.contains(marker), "{} に「{marker}」が無い", s.script);
            }
        }
    }

    /// chrome・1password: 道具の switch (windowsChrome・windowsOnePassword) で on/off の Windows にしか無い手順で、版は固定しない。0 は
    /// -Check だけを打ち、3 は apply で -IfMissing で入れる (chrome は UAC を先に知らせ、1password は知らせない)。入れる前の行は「そのときの
    /// 最新版を入れます」で、「固定した版」と言わない。入らなければ打ち直し方を出す。2 (1password が MSIX を読めず exe も無い) は確かめられ
    /// なかった扱いで、何も打たない
    #[test]
    fn chrome_and_1password_install_only_when_missing_without_a_pinned_version() {
        for (id, gate, command, uac) in [
            ("chrome", "windowsChrome", "Install-Chrome", true),
            (
                "1password",
                "windowsOnePassword",
                "Install-1Password",
                false,
            ),
        ] {
            let s = spec(id);
            assert_eq!(s.gate, Gate::Tool(gate), "{id}");
            assert_eq!(s.policy, Policy::Warn, "{id}");
            assert_eq!(s.uac, uac, "{id}");
            assert_eq!(s.command, command, "{id}");

            let sys0 = sys((0, vec![header_line(s), "入っている".into()]), (9, vec![]));
            let (o, out, calls) = run(id, &sys0, APPLY);
            assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃っている")], "{id}");
            assert_eq!(ends(&calls), vec!["-Check"], "{id}");
            assert!(out.contains(s.ok_text), "{id}: {out}");

            let missing = (
                3,
                vec![
                    header_line(s),
                    format!("⚠️ 入っていない → {command} で入れる ⚠️"),
                ],
            );
            let sys1 = sys(missing.clone(), (0, vec!["入った".into()]));
            let (o, _, calls) = run(id, &sys1, Mode::Check);
            assert_eq!(
                o,
                vec![Outcome::new(
                    Kind::Missing,
                    format!("入っていない → apply で入れる ({command}.ps1 -IfMissing)")
                )],
                "{id}"
            );
            assert_eq!(ends(&calls), vec!["-Check"], "{id}");

            let sys2 = sys(missing.clone(), (0, vec!["入った".into()]));
            let (o, out, calls) = run(id, &sys2, APPLY);
            assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")], "{id}");
            assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"], "{id}");
            assert!(out.contains("そのときの最新版を入れます"), "{id}: {out}");
            assert!(!out.contains("固定した版"), "{id}: {out}");
            assert_eq!(out.contains("UAC の確認が出ます"), uac, "{id}: {out}");
            for l in s.installed {
                assert!(out.contains(l), "{id}: {out}");
            }

            let sys3 = sys(missing, (1, vec!["入らなかった".into()]));
            let (o, _, _) = run(id, &sys3, APPLY);
            assert_eq!(o.len(), 1, "{id}");
            assert_eq!(o[0].kind, Kind::Failed, "{id}");
            assert_eq!(
                o[0].notes,
                s.sync_fix.iter().map(|n| n.to_string()).collect::<Vec<_>>(),
                "{id}"
            );

            let sys4 = sys(
                (2, vec![header_line(s), "⚠️ 確かめられない ⚠️".into()]),
                (0, vec![]),
            );
            let (o, _, calls) = run(id, &sys4, APPLY);
            assert_eq!(o[0].kind, Kind::Failed, "{id}");
            assert_eq!(ends(&calls), vec!["-Check"], "{id}");
        }
    }

    /// claude-desktop: 道具の switch (windowsClaudeDesktop) で on/off の Windows にしか無い手順。3 は UAC を先に知らせて -IfMissing で入れ、
    /// 固定した版が winget に無ければ打たない。1 は知らせるだけで、旧来の exe の Claude が残っている (締めの行) ならその外し方の行にして何も
    /// 打たない (入っていなくても)。仮想マシン プラットフォームが off なら、状態の表が出たときだけ知らせるだけの行 (·) を足す
    #[test]
    fn claude_desktop_installs_with_uac_and_reports_leftovers_and_notices() {
        let s = spec("claude-desktop");
        assert_eq!(s.gate, Gate::Tool("windowsClaudeDesktop"));
        assert_eq!(s.order, 97);
        assert_eq!(s.policy, Policy::Warn);
        assert!(s.uac);
        assert_eq!(s.install_secs, 1800);
        let legacy = "⚠️ 旧来の exe の Claude が残っている → ※ の手順で外す (Install-ClaudeDesktop は外さない) ⚠️";
        let vm_off = "※ 仮想マシン プラットフォーム (VirtualMachinePlatform) が off なので、Cowork (VM の中で動くエージェント) は使えない。on にするには…";

        // 3: UAC を先に知らせてから -IfMissing。サインインの案内は ps1 が出す 1 行だけ (重ねて出さない)
        let signin = "Claude のサインインは手でする (スタートメニューの Claude を開く。dotfiles はサインインに触らない)";
        let sys1 = sys(
            (3, vec![header_line(s)]),
            (0, vec![signin.to_string(), "揃った".into()]),
        );
        let (o, out, calls) = run("claude-desktop", &sys1, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"]);
        assert!(
            out.contains(
                "Windows に Claude Desktop (winget の Anthropic.Claude の MSIX) が入っていないので、固定した版を入れます (Install-ClaudeDesktop.ps1 -IfMissing。1800 秒まで待ちます)。"
            ),
            "{out}"
        );
        assert!(out.contains("UAC の確認が出ます"));
        assert!(out.contains("Windows に Claude Desktop (MSIX) を入れました。"));
        assert_eq!(
            out.matches("Claude のサインインは手でする").count(),
            1,
            "{out}"
        );

        // check の 3 は入れる見込み (打つのは -Check だけ)
        let sys1c = sys((3, vec![header_line(s)]), (9, vec![]));
        let (o, _, calls) = run("claude-desktop", &sys1c, Mode::Check);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Missing,
                "入っていない → apply で入れる (Install-ClaudeDesktop.ps1 -IfMissing)"
            )]
        );
        assert_eq!(ends(&calls), vec!["-Check"]);

        // 3 でも固定した版が winget に無ければ打たない
        let blocked = sys(
            (
                3,
                vec![
                    header_line(s),
                    "⚠ 固定した版が winget show --versions に無い (書き間違いか、winget から消えた) ので入れられない"
                        .into(),
                ],
            ),
            (0, vec![]),
        );
        let (o, _, calls) = run("claude-desktop", &blocked, APPLY);
        assert_eq!(o[0].kind, Kind::Manual);
        assert_eq!(ends(&calls), vec!["-Check"]);
        assert!(o[0].notes[0].contains("winget show --id Anthropic.Claude --versions"));

        // 1 で旧来の exe の Claude が残っている: 外し方の行 (「固定した版と揃っていない」にしない)。MSIX が揃っていて残りがそれだけの
        // 締めの行も、入っていない・古いのに旧来の exe があるので入れない締めの行も同じ。check も apply も打つのは -Check だけ (UAC を出さない)
        let blocks = "⚠️ 旧来の exe の Claude が残っている → ※ の手順で外してから、Install-ClaudeDesktop で入れる・揃える (外すまで MSIX は入れない) ⚠️";
        for line in [legacy, blocks] {
            for mode in [Mode::Check, APPLY] {
                let sys2 = sys((1, vec![header_line(s), line.to_string()]), (0, vec![]));
                let (o, out, calls) = run("claude-desktop", &sys2, mode);
                assert_eq!(o.len(), 1, "{line}");
                assert_eq!(o[0].kind, Kind::Manual, "{line}");
                assert_eq!(
                    o[0].text,
                    "旧来の exe の Claude (Squirrel。%LOCALAPPDATA%\\AnthropicClaude) が残っている → ※ の手順で外す (runner は外さない。MSIX が入っていなければ、外した後の dotfiles apply で入れる)",
                    "{line}"
                );
                assert_eq!(o[0].notes.len(), 2, "{line}");
                assert!(o[0].notes[0].contains("Update.exe\" --uninstall -s"));
                assert!(o[0].notes[1].contains("Claude.lnk"));
                assert_eq!(ends(&calls), vec!["-Check"], "{line}");
                assert!(!out.contains("UAC の確認が出ます"), "{line}");
            }
        }

        // 入れた後の 1 は、旧来の exe の印があっても入った扱いにしない (ps1 は旧来の exe があるうちは入れないので、そこには来ない)
        let sys3 = sys(
            (3, vec![header_line(s)]),
            (1, vec![header_line(s), legacy.to_string()]),
        );
        let (o, _, _) = run("claude-desktop", &sys3, APPLY);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(o[0].text.starts_with("入れられなかった (終了コード 1"));

        // 3 → 入れた後が 1 で、ほかのわけ (UAC を断った): 入れられなかった。直し方は UAC の印のもの
        let sys4 = sys(
            (3, vec![header_line(s)]),
            (
                1,
                vec![
                    "UAC の確認を断った・出せなかった (SSH の会話では出せない)。デスクトップの PowerShell で Install-ClaudeDesktop を打ち直す"
                        .into(),
                ],
            ),
        );
        let (o, _, _) = run("claude-desktop", &sys4, APPLY);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(o[0].text.starts_with("入れられなかった (終了コード 1"));
        assert_eq!(o[0].notes.len(), 1);
        assert!(o[0].notes[0].contains("「はい」を押す"), "{:?}", o[0].notes);
        // 時間切れには、UAC の確認が残っているかもしれないことを添える
        let sys5 = sys((3, vec![header_line(s)]), (-1, vec![]));
        let (o, _, _) = run("claude-desktop", &sys5, APPLY);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(
            o[0].notes
                .iter()
                .any(|n| n.contains("UAC の確認が残っていれば")),
            "{:?}",
            o[0].notes
        );

        // 1 (古い・pin が無い): 知らせるだけで、Install-ClaudeDesktop を案内する。版が読めなければ確かめ方
        for (line, want) in [
            (
                "⚠ 固定した版                  : 5.11492.5 → 上げる",
                "PowerShell で Install-ClaudeDesktop を打つ",
            ),
            (
                "⚠ 固定した版                  : 5.11492.5 → 比べられない",
                "Get-AppxPackage -Name Claude",
            ),
        ] {
            let sys6 = sys((1, vec![header_line(s), line.to_string()]), (0, vec![]));
            let (o, _, calls) = run("claude-desktop", &sys6, APPLY);
            assert_eq!(o.len(), 1, "{line}");
            assert_eq!(o[0].kind, Kind::Manual, "{line}");
            assert_eq!(
                o[0].text, "固定した版と揃っていない → ※ の手順で直す (runner は揃えない)",
                "{line}"
            );
            assert_eq!(ends(&calls), vec!["-Check"], "{line}");
            assert_eq!(o[0].notes.len(), 1, "{line}");
            assert!(o[0].notes[0].contains(want), "{line}: {:?}", o[0].notes);
        }

        // 仮想マシン プラットフォームが off: 行の後ろに知らせるだけの行 (·) を足す (0・3 の apply と check)
        let sys7 = sys((0, vec![header_line(s), vm_off.to_string()]), (9, vec![]));
        let (o, out, _) = run("claude-desktop", &sys7, APPLY);
        assert_eq!(o.len(), 2);
        assert_eq!(o[0], Outcome::new(Kind::Ok, "揃っている"));
        assert_eq!(o[1].kind, Kind::Info);
        assert!(
            o[1].text
                .starts_with("仮想マシン プラットフォーム (VirtualMachinePlatform) が off")
        );
        assert!(o[1].notes[0].contains(
            "Enable-WindowsOptionalFeature -Online -FeatureName VirtualMachinePlatform -All"
        ));
        assert!(
            out.contains("Windows の Claude Desktop は、dotfiles で固定した版以上で入っています。")
        );
        for mode in [APPLY, Mode::Check] {
            let sys8 = sys((3, vec![header_line(s), vm_off.to_string()]), (0, vec![]));
            let (o, _, _) = run("claude-desktop", &sys8, mode);
            let kinds: Vec<Kind> = o.iter().map(|x| x.kind).collect();
            let first = if mode == APPLY {
                Kind::Ok
            } else {
                Kind::Missing
            };
            assert_eq!(kinds, vec![first, Kind::Info], "{mode:?}");
        }
        // 状態の表が出ていない (ps1 が動いていない) ときは、印があっても足さない
        let sys9 = sys((2, vec![vm_off.to_string()]), (0, vec![]));
        let (o, _, _) = run("claude-desktop", &sys9, Mode::Check);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Failed);

        // ほかの手順は残りもの・知らせ・人が切り替える設定の印を持たない (link-picker は登録と既定のブラウザの知らせと、人が切り替える設定を
        // 持つ。残りものは持たない)
        for other in SPECS.iter().filter(|x| x.id != "claude-desktop") {
            if other.id == "link-picker" {
                assert!(other.leftover.is_none());
                assert_eq!((other.notices.len(), other.alerts.len()), (1, 2));
                continue;
            }
            assert!(
                other.leftover.is_none() && other.notices.is_empty() && other.alerts.is_empty(),
                "{}",
                other.id
            );
        }
    }

    /// claude-desktop: Claude の設定のシステムトレイ・スタートアップ時に実行が on (締めの行の印。ps1 は版が揃っていても 1) なら、check も
    /// apply も、印ごとの直すことがある行 (⚠) を足して何も打たない。版が揃っていれば揃っている行の後ろに、版のずれ・旧来の exe と重なれば
    /// その行の後ろに足す。入れた後の 1 のわけがそれだけ (まだ開いていない Claude のトレイは既定で on) なら、入った扱い
    #[test]
    fn claude_desktop_reports_tray_and_startup_settings() {
        let s = spec("claude-desktop");
        let tray = "⚠️ Claude Desktop のシステムトレイが on → Claude の設定 > デスクトップアプリ の「システムトレイ」を off にする (Install-ClaudeDesktop は設定を書き換えない) ⚠️";
        let tray_unopened = "⚠️ Claude Desktop のシステムトレイが on (既定) → Claude を開いたら、設定 > デスクトップアプリ の「システムトレイ」を off にする (Install-ClaudeDesktop は設定を書き換えない) ⚠️";
        let startup = "⚠️ Claude Desktop のスタートアップ時に実行が on → Claude の設定 > デスクトップアプリ の「スタートアップ時に実行」を off にする (Install-ClaudeDesktop は設定を書き換えない) ⚠️";
        let tray_line = "Claude Desktop のシステムトレイが on → Claude の設定 > デスクトップアプリ の「システムトレイ」を off にする (runner は設定を書き換えない)";
        let startup_line = "Claude Desktop のスタートアップ時に実行が on → Claude の設定 > デスクトップアプリ の「スタートアップ時に実行」を off にする (runner は設定を書き換えない)";
        let lines = |o: &[Outcome]| -> Vec<(Kind, String)> {
            o.iter().map(|x| (x.kind, x.text.clone())).collect()
        };

        // 1 のわけが設定だけ: 揃っている行の後ろに、印ごとの ⚠ の行 (トレイ・スタートアップの順)。check・dry-run・apply とも打つのは
        // -Check だけで、設定 1 つに 1 行 (同じ行を重ねない)
        for mode in [Mode::Check, Mode::DryRun { force: false }, APPLY] {
            let sys1 = sys(
                (1, vec![header_line(s), tray.into(), startup.into()]),
                (9, vec![]),
            );
            let (o, out, calls) = run("claude-desktop", &sys1, mode);
            assert_eq!(
                lines(&o),
                vec![
                    (Kind::Ok, "揃っている".to_string()),
                    (Kind::Manual, tray_line.to_string()),
                    (Kind::Manual, startup_line.to_string()),
                ],
                "{mode:?}"
            );
            assert!(
                o[1].notes[0].contains("リモートから操作されない"),
                "{:?}",
                o[1].notes
            );
            assert!(
                o[2].notes[0].contains("サインインしたときに Claude が起きる"),
                "{:?}",
                o[2].notes
            );
            for r in &o[1..] {
                assert_eq!(
                    r.notes.last().map(String::as_str),
                    Some(CLAUDE_DESKTOP_SETTINGS_HOW),
                    "{:?}",
                    r.notes
                );
            }
            assert_eq!(ends(&calls), vec!["-Check"], "{mode:?}");
            assert!(
                out.contains(
                    "Windows の Claude Desktop は、dotfiles で固定した版以上で入っています。"
                ),
                "{out}"
            );
        }
        // まだ開いていない Claude のトレイ (既定で on) も、同じ印の行
        let sys2 = sys((1, vec![header_line(s), tray_unopened.into()]), (9, vec![]));
        let (o, _, _) = run("claude-desktop", &sys2, Mode::Check);
        assert_eq!(
            lines(&o),
            vec![
                (Kind::Ok, "揃っている".to_string()),
                (Kind::Manual, tray_line.to_string()),
            ]
        );

        // 版のずれ (pin が無い) と重なれば、知らせるだけの行の後ろに足す
        let pin = "⚠️ winget pin が無い → Install-ClaudeDesktop で足す (UAC の確認は出ない) ⚠️";
        let sys3 = sys(
            (1, vec![header_line(s), pin.into(), tray.into()]),
            (9, vec![]),
        );
        let (o, _, calls) = run("claude-desktop", &sys3, APPLY);
        assert_eq!(
            lines(&o),
            vec![
                (
                    Kind::Manual,
                    "固定した版と揃っていない → ※ の手順で直す (runner は揃えない)".to_string()
                ),
                (Kind::Manual, tray_line.to_string()),
            ]
        );
        assert_eq!(ends(&calls), vec!["-Check"]);
        // 旧来の exe と重なれば、外し方の行の後ろに足す
        let legacy = "⚠️ 旧来の exe の Claude が残っている → ※ の手順で外す (Install-ClaudeDesktop は外さない) ⚠️";
        let sys4 = sys(
            (1, vec![header_line(s), legacy.into(), startup.into()]),
            (9, vec![]),
        );
        let (o, _, _) = run("claude-desktop", &sys4, Mode::Check);
        let kinds: Vec<Kind> = o.iter().map(|x| x.kind).collect();
        assert_eq!(kinds, vec![Kind::Manual, Kind::Manual]);
        assert!(
            o[0].text.starts_with("旧来の exe の Claude (Squirrel。"),
            "{}",
            o[0].text
        );
        assert_eq!(o[1].text, startup_line);
        // 知らせるだけの行 (仮想マシン プラットフォームが off) は、設定の行の後ろ
        let vm_off = "※ 仮想マシン プラットフォーム (VirtualMachinePlatform) が off なので、Cowork (VM の中で動くエージェント) は使えない。on にするには…";
        let sys5 = sys(
            (1, vec![header_line(s), vm_off.into(), tray.into()]),
            (9, vec![]),
        );
        let (o, _, _) = run("claude-desktop", &sys5, Mode::Check);
        let kinds: Vec<Kind> = o.iter().map(|x| x.kind).collect();
        assert_eq!(kinds, vec![Kind::Ok, Kind::Manual, Kind::Info]);

        // 入れた後の 1 のわけが設定だけ (まだ開いていない Claude のトレイ): 入った扱いにして、設定の行を足す
        let sys6 = sys(
            (3, vec![header_line(s)]),
            (1, vec![header_line(s), tray_unopened.into()]),
        );
        let (o, out, calls) = run("claude-desktop", &sys6, APPLY);
        assert_eq!(
            lines(&o),
            vec![
                (Kind::Ok, "入れた".to_string()),
                (Kind::Manual, tray_line.to_string()),
            ]
        );
        assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"]);
        assert!(
            out.contains("Windows に Claude Desktop (MSIX) を入れました。"),
            "{out}"
        );
        // 入れた後の 1 に、設定のほかの締めの行もあれば、入れられなかった (設定の行は足さない)
        let missing = "⚠️ Claude Desktop (MSIX) が入っていない → Install-ClaudeDesktop で入れる (UAC の確認が 1 回出る) ⚠️";
        let sys7 = sys(
            (3, vec![header_line(s)]),
            (1, vec![header_line(s), missing.into(), tray.into()]),
        );
        let (o, _, _) = run("claude-desktop", &sys7, APPLY);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(
            o[0].text.starts_with("入れられなかった (終了コード 1"),
            "{}",
            o[0].text
        );

        // 状態の表が出ていない 1 は、設定の印があっても確かめられなかった
        let sys8 = sys((1, vec![tray.into()]), (9, vec![]));
        let (o, _, _) = run("claude-desktop", &sys8, Mode::Check);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Failed);

        // dry-run も打たずに同じ行を出す。入れる見込み (3) のときも、-Check の出力の設定の行を出す (打つのは apply だけで、そのときは
        // 打った後の出力から足す)
        let dry = Mode::DryRun { force: false };
        let sys9 = sys((1, vec![header_line(s), tray.into()]), (9, vec![]));
        let (o, _, calls) = run("claude-desktop", &sys9, dry);
        assert_eq!(
            lines(&o),
            vec![
                (Kind::Ok, "揃っている".to_string()),
                (Kind::Manual, tray_line.to_string()),
            ]
        );
        assert_eq!(ends(&calls), vec!["-Check"]);
        for mode in [Mode::Check, dry] {
            let sys10 = sys((3, vec![header_line(s), startup.into()]), (9, vec![]));
            let (o, _, calls) = run("claude-desktop", &sys10, mode);
            let kinds: Vec<Kind> = o.iter().map(|x| x.kind).collect();
            assert_eq!(kinds, vec![Kind::Missing, Kind::Manual], "{mode:?}");
            assert_eq!(o[1].text, startup_line, "{mode:?}");
            assert_eq!(ends(&calls), vec!["-Check"], "{mode:?}");
        }

        // 設定が読めない (ps1 の ※ の行): 数えない知らせの行 (·) を、トレイ・スタートアップの順に足す
        let tray_unknown = "※ システムトレイの設定 (claude_desktop_config.json の preferences.menuBarEnabled) が読めない。Claude の設定 > デスクトップアプリ で確かめる";
        let startup_unknown = "※ スタートアップ時に実行の状態 (startup task ClaudeStartup の State) が読めない。Claude の設定 > デスクトップアプリ で確かめる";
        let sys11 = sys(
            (
                0,
                vec![header_line(s), tray_unknown.into(), startup_unknown.into()],
            ),
            (9, vec![]),
        );
        let (o, _, _) = run("claude-desktop", &sys11, Mode::Check);
        let kinds: Vec<Kind> = o.iter().map(|x| x.kind).collect();
        assert_eq!(kinds, vec![Kind::Ok, Kind::Info, Kind::Info]);
        assert!(
            o[1].text
                .starts_with("Claude Desktop のシステムトレイの設定が読めない"),
            "{}",
            o[1].text
        );
        assert!(
            o[2].text
                .starts_with("Claude Desktop のスタートアップ時に実行の状態が読めない"),
            "{}",
            o[2].text
        );
        assert!(
            o[1].notes[0].contains("Claude の設定 > デスクトップアプリ で確かめる"),
            "{:?}",
            o[1].notes
        );
        for r in &o[1..] {
            assert_eq!(
                r.notes.last().map(String::as_str),
                Some(CLAUDE_DESKTOP_SETTINGS_HOW),
                "{:?}",
                r.notes
            );
        }
    }

    #[test]
    fn herdr_app_syncs_drift_with_if_missing() {
        let s = spec("herdr-app");
        let sys1 = sys((1, vec![header_line(s)]), (0, vec![]));
        let (o, out, calls) = run("herdr-app", &sys1, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")]);
        assert_eq!(calls.len(), 2);
        assert!(calls[0].contains("' -Check -ReleasesFile '"));
        assert!(calls[0].contains("releases.json'"));
        assert!(calls[1].contains("' -IfMissing -ReleasesFile '"));
        assert!(out.contains("Windows の herdr-app を揃えました"));
        let sys2 = sys((1, vec!["見出しの無い出力".into()]), (0, vec![]));
        let (o, _, _) = run("herdr-app", &sys2, APPLY);
        assert_eq!(o[0].kind, Kind::Failed);
    }

    #[test]
    fn warn_policies_do_not_touch_drift() {
        for id in [
            "openssh",
            "sshd",
            "tailscale",
            "type-clipboard",
            "google-ime-install",
        ] {
            let s = spec(id);
            let sys1 = sys((1, vec![header_line(s)]), (0, vec![]));
            let (o, _, calls) = run(id, &sys1, APPLY);
            assert_eq!(o[0].kind, Kind::Manual, "{id}");
            // openssh は、1Password を使わないホスト (ファイルが無いときは minimum の既定で onePassword が off) なので -NoOnePassword も渡す
            let check = match id {
                "openssh" => "-Check -NoOnePassword",
                _ => "-Check",
            };
            assert_eq!(ends(&calls), vec![check], "{id}");
            assert!(!o[0].notes.is_empty(), "{id}");
        }
    }

    #[test]
    fn google_ime_missing_but_not_in_winget_is_not_installed() {
        let s = spec("google-ime-install");
        let sys1 = sys(
            (
                3,
                vec![
                    header_line(s),
                    "⚠ 固定した版      : 3.35 → winget show --versions に無い".into(),
                ],
            ),
            (0, vec![]),
        );
        let (o, _, calls) = run("google-ime-install", &sys1, APPLY);
        assert_eq!(o[0].kind, Kind::Manual);
        assert_eq!(ends(&calls), vec!["-Check"]);
        let sys2 = sys((3, vec![header_line(s)]), (0, vec![]));
        let (o, out, calls) = run("google-ime-install", &sys2, APPLY);
        assert_eq!(o[0].kind, Kind::Ok);
        assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"]);
        assert!(out.contains("UAC の確認が出ます"));
    }

    /// tailscale: 道具の switch (windowsTailscale) で on/off。3 は UAC を先に知らせて -IfMissing で入れ、入れた後にログインは手でと出す。
    /// 固定した版が winget に無ければ打たない。1 は知らせるだけで、出力の印ごとに直し方を選ぶ
    #[test]
    fn tailscale_installs_only_when_missing_and_only_warns_drift() {
        let s = spec("tailscale");
        assert_eq!(s.gate, Gate::Tool("windowsTailscale"));
        assert_eq!(s.order, 96);
        // 3: UAC を先に知らせてから -IfMissing。ログインの案内は ps1 が出す 1 行だけ (重ねて出さない)
        let login = "tailnet へのログインは手でする (タスクトレイの Tailscale のアイコンから Log in。dotfiles はログインに触らない)";
        let sys1 = sys(
            (3, vec![header_line(s)]),
            (0, vec![login.to_string(), "揃った".into()]),
        );
        let (o, out, calls) = run("tailscale", &sys1, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"]);
        assert!(out.contains("UAC の確認が出ます"));
        assert!(out.contains("Windows に Tailscale を入れました。"));
        assert_eq!(
            out.matches("tailnet へのログインは手でする").count(),
            1,
            "{out}"
        );
        // 3 でも固定した版が winget に無ければ打たない
        let blocked = sys(
            (
                3,
                vec![
                    header_line(s),
                    "⚠ 固定した版が winget show --versions に無い (書き間違いか、winget から消えた) ので入れられない"
                        .into(),
                ],
            ),
            (0, vec![]),
        );
        let (o, _, calls) = run("tailscale", &blocked, APPLY);
        assert_eq!(o[0].kind, Kind::Manual);
        assert_eq!(ends(&calls), vec!["-Check"]);
        assert!(o[0].notes[0].contains("winget show --id Tailscale.Tailscale --versions"));
        // 1: 古い・pin が無いなら Install-Tailscale を案内する (runner は上げない)。版が読めなければ確かめ方
        for (line, want) in [
            (
                "⚠ 固定した版      : 1.104.5 → 上げる",
                "PowerShell で Install-Tailscale を打つ",
            ),
            (
                "⚠ 固定した版      : 1.104.5 → 比べられない",
                "winget list --id Tailscale.Tailscale",
            ),
        ] {
            let sys2 = sys((1, vec![header_line(s), line.to_string()]), (0, vec![]));
            let (o, _, calls) = run("tailscale", &sys2, APPLY);
            assert_eq!(o[0].kind, Kind::Manual, "{line}");
            assert_eq!(ends(&calls), vec!["-Check"], "{line}");
            assert_eq!(o[0].notes.len(), 1, "{line}");
            assert!(o[0].notes[0].contains(want), "{line}: {:?}", o[0].notes);
        }
        // 0 (入っている版の方が新しいときも ps1 は 0): 揃っている
        let sys3 = sys(
            (
                0,
                vec![
                    header_line(s),
                    "  固定した版      : 1.104.5 → 入っている版の方が新しい (下げない)".into(),
                ],
            ),
            (9, vec![]),
        );
        let (o, out, calls) = run("tailscale", &sys3, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃っている")]);
        assert_eq!(ends(&calls), vec!["-Check"]);
        assert!(out.contains("Windows の Tailscale は、dotfiles で固定した版以上で入っています。"));
    }

    /// sshd: 道具の switch (windowsSshd) で on/off。3 は UAC を先に知らせて -IfMissing で入れる。1 は知らせるだけで、揃える前に人が
    /// 直すことは出力の印ごとに直し方を選ぶ
    #[test]
    fn sshd_installs_only_when_missing_and_only_warns_drift() {
        let s = spec("sshd");
        assert_eq!(s.gate, Gate::Tool("windowsSshd"));
        assert_eq!(s.order, 96);
        assert_eq!(s.script, "win/openssh/Install-Sshd.ps1");
        // 3: UAC を先に知らせてから -IfMissing
        let sys1 = sys(
            (
                3,
                vec![
                    header_line(s),
                    "⚠️ sshd が入っていない → Install-Sshd -IfMissing で入れる (UAC の確認が 1 回出る) ⚠️".into(),
                ],
            ),
            (0, vec!["入れた".into()]),
        );
        let (o, out, calls) = run("sshd", &sys1, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"]);
        assert!(out.contains("UAC の確認が出ます"));
        assert!(out.contains("Windows に sshd を入れて揃えました"));
        // check では -Check だけを打ち、apply で入れると出す
        let sys1c = sys((3, vec![header_line(s)]), (0, vec![]));
        let (o, _, calls) = run("sshd", &sys1c, Mode::Check);
        assert_eq!(o[0].kind, Kind::Missing);
        assert_eq!(
            o[0].text,
            "入っていない → apply で入れる (Install-Sshd.ps1 -IfMissing)"
        );
        assert_eq!(ends(&calls), vec!["-Check"]);
        // 1: ずれは Install-Sshd を案内する (runner は揃えない)。揃える前に人が直すことは、その直し方
        for (line, want) in [
            (
                "⚠️ dotfiles の形と揃っていない → Install-Sshd で揃える (UAC の確認が 1 回出る。sshd を起こし直すと、つないでいる SSH が切れることがある) ⚠️",
                "PowerShell で Install-Sshd を打つ",
            ),
            (
                "⚠️ OpenSSH が入っていない → 先に Install-OpenSSH -IfMissing で入れる (sshd はその MSI に足す) ⚠️",
                "Install-OpenSSH -IfMissing",
            ),
            (
                "⚠️ Windows の機能の OpenSSH Server が入っている → 先に外す (二重にしない。上の ※ の行) ⚠️",
                "Remove-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0",
            ),
            (
                "⚠️ AllowUsers に書けないユーザー名 → このユーザーでは dotfiles の sshd を使えない (上の ※ の行) ⚠️",
                "このユーザーでは dotfiles の sshd を使えない",
            ),
            (
                "⚠️ Windows Firewall が効いていないプロファイルがある → 先に有効にする (拒否の規則が効かない。上の ※ の行) ⚠️",
                "Set-NetFirewallProfile -Profile Domain,Private,Public -Enabled True",
            ),
            (
                "⚠️ sshd.exe はあるがサービス sshd が無い → Server の機能を外してから入れ直す (上の ※ の行) ⚠️",
                "sshd を止める・外す",
            ),
            (
                "⚠️ 鍵の写しに読めない行がある → ホストの値 (dotfiles-private の win/hosts の TOML の [sshd] authorizedKeys) を直して dotfiles apply を流し直す ⚠️",
                "[sshd] authorizedKeys どおりに置き直す",
            ),
            (
                "⚠️ ユーザーと送り元の写しに読めない値がある → ホストの値 (dotfiles-private の win/hosts の TOML の [sshd] allowUsers・allowFrom) を直して dotfiles apply を流し直す ⚠️",
                "[sshd] allowUsers・allowFrom どおりに置き直す",
            ),
        ] {
            let sys2 = sys((1, vec![header_line(s), line.to_string()]), (0, vec![]));
            let (o, _, calls) = run("sshd", &sys2, APPLY);
            assert_eq!(o[0].kind, Kind::Manual, "{line}");
            assert_eq!(ends(&calls), vec!["-Check"], "{line}");
            assert_eq!(o[0].notes.len(), 1, "{line}");
            assert!(o[0].notes[0].contains(want), "{line}: {:?}", o[0].notes);
        }
        // 入れかけで止まった (-IfMissing が 1): 引数なしの Install-Sshd を案内する (-IfMissing は 1 のとき何もしない)
        let sys4 = sys(
            (3, vec![header_line(s)]),
            (1, vec!["msiexec が失敗した (終了コード 1603)".into()]),
        );
        let (o, _, calls) = run("sshd", &sys4, APPLY);
        assert_eq!(o[0].kind, Kind::Failed);
        assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"]);
        assert!(
            o[0].notes
                .iter()
                .any(|n| n.contains("PowerShell で Install-Sshd を打つ")
                    && !n.contains("-IfMissing")),
            "{:?}",
            o[0].notes
        );
        // 0: 揃っている
        let sys3 = sys((0, vec![header_line(s), "揃っている".into()]), (9, vec![]));
        let (o, out, calls) = run("sshd", &sys3, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃っている")]);
        assert_eq!(ends(&calls), vec!["-Check"]);
        assert!(out.contains("Windows の sshd は、dotfiles の形"));
    }

    /// sshd の鍵の写し: ps1 を流す前に TOML の [sshd] authorizedKeys から写しを置き (apply)、check は差の行を前に足す。ps1 には -Check だけを
    /// 渡し、手で打つ -Check にも何も添えない。鍵の写しの読めない行の直し方は TOML と dotfiles apply。PowerShell が無くても写しは先に揃える
    #[test]
    fn sshd_places_the_keys_copy() {
        let s = spec("sshd");
        let key =
            r#"from="100.64.0.1" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKEFAKEFAKE herdr@phone"#;
        let runner_host =
            format!("[tools]\nwindowsSshd = true\n[sshd]\nauthorizedKeys = ['{key}']\n");
        let go = |sys: &FakeSys, mode: Mode, host: &str, home: &Path| {
            let t = TempDir::new("ps1");
            t.write(s.script, "# ps1\n");
            let mut out = Vec::new();
            let host =
                crate::host::parse(host, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
            let o = {
                let mut ctx = Ctx {
                    repo: t.path().to_path_buf(),
                    roots: Roots::from_home(home),
                    state_dir: t.path().join("state"),
                    host,
                    sys,
                    out: &mut out,
                };
                Ps1Step(s).run(&mut ctx, mode)
            };
            (o, String::from_utf8(out).unwrap())
        };
        let home = TempDir::new("ps1-home");
        let copy = Roots::from_home(home.path())
            .local_app_data
            .join("dotfiles/sshd/authorized_keys");
        let drift = "⚠️ dotfiles の形と揃っていない → Install-Sshd で揃える (UAC の確認が 1 回出る。sshd を起こし直すと、つないでいる SSH が切れることがある) ⚠️";
        // check: 写しの差の行が前に付き、写しは置かない
        let sys0 = sys((0, vec![header_line(s), "揃っている".into()]), (9, vec![]));
        let (o, _) = go(&sys0, Mode::Check, &runner_host, home.path());
        assert_eq!(o.len(), 2, "{o:?}");
        assert_eq!(o[0].kind, Kind::Fix);
        assert!(o[0].text.starts_with("鍵の写しが無い → apply で置く"));
        assert_eq!(o[1], Outcome::new(Kind::Ok, "揃っている"));
        assert!(!copy.exists());
        let calls: Vec<String> = sys0.call_args();
        assert!(
            calls
                .iter()
                .any(|c| c.contains("Install-Sshd.ps1' -Check; exit")),
            "{calls:?}"
        );
        assert!(!calls.iter().any(|c| c.contains("KeysFrom")), "{calls:?}");
        // apply: 写しを置いてから -Check (ずれは Install-Sshd を案内するだけ)
        let sys1 = sys((1, vec![header_line(s), drift.into()]), (0, vec![]));
        let (o, out) = go(&sys1, APPLY, &runner_host, home.path());
        assert_eq!(o.len(), 1, "{o:?}");
        assert_eq!(o[0].kind, Kind::Manual);
        assert!(o[0].notes[0].contains("PowerShell で Install-Sshd を打つ"));
        assert!(out.contains("鍵の写しを置きました (1 本"));
        assert_eq!(
            std::fs::read_to_string(&copy).unwrap(),
            super::super::sshd_keys::copy_text(&[key.to_string()])
        );
        // 鍵の写しの読めない行: TOML と dotfiles apply で直す
        let bad = "⚠️ 鍵の写しに読めない行がある → ホストの値 (dotfiles-private の win/hosts の TOML の [sshd] authorizedKeys) を直して dotfiles apply を流し直す ⚠️";
        let sys2 = sys((1, vec![header_line(s), bad.into()]), (0, vec![]));
        let (o, _) = go(&sys2, Mode::Check, &runner_host, home.path());
        assert_eq!(o.len(), 1);
        assert!(
            o[0].notes[0].contains("[sshd] authorizedKeys どおりに置き直す"),
            "{:?}",
            o[0].notes
        );
        // -Check の時間切れ: 手で打つ -Check には何も添えない
        let sys3 = sys((-1, vec![]), (0, vec![]));
        let (o, _) = go(&sys3, Mode::Check, &runner_host, home.path());
        assert!(
            o[0].notes[0].contains("PowerShell で Install-Sshd -Check を打つと"),
            "{:?}",
            o[0].notes
        );
        // PowerShell が無くても、写しは先に揃える (鍵を外すと写しを消す)
        let nopwsh = FakeSys::new(|_| unreachable!());
        let (o, out) = go(&nopwsh, APPLY, "[tools]\nwindowsSshd = true\n", home.path());
        assert!(out.contains("鍵の写しを消しました"), "{out}");
        assert!(!copy.exists());
        assert_eq!(o.last().unwrap().kind, Kind::Failed);
    }

    /// sshd のユーザーと送り元の写し: ps1 を流す前に TOML の [sshd] allowUsers・allowFrom から写しを置き (apply。鍵の写しの後。PowerShell が
    /// 無くても)、check は差の行を鍵の写しの行の後ろ・ps1 の行の前に足す
    #[test]
    fn sshd_places_the_allow_copy() {
        let s = spec("sshd");
        let key =
            r#"from="100.64.0.1" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKEFAKEFAKE herdr@phone"#;
        let runner_host = format!(
            "[tools]\nwindowsSshd = true\n[sshd]\nauthorizedKeys = ['{key}']\nallowUsers = [\"alice\"]\nallowFrom = [\"100.64.0.1\", \"::1\"]\n"
        );
        let go = |sys: &FakeSys, mode: Mode, host: &str, home: &Path| {
            let t = TempDir::new("ps1");
            t.write(s.script, "# ps1\n");
            let mut out = Vec::new();
            let host =
                crate::host::parse(host, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
            let o = {
                let mut ctx = Ctx {
                    repo: t.path().to_path_buf(),
                    roots: Roots::from_home(home),
                    state_dir: t.path().join("state"),
                    host,
                    sys,
                    out: &mut out,
                };
                Ps1Step(s).run(&mut ctx, mode)
            };
            (o, String::from_utf8(out).unwrap())
        };
        let home = TempDir::new("ps1-home");
        let allow = Roots::from_home(home.path())
            .local_app_data
            .join("dotfiles/sshd/allow.json");
        // check: 鍵の写しの行・ユーザーと送り元の写しの行・ps1 の行の順。写しは置かない
        let sys0 = sys((0, vec![header_line(s), "揃っている".into()]), (9, vec![]));
        let (o, _) = go(&sys0, Mode::Check, &runner_host, home.path());
        assert_eq!(o.len(), 3, "{o:?}");
        assert!(o[0].text.starts_with("鍵の写しが無い → apply で置く"));
        assert!(
            o[1].text
                .starts_with("ユーザーと送り元の写しが無い → apply で置く"),
            "{}",
            o[1].text
        );
        assert_eq!(o[2], Outcome::new(Kind::Ok, "揃っている"));
        assert!(!allow.exists());
        // apply: 写しを置いてから -Check
        let sys1 = sys((0, vec![header_line(s), "揃っている".into()]), (9, vec![]));
        let (o, out) = go(&sys1, APPLY, &runner_host, home.path());
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃っている")]);
        assert!(
            out.contains("ユーザーと送り元の写しを置きました (allowUsers = alice・allowFrom = 100.64.0.1・::1)"),
            "{out}"
        );
        assert_eq!(
            std::fs::read_to_string(&allow).unwrap(),
            super::super::sshd_allow::copy_text(
                Some(&["alice".to_string()]),
                Some(&["100.64.0.1".to_string(), "::1".to_string()])
            )
        );
        // PowerShell が無くても、写しは先に揃える (値を外すと写しを消す)
        let nopwsh = FakeSys::new(|_| unreachable!());
        let (o, out) = go(&nopwsh, APPLY, "[tools]\nwindowsSshd = true\n", home.path());
        assert!(out.contains("ユーザーと送り元の写しを消しました"), "{out}");
        assert!(!allow.exists());
        assert_eq!(o.last().unwrap().kind, Kind::Failed);
    }

    /// sshd の tailnet から開けるポートの写し: ps1 を流す前に TOML の [sshd.tailnetTcpPorts] から写しを置き (apply。鍵の写し・ユーザーと送り元の
    /// 写しの後。PowerShell が無くても)、check は差の行をユーザーと送り元の写しの行の後ろ・ps1 の行の前に足す
    #[test]
    fn sshd_places_the_ports_copy() {
        let s = spec("sshd");
        let runner_host = "[tools]\nwindowsSshd = true\n[sshd]\nauthorizedKeys = []\nallowFrom = [\"100.64.0.10\"]\n\n[sshd.tailnetTcpPorts]\n8443 = [\"100.64.0.10\"]\n";
        let go = |sys: &FakeSys, mode: Mode, host: &str, home: &Path| {
            let t = TempDir::new("ps1");
            t.write(s.script, "# ps1\n");
            let mut out = Vec::new();
            let host =
                crate::host::parse(host, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
            let o = {
                let mut ctx = Ctx {
                    repo: t.path().to_path_buf(),
                    roots: Roots::from_home(home),
                    state_dir: t.path().join("state"),
                    host,
                    sys,
                    out: &mut out,
                };
                Ps1Step(s).run(&mut ctx, mode)
            };
            (o, String::from_utf8(out).unwrap())
        };
        let home = TempDir::new("ps1-home");
        let ports = Roots::from_home(home.path())
            .local_app_data
            .join("dotfiles/sshd/tailnet-tcp-ports.json");
        // check: 鍵の写しの行・ユーザーと送り元の写しの行・開けるポートの写しの行・ps1 の行の順。写しは置かない
        let sys0 = sys((0, vec![header_line(s), "揃っている".into()]), (9, vec![]));
        let (o, _) = go(&sys0, Mode::Check, runner_host, home.path());
        assert_eq!(o.len(), 4, "{o:?}");
        assert!(o[0].text.starts_with("鍵の写しが無い → apply で置く"));
        assert!(
            o[1].text
                .starts_with("ユーザーと送り元の写しが無い → apply で置く")
        );
        assert!(
            o[2].text
                .starts_with("tailnet から開けるポートの写しが無い → apply で置く"),
            "{}",
            o[2].text
        );
        assert_eq!(o[3], Outcome::new(Kind::Ok, "揃っている"));
        assert!(!ports.exists());
        // apply: 写しを置いてから -Check。ずれ (拒否の規則が前の形) は Install-Sshd を案内するだけ
        let drift = "⚠️ dotfiles の形と揃っていない → Install-Sshd で揃える (UAC の確認が 1 回出る。sshd を起こし直すと、つないでいる SSH が切れることがある) ⚠️";
        let sys1 = sys((1, vec![header_line(s), drift.into()]), (0, vec![]));
        let (o, out) = go(&sys1, APPLY, runner_host, home.path());
        assert_eq!(o.len(), 1, "{o:?}");
        assert_eq!(o[0].kind, Kind::Manual);
        assert!(o[0].notes[0].contains("PowerShell で Install-Sshd を打つ"));
        assert!(
            out.contains(
                "tailnet から開けるポートの写しを置きました (tailnetTcpPorts = 8443 (送り元 1 個))"
            ),
            "{out}"
        );
        let want = crate::host::parse(
            runner_host,
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap()
        .sshd_tailnet_tcp_ports
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(&ports).unwrap(),
            super::super::sshd_ports::copy_text(&want)
        );
        // 写しの読めない値: TOML と dotfiles apply で直す
        let bad = "⚠️ tailnet から開けるポートの写しに読めない値がある → ホストの値 (dotfiles-private の win/hosts の TOML の [sshd.tailnetTcpPorts]) を直して dotfiles apply を流し直す ⚠️";
        let sys2 = sys((1, vec![header_line(s), bad.into()]), (0, vec![]));
        let (o, _) = go(&sys2, Mode::Check, runner_host, home.path());
        assert_eq!(o.len(), 1, "{o:?}");
        assert!(
            o[0].notes[0].contains("[sshd.tailnetTcpPorts] どおりに置き直す"),
            "{:?}",
            o[0].notes
        );
        // PowerShell が無くても、写しは先に揃える (値を外すと写しを消す)
        let nopwsh = FakeSys::new(|_| unreachable!());
        let (o, out) = go(&nopwsh, APPLY, "[tools]\nwindowsSshd = true\n", home.path());
        assert!(
            out.contains("tailnet から開けるポートの写しを消しました"),
            "{out}"
        );
        assert!(!ports.exists());
        assert_eq!(o.last().unwrap().kind, Kind::Failed);
    }

    /// op-reason: 道具の switch (onePassword) で on/off。Install-OpReason.ps1 は -IfMissing を持たないので、3 (入っていない) も 1 (揃って
    /// いない。締めの行は見ない) も引数なしで流す (もとの WSL の script と同じ)。前に出す行は手順の字
    #[test]
    fn op_reason_installs_and_replaces_with_only_the_relay_argument() {
        let s = spec("op-reason");
        assert_eq!(s.gate, Gate::Tool("onePassword"));
        assert_eq!(s.order, 90);
        assert_eq!(s.script, "win/op-reason/Install-OpReason.ps1");
        let install_notice = s.install_notice.unwrap();
        let sync_notice = s.sync_notice.unwrap();
        let missing = (
            3,
            vec![
                header_line(s),
                "⚠️ op-reason が入っていない → Install-OpReason で入れる ⚠️".into(),
            ],
        );
        // 3: check は -Check (と中継の -SshRelay) だけで missing、dry-run は打つはずのもの (ps1 の名前) を出す
        let sys1 = sys(missing.clone(), (9, vec![]));
        let (o, _, calls) = run("op-reason", &sys1, Mode::Check);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Missing,
                "入っていない → apply で入れる (Install-OpReason.ps1)"
            )]
        );
        assert_eq!(ends(&calls), vec![OFF_CHECK]);
        let sys2 = sys(missing.clone(), (9, vec![]));
        let (o, out, calls) = run("op-reason", &sys2, Mode::DryRun { force: false });
        assert_eq!(o[0].kind, Kind::Missing);
        assert!(
            out.contains("[dry-run] Install-OpReason.ps1 を流す (入れる)\n"),
            "{out}"
        );
        assert_eq!(ends(&calls), vec![OFF_CHECK]);
        // 3 → apply は -SshRelay だけで入れ、手順の字の前置きと入れた後の行を出す
        let sys3 = sys(missing.clone(), (0, vec!["揃った".into()]));
        let (o, out, calls) = run("op-reason", &sys3, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(ends(&calls), vec![OFF_CHECK, OFF]);
        assert!(calls[1].contains("Install-OpReason.ps1' -SshRelay 'off'; exit $LASTEXITCODE"));
        assert!(out.contains(&format!("{install_notice}\n")), "{out}");
        assert!(!out.contains("秒まで待ちます"), "{out}");
        for l in s.installed {
            assert!(out.contains(&format!("{l}\n")), "{out}");
        }
        // 1: 締めの行が無くても (WSL は見ない) -SshRelay だけで入れ替える。check は fix
        let drift = (
            1,
            vec![
                header_line(s),
                "⚠ 固定した版 : 0.3.0 → 入れ替える (上げる)".into(),
            ],
        );
        let sys4 = sys(drift.clone(), (9, vec![]));
        let (o, _, calls) = run("op-reason", &sys4, Mode::Check);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Fix,
                "固定した版と揃っていない → apply で揃える (Install-OpReason.ps1)"
            )]
        );
        assert_eq!(ends(&calls), vec![OFF_CHECK]);
        let sys5 = sys(drift.clone(), (0, vec!["揃った".into()]));
        let (o, out, calls) = run("op-reason", &sys5, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")]);
        assert_eq!(ends(&calls), vec![OFF_CHECK, OFF]);
        assert!(out.contains(&format!("{sync_notice}\n")), "{out}");
        for l in s.synced {
            assert!(out.contains(&format!("{l}\n")), "{out}");
        }
        // 揃えられない (動いている op-reason.exe で止まった・落とせない): failed。直し方は PowerShell と apply で、op の呼び出しが終わってから
        for (check, did) in [(missing, "入れられなかった"), (drift, "揃えられなかった")]
        {
            let sys6 = sys(
                check,
                (
                    1,
                    vec!["op-reason.exe が動いていて置き場所を入れ替えられない。".into()],
                ),
            );
            let (o, _, calls) = run("op-reason", &sys6, APPLY);
            assert_eq!(o.len(), 1);
            assert_eq!(o[0].kind, Kind::Failed);
            assert_eq!(o[0].text, format!("{did} (終了コード 1。上の出力を見る)"));
            assert_eq!(ends(&calls), vec![OFF_CHECK, OFF]);
            assert!(
                o[0].notes
                    .iter()
                    .any(|n| n.contains("PowerShell で Install-OpReason を打つ")
                        && n.contains("dotfiles apply --steps op-reason")
                        && n.contains("op の呼び出しが終わってから")),
                "{:?}",
                o[0].notes
            );
        }
        // 0: 揃っている
        let sys7 = sys((0, vec![header_line(s), "揃っている".into()]), (9, vec![]));
        let (o, out, calls) = run("op-reason", &sys7, APPLY);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃っている")]);
        assert_eq!(ends(&calls), vec![OFF_CHECK]);
        assert!(out.contains(&format!("{}\n", s.ok_text)), "{out}");
        // -Check の時間切れ: -Check はネットワークも winget も使わないので、winget の見込みは添えない
        let sys8 = sys((-1, vec![]), (9, vec![]));
        let (o, _, calls) = run("op-reason", &sys8, APPLY);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(
            o[0].text.contains("60 秒たっても終わらなかった"),
            "{}",
            o[0].text
        );
        assert!(!o[0].text.contains("winget"), "{}", o[0].text);
        assert_eq!(ends(&calls), vec![OFF_CHECK]);
    }

    /// ask-reason: 道具の switch (windowsAskReason) で on/off し、hook の手順 (order 50) より先に流す。Install-AskReason.ps1 は -IfMissing を
    /// 持たないので、3 (入っていない) も 1 (揃っていない。締めの行を見ない) も引数なしで流す。動いている ask-reason.exe で止まったら failed で、
    /// 直し方は PowerShell と apply
    #[test]
    fn ask_reason_installs_and_replaces_without_arguments() {
        let s = spec("ask-reason");
        assert_eq!(s.gate, Gate::Tool("windowsAskReason"));
        assert_eq!(s.order, 49);
        assert_eq!(s.policy, Policy::Replace);
        assert!(!s.uac);
        for hook_step in ["claude-hook", "codex-hooks", "agy-hooks"] {
            let order = super::super::all()
                .iter()
                .find(|st| st.info().id == hook_step)
                .unwrap()
                .info()
                .order;
            assert!(s.order < order, "{hook_step} より先に流す");
        }
        let install_notice = s.install_notice.unwrap();
        let sync_notice = s.sync_notice.unwrap();
        let on = Some(super::super::ask_reason_hook::test_support::HOST);
        let missing = (
            3,
            vec![
                header_line(s),
                "⚠️ ask-reason が入っていない → Install-AskReason で入れる ⚠️".into(),
            ],
        );
        // 3: check は -Check だけで missing、dry-run は打つはずのものを出す
        let sys1 = sys(missing.clone(), (9, vec![]));
        let (o, _, calls) = run_host("ask-reason", &sys1, Mode::Check, on);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Missing,
                "入っていない → apply で入れる (Install-AskReason.ps1)"
            )]
        );
        assert_eq!(ends(&calls), vec!["-Check"]);
        let sys2 = sys(missing.clone(), (9, vec![]));
        let (o, out, _) = run_host("ask-reason", &sys2, Mode::DryRun { force: false }, on);
        assert_eq!(o[0].kind, Kind::Missing);
        assert!(
            out.contains("[dry-run] Install-AskReason.ps1 を流す (入れる)\n"),
            "{out}"
        );
        // 3 → apply は引数なしで入れ、手順の字の前置きと入れた後の行を出す
        let sys3 = sys(missing.clone(), (0, vec!["揃った".into()]));
        let (o, out, calls) = run_host("ask-reason", &sys3, APPLY, on);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(ends(&calls), vec!["-Check", ""]);
        assert!(
            calls[1].ends_with("Install-AskReason.ps1'; exit $LASTEXITCODE"),
            "{}",
            calls[1]
        );
        assert!(out.contains(&format!("{install_notice}\n")), "{out}");
        for l in s.installed {
            assert!(out.contains(&format!("{l}\n")), "{out}");
        }
        // 1: 締めの行を見ずに引数なしで入れ替える。check は fix
        let drift = (
            1,
            vec![
                header_line(s),
                "⚠ 固定した版       : 0.2.0 → 入れ替える (上げる)".into(),
            ],
        );
        let sys4 = sys(drift.clone(), (9, vec![]));
        let (o, _, _) = run_host("ask-reason", &sys4, Mode::Check, on);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Fix,
                "固定した版と揃っていない → apply で揃える (Install-AskReason.ps1)"
            )]
        );
        let sys5 = sys(drift.clone(), (0, vec!["揃った".into()]));
        let (o, out, calls) = run_host("ask-reason", &sys5, APPLY, on);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")]);
        assert_eq!(ends(&calls), vec!["-Check", ""]);
        assert!(out.contains(&format!("{sync_notice}\n")), "{out}");
        // 揃えられない (動いている ask-reason.exe で止まった・落とせない): failed。直し方は PowerShell と apply で、窓を閉じてから
        let sys6 = sys(
            drift,
            (
                1,
                vec!["ask-reason.exe が動いていて置き場所を入れ替えられない。".into()],
            ),
        );
        let (o, _, _) = run_host("ask-reason", &sys6, APPLY, on);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(
            o[0].notes
                .iter()
                .any(|n| n.contains("PowerShell で Install-AskReason を打った")
                    && n.contains(
                        "dotfiles apply --steps ask-reason,claude-hook,codex-hooks,agy-hooks"
                    )),
            "{:?}",
            o[0].notes
        );
        // 直し方の文の --steps に並べた手順の名前は、どれも本当の手順 (手順の名前を変えたら、この文も直す)
        let known: Vec<&str> = super::super::all().iter().map(|s| s.info().id).collect();
        let listed: Vec<String> = o[0]
            .notes
            .iter()
            .filter_map(|n| n.split("dotfiles apply --steps ").nth(1))
            .flat_map(|rest| {
                rest.split(' ')
                    .next()
                    .unwrap_or("")
                    .split(',')
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(listed.len(), 4, "{listed:?}");
        for id in &listed {
            assert!(known.contains(&id.as_str()), "{id} が手順に無い");
        }
        // switch が off のホスト (グループ minimum の既定) では流れない
        let minimum = crate::host::parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        assert!(s.gate.off_reason(&minimum).is_some());
    }

    /// 本物の Install-AskReason.ps1 の字: 状態の表の見出しと締めの行 (runner は見出しと終了コードで分け、締めの行の印は見ない)
    #[test]
    fn ask_reason_ps1_prints_the_header_and_verdicts() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(spec("ask-reason").script),
        )
        .unwrap();
        for want in [
            "ask-reason (GitHub の Release、$InstallDir)",
            "⚠️ ask-reason が入っていない → Install-AskReason で入れる ⚠️",
            "⚠️ 固定した版と揃っていない → Install-AskReason で揃える ⚠️",
        ] {
            assert!(
                text.contains(want),
                "Install-AskReason.ps1 に「{want}」が無い"
            );
        }
    }

    /// link-picker を入れるホスト
    const LINK_PICKER_ON: &str = "[tools]\nwindowsLinkPicker = true\n";
    /// Install-LinkPicker.ps1 の、既定のブラウザでないときの締めの行
    const LINK_PICKER_NOT_DEFAULT: &str = "⚠️ Link Picker が既定のブラウザでない → 設定 → アプリ → 既定のアプリ で Link Picker を選ぶ ⚠️";
    /// Install-LinkPicker.ps1 の、置き場所の exe で登録されていないときの締めの行
    const LINK_PICKER_UNREGISTERED: &str = "⚠️ link-picker がこの置き場所の exe でブラウザとして登録されていない → link-picker の設定の窓の「登録し直す」を押す ⚠️";

    /// link-picker: 道具の switch (windowsLinkPicker) で on/off する Windows にしか無い手順。Install-LinkPicker.ps1 は -IfMissing を持たないので、
    /// 3 (入っていない) も 1 (揃っていない) も引数なしで流す (Replace)。締めの行が登録と既定のブラウザ (人の切り替える設定) だけなら、版は揃っている
    /// 扱いで入れ直さず、⚠ (Manual) の行を足す (入れた後も同じ)。確かめられない ※ の印は · の行にする。※ の行には段の印を付ける
    #[test]
    fn link_picker_installs_replaces_and_leaves_the_default_browser_to_the_person() {
        let s = spec("link-picker");
        assert_eq!(s.gate, Gate::Tool("windowsLinkPicker"));
        assert_eq!(s.order, 97);
        assert_eq!(s.policy, Policy::Replace);
        assert!(!s.uac);
        assert!(s.link_picker);
        let on = Some(LINK_PICKER_ON);
        let missing = (
            3,
            vec![
                header_line(s),
                "⚠️ link-picker が入っていない → Install-LinkPicker で入れる ⚠️".into(),
            ],
        );
        // 3: check は -Check だけで missing
        let sys1 = sys(missing.clone(), (9, vec![]));
        let (o, _, calls) = run_host("link-picker", &sys1, Mode::Check, on);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Missing,
                "入っていない → apply で入れる (Install-LinkPicker.ps1)"
            )]
        );
        assert_eq!(ends(&calls), vec!["-Check"]);
        // 3 → apply は引数なしで入れる。入れた後に既定のブラウザでなければ (1 で締めの行がそれだけ)、入れた扱いで ⚠ を足す
        let sys2 = sys(
            missing,
            (
                1,
                vec![
                    "揃った (版と部品)。登録か既定のブラウザは人が直す:".into(),
                    LINK_PICKER_NOT_DEFAULT.into(),
                ],
            ),
        );
        let (o, out, calls) = run_host("link-picker", &sys2, APPLY, on);
        assert_eq!(o.len(), 2, "{o:?}");
        assert_eq!(o[0], Outcome::new(Kind::Ok, "入れた"));
        assert_eq!(
            (o[1].kind, o[1].text.as_str()),
            (Kind::Manual, s.alerts[1].text)
        );
        assert_eq!(ends(&calls), vec!["-Check", ""]);
        assert!(
            out.contains(&format!("{}\n", s.install_notice.unwrap())),
            "{out}"
        );
        for l in s.installed {
            assert!(out.contains(&format!("{l}\n")), "{out}");
        }
        // 1 で締めの行が既定のブラウザだけ: 揃っている扱いで、何も打たずに ⚠ を足す (check も apply も)
        let only_default = (
            1,
            vec![
                header_line(s),
                "⚠ 既定のブラウザ   : Link Picker でない (http: なし・https: なし)".into(),
                LINK_PICKER_NOT_DEFAULT.into(),
            ],
        );
        for mode in [Mode::Check, APPLY] {
            let sys3 = sys(only_default.clone(), (9, vec![]));
            let (o, _, calls) = run_host("link-picker", &sys3, mode, on);
            assert_eq!(o.len(), 2, "{mode:?}: {o:?}");
            assert_eq!(o[0], Outcome::new(Kind::Ok, "揃っている"));
            assert_eq!(
                (o[1].kind, o[1].text.as_str()),
                (Kind::Manual, s.alerts[1].text)
            );
            assert_eq!(ends(&calls), vec!["-Check"], "{mode:?}");
        }
        // 登録も無ければ ⚠ が 2 つ (登録・既定のブラウザの順)
        let sys4 = sys(
            (
                1,
                vec![
                    header_line(s),
                    LINK_PICKER_UNREGISTERED.into(),
                    LINK_PICKER_NOT_DEFAULT.into(),
                ],
            ),
            (9, vec![]),
        );
        let (o, _, _) = run_host("link-picker", &sys4, Mode::Check, on);
        assert_eq!(
            o.iter()
                .map(|x| (x.kind, x.text.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (Kind::Ok, "揃っている"),
                (Kind::Manual, s.alerts[0].text),
                (Kind::Manual, s.alerts[1].text)
            ]
        );
        // 1 で版がずれていれば (締めの行が揃え方): check は fix、apply は引数なしで入れ替える
        let drift = (
            1,
            vec![
                header_line(s),
                "⚠️ 固定した版と揃っていない → Install-LinkPicker で揃える ⚠️".into(),
            ],
        );
        let sys5 = sys(drift.clone(), (9, vec![]));
        let (o, _, _) = run_host("link-picker", &sys5, Mode::Check, on);
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Fix,
                "固定した版と揃っていない → apply で揃える (Install-LinkPicker.ps1)"
            )]
        );
        let sys6 = sys(drift.clone(), (0, vec!["揃った".into()]));
        let (o, out, calls) = run_host("link-picker", &sys6, APPLY, on);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")]);
        assert_eq!(ends(&calls), vec!["-Check", ""]);
        assert!(
            out.contains(&format!("{}\n", s.sync_notice.unwrap())),
            "{out}"
        );
        // 揃えられない (動いている link-picker.exe で止まった・落とせない): failed で、窓を閉じてからの直し方
        let sys7 = sys(
            drift,
            (
                1,
                vec!["link-picker.exe が動いていて置き場所を入れ替えられない。".into()],
            ),
        );
        let (o, _, _) = run_host("link-picker", &sys7, APPLY, on);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(
            o[0].notes.iter().any(|n| n.contains("Install-LinkPicker")
                && n.contains("dotfiles apply --steps link-picker")),
            "{:?}",
            o[0].notes
        );
        // 確かめられない (※ の印): 揃っている扱いのまま · を足す
        let sys8 = sys(
            (
                0,
                vec![
                    header_line(s),
                    "※ link-picker.exe で登録と既定のブラウザを確かめられない (exe が起きない・答えを読めない)".into(),
                    "揃っている".into(),
                ],
            ),
            (9, vec![]),
        );
        let (o, _, _) = run_host("link-picker", &sys8, Mode::Check, on);
        assert_eq!(
            o.iter()
                .map(|x| (x.kind, x.text.as_str()))
                .collect::<Vec<_>>(),
            vec![(Kind::Ok, "揃っている"), (Kind::Info, s.notices[0].text)]
        );
        // ※ の行には段の印を付ける
        let mut notes: Vec<&str> = s.sync_fix.to_vec();
        for m in s.notices.iter().chain(s.alerts) {
            notes.extend(m.notes.iter().copied());
        }
        assert!(!notes.is_empty());
        for n in notes {
            assert!(crate::report::note_tier(n).is_some(), "{n}");
        }
        // switch が off のホスト (グループ minimum の既定) では流れない
        let minimum = crate::host::parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        assert!(s.gate.off_reason(&minimum).is_some());
    }

    /// link-picker は、ホストの値の [linkPicker] を -Check にも揃える流れにも渡す (既定の msi と、足さない部品は渡さない)。手で打つ -Check の
    /// 案内にも同じ引数を添える。[linkPicker] を渡すのは link-picker の手順だけ
    #[test]
    fn link_picker_passes_the_install_method_and_parts() {
        let s = spec("link-picker");
        let drift = (
            1,
            vec![
                header_line(s),
                "⚠️ 固定した版と揃っていない → Install-LinkPicker で揃える ⚠️".into(),
            ],
        );
        let zip_host = format!("{LINK_PICKER_ON}[linkPicker]\ninstallMethod = \"zip\"\n");
        let parts_host =
            format!("{LINK_PICKER_ON}[linkPicker]\ndesktopShortcut = true\nuserPath = true\n");
        let path_host = format!("{LINK_PICKER_ON}[linkPicker]\nuserPath = true\n");
        for (host, check_end, apply_end, manual_needle) in [
            (
                LINK_PICKER_ON,
                "-Check",
                "",
                "PowerShell で Install-LinkPicker -Check を打つ",
            ),
            (
                zip_host.as_str(),
                "-Check -Method 'zip'",
                "-Method 'zip'",
                "PowerShell で Install-LinkPicker -Check -Method zip を打つ",
            ),
            (
                parts_host.as_str(),
                "-Check -DesktopShortcut -UserPath",
                "-DesktopShortcut -UserPath",
                "PowerShell で Install-LinkPicker -Check -DesktopShortcut -UserPath を打つ",
            ),
            (
                path_host.as_str(),
                "-Check -UserPath",
                "-UserPath",
                "PowerShell で Install-LinkPicker -Check -UserPath を打つ",
            ),
        ] {
            let sys1 = sys(drift.clone(), (0, vec!["揃った".into()]));
            let (o, _, calls) = run_host("link-picker", &sys1, APPLY, Some(host));
            assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")], "{host}");
            assert_eq!(ends(&calls), vec![check_end, apply_end], "{host}");
            let sys2 = sys((-1, vec![]), (9, vec![]));
            let (o, _, _) = run_host("link-picker", &sys2, Mode::Check, Some(host));
            assert!(
                o[0].notes.iter().any(|n| n.contains(manual_needle)),
                "{host}: {:?}",
                o[0].notes
            );
            // 揃えられなかったときの直し方のコマンドにも、同じ引数を添える (zip のホストに MSI の入れ方を案内しない)
            let sys3 = sys(drift.clone(), (1, vec!["MSI を入れられなかった".into()]));
            let (o, _, _) = run_host("link-picker", &sys3, APPLY, Some(host));
            assert_eq!(o[0].kind, Kind::Failed, "{host}");
            let fix = format!(
                "PowerShell で Install-LinkPicker{} を打つか",
                apply_end
                    .replace('\'', "")
                    .split_whitespace()
                    .fold(String::new(), |a, w| a + " " + w)
            );
            assert!(
                o[0].notes.iter().any(|n| n.contains(&fix)),
                "{host}: {fix}: {:?}",
                o[0].notes
            );
        }
        let ask = "[tools]\nwindowsLinkPicker = true\nwindowsAskReason = true\n[linkPicker]\ninstallMethod = \"zip\"\n";
        let sys3 = sys((0, vec![header_line(spec("ask-reason"))]), (9, vec![]));
        let (_, _, calls) = run_host("ask-reason", &sys3, Mode::Check, Some(ask));
        assert_eq!(ends(&calls), vec!["-Check"]);
        let with: Vec<&str> = SPECS
            .iter()
            .filter(|s| s.link_picker)
            .map(|s| s.id)
            .collect();
        assert_eq!(with, vec!["link-picker"]);
    }

    /// 本物の Install-LinkPicker.ps1 は、runner が読む状態の表の見出しと、runner が渡す引数 (-Method msi|zip・-DesktopShortcut・-UserPath) を持つ。
    /// 改行はそろえてから比べる (Windows の checkout は CRLF)
    #[test]
    fn link_picker_ps1_takes_the_arguments_the_runner_passes() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(spec("link-picker").script),
        )
        .unwrap()
        .replace("\r\n", "\n");
        for want in [
            "link-picker (GitHub の Release、$InstallDir)",
            "[ValidateSet('msi', 'zip')]\n    [string]$Method = 'msi',",
            "[switch]$DesktopShortcut,",
            "[switch]$UserPath",
            "⚠️ link-picker が入っていない → $fixCommand で入れる ⚠️",
        ] {
            assert!(
                text.contains(want),
                "Install-LinkPicker.ps1 に「{want}」が無い"
            );
        }
    }

    /// pJPD を入れるホスト
    const PJPD_ON: &str = "[tools]\nwindowsPjpd = true\n";

    /// pJPD: 道具の switch (windowsPjpd) で on/off し、3 も 1 も引数なしで流す (Replace)。ホストの値の [pjpd] の -Method zip・
    /// -JsonDispatcher $false を -Check にも揃える流れにも、手で打つ案内にも渡す。[pjpd] を渡すのは pjpd の手順だけ
    #[test]
    fn pjpd_installs_syncs_and_passes_host_options() {
        let s = spec("pjpd");
        assert_eq!(s.gate, Gate::Tool("windowsPjpd"));
        assert_eq!(s.order, 97);
        assert_eq!(s.policy, Policy::Replace);
        assert!(!s.uac);
        assert!(s.pjpd);
        let minimum = crate::host::parse(
            "group = \"minimum\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let almost = crate::host::parse(
            "group = \"almost\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let all = crate::host::parse(
            "group = \"all\"\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        assert!(s.gate.off_reason(&minimum).is_some());
        assert!(s.gate.off_reason(&almost).is_none());
        assert!(s.gate.off_reason(&all).is_none());

        let missing = (
            3,
            vec![
                header_line(s),
                "⚠️ pJPD が入っていない → Install-Pjpd で入れる ⚠️".into(),
            ],
        );
        let sys1 = sys(missing.clone(), (0, vec!["揃った".into()]));
        let (o, out, calls) = run_host("pjpd", &sys1, APPLY, Some(PJPD_ON));
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(ends(&calls), vec!["-Check", ""]);
        assert!(out.contains(&format!("{}\n", s.install_notice.unwrap())));

        let drift = (
            1,
            vec![
                header_line(s),
                "⚠️ 固定した版と揃っていない → Install-Pjpd で揃える ⚠️".into(),
            ],
        );
        let zip_host = format!("{PJPD_ON}[pjpd]\ninstallMethod = \"zip\"\n");
        let no_disp_host = format!("{PJPD_ON}[pjpd]\njsonDispatcher = false\n");
        let both_host =
            format!("{PJPD_ON}[pjpd]\ninstallMethod = \"zip\"\njsonDispatcher = false\n");
        for (host, check_end, apply_end, manual_needle) in [
            (
                PJPD_ON,
                "-Check",
                "",
                "PowerShell で Install-Pjpd -Check を打つ",
            ),
            (
                zip_host.as_str(),
                "-Check -Method 'zip'",
                "-Method 'zip'",
                "PowerShell で Install-Pjpd -Check -Method zip を打つ",
            ),
            (
                no_disp_host.as_str(),
                "-Check -JsonDispatcher $false",
                "-JsonDispatcher $false",
                "PowerShell で Install-Pjpd -Check -JsonDispatcher $false を打つ",
            ),
            (
                both_host.as_str(),
                "-Check -Method 'zip' -JsonDispatcher $false",
                "-Method 'zip' -JsonDispatcher $false",
                "PowerShell で Install-Pjpd -Check -Method zip -JsonDispatcher $false を打つ",
            ),
        ] {
            let sys2 = sys(drift.clone(), (0, vec!["揃った".into()]));
            let (o, _, calls) = run_host("pjpd", &sys2, APPLY, Some(host));
            assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")], "{host}");
            assert_eq!(ends(&calls), vec![check_end, apply_end], "{host}");
            let sys3 = sys((-1, vec![]), (9, vec![]));
            let (o, _, _) = run_host("pjpd", &sys3, Mode::Check, Some(host));
            assert!(
                o[0].notes.iter().any(|n| n.contains(manual_needle)),
                "{host}: {:?}",
                o[0].notes
            );
            let sys4 = sys(drift.clone(), (1, vec!["MSI の導入が失敗した".into()]));
            let (o, _, _) = run_host("pjpd", &sys4, APPLY, Some(host));
            assert_eq!(o[0].kind, Kind::Failed, "{host}");
            let fix = format!(
                "PowerShell で Install-Pjpd{} を打つか",
                apply_end
                    .replace('\'', "")
                    .split_whitespace()
                    .fold(String::new(), |a, w| a + " " + w)
            );
            assert!(
                o[0].notes.iter().any(|n| n.contains(&fix)),
                "{host}: {fix}: {:?}",
                o[0].notes
            );
        }
        let with: Vec<&str> = SPECS.iter().filter(|s| s.pjpd).map(|s| s.id).collect();
        assert_eq!(with, vec!["pjpd"]);
    }

    /// 本物の Install-Pjpd.ps1 は、runner が読む状態の表の見出しと、runner が渡す引数 (-Method msi|zip・-JsonDispatcher) を持つ。
    #[test]
    fn pjpd_ps1_takes_the_arguments_the_runner_passes() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(spec("pjpd").script),
        )
        .unwrap()
        .replace("\r\n", "\n");
        for want in [
            "pJPD (GitHub の Release、$InstallDir)",
            "[ValidateSet('msi', 'zip')]\n    [string]$Method = 'msi',",
            "[bool]$JsonDispatcher = $true,",
            "⚠️ pJPD が入っていない → $fixCommand で入れる ⚠️",
        ] {
            assert!(text.contains(want), "Install-Pjpd.ps1 に「{want}」が無い");
        }
    }

    /// 中継の switch が off のホスト (ファイルが無いときも) の op-reason の引数
    const OFF_CHECK: &str = "-Check -SshRelay 'off'";
    const OFF: &str = "-SshRelay 'off'";
    /// 中継を使うホスト (1Password の switch も要る)
    const RELAY_ON: &str = "[tools]\nonePassword = true\nopReasonSshRelay = true\npjpPrivateRepos = true\nwindowsGh = true\n";

    /// op-reason は、中継の switch が on ならモードを、off なら off を、-Check にも揃える流れにも -SshRelay で渡す
    #[test]
    fn op_reason_passes_the_ssh_relay_switch() {
        let s = spec("op-reason");
        let drift = (
            1,
            vec![
                header_line(s),
                "⚠ 固定した版 : 0.3.0 → 入れ替える (上げる)".into(),
            ],
        );
        let show_only = format!("{RELAY_ON}[opReason]\nsshRelayMode = \"show-only\"\n");
        let off_switch = "[tools]\nonePassword = true\nopReasonSshRelay = false\n";
        for (host, mode) in [
            (RELAY_ON, "per-call"),
            (show_only.as_str(), "show-only"),
            (off_switch, "off"),
            // 1Password が off なら中継は効かない (groups.nix の requires)。手順そのものは走らせて確かめる
            (
                "[tools]\nopReasonSshRelay = true\npjpPrivateRepos = true\nwindowsGh = true\n",
                "off",
            ),
        ] {
            let sys1 = sys(drift.clone(), (0, vec!["揃った".into()]));
            let (o, _, calls) = run_host("op-reason", &sys1, APPLY, Some(host));
            assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")], "{host}");
            assert_eq!(
                ends(&calls),
                vec![
                    format!("-Check -SshRelay '{mode}'"),
                    format!("-SshRelay '{mode}'")
                ],
                "{host}"
            );
            // check と dry-run も、-Check に同じ -SshRelay を渡す
            for m in [Mode::Check, Mode::DryRun { force: false }] {
                let sys2 = sys(drift.clone(), (9, vec![]));
                let (_, _, calls) = run_host("op-reason", &sys2, m, Some(host));
                assert_eq!(
                    ends(&calls),
                    vec![format!("-Check -SshRelay '{mode}'")],
                    "{host} {m:?}"
                );
            }
        }
        // check も、同じ引数で確かめる
        let sys3 = sys(drift.clone(), (9, vec![]));
        let (_, _, calls) = run_host(
            "op-reason",
            &sys3,
            Mode::Check,
            Some(
                "[tools]\nonePassword = true\nopReasonSshRelay = true\npjpPrivateRepos = true\nwindowsGh = true\n",
            ),
        );
        assert_eq!(ends(&calls), vec!["-Check -SshRelay 'per-call'"]);
        // ほかの手順には渡さない
        let n = spec("ntn");
        let sys4 = sys((0, vec![header_line(n)]), (9, vec![]));
        let (_, _, calls) = run_host("ntn", &sys4, Mode::Check, Some(RELAY_ON));
        assert_eq!(ends(&calls), vec!["-Check"]);
        // 確かめられないときに手で打つ -Check にも、中継のモードを添える
        let sys5 = sys((-1, vec![]), (9, vec![]));
        let (o, _, _) = run_host("op-reason", &sys5, Mode::Check, Some(RELAY_ON));
        assert!(
            o[0].notes
                .iter()
                .any(|n| n
                    .contains("PowerShell で Install-OpReason -Check -SshRelay per-call を打つ")),
            "{:?}",
            o[0].notes
        );
        let sys6 = sys((-1, vec![]), (9, vec![]));
        let (o, _, _) = run_host("op-reason", &sys6, Mode::Check, Some(off_switch));
        assert!(
            o[0].notes
                .iter()
                .any(|n| n.contains("PowerShell で Install-OpReason -Check を打つ")),
            "{:?}",
            o[0].notes
        );
    }

    /// op-reason の `[opReason] installMethod` と `powershellEntry`: 既定 (msi・false) のときは引数を省略し、
    /// 非既定値 (zip・true) が設定されたホストには `-Method 'zip'`・`-PowerShellEntry` を `-Check` と揃える流れと手打ち案内の両方に渡す
    #[test]
    fn op_reason_passes_install_method_and_powershell_entry() {
        let s = spec("op-reason");
        let drift = (
            1,
            vec![
                header_line(s),
                "⚠ 導入方式         : zip → msi (PATH・スタートメニュー) (自動移行)".into(),
            ],
        );
        let zip_host = "[tools]\nonePassword = true\n[opReason]\ninstallMethod = \"zip\"\n";
        let sac_msi_host = "[tools]\nonePassword = true\n[opReason]\ninstallMethod = \"msi\"\npowershellEntry = true\n";
        let both_host = format!(
            "{RELAY_ON}[opReason]\nsshRelayMode = \"show-only\"\ninstallMethod = \"zip\"\npowershellEntry = true\n"
        );
        for (host, check_end, apply_end, manual_needle) in [
            (
                zip_host,
                "-Check -SshRelay 'off' -Method 'zip'",
                "-SshRelay 'off' -Method 'zip'",
                "Install-OpReason -Check -Method zip を打つ",
            ),
            (
                sac_msi_host,
                "-Check -SshRelay 'off' -PowerShellEntry",
                "-SshRelay 'off' -PowerShellEntry",
                "Install-OpReason -Check -PowerShellEntry を打つ",
            ),
            (
                both_host.as_str(),
                "-Check -SshRelay 'show-only' -Method 'zip' -PowerShellEntry",
                "-SshRelay 'show-only' -Method 'zip' -PowerShellEntry",
                "Install-OpReason -Check -SshRelay show-only -Method zip -PowerShellEntry を打つ",
            ),
        ] {
            let sys1 = sys(drift.clone(), (0, vec!["揃った".into()]));
            let (o, _, calls) = run_host("op-reason", &sys1, APPLY, Some(host));
            assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")], "{host}");
            assert_eq!(ends(&calls), vec![check_end, apply_end], "{host}");
            let sys2 = sys((-1, vec![]), (9, vec![]));
            let (o, _, _) = run_host("op-reason", &sys2, Mode::Check, Some(host));
            assert!(
                o[0].notes.iter().any(|n| n.contains(manual_needle)),
                "{host}: {:?}",
                o[0].notes
            );
        }
    }

    /// 版は揃っていて SSH の中継だけが違う (ps1 の締めの行「SSH の中継が揃っていない」) なら、行と前に出す行を中継の字にする
    #[test]
    fn op_reason_names_the_relay_when_only_the_relay_differs() {
        let s = spec("op-reason");
        let relay_only = (
            1,
            vec![
                header_line(s),
                "  固定した版       : 0.5.0 → そのまま".into(),
                "SSH の中継 (op-reason の task \\op-reason-ssh-relay-S-1-5-21-1-2-3-1001)".into(),
                "⚠ relay.autostart  : off → on".into(),
                "⚠️ SSH の中継が揃っていない → Install-OpReason -SshRelay per-call で揃える ⚠️"
                    .into(),
            ],
        );
        let sys1 = sys(relay_only.clone(), (9, vec![]));
        let (o, _, _) = run_host("op-reason", &sys1, Mode::Check, Some(RELAY_ON));
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Fix,
                "SSH の中継が揃っていない → apply で揃える (Install-OpReason.ps1)"
            )]
        );
        let sys2 = sys(relay_only.clone(), (0, vec!["揃った".into()]));
        let (o, out, calls) = run_host("op-reason", &sys2, APPLY, Some(RELAY_ON));
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃えた")]);
        assert_eq!(
            ends(&calls),
            vec!["-Check -SshRelay 'per-call'", "-SshRelay 'per-call'"]
        );
        assert!(
            out.contains("Windows の op-reason の SSH の中継 (op-reason の task) が揃っていないので、揃えます (Install-OpReason.ps1)。\n"),
            "{out}"
        );
        assert!(
            out.contains("Windows の op-reason の SSH の中継を揃えました。\n"),
            "{out}"
        );
        assert!(!out.contains(s.sync_notice.unwrap()), "{out}");
        // 揃えられない (中継が窓を開いている・答えない): 版の字のまま failed (直し方は上の出力と、op の呼び出しが終わってから)
        let sys3 = sys(
            relay_only,
            (
                1,
                vec!["SSH の中継が窓を開いている (か、1Password の確認を待っている) ので、中継を止めない。".into()],
            ),
        );
        let (o, _, _) = run_host("op-reason", &sys3, APPLY, Some(RELAY_ON));
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Failed);
        assert_eq!(o[0].text, "揃えられなかった (終了コード 1。上の出力を見る)");
    }

    /// 前に出す行を持たない手順は、ps1 の手順の型の字 (どの手順の前置きか・待つ秒数) を出す
    #[test]
    fn generic_notices_name_the_package_and_the_wait() {
        let s = spec("type-clipboard");
        assert_eq!(s.install_notice, None);
        let sys1 = sys((3, vec![header_line(s)]), (0, vec![]));
        let (_, out, _) = run("type-clipboard", &sys1, APPLY);
        assert!(
            out.contains("Windows に type-clipboard (GitHub の Release) が入っていないので、固定した版を入れます (Install-TypeClipboard.ps1 -IfMissing。300 秒まで待ちます)。\n"),
            "{out}"
        );
        let s = spec("ntn");
        assert_eq!(s.sync_notice, None);
        let sys2 = sys(
            (
                1,
                vec![
                    header_line(s),
                    "⚠️ 固定した版と揃っていない → Install-Ntn で揃える ⚠️".into(),
                ],
            ),
            (0, vec![]),
        );
        let (_, out, _) = run("ntn", &sys2, APPLY);
        assert!(
            out.contains("Windows の ntn が固定した版と揃っていないので、揃えます (Install-Ntn.ps1。600 秒まで待ちます)。\n"),
            "{out}"
        );
        // -Check の時間切れ: winget の見込みを添える
        let sys3 = sys((-1, vec![]), (0, vec![]));
        let (o, _, _) = run("ntn", &sys3, Mode::Check);
        assert_eq!(
            o[0].text,
            "Install-Ntn.ps1 -Check が 120 秒たっても終わらなかった (時間切れ。winget の応答が止まっているかもしれない)"
        );
    }

    /// openssh: 1Password の SSH agent を使わないホスト (道具の switch onePassword が off。minimum の既定) では、-Check にも入れる流れにも
    /// -NoOnePassword を渡し、入れた後の 1Password の行を出さない。手で打つ直し方のコマンドにも -NoOnePassword を添える。on のホストは今のまま
    #[test]
    fn openssh_leaves_out_1password_on_hosts_without_it() {
        let s = spec("openssh");
        assert_eq!(s.gate, Gate::Tool("windowsOpenssh"));
        let missing = (
            3,
            vec![
                header_line(s),
                "⚠️ OpenSSH が入っていない → Install-OpenSSH -IfMissing で入れる (UAC が 1 回出る) ⚠️".into(),
            ],
        );
        let off = Some("");
        let sys1 = sys(missing.clone(), (0, vec!["入れた".into()]));
        let (o, out, calls) = run_host("openssh", &sys1, APPLY, off);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(
            ends(&calls),
            vec!["-Check -NoOnePassword", "-IfMissing -NoOnePassword"]
        );
        assert!(out.contains(&format!("{}\n", s.installed[0])), "{out}");
        assert!(!out.contains("1Password"), "{out}");
        // 揃っていない (知らせるだけ)・入れられなかったときの直し方
        let sys2 = sys((1, vec![header_line(s)]), (0, vec![]));
        let (o, _, _) = run_host("openssh", &sys2, APPLY, off);
        assert!(
            o[0].notes
                .iter()
                .any(|n| n.contains("PowerShell で Install-OpenSSH -NoOnePassword を打つ")),
            "{o:?}"
        );
        let sys3 = sys(missing.clone(), (1, vec![]));
        let (o, _, _) = run_host("openssh", &sys3, APPLY, off);
        assert!(
            o[0].notes
                .iter()
                .any(|n| n
                    .contains("PowerShell で Install-OpenSSH -IfMissing -NoOnePassword を打つ")),
            "{o:?}"
        );
        // on: 渡さず、入れた後に 1Password の行を出す
        let on = Some("[tools]\nonePassword = true\n");
        let sys4 = sys(missing, (0, vec!["入れた".into()]));
        let (o, out, calls) = run_host("openssh", &sys4, APPLY, on);
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "入れた")]);
        assert_eq!(ends(&calls), vec!["-Check", "-IfMissing"]);
        assert!(
            out.contains(&format!("{ONE_PASSWORD_INSTALLED}\n")),
            "{out}"
        );
        let sys5 = sys((1, vec![header_line(s)]), (0, vec![]));
        let (o, _, _) = run_host("openssh", &sys5, APPLY, on);
        assert!(
            o[0].notes
                .iter()
                .any(|n| n.contains("PowerShell で Install-OpenSSH を打つ")),
            "{o:?}"
        );
        // ほかの手順には渡さない
        assert!(
            SPECS
                .iter()
                .filter(|x| x.one_password)
                .map(|x| x.id)
                .eq(["openssh"])
        );
    }

    #[test]
    fn failures() {
        let s = spec("openssh");
        // 見出しが無い
        let sys1 = sys((1, vec!["何か".into()]), (0, vec![]));
        let (o, _, _) = run("openssh", &sys1, Mode::Check);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(o[0].text.contains("状態の表が出ていない"));
        assert!(o[0].notes[0].contains("Install-OpenSSH -Check"));
        // 時間切れ (-Check)
        let sys2 = sys((-1, vec![]), (0, vec![]));
        let (o, _, _) = run("openssh", &sys2, Mode::Check);
        assert!(o[0].text.contains("120 秒たっても終わらなかった"));
        // 時間切れ (入れる)。UAC の見込みを添える
        let sys3 = sys((3, vec![header_line(s)]), (-1, vec![]));
        let (o, _, _) = run("openssh", &sys3, APPLY);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(
            o[0].notes
                .iter()
                .any(|n| n.contains("UAC の確認が残っていれば"))
        );
        // PowerShell が無い
        let none = FakeSys::new(|_| unreachable!());
        let (o, _, _) = run("openssh", &none, Mode::Check);
        assert!(o[0].text.contains("PowerShell が見つからない"));
    }

    #[test]
    fn missing_script_fails() {
        let sys1 = sys((0, vec![]), (0, vec![]));
        let mut out = Vec::new();
        let mut ctx = Ctx {
            repo: PathBuf::from("/no/such/repo"),
            roots: Roots::from_home(Path::new("/h")),
            state_dir: PathBuf::from("/s"),
            host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
            sys: &sys1,
            out: &mut out,
        };
        let o = Ps1Step(spec("ntn")).run(&mut ctx, Mode::Check);
        assert_eq!(o[0].kind, Kind::Failed);
        assert!(sys1.calls().is_empty());
    }

    #[test]
    fn builds_powershell_command() {
        let c = powershell_command(
            PathBuf::from("pwsh"),
            "C:\\Users\\o'neil\\Install-Ntn.ps1",
            " -Check",
            Duration::from_secs(5),
        );
        assert_eq!(
            c.args_lossy(),
            vec![
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $global:LASTEXITCODE = 2; & 'C:\\Users\\o''neil\\Install-Ntn.ps1' -Check; exit $LASTEXITCODE",
            ]
        );
        assert_eq!(c.timeout, Some(Duration::from_secs(5)));
    }

    #[test]
    fn falls_back_to_windows_powershell() {
        let s = spec("ntn");
        let line = header_line(s);
        let fake = FakeSys::new(move |_| RunResult {
            exit: Exit::Code(0),
            output: vec![line.clone()],
        })
        .with_program("powershell", "C:/Windows/powershell.exe");
        let (o, _, _) = run("ntn", &fake, Mode::Check);
        assert_eq!(o[0].kind, Kind::Ok);
        assert_eq!(
            fake.calls()[0].program,
            PathBuf::from("C:/Windows/powershell.exe")
        );
    }

    #[test]
    fn google_ime_picks_fix_by_output() {
        let s = spec("google-ime-install");
        for (line, want) in [
            (
                "⚠ 固定した版 : 3.35 → 入っている版の方が新しい (下げない)",
                "下げはしない",
            ),
            ("⚠ 入っている版 : 比べられない", "入っている版が読めない"),
            (
                "⚠ 固定した版 : 3.35 → 上げる",
                "Install-GoogleJapaneseInput を打つ",
            ),
        ] {
            let sys1 = sys((1, vec![header_line(s), line.to_string()]), (0, vec![]));
            let (o, _, _) = run("google-ime-install", &sys1, APPLY);
            assert_eq!(o[0].kind, Kind::Manual);
            assert_eq!(o[0].notes.len(), 1, "{line}");
            assert!(o[0].notes[0].contains(want), "{line}: {:?}", o[0].notes);
        }
        let blocked = sys(
            (
                3,
                vec![
                    header_line(s),
                    "⚠ 固定した版 : 3.35 → winget show --versions に無い".into(),
                ],
            ),
            (0, vec![]),
        );
        let (o, _, _) = run("google-ime-install", &blocked, APPLY);
        assert!(o[0].notes[0].contains("winget show --id Google.JapaneseIME --versions"));
    }

    #[test]
    fn claude_code_waits_like_wsl_when_syncing() {
        let s = spec("claude-code");
        let drift = (
            1,
            vec![
                header_line(s),
                "⚠️ Claude Code が固定した版・置き場所と揃っていない → Install-ClaudeCode で揃える ⚠️".into(),
            ],
        );
        let sys1 = sys(drift, (0, vec![]));
        let _ = run("claude-code", &sys1, APPLY);
        let calls = sys1.calls();
        assert_eq!(calls[0].timeout, Some(Duration::from_secs(120)));
        assert_eq!(calls[1].timeout, Some(Duration::from_secs(1800)));
    }

    #[test]
    fn quotes_powershell_single_quotes_and_lookalikes() {
        assert_eq!(ps_quote("a'b"), "a''b");
        assert_eq!(
            ps_quote("o\u{2019}neil\u{2018}x"),
            "o\u{2019}\u{2019}neil\u{2018}\u{2018}x"
        );
        assert_eq!(ps_quote("C:\\Users\\a b"), "C:\\Users\\a b");
    }

    /// -EncodedCommand の本文を、PowerShell の [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes(…)) と同じ字にする
    #[test]
    fn encodes_commands_like_powershell() {
        // [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes('…')) と同じ字
        assert_eq!(encode_command(""), "");
        assert_eq!(encode_command("a"), "YQA=");
        assert_eq!(encode_command("ab"), "YQBiAA==");
        assert_eq!(encode_command("abc"), "YQBiAGMA");
        assert_eq!(encode_command("日"), "5WU=");
        let body = "$x = \"user32.dll\"\n'ok'; 'ä😀'";
        let spec = encoded_command(PathBuf::from("powershell"), body, Duration::from_secs(5));
        assert_eq!(
            spec.args_lossy()[..5],
            [
                "-NoProfile",
                "-NonInteractive",
                "-OutputFormat",
                "Text",
                "-EncodedCommand"
            ]
        );
        assert_eq!(decode_command(&spec).as_deref(), Some(body));
    }

    /// 本物の PowerShell が、" と改行を含む本文を -EncodedCommand でそのまま流す。エラーは、Windows PowerShell 5.1 が -OutputFormat Text でも
    /// CLIXML (#< CLIXML) で返すことがあるので、plain_lines で平文の行に直して読む (進み具合は落ちる)
    #[cfg(windows)]
    #[test]
    fn real_powershell_runs_an_encoded_command() {
        use crate::process::{RealSys, Sys};
        let body = "$ProgressPreference = 'SilentlyContinue'; $q = \"user32.dll\"\nWrite-Output \"q=$q\"\n'done'";
        // $ProgressPreference を付けないので、初めて読むモジュールの進み具合も出うる
        let failing = "Write-Error 'boom'; 'after'";
        for shell in ["powershell", "pwsh"] {
            let Some(path) = RealSys.which(shell) else {
                continue;
            };
            let r = RealSys.run(
                &encoded_command(path.clone(), body, Duration::from_secs(60)),
                &mut |_| {},
            );
            assert_eq!(r.exit, Exit::Code(0), "{shell}: {:?}", r.output);
            assert_eq!(r.output, vec!["q=user32.dll", "done"], "{shell}");
            let r = RealSys.run(
                &encoded_command(path, failing, Duration::from_secs(60)),
                &mut |_| {},
            );
            let lines = plain_lines(&r.output);
            assert!(
                lines.iter().any(|l| l == "after"),
                "{shell}: {:?}",
                r.output
            );
            assert!(
                lines.iter().any(|l| l.contains("boom")),
                "{shell}: {:?}",
                r.output
            );
            assert!(
                !lines.iter().any(|l| l.contains("CLIXML")
                    || l.contains("<Objs")
                    || l.contains("Preparing modules")),
                "{shell}: {lines:?}"
            );
        }
    }

    /// Windows PowerShell 5.1 の CLIXML (Windows の CI で -OutputFormat Text -EncodedCommand の Write-Error から返ったもの) を、平文の行に直す
    #[test]
    fn plain_lines_reads_clixml() {
        let lines: Vec<String> = [
            "#< CLIXML",
            "after",
            "<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\"><Obj S=\"progress\" RefId=\"0\"><TN RefId=\"0\"><T>System.Management.Automation.PSCustomObject</T><T>System.Object</T></TN><MS><I64 N=\"SourceId\">1</I64><PR N=\"Record\"><AV>Preparing modules for first use.</AV><AI>0</AI><Nil /><PI>-1</PI><PC>-1</PC><T>Completed</T><SR>-1</SR><SD> </SD></PR></MS></Obj><S S=\"Error\">Write-Error 'boom'; 'after' : boom_x000D__x000A_</S><S S=\"Error\">    + CategoryInfo          : NotSpecified: (:) [Write-Error], WriteErrorException_x000D__x000A_</S><S S=\"Error\">    + FullyQualifiedErrorId : Microsoft.PowerShell.Commands.WriteErrorException_x000D__x000A_</S><S S=\"Error\"> _x000D__x000A_</S></Objs>",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            plain_lines(&lines),
            vec![
                "after",
                "Write-Error 'boom'; 'after' : boom",
                "    + CategoryInfo          : NotSpecified: (:) [Write-Error], WriteErrorException",
                "    + FullyQualifiedErrorId : Microsoft.PowerShell.Commands.WriteErrorException",
                " ",
            ]
        );
        // 進み具合だけなら何も出さない。CLIXML でない行 (先頭が <Objs でも、PowerShell の名前空間が無いもの) はそのまま
        let only_progress = vec![
            "#< CLIXML".to_string(),
            "<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\"><Obj S=\"progress\" RefId=\"0\"><MS><PR N=\"Record\"><AV>Preparing modules for first use.</AV></PR></MS></Obj></Objs>\r".to_string(),
            "<Objs x>".to_string(),
        ];
        assert_eq!(plain_lines(&only_progress), vec!["<Objs x>"]);
        // 警告などは頭を付ける。実体参照・_xHHHH_ (サロゲートの対も)・_x005F_ (字の _)・閉じていない (時間切れで切れた) もの
        let mixed = vec![
            "<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\"><S S=\"warning\">a &lt;b&gt; &amp; &quot;c&quot; &#x41;&#66; &amp;lt; _x005F_x0041_ _xD83D__xDE00_</S><S S=\"Error\">x &unknown; &; _x00_ _xZZZZ_ 末尾".to_string(),
        ];
        assert_eq!(
            plain_lines(&mixed),
            vec![
                "WARNING: a <b> & \"c\" AB &lt; _x0041_ 😀",
                "x &unknown; &; _x00_ _xZZZZ_ 末尾",
            ]
        );
    }

    /// 本物の PowerShell で、空白と ' を含むパスの ps1 を呼び、UTF-8 の ⚠️ と終了コードが届く (Windows の CI)
    #[cfg(windows)]
    #[test]
    fn real_powershell_runs_a_script_with_awkward_path() {
        use crate::process::{RealSys, Sys};
        let t = TempDir::new("pwsh path");
        let dir = t.path().join("a b'c");
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("Install-Test.ps1");
        std::fs::write(
            &script,
            "\u{feff}param([switch]$Check)\nif ($Check) { Write-Output '⚠️ テスト → Install-Test で入れる ⚠️'; exit 3 }\nexit 0\n",
        )
        .unwrap();
        for shell in ["powershell", "pwsh"] {
            let Some(path) = RealSys.which(shell) else {
                continue;
            };
            let spec = powershell_command(
                path,
                &script.to_string_lossy(),
                " -Check",
                Duration::from_secs(60),
            );
            let r = RealSys.run(&spec, &mut |_| {});
            assert_eq!(r.exit, Exit::Code(3), "{shell}: {:?}", r.output);
            assert!(
                r.output
                    .iter()
                    .any(|l| l == "⚠️ テスト → Install-Test で入れる ⚠️"),
                "{shell}: {:?}",
                r.output
            );
        }
    }
}
