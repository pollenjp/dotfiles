//! ホストの値 (手元の `%USERPROFILE%\.config\dotfiles\host.toml` か、dotfiles-private の `win/hosts/<Windows のユーザー名>@<PC の名前>.toml`) と、
//! 設定グループの写し (`groups.json`)。
//!
//! 引く順は `--host-file` → 手元の `host.toml` (雛形 `win/templates/host.minimum.toml` を bootstrap が写す。gh にログインできない PC 向け) →
//! dotfiles-private (`resolve`)。手元と dotfiles-private の両方があれば、値は手元のものを読み、check は ⚠・apply は止める (どちらを使うか
//! 決まらない。`Source::Both`)。on の道具の要る道具 (`groups.json` の `requires`。道具の switch `pjpPrivateRepos` (pollenjp の private な
//! repo。runner だけが読む道具) や `windowsGh` (Windows の gh の導入とログイン。runner だけが読む道具) が要る道具、集約ハブ `herdrHub` が
//! 要る windowsHerdr など) が off なら、読むときに止める
//! (dotfiles-private の docs/adr/111_win_runner_without_gh_*・docs/adr/124_*)。
//!
//! ホストの値は WSL の Nix のホスト (`nix/hosts/<user>@<hostname>.nix`) に当たる。書けるのは設定グループ (`group`)・道具の switch の上書き
//! (`[tools]`。`group.json` の `tools` と同じ名前)・求める dotfiles の版 (`[runner] min_version`)・op-reason の SSH の中継のモード (`[opReason]`)・
//! link-picker の導入方式と MSI の任意の部品 (`[linkPicker]`。Nix には無い)・
//! pJPD の導入方式と .json ディスパッチャの登録 (`[pjpd]`。Nix には無い)・
//! sshd に入れる公開鍵 (`[sshd] authorizedKeys`)・sshd の AllowUsers のユーザーと
//! 入ってよい送り元 (`[sshd] allowUsers`・`allowFrom`。Nix には無い)・tailnet から開ける TCP のポートとポートごとの送り元
//! (`[sshd.tailnetTcpPorts]`。Nix には無い)・
//! T3 Code の Claude に `CLAUDE_CODE_ENTRYPOINT=""` を渡すか (`[t3Code]`)・Tailscale の無人運転のポリシーを書くか (`[tailscale] unattended`。Nix には
//! 無い)・cc-pages の待ち受けの port (`[ccPages] port`。Nix の
//! `dotfiles.ccPages.port` と同じ名前と形)・ログオンのときに hc の core を起こすか・SSH からは core を起こせないようにするか
//! (`[herdr] coreAtLogon`・`denySshCoreStart`。Nix には無い)・
//! `pjp mq` の release 専用ワーカーの CLI とアカウントと強さ (`[mq.worker]`。Nix の `dotfiles.mq.worker` と
//! 同じ名前と形)・Notion へ書く skill の宛先 (`[claude.notion]`。Nix の `dotfiles.claude.notion` と同じ名前と形)・
//! claude の setup-token の token の置き場の宣言 (`[claude.tokens]`。Nix の `dotfiles.claude.tokens` と同じ名前と形。ただし素の claude の `default` は書けない) だけ。書いていない道具の既定は、Nix が表 (`nix/lib/groups.nix`) から書き出した `groups.json`
//! (`nix eval --raw ./nix#lib.windowsGroupsJson`) から引く (dotfiles-private の docs/adr/058_win_runner_bootstrap_* §2 H・
//! docs/adr/064_win_w02_claude_skills_hub_*)。設定グループは道具の集合で、minimum (既定)・almost・all の 3 つ (docs/adr/109_host_groups_minimum_all_*・docs/adr/168_win_cua_driver_mcp_*)。
//! 前のグループの名前 (personal・company・client。ADR 057) は、書き直し方を案内して止める。
//!
//! ```toml
//! group = "minimum"             # minimum (既定)・almost・all (dotfiles の nix/README.md の「設定グループ」)
//!
//! [tools]
//! windowsTypeClipboard = true
//!
//! [runner]
//! min_version = "1.0.0"         # このホストの値が求める dotfiles の版 (書かなければ問わない)。前の enable はやめた設定 (読めるが、消すように知らせるだけ)
//!
//! [opReason]
//! sshRelayMode = "per-call"     # SSH の中継のモード (per-call・show-only。書かなければ per-call)。効くのは [tools] opReasonSshRelay = true のとき
//! installMethod = "msi"         # 導入方式 (msi・zip。書かなければ msi。Smart App Control で未署名 MSI が止められる環境では "zip")
//! powershellEntry = false       # MSI 導入時に PathPowerShellEntry を足すか (true・false。書かなければ false)
//!
//! [linkPicker]
//! installMethod = "msi"         # 導入方式 (msi・zip。書かなければ msi。zip は Windows Installer を使えない PC 向けの link-picker.exe install)。効くのは [tools] windowsLinkPicker = true のとき
//! desktopShortcut = false       # MSI で DesktopShortcut を足すか (true・false。書かなければ false。true は msi のときだけ)
//! userPath = false              # MSI で UserPath (置き場所をユーザーの PATH に足す) を足すか (true・false。書かなければ false。true は msi のときだけ)
//!
//! [pjpd]
//! installMethod = "msi"         # 導入方式 (msi・zip。書かなければ msi。Smart App Control で未署名 MSI が止められる環境では "zip")。効くのは [tools] windowsPjpd = true のとき
//! jsonDispatcher = true         # .json ディスパッチャ (pjpd-open.exe / --json-dispatcher) も登録するか (true・false。書かなければ true)
//!
//! [sshd]
//! authorizedKeys = ["from=\"100.64.0.1\" ssh-ed25519 AAAA… iphone"]   # sshd に入れる公開鍵 (1 つが authorized_keys の 1 行)。書かなければ null
//! allowUsers = ["alice"]        # AllowUsers に書くユーザー。書かなければ null (Install-Sshd を流したユーザー)、[] は誰も入れない
//! allowFrom = ["100.64.0.0/10", "127.0.0.1"]   # 入ってよい送り元 (IPv4・IPv6 のアドレスか CIDR)。書かなければ null (tailnet と localhost)、[] はどこからも入れない
//!
//! [sshd.tailnetTcpPorts]        # tailnet から開ける TCP のポート = そのポートに届いてよい送り元 (tailnet の中のアドレスか CIDR。1 つ以上)。書かなければ開けない
//! 8443 = ["100.64.0.10", "fd7a:115c:a1e0::10"]
//!
//! [t3Code]
//! clearClaudeEntrypoint = true  # T3 Code の Claude に CLAUDE_CODE_ENTRYPOINT="" を渡す (書かなければ false)。効くのは [tools] windowsT3Code = true のとき
//!
//! [tailscale]
//! unattended = true             # Tailscale の無人運転のポリシー (HKLM の UnattendedMode) を always にするか (true・false。書かなければ true。false は dotfiles が書いた値を外す)。効くのは [tools] windowsTailscale = true のとき
//!
//! [ccPages]
//! port = 7778                   # cc-pages の待ち受けの port (1〜65535。書かなければ null で、cc-pages の既定の 7777)。status line の 📄top と footer の規則も同じ値
//!
//! [herdr]
//! coreAtLogon = true            # ログオンのときに hc の core を普段の権限で起こすか (true・false。書かなければ false)
//! denySshCoreStart = true       # SSH の会話からは hc の core を起こせないようにするか (true・false。書かなければ false)。どちらも true は [tools] windowsHerdr が on のホストでだけ書ける
//!
//! [mq.worker]                   # pjp mq が自動で起こす release 専用ワーカーの、この PC だけの値 (書かなければ共通の設定に従う)
//! cli = "claude"                # claude・agy・codex (書くなら要る)
//! account = "work"              # claude で起こすときのアカウント (claude-account の名前。default は素の claude)。書かなければ共通の設定に従い、そこにも無ければ素の claude
//! level = "L2"                  # 性能レベル (L1〜L4)。書かなければ共通の設定に従う。代わりに model と effort を 2 つとも書いてもよい:
//! # model = "claude-opus-5-6"
//! # effort = "high"             # low・medium・high・xhigh・max
//!
//! [claude.notion]
//! profile = "personal"          # Notion へ書く skill がこのマシンで既定に使うプロファイル (書かなければ null)
//! routes = { "pollenjp/x" = "work" }   # このマシンだけの宛先の規則
//!
//! [claude.notion.override.personal]    # プロファイルの値を、このマシンだけ差し替える
//! scanData = "https://app.notion.com/p/…"
//!
//! [claude.notion.tokens.personal]      # このマシンで Notion の API キーを使うプロファイルと種類 (Nix の dotfiles.claude.notion.tokens と同じ)
//! kind = "personal"                    # integration (integration の API キー)・personal (個人用アクセストークン)
//! item = "op://<vault>/<項目>/<欄>"     # 元の値の 1Password の参照 (欄まで。値ではない)。書かなければ null
//!
//! [claude.tokens.alt]                  # この PC のアカウント alt (claude-account add alt --mode token) に置いた claude setup-token の token (Nix の dotfiles.claude.tokens と同じ)
//! label = "alt"                        # token の呼び名 (同じ token を置いたホスト・アカウントで同じにする)。書かなければアカウントの名前
//! item = "op://<vault>/<項目>/<欄>"     # 元の token の 1Password の参照 (欄まで。値ではない)。書かなければ null
//!
//! [claude.tokens.personal]             # 既定のアカウント claude-personal を token で起こす (宣言がスイッチ。accounts::token_defaults)
//!
//! [agents]
//! prAssignee = "alice"                 # PR 作成時の既定 Assignee ("@me" か GitHub ユーザー名。書かなければ null で既定 "@me")
//! gitViaGh = true                      # git-via-gh.json の enable (pjp-ghq-pull・PowerShell fetch 系略語の既定。書かなければ tools.windowsGh に従う)
//!
//! [github.tokens."github.com"]         # この PC で使う GitHub の token (PAT) の置き場の宣言 (Nix の dotfiles.github.tokens と同じ)
//! account = "bot-user"                 # GitHub ユーザー名 (必須)
//! label = "bot-user"                   # token の呼び名 (書かなければ account を小文字化した値)
//! item = "op://<vault>/<項目>/<欄>"     # 元の token の 1Password の参照 (欄まで。値ではない)。書かなければ null
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Notion へ書く skill の宛先 (ホストの値の `[claude.notion]`)。claude-skills の pjp-notion-profile が読む
/// `~/.local/state/dotfiles/claude-notion.json` の中身になる。綴り (プロファイルがあるか・知らないキー) は claude-skills の resolver が
/// 使うときに確かめる (Nix の option と同じ)。
///
/// Notion の API キーの宣言 (`[claude.notion.tokens.<名前>]`) は別のファイル `~/.local/state/dotfiles/notion-tokens.json` になる
/// (`tokens_json`。Linux の home/modules/claude.nix と同じく、古い resolver が知らないキーで止まらないように分ける)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotionValues {
    /// このマシンの既定のプロファイル (無ければ JSON の null)
    pub profile: Option<String>,
    /// このマシンだけの宛先の規則 (`owner/*`・`owner/repo` → プロファイル)
    pub routes: BTreeMap<String, String>,
    /// プロファイルごとの値の上書き (JSON に写したもの)
    pub overrides: serde_json::Map<String, serde_json::Value>,
    /// このマシンで Notion の API キーを使うプロファイルと、その種類の宣言 (名前 → 宣言。値 (token) は持たない)
    pub tokens: BTreeMap<String, NotionToken>,
}

/// Notion の API キーの種類 (Nix の `dotfiles.claude.notion.tokens.<名前>.kind` と同じ 2 つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// integration の API キー (接続したページにだけ届く。秘密を作り直せば古いものが無効になる)
    Integration,
    /// 個人用アクセストークン (Notion の web で発行する。ユーザーの権限が届く範囲)
    Personal,
}

impl TokenKind {
    /// TOML と JSON に書く字
    pub fn as_str(self) -> &'static str {
        match self {
            TokenKind::Integration => "integration",
            TokenKind::Personal => "personal",
        }
    }

    /// 知らせに出す名前 (Linux の nix/scripts/bootstrap-notion-tokens.sh の kind_label と同じ)
    pub fn label(self) -> &'static str {
        match self {
            TokenKind::Integration => "integration の API キー",
            TokenKind::Personal => "個人用アクセストークン",
        }
    }
}

/// Notion の API キーの宣言 1 つ (`[claude.notion.tokens.<名前>]` の `kind`・`item`)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotionToken {
    pub kind: TokenKind,
    /// 元の値を置いた 1Password の参照 (欄まで書いた `op://…`。値ではない)。書かなければ None (JSON の null)。dotfiles は読まず、
    /// claude-skills の棚卸しと回す手順と、手順 notion-tokens の入れ方の知らせが使う
    pub item: Option<String>,
}

/// claude の setup-token の token の置き場の宣言 1 つ (`[claude.tokens.<名前>]` の `label`・`item`。Linux の `dotfiles.claude.tokens.<名前>` と同じ)。
/// 値 (token) は持たない。`~/.local/state/dotfiles/claude-tokens.json` (`claude_tokens_json`) になり、`claude-account audit` が読む
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaudeToken {
    /// token の呼び名 (同じ token を置いたホスト・アカウントで同じにする)。書かなければアカウントの名前
    pub label: String,
    /// 元の token を置いた 1Password の参照 (欄まで書いた `op://…`。値ではない)。書かなければ None (JSON の null)
    pub item: Option<String>,
}

/// GitHub の token (PAT) の置き場の宣言 1 つ (`[github.tokens.<host>]` の `account`・`label`・`item`。Linux の `dotfiles.github.tokens.<host>` と同じ)。
/// 値 (token) は持たない。`~/.local/state/dotfiles/github-tokens.json` (`github_tokens_json`) になり、`pjp token-push` 等が読む
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GithubToken {
    /// GitHub ユーザー名 (必須)
    pub account: String,
    /// token の呼び名 (書かなければ `account` を小文字化した値)
    pub label: String,
    /// 元の token を置いた 1Password の参照 (欄まで書いた `op://…`。値ではない)。書かなければ None (JSON の null)
    pub item: Option<String>,
}

/// GitHub ユーザー名形式 (`^[A-Za-z0-9]([A-Za-z0-9-]{0,37}[A-Za-z0-9])?$`) か。
pub fn github_username_ok(s: &str) -> bool {
    let b = s.as_bytes();
    if b.is_empty() || b.len() > 39 {
        return false;
    }
    b[0].is_ascii_alphanumeric()
        && b[b.len() - 1].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')
}

/// PR 作成時の既定 Assignee (`[agents] prAssignee`) の値として妥当か (`"@me"` または GitHub ユーザー名形式)。
/// Linux の `nix/lib/pr-assignee.nix` の `valid` と同じ。
pub fn pr_assignee_ok(s: &str) -> bool {
    s == "@me" || github_username_ok(s)
}

/// pr-assignee.json の中身。Linux の `nix/lib/pr-assignee.nix` の `stateText` (`builtins.toJSON { assignee = v; } + "\n"`) と同じバイト列:
///
/// `{"assignee":null}` または `{"assignee":"alice"}`
pub fn pr_assignee_json(assignee: Option<&str>) -> String {
    let mut top = serde_json::Map::new();
    top.insert(
        "assignee".to_string(),
        assignee.map_or(serde_json::Value::Null, |s| {
            serde_json::Value::String(s.to_string())
        }),
    );
    format!("{}\n", serde_json::Value::Object(top))
}

/// git-via-gh.json の中身。Linux の `nix/home/modules/agents.nix` (`builtins.toJSON { enable = …; } + "\n"`) と同じバイト列:
///
/// `{"enable":true}\n` または `{"enable":false}\n`
pub fn git_via_gh_json(enable: bool) -> String {
    format!("{{\"enable\":{enable}}}\n")
}

/// GitHub の token の接頭辞 (誤って生の token を書いた宣言を弾く)。
const GITHUB_TOKEN_PREFIXES: [&str; 6] = ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"];

fn has_github_token_prefix(s: &str) -> bool {
    GITHUB_TOKEN_PREFIXES.iter().any(|p| s.starts_with(p))
}

/// `[github.tokens]` のキー (GitHub ホスト名) の形: 英小文字・数字で始まり英小文字・数字で終わる、英小文字・数字・`.`・`-` のみ 1〜64 字、
/// token の接頭辞は拒否。Linux の `nix/lib/github-tokens.nix` の `hostOk` と同じ。
pub fn github_token_host_ok(host: &str) -> bool {
    let b = host.as_bytes();
    if b.is_empty() || b.len() > 64 || has_github_token_prefix(host) {
        return false;
    }
    let is_alnum = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
    is_alnum(b[0])
        && is_alnum(b[b.len() - 1])
        && b.iter().all(|&c| is_alnum(c) || c == b'.' || c == b'-')
}

/// `[github.tokens.<host>]` の `account` の形: GitHub ユーザー名形式かつ token の接頭辞でない。
/// Linux の `nix/lib/github-tokens.nix` の `accountOk` と同じ。
pub fn github_token_account_ok(account: &str) -> bool {
    github_username_ok(account) && !has_github_token_prefix(account)
}

/// `[github.tokens.<host>]` の `label` の形: 英小文字・数字で始まり英小文字・数字・`.`・`-`・`_` のみ 1〜64 字、token の接頭辞でない。
/// Linux の `nix/lib/github-tokens.nix` の `labelOk` と同じ。
pub fn github_token_label_ok(label: &str) -> bool {
    let mut chars = label.chars();
    let lead_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    lead_ok
        && label.len() <= 64
        && !has_github_token_prefix(label)
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

/// github-tokens.json の中身。Linux の `nix/lib/github-tokens.nix` の `stateText` (`builtins.toJSON { hosts = …; } + "\n"`) と同じバイト列
/// (ホスト名の順・キーの順 `account`, `item`, `label`・空白なしの 1 行と改行)。宣言が無くても `{"hosts":{}}`:
///
/// `{"hosts":{"github.com":{"account":"bot-user","item":"op://vault/item/credential","label":"bot-user"}}}`
pub fn github_tokens_json(tokens: &BTreeMap<String, GithubToken>) -> String {
    let hosts: serde_json::Map<String, serde_json::Value> = tokens
        .iter()
        .map(|(host, t)| {
            let mut e = serde_json::Map::new();
            e.insert(
                "account".to_string(),
                serde_json::Value::String(t.account.clone()),
            );
            e.insert(
                "item".to_string(),
                t.item
                    .clone()
                    .map_or(serde_json::Value::Null, serde_json::Value::String),
            );
            e.insert(
                "label".to_string(),
                serde_json::Value::String(t.label.clone()),
            );
            (host.clone(), serde_json::Value::Object(e))
        })
        .collect();
    let mut top = serde_json::Map::new();
    top.insert("hosts".to_string(), serde_json::Value::Object(hosts));
    format!("{}\n", serde_json::Value::Object(top))
}

/// 素の claude (`~/.claude`) の名前。Linux では宣言すると素の claude が token で起きるが、Windows の素の claude は /login のままなので、
/// ホストの値には書けない (dotfiles-private の docs/adr/123_claude_token_watch_*)
pub const BARE_NAME: &str = "default";

/// claude-tokens.json の中身。Linux の nix/lib/claude-tokens.nix の stateText (`builtins.toJSON { accounts = …; } + "\n"`) と同じバイト列
/// (名前の順・キーの順・空白なしの 1 行と改行)。宣言が無くても `{"accounts":{}}`:
///
/// `{"accounts":{"alt":{"item":null,"label":"alt"}}}`
pub fn claude_tokens_json(tokens: &BTreeMap<String, ClaudeToken>) -> String {
    let accounts: serde_json::Map<String, serde_json::Value> = tokens
        .iter()
        .map(|(name, t)| {
            let mut e = serde_json::Map::new();
            e.insert(
                "item".to_string(),
                t.item
                    .clone()
                    .map_or(serde_json::Value::Null, serde_json::Value::String),
            );
            e.insert(
                "label".to_string(),
                serde_json::Value::String(t.label.clone()),
            );
            (name.clone(), serde_json::Value::Object(e))
        })
        .collect();
    let mut top = serde_json::Map::new();
    top.insert("accounts".to_string(), serde_json::Value::Object(accounts));
    format!("{}\n", serde_json::Value::Object(top))
}

/// `[claude.tokens]` のキー (アカウントの名前) の形: claude-account の名前 (英小文字・数字で始まり、英小文字・数字・- と _ だけで 32 字まで。
/// sk-ant- で始まらない) で、管理のコマンド・claude-selector の名前 (account・selector) でない。Linux の nix/lib/claude-tokens.nix の nameOk と同じ
pub fn claude_token_name_ok(name: &str) -> bool {
    crate::accounts::name_ok(name) && !crate::accounts::RESERVED.contains(&name)
}

/// token の呼び名の形: 英小文字・数字で始まり、英小文字・数字・. - _ だけで 64 字まで。sk-ant- で始まらない (token の値を書いたとき)。
/// Linux の nix/lib/claude-tokens.nix の labelOk と同じ
pub fn claude_token_label_ok(label: &str) -> bool {
    let mut chars = label.chars();
    let lead_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    lead_ok
        && label.len() <= 64
        && !label.starts_with("sk-ant-")
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

/// `~/.config/pjp/env` の変数名。名前を大文字にし、`-` を `_` にして頭に `PJP_NOTION_TOKEN_` を付ける (Linux の nix/lib/notion-tokens.nix の
/// var と、claude-skills の resolver と同じ規則。personal → `PJP_NOTION_TOKEN_PERSONAL`、my-ws → `PJP_NOTION_TOKEN_MY_WS`)
pub fn token_var(name: &str) -> String {
    format!(
        "PJP_NOTION_TOKEN_{}",
        name.to_ascii_uppercase().replace('-', "_")
    )
}

/// 欄まで書いた 1Password の参照か (`op://<vault>/<項目>/<欄>`、セクションがあれば `op://<vault>/<項目>/<セクション>/<欄>`)。区切りの間は空でなく、
/// `/` と制御文字を含まない (空白と ASCII でない字は通す)。Linux の nix/lib/notion-tokens.nix の
/// `op://[^/[:cntrl:]]+/[^/[:cntrl:]]+/[^/[:cntrl:]]+(/[^/[:cntrl:]]+)?` と、bootstrap-notion-tokens.sh の jq の形と同じ
pub fn item_ref_ok(item: &str) -> bool {
    let Some(rest) = item.strip_prefix("op://") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    matches!(parts.len(), 3 | 4)
        && parts
            .iter()
            .all(|p| !p.is_empty() && !p.chars().any(char::is_control))
}

impl NotionValues {
    /// notion-tokens.json の中身。Linux の nix/lib/notion-tokens.nix の stateText (`builtins.toJSON { tokens = …; } + "\n"`) と同じバイト列
    /// (名前の順・キーの順・空白なしの 1 行と改行)。宣言が無くても `{"tokens":{}}`:
    ///
    /// `{"tokens":{"personal":{"item":null,"kind":"integration","var":"PJP_NOTION_TOKEN_PERSONAL"}}}`
    pub fn tokens_json(&self) -> String {
        let tokens: serde_json::Map<String, serde_json::Value> = self
            .tokens
            .iter()
            .map(|(name, t)| {
                let mut e = serde_json::Map::new();
                e.insert(
                    "item".to_string(),
                    t.item
                        .clone()
                        .map_or(serde_json::Value::Null, serde_json::Value::String),
                );
                e.insert(
                    "kind".to_string(),
                    serde_json::Value::String(t.kind.as_str().to_string()),
                );
                e.insert(
                    "var".to_string(),
                    serde_json::Value::String(token_var(name)),
                );
                (name.clone(), serde_json::Value::Object(e))
            })
            .collect();
        let mut top = serde_json::Map::new();
        top.insert("tokens".to_string(), serde_json::Value::Object(tokens));
        format!("{}\n", serde_json::Value::Object(top))
    }

    /// claude-notion.json の中身。Linux の home/modules/claude.nix の `builtins.toJSON { inherit profile routes override; } + "\n"` と同じ
    /// バイト列 (キーの順・空白なしの 1 行と改行)。
    pub fn json(&self) -> String {
        let routes: serde_json::Map<String, serde_json::Value> = self
            .routes
            .iter()
            .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
            .collect();
        let mut top = serde_json::Map::new();
        top.insert(
            "override".to_string(),
            serde_json::Value::Object(self.overrides.clone()),
        );
        top.insert(
            "profile".to_string(),
            match &self.profile {
                Some(p) => serde_json::Value::String(p.clone()),
                None => serde_json::Value::Null,
            },
        );
        top.insert("routes".to_string(), serde_json::Value::Object(routes));
        format!("{}\n", serde_json::Value::Object(top))
    }
}

/// プロファイルの名前の形 (`[a-z0-9][a-z0-9_-]*`。Nix の option の strMatching と claude-skills の NAME_RE と同じ)
fn profile_name_ok(name: &str) -> bool {
    let mut chars = name.chars();
    let lead_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    lead_ok && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

/// TOML の値を JSON に写す (`where_` は誤りの文に出す場所)。日時は JSON に無いので誤り、小数は有限のものだけ。
fn toml_to_json(v: &toml::Value, where_: &str) -> Result<serde_json::Value, String> {
    Ok(match v {
        toml::Value::String(s) => serde_json::Value::String(s.clone()),
        toml::Value::Integer(i) => serde_json::Value::from(*i),
        toml::Value::Float(f) => serde_json::Number::from_f64(*f)
            .map(serde_json::Value::Number)
            .ok_or_else(|| format!("{where_} は有限の数で書いてください"))?,
        toml::Value::Boolean(b) => serde_json::Value::Bool(*b),
        toml::Value::Datetime(_) => {
            return Err(format!(
                "{where_} は日時で書けません (JSON に写せない。文字列にする)"
            ));
        }
        toml::Value::Array(items) => serde_json::Value::Array(
            items
                .iter()
                .enumerate()
                .map(|(i, item)| toml_to_json(item, &format!("{where_}[{i}]")))
                .collect::<Result<_, _>>()?,
        ),
        toml::Value::Table(t) => serde_json::Value::Object(
            t.iter()
                .map(|(k, item)| Ok((k.clone(), toml_to_json(item, &format!("{where_}.{k}"))?)))
                .collect::<Result<_, String>>()?,
        ),
    })
}

/// `[claude]` の表を読む (書けるのは `[claude.tokens]` と旧名互換の `[claude.notion]`)。
fn parse_claude(
    v: &toml::Value,
) -> Result<(Option<NotionValues>, BTreeMap<String, ClaudeToken>), String> {
    let toml::Value::Table(claude) = v else {
        return Err(
            "claude は [claude.tokens] (または旧名 [claude.notion]) の表で書いてください"
                .to_string(),
        );
    };
    let unknown: Vec<&str> = claude
        .keys()
        .map(String::as_str)
        .filter(|k| !["notion", "tokens"].contains(k))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[claude] に知らないキーがあります: {} (書けるのは [claude.tokens]・旧名 [claude.notion])",
            shown_keys(&unknown)
        ));
    }
    let tokens = match claude.get("tokens") {
        None => BTreeMap::new(),
        Some(toml::Value::Table(t)) => parse_claude_tokens(t)?,
        Some(_) => {
            return Err(
                "[claude] の tokens は表で書いてください ([claude.tokens.<アカウントの名前>])"
                    .to_string(),
            );
        }
    };
    let notion = match claude.get("notion") {
        None => None,
        Some(n) => Some(parse_notion(n, "claude.notion")?),
    };
    Ok((notion, tokens))
}

/// `[claude.tokens]` を読む (Linux の nix/lib/claude-tokens.nix の assertions と同じ見方に、Nix では型が見るもの (表でない値・label が文字列で
/// ない・知らないキー) と、Windows では書けない素の claude (`default`) を足す)。止める文に、規則に合わない名前・label・item・知らないキーの字を
/// 出さない (token の値を書いてしまったときに、端末やログへ値が出ないように。名前は数だけ、label と item は宣言の名前だけを出す)。
fn parse_claude_tokens(t: &toml::Table) -> Result<BTreeMap<String, ClaudeToken>, String> {
    let bad = t.keys().filter(|n| !claude_token_name_ok(n)).count();
    if bad > 0 {
        return Err(format!(
            "[claude.tokens] のキー (アカウントの名前) のうち {bad} 個が、アカウントの名前の形ではありません (書いた字は出しません)。英小文字・数字で始め、英小文字・数字・- と _ だけで 32 字までにしてください (sk-ant- で始まる字・account・selector は使えない)。token の値そのものを書いたのなら、その行を消して、token を作り直してください"
        ));
    }
    if t.contains_key(BARE_NAME) {
        return Err(format!(
            "[claude.tokens] の {BARE_NAME} (素の claude) は Windows のホストの値には書けません (Windows の素の claude は token を読まず、/login で使う。dotfiles-private の ADR 123)。素の claude を token で起こすのは Linux のホスト (Nix の dotfiles.claude.tokens.{BARE_NAME}) だけです"
        ));
    }
    let mut out = BTreeMap::new();
    for (name, v) in t {
        let toml::Value::Table(e) = v else {
            return Err(format!(
                "[claude.tokens] の {name} は表で書いてください ([claude.tokens.{name}] に label と item。どちらも省ける)"
            ));
        };
        let unknown = e
            .keys()
            .filter(|k| !["label", "item"].contains(&k.as_str()))
            .count();
        if unknown > 0 {
            return Err(format!(
                "[claude.tokens.{name}] に知らないキーが {unknown} 個あります (書けるのは label・item。書いた字は出しません)"
            ));
        }
        let label = match e.get("label") {
            None => name.clone(),
            Some(toml::Value::String(l)) if claude_token_label_ok(l) => l.clone(),
            Some(_) => {
                return Err(format!(
                    "[claude.tokens.{name}] の label が、token の呼び名の形ではありません (書いた字は出しません)。英小文字・数字で始め、英小文字・数字・. - _ だけで 64 字までにしてください (sk-ant- で始まる字は使えない)。同じ token を置いたホスト・アカウントで同じ呼び名にします (書かなければアカウントの名前)。token の値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)"
                ));
            }
        };
        let item = match e.get("item") {
            None => None,
            Some(toml::Value::String(s)) if item_ref_ok(s) => Some(s.clone()),
            Some(_) => {
                return Err(format!(
                    "[claude.tokens.{name}] の item が、欄まで書いた 1Password の参照 (op://<vault の ID>/<項目の ID>/<欄の ID>。セクションがあれば op://<vault>/<項目>/<セクション>/<欄>) の形ではありません (書いた字は出しません)。pjp-op-ref が出す ID の形の参照を書くか、分かるまで item を書かないでください。token の値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)"
                ));
            }
        };
        out.insert(name.clone(), ClaudeToken { label, item });
    }
    Ok(out)
}

/// `[agents]` の値 (`prAssignee`・`gitViaGh`)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct AgentsValues {
    pr_assignee: Option<String>,
    git_via_gh: Option<bool>,
}

/// `[agents]` の表を読む (書けるのは `prAssignee`・`gitViaGh`)。
fn parse_agents(v: &toml::Value) -> Result<AgentsValues, String> {
    let toml::Value::Table(agents) = v else {
        return Err("agents は [agents] の表で書いてください".to_string());
    };
    let unknown: Vec<&str> = agents
        .keys()
        .map(String::as_str)
        .filter(|k| !["prAssignee", "gitViaGh"].contains(k))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[agents] に知らないキーがあります: {} (書けるのは prAssignee・gitViaGh)",
            shown_keys(&unknown)
        ));
    }
    let pr_assignee = match agents.get("prAssignee") {
        None => None,
        Some(toml::Value::String(s)) if pr_assignee_ok(s) => Some(s.clone()),
        Some(other) => {
            let shown = match other {
                toml::Value::String(s) => format!("\"{s}\""),
                other => format!("{other:?}"),
            };
            return Err(format!(
                "[agents] の prAssignee ({shown}) は \"@me\" または GitHub ユーザー名形式 (英数字で始まり英数字で終わる、英数字と - のみ 1〜39 字) で書いてください"
            ));
        }
    };
    let git_via_gh = match agents.get("gitViaGh") {
        None => None,
        Some(toml::Value::Boolean(b)) => Some(*b),
        Some(_) => {
            return Err("[agents] の gitViaGh は true か false で書いてください".to_string());
        }
    };
    Ok(AgentsValues {
        pr_assignee,
        git_via_gh,
    })
}

/// `[github]` の表を読む (書けるのは `[github.tokens]`)。
fn parse_github(v: &toml::Value) -> Result<BTreeMap<String, GithubToken>, String> {
    let toml::Value::Table(github) = v else {
        return Err("github は [github.tokens] の表で書いてください".to_string());
    };
    let unknown: Vec<&str> = github
        .keys()
        .map(String::as_str)
        .filter(|k| *k != "tokens")
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[github] に知らないキーがあります: {} (書けるのは [github.tokens])",
            shown_keys(&unknown)
        ));
    }
    match github.get("tokens") {
        None => Ok(BTreeMap::new()),
        Some(toml::Value::Table(t)) => parse_github_tokens(t),
        Some(_) => Err(
            "[github] の tokens は表で書いてください ([github.tokens.\"github.com\"])".to_string(),
        ),
    }
}

/// `[github.tokens]` を読む (Linux の `nix/lib/github-tokens.nix` の `assertions` と同じ見方)。
/// 止める文に、規則に合わないホスト名・`account`・`label`・`item`・知らないキーの字を出さない
/// (token の値を書いてしまったときに、端末やログへ値が出ないように。ホスト名は数だけ、各項目は宣言のホスト名だけを出す)。
fn parse_github_tokens(t: &toml::Table) -> Result<BTreeMap<String, GithubToken>, String> {
    let bad = t.keys().filter(|h| !github_token_host_ok(h)).count();
    if bad > 0 {
        return Err(format!(
            "[github.tokens] のキー (GitHub ホスト名) のうち {bad} 個が、ホスト名の形ではありません (書いた字は出しません)。英小文字・数字で始まり英小文字・数字で終わる、英小文字・数字・. - だけで 64 字までにしてください (token の接頭辞は使えない)。token の値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)"
        ));
    }
    let mut out = BTreeMap::new();
    for (host, v) in t {
        let toml::Value::Table(e) = v else {
            return Err(format!(
                "[github.tokens] の \"{host}\" は表で書いてください ([github.tokens.\"{host}\"] に account・label・item。ドットを含むホスト名は引用符で囲む)"
            ));
        };
        let unknown = e
            .keys()
            .filter(|k| !["account", "label", "item"].contains(&k.as_str()))
            .count();
        if unknown > 0 {
            return Err(format!(
                "[github.tokens.\"{host}\"] に知らないキーが {unknown} 個あります (書けるのは account・label・item。ドットを含むホスト名は [github.tokens.\"github.com\"] のように引用符で囲みます。書いた字は出しません)"
            ));
        }
        let account = match e.get("account") {
            Some(toml::Value::String(a)) if github_token_account_ok(a) => a.clone(),
            _ => {
                return Err(format!(
                    "[github.tokens.\"{host}\"] の account が無いか、GitHub ユーザー名の形ではありません (書いた字は出しません)。英数字で始まり英数字で終わる、英数字と - だけで 1〜39 字にしてください (token の接頭辞は使えない)。token の値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)"
                ));
            }
        };
        let label = match e.get("label") {
            None => account.to_ascii_lowercase(),
            Some(toml::Value::String(l)) if github_token_label_ok(l) => l.clone(),
            Some(_) => {
                return Err(format!(
                    "[github.tokens.\"{host}\"] の label が、token の呼び名の形ではありません (書いた字は出しません)。英小文字・数字で始め、英小文字・数字・. - _ だけで 64 字までにしてください (token の接頭辞は使えない。書かなければ account を小文字化した値)。token の値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)"
                ));
            }
        };
        let item = match e.get("item") {
            None => None,
            Some(toml::Value::String(s)) if item_ref_ok(s) => Some(s.clone()),
            Some(_) => {
                return Err(format!(
                    "[github.tokens.\"{host}\"] の item が、欄まで書いた 1Password の参照 (op://<vault の ID>/<項目の ID>/<欄の ID>。セクションがあれば op://<vault>/<項目>/<セクション>/<欄>) の形ではありません (書いた字は出しません)。pjp-op-ref が出す ID の形の参照を書くか、分かるまで item を書かないでください。token の値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)"
                ));
            }
        };
        out.insert(
            host.clone(),
            GithubToken {
                account,
                label,
                item,
            },
        );
    }
    Ok(out)
}

/// `[notion]` (または旧名互換の `[claude.notion]`) の表を読む。`section` は `"notion"` か `"claude.notion"`。
fn parse_notion(notion: &toml::Value, section: &str) -> Result<NotionValues, String> {
    let toml::Value::Table(notion) = notion else {
        return Err(format!("{section} は [{section}] の表で書いてください"));
    };
    let unknown: Vec<&str> = notion
        .keys()
        .map(String::as_str)
        .filter(|k| !["profile", "routes", "override", "tokens"].contains(k))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[{section}] に知らないキーがあります: {} (書けるのは profile・routes・override・tokens)",
            unknown.join(", ")
        ));
    }
    let profile = match notion.get("profile") {
        None => None,
        Some(toml::Value::String(p)) if profile_name_ok(p) => Some(p.clone()),
        Some(other) => {
            let shown = match other {
                toml::Value::String(s) => format!("\"{s}\""),
                other => format!("{other:?}"),
            };
            return Err(format!(
                "[{section}] の profile は、英小文字・数字で始まり英小文字・数字・- と _ だけの名前 (profiles.toml のプロファイルの名前) で書いてください: {shown}"
            ));
        }
    };
    let mut routes = BTreeMap::new();
    match notion.get("routes") {
        None => {}
        Some(toml::Value::Table(t)) => {
            for (k, v) in t {
                let Some(s) = v.as_str() else {
                    return Err(format!(
                        "[{section}] の routes の {k} は文字列 (プロファイルの名前) で書いてください"
                    ));
                };
                routes.insert(k.clone(), s.to_string());
            }
        }
        Some(_) => {
            return Err(format!(
                "[{section}] の routes は表で書いてください ({{ \"owner/*\" = \"<プロファイル>\" }})"
            ));
        }
    }
    let overrides = match notion.get("override") {
        None => serde_json::Map::new(),
        Some(v @ toml::Value::Table(_)) => {
            match toml_to_json(v, &format!("[{section}] の override"))? {
                serde_json::Value::Object(m) => m,
                _ => unreachable!("表は object に写る"),
            }
        }
        Some(_) => {
            return Err(format!(
                "[{section}] の override は表で書いてください ([{section}.override.<プロファイル>])"
            ));
        }
    };
    let tokens = match notion.get("tokens") {
        None => BTreeMap::new(),
        Some(toml::Value::Table(t)) => parse_tokens(t, &format!("{section}.tokens"))?,
        Some(_) => {
            return Err(format!(
                "[{section}] の tokens は表で書いてください ([{section}.tokens.<プロファイル>])"
            ));
        }
    };
    Ok(NotionValues {
        profile,
        routes,
        overrides,
        tokens,
    })
}

/// `[notion.tokens]` (または旧名互換の `[claude.notion.tokens]`) を読む (Linux の nix/lib/notion-tokens.nix の assertions と同じ見方)。
/// 止める文に `kind` と `item` の字を出さない (token の値を書いてしまったときに、端末やログへ値が出ないように。名前とキーの名前だけを出す)。
fn parse_tokens(t: &toml::Table, section: &str) -> Result<BTreeMap<String, NotionToken>, String> {
    // 名前の形 (profiles.toml の名前と同じ)。変数名と ~/.config/pjp/env の行が壊れる
    let bad: Vec<String> = t
        .keys()
        .filter(|n| !profile_name_ok(n))
        .map(|n| serde_json::Value::String(n.clone()).to_string())
        .collect();
    if !bad.is_empty() {
        return Err(format!(
            "[{section}] のキー (プロファイルの名前) が profiles.toml の名前の形ではありません: {}。英小文字か数字で始め、英小文字・数字・- と _ だけにしてください (変数名 PJP_NOTION_TOKEN_<名前> を作るため)",
            bad.join(" ")
        ));
    }
    // 同じ変数になる名前の組 (my-ws と my_ws)。~/.config/pjp/env の 1 行を 2 つのプロファイルで取り合う
    let mut by_var: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for n in t.keys() {
        by_var.entry(token_var(n)).or_default().push(n);
    }
    let same: Vec<String> = by_var
        .iter()
        .filter(|(_, ns)| ns.len() > 1)
        .map(|(var, ns)| format!("{} → {var}", ns.join("・")))
        .collect();
    if !same.is_empty() {
        return Err(format!(
            "[{section}] の次の名前は、同じ変数になります (- は _ に読み替える): {}。どれか 1 つにしてください",
            same.join("; ")
        ));
    }
    let mut out = BTreeMap::new();
    for (name, v) in t {
        let toml::Value::Table(e) = v else {
            return Err(format!(
                "[{section}] の {name} は表で書いてください ([{section}.{name}] に kind と item)"
            ));
        };
        let unknown: Vec<&str> = e
            .keys()
            .map(String::as_str)
            .filter(|k| !["kind", "item"].contains(k))
            .collect();
        if !unknown.is_empty() {
            return Err(format!(
                "[{section}.{name}] に知らないキーがあります: {} (書けるのは kind・item)",
                unknown.join(", ")
            ));
        }
        let kind = match e.get("kind") {
            None => {
                return Err(format!(
                    "[{section}.{name}] の kind を書いてください (\"integration\" か \"personal\")"
                ));
            }
            Some(toml::Value::String(s)) if s == "integration" => TokenKind::Integration,
            Some(toml::Value::String(s)) if s == "personal" => TokenKind::Personal,
            Some(_) => {
                return Err(format!(
                    "[{section}.{name}] の kind は \"integration\" か \"personal\" で書いてください (書いた字は出しません)"
                ));
            }
        };
        let item = match e.get("item") {
            None => None,
            Some(toml::Value::String(s)) if item_ref_ok(s) => Some(s.clone()),
            Some(_) => {
                return Err(format!(
                    "[{section}.{name}] の item が、欄まで書いた 1Password の参照 (op://<vault の ID>/<項目の ID>/<欄の ID>。セクションがあれば op://<vault>/<項目>/<セクション>/<欄>) の形ではありません (書いた字は出しません)。pjp-op-ref が出す ID の形の参照を書くか、分かるまで item を書かないでください。token の値そのものを書いたのなら、その行を消して、token を作り直してください (commit した値は履歴に残ります)"
                ));
            }
        };
        out.insert(name.clone(), NotionToken { kind, item });
    }
    Ok(out)
}

/// runner の「いずれか 1 つ以上が on」の止める条件 1 組 (`groups.json` の `requiresAny`)。
#[derive(Clone, Debug, PartialEq, Eq)]
struct RequiresAny {
    tools: Vec<String>,
    why: String,
}

/// `groups.json` の中身 (グループごとの道具の switch の既定・runner の止める条件・skill の依存)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Groups {
    pub default: String,
    groups: BTreeMap<String, BTreeMap<String, bool>>,
    /// runner の止める条件 (道具 → 要る道具の並び。`nix/lib/groups.nix` の runnerDeps)。on の道具の要る道具が off なら、ホストの値を読むときに止める
    requires: BTreeMap<String, Vec<String>>,
    /// 同じ組のわけ (道具 → 要る道具 → わけ)。止める文に添える (無い組は添えない)
    requires_why: BTreeMap<String, BTreeMap<String, String>>,
    /// runner の「いずれか 1 つ以上が on」の止める条件 (道具 → 組の並び。`nix/lib/groups.nix` の runnerDepsAny)
    requires_any: BTreeMap<String, Vec<RequiresAny>>,
    /// skill の依存 (skill → Windows で要る道具の並び。`nix/lib/groups.nix` の skills の windows)
    skills: BTreeMap<String, Vec<String>>,
}

/// 文字列の配列を読む (要る道具の並び・skill の依存)
fn string_list(v: &serde_json::Value) -> Option<Vec<String>> {
    v.as_array()?
        .iter()
        .map(|x| x.as_str().map(str::to_string))
        .collect()
}

impl Groups {
    /// build に埋めた `win/runner/groups.json`。
    pub fn embedded() -> Result<Self, String> {
        Self::parse(include_str!("../groups.json"))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = |what: &str| {
            format!(
                "win/runner/groups.json が読めません ({what})。dotfiles の root で出し直す: nix eval --raw ./nix#lib.windowsGroupsJson > win/runner/groups.json"
            )
        };
        let v: serde_json::Value = serde_json::from_str(text).map_err(|e| bad(&e.to_string()))?;
        if v["version"] != 4 {
            return Err(bad("version が 4 でない"));
        }
        let default = v["default"]
            .as_str()
            .ok_or_else(|| bad("default が無い"))?
            .to_string();
        let mut groups = BTreeMap::new();
        for (name, g) in v["groups"]
            .as_object()
            .ok_or_else(|| bad("groups が無い"))?
        {
            let mut tools = BTreeMap::new();
            for (k, t) in g["tools"]
                .as_object()
                .ok_or_else(|| bad(&format!("{name} の tools が無い")))?
            {
                let b = t
                    .as_bool()
                    .ok_or_else(|| bad(&format!("{name} の tools.{k} が bool でない")))?;
                tools.insert(k.clone(), b);
            }
            groups.insert(name.clone(), tools);
        }
        if !groups.contains_key(&default) {
            return Err(bad("default のグループが groups に無い"));
        }
        let known = |k: &str| groups.values().any(|t| t.contains_key(k));
        let mut requires = BTreeMap::new();
        for (tool, list) in v["requires"]
            .as_object()
            .ok_or_else(|| bad("requires が無い"))?
        {
            let list = string_list(list)
                .ok_or_else(|| bad(&format!("requires.{tool} が文字列の配列でない")))?;
            if let Some(k) = std::iter::once(tool).chain(&list).find(|k| !known(k)) {
                return Err(bad(&format!(
                    "requires.{tool} の道具 {k} が groups の tools に無い"
                )));
            }
            requires.insert(tool.clone(), list);
        }
        let mut requires_why = BTreeMap::new();
        for (tool, whys) in v["requiresWhy"]
            .as_object()
            .ok_or_else(|| bad("requiresWhy が無い"))?
        {
            let mut m = BTreeMap::new();
            for (req, why) in whys
                .as_object()
                .ok_or_else(|| bad(&format!("requiresWhy.{tool} が表でない")))?
            {
                if !requires.get(tool).is_some_and(|l| l.contains(req)) {
                    return Err(bad(&format!(
                        "requiresWhy.{tool}.{req} が requires に無い組"
                    )));
                }
                let why = why
                    .as_str()
                    .ok_or_else(|| bad(&format!("requiresWhy.{tool}.{req} が文字列でない")))?;
                m.insert(req.clone(), why.to_string());
            }
            requires_why.insert(tool.clone(), m);
        }
        let mut requires_any = BTreeMap::new();
        for (tool, entries) in v["requiresAny"]
            .as_object()
            .ok_or_else(|| bad("requiresAny が無い"))?
        {
            if !known(tool) {
                return Err(bad(&format!(
                    "requiresAny.{tool} の道具 {tool} が groups の tools に無い"
                )));
            }
            let arr = entries
                .as_array()
                .ok_or_else(|| bad(&format!("requiresAny.{tool} が配列でない")))?;
            let mut parsed = Vec::new();
            for (i, entry) in arr.iter().enumerate() {
                let tools = string_list(&entry["tools"]).ok_or_else(|| {
                    bad(&format!(
                        "requiresAny.{tool}[{i}].tools が文字列の配列でない"
                    ))
                })?;
                if tools.is_empty() {
                    return Err(bad(&format!("requiresAny.{tool}[{i}].tools が空")));
                }
                if let Some(k) = tools.iter().find(|k| !known(k)) {
                    return Err(bad(&format!(
                        "requiresAny.{tool}[{i}].tools の道具 {k} が groups の tools に無い"
                    )));
                }
                let why = entry["why"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| bad(&format!("requiresAny.{tool}[{i}].why が空か文字列でない")))?
                    .to_string();
                parsed.push(RequiresAny { tools, why });
            }
            requires_any.insert(tool.clone(), parsed);
        }
        let mut skills = BTreeMap::new();
        for (name, s) in v["skills"]
            .as_object()
            .ok_or_else(|| bad("skills が無い"))?
        {
            let list = string_list(&s["windows"])
                .ok_or_else(|| bad(&format!("skills.{name}.windows が文字列の配列でない")))?;
            if let Some(k) = list.iter().find(|k| !known(k)) {
                return Err(bad(&format!(
                    "skills.{name}.windows の道具 {k} が groups の tools に無い"
                )));
            }
            skills.insert(name.clone(), list);
        }
        Ok(Groups {
            default,
            groups,
            requires,
            requires_why,
            requires_any,
            skills,
        })
    }

    pub fn names(&self) -> Vec<&str> {
        self.groups.keys().map(String::as_str).collect()
    }

    fn tools(&self, group: &str) -> Option<&BTreeMap<String, bool>> {
        self.groups.get(group)
    }

    fn knows_tool(&self, key: &str) -> bool {
        self.groups.values().any(|t| t.contains_key(key))
    }
}

/// ホストの値をどこから読んだか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// このファイルを読んだ
    File(PathBuf),
    /// 手元の host.toml (`used`。値はここから読んだ) と dotfiles-private のファイル (`other`) の両方がある。どちらを使うか決まらないので、
    /// check は ⚠ を出し、apply は止める
    Both { used: PathBuf, other: PathBuf },
    /// どのファイルも無い (グループの既定で確かめる)。見た場所を引く順に並べる (`--host-file` なら 1 つ)
    Missing(Vec<PathBuf>),
}

/// ホストの値 (グループの既定と上書きを合わせたもの)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostValues {
    pub group: String,
    pub overrides: BTreeMap<String, bool>,
    /// このホスト定義が要求する dotfiles の最小バージョン (`[runner] min_version`。書かなければ None)
    pub min_version: Option<String>,
    /// やめた設定を書いていたときの知らせ (`[runner] enable` など。止めずに読み、check・apply の表の前と表に出す。終了コードは変えない)
    pub retired: Vec<String>,
    /// op-reason の設定 (`[opReason]`。`sshRelayMode`・`installMethod`・`powershellEntry`)。
    op_reason: OpReasonValues,
    /// link-picker の入れ方と MSI の任意の部品 (`[linkPicker]`。`installMethod`・`desktopShortcut`・`userPath`)。効くのは道具の switch
    /// `windowsLinkPicker` が on のとき
    link_picker: LinkPickerValues,
    /// pJPD の入れ方と .json ディスパッチャの登録 (`[pjpd]`。`installMethod`・`jsonDispatcher`)。効くのは道具の switch
    /// `windowsPjpd` が on のとき
    pjpd: PjpdValues,
    /// sshd に入れる公開鍵 (`[sshd] authorizedKeys`。1 つが authorized_keys の 1 行)。None は書いていない (dotfiles は鍵を置かない。Nix の
    /// null と同じ)、空の Vec は鍵 0 本。使うのは手順 sshd だけ (`steps::sshd_keys`)
    pub sshd_keys: Option<Vec<String>>,
    /// sshd_config の AllowUsers に書くユーザー (`[sshd] allowUsers`)。None は書いていない (Install-Sshd.ps1 の既定: 流したユーザー)、空の Vec は
    /// 誰も入れない。使うのは手順 sshd だけ (`steps::sshd_allow`)
    pub sshd_allow_users: Option<Vec<String>>,
    /// 入ってよい送り元 (`[sshd] allowFrom`。sshd_config の Match Address に書く IPv4・IPv6 のアドレスか CIDR)。None は書いていない
    /// (Install-Sshd.ps1 の既定: tailnet と localhost)、空の Vec はどこからも入れない。使うのは `allow_users` と同じ
    pub sshd_allow_from: Option<Vec<String>>,
    /// tailnet から開ける TCP のポートと、ポートごとの送り元 (`[sshd.tailnetTcpPorts]`。ポートの小さい順)。None は書いていない (空の表も。開ける
    /// ポートは無く、Install-Sshd.ps1 の拒否の規則は開けるポートを持つ前と同じ)。使うのは手順 sshd だけ (`steps::sshd_ports`)
    pub sshd_tailnet_tcp_ports: Option<BTreeMap<u16, Vec<String>>>,
    /// T3 Code の Claude に `CLAUDE_CODE_ENTRYPOINT=""` を渡すか (`[t3Code] clearClaudeEntrypoint`。書かなければ false)。クレジットを使う間
    /// だけの手当て (dotfiles-private の docs/adr/091_t3_code_opt_in_*)。Linux の `dotfiles.t3Code.clearClaudeEntrypoint` と同じ
    pub t3_clear_claude_entrypoint: bool,
    /// Tailscale の無人運転 (Run unattended) のポリシーを always にするか (`[tailscale] unattended`。書かなければ true。opt-out 方式)。
    /// 効くのは道具の switch `windowsTailscale` が on のときで、true なら HKLM のポリシー UnattendedMode を always にし、
    /// false なら dotfiles が書いた always だけを外す
    pub tailscale_unattended: bool,
    /// 電源とスクリーンセーバーの値 (`[power]`。書かなければ `PowerValues::default` の値)。使うのは道具の switch `windowsPower` の手順 power だけ
    pub power: PowerValues,
    /// WSL に入れる distro と名前 (`[wsl]`。書かなければ Ubuntu-24.04 を u24 で)。使うのは道具の switch `windowsWsl` の手順 wsl だけ
    pub wsl: WslValues,
    /// cc-pages の待ち受けの port (`[ccPages] port`。1〜65535)。None は書いていない (Nix の `dotfiles.ccPages.port` の null と同じで、cc-pages の
    /// 既定の 7777。config.toml は置かない)。使うのは手順 cc-pages (config.toml)・claude-statusline と agy-settings (status line の 📄top)・
    /// claude-footer-links (footer の cc-page の規則)。後ろの 3 つは道具の switch `windowsCcPages` によらず読む (Linux と同じ)
    pub cc_pages_port: Option<u16>,
    /// hc の core の起こし方 (`[herdr]`)。true の値があれば道具の switch `windowsHerdr` も on (読むときに確かめる)
    pub herdr: HerdrValues,
    /// `pjp mq` の release 専用ワーカーの、この PC だけの CLI とアカウントと強さ (`[mq.worker]`)。None は書いていない (共通の設定に従う)
    pub mq_worker: Option<MqWorker>,
    /// Notion へ書く skill の宛先 (`[claude.notion]`)
    pub notion: NotionValues,
    /// claude の setup-token の token の置き場の宣言 (`[claude.tokens]`。アカウントの名前 → 宣言。値 (token) は持たない)
    pub claude_tokens: BTreeMap<String, ClaudeToken>,
    /// PR 作成時の既定 Assignee (`[agents] prAssignee`。None は未設定で既定 `"@me"`)
    pub pr_assignee: Option<String>,
    /// `git-via-gh.json` の明示上書き (`[agents] gitViaGh`。None のときは道具 `windowsGh` に従う)
    pub git_via_gh_override: Option<bool>,
    /// GitHub の token (PAT) の置き場の宣言 (`[github.tokens]`。ホスト名 → 宣言。値 (token) は持たない)
    pub github_tokens: BTreeMap<String, GithubToken>,
    pub source: Source,
    groups: Groups,
}

impl HostValues {
    /// ファイルが無いときの値 (グループの既定・Notion の宛先は選んでいない)。
    pub fn missing(path: &Path, groups: Groups) -> Self {
        Self::missing_at(vec![path.to_path_buf()], groups)
    }

    /// どのファイルも無いときの値 (`missing` と同じ。見た場所を引く順に並べる)。
    pub fn missing_at(paths: Vec<PathBuf>, groups: Groups) -> Self {
        HostValues {
            group: groups.default.clone(),
            overrides: BTreeMap::new(),
            min_version: None,
            retired: Vec::new(),
            op_reason: OpReasonValues::default(),
            link_picker: LinkPickerValues::default(),
            pjpd: PjpdValues::default(),
            sshd_keys: None,
            sshd_allow_users: None,
            sshd_allow_from: None,
            sshd_tailnet_tcp_ports: None,
            t3_clear_claude_entrypoint: false,
            tailscale_unattended: true,
            power: PowerValues::default(),
            wsl: WslValues::default(),
            cc_pages_port: None,
            herdr: HerdrValues::default(),
            mq_worker: None,
            notion: NotionValues::default(),
            claude_tokens: BTreeMap::new(),
            pr_assignee: None,
            git_via_gh_override: None,
            github_tokens: BTreeMap::new(),
            source: Source::Missing(paths),
            groups,
        }
    }

    /// 道具の switch の値 (上書き → グループの既定 → false)。
    pub fn tool(&self, key: &str) -> bool {
        if let Some(b) = self.overrides.get(key) {
            return *b;
        }
        self.groups
            .tools(&self.group)
            .and_then(|t| t.get(key))
            .copied()
            .unwrap_or(false)
    }

    /// `git-via-gh.json` に書く `enable` の値。`[agents] gitViaGh` が書かれていればその値、無ければ道具 `windowsGh` の値
    /// (`minimum` は false、`almost`・`all` と `windowsGh = true` のホストは true)。
    pub fn git_via_gh(&self) -> bool {
        self.git_via_gh_override
            .unwrap_or_else(|| self.tool(WINDOWS_GH))
    }

    /// op-reason の SSH の中継 (道具の switch `opReasonSshRelay` と `[opReason] sshRelayMode`)。on ならモード (`per-call`・`show-only`)、
    /// off なら None。1Password (`onePassword`) が off なら効かない (Nix の groups.nix の requires と同じ。op-reason の手順も走らない)
    pub fn ssh_relay(&self) -> Option<&str> {
        (self.tool("onePassword") && self.tool("opReasonSshRelay"))
            .then_some(self.op_reason.ssh_relay_mode.as_str())
    }

    /// op-reason の導入方式 (`[opReason] installMethod`。`msi`・`zip`。書かなければ `msi`)
    pub fn op_reason_install_method(&self) -> &str {
        self.op_reason.install_method.as_str()
    }

    /// op-reason の MSI 導入時に `PathPowerShellEntry` を足すか (`[opReason] powershellEntry`。書かなければ `false`)
    pub fn op_reason_powershell_entry(&self) -> bool {
        self.op_reason.powershell_entry
    }

    /// link-picker の導入方式 (`[linkPicker] installMethod`。`msi`・`zip`。書かなければ `msi`)
    pub fn link_picker_install_method(&self) -> &str {
        self.link_picker.install_method.as_str()
    }

    /// link-picker の MSI に `DesktopShortcut` を足すか (`[linkPicker] desktopShortcut`。書かなければ `false`。`true` は msi のときだけ)
    pub fn link_picker_desktop_shortcut(&self) -> bool {
        self.link_picker.desktop_shortcut
    }

    /// link-picker の MSI に `UserPath` を足すか (`[linkPicker] userPath`。書かなければ `false`。`true` は msi のときだけ)
    pub fn link_picker_user_path(&self) -> bool {
        self.link_picker.user_path
    }

    /// pJPD の導入方式 (`[pjpd] installMethod`。`msi`・`zip`。書かなければ `msi`)
    pub fn pjpd_install_method(&self) -> &str {
        self.pjpd.install_method.as_str()
    }

    /// pJPD で `.json` ディスパッチャも登録するか (`[pjpd] jsonDispatcher`。書かなければ `true`)
    pub fn pjpd_json_dispatcher(&self) -> bool {
        self.pjpd.json_dispatcher
    }

    /// skill name を Claude Code の一覧に出すか (`groups.json` の skills の windows の道具が全部 on。表に無い skill はいつも出す)
    pub fn skill_on(&self, name: &str) -> bool {
        self.groups
            .skills
            .get(name)
            .is_none_or(|tools| tools.iter().all(|k| self.tool(k)))
    }

    /// skill の依存の表 (`groups.json` の skills) にある skill の名前 (名前の順)
    pub fn table_skills(&self) -> Vec<&str> {
        self.groups.skills.keys().map(String::as_str).collect()
    }

    /// skill name が Windows で要る道具のうち、このホストで off のもの (表の並び。表に無い skill・全部 on なら空)
    pub fn skill_off_tools(&self, name: &str) -> Vec<&str> {
        self.groups
            .skills
            .get(name)
            .into_iter()
            .flatten()
            .filter(|k| !self.tool(k))
            .map(String::as_str)
            .collect()
    }

    /// 道具の switch の値がどこで決まったか (一覧と off の行に添える)。
    pub fn tool_origin(&self, key: &str) -> String {
        if self.overrides.contains_key(key) {
            "ホストの値".to_string()
        } else {
            format!("グループ {} の既定", self.group)
        }
    }
}

/// やめた設定グループの名前 (dotfiles-private の ADR 057 の 3 つ)。書いたホストは、書き直し方を案内して止める (ADR 109)
const REMOVED_GROUPS: [&str; 3] = ["personal", "company", "client"];

/// 道具の switch `pjpPrivateRepos` (pollenjp の private な repo (dotfiles-private・agent-skills-private) を使うホストか)。Nix の option を
/// 持たない runner だけの道具 (`nix/lib/groups.nix` の runnerOnlyTools)。off なら ssh-config・port-forward と google-ime の非公開の辞書は流さず
/// (google-ime は公開の辞書の語を足すだけにする)、手順 bootstrap は `-Private` を付けずに確かめる・古い Git と gh を上げる (ADR 111)。on にするには `windowsGh` も要る
pub const PJP_PRIVATE_REPOS: &str = "pjpPrivateRepos";

/// 道具の switch `windowsGh` (Windows で GitHub CLI (gh) の導入とログインを使うホストか。社用アカウントだけの PC を含む)。Nix の option を
/// 持たない runner だけの道具 (`nix/lib/groups.nix` の runnerOnlyTools)。off なら pin-updates は流さず、手順 bootstrap は `-Gh` を付けずに
/// 確かめる (gh を確かめも上げもしない。`pjpPrivateRepos` が on なら `windowsGh` が必須で、bootstrap は `-Private` で確かめる)
pub const WINDOWS_GH: &str = "windowsGh";

/// 道具の switch `windowsHerdr` (Windows に herdr-app と herdr-core (hc) を入れるホストか)
const WINDOWS_HERDR: &str = "windowsHerdr";

/// on の道具の要る道具 (`groups.json` の requires・requiresAny) が off なら、その誤りの文 (要る道具ごとに 1 つ。無ければ空)。道具でない値の
/// `[herdr]` が要る windowsHerdr も、ここで見る。
/// 黙って手順を飛ばさず、ホストの値を読むときに止める。pjpPrivateRepos の文は bootstrap の `-Private` を、windowsGh の文は `-Gh` / `-Private` を案内する
fn requires_errors(h: &HostValues) -> Vec<String> {
    let mut by_req: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (tool, reqs) in &h.groups.requires {
        if !h.tool(tool) {
            continue;
        }
        for req in reqs.iter().filter(|r| !h.tool(r)) {
            let shown = match h.groups.requires_why.get(tool).and_then(|w| w.get(req)) {
                Some(why) => format!("{tool} ({why})"),
                None => tool.clone(),
            };
            by_req.entry(req.as_str()).or_default().push(shown);
        }
    }
    let mut errors: Vec<String> = by_req
        .into_iter()
        .map(|(req, on)| {
            let origin = h.tool_origin(req);
            let on = on.join("・");
            if req == PJP_PRIVATE_REPOS {
                format!(
                    "[tools] {PJP_PRIVATE_REPOS} が off ({origin}) なのに、pollenjp の private な repo を要る道具が on です: {on}。pollenjp の private な repo を取る PC なら [tools] に {PJP_PRIVATE_REPOS} = true と {WINDOWS_GH} = true を書き (bootstrap は -Private で流す)、取らない PC なら、その道具を false にしてください (dotfiles の win/README.md の「ホストの値」)"
                )
            } else if req == WINDOWS_GH {
                format!(
                    "[tools] {WINDOWS_GH} が off ({origin}) なのに、gh のログインを要る道具が on です: {on}。gh にログインする PC なら [tools] に {WINDOWS_GH} = true を書き (bootstrap は -Gh または -Private で流す)、使わない PC なら、その道具を false にしてください (dotfiles の win/README.md の「ホストの値」)"
                )
            } else {
                format!(
                    "[tools] {req} が off ({origin}) なのに、それを要る道具が on です: {on}。[tools] に {req} = true を書くか、その道具を false にしてください (dotfiles の win/README.md の「ホストの値」)"
                )
            }
        })
        .collect();
    for (tool, any_groups) in &h.groups.requires_any {
        if !h.tool(tool) {
            continue;
        }
        for req in any_groups {
            if !req.tools.iter().any(|r| h.tool(r)) {
                let joined = req.tools.join("・");
                errors.push(format!(
                    "[tools] {joined} がすべて off なのに、そのいずれかを要る道具が on です: {tool} ({})。[tools] に {joined} のいずれかを true で書くか、{tool} を false にしてください (dotfiles の win/README.md の「ホストの値」)",
                    req.why
                ));
            }
        }
    }
    for (key, on) in [
        (CORE_AT_LOGON, h.herdr.core_at_logon),
        (DENY_SSH_CORE_START, h.herdr.deny_ssh_core_start),
    ] {
        if on && !h.tool(WINDOWS_HERDR) {
            errors.push(format!(
                "[herdr] {key} が true なのに、[tools] {WINDOWS_HERDR} が off ({}) です。hc の core (herdr-core) は、{WINDOWS_HERDR} の手順 herdr-app が入れます。[tools] に {WINDOWS_HERDR} = true を書くか、[herdr] の {key} を消してください (dotfiles の win/README.md の「ホストの値」)",
                h.tool_origin(WINDOWS_HERDR)
            ));
        }
    }
    errors
}

/// op-reason の SSH の中継のモード (`op-reason.exe --ssh-agent --mode` の値。先頭が書かなかったときの既定)
pub const SSH_RELAY_MODES: [&str; 2] = ["per-call", "show-only"];

/// op-reason の導入方式 (`Install-OpReason.ps1 -Method` の値。先頭が書かなかったときの既定)
pub const OP_REASON_INSTALL_METHODS: [&str; 2] = ["msi", "zip"];

/// `[opReason]` の値 (SSH の中継のモード・導入方式・Smart App Control 向けの PowerShell 入口優先)。
#[derive(Clone, Debug, PartialEq, Eq)]
struct OpReasonValues {
    ssh_relay_mode: String,
    install_method: String,
    powershell_entry: bool,
}

impl Default for OpReasonValues {
    fn default() -> Self {
        Self {
            ssh_relay_mode: SSH_RELAY_MODES[0].to_string(),
            install_method: OP_REASON_INSTALL_METHODS[0].to_string(),
            powershell_entry: false,
        }
    }
}

/// `[opReason]` を読む (書けるのは sshRelayMode・installMethod・powershellEntry)
fn parse_op_reason(v: &toml::Value) -> Result<OpReasonValues, String> {
    let toml::Value::Table(t) = v else {
        return Err("opReason は [opReason] の表で書いてください".to_string());
    };
    let unknown: Vec<&str> = t
        .keys()
        .map(String::as_str)
        .filter(|k| !["sshRelayMode", "installMethod", "powershellEntry"].contains(k))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[opReason] に知らないキーがあります: {} (書けるのは sshRelayMode・installMethod・powershellEntry)",
            unknown.join(", ")
        ));
    }
    let ssh_relay_mode = match t.get("sshRelayMode") {
        None => SSH_RELAY_MODES[0].to_string(),
        Some(toml::Value::String(m)) if SSH_RELAY_MODES.contains(&m.as_str()) => m.clone(),
        Some(other) => {
            let shown = match other {
                toml::Value::String(s) => s.clone(),
                other => format!("{other:?}"),
            };
            return Err(format!(
                "[opReason] の sshRelayMode は {} で書いてください: {shown}",
                SSH_RELAY_MODES.join(" か ")
            ));
        }
    };
    let install_method = match t.get("installMethod") {
        None => OP_REASON_INSTALL_METHODS[0].to_string(),
        Some(toml::Value::String(m)) if OP_REASON_INSTALL_METHODS.contains(&m.as_str()) => {
            m.clone()
        }
        Some(other) => {
            let shown = match other {
                toml::Value::String(s) => s.clone(),
                other => format!("{other:?}"),
            };
            return Err(format!(
                "[opReason] の installMethod は {} で書いてください: {shown}",
                OP_REASON_INSTALL_METHODS.join(" か ")
            ));
        }
    };
    let powershell_entry = match t.get("powershellEntry") {
        None => false,
        Some(toml::Value::Boolean(b)) => *b,
        Some(_) => {
            return Err(
                "[opReason] の powershellEntry は true か false で書いてください".to_string(),
            );
        }
    };
    Ok(OpReasonValues {
        ssh_relay_mode,
        install_method,
        powershell_entry,
    })
}

/// link-picker の導入方式 (`Install-LinkPicker.ps1 -Method` の値。先頭が書かなかったときの既定)
pub const LINK_PICKER_INSTALL_METHODS: [&str; 2] = ["msi", "zip"];

/// `[linkPicker]` の値 (導入方式と、MSI で足す任意の部品)。
#[derive(Clone, Debug, PartialEq, Eq)]
struct LinkPickerValues {
    install_method: String,
    desktop_shortcut: bool,
    user_path: bool,
}

impl Default for LinkPickerValues {
    fn default() -> Self {
        Self {
            install_method: LINK_PICKER_INSTALL_METHODS[0].to_string(),
            desktop_shortcut: false,
            user_path: false,
        }
    }
}

/// `[linkPicker]` を読む (書けるのは installMethod・desktopShortcut・userPath)。zip の道 (link-picker.exe install) はデスクトップの
/// ショートカットも PATH の項目も置かないので、zip で desktopShortcut・userPath を true にしたら止める (書いた部品が黙って入らないように)
fn parse_link_picker(v: &toml::Value) -> Result<LinkPickerValues, String> {
    let toml::Value::Table(t) = v else {
        return Err("linkPicker は [linkPicker] の表で書いてください".to_string());
    };
    let unknown: Vec<&str> = t
        .keys()
        .map(String::as_str)
        .filter(|k| !["installMethod", "desktopShortcut", "userPath"].contains(k))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[linkPicker] に知らないキーがあります: {} (書けるのは installMethod・desktopShortcut・userPath)",
            unknown.join(", ")
        ));
    }
    let install_method = match t.get("installMethod") {
        None => LINK_PICKER_INSTALL_METHODS[0].to_string(),
        Some(toml::Value::String(m)) if LINK_PICKER_INSTALL_METHODS.contains(&m.as_str()) => {
            m.clone()
        }
        Some(other) => {
            let shown = match other {
                toml::Value::String(s) => s.clone(),
                other => format!("{other:?}"),
            };
            return Err(format!(
                "[linkPicker] の installMethod は {} で書いてください: {shown}",
                LINK_PICKER_INSTALL_METHODS.join(" か ")
            ));
        }
    };
    let flag = |key: &str| match t.get(key) {
        None => Ok(false),
        Some(toml::Value::Boolean(b)) => Ok(*b),
        Some(_) => Err(format!(
            "[linkPicker] の {key} は true か false で書いてください"
        )),
    };
    let desktop_shortcut = flag("desktopShortcut")?;
    let user_path = flag("userPath")?;
    if install_method == "zip" {
        let on: Vec<&str> = [
            ("desktopShortcut", desktop_shortcut),
            ("userPath", user_path),
        ]
        .into_iter()
        .filter(|(_, b)| *b)
        .map(|(k, _)| k)
        .collect();
        if !on.is_empty() {
            return Err(format!(
                "[linkPicker] の desktopShortcut・userPath を true にできるのは installMethod = \"msi\" のときだけです (zip の link-picker.exe install は、デスクトップのショートカットも PATH の項目も置かない): {}",
                on.join("・")
            ));
        }
    }
    Ok(LinkPickerValues {
        install_method,
        desktop_shortcut,
        user_path,
    })
}

/// pJPD の導入方式 (`Install-Pjpd.ps1 -Method` の値。先頭が書かなかったときの既定)
pub const PJPD_INSTALL_METHODS: [&str; 2] = ["msi", "zip"];

/// `[pjpd]` の値 (導入方式と `.json` ディスパッチャの登録)。
#[derive(Clone, Debug, PartialEq, Eq)]
struct PjpdValues {
    install_method: String,
    json_dispatcher: bool,
}

impl Default for PjpdValues {
    fn default() -> Self {
        Self {
            install_method: PJPD_INSTALL_METHODS[0].to_string(),
            json_dispatcher: true,
        }
    }
}

/// `[pjpd]` を読む (書けるのは installMethod・jsonDispatcher)。
fn parse_pjpd(v: &toml::Value) -> Result<PjpdValues, String> {
    let toml::Value::Table(t) = v else {
        return Err("pjpd は [pjpd] の表で書いてください".to_string());
    };
    let unknown: Vec<&str> = t
        .keys()
        .map(String::as_str)
        .filter(|k| !["installMethod", "jsonDispatcher"].contains(k))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[pjpd] に知らないキーがあります: {} (書けるのは installMethod・jsonDispatcher)",
            unknown.join(", ")
        ));
    }
    let install_method = match t.get("installMethod") {
        None => PJPD_INSTALL_METHODS[0].to_string(),
        Some(toml::Value::String(m)) if PJPD_INSTALL_METHODS.contains(&m.as_str()) => m.clone(),
        Some(other) => {
            let shown = match other {
                toml::Value::String(s) => s.clone(),
                other => format!("{other:?}"),
            };
            return Err(format!(
                "[pjpd] の installMethod は {} で書いてください: {shown}",
                PJPD_INSTALL_METHODS.join(" か ")
            ));
        }
    };
    let json_dispatcher = match t.get("jsonDispatcher") {
        None => true,
        Some(toml::Value::Boolean(b)) => *b,
        Some(_) => {
            return Err("[pjpd] の jsonDispatcher は true か false で書いてください".to_string());
        }
    };
    Ok(PjpdValues {
        install_method,
        json_dispatcher,
    })
}

/// authorized_keys の鍵の種類 (win/openssh/Install-Sshd.ps1 の `$script:KeyTypePattern` と同じ)
pub const SSH_KEY_TYPES: [&str; 7] = [
    "ssh-ed25519",
    "ssh-rsa",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "sk-ssh-ed25519@openssh.com",
    "sk-ecdsa-sha2-nistp256@openssh.com",
];

/// authorized_keys の 1 行として読めるか (Install-Sshd.ps1 の `Test-AuthorizedKeyLine` と、コメントの行として読み飛ばされない
/// こと)。改行を含まず、`#` で始まらず、鍵の種類と base64 (16 字以上と `=` 3 つまで) が空白を挟んで並ぶ。前にオプション (`from="…"`
/// など) が付いてよい
pub fn authorized_key_line_ok(line: &str) -> bool {
    if line.contains(['\r', '\n']) || line.trim_start().starts_with('#') {
        return false;
    }
    let base64_ok = |t: &str| {
        let body = t.trim_end_matches('=');
        t.len() - body.len() <= 3
            && body.len() >= 16
            && body
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
    };
    let tokens: Vec<&str> = line.split_whitespace().collect();
    tokens
        .windows(2)
        .any(|w| SSH_KEY_TYPES.contains(&w[0]) && base64_ok(w[1]))
}

/// sshd_config の AllowUsers に書けるユーザー名か (Install-Sshd.ps1 の `Test-SshdUserName` と同じ見方): 英小文字・数字で始まり、英小文字・
/// 数字・`.` `_` `-` だけ。空白・パターンの字 (`*` `?` `!` `,`)・`@`・`"`・`/` を含む名前は sshd_config の 1 語に書けない (Windows の sshd は
/// ログインの名前を小文字にして比べるので、大文字は小文字にして書く)
pub fn sshd_user_ok(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

/// sshd_config の Match Address に書ける送り元か (Install-Sshd.ps1 の `Test-SshdFromAddress` と同じ見方)。IPv4・IPv6 のアドレスか CIDR
/// (`<アドレス>/<長さ>`) だけ。IPv4 は 10 進の 4 つの組 (頭に 0 を付けない)、長さは IPv4 で 0〜32・IPv6 で 0〜128 (頭に 0 を付けない)、
/// CIDR のアドレスは範囲の頭 (長さより後ろのビットが 0)。sshd は長さの誤りと後ろのビットが立った CIDR を Match Address の書き方の誤りとして
/// 断り、起動しなくなる (OpenSSH の addr.c の `addr_pton_cidr`)。`!` `*` `,` と空白・ゾーン (`%`) は書けない (sshd のパターン・否定・区切りに
/// しない)。誤りなら、そのわけ
pub fn sshd_from_check(s: &str) -> Result<(), &'static str> {
    parse_sshd_from(s).map(|_| ())
}

/// tailnet から開けるポートの送り元に書けるか (`[sshd.tailnetTcpPorts]` の値。Install-Sshd.ps1 の `Test-TailnetAddress` と同じ見方): `sshd_from_check`
/// の書き方 (IPv4・IPv6 のアドレスか、範囲の頭のアドレスで書いた CIDR) で、範囲の全部が tailnet の範囲 (100.64.0.0/10・fd7a:115c:a1e0::/48 の
/// どちらか) に入るもの。外から来るものは、ポートごとの拒否の規則 (`dotfiles-sshd-outside-tcp<ポート>`) が止めるので、書いても届かない。
/// 通す例と断る例は `win/openssh/fixtures/tailnet-senders.json` に置き、Install-Sshd.Tests.ps1 も同じ見本を読む。誤りなら、そのわけ
pub fn tailnet_sender_check(s: &str) -> Result<(), &'static str> {
    let (bits, value, len) = parse_sshd_from(s)?;
    // tailnet の範囲の頭と長さ (IPv4 は 100.64.0.0/10、IPv6 は fd7a:115c:a1e0::/48)
    let (net, net_len): (u128, u32) = if bits == 32 {
        (0x6440_0000, 10)
    } else {
        (0xfd7a_115c_a1e0 << 80, 48)
    };
    let shift = bits - net_len;
    if len < net_len || (value >> shift) != (net >> shift) {
        return Err(
            "tailnet (100.64.0.0/10・fd7a:115c:a1e0::/48) の中のアドレスか CIDR で書く (外から来るものは拒否の規則が止めるので、書いても届かない)",
        );
    }
    Ok(())
}

/// 送り元の字を読む (`sshd_from_check` の中身): 数の幅 (IPv4 は 32・IPv6 は 128)・アドレスの値・CIDR の長さ (書いていなければ幅と同じ)。
/// 誤りなら、そのわけ
fn parse_sshd_from(s: &str) -> Result<(u32, u128, u32), &'static str> {
    const NOT_AN_ADDRESS: &str =
        "IPv4・IPv6 のアドレスか CIDR として読めない (! * , と空白・% は書けない。名前も書けない)";
    let (addr, len) = match s.split_once('/') {
        Some((a, l)) => (a, Some(l)),
        None => (s, None),
    };
    // 字の形 (Install-Sshd.ps1 の正規表現と同じ): 16 進の字・: と . だけ
    if addr.is_empty()
        || !addr
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
    {
        return Err(NOT_AN_ADDRESS);
    }
    // std の Ipv4Addr は頭に 0 の付いた組を断る (8 進と読み違えない)。Ipv6Addr は % (ゾーン) を断る
    let (bits, value): (u32, u128) = if let Ok(v4) = addr.parse::<std::net::Ipv4Addr>() {
        (32, u128::from(u32::from(v4)))
    } else if addr.contains(':')
        && let Ok(v6) = addr.parse::<std::net::Ipv6Addr>()
    {
        (128, u128::from(v6))
    } else {
        return Err(NOT_AN_ADDRESS);
    };
    let Some(len) = len else {
        return Ok((bits, value, bits));
    };
    let digits_ok = !len.is_empty()
        && len.len() <= 3
        && len.bytes().all(|b| b.is_ascii_digit())
        && (len == "0" || !len.starts_with('0'));
    let Some(len) = digits_ok.then(|| len.parse::<u32>().ok()).flatten() else {
        return Err("CIDR の長さは、頭に 0 を付けない 10 進の数で書く");
    };
    if len > bits {
        return Err(if bits == 32 {
            "CIDR の長さは IPv4 で 0〜32"
        } else {
            "CIDR の長さは IPv6 で 0〜128"
        });
    }
    let host_bits = bits - len;
    let mask = if host_bits >= 128 {
        u128::MAX
    } else {
        (1u128 << host_bits) - 1
    };
    if value & mask != 0 {
        return Err(
            "CIDR のアドレスに、長さより後ろのビットが立っている (範囲の頭のアドレスで書く。sshd が起動しなくなる)",
        );
    }
    Ok((bits, value, len))
}

/// `[sshd]` の値 (公開鍵・AllowUsers のユーザー・入ってよい送り元・tailnet から開ける TCP のポート)。どれも書かなければ None
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SshdValues {
    keys: Option<Vec<String>>,
    allow_users: Option<Vec<String>>,
    allow_from: Option<Vec<String>>,
    tailnet_tcp_ports: Option<BTreeMap<u16, Vec<String>>>,
}

/// `[sshd.tailnetTcpPorts]` のキー (ポート) を読む: 頭に 0 を付けない 10 進の 1〜65535 で、22 でないもの (22 番は sshd のポートで、tailnet から
/// 届く形は拒否の規則が別に決めている)。誤りなら、そのわけ
fn tailnet_port_check(key: &str) -> Result<u16, &'static str> {
    let digits_ok = !key.is_empty()
        && key.len() <= 5
        && key.bytes().all(|b| b.is_ascii_digit())
        && !key.starts_with('0');
    let Some(port) = digits_ok.then(|| key.parse::<u16>().ok()).flatten() else {
        return Err("ポートは 1〜65535 の、頭に 0 を付けない 10 進の数で書く");
    };
    if port == 22 {
        return Err(
            "22 番は sshd のポートで、開けるポートには書けない (tailnet から 22 番に届く形は、sshd の拒否の規則と [sshd] allowFrom が決める)",
        );
    }
    Ok(port)
}

/// `[sshd.tailnetTcpPorts]` を読む (tailnet から開ける TCP のポートをキーに、そのポートに届いてよい送り元の list を値にした表)。書かなければ
/// None。空の表も None (開けるポートは無い)。送り元は 1 つ以上で、どれも `tailnet_sender_check` を通るもの。TOML は同じキーを 2 度書けないので、
/// 同じポートは 1 度だけ
fn parse_sshd_tailnet_tcp_ports(
    t: &toml::Table,
) -> Result<Option<BTreeMap<u16, Vec<String>>>, String> {
    let Some(v) = t.get("tailnetTcpPorts") else {
        return Ok(None);
    };
    let toml::Value::Table(ports) = v else {
        return Err(
            "[sshd.tailnetTcpPorts] は、ポートをキーに、送り元の配列を値にした表で書いてください ([sshd.tailnetTcpPorts] の下に 8443 = [\"100.64.0.10\"] のように)"
                .to_string(),
        );
    };
    let mut out = BTreeMap::new();
    for (key, value) in ports {
        let port = tailnet_port_check(key)
            .map_err(|why| format!("[sshd.tailnetTcpPorts] の {}: {why}", shorten_escaped(key)))?;
        let toml::Value::Array(items) = value else {
            return Err(format!(
                "[sshd.tailnetTcpPorts] の {port} は送り元の文字列の配列で書いてください (開けないなら、その行を消す)"
            ));
        };
        if items.is_empty() {
            return Err(format!(
                "[sshd.tailnetTcpPorts] の {port} の送り元が空です (開けないなら、その行を消す)"
            ));
        }
        let mut from = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let toml::Value::String(s) = item else {
                return Err(format!(
                    "[sshd.tailnetTcpPorts] の {port} の {} 番目が文字列ではありません",
                    i + 1
                ));
            };
            tailnet_sender_check(s).map_err(|why| {
                format!(
                    "[sshd.tailnetTcpPorts] の {port} の {} 番目: {why}: {}",
                    i + 1,
                    shorten_escaped(s)
                )
            })?;
            from.push(s.clone());
        }
        out.insert(port, from);
    }
    Ok((!out.is_empty()).then_some(out))
}

/// `[sshd]` の文字列の配列の欄を読む。書かなければ None。`check` は 1 つの値の検め (誤りなら、そのわけ)、`empty` は配列の形の誤りに添える
/// 0 のときの書き方
fn parse_sshd_list(
    t: &toml::Table,
    key: &str,
    empty: &str,
    check: impl Fn(&str) -> Result<(), String>,
) -> Result<Option<Vec<String>>, String> {
    let Some(v) = t.get(key) else {
        return Ok(None);
    };
    let toml::Value::Array(items) = v else {
        return Err(format!(
            "[sshd] の {key} は文字列の配列で書いてください ({empty})"
        ));
    };
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let toml::Value::String(s) = item else {
            return Err(format!(
                "[sshd] の {key} の {} 番目が文字列ではありません",
                i + 1
            ));
        };
        check(s).map_err(|why| format!("[sshd] の {key} の {} 番目: {why}", i + 1))?;
        out.push(s.clone());
    }
    Ok(Some(out))
}

/// `[sshd] authorizedKeys` を読む (公開鍵)。書かなければ None
fn parse_sshd_keys(t: &toml::Table) -> Result<Option<Vec<String>>, String> {
    let Some(keys) = t.get("authorizedKeys") else {
        return Ok(None);
    };
    let toml::Value::Array(items) = keys else {
        return Err(
            "[sshd] の authorizedKeys は文字列の配列で書いてください (鍵 0 本なら [])".to_string(),
        );
    };
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let toml::Value::String(line) = item else {
            return Err(format!(
                "[sshd] の authorizedKeys の {} 番目が文字列ではありません",
                i + 1
            ));
        };
        if line.contains(['\r', '\n']) {
            return Err(format!(
                "[sshd] の authorizedKeys の {} 番目が改行を含みます (1 つの文字列が authorized_keys の 1 行。鍵ごとに分けて書く)",
                i + 1
            ));
        }
        if !authorized_key_line_ok(line) {
            return Err(format!(
                "[sshd] の authorizedKeys の {} 番目を authorized_keys の行として読めません (鍵の種類と base64 が要る。# で始めない): {}",
                i + 1,
                shorten(line)
            ));
        }
        out.push(line.clone());
    }
    Ok(Some(out))
}

/// `[sshd]` を読む (公開鍵・AllowUsers のユーザー・入ってよい送り元・tailnet から開ける TCP のポート)。書けるのは authorizedKeys・allowUsers・
/// allowFrom・tailnetTcpPorts だけ。書かなければ None
fn parse_sshd(v: &toml::Value) -> Result<SshdValues, String> {
    let toml::Value::Table(t) = v else {
        return Err("sshd は [sshd] の表で書いてください".to_string());
    };
    let unknown: Vec<&str> = t
        .keys()
        .map(String::as_str)
        .filter(|k| {
            ![
                "authorizedKeys",
                "allowUsers",
                "allowFrom",
                "tailnetTcpPorts",
            ]
            .contains(k)
        })
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[sshd] に知らないキーがあります: {} (書けるのは authorizedKeys・allowUsers・allowFrom・tailnetTcpPorts)",
            unknown.join(", ")
        ));
    }
    let keys = parse_sshd_keys(t)?;
    let allow_users = parse_sshd_list(t, "allowUsers", "誰も入れないなら []", |name| {
        if sshd_user_ok(name) {
            Ok(())
        } else {
            Err(format!(
                "英小文字・数字で始まり英小文字・数字・. _ - だけの Windows のユーザー名で書いてください (Windows の sshd はログインの名前を小文字にして比べる): {}",
                shorten_escaped(name)
            ))
        }
    })?;
    let allow_from = parse_sshd_list(
        t,
        "allowFrom",
        "どこからも入れないなら []",
        |addr| sshd_from_check(addr).map_err(|why| format!("{why}: {}", shorten_escaped(addr))),
    )?;
    let tailnet_tcp_ports = parse_sshd_tailnet_tcp_ports(t)?;
    Ok(SshdValues {
        keys,
        allow_users,
        allow_from,
        tailnet_tcp_ports,
    })
}

/// 誤りの文に添える値で、改行などの制御文字を `\n` の字にしてから 40 字で切る (値の改行で誤りの文が割れないように)
fn shorten_escaped(s: &str) -> String {
    shorten(&s.escape_debug().to_string())
}

/// 誤りの文に添える値 (長ければ 40 字で切る)
fn shorten(s: &str) -> String {
    let mut it = s.chars();
    let head: String = it.by_ref().take(40).collect();
    if it.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// `[t3Code]` を読む (Claude の CLAUDE_CODE_ENTRYPOINT を空にするか)。書けるのは clearClaudeEntrypoint だけ
fn parse_t3_code(v: &toml::Value) -> Result<bool, String> {
    let toml::Value::Table(t) = v else {
        return Err("t3Code は [t3Code] の表で書いてください".to_string());
    };
    let unknown: Vec<&str> = t
        .keys()
        .map(String::as_str)
        .filter(|k| *k != "clearClaudeEntrypoint")
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[t3Code] に知らないキーがあります: {} (書けるのは clearClaudeEntrypoint だけ)",
            unknown.join(", ")
        ));
    }
    match t.get("clearClaudeEntrypoint") {
        None => Ok(false),
        Some(v) => v.as_bool().ok_or_else(|| {
            "[t3Code] の clearClaudeEntrypoint は true か false で書いてください".to_string()
        }),
    }
}

/// `[tailscale]` を読む (Tailscale の無人運転のポリシーを always にするか)。書けるのは unattended だけ
fn parse_tailscale(v: &toml::Value) -> Result<bool, String> {
    let toml::Value::Table(t) = v else {
        return Err("tailscale は [tailscale] の表で書いてください".to_string());
    };
    let unknown: Vec<&str> = t
        .keys()
        .map(String::as_str)
        .filter(|k| *k != "unattended")
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[tailscale] に知らないキーがあります: {} (書けるのは unattended だけ)",
            unknown.join(", ")
        ));
    }
    match t.get("unattended") {
        None => Ok(true),
        Some(v) => v.as_bool().ok_or_else(|| {
            "[tailscale] の unattended は true か false で書いてください".to_string()
        }),
    }
}

/// 電源とスクリーンセーバーの値 (`[power]`)。どれも電源につないだとき (AC) の値で、分 (0 は「しない」)。バッテリーのときの値には触らない
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PowerValues {
    /// 画面を消すまでの分 (`monitorOffMinutes`)
    pub monitor_off_minutes: u32,
    /// スリープするまでの分 (`sleepMinutes`)
    pub sleep_minutes: u32,
    /// 休止状態にするまでの分 (`hibernateMinutes`)
    pub hibernate_minutes: u32,
    /// スクリーンセーバーを使うか (`screenSaver`)。false はなしにする、true は dotfiles が触らない (Windows の設定で選ぶ)
    pub screen_saver: bool,
}

impl Default for PowerValues {
    /// 書かなければ、画面を消すのは 2 時間後・スリープは 5 時間後・休止状態にしない・スクリーンセーバーなし
    /// (Set-Power.ps1 の引数の既定と同じ)
    fn default() -> Self {
        PowerValues {
            monitor_off_minutes: 120,
            sleep_minutes: 300,
            hibernate_minutes: 0,
            screen_saver: false,
        }
    }
}

/// `[power]` の分の上限 (7 日)。powercfg は秒で持つので、桁あふれしない大きさに抑える
pub const POWER_MAX_MINUTES: u32 = 10080;

/// `[power]` を読む。書けるのは monitorOffMinutes・sleepMinutes・hibernateMinutes (0〜10080 の整数) と screenSaver (true か false) だけ。
/// 書かないキーは既定 (`PowerValues::default`)
fn parse_power(v: &toml::Value) -> Result<PowerValues, String> {
    let toml::Value::Table(t) = v else {
        return Err("power は [power] の表で書いてください".to_string());
    };
    const KEYS: [&str; 4] = [
        "monitorOffMinutes",
        "sleepMinutes",
        "hibernateMinutes",
        "screenSaver",
    ];
    let unknown: Vec<&str> = t
        .keys()
        .map(String::as_str)
        .filter(|k| !KEYS.contains(k))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[power] に知らないキーがあります: {} (書けるのは {})",
            unknown.join(", "),
            KEYS.join("・")
        ));
    }
    let mut p = PowerValues::default();
    let minutes = |key: &str, default: u32| -> Result<u32, String> {
        match t.get(key) {
            None => Ok(default),
            Some(toml::Value::Integer(n)) if (0..=i64::from(POWER_MAX_MINUTES)).contains(n) => {
                Ok(u32::try_from(*n).expect("範囲を確かめた"))
            }
            Some(_) => Err(format!(
                "[power] の {key} は 0〜{POWER_MAX_MINUTES} の整数 (分。0 はしない) で書いてください"
            )),
        }
    };
    p.monitor_off_minutes = minutes("monitorOffMinutes", p.monitor_off_minutes)?;
    p.sleep_minutes = minutes("sleepMinutes", p.sleep_minutes)?;
    p.hibernate_minutes = minutes("hibernateMinutes", p.hibernate_minutes)?;
    if let Some(v) = t.get("screenSaver") {
        p.screen_saver = v.as_bool().ok_or_else(|| {
            "[power] の screenSaver は true か false で書いてください (false はなしにする)"
                .to_string()
        })?;
    }
    Ok(p)
}

/// WSL に入れる distro と、登録する名前 (`[wsl]`)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WslValues {
    /// `wsl --install --distribution` に渡す名前 (`wsl --list --online` の名前。`distribution`)
    pub distribution: String,
    /// `wsl --install --name` に渡す、登録する名前 (`name`)
    pub name: String,
}

impl Default for WslValues {
    /// 書かなければ、新しい PC の手順の値 (Ubuntu-24.04 を u24 の名前で)
    fn default() -> Self {
        WslValues {
            distribution: "Ubuntu-24.04".to_string(),
            name: "u24".to_string(),
        }
    }
}

/// WSL の distro の名前に書ける字か (英数字と . _ - だけ。1〜64 字)。wsl.exe に渡すので、引用の要る字を入れない
pub fn wsl_name_ok(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// `[wsl]` を読む。書けるのは distribution・name (英数字と . _ - の 1〜64 字) だけ。書かないキーは既定 (`WslValues::default`)
fn parse_wsl(v: &toml::Value) -> Result<WslValues, String> {
    let toml::Value::Table(t) = v else {
        return Err("wsl は [wsl] の表で書いてください".to_string());
    };
    let unknown: Vec<&str> = t
        .keys()
        .map(String::as_str)
        .filter(|k| !["distribution", "name"].contains(k))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[wsl] に知らないキーがあります: {} (書けるのは distribution・name)",
            unknown.join(", ")
        ));
    }
    let mut w = WslValues::default();
    for (key, slot) in [("distribution", &mut w.distribution), ("name", &mut w.name)] {
        match t.get(key) {
            None => {}
            Some(toml::Value::String(s)) if wsl_name_ok(s) => *slot = s.clone(),
            Some(_) => {
                return Err(format!(
                    "[wsl] の {key} は英数字と . _ - だけの 1〜64 字の文字列で書いてください"
                ));
            }
        }
    }
    Ok(w)
}

/// `pjp mq` が自動で起こす release 専用ワーカーの、この PC だけの値 (`[mq.worker]`。Nix の `dotfiles.mq.worker` と同じ名前と形)。強さは、
/// 書かない・`level`・`model` と `effort` の両方のどれか
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MqWorker {
    pub cli: String,
    /// claude で起こすときのアカウント (`default` は素の claude)
    pub account: Option<String>,
    pub level: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
}

// dotfiles-ref.LINT.IfChange(mq-worker-cli)
/// `[mq.worker]` の cli に書ける値 (`pjp mq` が読める値と同じ)
pub const MQ_WORKER_CLIS: [&str; 3] = ["claude", "agy", "codex"];
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/src/model.rs:mq-worker-cli, nix/home/options.nix:mq-worker-cli)
// dotfiles-ref.LINT.IfChange(mq-worker-effort)
/// `[mq.worker]` の effort に書ける値 (`pjp mq` が読める値と同じ)
pub const MQ_WORKER_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-mq/src/model.rs:mq-worker-effort, nix/home/options.nix:mq-worker-effort)

// dotfiles-ref.LINT.IfChange(agent-level-names)
/// `[mq.worker]` の level に書ける値 (`pjp mq` が読める値と同じ)
pub const AGENT_LEVELS: [&str; 4] = ["L1", "L2", "L3", "L4"];
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-core/src/agent_level.rs:agent-level-names, nix/home/options.nix:agent-level-names)

/// `[mq.worker]` の model に書ける字か。`pjp mq` の読み方 (空・- で始まる・空白・制御文字は不可) に、TOML の字の囲みを壊す `"` と `\` を足して断る
fn mq_model_ok(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\\'))
}

/// `[mq.worker]` の account に書ける字か。`pjp mq` と同じ決まり (claude-account の名前か `default`)。コマンドの名前 (`claude-work`) は、
/// `~/.claude-claude-work` を指すことになるので断る
fn mq_account_ok(s: &str) -> bool {
    claude_token_name_ok(s) && !s.starts_with("claude-")
}

impl MqWorker {
    /// `mq.host.toml` の中身。見本 `sample` (dotfiles の clone の `steps::mq_config::HOST_SAMPLE_REL`) の値の行だけを、この値の行に替える
    /// (nix/lib/mq-worker.nix の hostToml と同じ作り方)。
    pub fn host_toml(&self, sample: &str) -> String {
        let sample = sample.replace("\r\n", "\n");
        let top = sample.split_inclusive("[release.worker]\n").next();
        let values = [
            ("cli", Some(&self.cli)),
            ("account", self.account.as_ref()),
            ("level", self.level.as_ref()),
            ("model", self.model.as_ref()),
            ("effort", self.effort.as_ref()),
        ];
        let line = |(k, v): (&str, Option<&String>)| Some(format!("{k} = \"{}\"\n", v?));
        let values: String = values.into_iter().filter_map(line).collect();
        format!("{}{values}", top.unwrap_or_default())
    }
}

/// `[mq]` を読む。書けるのは `[mq.worker]` だけで、書かなければ None (共通の設定に従う)。書くなら cli が要り、強さは [`MqWorker`] の形のどれか
fn parse_mq(v: &toml::Value) -> Result<Option<MqWorker>, String> {
    let shape = || "mq は [mq.worker] の表で書いてください".to_string();
    let only = |t: &toml::Table, at: &str, keys: &[&str]| {
        let unknown: Vec<&str> = t
            .keys()
            .map(String::as_str)
            .filter(|k| !keys.contains(k))
            .collect();
        if unknown.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "{at} に知らないキーがあります: {} (書けるのは {})",
                shown_keys(&unknown),
                keys.join("・")
            ))
        }
    };
    let mq = v.as_table().ok_or_else(shape)?;
    only(mq, "[mq]", &["worker"])?;
    let Some(w) = mq.get("worker") else {
        return Ok(None);
    };
    let w = w.as_table().ok_or_else(shape)?;
    only(
        w,
        "[mq.worker]",
        &["cli", "account", "level", "model", "effort"],
    )?;
    let text = |key: &str, ok: &dyn Fn(&str) -> bool, rule: &str| match w.get(key) {
        None => Ok(None),
        Some(toml::Value::String(s)) if ok(s) => Ok(Some(s.clone())),
        Some(_) => Err(format!("[mq.worker] の {key} は {rule}で書いてください")),
    };
    let one_of = |key: &str, names: &[&str]| {
        let rule = format!("{} のどれか", names.join("・"));
        text(key, &|s| names.contains(&s), &rule)
    };
    let cli = one_of("cli", &MQ_WORKER_CLIS)?;
    let account = text(
        "account",
        &mq_account_ok,
        "default (素の claude) か、アカウントの名前 (英小文字か数字で始め、英小文字・数字・- と _ だけで 32 字まで。claude-work なら work) ",
    )?;
    let level = one_of("level", &AGENT_LEVELS)?;
    let model = text(
        "model",
        &mq_model_ok,
        "空でなく、- で始まらず、空白・制御文字・\"・\\ を含まない文字列",
    )?;
    let effort = one_of("effort", &MQ_WORKER_EFFORTS)?;
    let beside = match (&level, &model, &effort) {
        (Some(_), Some(_), _) => Some("model"),
        (Some(_), None, Some(_)) => Some("effort"),
        _ => None,
    };
    if let Some(other) = beside {
        return Err(format!(
            "[mq.worker] の level と {other} は一緒に書けません (level は、対応表から model と effort の両方を引く)"
        ));
    }
    if model.is_some() != effort.is_some() {
        let missing = if model.is_some() { "effort" } else { "model" };
        return Err(format!(
            "[mq.worker] に {missing} がありません (model と effort は、2 つとも書くか、2 つとも書かない)"
        ));
    }
    Ok(Some(MqWorker {
        cli: cli.ok_or("[mq.worker] に cli がありません")?,
        account,
        level,
        model,
        effort,
    }))
}

/// `[ccPages]` を読む。書けるのは port (1〜65535 の整数) だけ。書かなければ None (cc-pages の既定の 7777)。0 は通さない (cc-pages は空いている
/// port を選び、返すリンクが合わなくなる。Nix の `dotfiles.ccPages.port` の型 `ints.between 1 65535` と同じ)
fn parse_cc_pages(v: &toml::Value) -> Result<Option<u16>, String> {
    let toml::Value::Table(t) = v else {
        return Err("ccPages は [ccPages] の表で書いてください".to_string());
    };
    let unknown: Vec<&str> = t
        .keys()
        .map(String::as_str)
        .filter(|k| *k != "port")
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[ccPages] に知らないキーがあります: {} (書けるのは port だけ)",
            unknown.join(", ")
        ));
    }
    match t.get("port") {
        None => Ok(None),
        Some(toml::Value::Integer(n)) if (1..=65535).contains(n) => {
            Ok(Some(u16::try_from(*n).expect("範囲を確かめた")))
        }
        Some(_) => Err("[ccPages] の port は 1〜65535 の整数で書いてください".to_string()),
    }
}

/// hc の core (herdr-core) の起こし方 (`[herdr]`)。道具の switch にしないのは、グループ all・almost の PC で勝手に on にならないように
/// (書かなければ、どのグループでも false)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HerdrValues {
    /// ログオンのときに core を起こすか (`coreAtLogon`)
    pub core_at_logon: bool,
    /// SSH の会話からは core を起こせないようにするか (`denySshCoreStart`)
    pub deny_ssh_core_start: bool,
}

// dotfiles-ref.LINT.IfChange(herdr-keys)
/// `[herdr]` に書けるキー (ログオンのときに hc の core を起こすか・SSH の会話からは起こせないようにするか)
const CORE_AT_LOGON: &str = "coreAtLogon";
const DENY_SSH_CORE_START: &str = "denySshCoreStart";
// dotfiles-ref.LINT.ThenChange(nix/lib/host-summary/default.nix:herdr-keys)

/// `[herdr]` を読む。書けるのは [`CORE_AT_LOGON`]・[`DENY_SSH_CORE_START`] だけ。書かないキーは false
fn parse_herdr(v: &toml::Value) -> Result<HerdrValues, String> {
    let toml::Value::Table(t) = v else {
        return Err("herdr は [herdr] の表で書いてください".to_string());
    };
    let unknown: Vec<&str> = t
        .keys()
        .map(String::as_str)
        .filter(|k| ![CORE_AT_LOGON, DENY_SSH_CORE_START].contains(k))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "[herdr] に知らないキーがあります: {} (書けるのは {CORE_AT_LOGON}・{DENY_SSH_CORE_START} だけ)",
            unknown.join(", ")
        ));
    }
    let flag = |key: &str| match t.get(key) {
        None => Ok(false),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("[herdr] の {key} は true か false で書いてください")),
    };
    Ok(HerdrValues {
        core_at_logon: flag(CORE_AT_LOGON)?,
        deny_ssh_core_start: flag(DENY_SSH_CORE_START)?,
    })
}

/// ホストの値の既定の置き場所: dotfiles-private の clone の `win/hosts/<user>@<pc>.toml`。dotfiles-private は dotfiles の clone の隣、
/// 無ければ bootstrap の置き場 (`%USERPROFILE%\ghq\github.com\pollenjp\dotfiles-private`) で探す (`context::clone_dir`)。
pub fn default_path(repo: &Path, user_profile: Option<&Path>, user: &str, pc: &str) -> PathBuf {
    crate::context::clone_dir(repo, user_profile, "dotfiles-private")
        .join("win")
        .join("hosts")
        .join(format!("{user}@{pc}.toml"))
}

/// 手元のホストの値の置き場所: `%USERPROFILE%\.config\dotfiles\host.toml` (gh にログインできない PC で、bootstrap が雛形
/// `win/templates/host.minimum.toml` を写す所)。
pub fn local_path(user_profile: &Path) -> PathBuf {
    crate::context::join_segments(user_profile, ".config/dotfiles/host.toml")
}

/// `--host-file` が無いときのホストの値: 手元 (`local`) → dotfiles-private (`private`) の順に引く。両方あれば手元のものを読み、
/// `Source::Both` にする (check は ⚠、apply は止める)。どちらも無ければ `Source::Missing` に 2 つの場所を並べる。
pub fn resolve(local: &Path, private: &Path, groups: Groups) -> Result<HostValues, String> {
    resolve_with_version(local, private, groups, None)
}

/// 現在の dotfiles の版 (`current_version`) を渡して `resolve` する (`[runner] min_version` を未知キー検査より先に検証する)。
pub fn resolve_with_version(
    local: &Path,
    private: &Path,
    groups: Groups,
    current_version: Option<&str>,
) -> Result<HostValues, String> {
    match (local.exists(), private.exists()) {
        (true, true) => {
            let mut h = load_with_version(local, groups, current_version)?;
            h.source = Source::Both {
                used: local.to_path_buf(),
                other: private.to_path_buf(),
            };
            Ok(h)
        }
        (true, false) => load_with_version(local, groups, current_version),
        (false, true) => load_with_version(private, groups, current_version),
        (false, false) => Ok(HostValues::missing_at(
            vec![local.to_path_buf(), private.to_path_buf()],
            groups,
        )),
    }
}

/// ホストの値を読む。ファイルが無ければ `Source::Missing` の値 (誤りではない)。読めない・誤りがあれば文を返す。
pub fn load(path: &Path, groups: Groups) -> Result<HostValues, String> {
    load_with_version(path, groups, None)
}

/// 現在の dotfiles の版 (`current_version`) を渡して `load` する (`[runner] min_version` を未知キー検査より先に検証する)。
pub fn load_with_version(
    path: &Path,
    groups: Groups,
    current_version: Option<&str>,
) -> Result<HostValues, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse_with_version(&text, path, groups, current_version),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HostValues::missing(path, groups)),
        Err(e) => Err(format!("{}: 読めません ({e})", path.display())),
    }
}

/// 知らないキーを文に出す形。名前らしいキー (英字で始まり、英数字・`-`・`_` だけで 32 字まで。`sk-` で始まらない) はそのまま並べ、ほかの
/// キー (token の値を貼ってしまったものかもしれない) は字を出さずに数だけを足す (dotfiles-private の docs/adr/123_claude_token_watch_*)
fn shown_keys(keys: &[&str]) -> String {
    let plain = |k: &str| {
        let mut cs = k.chars();
        cs.next().is_some_and(|c| c.is_ascii_alphabetic())
            && cs.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            && k.len() <= 32
            && !k.starts_with("sk-")
    };
    let mut shown: Vec<String> = keys
        .iter()
        .filter(|k| plain(k))
        .map(|k| k.to_string())
        .collect();
    let hidden = keys.iter().filter(|k| !plain(k)).count();
    if hidden > 0 {
        shown.push(format!("ほか {hidden} 個 (書いた字は出しません)"));
    }
    shown.join(", ")
}

/// TOML の構文の誤りの文。行と桁と誤りのわけだけを出し、toml の文が添える行の写しは出さない (宣言に token の値を引用符なしで貼ったときに、
/// その行を端末やログへ出さない。dotfiles-private の docs/adr/123_claude_token_watch_*)。わけに、その行の字 (10 字以上のつながり) の写しが
/// 入っていれば、わけも出さない
fn toml_error(text: &str, e: &toml::de::Error) -> String {
    let at = e
        .span()
        .and_then(|span| text.get(..span.start))
        .map(|before| {
            let line = before.matches('\n').count() + 1;
            let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
            (line, col)
        });
    let line_text = at
        .and_then(|(line, _)| text.split('\n').nth(line - 1))
        .unwrap_or("");
    let message = e.message().trim();
    let copies_line = line_text
        .split(|c: char| c.is_whitespace() || c == '=' || c == '"' || c == '\'')
        .any(|w| w.chars().count() >= 10 && message.contains(w));
    let why = if message.is_empty() || copies_line {
        "書いた字は出しません".to_string()
    } else {
        format!("{}。書いた字は出しません", message.replace('\n', " "))
    };
    match at {
        Some((line, col)) => format!("TOML として読めません ({line} 行目 {col} 桁: {why})"),
        None => format!("TOML として読めません ({why})"),
    }
}

/// ホストの値の文を読む (`load` の中身)。
pub fn parse(text: &str, path: &Path, groups: Groups) -> Result<HostValues, String> {
    parse_with_version(text, path, groups, None)
}

/// 現在の dotfiles の版 (`current_version`) を渡してホストの値の文を読む。
/// `[runner] min_version` は未知のトップレベルキーや `[tools]` / `[runner]` 内の未知キーを弾く検査より **先に** 評価し、
/// 現在の clone が要求版未満なら更新コマンド (`dotfiles --self-update apply`) を案内して止める。
pub fn parse_with_version(
    text: &str,
    path: &Path,
    groups: Groups,
    current_version: Option<&str>,
) -> Result<HostValues, String> {
    let fail = |msg: String| format!("{}: {msg}", path.display());
    let t: toml::Table = text.parse().map_err(|e| fail(toml_error(text, &e)))?;

    // 未知キー検査より先に [runner] min_version を検査する
    let min_version = match t.get("runner") {
        Some(toml::Value::Table(r)) => match r.get("min_version") {
            None => None,
            Some(toml::Value::String(v)) => {
                let Some(req) = crate::build_info::parse_semver(v) else {
                    return Err(fail(format!(
                        "[runner] の min_version は SemVer (MAJOR.MINOR.PATCH) で書いてください: {v}"
                    )));
                };
                if let Some(cur_str) = current_version
                    && let Some(cur) = crate::build_info::parse_semver(cur_str)
                    && cur < req
                {
                    return Err(fail(format!(
                        "このホスト定義には dotfiles v{v} 以上が必要です (現在の clone は v{cur_str})。dotfiles --self-update apply を実行してください"
                    )));
                }
                Some(v.clone())
            }
            Some(_) => {
                return Err(fail(
                    "[runner] の min_version は文字列 (例: \"1.0.0\") で書いてください".to_string(),
                ));
            }
        },
        _ => None,
    };

    let unknown: Vec<&str> = t
        .keys()
        .map(String::as_str)
        .filter(|k| {
            ![
                "group",
                "tools",
                "runner",
                "opReason",
                "linkPicker",
                "pjpd",
                "sshd",
                "t3Code",
                "tailscale",
                "power",
                "wsl",
                "ccPages",
                "herdr",
                "mq",
                "notion",
                "claude",
                "agents",
                "github",
            ]
            .contains(k)
        })
        .collect();
    if !unknown.is_empty() {
        return Err(fail(format!(
            "知らないキーがあります: {} (書けるのは group・[tools]・[runner]・[opReason]・[linkPicker]・[pjpd]・[sshd]・[t3Code]・[tailscale]・[power]・[wsl]・[ccPages]・[herdr]・[mq.worker]・[notion]・[claude.tokens]・[agents]・[github.tokens])",
            shown_keys(&unknown)
        )));
    }
    let group = match t.get("group") {
        None => groups.default.clone(),
        Some(toml::Value::String(g)) if groups.tools(g).is_some() => g.clone(),
        Some(toml::Value::String(g)) if REMOVED_GROUPS.contains(&g.as_str()) => {
            return Err(fail(format!(
                "group = \"{g}\" は、もう使えません。設定グループは {} の 3 つ (道具の集合) になりました (dotfiles-private の ADR 109・168)。group = \"minimum\" にして、使う道具を [tools] に書いてください (前の {g} と同じ道具にする書き方は dotfiles の win/README.md の「ホストの値」)",
                groups.names().join("・")
            )));
        }
        Some(v) => {
            // toml の Value は display の feature が無いと Display を持たない
            let shown = match v {
                toml::Value::String(s) => s.clone(),
                other => format!("{other:?}"),
            };
            return Err(fail(format!(
                "group は {} のどれかで書いてください: {shown}",
                groups.names().join("・")
            )));
        }
    };
    let mut retired = Vec::new();
    let mut overrides = BTreeMap::new();
    match t.get("tools") {
        None => {}
        Some(toml::Value::Table(tools)) => {
            // 後方互換: claudePrivateSkills は privateSkills の旧名エイリアスとして受理する
            let mut private_skills_new: Option<bool> = None;
            let mut private_skills_old: Option<bool> = None;
            for (k, v) in tools {
                // dotfiles-ref.LINT.IfChange(retired-tool-keys)
                // windowsVsCode はやめた設定 (Visual Studio Code は OpenTofu の module "vscode" 専用に移行)。
                // 値によらず止めずに読み、消すように知らせる
                if k == "windowsVsCode" {
                    let no_effect = if v.as_bool().is_some() {
                        ""
                    } else {
                        "。書いた値は効かない"
                    };
                    retired.push(format!(
                        "[tools] windowsVsCode はやめた設定です (Visual Studio Code は OpenTofu の module \"vscode\" 専用に移行{no_effect})。{} の [tools] から windowsVsCode の行を消してください",
                        path.display()
                    ));
                    continue;
                }
                // dotfiles-ref.LINT.ThenChange(nix/lib/host-summary/default.nix:retired-tool-keys)
                let is_legacy_private_skills = k == "claudePrivateSkills";
                if !is_legacy_private_skills && !groups.knows_tool(k) {
                    return Err(fail(format!(
                        "[tools] に知らない道具があります: {k} (書けるのは win/runner/groups.json の tools の名前)"
                    )));
                }
                let Some(b) = v.as_bool() else {
                    return Err(fail(format!(
                        "[tools] の {k} は true か false で書いてください"
                    )));
                };
                if k == "privateSkills" {
                    private_skills_new = Some(b);
                    overrides.insert("privateSkills".to_string(), b);
                } else if is_legacy_private_skills {
                    private_skills_old = Some(b);
                } else {
                    overrides.insert(k.clone(), b);
                }
            }
            match (private_skills_new, private_skills_old) {
                (Some(a), Some(b)) if a != b => {
                    return Err(fail(format!(
                        "[tools] に privateSkills ({a}) と旧名 claudePrivateSkills ({b}) の両方が異なる値で書かれています。正本の privateSkills のみに統一してください"
                    )));
                }
                (None, Some(b)) => {
                    overrides.insert("privateSkills".to_string(), b);
                }
                _ => {}
            }
        }
        Some(_) => return Err(fail("tools は [tools] の表で書いてください".to_string())),
    }
    match t.get("runner") {
        None => {}
        Some(toml::Value::Table(r)) => {
            let unknown: Vec<&str> = r
                .keys()
                .map(String::as_str)
                .filter(|k| !["enable", "min_version"].contains(k))
                .collect();
            if !unknown.is_empty() {
                return Err(fail(format!(
                    "[runner] に知らないキーがあります: {} (書けるのは min_version)",
                    unknown.join(", ")
                )));
            }
            // enable はやめた設定 (runner がいつも Windows の手順を全部揃える)。値によらず止めずに読み、消すように知らせる
            if let Some(v) = r.get("enable") {
                let no_effect = match v.as_bool() {
                    Some(true) => "",
                    Some(false) => "。false はもう効かない",
                    None => "。書いた値は効かない",
                };
                retired.push(format!(
                    "[runner] enable はやめた設定です (runner がいつも Windows の手順を全部揃える{no_effect})。{} の [runner] から enable の行を消してください",
                    path.display()
                ));
            }
        }
        Some(_) => return Err(fail("runner は [runner] の表で書いてください".to_string())),
    }
    let op_reason = match t.get("opReason") {
        None => OpReasonValues::default(),
        Some(v) => parse_op_reason(v).map_err(fail)?,
    };
    let link_picker = match t.get("linkPicker") {
        None => LinkPickerValues::default(),
        Some(v) => parse_link_picker(v).map_err(fail)?,
    };
    let pjpd = match t.get("pjpd") {
        None => PjpdValues::default(),
        Some(v) => parse_pjpd(v).map_err(fail)?,
    };
    let sshd = match t.get("sshd") {
        None => SshdValues::default(),
        Some(v) => parse_sshd(v).map_err(fail)?,
    };
    let t3_clear_claude_entrypoint = match t.get("t3Code") {
        None => false,
        Some(v) => parse_t3_code(v).map_err(fail)?,
    };
    let tailscale_unattended = match t.get("tailscale") {
        None => true,
        Some(v) => parse_tailscale(v).map_err(fail)?,
    };
    let power = match t.get("power") {
        None => PowerValues::default(),
        Some(v) => parse_power(v).map_err(fail)?,
    };
    let wsl = match t.get("wsl") {
        None => WslValues::default(),
        Some(v) => parse_wsl(v).map_err(fail)?,
    };
    let cc_pages_port = match t.get("ccPages") {
        None => None,
        Some(v) => parse_cc_pages(v).map_err(fail)?,
    };
    let herdr = match t.get("herdr") {
        None => HerdrValues::default(),
        Some(v) => parse_herdr(v).map_err(fail)?,
    };
    let mq_worker = match t.get("mq") {
        None => None,
        Some(v) => parse_mq(v).map_err(fail)?,
    };
    let top_notion = match t.get("notion") {
        None => None,
        Some(v) => Some(parse_notion(v, "notion").map_err(fail)?),
    };
    let (claude_notion, claude_tokens) = match t.get("claude") {
        None => (None, BTreeMap::new()),
        Some(v) => parse_claude(v).map_err(fail)?,
    };
    if top_notion.is_some() && claude_notion.is_some() {
        return Err(fail(
            "[notion] と旧名 [claude.notion] の両方が書かれています。正本の [notion] のみに統一してください"
                .to_string(),
        ));
    }
    let notion = top_notion.or(claude_notion).unwrap_or_default();
    let agents = match t.get("agents") {
        None => AgentsValues::default(),
        Some(v) => parse_agents(v).map_err(fail)?,
    };
    let github_tokens = match t.get("github") {
        None => BTreeMap::new(),
        Some(v) => parse_github(v).map_err(fail)?,
    };
    let h = HostValues {
        group,
        overrides,
        min_version,
        retired,
        op_reason,
        link_picker,
        pjpd,
        sshd_keys: sshd.keys,
        sshd_allow_users: sshd.allow_users,
        sshd_allow_from: sshd.allow_from,
        sshd_tailnet_tcp_ports: sshd.tailnet_tcp_ports,
        t3_clear_claude_entrypoint,
        tailscale_unattended,
        power,
        wsl,
        cc_pages_port,
        herdr,
        mq_worker,
        notion,
        claude_tokens,
        pr_assignee: agents.pr_assignee,
        git_via_gh_override: agents.git_via_gh,
        github_tokens,
        source: Source::File(path.to_path_buf()),
        groups,
    };
    let errors = requires_errors(&h);
    if !errors.is_empty() {
        return Err(errors.into_iter().map(fail).collect::<Vec<_>>().join("\n"));
    }
    Ok(h)
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 埋めた groups.json が読め、グループは minimum・almost・all の 3 つ。runner が読む道具は、minimum では全部 off、almost は windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval だけ off でほかは on、all では全部 on
    //! - group を書かなければ minimum、上書きはグループの既定より先に効く
    //! - [runner] enable と [tools] windowsVsCode はやめた設定: 値によらず読めて、知らせ (retired) を 1 つ足す。[runner] の min_version は今までどおり、知らないキーは誤り
    //! - 前のグループの名前 (personal・company・client) は、書き直し方 (group = "minimum" と [tools]) を案内して止まる
    //! - 知らないキー・グループ・道具と、bool でない値は誤り。ファイルが無いのは誤りでなく「無い」
    //! - op-reason の SSH の中継 (道具の switch opReasonSshRelay。minimum では既定で off、all では on) は、on なら [opReason] sshRelayMode のモード
    //!   (書かなければ per-call)、off か 1Password (onePassword) が off なら無し。sshRelayMode の知らない値・[opReason] の知らないキーは誤り
    //! - link-picker の [linkPicker] は、installMethod (msi・zip。書かなければ msi) と、MSI の任意の部品 desktopShortcut・userPath (書かなければ
    //!   false)。知らない値・キー・bool でない値と、zip で desktopShortcut・userPath を true にしたもの (zip の install はどちらも置かない) は誤り
    //! - sshd の公開鍵 ([sshd] authorizedKeys) は、書かなければ None (null)、[] は鍵 0 本、list はその行のまま。改行を含む値・
    //!   authorized_keys の行として読めない値 (鍵の種類か base64 が無い・# で始まる)・文字列でない値・[sshd] の知らないキーは誤り
    //! - sshd の AllowUsers のユーザーと入ってよい送り元 ([sshd] allowUsers・allowFrom) も、書かなければ None (null)、[] は 0、list はその値の
    //!   まま。ユーザー名は英小文字・数字・. _ - だけ (Install-Sshd.ps1 の Test-SshdUserName と同じ)。送り元は IPv4・IPv6 のアドレスか CIDR だけ
    //!   (IPv4 の組と CIDR の長さは頭に 0 を付けない・長さは 32 と 128 まで・CIDR のアドレスは範囲の頭。Install-Sshd.ps1 の
    //!   Test-SshdFromAddress と同じ例で確かめる)。! * , と空白・末尾や頭の改行・ゾーン・名前は誤り (誤りの文の値は改行を \n の字にする)。
    //!   配列でない値・文字列でない値は誤り
    //! - tailnet から開ける TCP のポート ([sshd.tailnetTcpPorts]) は、書かなければ None (空の表も)、ポートの小さい順に送り元の list のまま。
    //!   ポートは頭に 0 を付けない 10 進の 1〜65535 で 22 でないもの、送り元は 1 つ以上で、tailnet (100.64.0.0/10・fd7a:115c:a1e0::/48) の中の
    //!   アドレスか CIDR だけ (例は Install-Sshd.Tests.ps1 と同じ見本 win/openssh/fixtures/tailnet-senders.json を読む)。表でない値・空の list・
    //!   文字列でない値は誤り
    //! - hc の core の起こし方 ([herdr] の coreAtLogon・denySshCoreStart) は、別々に書け、どのグループでも、書かなければ false。windowsHerdr が off の
    //!   ホストで true は誤り。知らないキー・bool でない値も誤り
    //! - pjp mq のワーカーの値 ([mq.worker]) は、書かなければ None、書くなら cli が要り、強さは、書かない・level・model と effort の両方のどれか。
    //!   mq.host.toml の中身は、見本 (pjp-mq の assets/host-mq.toml) の値の行だけを替えたもの。ほかの組・知らないキー・知らない CLI とレベルと
    //!   effort・使えない字の model は誤り
    //! - Notion の API キーの宣言 ([claude.notion.tokens.<名前>] の kind・item) から、notion-tokens.json の中身 (Linux の nix/lib/notion-tokens.nix の
    //!   stateText と同じ 1 行の JSON。名前の順・キーの順、item は書かなければ null、var は名前を大文字にし - を _ にして頭に PJP_NOTION_TOKEN_)
    //!   を作る。宣言が無くても {"tokens":{}}。表を入れ子に書いても inline table で書いても同じ。claude-notion.json には入れない
    //! - 宣言の誤り (tokens・名前ごとの値が表でない・名前の形・知らないキー・kind が無い・2 つの外・item が欄まで書いた op:// の参照でない・同じ
    //!   変数になる 2 つの名前) は止める。止める文に item と kind の字を出さない (値を書いてしまったときに端末やログへ出ないように)
    //! - claude の token の置き場の宣言 ([claude.tokens.<名前>] の label・item) から、claude-tokens.json の中身 (Linux の nix/lib/claude-tokens.nix
    //!   の stateText と同じ 1 行の JSON。名前の順・キーの順、label は書かなければアカウントの名前、item は書かなければ null) を作る。宣言が無くても
    //!   {"accounts":{}}。inline table で書いても同じ。[claude.notion] と一緒に書いても互いに混ざらない
    //! - その宣言の誤り (tokens・名前ごとの値が表でない・名前の形 (大文字・- で始まる・空白・33 字・sk-ant- で始まる・account・selector)・素の
    //!   claude の default (Windows の素の claude は token を読まない)・知らないキー・label の形・item の形) は止める。止める文に、規則に合わない
    //!   名前・label・item・知らないキーの字を出さない (名前は数だけ)

    use super::*;
    use crate::testutil::TempDir;

    fn groups() -> Groups {
        Groups::embedded().unwrap()
    }

    fn host(text: &str) -> Result<HostValues, String> {
        parse(text, Path::new("h.toml"), groups())
    }

    /// runner が手順の gate で読む道具 (Nix の lib/groups.nix の runnerTools と同じ。最後の pjpPrivateRepos・windowsGh は runner だけが読む道具)
    const RUNNER_TOOLS: [&str; 53] = [
        "windowsClaudeCode",
        "windowsHerdr",
        "windowsT3Code",
        "privateSkills",
        "herdrHub",
        "windowsClaudeAccounts",
        "windowsClaudeDesktop",
        "devTracker",
        "onePassword",
        "opReasonSshRelay",
        "windowsNtn",
        "windowsGlab",
        "windowsAwsCli",
        "windowsGcloud",
        "windowsMupdf",
        "windowsCodex",
        "windowsAgy",
        "windowsOpenssh",
        "windowsTailscale",
        "windowsSshd",
        "windowsTypeClipboard",
        "windowsAskReason",
        "windowsLinkPicker",
        "windowsCcPages",
        "windowsThorium",
        "windowsOrca",
        "windowsChrome",
        "windowsOnePassword",
        "gitIdentity",
        "windowsEverything",
        "windowsSevenZip",
        "windowsNotionApp",
        "windowsDiscord",
        "windowsObsStudio",
        "windowsSlack",
        "windowsFirefox",
        "windowsScreenToGif",
        "windowsVoicemeeter",
        "windowsRufus",
        "windowsTreeSize",
        "windowsLine",
        "windowsGoogleDrive",
        "windowsGeminiDesktop",
        "windowsPower",
        "windowsGoogleImeOnly",
        "windowsUtf8Locale",
        "windowsOneDriveRemoval",
        "windowsWsl",
        "windowsPrivacy",
        "windowsCuaDriver",
        "windowsPjpd",
        "pjpPrivateRepos",
        "windowsGh",
    ];

    #[test]
    fn embedded_groups_are_sets() {
        let g = groups();
        assert_eq!(g.default, "minimum");
        assert_eq!(g.names(), vec!["all", "almost", "minimum"]);
        let tool =
            |group: &str, key: &str| host(&format!("group = \"{group}\"")).unwrap().tool(key);
        // グループは道具の集合: runner が読む道具は minimum に入らず (使うホストが [tools] に書く。Windows の Chrome (windowsChrome) も)、
        // almost には windowsClaudeDesktop・windowsCuaDriver・windowsOneDriveRemoval を除く全部が入り、all には全部入る
        for key in RUNNER_TOOLS {
            assert!(!tool("minimum", key), "{key}");
            if matches!(
                key,
                "windowsClaudeDesktop" | "windowsCuaDriver" | "windowsOneDriveRemoval"
            ) {
                assert!(!tool("almost", key), "{key}");
            } else {
                assert!(tool("almost", key), "{key}");
            }
            assert!(tool("all", key), "{key}");
        }
    }

    #[test]
    fn old_group_names_are_rejected_with_a_guide() {
        for old in ["personal", "company", "client"] {
            let e = host(&format!("group = \"{old}\"\n")).unwrap_err();
            assert!(e.starts_with("h.toml: "), "{e}");
            assert!(
                e.contains(&format!("group = \"{old}\" は、もう使えません")),
                "{e}"
            );
            assert!(
                e.contains("group = \"minimum\" にして、使う道具を [tools] に書いてください"),
                "{e}"
            );
            assert!(e.contains("ADR 109"), "{e}");
        }
    }

    #[test]
    fn t3_code_is_a_known_tool_and_the_entrypoint_value_defaults_to_false() {
        let h = host("[tools]\nwindowsT3Code = true\n[t3Code]\nclearClaudeEntrypoint = true\n")
            .unwrap();
        assert!(h.tool("windowsT3Code"));
        assert_eq!(h.tool_origin("windowsT3Code"), "ホストの値");
        assert!(h.t3_clear_claude_entrypoint);
        let h = host("").unwrap();
        assert!(!h.tool("windowsT3Code"));
        assert!(!h.t3_clear_claude_entrypoint);
        assert!(!HostValues::missing(Path::new("h.toml"), groups()).t3_clear_claude_entrypoint);
        assert!(!host("[t3Code]\n").unwrap().t3_clear_claude_entrypoint);
        let e = host("[t3Code]\nclearClaudeEntrypoint = \"yes\"\n").unwrap_err();
        assert!(e.contains("true か false"), "{e}");
        let e = host("[t3Code]\nentrypoint = true\n").unwrap_err();
        assert!(
            e.contains("[t3Code] に知らないキーがあります: entrypoint"),
            "{e}"
        );
        let e = host("t3Code = true\n").unwrap_err();
        assert!(e.contains("[t3Code] の表"), "{e}");
    }

    /// [tailscale] unattended は既定 true (opt-out): 未指定でも true で、unattended = false を明示したときだけ false になる
    #[test]
    fn tailscale_unattended_defaults_to_true_and_allows_opt_out() {
        let h = host("[tools]\nwindowsTailscale = true\n[tailscale]\nunattended = true\n").unwrap();
        assert!(h.tool("windowsTailscale"));
        assert!(h.tailscale_unattended);
        assert!(host("").unwrap().tailscale_unattended);
        assert!(host("[tailscale]\n").unwrap().tailscale_unattended);
        assert!(
            !host("[tailscale]\nunattended = false\n")
                .unwrap()
                .tailscale_unattended
        );
        let all = host("group = \"all\"\n").unwrap();
        assert!(all.tool("windowsTailscale"));
        assert!(all.tailscale_unattended);
        let all_off = host("group = \"all\"\n[tailscale]\nunattended = false\n").unwrap();
        assert!(all_off.tool("windowsTailscale"));
        assert!(!all_off.tailscale_unattended);
        assert!(HostValues::missing(Path::new("h.toml"), groups()).tailscale_unattended);
        let e = host("[tailscale]\nunattended = \"always\"\n").unwrap_err();
        assert!(
            e.contains("[tailscale] の unattended は true か false"),
            "{e}"
        );
        let e = host("[tailscale]\nunattendedMode = true\n").unwrap_err();
        assert!(
            e.contains(
                "[tailscale] に知らないキーがあります: unattendedMode (書けるのは unattended だけ)"
            ),
            "{e}"
        );
        let e = host("tailscale = true\n").unwrap_err();
        assert!(e.contains("[tailscale] の表"), "{e}");
    }

    #[test]
    fn power_values_have_defaults_and_are_checked() {
        let want = PowerValues {
            monitor_off_minutes: 120,
            sleep_minutes: 300,
            hibernate_minutes: 0,
            screen_saver: false,
        };
        assert_eq!(host("").unwrap().power, want);
        assert_eq!(host("[power]\n").unwrap().power, want);
        assert_eq!(
            HostValues::missing(Path::new("h.toml"), groups()).power,
            want
        );
        let h = host(
            "[power]\nmonitorOffMinutes = 10\nsleepMinutes = 0\nhibernateMinutes = 10080\nscreenSaver = true\n",
        )
        .unwrap();
        assert_eq!(
            h.power,
            PowerValues {
                monitor_off_minutes: 10,
                sleep_minutes: 0,
                hibernate_minutes: 10080,
                screen_saver: true,
            }
        );
        // 書かないキーは既定のまま
        assert_eq!(
            host("[power]\nsleepMinutes = 60\n").unwrap().power,
            PowerValues {
                sleep_minutes: 60,
                ..want
            }
        );
        for bad in [
            "monitorOffMinutes = -1",
            "monitorOffMinutes = 10081",
            "sleepMinutes = \"300\"",
            "hibernateMinutes = 1.5",
        ] {
            let e = host(&format!("[power]\n{bad}\n")).unwrap_err();
            assert!(e.contains("0〜10080 の整数"), "{bad}: {e}");
        }
        let e = host("[power]\nscreenSaver = \"none\"\n").unwrap_err();
        assert!(e.contains("screenSaver は true か false"), "{e}");
        let e = host("[power]\nmonitorOff = 1\n").unwrap_err();
        assert!(
            e.contains("[power] に知らないキーがあります: monitorOff"),
            "{e}"
        );
        let e = host("power = 1\n").unwrap_err();
        assert!(e.contains("[power] の表"), "{e}");
    }

    #[test]
    fn wsl_values_default_to_the_new_pc_values_and_are_checked() {
        let want = WslValues {
            distribution: "Ubuntu-24.04".to_string(),
            name: "u24".to_string(),
        };
        assert_eq!(host("").unwrap().wsl, want);
        assert_eq!(HostValues::missing(Path::new("h.toml"), groups()).wsl, want);
        assert_eq!(
            host("[wsl]\nname = \"dev_2.u\"\n").unwrap().wsl,
            WslValues {
                name: "dev_2.u".to_string(),
                ..want.clone()
            }
        );
        assert_eq!(
            host("[wsl]\ndistribution = \"Debian\"\nname = \"deb\"\n")
                .unwrap()
                .wsl,
            WslValues {
                distribution: "Debian".to_string(),
                name: "deb".to_string(),
            }
        );
        for bad in [
            "name = \"\"",
            "name = \"a b\"",
            "name = \"x'y\"",
            "name = 1",
            "distribution = \"Ubuntu;calc\"",
        ] {
            let e = host(&format!("[wsl]\n{bad}\n")).unwrap_err();
            assert!(e.contains("英数字と . _ - だけの 1〜64 字"), "{bad}: {e}");
        }
        let long = "a".repeat(65);
        assert!(host(&format!("[wsl]\nname = \"{long}\"\n")).is_err());
        let e = host("[wsl]\nuser = \"x\"\n").unwrap_err();
        assert!(e.contains("[wsl] に知らないキーがあります: user"), "{e}");
        let e = host("wsl = 1\n").unwrap_err();
        assert!(e.contains("[wsl] の表"), "{e}");
    }

    #[test]
    fn herdr_keys_are_off_in_every_group_and_need_windows_herdr() {
        let missing = HostValues::missing(Path::new("h.toml"), groups());
        assert_eq!(missing.herdr, HerdrValues::default());
        let set = |core_at_logon, deny_ssh_core_start| HerdrValues {
            core_at_logon,
            deny_ssh_core_start,
        };
        for (text, want) in [
            ("", set(false, false)),
            ("[herdr]\n", set(false, false)),
            ("group = \"almost\"\n", set(false, false)),
            ("group = \"all\"\n", set(false, false)),
            // false は、herdr を入れないホストに書いてあっても止めない
            (
                "[herdr]\ncoreAtLogon = false\ndenySshCoreStart = false\n",
                set(false, false),
            ),
            (
                "[tools]\nwindowsHerdr = true\n[herdr]\ncoreAtLogon = true\n",
                set(true, false),
            ),
            (
                "group = \"all\"\nherdr = { denySshCoreStart = true }\n",
                set(false, true),
            ),
            (
                "group = \"all\"\n[herdr]\ncoreAtLogon = true\ndenySshCoreStart = true\n",
                set(true, true),
            ),
        ] {
            assert_eq!(host(text).unwrap().herdr, want, "{text}");
        }
        for key in ["coreAtLogon", "denySshCoreStart"] {
            assert_eq!(
                host(&format!("[herdr]\n{key} = true\n")).unwrap_err(),
                format!(
                    "h.toml: [herdr] {key} が true なのに、[tools] windowsHerdr が off (グループ minimum の既定) です。hc の core (herdr-core) は、windowsHerdr の手順 herdr-app が入れます。[tools] に windowsHerdr = true を書くか、[herdr] の {key} を消してください (dotfiles の win/README.md の「ホストの値」)"
                )
            );
            assert_eq!(
                host(&format!("[herdr]\n{key} = \"yes\"\n")).unwrap_err(),
                format!("h.toml: [herdr] の {key} は true か false で書いてください")
            );
        }
        // ほかの道具の足りないものと一緒に、1 行ずつ並ぶ
        let e = host(
            "group = \"all\"\n[tools]\nwindowsHerdr = false\n[herdr]\ncoreAtLogon = true\ndenySshCoreStart = true\n",
        )
        .unwrap_err();
        let lines: Vec<&str> = e.lines().collect();
        assert_eq!(lines.len(), 3, "{e}");
        for (line, key) in lines[1..].iter().zip(["coreAtLogon", "denySshCoreStart"]) {
            assert!(
                line.starts_with(&format!(
                    "h.toml: [herdr] {key} が true なのに、[tools] windowsHerdr が off (ホストの値) です"
                )),
                "{e}"
            );
        }
        for (text, want) in [
            (
                "[herdr]\nautostart = true\n",
                "[herdr] に知らないキーがあります: autostart (書けるのは coreAtLogon・denySshCoreStart だけ)",
            ),
            ("herdr = true\n", "herdr は [herdr] の表で書いてください"),
        ] {
            assert_eq!(host(text).unwrap_err(), format!("h.toml: {want}"));
        }
    }

    #[test]
    fn cc_pages_port_is_null_unless_written_and_is_checked() {
        // 書かなければ null (cc-pages の既定の 7777)。道具の switch windowsCcPages によらず読む
        assert_eq!(host("").unwrap().cc_pages_port, None);
        assert_eq!(
            HostValues::missing(Path::new("h.toml"), groups()).cc_pages_port,
            None
        );
        assert_eq!(host("[ccPages]\n").unwrap().cc_pages_port, None);
        assert_eq!(
            host("[ccPages]\nport = 7778\n").unwrap().cc_pages_port,
            Some(7778)
        );
        assert_eq!(
            host("[tools]\nwindowsCcPages = false\n[ccPages]\nport = 1\n")
                .unwrap()
                .cc_pages_port,
            Some(1)
        );
        assert_eq!(
            host("ccPages = { port = 65535 }\n").unwrap().cc_pages_port,
            Some(65535)
        );
        // 0 は cc-pages が空いている port を選ぶので通さない (Nix の ints.between 1 65535 と同じ)
        for bad in [
            "port = 0",
            "port = 65536",
            "port = -1",
            "port = \"7778\"",
            "port = 7778.0",
        ] {
            let e = host(&format!("[ccPages]\n{bad}\n")).unwrap_err();
            assert!(
                e.contains("[ccPages] の port は 1〜65535 の整数"),
                "{bad}: {e}"
            );
        }
        let e = host("[ccPages]\naddr = \"127.0.0.1:7778\"\n").unwrap_err();
        assert!(
            e.contains("[ccPages] に知らないキーがあります: addr (書けるのは port だけ)"),
            "{e}"
        );
        let e = host("ccPages = 7778\n").unwrap_err();
        assert!(e.contains("[ccPages] の表"), "{e}");
        // windowsCcPages は道具の switch (minimum では off、all では on)
        assert!(!host("").unwrap().tool("windowsCcPages"));
        assert!(host("group = \"all\"\n").unwrap().tool("windowsCcPages"));
    }

    #[test]
    fn mq_worker_needs_a_cli_and_one_way_to_say_the_strength() {
        // 書かなければ None (共通の設定に従う)
        assert_eq!(host("").unwrap().mq_worker, None);
        assert_eq!(
            HostValues::missing(Path::new("h.toml"), groups()).mq_worker,
            None
        );
        assert_eq!(host("[mq]\n").unwrap().mq_worker, None);

        let line = |k: &str, v: &str| format!("{k} = \"{v}\"\n");
        let three = [
            ("cli", "claude"),
            ("model", "claude-opus-5-6"),
            ("effort", "high"),
        ];
        let written = |lines: &[(&str, &str)]| {
            let body: String = lines.iter().map(|(k, v)| line(k, v)).collect();
            host(&format!("[mq.worker]\n{body}"))
        };
        let got = written(&three).unwrap().mq_worker.unwrap();

        // 見本と同じ値なら、見本と 1 字も違わない。違う値や形なら、値の行だけが替わる (CRLF で取り出した clone でも LF で書く)
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap();
        let sample =
            std::fs::read_to_string(root.join(crate::steps::mq_config::HOST_SAMPLE_REL)).unwrap();
        let sample = sample.replace("\r\n", "\n");
        assert_eq!(got.host_toml(&sample), sample);
        assert_eq!(got.host_toml(&sample.replace('\n', "\r\n")), sample);
        let (top, _) = sample.split_once("cli = ").unwrap();
        for lines in [
            &[("cli", "agy")][..],
            &[("cli", "codex"), ("level", "L3")],
            &[
                ("cli", "agy"),
                ("model", "gemini-4-neon-high"),
                ("effort", "low"),
            ],
            &[("cli", "claude"), ("account", "work"), ("level", "L3")],
            &[("cli", "agy"), ("account", "default")],
        ] {
            let values: String = lines.iter().map(|(k, v)| line(k, v)).collect();
            let got = written(lines).unwrap().mq_worker.unwrap();
            assert_eq!(got.host_toml(&sample), format!("{top}{values}"));
        }

        // 書けない組
        let level = ("level", "L2");
        for (lines, wants) in [
            (&three[1..], &["cli がありません"][..]),
            (&[level], &["cli がありません"]),
            (&three[..2], &["effort がありません", "2 つとも"]),
            (&[three[0], three[2]], &["model がありません", "2 つとも"]),
            (
                &[three[0], level, three[1]],
                &["level と model", "一緒に書けません"],
            ),
            (
                &[three[0], level, three[2]],
                &["level と effort", "一緒に書けません"],
            ),
        ] {
            let e = written(lines).unwrap_err();
            assert!(e.contains("[mq.worker]"), "{lines:?}: {e}");
            for want in wants {
                assert!(e.contains(want), "{lines:?}: {want}: {e}");
            }
        }
        for bad in ["L5", "l2", "2"] {
            let e = written(&[three[0], ("level", bad)]).unwrap_err();
            assert!(
                e.contains("[mq.worker] の level は L1・L2・L3・L4 のどれか"),
                "{bad}: {e}"
            );
        }
        // 値の誤り
        for (i, bad) in [
            (0, "gemini"),
            (2, "ultra"),
            (1, ""),
            (1, "-x"),
            (1, "a b"),
            (1, "a\\\"b"),
            (1, "a\\\\b"),
            (1, "a\\nb"),
        ] {
            let mut lines = three;
            lines[i].1 = bad;
            let e = written(&lines).unwrap_err();
            assert!(
                e.contains(&format!("[mq.worker] の {} は", lines[i].0)),
                "{bad}: {e}"
            );
        }
        let e = host("[mq.worker]\ncli = 1\nmodel = \"a\"\neffort = \"low\"\n").unwrap_err();
        assert!(e.contains("[mq.worker] の cli は"), "{e}");
        // account に書ける値は、読み手の pjp mq と同じ (値の見本を、読み手の試験と共有する)。書いた字は文に出さない
        let accounts = root.join("nix/pkgs/pjp-tools/crates/pjp-hc-child/tests/accounts.json");
        let accounts: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(accounts).unwrap()).unwrap();
        // JSON の文字列の書き方は、TOML でも同じに読める
        let with_account = |v: &serde_json::Value| {
            host(&format!("[mq.worker]\ncli = \"claude\"\naccount = {v}\n"))
        };
        for ok in accounts["ok"].as_array().unwrap() {
            let got = with_account(ok).unwrap().mq_worker.unwrap();
            assert_eq!(got.account.as_deref(), ok.as_str());
        }
        for bad in accounts["bad"].as_array().unwrap() {
            let e = with_account(bad).unwrap_err();
            assert!(e.contains("[mq.worker] の account は"), "{bad}: {e}");
            let text = bad.as_str().unwrap();
            assert!(
                text.len() < 8 || text == "claude-work" || !e.contains(text),
                "{bad}: {e}"
            );
        }
        assert!(written(&[three[0], ("model", "claude-opus-5-6[1m]"), three[2]]).is_ok());
        // 知らないキー・表でない値
        let mut four = three.to_vec();
        four.push(("machine", "box-a"));
        let e = written(&four).unwrap_err();
        assert!(
            e.contains("[mq.worker] に知らないキーがあります: machine"),
            "{e}"
        );
        let e = host("[mq]\nidle = 1\n").unwrap_err();
        assert!(e.contains("[mq] に知らないキーがあります: idle"), "{e}");
        for bad in ["mq = 1\n", "[mq]\nworker = \"claude\"\n"] {
            let e = host(bad).unwrap_err();
            assert!(e.contains("[mq.worker] の表"), "{bad}: {e}");
        }
    }

    #[test]
    fn ssh_relay_follows_the_switch_and_the_mode() {
        // 書かなければ off (モードを書いても、switch が off なら無し)
        assert_eq!(host("").unwrap().ssh_relay(), None);
        assert_eq!(
            host("[opReason]\nsshRelayMode = \"show-only\"\n")
                .unwrap()
                .ssh_relay(),
            None
        );
        // on ならモード。書かなければ per-call (1Password の switch と、中継のファイルを置く ssh-config に要る pjpPrivateRepos・windowsGh は minimum では既定が
        // off なので、入れるホストが一緒に書く)
        let h = host("[tools]\nonePassword = true\nopReasonSshRelay = true\npjpPrivateRepos = true\nwindowsGh = true\n")
            .unwrap();
        assert_eq!(h.ssh_relay(), Some("per-call"));
        assert_eq!(h.tool_origin("opReasonSshRelay"), "ホストの値");
        assert_eq!(
            host("[tools]\nonePassword = true\nopReasonSshRelay = true\npjpPrivateRepos = true\nwindowsGh = true\n[opReason]\nsshRelayMode = \"show-only\"\n")
                .unwrap()
                .ssh_relay(),
            Some("show-only")
        );
        assert_eq!(
            host("[tools]\nonePassword = true\nopReasonSshRelay = true\npjpPrivateRepos = true\nwindowsGh = true\n[opReason]\nsshRelayMode = \"per-call\"\n")
                .unwrap()
                .ssh_relay(),
            Some("per-call")
        );
        // 1Password が off なら効かない (groups.nix の requires。op-reason の手順も走らない)
        assert_eq!(
            host("[tools]\nopReasonSshRelay = true\npjpPrivateRepos = true\nwindowsGh = true\nonePassword = false\n")
                .unwrap()
                .ssh_relay(),
            None
        );
        // ファイルが無いときも off
        assert_eq!(
            HostValues::missing(Path::new("h.toml"), groups()).ssh_relay(),
            None
        );
    }

    #[test]
    fn op_reason_install_method_and_powershell_entry() {
        let def = host("").unwrap();
        assert_eq!(def.op_reason_install_method(), "msi");
        assert!(!def.op_reason_powershell_entry());
        let missing = HostValues::missing(Path::new("h.toml"), groups());
        assert_eq!(missing.op_reason_install_method(), "msi");
        assert!(!missing.op_reason_powershell_entry());
        let zip = host("[opReason]\ninstallMethod = \"zip\"\n").unwrap();
        assert_eq!(zip.op_reason_install_method(), "zip");
        assert!(!zip.op_reason_powershell_entry());
        let sac = host("[opReason]\ninstallMethod = \"msi\"\npowershellEntry = true\n").unwrap();
        assert_eq!(sac.op_reason_install_method(), "msi");
        assert!(sac.op_reason_powershell_entry());
    }

    /// link-picker の [linkPicker]: 書かなければ msi で、任意の部品 (デスクトップのショートカット・PATH) は足さない。zip でも false は書ける
    /// (書かなかったときと同じ)。道具の switch windowsLinkPicker は all で on・minimum で off
    #[test]
    fn link_picker_install_method_and_parts() {
        for h in [
            host("").unwrap(),
            host("[linkPicker]\n").unwrap(),
            HostValues::missing(Path::new("h.toml"), groups()),
        ] {
            assert_eq!(h.link_picker_install_method(), "msi");
            assert!(!h.link_picker_desktop_shortcut());
            assert!(!h.link_picker_user_path());
        }
        let zip = host(
            "[linkPicker]\ninstallMethod = \"zip\"\ndesktopShortcut = false\nuserPath = false\n",
        )
        .unwrap();
        assert_eq!(zip.link_picker_install_method(), "zip");
        assert!(!zip.link_picker_desktop_shortcut());
        assert!(!zip.link_picker_user_path());
        let parts = host("[linkPicker]\ndesktopShortcut = true\nuserPath = true\n").unwrap();
        assert_eq!(parts.link_picker_install_method(), "msi");
        assert!(parts.link_picker_desktop_shortcut());
        assert!(parts.link_picker_user_path());
        let path_only = host("[linkPicker]\ninstallMethod = \"msi\"\nuserPath = true\n").unwrap();
        assert!(!path_only.link_picker_desktop_shortcut());
        assert!(path_only.link_picker_user_path());
        assert!(!host("").unwrap().tool("windowsLinkPicker"));
        assert!(host("group = \"all\"").unwrap().tool("windowsLinkPicker"));
    }

    #[test]
    fn pjpd_install_method_and_json_dispatcher() {
        for h in [
            host("").unwrap(),
            host("[pjpd]\n").unwrap(),
            HostValues::missing(Path::new("h.toml"), groups()),
        ] {
            assert_eq!(h.pjpd_install_method(), "msi");
            assert!(h.pjpd_json_dispatcher());
        }
        let zip = host("[pjpd]\ninstallMethod = \"zip\"\njsonDispatcher = false\n").unwrap();
        assert_eq!(zip.pjpd_install_method(), "zip");
        assert!(!zip.pjpd_json_dispatcher());
        let no_disp = host("[pjpd]\njsonDispatcher = false\n").unwrap();
        assert_eq!(no_disp.pjpd_install_method(), "msi");
        assert!(!no_disp.pjpd_json_dispatcher());
        assert!(!host("").unwrap().tool("windowsPjpd"));
        assert!(host("group = \"almost\"").unwrap().tool("windowsPjpd"));
        assert!(host("group = \"all\"").unwrap().tool("windowsPjpd"));
        let on = host("[tools]\nwindowsPjpd = true\n").unwrap();
        assert!(on.tool("windowsPjpd"));
        assert_eq!(on.tool_origin("windowsPjpd"), "ホストの値");
    }

    #[test]
    fn windows_sshd_is_a_known_tool_that_hosts_turn_on() {
        let h = host("[tools]\nwindowsSshd = true\n").unwrap();
        assert!(h.tool("windowsSshd"));
        assert_eq!(h.tool_origin("windowsSshd"), "ホストの値");
        let h = host("").unwrap();
        assert!(!h.tool("windowsSshd"));
        assert_eq!(h.tool_origin("windowsSshd"), "グループ minimum の既定");
    }

    /// windowsOpenssh (OpenSSH を固定した版に入れ替える) は minimum では off (Windows に初めからある OpenSSH のまま)。使うホストが [tools] に書く
    #[test]
    fn windows_openssh_is_a_known_tool_that_hosts_turn_on() {
        let h = host("[tools]\nwindowsOpenssh = true\n").unwrap();
        assert!(h.tool("windowsOpenssh"));
        assert_eq!(h.tool_origin("windowsOpenssh"), "ホストの値");
        let h = host("").unwrap();
        assert!(!h.tool("windowsOpenssh"));
        assert_eq!(h.tool_origin("windowsOpenssh"), "グループ minimum の既定");
    }

    #[test]
    fn windows_tailscale_is_a_known_tool_that_hosts_turn_on() {
        let h = host("[tools]\nwindowsTailscale = true\n").unwrap();
        assert!(h.tool("windowsTailscale"));
        assert_eq!(h.tool_origin("windowsTailscale"), "ホストの値");
        let h = host("").unwrap();
        assert!(!h.tool("windowsTailscale"));
        assert_eq!(h.tool_origin("windowsTailscale"), "グループ minimum の既定");
    }

    /// pjpPrivateRepos・windowsGh は runner だけが読む道具 (groups.json の tools にある)。どちらも minimum では off、all では on
    #[test]
    fn pjp_private_repos_and_windows_gh_are_off_in_minimum_and_on_in_all() {
        let h = host("").unwrap();
        assert!(!h.tool(PJP_PRIVATE_REPOS));
        assert!(!h.tool(WINDOWS_GH));
        assert_eq!(h.tool_origin(PJP_PRIVATE_REPOS), "グループ minimum の既定");
        assert_eq!(h.tool_origin(WINDOWS_GH), "グループ minimum の既定");
        let all = host("group = \"all\"\n").unwrap();
        assert!(all.tool(PJP_PRIVATE_REPOS));
        assert!(all.tool(WINDOWS_GH));
        let h = host("[tools]\nwindowsGh = true\n").unwrap();
        assert!(h.tool(WINDOWS_GH));
        assert!(!h.tool(PJP_PRIVATE_REPOS));
        assert_eq!(h.tool_origin(WINDOWS_GH), "ホストの値");
        let h = host("[tools]\npjpPrivateRepos = true\nwindowsGh = true\n").unwrap();
        assert!(h.tool(PJP_PRIVATE_REPOS));
        assert!(h.tool(WINDOWS_GH));
        assert_eq!(h.tool_origin(PJP_PRIVATE_REPOS), "ホストの値");
        assert!(!HostValues::missing(Path::new("h.toml"), groups()).tool(PJP_PRIVATE_REPOS));
        assert!(!HostValues::missing(Path::new("h.toml"), groups()).tool(WINDOWS_GH));
    }

    /// pjpPrivateRepos・windowsGh が off なのに、それが要る道具 (groups.json の requires) が on なら、どの道具がなぜ要るかを出して止める
    #[test]
    fn tools_needing_pjp_private_repos_or_windows_gh_stop_without_it() {
        // pjpPrivateRepos は windowsGh が必須
        let e = host("[tools]\npjpPrivateRepos = true\n").unwrap_err();
        assert_eq!(
            e,
            "h.toml: [tools] windowsGh が off (グループ minimum の既定) なのに、gh のログインを要る道具が on です: pjpPrivateRepos (pollenjp の private な repo を gh の資格情報で clone・更新する)。gh にログインする PC なら [tools] に windowsGh = true を書き (bootstrap は -Gh または -Private で流す)、使わない PC なら、その道具を false にしてください (dotfiles の win/README.md の「ホストの値」)"
        );
        for (key, extra, why) in [
            (
                "privateSkills",
                "windowsClaudeCode = true\n",
                "agent-skills-private の clone を読む",
            ),
            (
                "opReasonSshRelay",
                "",
                "中継のファイルを置く手順 ssh-config が dotfiles-private の ssh/ を読む",
            ),
        ] {
            let e = host(&format!("[tools]\n{extra}{key} = true\n")).unwrap_err();
            assert_eq!(
                e,
                format!(
                    "h.toml: [tools] pjpPrivateRepos が off (グループ minimum の既定) なのに、pollenjp の private な repo を要る道具が on です: {key} ({why})。pollenjp の private な repo を取る PC なら [tools] に pjpPrivateRepos = true と windowsGh = true を書き (bootstrap は -Private で流す)、取らない PC なら、その道具を false にしてください (dotfiles の win/README.md の「ホストの値」)"
                )
            );
            let h = host(&format!(
                "[tools]\n{extra}{key} = true\npjpPrivateRepos = true\nwindowsGh = true\n"
            ))
            .unwrap();
            assert!(h.tool(key));
        }
        // all に pjpPrivateRepos = false だけを書くと、要る道具の既定 (on) が並ぶ (名前の順)
        let e = host("group = \"all\"\n[tools]\npjpPrivateRepos = false\n").unwrap_err();
        assert!(
            e.contains("[tools] pjpPrivateRepos が off (ホストの値) なのに"),
            "{e}"
        );
        assert!(
            e.contains("opReasonSshRelay (")
                && e.contains("privateSkills (agent-skills-private の clone を読む)"),
            "{e}"
        );
        // all に windowsGh = false だけを書くと pjpPrivateRepos で止まる
        let e = host("group = \"all\"\n[tools]\nwindowsGh = false\n").unwrap_err();
        assert!(
            e.contains("[tools] windowsGh が off (ホストの値) なのに")
                && e.contains("pjpPrivateRepos ("),
            "{e}"
        );
        let h = host(
            "group = \"all\"\n[tools]\npjpPrivateRepos = false\nprivateSkills = false\ndevTracker = false\nopReasonSshRelay = false\n",
        )
        .unwrap();
        assert!(!h.tool(PJP_PRIVATE_REPOS));
        assert!(h.tool(WINDOWS_GH));
        // devTracker は privateSkills が要る。集約ハブ (herdrHub) は pjpPrivateRepos も windowsGh も要らない
        assert!(host("[tools]\ndevTracker = true\nwindowsClaudeCode = true\n").is_err());
        assert!(
            host("[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\n")
                .is_ok()
        );
    }

    /// 集約ハブ (herdrHub) は pjpPrivateRepos が要らず、windowsHerdr と 3 agent (windowsClaudeCode・windowsAgy・windowsCodex) のいずれかが必要。
    /// privateSkills は pjpPrivateRepos と 3 agent のいずれかが必要。devTracker は privateSkills が必要。
    #[test]
    fn hub_needs_claude_code_and_herdr() {
        // minimum に 3 つを足したホスト (pjpPrivateRepos は既定の off) は通る (agy や codex でも通る。windowsAgy は windowsChrome も必須)
        for (agent, extra) in [
            ("windowsClaudeCode", ""),
            ("windowsAgy", "windowsChrome = true\n"),
            ("windowsCodex", ""),
        ] {
            let h = host(&format!(
                "[tools]\n{agent} = true\n{extra}windowsHerdr = true\nherdrHub = true\n"
            ))
            .unwrap();
            assert!(h.tool("herdrHub"));
            assert!(!h.tool(PJP_PRIVATE_REPOS));
            let h = host(&format!(
                "[tools]\n{agent} = true\n{extra}pjpPrivateRepos = true\nwindowsGh = true\nprivateSkills = true\n"
            ))
            .unwrap();
            assert!(h.tool("privateSkills"));
        }
        // windowsAgy は windowsChrome (/browser 用) が必須。minimum では既定で off なので、書かなければ止まる。runner は要る道具を自動で on にしない
        let e = host("[tools]\nwindowsAgy = true\n").unwrap_err();
        assert_eq!(
            e,
            "h.toml: [tools] windowsChrome が off (グループ minimum の既定) なのに、それを要る道具が on です: windowsAgy (Antigravity (agy) の /browser がローカルの Google Chrome (v144+) へ接続する)。[tools] に windowsChrome = true を書くか、その道具を false にしてください (dotfiles の win/README.md の「ホストの値」)"
        );
        let e = host("[tools]\nwindowsAgy = true\nwindowsChrome = false\n").unwrap_err();
        assert!(
            e.starts_with(
                "h.toml: [tools] windowsChrome が off (ホストの値) なのに、それを要る道具が on です: windowsAgy ("
            ),
            "{e}"
        );
        assert!(host("[tools]\nwindowsAgy = true\nwindowsChrome = true\n").is_ok());
        assert!(host("group = \"all\"\n[tools]\nwindowsChrome = false\n").is_err());
        let e = host("[tools]\nwindowsClaudeCode = true\nherdrHub = true\n").unwrap_err();
        assert_eq!(
            e,
            "h.toml: [tools] windowsHerdr が off (グループ minimum の既定) なのに、それを要る道具が on です: herdrHub (mod pjp-spaces と hc を入れる herdr-app)。[tools] に windowsHerdr = true を書くか、その道具を false にしてください (dotfiles の win/README.md の「ホストの値」)"
        );
        // windowsHerdr も 3 agent もすべて off なら 2 行 (requires の行と requiresAny の行)
        let e = host("[tools]\nherdrHub = true\n").unwrap_err();
        let lines: Vec<&str> = e.lines().collect();
        assert_eq!(lines.len(), 2, "{e}");
        assert!(
            lines[0].starts_with("h.toml: [tools] windowsHerdr が off"),
            "{e}"
        );
        assert!(
            lines[1].starts_with(
                "h.toml: [tools] windowsClaudeCode・windowsAgy・windowsCodex がすべて off なのに、そのいずれかを要る道具が on です: herdrHub ("
            ),
            "{e}"
        );
        // privateSkills は pjpPrivateRepos があっても 3 agent がすべて off なら止まる
        let e = host("[tools]\npjpPrivateRepos = true\nwindowsGh = true\nprivateSkills = true\n")
            .unwrap_err();
        assert!(
            e.starts_with(
                "h.toml: [tools] windowsClaudeCode・windowsAgy・windowsCodex がすべて off なのに、そのいずれかを要る道具が on です: privateSkills ("
            ),
            "{e}"
        );
        // all は通り、all で windowsHerdr だけを外すと止まる
        assert!(host("group = \"all\"\n").is_ok());
        let e = host("group = \"all\"\n[tools]\nwindowsHerdr = false\n").unwrap_err();
        assert!(
            e.starts_with("h.toml: [tools] windowsHerdr が off (ホストの値) なのに、それを要る道具が on です: herdrHub ("),
            "{e}"
        );
        assert!(host("group = \"all\"\n[tools]\nwindowsHerdr = false\nherdrHub = false\n").is_ok());
    }

    /// 後方互換エイリアス (claudePrivateSkills / [claude.notion]) の受理と競合検出
    #[test]
    fn legacy_aliases_and_conflicts() {
        // claudePrivateSkills のみ → privateSkills として受理
        let h = host(
            "[tools]\nwindowsAgy = true\nwindowsChrome = true\npjpPrivateRepos = true\nwindowsGh = true\nclaudePrivateSkills = true\n",
        )
        .unwrap();
        assert!(h.tool("privateSkills"));
        // 同じ値なら両方書いても通る
        let h = host(
            "[tools]\nwindowsAgy = true\nwindowsChrome = true\npjpPrivateRepos = true\nwindowsGh = true\nprivateSkills = true\nclaudePrivateSkills = true\n",
        )
        .unwrap();
        assert!(h.tool("privateSkills"));
        // 異なる値なら明確なエラー
        let e = host(
            "[tools]\nwindowsAgy = true\nwindowsChrome = true\npjpPrivateRepos = true\nwindowsGh = true\nprivateSkills = true\nclaudePrivateSkills = false\n",
        )
        .unwrap_err();
        assert!(
            e.contains("privateSkills (true) と旧名 claudePrivateSkills (false)"),
            "{e}"
        );

        // [notion] と [claude.notion] の両方が書かれていたら明確なエラー
        let e = host("[notion]\nprofile = \"personal\"\n[claude.notion]\nprofile = \"work\"\n")
            .unwrap_err();
        assert!(
            e.contains("[notion] と旧名 [claude.notion] の両方が書かれています"),
            "{e}"
        );
        // [notion] のみで正本として読める
        let h =
            host("[notion]\nprofile = \"work\"\n[notion.tokens.work]\nkind = \"integration\"\n")
                .unwrap();
        assert_eq!(h.notion.profile.as_deref(), Some("work"));
        assert!(h.notion.tokens.contains_key("work"));
    }

    /// 埋めた groups.json の skill の依存 (skills の windows): 表の skill は要る道具が全部 on のときだけ出し、表に無い skill はいつも出す
    #[test]
    fn skill_on_follows_the_table() {
        let minimum = host("").unwrap();
        let hub = host("[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\n")
            .unwrap();
        for name in [
            "pjp-hc-hub",
            "pjp-hc-child",
            "pjp-hc-hub-panel",
            "pjp-hc-hub-panel-qa",
            "pjp-pack-hc",
        ] {
            assert!(!minimum.skill_on(name), "{name}");
            assert!(hub.skill_on(name), "{name}");
        }
        assert!(minimum.skill_on("pjp-secrets"));
        assert!(host("group = \"all\"\n").unwrap().skill_on("pjp-hc-hub"));
        // Orca のハブの skill: ハブだけ・Orca だけのホストには出さず、両方のホストと all に出す
        assert!(!hub.skill_on("pjp-orca-hub"));
        assert!(
            !host("[tools]\nwindowsOrca = true\n")
                .unwrap()
                .skill_on("pjp-orca-hub")
        );
        assert!(
            host("[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\nwindowsOrca = true\n")
                .unwrap()
                .skill_on("pjp-orca-hub")
        );
        assert!(host("group = \"all\"\n").unwrap().skill_on("pjp-orca-hub"));
        // Windows 画面設定レシピ: windowsCuaDriver が on のホストと all だけに出す (almost・minimum には出さない)
        assert!(!minimum.skill_on("pjp-dotfiles-gui-setup"));
        assert!(
            !host("group = \"almost\"\n")
                .unwrap()
                .skill_on("pjp-dotfiles-gui-setup")
        );
        assert!(
            host("[tools]\nwindowsCuaDriver = true\n")
                .unwrap()
                .skill_on("pjp-dotfiles-gui-setup")
        );
        assert!(
            host("group = \"all\"\n")
                .unwrap()
                .skill_on("pjp-dotfiles-gui-setup")
        );
    }

    /// skill の依存の表の skill の名前と、このホストで off の要る道具 (claude-files が表の skill を張り分けるときに読む)
    #[test]
    fn skill_table_and_off_tools() {
        let minimum = host("").unwrap();
        assert_eq!(
            minimum.table_skills(),
            vec![
                "pjp-dotfiles-gui-setup",
                "pjp-hc-child",
                "pjp-hc-hub",
                "pjp-hc-hub-panel",
                "pjp-hc-hub-panel-qa",
                "pjp-orca-hub",
                "pjp-pack-hc"
            ]
        );
        assert_eq!(minimum.skill_off_tools("pjp-hc-hub"), vec!["herdrHub"]);
        // Orca のハブの skill は土台の pjp-hc-hub を読み替えて使うので、Orca とハブの両方が要る
        assert_eq!(
            minimum.skill_off_tools("pjp-orca-hub"),
            vec!["windowsOrca", "herdrHub"]
        );
        assert!(
            minimum.skill_off_tools("pjp-secrets").is_empty(),
            "表に無い"
        );
        let hub = host("[tools]\nwindowsClaudeCode = true\nwindowsHerdr = true\nherdrHub = true\n")
            .unwrap();
        assert!(hub.skill_off_tools("pjp-hc-hub").is_empty());
    }

    /// --host-file が無いときは、手元の host.toml → dotfiles-private の順に引く。両方あれば手元を読んで Both、どちらも無ければ 2 つの場所を並べる
    #[test]
    fn resolve_reads_local_then_private() {
        let t = TempDir::new("host-resolve");
        let local = local_path(&t.path().join("home"));
        assert_eq!(
            local,
            t.path()
                .join("home")
                .join(".config")
                .join("dotfiles")
                .join("host.toml")
        );
        let private = t.path().join("private").join("alice@example-host.toml");
        let h = resolve(&local, &private, groups()).unwrap();
        assert_eq!(
            h.source,
            Source::Missing(vec![local.clone(), private.clone()])
        );
        assert_eq!(h.group, "minimum");

        t.write("private/alice@example-host.toml", "group = \"all\"\n");
        let h = resolve(&local, &private, groups()).unwrap();
        assert_eq!(h.source, Source::File(private.clone()));
        assert_eq!(h.group, "all");

        t.write(
            "home/.config/dotfiles/host.toml",
            "[tools]\nwindowsNtn = true\n",
        );
        let h = resolve(&local, &private, groups()).unwrap();
        assert_eq!(
            h.source,
            Source::Both {
                used: local.clone(),
                other: private.clone()
            }
        );
        // 値は引く順の先 (手元) のもの
        assert_eq!(h.group, "minimum");
        assert!(h.tool("windowsNtn"));

        std::fs::remove_file(&private).unwrap();
        let h = resolve(&local, &private, groups()).unwrap();
        assert_eq!(h.source, Source::File(local.clone()));
        // 手元のファイルの誤りは、ほかのホストの値の誤りと同じく止める
        t.write(
            "home/.config/dotfiles/host.toml",
            "[tools]\nclaudePrivateSkills = true\n",
        );
        let e = resolve(&local, &private, groups()).unwrap_err();
        assert!(
            e.contains("host.toml: [tools] pjpPrivateRepos が off"),
            "{e}"
        );
    }

    /// 雛形 (win/templates/host.minimum.toml。bootstrap が手元の host.toml に写す) は minimum で道具を足さず、やめた設定 ([runner] enable) も書かない
    #[test]
    fn template_is_minimum() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("templates")
            .join("host.minimum.toml");
        let h = load(&path, groups()).unwrap();
        assert_eq!(h.source, Source::File(path.clone()));
        assert_eq!(h.group, "minimum");
        assert!(h.overrides.is_empty());
        assert!(h.retired.is_empty(), "{:?}", h.retired);
        assert!(!h.tool(PJP_PRIVATE_REPOS));
        assert!(!h.tool(WINDOWS_GH));
        assert_eq!(h.sshd_keys, None);
        assert_eq!(h.notion, NotionValues::default());
    }

    #[test]
    fn defaults_and_overrides() {
        let h = host("").unwrap();
        assert_eq!(h.group, "minimum");
        assert!(h.retired.is_empty());
        assert_eq!(h.source, Source::File(PathBuf::from("h.toml")));
        assert_eq!(h.tool_origin("windowsNtn"), "グループ minimum の既定");

        let h =
            host("group = \"minimum\"\n[tools]\nwindowsNtn = true\nwindowsTypeClipboard = true\n")
                .unwrap();
        assert!(h.tool("windowsNtn"));
        assert!(h.tool("windowsTypeClipboard"));
        assert!(!h.tool("windowsClaudeCode"));
        assert_eq!(h.tool_origin("windowsNtn"), "ホストの値");
        assert!(!h.tool("no-such-tool"));
    }

    /// [claude.notion] から ~/.local/state/dotfiles/claude-notion.json の中身 (Linux の home/modules/claude.nix と同じ 1 行の JSON) を作る
    #[test]
    fn notion_values() {
        assert_eq!(
            host("").unwrap().notion.json(),
            "{\"override\":{},\"profile\":null,\"routes\":{}}\n"
        );
        assert_eq!(
            HostValues::missing(Path::new("h.toml"), groups())
                .notion
                .json(),
            "{\"override\":{},\"profile\":null,\"routes\":{}}\n"
        );
        let h = host(
            "[claude.notion]\nprofile = \"personal\"\nroutes = { \"pollenjp/x\" = \"work\", \"a/*\" = \"personal\" }\n\n[claude.notion.override.personal]\nscanData = \"u\"\ndevTracker = { linkFromRepo = false }\nn = [1, 2.5, true]\n",
        )
        .unwrap();
        assert_eq!(h.notion.profile.as_deref(), Some("personal"));
        assert_eq!(
            h.notion.json(),
            "{\"override\":{\"personal\":{\"devTracker\":{\"linkFromRepo\":false},\"n\":[1,2.5,true],\"scanData\":\"u\"}},\"profile\":\"personal\",\"routes\":{\"a/*\":\"personal\",\"pollenjp/x\":\"work\"}}\n"
        );
    }

    #[test]
    fn rejects_notion_mistakes() {
        for (text, want) in [
            (
                "claude = 1",
                "claude は [claude.tokens] (または旧名 [claude.notion]) の表で書いてください",
            ),
            ("[claude]\nx = 1", "[claude] に知らないキーがあります: x"),
            (
                "[claude.notion]\nprofil = \"a\"",
                "[claude.notion] に知らないキーがあります: profil",
            ),
            (
                "[claude.notion]\nprofile = \"Personal\"",
                "[claude.notion] の profile は",
            ),
            (
                "[claude.notion]\nprofile = 1",
                "[claude.notion] の profile は",
            ),
            (
                "[claude.notion]\nprofile = \"\"",
                "[claude.notion] の profile は",
            ),
            (
                "[claude.notion]\nroutes = { a = 1 }",
                "[claude.notion] の routes の a は文字列",
            ),
            (
                "[claude.notion]\nroutes = 1",
                "[claude.notion] の routes は表で書いてください",
            ),
            (
                "[claude.notion]\noverride = 1",
                "[claude.notion] の override は表で書いてください",
            ),
            (
                "[claude.notion.override.p]\nt = 1979-05-27T07:32:00Z",
                "[claude.notion] の override.p.t は日時で書けません",
            ),
        ] {
            let e = host(text).unwrap_err();
            assert!(e.starts_with("h.toml: "), "{e}");
            assert!(e.contains(want), "{text}: {e}");
        }
    }

    /// [claude.notion.tokens.<名前>] から ~/.local/state/dotfiles/notion-tokens.json の中身 (Linux の nix/lib/notion-tokens.nix の stateText と
    /// 同じ 1 行の JSON) を作る
    #[test]
    fn notion_tokens_json() {
        let empty = "{\"tokens\":{}}\n";
        assert_eq!(host("").unwrap().notion.tokens_json(), empty);
        assert_eq!(
            HostValues::missing(Path::new("h.toml"), groups())
                .notion
                .tokens_json(),
            empty
        );
        assert_eq!(
            host("[claude.notion]\nprofile = \"personal\"\n")
                .unwrap()
                .notion
                .tokens_json(),
            empty
        );
        let h = host(
            "[claude.notion]\nprofile = \"personal\"\n\n[claude.notion.tokens.personal]\nkind = \"personal\"\nitem = \"op://vvvv/iiii/ffff\"\n\n[claude.notion.tokens.my-ws]\nkind = \"integration\"\n\n[claude.notion.tokens.sec_1]\nkind = \"integration\"\nitem = \"op://Private Vault/My Item/s1/credential\"\n",
        )
        .unwrap();
        assert_eq!(
            h.notion.tokens_json(),
            "{\"tokens\":{\"my-ws\":{\"item\":null,\"kind\":\"integration\",\"var\":\"PJP_NOTION_TOKEN_MY_WS\"},\"personal\":{\"item\":\"op://vvvv/iiii/ffff\",\"kind\":\"personal\",\"var\":\"PJP_NOTION_TOKEN_PERSONAL\"},\"sec_1\":{\"item\":\"op://Private Vault/My Item/s1/credential\",\"kind\":\"integration\",\"var\":\"PJP_NOTION_TOKEN_SEC_1\"}}}\n"
        );
        // 手順が読む形: 名前ごとの種類・item・変数名
        let personal = &h.notion.tokens["personal"];
        assert_eq!(personal.kind, TokenKind::Personal);
        assert_eq!(personal.item.as_deref(), Some("op://vvvv/iiii/ffff"));
        assert_eq!(h.notion.tokens["my-ws"].item, None);
        assert_eq!(token_var("my-ws"), "PJP_NOTION_TOKEN_MY_WS");
        // claude-notion.json には入れない (古い resolver が知らないキーで止まらないよう、Linux と同じく別のファイル)
        assert_eq!(
            h.notion.json(),
            "{\"override\":{},\"profile\":\"personal\",\"routes\":{}}\n"
        );
        // inline table で書いても同じ
        let inline = host(
            "[claude.notion]\ntokens = { personal = { kind = \"personal\", item = \"op://vvvv/iiii/ffff\" } }\n",
        )
        .unwrap();
        assert_eq!(
            inline.notion.tokens_json(),
            "{\"tokens\":{\"personal\":{\"item\":\"op://vvvv/iiii/ffff\",\"kind\":\"personal\",\"var\":\"PJP_NOTION_TOKEN_PERSONAL\"}}}\n"
        );
    }

    /// 名前・item の受ける形 (Linux の nix/lib/notion-tokens.nix と同じ: 名前は profiles.toml の名前の形、item は欄まで書いた op:// の参照で、
    /// 区切りの間に空白と ASCII でない字を許す)
    #[test]
    fn accepts_notion_token_forms() {
        for item in [
            "op://a/b/c",
            "op://a/b/s/c",
            "op://Private Vault/My Item/credential",
            "op://金庫/項目/欄",
        ] {
            let h = host(&format!(
                "[claude.notion.tokens.0a-b_c]\nkind = \"integration\"\nitem = \"{item}\"\n"
            ))
            .unwrap();
            let t = &h.notion.tokens["0a-b_c"];
            assert_eq!(t.kind, TokenKind::Integration, "{item}");
            assert_eq!(t.item.as_deref(), Some(item));
        }
    }

    /// 書けない宣言は止める。止める文に item と kind の字を出さない (token の値を書いてしまったときに、端末やログへ出ないように)
    #[test]
    fn rejects_notion_token_mistakes() {
        const SECRET: &str = "ntn_secret_value_do_not_print";
        let with_item = |item: &str| {
            format!("[claude.notion.tokens.personal]\nkind = \"personal\"\nitem = {item}\n")
        };
        let item_shape = "[claude.notion.tokens.personal] の item が、欄まで書いた 1Password の参照 (op://<vault の ID>/<項目の ID>/<欄の ID>";
        let kind_shape = "[claude.notion.tokens.personal] の kind は \"integration\" か \"personal\" で書いてください";
        let cases: Vec<(String, &str)> = vec![
            (
                "[claude.notion]\ntokens = 1".to_string(),
                "[claude.notion] の tokens は表で書いてください ([claude.notion.tokens.<プロファイル>])",
            ),
            (
                format!("[claude.notion.tokens]\npersonal = \"{SECRET}\""),
                "[claude.notion.tokens] の personal は表で書いてください ([claude.notion.tokens.personal] に kind と item)",
            ),
            (
                "[claude.notion.tokens.Personal]\nkind = \"personal\"".to_string(),
                "[claude.notion.tokens] のキー (プロファイルの名前) が profiles.toml の名前の形ではありません: \"Personal\"",
            ),
            (
                "[claude.notion.tokens.-x]\nkind = \"personal\"".to_string(),
                "の名前の形ではありません: \"-x\"",
            ),
            (
                "[claude.notion.tokens.\"a b\"]\nkind = \"personal\"".to_string(),
                "の名前の形ではありません: \"a b\"",
            ),
            (
                "[claude.notion.tokens.personal]\nkind = \"personal\"\nkin = 1".to_string(),
                "[claude.notion.tokens.personal] に知らないキーがあります: kin (書けるのは kind・item)",
            ),
            (
                "[claude.notion.tokens.personal]\nitem = \"op://a/b/c\"".to_string(),
                "[claude.notion.tokens.personal] の kind を書いてください (\"integration\" か \"personal\")",
            ),
            (
                format!("[claude.notion.tokens.personal]\nkind = \"{SECRET}\""),
                kind_shape,
            ),
            (
                "[claude.notion.tokens.personal]\nkind = 1".to_string(),
                kind_shape,
            ),
            // 値そのもの・欄の無い参照・区切りが 5 つ以上・前に空白・改行やタブ・空の区切り・末尾の /・空・大文字の頭・文字列でない
            (with_item(&format!("\"{SECRET}\"")), item_shape),
            (with_item(&format!("\"op://v/{SECRET}\"")), item_shape),
            (with_item(&format!("\"op://v/i/s/f/{SECRET}\"")), item_shape),
            (with_item(&format!("\" op://v/i/{SECRET}\"")), item_shape),
            (with_item(&format!("\"op://v/i/{SECRET}\\n\"")), item_shape),
            (with_item(&format!("\"op://v/i/{SECRET}\\tx\"")), item_shape),
            (with_item(&format!("\"op://v//{SECRET}\"")), item_shape),
            (with_item(&format!("\"op://v/i/{SECRET}/\"")), item_shape),
            (with_item("\"\""), item_shape),
            (with_item(&format!("\"OP://v/i/{SECRET}\"")), item_shape),
            (with_item("1"), item_shape),
            (
                "[claude.notion.tokens.my-ws]\nkind = \"personal\"\n[claude.notion.tokens.my_ws]\nkind = \"integration\"\n"
                    .to_string(),
                "[claude.notion.tokens] の次の名前は、同じ変数になります (- は _ に読み替える): my-ws・my_ws → PJP_NOTION_TOKEN_MY_WS",
            ),
        ];
        for (text, want) in cases {
            let e = host(&text).unwrap_err();
            assert!(e.starts_with("h.toml: "), "{e}");
            assert!(e.contains(want), "{text}: {e}");
            assert!(!e.contains(SECRET), "{text}: {e}");
        }
        // item の文は、値を書いてしまったときの直し方を添える
        let e = host(&with_item(&format!("\"{SECRET}\""))).unwrap_err();
        assert!(e.contains("書いた字は出しません"), "{e}");
        assert!(e.contains("token を作り直してください"), "{e}");
    }

    /// TOML の構文の誤りは行と桁とわけだけを出し、行の写しを出さない。名前らしくない知らないキーは字を出さずに数だけを足す (token の値を
    /// 引用符なしで貼った・キーの所に貼ったときに、端末やログへ出さない)
    #[test]
    fn toml_errors_and_unknown_keys_do_not_copy_the_text() {
        const SECRET: &str = "sk-ant-oat01-secret-value-do-not-print";
        let cases: Vec<(String, &str)> = vec![
            (
                format!("[claude.tokens.alt]\nitem = {SECRET}\n"),
                "TOML として読めません (2 行目",
            ),
            (format!("{SECRET}\n"), "TOML として読めません (1 行目"),
            (
                format!("group = \"minimum\"\n{SECRET}\n"),
                "TOML として読めません (2 行目",
            ),
            (
                format!("[claude]\n\"{SECRET}\" = 1\n"),
                "[claude] に知らないキーがあります: ほか 1 個 (書いた字は出しません)",
            ),
            (
                format!("[claude]\n{SECRET} = 1\nnotio = 2\n"),
                "[claude] に知らないキーがあります: notio, ほか 1 個 (書いた字は出しません)",
            ),
            (
                format!("{SECRET} = 1\n"),
                "知らないキーがあります: ほか 1 個 (書いた字は出しません)",
            ),
        ];
        for (text, want) in cases {
            let e = host(&text).unwrap_err();
            assert!(e.starts_with("h.toml: "), "{e}");
            assert!(e.contains(want), "{text}: {e}");
            assert!(!e.contains(SECRET), "{text}: {e}");
            assert!(!e.contains("secret-value"), "{text}: {e}");
        }
        // 名前らしいキーは今までどおり並べる
        let e = host("[claude]\nx = 1").unwrap_err();
        assert!(e.contains("[claude] に知らないキーがあります: x ("), "{e}");
    }

    /// [claude.tokens.<名前>] から ~/.local/state/dotfiles/claude-tokens.json の中身 (Linux の nix/lib/claude-tokens.nix の stateText と同じ
    /// 1 行の JSON) を作る
    #[test]
    fn claude_tokens_json_is_like_nix() {
        let empty = "{\"accounts\":{}}\n";
        assert_eq!(claude_tokens_json(&host("").unwrap().claude_tokens), empty);
        assert_eq!(
            claude_tokens_json(&HostValues::missing(Path::new("h.toml"), groups()).claude_tokens),
            empty
        );
        let h = host(
            "[claude.notion]\nprofile = \"personal\"\n\n[claude.tokens.alt]\n\n[claude.tokens.b2]\nlabel = \"shared.v2_x-1\"\nitem = \"op://Private Vault/My Item/credential\"\n",
        )
        .unwrap();
        assert_eq!(
            claude_tokens_json(&h.claude_tokens),
            "{\"accounts\":{\"alt\":{\"item\":null,\"label\":\"alt\"},\"b2\":{\"item\":\"op://Private Vault/My Item/credential\",\"label\":\"shared.v2_x-1\"}}}\n"
        );
        // [claude.notion] とは混ざらない
        assert_eq!(h.notion.profile.as_deref(), Some("personal"));
        assert_eq!(h.notion.tokens_json(), "{\"tokens\":{}}\n");
        // inline table で書いても同じ
        let inline = host("[claude]\ntokens = { alt = {} }\n").unwrap();
        assert_eq!(
            claude_tokens_json(&inline.claude_tokens),
            "{\"accounts\":{\"alt\":{\"item\":null,\"label\":\"alt\"}}}\n"
        );
    }

    /// 書けない [claude.tokens] は止める。止める文に、規則に合わない名前・label・item・知らないキーの字を出さない
    #[test]
    fn rejects_claude_token_mistakes() {
        const SECRET: &str = "sk-ant-oat01-secret-value-do-not-print";
        let label_shape = "[claude.tokens.alt] の label が、token の呼び名の形ではありません (書いた字は出しません)";
        let item_shape = "[claude.tokens.alt] の item が、欄まで書いた 1Password の参照";
        let name_shape = "[claude.tokens] のキー (アカウントの名前) のうち 1 個が、アカウントの名前の形ではありません (書いた字は出しません)";
        let cases: Vec<(String, &str)> = vec![
            (
                "[claude]\ntokens = 1".to_string(),
                "[claude] の tokens は表で書いてください ([claude.tokens.<アカウントの名前>])",
            ),
            (
                format!("[claude.tokens]\nalt = \"{SECRET}\""),
                "[claude.tokens] の alt は表で書いてください ([claude.tokens.alt] に label と item。どちらも省ける)",
            ),
            ("[claude.tokens.Alt]".to_string(), name_shape),
            ("[claude.tokens.-x]".to_string(), name_shape),
            ("[claude.tokens.\"a b\"]".to_string(), name_shape),
            (
                "[claude.tokens.a23456789012345678901234567890123]".to_string(),
                name_shape,
            ),
            (format!("[claude.tokens.{SECRET}]"), name_shape),
            ("[claude.tokens.account]".to_string(), name_shape),
            ("[claude.tokens.selector]".to_string(), name_shape),
            (
                "[claude.tokens.default]".to_string(),
                "[claude.tokens] の default (素の claude) は Windows のホストの値には書けません",
            ),
            (
                format!("[claude.tokens.alt]\nlable = \"{SECRET}\""),
                "[claude.tokens.alt] に知らないキーが 1 個あります (書けるのは label・item。書いた字は出しません)",
            ),
            (
                format!("[claude.tokens.alt]\n\"{SECRET}\" = 1"),
                "[claude.tokens.alt] に知らないキーが 1 個あります",
            ),
            ("[claude.tokens.alt]\nlabel = \"Main\"".to_string(), label_shape),
            ("[claude.tokens.alt]\nlabel = \"a b\"".to_string(), label_shape),
            ("[claude.tokens.alt]\nlabel = \"\"".to_string(), label_shape),
            (
                "[claude.tokens.alt]\nlabel = \"a2345678901234567890123456789012345678901234567890123456789012345\""
                    .to_string(),
                label_shape,
            ),
            (format!("[claude.tokens.alt]\nlabel = \"{SECRET}\""), label_shape),
            ("[claude.tokens.alt]\nlabel = 1".to_string(), label_shape),
            (format!("[claude.tokens.alt]\nitem = \"{SECRET}\""), item_shape),
            (
                format!("[claude.tokens.alt]\nitem = \"op://v/{SECRET}\""),
                item_shape,
            ),
            ("[claude.tokens.alt]\nitem = \"\"".to_string(), item_shape),
            ("[claude.tokens.alt]\nitem = 1".to_string(), item_shape),
        ];
        for (text, want) in cases {
            let e = host(&text).unwrap_err();
            assert!(e.starts_with("h.toml: "), "{e}");
            assert!(e.contains(want), "{text}: {e}");
            assert!(!e.contains(SECRET), "{text}: {e}");
            assert!(!e.contains("lable"), "{text}: {e}");
        }
        // 受ける形: label は書かなければアカウントの名前、. と _ と - を含む呼び名、セクションのある参照
        let h = host(
            "[claude.tokens.a-b_c]\n[claude.tokens.x]\nlabel = \"m.v2_x-1\"\nitem = \"op://a/b/s/c\"\n",
        )
        .unwrap();
        assert_eq!(h.claude_tokens["a-b_c"].label, "a-b_c");
        assert_eq!(h.claude_tokens["a-b_c"].item, None);
        assert_eq!(h.claude_tokens["x"].label, "m.v2_x-1");
        assert_eq!(h.claude_tokens["x"].item.as_deref(), Some("op://a/b/s/c"));
    }

    #[test]
    fn rejects_mistakes() {
        for (text, want) in [
            (
                "grop = \"x\"",
                "知らないキーがあります: grop (書けるのは group・[tools]・[runner]・[opReason]・[linkPicker]・[pjpd]・[sshd]・[t3Code]・[tailscale]・[power]・[wsl]・[ccPages]・[herdr]・[mq.worker]・[notion]・[claude.tokens]・[agents]・[github.tokens])",
            ),
            (
                "group = \"home\"",
                "group は all・almost・minimum のどれかで書いてください",
            ),
            ("group = 1", "group は"),
            (
                "[tools]\nwindowsNtnn = true",
                "[tools] に知らない道具があります: windowsNtnn",
            ),
            (
                "[tools]\nwindowsNtn = \"yes\"",
                "[tools] の windowsNtn は true か false で書いてください",
            ),
            ("tools = 1", "tools は [tools] の表で書いてください"),
            (
                "[runner]\nenabled = true",
                "[runner] に知らないキーがあります: enabled (書けるのは min_version)",
            ),
            ("runner = true", "runner は [runner] の表で書いてください"),
            (
                "[opReason]\nsshRelayMode = \"always\"",
                "[opReason] の sshRelayMode は per-call か show-only で書いてください: always",
            ),
            (
                "[opReason]\nsshRelayMode = 1",
                "[opReason] の sshRelayMode は per-call か show-only で書いてください",
            ),
            (
                "[opReason]\nmode = \"per-call\"",
                "[opReason] に知らないキーがあります: mode (書けるのは sshRelayMode・installMethod・powershellEntry)",
            ),
            (
                "[opReason]\ninstallMethod = \"winget\"",
                "[opReason] の installMethod は msi か zip で書いてください: winget",
            ),
            (
                "[opReason]\ninstallMethod = 1",
                "[opReason] の installMethod は msi か zip で書いてください",
            ),
            (
                "[opReason]\npowershellEntry = \"yes\"",
                "[opReason] の powershellEntry は true か false で書いてください",
            ),
            (
                "opReason = \"per-call\"",
                "opReason は [opReason] の表で書いてください",
            ),
            (
                "[linkPicker]\ninstallMethod = \"winget\"",
                "[linkPicker] の installMethod は msi か zip で書いてください: winget",
            ),
            (
                "[linkPicker]\ninstallMethod = 1",
                "[linkPicker] の installMethod は msi か zip で書いてください",
            ),
            (
                "[linkPicker]\ndesktopShortcut = \"yes\"",
                "[linkPicker] の desktopShortcut は true か false で書いてください",
            ),
            (
                "[linkPicker]\nuserPath = 1",
                "[linkPicker] の userPath は true か false で書いてください",
            ),
            (
                "[linkPicker]\nmethod = \"zip\"",
                "[linkPicker] に知らないキーがあります: method (書けるのは installMethod・desktopShortcut・userPath)",
            ),
            (
                "[linkPicker]\ninstallMethod = \"zip\"\ndesktopShortcut = true",
                "[linkPicker] の desktopShortcut・userPath を true にできるのは installMethod = \"msi\" のときだけです (zip の link-picker.exe install は、デスクトップのショートカットも PATH の項目も置かない): desktopShortcut",
            ),
            (
                "[linkPicker]\ninstallMethod = \"zip\"\ndesktopShortcut = true\nuserPath = true",
                "installMethod = \"msi\" のときだけです (zip の link-picker.exe install は、デスクトップのショートカットも PATH の項目も置かない): desktopShortcut・userPath",
            ),
            (
                "linkPicker = \"zip\"",
                "linkPicker は [linkPicker] の表で書いてください",
            ),
            (
                "[pjpd]\ninstallMethod = \"winget\"",
                "[pjpd] の installMethod は msi か zip で書いてください: winget",
            ),
            (
                "[pjpd]\ninstallMethod = 1",
                "[pjpd] の installMethod は msi か zip で書いてください",
            ),
            (
                "[pjpd]\njsonDispatcher = \"yes\"",
                "[pjpd] の jsonDispatcher は true か false で書いてください",
            ),
            (
                "[pjpd]\nmethod = \"zip\"",
                "[pjpd] に知らないキーがあります: method (書けるのは installMethod・jsonDispatcher)",
            ),
            ("pjpd = \"zip\"", "pjpd は [pjpd] の表で書いてください"),
            ("sshd = 1", "sshd は [sshd] の表で書いてください"),
            (
                "[sshd]\nkeys = []",
                "[sshd] に知らないキーがあります: keys (書けるのは authorizedKeys・allowUsers・allowFrom・tailnetTcpPorts)",
            ),
            // tailnet から開けるポート: 表でない・ポートの書き方・22 番・送り元の配列・空・tailnet の外・書き方の誤り (末尾の改行も)
            (
                "[sshd]\ntailnetTcpPorts = [8443]",
                "[sshd.tailnetTcpPorts] は、ポートをキーに、送り元の配列を値にした表で書いてください",
            ),
            (
                "[sshd.tailnetTcpPorts]\n0 = [\"100.64.0.10\"]",
                "[sshd.tailnetTcpPorts] の 0: ポートは 1〜65535 の、頭に 0 を付けない 10 進の数で書く",
            ),
            (
                "[sshd.tailnetTcpPorts]\n08443 = [\"100.64.0.10\"]",
                "[sshd.tailnetTcpPorts] の 08443: ポートは 1〜65535 の、頭に 0 を付けない 10 進の数で書く",
            ),
            (
                "[sshd.tailnetTcpPorts]\n65536 = [\"100.64.0.10\"]",
                "[sshd.tailnetTcpPorts] の 65536: ポートは 1〜65535 の",
            ),
            (
                "[sshd.tailnetTcpPorts]\n8443-8444 = [\"100.64.0.10\"]",
                "[sshd.tailnetTcpPorts] の 8443-8444: ポートは 1〜65535 の",
            ),
            (
                "[sshd.tailnetTcpPorts]\n\"8443\\n\" = [\"100.64.0.10\"]",
                "[sshd.tailnetTcpPorts] の 8443\\n: ポートは 1〜65535 の",
            ),
            (
                "[sshd.tailnetTcpPorts]\n22 = [\"100.64.0.10\"]",
                "[sshd.tailnetTcpPorts] の 22: 22 番は sshd のポートで、開けるポートには書けない",
            ),
            (
                "[sshd.tailnetTcpPorts]\n8443 = \"100.64.0.10\"",
                "[sshd.tailnetTcpPorts] の 8443 は送り元の文字列の配列で書いてください (開けないなら、その行を消す)",
            ),
            (
                "[sshd.tailnetTcpPorts]\n8443 = []",
                "[sshd.tailnetTcpPorts] の 8443 の送り元が空です (開けないなら、その行を消す)",
            ),
            (
                "[sshd.tailnetTcpPorts]\n8443 = [1]",
                "[sshd.tailnetTcpPorts] の 8443 の 1 番目が文字列ではありません",
            ),
            (
                "[sshd.tailnetTcpPorts]\n8443 = [\"100.64.0.10\", \"192.0.2.10\"]",
                "[sshd.tailnetTcpPorts] の 8443 の 2 番目: tailnet (100.64.0.0/10・fd7a:115c:a1e0::/48) の中のアドレスか CIDR で書く (外から来るものは拒否の規則が止めるので、書いても届かない): 192.0.2.10",
            ),
            (
                "[sshd.tailnetTcpPorts]\n8443 = [\"100.64.0.10/10\"]",
                "[sshd.tailnetTcpPorts] の 8443 の 1 番目: CIDR のアドレスに、長さより後ろのビットが立っている (範囲の頭のアドレスで書く。sshd が起動しなくなる): 100.64.0.10/10",
            ),
            (
                "[sshd.tailnetTcpPorts]\n8443 = [\"100.64.0.10\\n\"]",
                "[sshd.tailnetTcpPorts] の 8443 の 1 番目: IPv4・IPv6 のアドレスか CIDR として読めない (! * , と空白・% は書けない。名前も書けない): 100.64.0.10\\n",
            ),
            (
                "[sshd]\nallowUsers = \"alice\"",
                "[sshd] の allowUsers は文字列の配列で書いてください (誰も入れないなら [])",
            ),
            (
                "[sshd]\nallowUsers = [1]",
                "[sshd] の allowUsers の 1 番目が文字列ではありません",
            ),
            (
                "[sshd]\nallowUsers = [\"alice\", \"Alice\"]",
                "[sshd] の allowUsers の 2 番目: 英小文字・数字で始まり英小文字・数字・. _ - だけの Windows のユーザー名で書いてください (Windows の sshd はログインの名前を小文字にして比べる): Alice",
            ),
            (
                "[sshd]\nallowUsers = [\"john doe\"]",
                "[sshd] の allowUsers の 1 番目: 英小文字・数字で始まり",
            ),
            (
                "[sshd]\nallowFrom = \"100.64.0.0/10\"",
                "[sshd] の allowFrom は文字列の配列で書いてください (どこからも入れないなら [])",
            ),
            (
                "[sshd]\nallowFrom = [\"100.64.0.0/10\", \"!127.0.0.1\"]",
                "[sshd] の allowFrom の 2 番目: IPv4・IPv6 のアドレスか CIDR として読めない (! * , と空白・% は書けない。名前も書けない): !127.0.0.1",
            ),
            (
                "[sshd]\nallowFrom = [\"100.64.0.0/33\"]",
                "[sshd] の allowFrom の 1 番目: CIDR の長さは IPv4 で 0〜32: 100.64.0.0/33",
            ),
            (
                "[sshd]\nallowFrom = [\"fd7a:115c:a1e0::/129\"]",
                "[sshd] の allowFrom の 1 番目: CIDR の長さは IPv6 で 0〜128",
            ),
            (
                "[sshd]\nallowFrom = [\"100.64.0.1/10\"]",
                "[sshd] の allowFrom の 1 番目: CIDR のアドレスに、長さより後ろのビットが立っている (範囲の頭のアドレスで書く。sshd が起動しなくなる): 100.64.0.1/10",
            ),
            (
                "[sshd]\nallowFrom = [\"100.64.0.0/010\"]",
                "[sshd] の allowFrom の 1 番目: CIDR の長さは、頭に 0 を付けない 10 進の数で書く",
            ),
            (
                "[sshd]\nallowFrom = [true]",
                "[sshd] の allowFrom の 1 番目が文字列ではありません",
            ),
            // 末尾の改行 (Install-Sshd.ps1 の検めも \z で終えて断る。値の改行は \n の字にして出す)
            (
                "[sshd]\nallowUsers = [\"alice\\n\", \"bob\"]",
                "[sshd] の allowUsers の 1 番目: 英小文字・数字で始まり英小文字・数字・. _ - だけの Windows のユーザー名で書いてください (Windows の sshd はログインの名前を小文字にして比べる): alice\\n",
            ),
            (
                "[sshd]\nallowFrom = [\"100.64.0.0/10\\n\", \"127.0.0.1\"]",
                "[sshd] の allowFrom の 1 番目: CIDR の長さは、頭に 0 を付けない 10 進の数で書く: 100.64.0.0/10\\n",
            ),
            (
                "[sshd]\nallowFrom = [\"127.0.0.1\\n\"]",
                "[sshd] の allowFrom の 1 番目: IPv4・IPv6 のアドレスか CIDR として読めない (! * , と空白・% は書けない。名前も書けない): 127.0.0.1\\n",
            ),
            (
                "[sshd]\nauthorizedKeys = \"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKEFAKEFAKE\"",
                "[sshd] の authorizedKeys は文字列の配列で書いてください",
            ),
            (
                "[sshd]\nauthorizedKeys = [1]",
                "[sshd] の authorizedKeys の 1 番目が文字列ではありません",
            ),
            (
                "[sshd]\nauthorizedKeys = [\"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKEFAKEFAKE a\", \"ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKEFAKEFAKE b\\nssh-rsa AAAAB3NzaC1yc2EAAAADFAKEFAKE c\"]",
                "[sshd] の authorizedKeys の 2 番目が改行を含みます",
            ),
            (
                "[sshd]\nauthorizedKeys = [\"from=\\\"100.64.0.1\\\" AAAAC3NzaC1lZDI1NTE5AAAAIFAKEFAKEFAKE herdr\"]",
                "[sshd] の authorizedKeys の 1 番目を authorized_keys の行として読めません",
            ),
            ("= broken", "TOML として読めません"),
        ] {
            let e = host(text).unwrap_err();
            assert!(e.starts_with("h.toml: "), "{e}");
            assert!(e.contains(want), "{text}: {e}");
        }
    }

    /// [sshd] authorizedKeys: 書かなければ None、[] は鍵 0 本、list はその行のまま (from= のオプションが付いてよい)
    #[test]
    fn sshd_keys_follow_the_null_and_list_meanings() {
        assert_eq!(host("").unwrap().sshd_keys, None);
        assert_eq!(host("[sshd]\n").unwrap().sshd_keys, None);
        assert_eq!(
            HostValues::missing(Path::new("h.toml"), groups()).sshd_keys,
            None
        );
        assert_eq!(
            host("[sshd]\nauthorizedKeys = []\n").unwrap().sshd_keys,
            Some(vec![])
        );
        let a = r#"from="100.64.0.1,fd7a:115c:a1e0::1" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKEFAKEFAKEFAKEFAKEFAKE herdr@phone"#;
        let b = "ssh-rsa AAAAB3NzaC1yc2EAAAADAQABFAKE==";
        let text = format!("[sshd]\nauthorizedKeys = [\n  '{a}',\n  '{b}',\n]\n");
        assert_eq!(
            host(&text).unwrap().sshd_keys,
            Some(vec![a.to_string(), b.to_string()])
        );
    }

    /// [sshd] allowUsers・allowFrom: 書かなければ None、[] は 0、list はその値のまま (authorizedKeys と同じ流儀)。片方だけ書いてよい
    #[test]
    fn sshd_allow_values_follow_the_null_and_list_meanings() {
        let h = host("").unwrap();
        assert_eq!((h.sshd_allow_users, h.sshd_allow_from), (None, None));
        let h = host("[sshd]\nauthorizedKeys = []\n").unwrap();
        assert_eq!((h.sshd_allow_users, h.sshd_allow_from), (None, None));
        let h = HostValues::missing(Path::new("h.toml"), groups());
        assert_eq!((h.sshd_allow_users, h.sshd_allow_from), (None, None));
        let h = host("[sshd]\nallowUsers = []\nallowFrom = []\n").unwrap();
        assert_eq!(
            (h.sshd_allow_users, h.sshd_allow_from),
            (Some(vec![]), Some(vec![]))
        );
        let h = host(
            "[sshd]\nallowUsers = [\"alice\", \"b.o_b-2\"]\nallowFrom = [\"100.64.0.0/10\", \"fd7a:115c:a1e0::/48\", \"127.0.0.1\", \"::1\"]\n",
        )
        .unwrap();
        assert_eq!(
            h.sshd_allow_users,
            Some(vec!["alice".to_string(), "b.o_b-2".to_string()])
        );
        assert_eq!(
            h.sshd_allow_from,
            Some(
                ["100.64.0.0/10", "fd7a:115c:a1e0::/48", "127.0.0.1", "::1"]
                    .map(String::from)
                    .to_vec()
            )
        );
        // 片方だけ書けば、もう片方は None (既定)
        let h = host("[sshd]\nallowFrom = [\"100.64.0.1\"]\n").unwrap();
        assert_eq!(h.sshd_allow_users, None);
        assert_eq!(h.sshd_allow_from, Some(vec!["100.64.0.1".to_string()]));
    }

    /// [sshd.tailnetTcpPorts]: 書かなければ None、空の表も None、ポートの小さい順に送り元の list のまま (bare なキーでも "" で囲んだキーでも同じ)
    #[test]
    fn sshd_tailnet_tcp_ports_follow_the_null_and_table_meanings() {
        assert_eq!(host("").unwrap().sshd_tailnet_tcp_ports, None);
        assert_eq!(
            host("[sshd]\nallowFrom = []\n")
                .unwrap()
                .sshd_tailnet_tcp_ports,
            None
        );
        assert_eq!(
            HostValues::missing(Path::new("h.toml"), groups()).sshd_tailnet_tcp_ports,
            None
        );
        assert_eq!(
            host("[sshd.tailnetTcpPorts]\n")
                .unwrap()
                .sshd_tailnet_tcp_ports,
            None
        );
        let h = host(
            "[sshd]\nallowFrom = [\"100.64.0.10\"]\n\n[sshd.tailnetTcpPorts]\n50000 = [\"100.100.0.0/16\"]\n\"8443\" = [\"100.64.0.10\", \"fd7a:115c:a1e0::10\"]\n1 = [\"fd7a:115c:a1e0::/48\"]\n65535 = [\"100.64.0.0/10\"]\n",
        )
        .unwrap();
        assert_eq!(h.sshd_allow_from, Some(vec!["100.64.0.10".to_string()]));
        let ports: Vec<(u16, Vec<String>)> =
            h.sshd_tailnet_tcp_ports.unwrap().into_iter().collect();
        assert_eq!(
            ports,
            vec![
                (1, vec!["fd7a:115c:a1e0::/48".to_string()]),
                (
                    8443,
                    vec!["100.64.0.10".to_string(), "fd7a:115c:a1e0::10".to_string()]
                ),
                (50000, vec!["100.100.0.0/16".to_string()]),
                (65535, vec!["100.64.0.0/10".to_string()]),
            ]
        );
    }

    /// tailnet から開けるポートの送り元: 見本 (win/openssh/fixtures/tailnet-senders.json。Install-Sshd.Tests.ps1 も読む) の ok はどれも通し、
    /// bad はどれも断る (Install-Sshd.ps1 の Test-TailnetAddress と同じ答え)。見本は範囲の境の内と外を持つ
    #[test]
    fn tailnet_senders_follow_the_shared_examples() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("openssh")
            .join("fixtures")
            .join("tailnet-senders.json");
        let text = std::fs::read_to_string(&path).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let list = |key: &str| -> Vec<String> {
            v[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap().to_string())
                .collect()
        };
        let (ok, bad) = (list("ok"), list("bad"));
        assert!(ok.len() >= 10 && bad.len() >= 20, "{ok:?} {bad:?}");
        for s in &ok {
            assert_eq!(tailnet_sender_check(s), Ok(()), "ok なのに断った: {s:?}");
            // 送り元に書ける値は、Match Address にも書ける
            assert_eq!(sshd_from_check(s), Ok(()), "{s:?}");
        }
        for s in &bad {
            assert!(tailnet_sender_check(s).is_err(), "bad なのに通した: {s:?}");
        }
        for edge in ["100.127.255.255", "fd7a:115c:a1e0:ffff:ffff:ffff:ffff:ffff"] {
            assert!(ok.iter().any(|s| s == edge), "{edge}");
        }
        for edge in [
            "100.128.0.0",
            "100.63.255.255",
            "fd7a:115c:a1e1::",
            "100.64.0.10\n",
        ] {
            assert!(bad.iter().any(|s| s == edge), "{edge:?}");
        }
    }

    /// AllowUsers に書けるユーザー名 (Install-Sshd.ps1 の Test-SshdUserName と同じ例)
    #[test]
    fn sshd_user_names() {
        for ok in ["alice", "a.b_c-1", "0day"] {
            assert!(sshd_user_ok(ok), "{ok}");
        }
        for bad in [
            "Alice", "john doe", "a@b", "a*", "", "-a", ".a", "a/b", "a\\b", "ä",
        ] {
            assert!(!sshd_user_ok(bad), "{bad}");
        }
        // 末尾・頭の改行 (Install-Sshd.ps1 の Test-SshdUserName も \z で終えて断る。.NET の $ は末尾の改行の前でも当たる)
        for bad in ["alice\n", "alice\r\n", "\nalice"] {
            assert!(!sshd_user_ok(bad), "{bad:?}");
        }
    }

    /// Match Address に書ける送り元 (Install-Sshd.ps1 の Test-SshdFromAddress と同じ例)
    #[test]
    fn sshd_from_addresses() {
        for ok in [
            "100.64.0.0/10",
            "fd7a:115c:a1e0::/48",
            "127.0.0.1",
            "::1",
            "192.0.2.10",
            "192.0.2.0/24",
            "2001:db8::1",
            "2001:db8::/32",
            "0.0.0.0/0",
            "::ffff:192.0.2.1",
            "100.64.0.1/32",
            "fd7a:115c:a1e0::1/128",
            "FD7A:115C:A1E0::/48",
        ] {
            assert_eq!(sshd_from_check(ok), Ok(()), "{ok}");
        }
        for bad in [
            // 長さの誤り・頭の 0
            "100.64.0.0/33",
            "fd7a:115c:a1e0::/129",
            "100.64.0.0/010",
            "010.0.0.1",
            "100.64.0.0/",
            "100.64.0.0/+10",
            // 範囲の頭でない CIDR
            "100.64.0.1/10",
            "fd7a:115c:a1e0::1/48",
            // 否定・パターン・区切り・空白・ゾーン・名前・欠けた形・空
            "!100.64.0.0/10",
            "*",
            "100.64.*",
            "127.0.0.1,::1",
            " 127.0.0.1",
            "127.0.0.1 ",
            "fe80::1%eth0",
            "example.com",
            "1.2.3",
            "",
            "::ffff:01.2.3.4",
            // 末尾の改行 (Install-Sshd.ps1 の Test-SshdFromAddress も \z で終えて断る)
            "100.64.0.0/10\n",
            "127.0.0.1\n",
            "::1\n",
            "fd7a:115c:a1e0::/48\r\n",
        ] {
            assert!(sshd_from_check(bad).is_err(), "{bad:?}");
        }
    }

    /// authorized_keys の 1 行として読めるか (Install-Sshd.ps1 の Test-AuthorizedKeyLine と同じ見方に、# の行を足したもの)
    #[test]
    fn authorized_key_lines() {
        for ok in [
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKE",
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKE herdr@phone",
            r#"from="100.64.0.1" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKE"#,
            "ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAy= x",
            "sk-ssh-ed25519@openssh.com AAAAGnNrLXNzaC1lZDI1NTE5QG9w x",
        ] {
            assert!(authorized_key_line_ok(ok), "{ok}");
        }
        for bad in [
            "",
            "   ",
            "AAAAC3NzaC1lZDI1NTE5AAAAIFAKE",
            "ssh-ed25519",
            "ssh-ed25519 short",
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKE====",
            "ssh-dss AAAAB3NzaC1kc3MAAACBAFAKE",
            "# ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKE",
            "  # ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKE",
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKE\nssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKE",
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFAKE\r",
        ] {
            assert!(!authorized_key_line_ok(bad), "{bad:?}");
        }
    }

    /// Windows のエディタ (Windows PowerShell 5.1 の Set-Content -Encoding UTF8 など) が付ける頭の BOM は読み飛ばす
    #[test]
    fn leading_bom_is_ignored() {
        let h = host("\u{feff}group = \"all\"\n").unwrap();
        assert_eq!(h.group, "all");
    }

    #[test]
    fn missing_file_is_not_an_error() {
        let t = TempDir::new("host");
        let path = t.path().join("alice@example-host.toml");
        let h = load(&path, groups()).unwrap();
        assert_eq!(h.source, Source::Missing(vec![path.clone()]));
        assert_eq!(h.group, "minimum");
        assert!(h.retired.is_empty());
    }

    #[test]
    fn default_path_is_next_to_the_clone() {
        let repo = Path::new("/g/github.com/pollenjp/dotfiles");
        assert_eq!(
            default_path(repo, None, "alice", "example-host"),
            Path::new("/g/github.com/pollenjp/dotfiles-private")
                .join("win")
                .join("hosts")
                .join("alice@example-host.toml")
        );
    }

    #[test]
    fn rejects_broken_groups_json() {
        let ok = r#"{"version":4,"default":"minimum","groups":{"minimum":{"tools":{"a":false,"b":true}}},"requires":{"a":["b"]},"requiresAny":{"a":[{"tools":["b"],"why":"わけ"}]},"requiresWhy":{"a":{"b":"わけ"}},"skills":{"s":{"windows":["a"],"linux":["x"]}}}"#;
        assert!(Groups::parse(ok).is_ok());
        assert!(Groups::parse("{}").is_err());
        assert!(Groups::parse("not json").is_err());
        // 前の版 (version 1〜3) は読まない
        for old in [1, 2, 3] {
            let text = ok.replace("\"version\":4", &format!("\"version\":{old}"));
            assert!(Groups::parse(&text).is_err(), "{text}");
        }
        let broken = [
            ("\"default\":\"minimum\"", "\"default\":\"x\""),
            ("\"a\":false", "\"a\":1"),
            // requires・requiresAny・skills の道具は groups の tools にある名前で、並びは文字列の配列
            (
                "\"requires\":{\"a\":[\"b\"]}",
                "\"requires\":{\"a\":[\"c\"]}",
            ),
            (
                "\"requires\":{\"a\":[\"b\"]}",
                "\"requires\":{\"c\":[\"b\"]}",
            ),
            ("\"requires\":{\"a\":[\"b\"]}", "\"requires\":{\"a\":\"b\"}"),
            ("\"requires\":{\"a\":[\"b\"]},", ""),
            (
                "\"requiresAny\":{\"a\":[{\"tools\":[\"b\"],\"why\":\"わけ\"}]}",
                "\"requiresAny\":{\"a\":[{\"tools\":[\"c\"],\"why\":\"わけ\"}]}",
            ),
            (
                "\"requiresAny\":{\"a\":[{\"tools\":[\"b\"],\"why\":\"わけ\"}]}",
                "\"requiresAny\":{\"a\":[{\"tools\":[],\"why\":\"わけ\"}]}",
            ),
            (
                "\"skills\":{\"s\":{\"windows\":[\"a\"]",
                "\"skills\":{\"s\":{\"windows\":[\"c\"]",
            ),
            (
                "\"skills\":{\"s\":{\"windows\":[\"a\"]",
                "\"skills\":{\"s\":{\"windows\":[1]",
            ),
            (
                ",\"skills\":{\"s\":{\"windows\":[\"a\"],\"linux\":[\"x\"]}}",
                "",
            ),
            // わけは要る道具の表と同じ組の文字列
            (
                "\"requiresWhy\":{\"a\":{\"b\":\"わけ\"}}",
                "\"requiresWhy\":{\"a\":{\"c\":\"わけ\"}}",
            ),
            (
                "\"requiresWhy\":{\"a\":{\"b\":\"わけ\"}}",
                "\"requiresWhy\":{\"a\":{\"b\":1}}",
            ),
        ];
        for (from, to) in broken {
            let text = ok.replace(from, to);
            assert_ne!(text, ok, "{from}");
            assert!(Groups::parse(&text).is_err(), "{text}");
        }
        // わけの無い組は読める (文にわけを添えない)
        assert!(Groups::parse(&ok.replace("{\"a\":{\"b\":\"わけ\"}}", "{}")).is_ok());
    }

    #[test]
    fn min_version_allows_equal_or_newer_clone() {
        let g = Groups::embedded().unwrap();
        let toml = "group = \"minimum\"\n[runner]\nmin_version = \"1.0.0\"\n";
        let h = parse_with_version(toml, Path::new("h.toml"), g.clone(), Some("1.0.0")).unwrap();
        assert_eq!(h.min_version.as_deref(), Some("1.0.0"));
        assert!(h.retired.is_empty());
        let h2 = parse_with_version(toml, Path::new("h.toml"), g, Some("1.2.3")).unwrap();
        assert_eq!(h2.min_version.as_deref(), Some("1.0.0"));
    }

    /// 未知の [tools] キーや未知のトップレベルキーと同時に未来の min_version が書かれている場合、
    /// 未知キーエラーではなく min_version 不足の更新案内を優先して出す
    #[test]
    fn min_version_runs_before_unknown_key_checks() {
        let g = Groups::embedded().unwrap();
        let toml = "\
futureTopLevel = true
group = \"minimum\"

[tools]
futureBrandNewTool = true

[runner]
min_version = \"9.0.0\"
futureRunnerKey = true
";
        let err = parse_with_version(toml, Path::new("h.toml"), g, Some("1.0.0")).unwrap_err();
        assert!(
            err.contains("このホスト定義には dotfiles v9.0.0 以上が必要です (現在の clone は v1.0.0)。dotfiles --self-update apply を実行してください"),
            "{err}"
        );
        assert!(!err.contains("知らないキー"), "{err}");
        assert!(!err.contains("知らない道具"), "{err}");
    }

    #[test]
    fn min_version_rejects_invalid_format() {
        let g = Groups::embedded().unwrap();
        let err = parse_with_version(
            "[runner]\nmin_version = \"v1.0.0\"\n",
            Path::new("h.toml"),
            g.clone(),
            Some("1.0.0"),
        )
        .unwrap_err();
        assert!(err.contains("SemVer"), "{err}");
        let err2 = parse_with_version(
            "[runner]\nmin_version = 1\n",
            Path::new("h.toml"),
            g,
            Some("1.0.0"),
        )
        .unwrap_err();
        assert!(err2.contains("文字列"), "{err2}");
    }

    /// [runner] enable はやめた設定: true・false・bool でない値のどれでも止めずに読み、消すように知らせる (false と bool でない値は効かないと
    /// 添える)。[runner] が無ければ知らせない。min_version は enable と並べても読め、[runner] の知らないキーは今までどおり誤り
    #[test]
    fn runner_enable_is_retired() {
        let tail = "h.toml の [runner] から enable の行を消してください";
        for (text, want) in [
            (
                "[runner]\nenable = true\n",
                "[runner] enable はやめた設定です (runner がいつも Windows の手順を全部揃える)。",
            ),
            (
                "[runner]\nenable = false\n",
                "[runner] enable はやめた設定です (runner がいつも Windows の手順を全部揃える。false はもう効かない)。",
            ),
            (
                "[runner]\nenable = 1\n",
                "[runner] enable はやめた設定です (runner がいつも Windows の手順を全部揃える。書いた値は効かない)。",
            ),
            (
                "[runner]\nenable = \"yes\"\n",
                "[runner] enable はやめた設定です (runner がいつも Windows の手順を全部揃える。書いた値は効かない)。",
            ),
        ] {
            let h = host(text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
            assert_eq!(h.retired, vec![format!("{want}{tail}")], "{text:?}");
        }
        assert!(host("").unwrap().retired.is_empty());
        assert!(host("group = \"all\"\n").unwrap().retired.is_empty());
        assert!(host("[runner]\n").unwrap().retired.is_empty());

        let h = host("[runner]\nenable = true\nmin_version = \"1.0.0\"\n").unwrap();
        assert_eq!(h.min_version.as_deref(), Some("1.0.0"));
        assert_eq!(h.retired.len(), 1);
        let h = host("[runner]\nmin_version = \"1.0.0\"\n").unwrap();
        assert_eq!(h.min_version.as_deref(), Some("1.0.0"));
        assert!(h.retired.is_empty());

        let e = host("[runner]\nenable = true\nenabled = true\n").unwrap_err();
        assert!(
            e.contains("[runner] に知らないキーがあります: enabled (書けるのは min_version)"),
            "{e}"
        );
    }

    /// [tools] windowsVsCode はやめた設定: true・false・bool でない値のどれでも止めずに読み、消すように知らせる (overrides には入れない)。
    /// ほかの有効な道具と並べても読め、[tools] の知らない道具は今までどおり誤り
    #[test]
    fn tools_windows_vscode_is_retired() {
        let tail = "h.toml の [tools] から windowsVsCode の行を消してください";
        for (text, want) in [
            (
                "[tools]\nwindowsVsCode = true\n",
                "[tools] windowsVsCode はやめた設定です (Visual Studio Code は OpenTofu の module \"vscode\" 専用に移行)。",
            ),
            (
                "[tools]\nwindowsVsCode = false\n",
                "[tools] windowsVsCode はやめた設定です (Visual Studio Code は OpenTofu の module \"vscode\" 専用に移行)。",
            ),
            (
                "[tools]\nwindowsVsCode = \"yes\"\n",
                "[tools] windowsVsCode はやめた設定です (Visual Studio Code は OpenTofu の module \"vscode\" 専用に移行。書いた値は効かない)。",
            ),
            (
                "[tools]\nwindowsVsCode = 1\n",
                "[tools] windowsVsCode はやめた設定です (Visual Studio Code は OpenTofu の module \"vscode\" 専用に移行。書いた値は効かない)。",
            ),
        ] {
            let h = host(text).unwrap_or_else(|e| panic!("{text:?}: {e}"));
            assert_eq!(h.retired, vec![format!("{want}{tail}")], "{text:?}");
            assert!(!h.overrides.contains_key("windowsVsCode"), "{text:?}");
        }

        let h = host("[tools]\nwindowsVsCode = true\nwindowsTypeClipboard = true\n").unwrap();
        assert!(h.tool("windowsTypeClipboard"));
        assert_eq!(h.retired.len(), 1);

        let h = host("[tools]\nwindowsVsCode = true\n[runner]\nenable = true\n").unwrap();
        assert_eq!(h.retired.len(), 2);

        let e = host("[tools]\nwindowsVsCode = true\nwindowsUnknownTool = true\n").unwrap_err();
        assert!(
            e.contains("[tools] に知らない道具があります: windowsUnknownTool"),
            "{e}"
        );
    }

    #[test]
    fn agents_pr_assignee_parses_and_validates() {
        assert_eq!(host("").unwrap().pr_assignee, None);
        assert_eq!(host("[agents]\n").unwrap().pr_assignee, None);
        assert_eq!(pr_assignee_json(None), "{\"assignee\":null}\n");
        assert_eq!(
            pr_assignee_json(Some("alice")),
            "{\"assignee\":\"alice\"}\n"
        );
        for valid in [
            "@me",
            "a",
            "1",
            "alice",
            "Alice-1",
            "a23456789012345678901234567890123456789",
        ] {
            let h = host(&format!("[agents]\nprAssignee = \"{valid}\"\n")).unwrap();
            assert_eq!(h.pr_assignee.as_deref(), Some(valid));
        }
        for bad in [
            "agents = 1",
            "[agents]\nfoo = \"x\"",
            "[agents]\nprAssignee = 1",
            "[agents]\nprAssignee = \"\"",
            "[agents]\nprAssignee = \"-alice\"",
            "[agents]\nprAssignee = \"alice-\"",
            "[agents]\nprAssignee = \"a_b\"",
            "[agents]\nprAssignee = \"@other\"",
            "[agents]\nprAssignee = \"alice bob\"",
            "[agents]\nprAssignee = \"a234567890123456789012345678901234567890\"",
            "[agents]\ngitViaGh = \"true\"",
            "[agents]\ngitViaGh = 1",
        ] {
            assert!(host(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn agents_git_via_gh_defaults_to_windows_gh_and_allows_override() {
        assert_eq!(git_via_gh_json(true), "{\"enable\":true}\n");
        assert_eq!(git_via_gh_json(false), "{\"enable\":false}\n");
        // 未指定時は tools.windowsGh に従う (minimum は false、all / almost / windowsGh = true は true)
        assert!(!host("").unwrap().git_via_gh());
        assert!(!host("group = \"minimum\"\n").unwrap().git_via_gh());
        assert!(host("group = \"almost\"\n").unwrap().git_via_gh());
        assert!(host("group = \"all\"\n").unwrap().git_via_gh());
        assert!(host("[tools]\nwindowsGh = true\n").unwrap().git_via_gh());
        // [agents] gitViaGh で明示上書きできる
        let h_on = host("[agents]\ngitViaGh = true\n").unwrap();
        assert_eq!(h_on.git_via_gh_override, Some(true));
        assert!(h_on.git_via_gh());
        let h_off = host("group = \"all\"\n[agents]\ngitViaGh = false\n").unwrap();
        assert_eq!(h_off.git_via_gh_override, Some(false));
        assert!(!h_off.git_via_gh());
    }

    #[test]
    fn github_tokens_json_and_secret_safe_errors() {
        assert_eq!(
            github_tokens_json(&host("").unwrap().github_tokens),
            "{\"hosts\":{}}\n"
        );
        let h = host(
            "[github.tokens.\"github.com\"]\naccount = \"BotUser-1\"\nitem = \"op://v/i/f\"\n",
        )
        .unwrap();
        assert_eq!(
            github_tokens_json(&h.github_tokens),
            "{\"hosts\":{\"github.com\":{\"account\":\"BotUser-1\",\"item\":\"op://v/i/f\",\"label\":\"botuser-1\"}}}\n"
        );
        let h2 = host(
            "[github.tokens.\"ghe.example.co.jp\"]\naccount = \"bot-user\"\nlabel = \"ghe.bot_1-x\"\n",
        )
        .unwrap();
        assert_eq!(
            github_tokens_json(&h2.github_tokens),
            "{\"hosts\":{\"ghe.example.co.jp\":{\"account\":\"bot-user\",\"item\":null,\"label\":\"ghe.bot_1-x\"}}}\n"
        );

        let fake_ghp = "ghp_000000000000000000000000000000000000";
        let fake_pat = "github_pat_000000000000000000000000000000000000";
        for bad in [
            format!("[github.tokens.\"{fake_ghp}\"]\naccount = \"bot-user\"\n"),
            format!("[github.tokens.\"github.com\"]\naccount = \"{fake_ghp}\"\n"),
            format!(
                "[github.tokens.\"github.com\"]\naccount = \"bot-user\"\nlabel = \"{fake_ghp}\"\n"
            ),
            format!(
                "[github.tokens.\"github.com\"]\naccount = \"bot-user\"\nlabel = \"{fake_pat}\"\n"
            ),
            format!(
                "[github.tokens.\"github.com\"]\naccount = \"bot-user\"\nitem = \"{fake_ghp}\"\n"
            ),
            format!(
                "[github.tokens.\"github.com\"]\naccount = \"bot-user\"\ntoken = \"{fake_ghp}\"\n"
            ),
            format!("[github.tokens]\n\"github.com\" = \"{fake_ghp}\"\n"),
        ] {
            let err = host(&bad).unwrap_err();
            assert!(!err.contains(fake_ghp), "leaked ghp in {err}");
            assert!(!err.contains(fake_pat), "leaked pat in {err}");
        }
        // ドット付きホスト名のクォート忘れ ([github.tokens.github.com]) も弾く
        assert!(host("[github.tokens.github.com]\naccount = \"bot-user\"\n").is_err());
    }
}
