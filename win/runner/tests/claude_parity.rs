//! runner が Windows の Claude Code に書くものを、Linux の home/modules/claude.nix の値と突き合わせる。
//!
//! ## 確かめること
//!
//! - claude-notion.json の中身が、Linux の claude.nix が sandbox のホスト (nix/hosts/default.nix) に書くものと同じバイト列。さらに、いろいろな値
//!   (routes・override の入れ子・小数・真偽値・配列・profile の null) で、同じ値の Nix の `builtins.toJSON` (claude.nix の
//!   `builtins.toJSON { inherit profile routes override; } + "\n"`) と同じバイト列
//! - settings.json の env に足す git の組 (並びも) と名前 (plugin を https で取る印・feedback の送信を止める印) の値が、Linux の claude.nix が
//!   sandbox のホストに書く claude-env.json の gitConfig と vars と同じ。名前は、片方だけにあるもの (Linux だけの CLAUDE_CODE_SHELL と
//!   Windows だけの GCM_INTERACTIVE・CLAUDE_CODE_USE_POWERSHELL_TOOL) を除いて過不足なく揃う (片方にだけ足すと落ちる)
//! - notion-tokens.json の中身 (ホストの値の [claude.notion.tokens]) が、同じ宣言の Linux の nix/lib/notion-tokens.nix の stateText と同じバイト列
//!   (宣言なし・item の null・セクションのある参照・空白と ASCII でない字の参照・- のある名前)。宣言を止めるか通すかが、同じ宣言の
//!   notion-tokens.nix の assertions と同じ (名前の形・item の形・同じ変数になる 2 つの名前。kind は Nix の型 (enum) が見るので、ここでは
//!   比べず単体の試験で見る)
//! - claude-tokens.json の中身 (ホストの値の [claude.tokens]) が、同じ宣言の Linux の nix/lib/claude-tokens.nix の stateText と同じバイト列
//!   (宣言なし・label を省く (アカウントの名前)・. _ - のある呼び名・item の null・セクションのある参照)。宣言を止めるか通すかが、同じ宣言の
//!   claude-tokens.nix の assertions と同じ (名前の形・32 字・sk-ant-・account・selector・label の形・64 字・item の形と、tokens や名前ごとの値が
//!   表でない・知らないキー・label が文字列でない。Nix の option の型は anything で、形は assertions だけが見る)。違うのは素の claude の
//!   default だけ (Nix は通し、Windows は止める。Windows の素の claude は token を読まない)
//!
//! - 既定のアカウントの名前 (steps::claude_accounts::DEFAULT_ACCOUNTS) が、Linux の claude.nix が sandbox のホストに書く claude-accounts.json と
//!   同じ並び (claude-account の既定の personal・work)
//! - 宣言のある既定のアカウント (token のアカウントにするもの。accounts::token_defaults が runner の書く claude-tokens.json から読む) が、同じ
//!   宣言の Linux の claude.nix が claude-account の package に渡す tokenDefaults (lib.mkHome で組んだ作り物のホストの passthru) と同じ並び
//!   (dotfiles-private の ADR 136・150)
//! - agent-selector (nix/pkgs/agent-selector) が Windows で並べる既定のアカウント (WINDOWS_DEFAULT_ACCOUNTS) とアカウントに使えない名前
//!   (RESERVED) が、runner の DEFAULT_ACCOUNTS・accounts::RESERVED と同じ並び (selector は別の crate なので、源の const の行を読む。nix は要らない)
//! - 略語 c・cs・claude-selector・a・agy-selector・x・codex-selector の中身が、fish の abbr (nix/home/modules/fish.nix)・bash の alias
//!   (bash.nix)・PowerShell の function (win/powershell/dotfiles.ps1) で同じ (`agent-selector <claude|agy|codex>`)。`as` は作らない。
//!   PowerShell の略語の表と function は win/powershell/dotfiles.Tests.ps1 が突き合わせる。herdr-app の prefix の mod が直に起こす claude の引数は
//!   steps::herdr_app_keys の試験 claude_argv_matches_selector_default が selector の既定と突き合わせる
//! - 略語が呼ぶ agent-selector が、fish (nix/pkgs/agent-selector/shell/agent-selector.fish。home の modules/agent-selector.nix が置く)・bash
//!   (同じ dir の agent-selector.sh)・PowerShell (dotfiles.ps1) のどれでも、selector に `--emit-line` を付けて組み立てた 1 行を受け取り、
//!   history に入れてから打つ function (fish は history append、bash は改行の無い行を history -s、PowerShell は CR の無い行を
//!   PSReadLine の AddToHistory)。振る舞いは nix/tests/agent-selector-history.test.sh と dotfiles.Tests.ps1 が見る
//!
//! - skill の対象のエージェント (`metadata.pjp-targets`) を、Linux の Nix の評価 (nix/lib/skill-targets.nix。home-manager が配る skill を
//!   評価のときに選ぶ小さな読み手) と runner (pjp-render の skill_targets) が同じに読む (render そのものは両方とも pjp-render の 1 つの実装)。
//!   `@host` を決めるホストの値 (agent_render::host_of。ホストの値の [tools] の onePassword・privateSkills・devTracker と、いつも off の videoAutoStart) が、同じ値の Linux の
//!   dotfiles.onePassword.enable・privateSkills.enable・devTracker.enable (lib.mkHome で組んだ作り物のホスト) と同じ (on・off・グループ all の既定)
//!
//! nix-instantiate か nix が PATH に無ければ飛ばす (Windows の CI など)。`DOTFILES_WIN_NIX_PARITY=1` なら飛ばさずに落ちる (CI の Linux の job)。

mod common;

use common::{TempDir, which};
use dotfiles_win::host::{
    Groups, claude_tokens_json, git_via_gh_json, github_tokens_json, parse, pr_assignee_json,
};
use dotfiles_win::steps::claude_accounts::DEFAULT_ACCOUNTS;
use dotfiles_win::steps::claude_env::{GIT_CONFIG, VARS};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// Linux の claude.nix が sandbox のホスト (nix/hosts/default.nix) に書く `~/.local/state/dotfiles/<name>` の中身 (flake を `path:` で評価する。
/// 素のパスだと repo 全体を /nix/store へ写す)
fn sandbox_file(name: &str) -> String {
    let flake = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("nix")
        .canonicalize()
        .unwrap();
    let attr = format!(
        "path:{}#homeConfigurations.sandbox.config.home.file.\".local/state/dotfiles/{name}\".text",
        flake.display()
    );
    let out = Command::new("nix")
        .args(["eval", "--raw"])
        .arg(&attr)
        .output()
        .expect("nix を起こせない");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// settings.json の env に足す git の組と名前が、Linux の claude.nix の claude-env.json (gitConfigBase と git-via-gh の組・vars) と同じ
#[test]
fn git_config_matches_claude_nix() {
    if !nix_available() {
        return;
    }
    let env: serde_json::Value = serde_json::from_str(&sandbox_file("claude-env.json")).unwrap();
    let linux: Vec<(String, String)> = env["gitConfig"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["k"].as_str().unwrap().to_string(),
                p["v"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    let ours: Vec<(String, String)> = GIT_CONFIG
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    assert_eq!(ours, linux);
    // env の名前と値は Linux の vars と同じ (sandbox のホストは gitViaGh が on なので、Linux の vars に全部の名前が入る)。CLAUDE_CODE_SHELL
    // (Bash tool の shell) は Linux だけ、GCM_INTERACTIVE (Git Credential Manager に窓を出させない) と CLAUDE_CODE_USE_POWERSHELL_TOOL
    // (PowerShell の tool を有効にする。Linux では opt-in で pwsh 7 が要る) は Windows だけ
    let linux_vars: BTreeMap<String, String> = env["vars"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(k, _)| k.as_str() != "CLAUDE_CODE_SHELL")
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_string()))
        .collect();
    let our_vars: BTreeMap<String, String> = VARS
        .iter()
        .filter(|(k, _)| !matches!(*k, "GCM_INTERACTIVE" | "CLAUDE_CODE_USE_POWERSHELL_TOOL"))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    assert_eq!(our_vars, linux_vars);
}

/// notion.json の中身が、Linux の agents.nix が sandbox のホストに書くものと同じ (同じ profile のとき)
#[test]
fn notion_json_matches_claude_nix() {
    if !nix_available() {
        return;
    }
    let linux = sandbox_file("notion.json");
    let v: serde_json::Value = serde_json::from_str(&linux).unwrap();
    let toml_text = match v["profile"].as_str() {
        Some(p) => format!("[notion]\nprofile = \"{p}\"\n"),
        None => String::new(),
    };
    assert_eq!(runner_json(&toml_text), linux);
    // 後方互換の [claude.notion] でも同じ JSON になる
    let legacy_toml = match v["profile"].as_str() {
        Some(p) => format!("[claude.notion]\nprofile = \"{p}\"\n"),
        None => String::new(),
    };
    assert_eq!(runner_json(&legacy_toml), linux);
}

/// 既定のアカウントの名前が、Linux の claude.nix の accounts (claude-accounts.json) と同じ並び
#[test]
fn default_accounts_match_claude_nix() {
    if !nix_available() {
        return;
    }
    let linux: Vec<String> = serde_json::from_str(&sandbox_file("claude-accounts.json")).unwrap();
    assert_eq!(
        linux,
        dotfiles_win::steps::claude_accounts::DEFAULT_ACCOUNTS.to_vec()
    );
}

/// agent-selector が Windows で並べる既定のアカウントと、アカウントに使えない名前が、runner のものと同じ並び
#[test]
fn agent_selector_accounts_match_runner() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("nix")
        .join("pkgs")
        .join("agent-selector")
        .join("src")
        .join("accounts.rs");
    let src = std::fs::read_to_string(&path).unwrap();
    // `pub const <name>: [&str; N] = ["…", "…"];` の "…" を並びのまま拾う (Windows の checkout の CRLF は lines が外す)
    let names = |name: &str| -> Vec<String> {
        let head = format!("pub const {name}: ");
        let line = src
            .lines()
            .find(|l| l.starts_with(&head))
            .unwrap_or_else(|| panic!("{} に {name} が無い", path.display()));
        let (_, value) = line.split_once('=').unwrap();
        value
            .split('"')
            .skip(1)
            .step_by(2)
            .map(str::to_string)
            .collect()
    };
    assert_eq!(
        names("WINDOWS_DEFAULT_ACCOUNTS"),
        dotfiles_win::steps::claude_accounts::DEFAULT_ACCOUNTS.to_vec()
    );
    assert_eq!(names("RESERVED"), dotfiles_win::accounts::RESERVED.to_vec());
}

/// 略語 c・cs・claude-selector・a・agy-selector・x・codex-selector の中身が fish・bash・PowerShell で同じであり、`as` は作らない
#[test]
fn agent_selector_abbrs_match_everywhere() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let read = |rel: &[&str]| {
        let path = rel.iter().fold(repo.clone(), |p, s| p.join(s));
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} が読めない ({e})", path.display()))
    };
    let expected = [
        ("c", "agent-selector claude"),
        ("cs", "agent-selector claude"),
        ("claude-selector", "agent-selector claude"),
        ("a", "agent-selector agy"),
        ("agy-selector", "agent-selector agy"),
        ("x", "agent-selector codex"),
        ("codex-selector", "agent-selector codex"),
    ];
    let ps = read(&["win", "powershell", "dotfiles.ps1"]);
    for file in ["fish.nix", "bash.nix"] {
        let text = read(&["nix", "home", "modules", file]);
        for (name, want) in expected {
            let head = format!("{name} = \"");
            let got: Vec<&str> = text
                .lines()
                .filter_map(|l| l.trim().strip_prefix(head.as_str())?.strip_suffix("\";"))
                .collect();
            assert_eq!(got, [want], "{file} の {name}");
        }
        // `as` は /usr/bin/as (GNU assembler) と衝突するため絶対に作らない
        let has_as = text
            .lines()
            .any(|l| l.trim().starts_with("as = \"") || l.trim().starts_with("\"as\" = \""));
        assert!(!has_as, "{file} に as がある");
    }
    for (name, want) in expected {
        let head = format!("function {name} {{ ");
        let got: Vec<&str> = ps
            .lines()
            .filter_map(|l| l.strip_prefix(head.as_str())?.strip_suffix(" @args }"))
            .collect();
        assert_eq!(got, [want], "dotfiles.ps1 の function {name}");
    }
    assert!(
        !ps.lines().any(|l| l.starts_with("function as {")),
        "dotfiles.ps1 に function as がある"
    );
}

/// 略語が呼ぶ agent-selector は、fish・bash・PowerShell のどれでも、selector に `--emit-line` を付けて組み立てた 1 行を受け取り、
/// その shell の history に入れてから打つ function (振る舞いは nix/tests/agent-selector-history.test.sh と win/powershell/dotfiles.Tests.ps1)
#[test]
fn agent_selector_history_functions_match_everywhere() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let read = |rel: &[&str]| {
        let path = rel.iter().fold(repo.clone(), |p, s| p.join(s));
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} が読めない ({e})", path.display()))
            .replace("\r\n", "\n")
    };
    // selector の option の名前 (src/app.rs の使い方)
    let app = read(&["nix", "pkgs", "agent-selector", "src", "app.rs"]);
    assert!(
        app.contains("--emit-line <FILE>"),
        "agent-selector に --emit-line が無い"
    );
    // home の module が、fish と bash の function を置く
    let module = read(&["nix", "home", "modules", "agent-selector.nix"]);
    for want in [
        "\"fish/functions/agent-selector.fish\".source",
        "../../pkgs/agent-selector/shell/agent-selector.fish",
        "programs.bash.initExtra",
        "../../pkgs/agent-selector/shell/agent-selector.sh",
    ] {
        assert!(module.contains(want), "agent-selector.nix に {want} が無い");
    }
    // どの shell の function も、selector に --emit-line を付けて呼び、history に入れてから打つ (入れない行の決まりは shell ごと)
    let shells = [
        (
            "agent-selector.fish",
            read(&[
                "nix",
                "pkgs",
                "agent-selector",
                "shell",
                "agent-selector.fish",
            ]),
            vec![
                "function agent-selector ",
                "command agent-selector --emit-line $file $argv",
                "builtin history append -- $line",
                "eval $line",
            ],
        ),
        (
            "agent-selector.sh",
            read(&[
                "nix",
                "pkgs",
                "agent-selector",
                "shell",
                "agent-selector.sh",
            ]),
            vec![
                "agent-selector() {",
                "command agent-selector --emit-line \"${file}\" \"$@\"",
                "if [[ ${line} != *$'\\n'* ]]; then",
                "history -s -- \"${line}\"",
                "eval \"${line}\"",
            ],
        ),
        (
            "dotfiles.ps1",
            read(&["win", "powershell", "dotfiles.ps1"]),
            vec![
                "function agent-selector {",
                "& $exe --emit-line $file @args",
                "if (-not $line.Contains(\"`r\")) {",
                "[Microsoft.PowerShell.PSConsoleReadLine]::AddToHistory($Line)",
                "Invoke-Expression $line",
            ],
        ),
    ];
    for (name, text, wants) in shells {
        for want in wants {
            assert!(text.contains(want), "{name} に {want} が無い");
        }
    }
}

fn nix_available() -> bool {
    let found = which("nix-instantiate").is_some() && which("nix").is_some();
    if !found && std::env::var("DOTFILES_WIN_NIX_PARITY").as_deref() == Ok("1") {
        panic!("DOTFILES_WIN_NIX_PARITY=1 なのに nix-instantiate か nix が PATH にありません");
    }
    found
}

/// Nix の式 `attrs` (profile・routes・override を持つ attrset) を `builtins.toJSON … + "\n"` にした文字列。
fn nix_json(attrs: &str) -> String {
    let expr = format!("builtins.toJSON ({attrs}) + \"\\n\"");
    let out = Command::new("nix-instantiate")
        .args(["--eval", "--strict", "--json", "-E"])
        .arg(&expr)
        .output()
        .expect("nix-instantiate を起こせない");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice::<String>(&out.stdout)
        .expect("nix-instantiate の出力が JSON の文字列でない")
}

fn runner_json(toml_text: &str) -> String {
    parse(toml_text, Path::new("h.toml"), Groups::embedded().unwrap())
        .unwrap()
        .notion
        .json()
}

/// Linux の nix/lib/notion-tokens.nix (`nt`。lib は flake の nixpkgs のもの) を使う Nix の式 `expr` を評価した JSON。flake は `path:` で読む
/// (素のパスだと repo 全体を /nix/store へ写す)
fn notion_tokens_nix(expr: &str) -> serde_json::Value {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("nix")
        .canonicalize()
        .unwrap();
    let dir = dir.to_str().unwrap();
    let full = format!(
        "let flake = builtins.getFlake \"path:{dir}\"; lib = flake.inputs.nixpkgs.lib; nt = import (/. + \"{dir}/lib/notion-tokens.nix\") {{ inherit lib; }}; in {expr}"
    );
    let out = Command::new("nix")
        .args(["eval", "--impure", "--json", "--expr"])
        .arg(&full)
        .output()
        .expect("nix を起こせない");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("nix eval の出力が JSON でない")
}

/// Nix の文字列の literal (`"…"`。\ と " と $ と改行・タブ・CR を逃がす)
fn nix_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// TOML の basic string の literal (`"…"`。\ と " と改行・タブ・CR を逃がす)
fn toml_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 宣言 (名前・種類・item) を、ホストの値の TOML と Nix の attrset にする
fn token_decls(decls: &[(&str, &str, Option<&str>)]) -> (String, String) {
    let mut toml_text = String::new();
    let mut nix = String::from("{ ");
    for (name, kind, item) in decls {
        toml_text.push_str(&format!(
            "[claude.notion.tokens.{}]\nkind = \"{kind}\"\n",
            toml_str(name)
        ));
        if let Some(i) = item {
            toml_text.push_str(&format!("item = {}\n", toml_str(i)));
        }
        nix.push_str(&format!(
            "{} = {{ kind = \"{kind}\"; item = {}; }}; ",
            nix_str(name),
            item.map_or("null".to_string(), nix_str)
        ));
    }
    nix.push('}');
    (toml_text, nix)
}

/// notion-tokens.json の中身が、同じ宣言の Linux の notion-tokens.nix の stateText と同じバイト列
#[test]
fn notion_tokens_json_matches_nix() {
    if !nix_available() {
        return;
    }
    let cases: Vec<Vec<(&str, &str, Option<&str>)>> = vec![
        vec![],
        vec![("personal", "personal", None)],
        vec![
            ("personal", "personal", Some("op://vvvv/iiii/ffff")),
            ("my-ws", "integration", None),
            (
                "sec_1",
                "integration",
                Some("op://Private Vault/My Item/s1/credential"),
            ),
            ("0w", "personal", Some("op://金庫/項目/欄 ")),
        ],
    ];
    let mut ours = Vec::new();
    let mut nix_list = String::from("map nt.stateText [ ");
    for decls in &cases {
        let (toml_text, nix) = token_decls(decls);
        ours.push(
            parse(&toml_text, Path::new("h.toml"), Groups::embedded().unwrap())
                .unwrap()
                .notion
                .tokens_json(),
        );
        nix_list.push_str(&format!("({nix}) "));
    }
    nix_list.push(']');
    let linux: Vec<String> = serde_json::from_value(notion_tokens_nix(&nix_list)).unwrap();
    assert_eq!(ours, linux);
    assert_eq!(linux[0], "{\"tokens\":{}}\n");
}

/// 宣言を止めるか通すかが、同じ宣言の Linux の notion-tokens.nix の assertions (どれも true なら通す) と同じ
#[test]
fn notion_tokens_rejects_like_nix() {
    if !nix_available() {
        return;
    }
    let p = |name: &'static str| vec![(name, "personal", None)];
    let item = |i: &'static str| vec![("personal", "personal", Some(i))];
    let cases: Vec<Vec<(&str, &str, Option<&str>)>> = vec![
        p("personal"),
        p("0a"),
        p("a-b_c"),
        p("Personal"),
        p("-x"),
        p("_x"),
        p("a b"),
        p("a.b"),
        item("op://a/b/c"),
        item("op://a/b/s/c"),
        item("op://Private Vault/My Item/credential"),
        item("op://金庫/項目/欄"),
        item("op://a/b/c "),
        item("ntn_not_a_reference"),
        item("op://a/b"),
        item("op://a/b/c/d/e"),
        item(" op://a/b/c"),
        item("op://a/b/c\n"),
        item("op://a/b/c\tx"),
        item("op://a//c"),
        item("op://a/b/c/"),
        item(""),
        item("OP://a/b/c"),
        vec![("my-ws", "personal", None), ("my_ws", "integration", None)],
        vec![("a-b", "personal", None), ("a_c", "integration", None)],
    ];
    let mut ours = Vec::new();
    let mut nix_list = String::from("map (t: builtins.all (a: a.assertion) (nt.assertions t)) [ ");
    for decls in &cases {
        let (toml_text, nix) = token_decls(decls);
        ours.push(parse(&toml_text, Path::new("h.toml"), Groups::embedded().unwrap()).is_ok());
        nix_list.push_str(&format!("({nix}) "));
    }
    nix_list.push(']');
    let linux: Vec<bool> = serde_json::from_value(notion_tokens_nix(&nix_list)).unwrap();
    for (i, decls) in cases.iter().enumerate() {
        assert_eq!(ours[i], linux[i], "{decls:?}");
    }
    // 通すものと止めるものの両方がある (どちらかに寄った比べ方になっていない)
    assert!(linux.contains(&true) && linux.contains(&false));
}

/// Linux の nix/lib/claude-tokens.nix (`ct`) を使う Nix の式 `expr` を評価した JSON (notion_tokens_nix と同じ読み方)
fn claude_tokens_nix(expr: &str) -> serde_json::Value {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("nix")
        .canonicalize()
        .unwrap();
    let dir = dir.to_str().unwrap();
    let full = format!(
        "let flake = builtins.getFlake \"path:{dir}\"; lib = flake.inputs.nixpkgs.lib; ct = import (/. + \"{dir}/lib/claude-tokens.nix\") {{ inherit lib; }}; in {expr}"
    );
    let out = Command::new("nix")
        .args(["eval", "--impure", "--json", "--expr"])
        .arg(&full)
        .output()
        .expect("nix を起こせない");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("nix eval の出力が JSON でない")
}

/// claude の token の宣言 1 つ (名前・label・item)
type ClaudeTokenDecl<'a> = (&'a str, Option<&'a str>, Option<&'a str>);

/// claude の token の宣言を、ホストの値の TOML と Nix の attrset にする (どちらも、省いた label・item は書かない。Nix の側は stateText が
/// label をアカウントの名前、item を null で補う)
fn claude_token_decls(decls: &[ClaudeTokenDecl]) -> (String, String) {
    let mut toml_text = String::new();
    let mut nix = String::from("{ ");
    for (name, label, item) in decls {
        toml_text.push_str(&format!("[claude.tokens.{}]\n", toml_str(name)));
        if let Some(l) = label {
            toml_text.push_str(&format!("label = {}\n", toml_str(l)));
        }
        if let Some(i) = item {
            toml_text.push_str(&format!("item = {}\n", toml_str(i)));
        }
        let mut body = String::new();
        if let Some(l) = label {
            body.push_str(&format!("label = {}; ", nix_str(l)));
        }
        if let Some(i) = item {
            body.push_str(&format!("item = {}; ", nix_str(i)));
        }
        nix.push_str(&format!("{} = {{ {body}}}; ", nix_str(name)));
    }
    nix.push('}');
    (toml_text, nix)
}

/// claude-tokens.json の中身が、同じ宣言の Linux の claude-tokens.nix の stateText と同じバイト列
#[test]
fn claude_tokens_json_matches_nix() {
    if !nix_available() {
        return;
    }
    let cases: Vec<Vec<ClaudeTokenDecl>> = vec![
        vec![],
        vec![("alt", None, None)],
        vec![
            ("alt", Some("shared"), Some("op://vvvv/iiii/ffff")),
            ("b-2_c", None, None),
            (
                "0w",
                Some("m.v2_x-1"),
                Some("op://Private Vault/My Item/s1/credential"),
            ),
            ("z", Some("shared"), Some("op://金庫/項目/欄 ")),
        ],
    ];
    let mut ours = Vec::new();
    let mut nix_list = String::from("map ct.stateText [ ");
    for decls in &cases {
        let (toml_text, nix) = claude_token_decls(decls);
        ours.push(claude_tokens_json(
            &parse(&toml_text, Path::new("h.toml"), Groups::embedded().unwrap())
                .unwrap()
                .claude_tokens,
        ));
        nix_list.push_str(&format!("({nix}) "));
    }
    nix_list.push(']');
    let linux: Vec<String> = serde_json::from_value(claude_tokens_nix(&nix_list)).unwrap();
    assert_eq!(ours, linux);
    assert_eq!(linux[0], "{\"accounts\":{}}\n");
}

/// 宣言を止めるか通すかが、同じ宣言の Linux の claude-tokens.nix の assertions (どれも true なら通す) と同じ。素の claude の default だけは、
/// Nix が通し Windows が止める
#[test]
fn claude_tokens_rejects_like_nix() {
    if !nix_available() {
        return;
    }
    let n = |name: &'static str| vec![(name, None, None)];
    let label = |l: &'static str| vec![("alt", Some(l), None)];
    let item = |i: &'static str| vec![("alt", None, Some(i))];
    let cases: Vec<Vec<ClaudeTokenDecl>> = vec![
        n("alt"),
        n("0a"),
        n("a-b_c"),
        n("a2345678901234567890123456789012"),
        n("a23456789012345678901234567890123"),
        n("Alt"),
        n("-x"),
        n("_x"),
        n("a b"),
        n("a.b"),
        n("sk-ant-x"),
        n("account"),
        n("selector"),
        label("m.v2_x-1"),
        label("a234567890123456789012345678901234567890123456789012345678901234"),
        label("a2345678901234567890123456789012345678901234567890123456789012345"),
        label("Main"),
        label("a b"),
        label(""),
        label(".x"),
        label("sk-ant-oat01-x"),
        item("op://a/b/c"),
        item("op://a/b/s/c"),
        item("op://Private Vault/My Item/credential"),
        item("op://a/b"),
        item("op://a/b/c/d/e"),
        item(" op://a/b/c"),
        item("op://a/b/c\n"),
        item(""),
        item("sk-ant-oat01-x"),
    ];
    let mut ours = Vec::new();
    let mut nix_list = String::from("map (t: builtins.all (a: a.assertion) (ct.assertions t)) [ ");
    for decls in &cases {
        let (toml_text, nix) = claude_token_decls(decls);
        ours.push(parse(&toml_text, Path::new("h.toml"), Groups::embedded().unwrap()).is_ok());
        nix_list.push_str(&format!("({nix}) "));
    }
    nix_list.push_str(&format!("({}) ", claude_token_decls(&n("default")).1));
    nix_list.push(']');
    let mut linux: Vec<bool> = serde_json::from_value(claude_tokens_nix(&nix_list)).unwrap();
    let bare_in_nix = linux.pop().unwrap();
    for (i, decls) in cases.iter().enumerate() {
        assert_eq!(ours[i], linux[i], "{decls:?}");
    }
    // 通すものと止めるものの両方がある (どちらかに寄った比べ方になっていない)
    assert!(linux.contains(&true) && linux.contains(&false));
    // 素の claude の default: Nix は通す (Linux では素の claude が token で起きる)・Windows は止める
    assert!(bare_in_nix);
    let (toml_text, _) = claude_token_decls(&n("default"));
    assert!(parse(&toml_text, Path::new("h.toml"), Groups::embedded().unwrap()).is_err());
}

/// 形を誤った宣言 (tokens・名前ごとの値が表でない・知らないキー・label が文字列でない) を止めるか通すかも、Linux の claude-tokens.nix の
/// assertions と同じ (Nix の option の型は anything で、型では止めない)
#[test]
fn claude_tokens_shapes_reject_like_nix() {
    if !nix_available() {
        return;
    }
    let cases = [
        ("[claude]\ntokens = 1\n", "1"),
        ("[claude]\ntokens = \"x\"\n", "\"x\""),
        ("[claude.tokens]\nalt = \"x\"\n", "{ alt = \"x\"; }"),
        (
            "[claude.tokens.alt]\ntoken = \"x\"\n",
            "{ alt = { token = \"x\"; }; }",
        ),
        (
            "[claude.tokens.alt]\nlabel = 1\n",
            "{ alt = { label = 1; }; }",
        ),
        (
            "[claude.tokens.alt]\nitem = 1\n",
            "{ alt = { item = 1; }; }",
        ),
        ("[claude.tokens.alt]\n", "{ alt = { }; }"),
        ("", "{ }"),
    ];
    let mut ours = Vec::new();
    let mut nix_list = String::from("map (t: builtins.all (a: a.assertion) (ct.assertions t)) [ ");
    for (toml_text, nix) in cases {
        ours.push(parse(toml_text, Path::new("h.toml"), Groups::embedded().unwrap()).is_ok());
        nix_list.push_str(&format!("({nix}) "));
    }
    nix_list.push(']');
    let linux: Vec<bool> = serde_json::from_value(claude_tokens_nix(&nix_list)).unwrap();
    for (i, (toml_text, _)) in cases.iter().enumerate() {
        assert_eq!(ours[i], linux[i], "{toml_text}");
    }
    assert_eq!(
        linux,
        vec![false, false, false, false, false, false, true, true]
    );
}

/// Linux の dotfiles の `lib.mkHome` で claude.tokens に宣言を書いた作り物のホスト (Claude Code あり) を組み、claude-account の package に
/// 渡った tokenDefaults (passthru) を返す `tokenDefaultsOf` を使う Nix の式 `expr` を評価した JSON (読み方は claude_tokens_nix と同じ)
fn claude_home_nix(expr: &str) -> serde_json::Value {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("nix")
        .canonicalize()
        .unwrap();
    let dir = dir.to_str().unwrap();
    let full = format!(
        "let flake = builtins.getFlake \"path:{dir}\"; lib = flake.inputs.nixpkgs.lib; \
         tokenDefaultsOf = tokens: (lib.findFirst (p: (p.name or \"\") == \"claude-account\") {{ tokenDefaults = null; }} \
         (flake.lib.mkHome {{ username = \"tester\"; system = builtins.currentSystem; claude = {{ enable = true; inherit tokens; }}; }}).config.home.packages).tokenDefaults; \
         in {expr}"
    );
    let out = Command::new("nix")
        .args(["eval", "--impure", "--json", "--expr"])
        .arg(&full)
        .output()
        .expect("nix を起こせない");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("nix eval の出力が JSON でない")
}

/// 既定のアカウントのうち token のアカウントにするもの (宣言がスイッチ。dotfiles-private の ADR 136・150) が、同じ宣言の Linux の claude.nix が
/// claude-account の package に渡す tokenDefaults と同じ並び (宣言なし・personal・work・両方 (宣言の並びは逆)・既定でない名前だけ・既定と既定で
/// ない名前)。runner の側は、ホストの値から runner が書く claude-tokens.json を、launcher・claude-account と同じ口 (accounts::token_defaults) で読む
#[test]
fn token_defaults_match_claude_nix() {
    if !nix_available() {
        return;
    }
    let n = |names: &[&'static str]| -> Vec<ClaudeTokenDecl<'static>> {
        names.iter().map(|x| (*x, None, None)).collect()
    };
    let cases: Vec<Vec<ClaudeTokenDecl>> = vec![
        vec![],
        n(&["personal"]),
        n(&["work"]),
        n(&["work", "personal"]),
        n(&["alt"]),
        n(&["alt", "personal"]),
    ];
    let mut ours: Vec<Vec<String>> = Vec::new();
    let mut nix_list = String::from("map tokenDefaultsOf [ ");
    for decls in &cases {
        let (toml_text, nix) = claude_token_decls(decls);
        let json = claude_tokens_json(
            &parse(&toml_text, Path::new("h.toml"), Groups::embedded().unwrap())
                .unwrap()
                .claude_tokens,
        );
        let t = TempDir::new("token-defaults");
        t.write("home/.local/state/dotfiles/claude-tokens.json", &json);
        ours.push(
            dotfiles_win::accounts::token_defaults(&t.join("home"), &DEFAULT_ACCOUNTS).unwrap(),
        );
        nix_list.push_str(&format!("({nix}) "));
    }
    nix_list.push(']');
    let linux: Vec<Vec<String>> = serde_json::from_value(claude_home_nix(&nix_list)).unwrap();
    assert_eq!(ours, linux);
    // 宣言した既定のアカウントが token になる場合と、ならない場合の両方がある (どちらかに寄った比べ方になっていない)
    assert!(linux.iter().any(Vec::is_empty) && linux.iter().any(|v| v.len() == 2));
}

#[test]
fn notion_json_matches_nix() {
    if !nix_available() {
        return;
    }
    let cases = [
        ("", "{ profile = null; routes = { }; override = { }; }"),
        (
            "[claude.notion]\nprofile = \"personal\"\n",
            "{ profile = \"personal\"; routes = { }; override = { }; }",
        ),
        (
            "[claude.notion]\nprofile = \"work\"\nroutes = { \"pollenjp/x\" = \"work\", \"a/*\" = \"personal\" }\n\n[claude.notion.override.personal]\nscanData = \"https://app.notion.com/p/x\"\ndevTracker = { linkFromRepo = false, prefix = \"TKT\" }\nn = [1, 2.5, true, \"日本語\"]\n",
            "{ profile = \"work\"; routes = { \"pollenjp/x\" = \"work\"; \"a/*\" = \"personal\"; }; override = { personal = { scanData = \"https://app.notion.com/p/x\"; devTracker = { linkFromRepo = false; prefix = \"TKT\"; }; n = [ 1 2.5 true \"日本語\" ]; }; }; }",
        ),
    ];
    for (toml_text, nix_attrs) in cases {
        assert_eq!(runner_json(toml_text), nix_json(nix_attrs), "{toml_text}");
    }
}

/// skill の対象のエージェント (`metadata.pjp-targets`) を、Linux の Nix の評価 (nix/lib/skill-targets.nix) と runner (pjp-render) が同じに読む
#[test]
fn skill_targets_match_nix() {
    if !nix_available() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("nix")
        .canonicalize()
        .unwrap();
    let dir = dir.to_str().unwrap();
    let docs = [
        "---\nname: pjp-a\n---\nbody\n",
        "---\nname: pjp-pack-hc\nmetadata:\n  pjp-targets: claude\n---\n",
        "---\nname: pjp-b\nmetadata:\n  pjp-pack: lang\n  pjp-targets: \"claude agy\" # comment\n---\n",
        "---\nname: pjp-c\nmetadata: # m\n  pjp-public-export: true\n  pjp-targets: codex\tagy\n---\n",
        "no frontmatter\nmetadata:\n  pjp-targets: claude\n",
        "---\nname: pjp-d\nmetadata:\n  nested:\n    pjp-targets: claude\n---\n",
    ];
    let mut nix_list = String::from("[ ");
    for doc in docs {
        nix_list.push_str(&format!("(st.skillTargets {}) ", nix_str(doc)));
    }
    nix_list.push(']');
    let full = format!(
        "let flake = builtins.getFlake \"path:{dir}\"; lib = flake.inputs.nixpkgs.lib; st = import (/. + \"{dir}/lib/skill-targets.nix\") {{ inherit lib; }}; in {nix_list}"
    );
    let out = Command::new("nix")
        .args(["eval", "--impure", "--json", "--expr"])
        .arg(&full)
        .output()
        .expect("nix を起こせない");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let linux: Vec<Vec<String>> =
        serde_json::from_slice(&out.stdout).expect("nix eval の出力が JSON でない");
    let ours: Vec<Vec<String>> = docs
        .iter()
        .map(|doc| {
            dotfiles_win::agent_render::skill_targets(doc)
                .unwrap()
                .into_iter()
                .map(|a| a.as_str().to_string())
                .collect()
        })
        .collect();
    assert_eq!(ours, linux);
}

/// `@host` を決めるホストの値 (agent_render::host_of) が、同じ値の Linux の dotfiles.onePassword.enable・privateSkills.enable・
/// devTracker.enable と同じ (on・off・グループ all の既定。グループを選ばないと、どれも minimum の既定で off)
#[test]
fn render_host_matches_nix() {
    if !nix_available() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("nix")
        .canonicalize()
        .unwrap();
    let dir = dir.to_str().unwrap();
    // (Nix の mkHome の引数, ホストの値)
    let cases = [
        ("{ }", ""),
        (
            "{ onePassword.enable = true; }",
            "[tools]\nonePassword = true\n",
        ),
        (
            "{ onePassword.enable = false; }",
            "[tools]\nonePassword = false\n",
        ),
        ("{ group = \"all\"; }", "group = \"all\"\n"),
        (
            "{ group = \"all\"; devTracker.enable = false; }",
            "group = \"all\"\n[tools]\ndevTracker = false\n",
        ),
        (
            "{ group = \"all\"; onePassword.enable = false; privateSkills.enable = false; devTracker.enable = false; }",
            "group = \"all\"\n[tools]\nonePassword = false\nprivateSkills = false\ndevTracker = false\n",
        ),
    ];
    let mut nix_list = String::from("[ ");
    for (args, _) in &cases {
        nix_list.push_str(&format!("(hostOf {args}) "));
    }
    nix_list.push(']');
    let full = format!(
        "let flake = builtins.getFlake \"path:{dir}\"; \
         hostOf = args: let d = (flake.lib.mkHome ({{ username = \"tester\"; system = builtins.currentSystem; }} // args)).config.dotfiles; \
         in [ d.onePassword.enable d.privateSkills.enable d.devTracker.enable d.agents.videoOffer.autoStart.enable ]; \
         in {nix_list}"
    );
    let out = Command::new("nix")
        .args(["eval", "--impure", "--json", "--expr"])
        .arg(&full)
        .output()
        .expect("nix を起こせない");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let linux: Vec<Vec<bool>> =
        serde_json::from_slice(&out.stdout).expect("nix eval の出力が JSON でない");
    let ours: Vec<Vec<bool>> = cases
        .iter()
        .map(|(_, toml_text)| {
            let h = dotfiles_win::agent_render::host_of(
                &parse(toml_text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap(),
            );
            vec![
                h.one_password,
                h.private_skills,
                h.dev_tracker,
                h.video_auto_start,
            ]
        })
        .collect();
    assert_eq!(ours, linux);
    // [tools] の 3 つの条件それぞれに on と off の両方がある (どちらかに寄った比べ方になっていない)
    for i in 0..3 {
        assert!(
            linux.iter().any(|h| h[i]) && linux.iter().any(|h| !h[i]),
            "{i}: {linux:?}"
        );
    }
}

/// `claude-skill-overrides` の host option の key と順・値が、同じ組み合わせの Linux の `claude.nix` が書く
/// `claude-skill-overrides.json` と同じ
#[test]
fn skill_overrides_host_matches_nix() {
    if !nix_available() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("nix")
        .canonicalize()
        .unwrap();
    let dir = dir.to_str().unwrap();
    let cases = [(true, true), (true, false), (false, true), (false, false)];
    let mut nix_list = String::from("[ ");
    for (dt, cc) in cases {
        nix_list.push_str(&format!("(overridesOf {dt} {cc}) "));
    }
    nix_list.push(']');
    let full = format!(
        "let flake = builtins.getFlake \"path:{dir}\"; \
         overridesOf = dt: cc: (flake.lib.mkHome {{ \
           username = \"tester\"; system = builtins.currentSystem; \
           claude.enable = true; privateSkills.enable = dt; devTracker.enable = dt; \
           modules = [ {{ dotfiles.ccPages.enable = cc; }} ]; \
         }}).config.home.file.\".local/state/dotfiles/claude-skill-overrides.json\".text; \
         in {nix_list}"
    );
    let out = Command::new("nix")
        .args(["eval", "--impure", "--json", "--expr"])
        .arg(&full)
        .output()
        .expect("nix を起こせない");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let linux: Vec<String> =
        serde_json::from_slice(&out.stdout).expect("nix eval の出力が JSON でない");
    let ours: Vec<String> = cases
        .iter()
        .map(|&(dt, cc)| {
            let pairs = dotfiles_win::steps::claude_skill_overrides::host_overrides(dt, cc);
            let inner: Vec<String> = pairs
                .into_iter()
                .map(|(k, v)| format!("\"{k}\":\"{v}\""))
                .collect();
            format!("{{{}}}\n", inner.join(","))
        })
        .collect();
    assert_eq!(ours, linux);
}

/// Linux の nix/lib/<file> (`m`) を使う Nix の式 `expr` を評価した JSON
fn nix_lib_eval(file: &str, expr: &str) -> serde_json::Value {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("nix")
        .canonicalize()
        .unwrap();
    let dir = dir.to_str().unwrap();
    let full = format!(
        "let flake = builtins.getFlake \"path:{dir}\"; lib = flake.inputs.nixpkgs.lib; m = import (/. + \"{dir}/lib/{file}\") {{ inherit lib; }}; in {expr}"
    );
    let out = Command::new("nix")
        .args(["eval", "--impure", "--json", "--expr"])
        .arg(&full)
        .output()
        .expect("nix を起こせない");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("nix eval の出力が JSON でない")
}

/// pr-assignee.json の中身と検証結果が Linux の nix/lib/pr-assignee.nix と一致する
#[test]
fn pr_assignee_matches_nix() {
    if !nix_available() {
        return;
    }
    let valid_cases: &[Option<&str>] = &[None, Some("@me"), Some("alice"), Some("Alice-1")];
    let mut ours = Vec::new();
    let mut nix_list = String::from("map m.stateText [ ");
    for &v in valid_cases {
        let toml_text = match v {
            None => String::new(),
            Some(s) => format!("[agents]\nprAssignee = {}\n", toml_str(s)),
        };
        let h = parse(&toml_text, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        ours.push(pr_assignee_json(h.pr_assignee.as_deref()));
        nix_list.push_str(&format!("({}) ", v.map_or("null".to_string(), nix_str)));
    }
    nix_list.push(']');
    let linux: Vec<String> =
        serde_json::from_value(nix_lib_eval("pr-assignee.nix", &nix_list)).unwrap();
    assert_eq!(ours, linux);
    assert_eq!(linux[0], "{\"assignee\":null}\n");

    let check_cases = [
        "@me",
        "a",
        "1",
        "alice",
        "Alice-1",
        "a23456789012345678901234567890123456789",
        "",
        "-alice",
        "alice-",
        "a_b",
        "@other",
        "alice bob",
        "a234567890123456789012345678901234567890",
    ];
    let mut ours_ok = Vec::new();
    let mut nix_check = String::from("map (v: builtins.all (a: a.assertion) (m.assertions v)) [ ");
    for s in check_cases {
        let toml_text = format!("[agents]\nprAssignee = {}\n", toml_str(s));
        ours_ok.push(parse(&toml_text, Path::new("h.toml"), Groups::embedded().unwrap()).is_ok());
        nix_check.push_str(&format!("({}) ", nix_str(s)));
    }
    nix_check.push(']');
    let linux_ok: Vec<bool> =
        serde_json::from_value(nix_lib_eval("pr-assignee.nix", &nix_check)).unwrap();
    assert_eq!(ours_ok, linux_ok);
    assert!(linux_ok.contains(&true) && linux_ok.contains(&false));
}

/// git-via-gh.json の中身が Linux の home/modules/agents.nix と一致する
#[test]
fn git_via_gh_json_matches_nix() {
    if !nix_available() {
        return;
    }
    assert_eq!(git_via_gh_json(true), sandbox_file("git-via-gh.json"));
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("nix")
        .canonicalize()
        .unwrap();
    let dir = dir.to_str().unwrap();
    let full = format!(
        "let flake = builtins.getFlake \"path:{dir}\"; \
         of = enable: (flake.lib.mkHome {{ \
           username = \"tester\"; system = builtins.currentSystem; \
           agents = {{ gitViaGh.enable = enable; }}; \
         }}).config.home.file.\".local/state/dotfiles/git-via-gh.json\".text; \
         in [ (of true) (of false) ]"
    );
    let out = Command::new("nix")
        .args(["eval", "--impure", "--json", "--expr"])
        .arg(&full)
        .output()
        .expect("nix を起こせない");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let linux: Vec<String> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(linux, vec![git_via_gh_json(true), git_via_gh_json(false)]);
}

/// github.tokens の宣言 1 つ (ホスト名・account・label・item)
type GithubTokenDecl<'a> = (&'a str, &'a str, Option<&'a str>, Option<&'a str>);

fn github_token_decls(decls: &[GithubTokenDecl]) -> (String, String) {
    let mut toml_text = String::new();
    let mut nix = String::from("{ ");
    for (host, account, label, item) in decls {
        toml_text.push_str(&format!("[github.tokens.{}]\n", toml_str(host)));
        toml_text.push_str(&format!("account = {}\n", toml_str(account)));
        if let Some(l) = label {
            toml_text.push_str(&format!("label = {}\n", toml_str(l)));
        }
        if let Some(i) = item {
            toml_text.push_str(&format!("item = {}\n", toml_str(i)));
        }
        let mut body = format!("account = {}; ", nix_str(account));
        if let Some(l) = label {
            body.push_str(&format!("label = {}; ", nix_str(l)));
        }
        if let Some(i) = item {
            body.push_str(&format!("item = {}; ", nix_str(i)));
        }
        nix.push_str(&format!("{} = {{ {body}}}; ", nix_str(host)));
    }
    nix.push('}');
    (toml_text, nix)
}

/// github-tokens.json の中身が Linux の nix/lib/github-tokens.nix の stateText と同じバイト列
#[test]
fn github_tokens_json_matches_nix() {
    if !nix_available() {
        return;
    }
    let cases: Vec<Vec<GithubTokenDecl>> = vec![
        vec![],
        vec![("github.com", "bot-user", None, None)],
        vec![
            ("github.com", "BotUser-1", None, Some("op://vvvv/iiii/ffff")),
            (
                "ghe.example.co.jp",
                "alice",
                Some("ghe.v2_x-1"),
                Some("op://Private Vault/My Item/s1/credential"),
            ),
        ],
    ];
    let mut ours = Vec::new();
    let mut nix_list = String::from("map m.stateText [ ");
    for decls in &cases {
        let (toml_text, nix) = github_token_decls(decls);
        ours.push(github_tokens_json(
            &parse(&toml_text, Path::new("h.toml"), Groups::embedded().unwrap())
                .unwrap()
                .github_tokens,
        ));
        nix_list.push_str(&format!("({nix}) "));
    }
    nix_list.push(']');
    let linux: Vec<String> =
        serde_json::from_value(nix_lib_eval("github-tokens.nix", &nix_list)).unwrap();
    assert_eq!(ours, linux);
    assert_eq!(linux[0], "{\"hosts\":{}}\n");
}

/// github.tokens を止めるか通すかが Linux の nix/lib/github-tokens.nix の assertions と一致する
#[test]
fn github_tokens_rejects_like_nix() {
    if !nix_available() {
        return;
    }
    let h = |host: &'static str| vec![(host, "bot-user", None, None)];
    let a = |account: &'static str| vec![("github.com", account, None, None)];
    let l = |label: &'static str| vec![("github.com", "bot-user", Some(label), None)];
    let i = |item: &'static str| vec![("github.com", "bot-user", None, Some(item))];
    let cases: Vec<Vec<GithubTokenDecl>> = vec![
        h("github.com"),
        h("ghe.example-1.co.jp"),
        h("a"),
        h("a234567890123456789012345678901234567890123456789012345678901234"),
        h("a2345678901234567890123456789012345678901234567890123456789012345"),
        h("GitHub.com"),
        h(".github.com"),
        h("github.com."),
        h("-github.com"),
        h("github.com-"),
        h("github_com"),
        h("ghp_abc"),
        a("bot-user"),
        a("BotUser-1"),
        a("a"),
        a("a23456789012345678901234567890123456789"),
        a("a234567890123456789012345678901234567890"),
        a("@me"),
        a("-bot"),
        a("bot-"),
        a("bot_user"),
        a("ghp_abc"),
        l("m.v2_x-1"),
        l("a234567890123456789012345678901234567890123456789012345678901234"),
        l("a2345678901234567890123456789012345678901234567890123456789012345"),
        l("Main"),
        l(""),
        l(".x"),
        l("ghp_abc"),
        l("gho_abc"),
        l("ghu_abc"),
        l("ghs_abc"),
        l("ghr_abc"),
        l("github_pat_abc"),
        i("op://a/b/c"),
        i("op://a/b/s/c"),
        i("op://a/b"),
        i("op://a/b/c/d/e"),
        i("ghp_abc"),
        i(""),
    ];
    let mut ours = Vec::new();
    let mut nix_list = String::from("map (t: builtins.all (a: a.assertion) (m.assertions t)) [ ");
    for decls in &cases {
        let (toml_text, nix) = github_token_decls(decls);
        ours.push(parse(&toml_text, Path::new("h.toml"), Groups::embedded().unwrap()).is_ok());
        nix_list.push_str(&format!("({nix}) "));
    }
    nix_list.push(']');
    let linux: Vec<bool> =
        serde_json::from_value(nix_lib_eval("github-tokens.nix", &nix_list)).unwrap();
    for (idx, decls) in cases.iter().enumerate() {
        assert_eq!(ours[idx], linux[idx], "{decls:?}");
    }
    assert!(linux.contains(&true) && linux.contains(&false));
}

/// 形を誤った github.tokens の宣言を止めるか通すかも Linux の nix/lib/github-tokens.nix と一致する
#[test]
fn github_tokens_shapes_reject_like_nix() {
    if !nix_available() {
        return;
    }
    let cases = [
        ("[github]\ntokens = 1\n", "1"),
        ("[github]\ntokens = \"x\"\n", "\"x\""),
        (
            "[github.tokens]\n\"github.com\" = \"x\"\n",
            "{ \"github.com\" = \"x\"; }",
        ),
        (
            "[github.tokens.\"github.com\"]\n",
            "{ \"github.com\" = { }; }",
        ),
        (
            "[github.tokens.\"github.com\"]\naccount = \"bot\"\ntoken = \"x\"\n",
            "{ \"github.com\" = { account = \"bot\"; token = \"x\"; }; }",
        ),
        (
            "[github.tokens.\"github.com\"]\naccount = 1\n",
            "{ \"github.com\" = { account = 1; }; }",
        ),
        (
            "[github.tokens.\"github.com\"]\naccount = \"bot\"\nlabel = 1\n",
            "{ \"github.com\" = { account = \"bot\"; label = 1; }; }",
        ),
        (
            "[github.tokens.\"github.com\"]\naccount = \"bot\"\nitem = 1\n",
            "{ \"github.com\" = { account = \"bot\"; item = 1; }; }",
        ),
        (
            "[github.tokens.\"github.com\"]\naccount = \"bot\"\n",
            "{ \"github.com\" = { account = \"bot\"; }; }",
        ),
        ("", "{ }"),
    ];
    let mut ours = Vec::new();
    let mut nix_list = String::from("map (t: builtins.all (a: a.assertion) (m.assertions t)) [ ");
    for (toml_text, nix) in cases {
        ours.push(parse(toml_text, Path::new("h.toml"), Groups::embedded().unwrap()).is_ok());
        nix_list.push_str(&format!("({nix}) "));
    }
    nix_list.push(']');
    let linux: Vec<bool> =
        serde_json::from_value(nix_lib_eval("github-tokens.nix", &nix_list)).unwrap();
    for (idx, (toml_text, _)) in cases.iter().enumerate() {
        assert_eq!(ours[idx], linux[idx], "{toml_text}");
    }
    assert_eq!(
        linux,
        vec![
            false, false, false, false, false, false, false, false, true, true
        ]
    );
}

/// prAssignee 設定時の claude-env.json の PJP_PR_ASSIGNEE が Windows の claude_env::with_env と一致する
#[test]
fn claude_env_pr_assignee_matches_nix() {
    if !nix_available() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("nix")
        .canonicalize()
        .unwrap();
    let dir = dir.to_str().unwrap();
    let full = format!(
        "let flake = builtins.getFlake \"path:{dir}\"; \
         envOf = prAssignee: builtins.fromJSON (flake.lib.mkHome {{ \
           username = \"tester\"; system = builtins.currentSystem; \
           claude.enable = true; agents = {{ inherit prAssignee; }}; \
         }}).config.home.file.\".local/state/dotfiles/claude-env.json\".text; \
         in [ (envOf null).vars (envOf \"alice\").vars ]"
    );
    let out = Command::new("nix")
        .args(["eval", "--impure", "--json", "--expr"])
        .arg(&full)
        .output()
        .expect("nix を起こせない");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let linux: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert!(linux[0].get("PJP_PR_ASSIGNEE").is_none());
    assert_eq!(linux[1]["PJP_PR_ASSIGNEE"], "alice");

    let empty = dotfiles_win::ojson::OValue::Object(Vec::new());
    let win_none = dotfiles_win::steps::claude_env::with_env(&empty, None)
        .unwrap()
        .to_value();
    let win_alice = dotfiles_win::steps::claude_env::with_env(&empty, Some("alice"))
        .unwrap()
        .to_value();
    assert!(win_none["env"].get("PJP_PR_ASSIGNEE").is_none());
    assert_eq!(win_alice["env"]["PJP_PR_ASSIGNEE"], "alice");
}
