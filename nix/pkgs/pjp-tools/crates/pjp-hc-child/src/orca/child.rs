//! `pjp child` の Orca の形: 子を Orca の worktree (と agent・mail) で立てる・並べる・頼み足す・読む。
//!
//! - `new`: `orca worktree create … --agent claude --prompt …` で子の worktree と agent を立てる。このマシンの子は
//!   `--repo id:<repoId>`、pair したサーバーの子は `--environment <名前>` (親は `--parent-environment local` と、この会話の
//!   worktree の identity で指す)。立てた直後に報告の宛先の dispatch の mail を子の handle に送り、子の handle・worktree id・
//!   mail の id を控え ([`crate::ledger`]) に残す
//! - `--chrome`: Orca の CLI には claude に `--chrome` を渡す口が無いので、agent なしで worktree を作り、`orca terminal create
//!   --command` で `claude --chrome …` を起こす (Orca が起動の行に `--plugin-dir` を足し、新しい worktree の信頼の確認が出る)
//! - `send`: 子へ dispatch の mail。`ls`・`read`: 控えと Orca の worktree・端末の画面
//!
//! 子の worktree を閉じる手 (`cleanup`) と立て直し (`restart`) は Orca の会話では扱わない (閉じるのはハブの会話が `orca worktree rm` でする。
//! skill pjp-orca-hub の `references/children.md`)。

use std::io::Write;
use std::path::PathBuf;

use pjp_core::{Error, Result, exit};
use serde_json::Value;

use super::{Orca, absolute, text};
use crate::args::{self, Spec};
use crate::child::{CMDLINE_LIMIT, Cli, claude_config_args, read_text_file, rules};
use crate::hc::Runner;
use crate::ledger::{Ledger, Row, state};

const USAGE: &str = "\
pjp child (Orca の会話。ORCA_WORKTREE_ID があり HC_TERMINAL_ID が無い) — 子を Orca の worktree と agent で立てる・並べる・頼み足す

使い方:
  pjp child new --label '<repo>: <一言>' --brief <依頼のファイル> [--repo <id:…|name:…|path:…|owner/repo>] [--environment <名前>]
                [--name <worktree の名前>] [--base <branch>] [--model <id>] [--effort low|medium|high|xhigh|max]
                [--no-effort-cap] [--chrome] [--ticket <TKT-n>] [--dry-run]
  pjp child rules [--path] [--init] [--ticket <TKT-n>]
  pjp child rules sync [--check | --dry-run] [--force | --accept-local] [--source <既定の child-rules.md>]
  pjp child ls [--all] [--ticket <TKT-n>]
  pjp child send <英字> (--file <ファイル> | <文>) [--ticket <TKT-n>]
  pjp child read <英字> [--ticket <TKT-n>]
  pjp child rm-worktree [--dry-run]

new      子の worktree を Orca に作り (この会話の worktree の子)、claude を立てて依頼を渡す。--repo は Orca の登録の repo
         (id:<repoId> か name:・path:。owner/repo なら登録から引く)。--environment <名前> は pair したサーバーに立てる (依頼文の
         中身を渡す。このマシンの子には、依頼文のファイルを読ませる 1 行を渡す)。立てた直後に報告の宛先の dispatch の mail
         (件名 '<英字>: 報告の宛先') を子へ送る。子は、その mail の id への orca orchestration reply で報告する。
         --effort は --model (または hub.toml の [child.claude].model) と組む。hub.toml の [child] / [child.claude] の
         default_effort・max_effort (--no-effort-cap で外せる)・model と、child-rules.md の鮮度ガードが効く。
         --chrome は agent なしで worktree を作り、端末で claude --chrome を起こす (--repo を省くとこの会話の repo の worktree。
         このマシンの子だけ)。
rules    ハブ PC 上のローカルルール (~/.config/pjp/hub.toml の [child] と ~/.config/pjp/child-rules.md) を確認する・無ければ作る。
         sync は dotfiles の既定の child-rules.md を配る (hc の会話と同じ。pjp child --help)
ls       控えの子と、Orca の worktree の名前・状態・コメントを並べる (--all で片付けた子も)
send     子へ dispatch の mail を送る (件名 '<英字>: 頼み足し')
read     子の端末の画面を読む
rm-worktree  今の worktree を確かめてから消す (子の会話でなく、人が Quick Commands から打つ。pjp child rm-worktree --help)

親のチケットは --ticket、無ければこの会話の worktree の名前の頭のチケット、それも無ければこの worktree の id で決める。
restart・cleanup・report は Orca の会話では使えない (子の worktree は、merge の後の手が済んだらハブの会話が確かめて orca worktree rm で
閉じる。手順は skill pjp-orca-hub の references/children.md。人は Orca の画面か Quick Commands の rm-worktree で閉じる)。
";

/// `pjp child <sub> <rest…>` の Orca の形。
pub fn run(
    r: &dyn Runner,
    sub: &str,
    rest: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<u8> {
    match sub {
        "new" => new(r, rest, out, err),
        "ls" => ls(r, rest, out),
        "send" => send(r, rest, out),
        "read" => read(r, rest, out),
        "restart" | "cleanup" | "report" => Err(Error::config(format!(
            "pjp child {sub} は Orca の会話では使えません (子の worktree を閉じるのは orca worktree rm。確かめることは skill pjp-orca-hub の references/children.md。子への頼み足しは pjp child send)"
        ))),
        _ => Err(Error::config(format!("知らないサブコマンドです: {sub}"))),
    }
}

/// 親のチケット (控えの名前): `--ticket` → この会話の worktree の名前の頭のチケット → worktree の id。
fn ledger_key(orca: &Orca<'_>, ticket: Option<&str>) -> Result<String> {
    if let Some(t) = ticket {
        return Ok(t.to_owned());
    }
    let w = orca.current()?;
    if let Some(t) = text(&w, "displayName").and_then(crate::mark::ticket_of) {
        return Ok(t.to_owned());
    }
    let id = text(&w, "id").unwrap_or("unknown");
    Ok(crate::ledger::terminal_key(&format!("orca-{id}")))
}

/// この会話の worktree (`orca worktree current` の答え) の控え (`--ticket` を渡さないときの [`ledger_key`] と同じ決め方)。
pub(crate) fn ledger_of(r: &dyn Runner, cur: &Value) -> Result<Ledger> {
    let key = match text(cur, "displayName").and_then(crate::mark::ticket_of) {
        Some(t) => t.to_owned(),
        None => {
            crate::ledger::terminal_key(&format!("orca-{}", text(cur, "id").unwrap_or("unknown")))
        }
    };
    Ledger::open(&r.state_dir()?.join("children"), &key)
}

fn open_ledger(r: &dyn Runner, orca: &Orca<'_>, ticket: Option<&str>) -> Result<(Ledger, String)> {
    let key = ledger_key(orca, ticket)?;
    Ok((Ledger::open(&r.state_dir()?.join("children"), &key)?, key))
}

fn mail_dir(r: &dyn Runner) -> Result<PathBuf> {
    let d = r.state_dir()?.join("orca-mail");
    std::fs::create_dir_all(&d)
        .map_err(|e| Error::io(format!("{} を作れません", d.display()), &e))?;
    Ok(d)
}

fn write_mail(r: &dyn Runner, name: &str, body: &str) -> Result<PathBuf> {
    let p = mail_dir(r)?.join(name);
    std::fs::write(&p, body).map_err(|e| Error::io(format!("{} に書けません", p.display()), &e))?;
    Ok(p)
}

/// repo の指定を Orca の selector にする。`id:`・`name:`・`path:` はそのまま、ほかは登録の repo から `owner/repo` または
/// `host/owner/repo` (`gitRemoteIdentity.canonicalKey` の `<host>/<owner>/<repo>`) か表示名で引く。
pub fn repo_selector(orca: &Orca<'_>, repo: &str, environment: Option<&str>) -> Result<String> {
    if ["id:", "name:", "path:"]
        .iter()
        .any(|p| repo.starts_with(p))
    {
        return Ok(repo.to_owned());
    }
    let mut args = vec!["repo", "list"];
    if let Some(e) = environment {
        args.extend(["--environment", e]);
    }
    let list = orca.json(&args)?;
    let suffix = format!("/{}", repo.to_ascii_lowercase());
    let found: Vec<&Value> = list["repos"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| {
            x["gitRemoteIdentity"]["canonicalKey"]
                .as_str()
                .is_some_and(|k| {
                    k.eq_ignore_ascii_case(repo) || k.to_ascii_lowercase().ends_with(&suffix)
                })
                || x["displayName"].as_str() == Some(repo)
        })
        .collect();
    match found.as_slice() {
        [one] => text(one, "id")
            .map(|id| format!("id:{id}"))
            .ok_or_else(|| Error::failure(format!("{repo}: repo の id が読めません"))),
        [] => Err(Error::config(format!(
            "{repo} は Orca に登録されていません (orca repo list で確かめる。登録はユーザーが Orca の画面の Add Project で)"
        ))),
        _ => Err(Error::config(format!(
            "{repo} に当たる repo が複数あります (id:<repoId> で渡す)"
        ))),
    }
}

/// 単一引用符で包む (Windows は PowerShell、ほかは POSIX sh)。
fn shell_quote(s: &str, windows: bool) -> String {
    if windows {
        format!("'{}'", s.replace('\'', "''"))
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

fn new(r: &dyn Runner, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<u8> {
    let p = args::parse(
        args,
        &Spec {
            flags: &["--chrome", "--dry-run", "--no-effort-cap"],
            values: &[
                "--label",
                "--brief",
                "--repo",
                "--environment",
                "--name",
                "--base",
                "--model",
                "--effort",
                "--ticket",
                "--cli",
            ],
        },
    )?;
    if p.help() {
        let _ = write!(out, "{USAGE}");
        return Ok(exit::OK);
    }
    if !p.positionals.is_empty() {
        return Err(Error::config(format!(
            "余分な引数です: {}",
            p.positionals.join(" ")
        )));
    }
    let need = |name: &str| -> Result<String> {
        p.value(name)?
            .map(str::to_owned)
            .ok_or_else(|| Error::config(format!("{name} が要ります (pjp child --help)")))
    };
    let label = need("--label")?;
    let brief_path = absolute(r, &need("--brief")?)?;
    let environment = p.value("--environment")?;
    let chrome = p.flag("--chrome");
    let no_effort_cap = p.flag("--no-effort-cap");
    let dry = p.flag("--dry-run");
    let explicit_model = match p.value("--model")? {
        Some(v) => Some(rules::validate_model(v, "--model")?),
        None => None,
    };
    let explicit_effort = match p.value("--effort")? {
        Some(v) => Some(rules::validate_effort(v, "--effort")?),
        None => None,
    };
    if let Some(cli) = p.value("--cli")?
        && cli != "claude"
    {
        return Err(Error::config(
            "Orca の会話の子は claude だけです (--cli claude)",
        ));
    }
    let (hub_path, _hub_table, hub_rules) = rules::load_hub_child(r)?;
    let (model, model_why) = match explicit_model {
        Some(m) => (Some(m.to_owned()), Some("--model から".to_owned())),
        None => match hub_rules.model_for(Cli::Claude) {
            Some((m, why)) => (Some(m.to_owned()), Some(format!("{why} から"))),
            None => (None, None),
        },
    };
    if explicit_effort.is_some() && model.is_none() {
        return Err(Error::config(
            "--effort は --model と組む (Orca の CLI の決まり)。--model <id> --effort <level> と渡すか、hub.toml の [child.claude].model を設定する",
        ));
    }
    let (desired_effort, mut effort_why) = match explicit_effort {
        Some(e) => (Some(e.to_owned()), Some("--effort から".to_owned())),
        None => match hub_rules.default_effort_for(Cli::Claude) {
            Some((e, why)) if model.is_some() => (Some(e.to_owned()), Some(format!("{why} から"))),
            Some((e, why)) => {
                let _ = writeln!(
                    err,
                    "note: {why} ({e}) は Orca では --model と組むため適用しません (--model か hub.toml の [child.claude].model を指定すると効きます)"
                );
                (None, None)
            }
            None => (None, None),
        },
    };
    let effort = match desired_effort {
        Some(desired) if !no_effort_cap => match hub_rules.max_effort_for(Cli::Claude) {
            Some((cap, cap_why)) => {
                let (eff, capped) = rules::cap_effort(&desired, cap);
                if capped {
                    let _ = writeln!(
                        err,
                        "note: effort {desired} は {cap_why} ({cap}) を超えるため {cap} に丸めて起動します (--no-effort-cap で外せる)"
                    );
                    effort_why = Some(format!("{cap_why} ({cap}) で上限キャップ (元: {desired})"));
                }
                Some(eff.to_owned())
            }
            None => Some(desired),
        },
        other => other,
    };
    if chrome && environment.is_some() {
        return Err(Error::config(
            "--chrome の子はこのマシンだけ (--environment とは組めない)",
        ));
    }
    if p.value("--repo")?.is_none() && !chrome {
        return Err(Error::config(
            "--repo が要ります (--chrome のブラウザだけの子なら省ける)",
        ));
    }
    let brief = read_text_file(&brief_path.to_string_lossy())?;
    // 依頼は、このマシンの子には読ませる 1 行、pair したサーバーの子には中身を渡す (そのファイルを読めない)
    let prompt = if environment.is_some() {
        brief.clone()
    } else {
        format!("{} を読んで、そのとおりに進める", brief_path.display())
    };
    if prompt.len() > CMDLINE_LIMIT {
        return Err(Error::config(format!(
            "依頼文が長すぎます ({} バイト。上限 {CMDLINE_LIMIT})。短くするか、このマシンの子にして読ませる",
            prompt.len()
        )));
    }

    let orca = Orca::new(r)?;
    let repo = match p.value("--repo")? {
        Some(v) => Some(repo_selector(&orca, v, environment)?),
        None => None,
    };
    let me = orca.current()?;
    let scope_ticket = p
        .value("--ticket")?
        .or_else(|| text(&me, "displayName").and_then(crate::mark::ticket_of));
    let rules_scope = rules::resolve_scope(r, scope_ticket);
    if !dry {
        rules::check_freshness(r, &rules_scope, &hub_rules, &hub_path)?;
    }
    let parent = match environment {
        Some(_) => {
            let key = me["identity"]["key"].as_str().ok_or_else(|| {
                Error::failure(
                    "この会話の worktree の identity が読めません (orca worktree current)",
                )
            })?;
            ("identity:".to_owned() + key, Some("local"))
        }
        None => ("active".to_owned(), None),
    };
    let (ledger, key) = open_ledger(r, &orca, p.value("--ticket")?)?;
    if dry {
        let letter = ledger.peek_next()?;
        let _ = writeln!(
            out,
            "[dry-run] 子 {letter} (親のチケット {key}): repo {} / environment {} / chrome {chrome} / 依頼 {} 文字",
            repo.as_deref().unwrap_or("(この会話の repo)"),
            environment.unwrap_or("local"),
            prompt.chars().count()
        );
        if let Some(m) = &model {
            let _ = writeln!(
                out,
                "  model: {m} ({})",
                model_why.as_deref().unwrap_or("既定")
            );
        }
        if let Some(e) = &effort {
            let _ = writeln!(
                out,
                "  effort: {e} ({})",
                effort_why.as_deref().unwrap_or("既定")
            );
        }
        rules::write_dry_run_rules(r, &rules_scope, out)?;
        return Ok(exit::OK);
    }

    let row = ledger.reserve(|_| Row {
        state: state::NEW.into(),
        machine: environment.unwrap_or_default().to_owned(),
        repo: repo.clone().unwrap_or_default(),
        cli: "claude".into(),
        effort: effort.clone().unwrap_or_default(),
        model: model.clone().unwrap_or_default(),
        chrome: if chrome { "1".into() } else { String::new() },
        created: r
            .now()
            .map(|t| t.to_jst().iso_minutes())
            .unwrap_or_default(),
        ..Row::default()
    })?;
    let letter = row.letter.clone();
    let fail = |e: Error| {
        let _ = ledger.update(&letter, |x| x.state = state::FAILED.into());
        e
    };
    let name = p.value("--name")?.map_or_else(
        || format!("child-{}", letter.to_ascii_lowercase()),
        str::to_owned,
    );

    // worktree を立てる
    let mut create = vec!["worktree", "create", "--name", &name];
    if let Some(e) = environment {
        create.extend(["--environment", e]);
    }
    if let Some(sel) = &repo {
        create.extend(["--repo", sel]);
    }
    create.extend(["--parent-worktree", &parent.0]);
    if let Some(pe) = parent.1 {
        create.extend(["--parent-environment", pe]);
    }
    if let Some(b) = p.value("--base")? {
        create.extend(["--base-branch", b]);
    }
    if !chrome {
        create.extend(["--agent", "claude", "--prompt", &prompt]);
        if let Some(m) = model.as_deref() {
            create.extend(["--model", m]);
        }
        if let Some(e) = effort.as_deref() {
            create.extend(["--effort", e]);
        }
    }
    let made = orca.json(&create).map_err(fail)?;
    let wt = &made["worktree"];
    let wid = text(wt, "id")
        .ok_or_else(|| {
            fail(Error::failure(
                "答えに worktree の id がありません (orca worktree create)",
            ))
        })?
        .to_owned();
    let mut handle = text(&made["launch"]["outcome"], "handle")
        .or_else(|| text(&made, "agentTerminalHandle"))
        .map(str::to_owned);

    if chrome {
        let cmdline = chrome_command(r, &prompt, model.as_deref(), effort.as_deref())?;
        let title = format!("{letter}: {label}");
        let term = orca
            .json(&[
                "terminal",
                "create",
                "--worktree",
                &format!("id:{wid}"),
                "--title",
                &title,
                "--command",
                &cmdline,
            ])
            .map_err(fail)?;
        handle = text(&term["terminal"], "handle")
            .or_else(|| text(&term, "handle"))
            .map(str::to_owned);
    }

    // サイドバーの名前
    let shown = format!("{letter}: {label}");
    let sel = format!("id:{wid}");
    if let Err(e) = orca.set(&sel, environment, &["--display-name", &shown]) {
        let _ = writeln!(err, "note: 子の worktree の名前を付けられない ({e})");
    }

    // 報告の宛先の dispatch
    let mut mail_id = String::new();
    match &handle {
        Some(h) => {
            if chrome {
                // claude が立つのを少し待つ (mail の知らせが入力欄に届くように)。待ちに失敗しても進める
                let _ = orca.json(&[
                    "terminal",
                    "wait",
                    "--terminal",
                    h,
                    "--for",
                    "tui-idle",
                    "--timeout-ms",
                    "60000",
                ]);
            }
            match dispatch_destination(r, &orca, h, environment, &letter, &key) {
                Ok(id) => mail_id = id,
                Err(e) => {
                    let _ = writeln!(
                        err,
                        "!! 報告の宛先の mail を送れなかった ({e})。pjp child send {letter} '報告は… に reply で' で頼み直す"
                    );
                }
            }
        }
        None => {
            let _ = writeln!(
                err,
                "!! 子の端末の handle が答えに無い。報告の宛先の mail を送れなかった (orca worktree ps で子を探す)"
            );
        }
    }

    let now = r
        .now()
        .map(|t| t.to_jst().iso_minutes())
        .unwrap_or_default();
    ledger
        .update(&letter, |x| {
            x.state = state::LIVE.into();
            x.terminal = handle.clone().unwrap_or_default();
            x.name = shown.clone();
            x.worktree = wid.clone();
            x.checkout = text(wt, "path").unwrap_or_default().to_owned();
            x.branch = text(wt, "branch")
                .map(|b| b.trim_start_matches("refs/heads/").to_owned())
                .unwrap_or_default();
            x.mail = mail_id.clone();
            x.updated = now.clone();
        })
        .map_err(fail)?;

    let _ = writeln!(out, "子 {letter} を立てた (親のチケット {key})");
    let _ = writeln!(out, "  worktree: {wid}");
    let _ = writeln!(out, "  handle: {}", handle.as_deref().unwrap_or("-"));
    let _ = writeln!(
        out,
        "  mail: {}",
        if mail_id.is_empty() { "-" } else { &mail_id }
    );
    if let Some(o) = text(&made["launch"]["prompt"], "outcome") {
        let _ = writeln!(out, "  依頼: {o}");
    }
    if chrome {
        let _ = writeln!(
            out,
            "note: --chrome の子は端末で claude --chrome を起こした。Orca が起動の行に --plugin-dir を足し、新しい worktree の信頼の確認が出る (子の画面で答える)"
        );
    }
    Ok(exit::OK)
}

/// `claude --chrome` の起動の行 (端末の shell に打つ)。
fn chrome_command(
    r: &dyn Runner,
    prompt: &str,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<String> {
    if prompt.contains(['\n', '\r']) {
        return Err(Error::config("--chrome の依頼は 1 行にする"));
    }
    let win = r.windows();
    let mut parts = vec!["claude".to_owned()];
    let mut cfg = claude_config_args()?;
    if let Some(m) = model {
        // 子の既定のモデルより、渡したモデルを先にする
        if let Some(i) = cfg.iter().position(|a| a == "--model") {
            cfg.drain(i..(i + 2).min(cfg.len()));
        }
        cfg.extend(["--model".to_owned(), m.to_owned()]);
    }
    parts.extend(cfg.iter().map(|a| shell_quote(a, win)));
    if let Some(e) = effort {
        parts.push("--effort".to_owned());
        parts.push(shell_quote(e, win));
    }
    parts.push("--chrome".to_owned());
    parts.push(shell_quote(prompt, win));
    Ok(parts.join(" "))
}

/// 報告の宛先の dispatch を子の handle へ送り、mail の id を返す。
fn dispatch_destination(
    r: &dyn Runner,
    orca: &Orca<'_>,
    handle: &str,
    environment: Option<&str>,
    letter: &str,
    key: &str,
) -> Result<String> {
    let body = format!(
        "ハブ ({key}) からの報告の宛先です。チケットを切った・問いがある・止まった・PR を出したときは、この mail の id に \
         `orca orchestration reply --id <この mail の id> --body-file <ファイル> --json` で返してください (ファイルは scratchpad に書く)。\
         何度 reply しても届きます。ユーザーに決めてもらうことが出たら、質問と選択肢を reply で送ってターンを終え、届いた答えに従ってください。\n"
    );
    let file = write_mail(
        r,
        &format!("{}-{letter}-dest.md", crate::ledger::sanitize_key(key)),
        &body,
    )?;
    send_mail(
        orca,
        handle,
        environment,
        &format!("{letter}: 報告の宛先"),
        &file,
    )
}

fn send_mail(
    orca: &Orca<'_>,
    handle: &str,
    environment: Option<&str>,
    subject: &str,
    file: &std::path::Path,
) -> Result<String> {
    let file = file.to_string_lossy();
    let mut args = vec![
        "orchestration",
        "send",
        "--to",
        handle,
        "--type",
        "dispatch",
        "--subject",
        subject,
        "--body-file",
        &file,
    ];
    if let Some(e) = environment {
        args.extend(["--on", e]);
    }
    let res = orca.json(&args)?;
    Ok(text(&res, "messageId")
        .or_else(|| text(&res["message"], "id"))
        .or_else(|| text(&res, "id"))
        .unwrap_or_default()
        .to_owned())
}

fn find_row(ledger: &Ledger, letter: &str) -> Result<Row> {
    ledger.find(letter)?.ok_or_else(|| {
        Error::failure(format!(
            "子 {} は控えにありません (pjp child ls で確かめる)",
            letter.to_ascii_uppercase()
        ))
    })
}

fn ls(r: &dyn Runner, args: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = args::parse(
        args,
        &Spec {
            flags: &["--all"],
            values: &["--ticket"],
        },
    )?;
    if p.help() {
        let _ = write!(out, "{USAGE}");
        return Ok(exit::OK);
    }
    let orca = Orca::new(r)?;
    let (ledger, key) = open_ledger(r, &orca, p.value("--ticket")?)?;
    let _ = writeln!(
        out,
        "子 (親のチケット {key}。控え: {})",
        ledger.path().display()
    );
    let mut shown = 0;
    for row in ledger.rows()? {
        if row.cleaned() && !p.flag("--all") {
            continue;
        }
        shown += 1;
        let status = if row.cleaned() {
            "片付けた".to_owned()
        } else if row.worktree.is_empty() {
            format!("立っていない ({})", row.state)
        } else {
            worktree_status(&orca, &row)
        };
        let _ = writeln!(
            out,
            "  {}  {}  handle {}  mail {}  worktree {}{}  {status}",
            row.letter,
            row.name,
            or_dash(&row.terminal),
            or_dash(&row.mail),
            or_dash(&row.worktree),
            if row.machine.is_empty() {
                String::new()
            } else {
                format!("  environment {}", row.machine)
            },
        );
    }
    if shown == 0 {
        let _ = writeln!(out, "  (なし)");
    }
    Ok(exit::OK)
}

fn or_dash(s: &str) -> &str {
    if s.is_empty() { "-" } else { s }
}

/// 控えの子の Orca の worktree の状態 (`workspaceStatus`・コメント)。
fn worktree_status(orca: &Orca<'_>, row: &Row) -> String {
    let mut args = vec!["worktree", "list"];
    if let Some(e) = row.machine() {
        args.extend(["--environment", e]);
    }
    match orca.json(&args) {
        Ok(list) => list["worktrees"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|w| w["id"].as_str() == Some(row.worktree.as_str()))
            .map_or_else(
                || "Orca に worktree が無い (閉じた)".to_owned(),
                |w| {
                    let st = text(w, "workspaceStatus").unwrap_or("-");
                    match text(w, "comment") {
                        Some(c) => format!("{st}「{c}」"),
                        None => st.to_owned(),
                    }
                },
            ),
        Err(e) => format!("(確かめられない: {e})"),
    }
}

fn send(r: &dyn Runner, args: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = args::parse(
        args,
        &Spec {
            flags: &[],
            values: &["--file", "--ticket"],
        },
    )?;
    if p.help() {
        let _ = write!(out, "{USAGE}");
        return Ok(exit::OK);
    }
    let (letter, text_arg) = match p.positionals.as_slice() {
        [l] if p.value("--file")?.is_some() => (l.as_str(), None),
        [l, t] if p.value("--file")?.is_none() => (l.as_str(), Some(t.as_str())),
        _ => {
            return Err(Error::config(
                "pjp child send <英字> (--file <ファイル> | <文>)",
            ));
        }
    };
    let body = match (p.value("--file")?, text_arg) {
        (Some(f), _) => read_text_file(&absolute(r, f)?.to_string_lossy())?,
        (None, Some(t)) => t.to_owned(),
        (None, None) => unreachable!("上で断った"),
    };
    let orca = Orca::new(r)?;
    let (ledger, key) = open_ledger(r, &orca, p.value("--ticket")?)?;
    let row = find_row(&ledger, letter)?;
    if row.terminal.is_empty() {
        return Err(Error::failure(format!(
            "子 {} には端末の handle がありません ({})",
            row.letter, row.state
        )));
    }
    let secs = r.now()?.secs;
    let file = write_mail(
        r,
        &format!(
            "{}-{}-{secs}.md",
            crate::ledger::sanitize_key(&key),
            row.letter
        ),
        &body,
    )?;
    let subject = format!("{}: 頼み足し", row.letter);
    let id = send_mail(&orca, &row.terminal, row.machine(), &subject, &file)?;
    let _ = writeln!(out, "子 {} へ mail を送った ({})", row.letter, or_dash(&id));
    Ok(exit::OK)
}

fn read(r: &dyn Runner, args: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = args::parse(
        args,
        &Spec {
            flags: &[],
            values: &["--ticket"],
        },
    )?;
    if p.help() {
        let _ = write!(out, "{USAGE}");
        return Ok(exit::OK);
    }
    let [letter] = p.positionals.as_slice() else {
        return Err(Error::config("pjp child read <英字>"));
    };
    let orca = Orca::new(r)?;
    let (ledger, _) = open_ledger(r, &orca, p.value("--ticket")?)?;
    let row = find_row(&ledger, letter)?;
    if row.terminal.is_empty() {
        return Err(Error::failure(format!(
            "子 {} には端末の handle がありません",
            row.letter
        )));
    }
    let mut args = vec!["terminal", "read", "--terminal", &row.terminal, "--screen"];
    if let Some(e) = row.machine() {
        args.extend(["--environment", e]);
    }
    let res = orca.json(&args)?;
    match res["terminal"]["tail"].as_array() {
        Some(lines) => {
            for l in lines.iter().filter_map(Value::as_str) {
                let _ = writeln!(out, "{l}");
            }
        }
        None => {
            let _ = writeln!(out, "{res}");
        }
    }
    Ok(exit::OK)
}
