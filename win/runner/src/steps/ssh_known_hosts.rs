//! ssh-known-hosts (order 91): github.com の SSH のホスト鍵 (GitHub が公開している値。clone の `win/openssh/github-known-hosts`) のうち、
//! `%USERPROFILE%\.ssh\known_hosts` に無いものを書き足す。Windows にしか無い手順 (WSL の setup に同じ手順は無い)。
//!
//! 初めて github.com に ssh でつなぐとき (git clone・ghq get の ssh の URL) に、ホスト鍵を確かめる問い (`Are you sure you want to continue
//! connecting`) で止まらず、偽の相手にも気づけるようにする。
//!
//! - on/off は ssh の設定の手順 (`ssh-config`) と同じ道具の switch `pjpPrivateRepos` (github.com に ssh でつなぐ設定を dotfiles-private から置く
//!   ホスト)。off のホストでは流さない (前に足した行も消さない)
//! - 鍵のファイルの行のホストの欄は `github.com,ssh.github.com,[ssh.github.com]:443`。ssh の設定で github.com を 443 番へつなぐ
//!   (`Hostname ssh.github.com`・`Port 443`) と、ssh は known_hosts を `[ssh.github.com]:443` で引く (GitHub の文書のとおり、鍵は github.com と同じ)
//! - 足すのは、鍵 (種類と base64) ごとに、同じ鍵の行が名前をそのまま書いて受け持っていないホストだけ (いくつの行に分かれていてもよい。
//!   大文字小文字は問わない)。`HashKnownHosts` で名前を隠した行 (`|1|…`)・ワイルドカード・否定の名前は読まないので、その行しか無ければ名前を
//!   書いた行を足す (同じ鍵の行が重なっても ssh は困らない)。ほかの行には触らず、末尾に足す (無ければ `.ssh` とファイルを作る)
//! - GitHub が 2023-03-24 に替えた前の RSA の鍵 (秘密の鍵が漏れた) が残っていれば、⚠ (manual) で `ssh-keygen -R github.com` を案内する
//!   (runner は消さない。消すと、その後の apply で今の鍵を足し直す)
//! - check と dry-run は書かない

use super::{ApplyDecision, Gate, Mode, Outcome, Step, StepInfo, skip_if_no_action};
use crate::context::{Ctx, join_segments};
use crate::fsutil;
use crate::host::PJP_PRIVATE_REPOS;
use crate::report::Kind;
use std::path::Path;

/// GitHub のホスト鍵 (repo からの相対)
pub const KEYS_REL: &str = "win/openssh/github-known-hosts";
/// GitHub が 2023-03-24 に替えた前の RSA の鍵 (指紋 SHA256:nThbg6kXUpJWGl7E1IGOCspRomTxdCARLviKw6E5SY8。秘密の鍵が漏れたので、残っていれば消す)
const REVOKED_RSA: &str = "AAAAB3NzaC1yc2EAAAABIwAAAQEAq2A7hRGmdnm9tUDbO9IDSwBK6TbQa+PXYPCPy6rbTrTtw7PHkccKrpp0yVhp5HdEIcKr6pLlVDBfOLX9QUsyCOV0wzfjIJNlGEYsdlLJizHhbn2mUjvSAHQqZETYP81eFzLQNnPHt4EVVUh7VfDESU84KezmD5QlWpXLmvU31/yMf+Se8xhHTvKSCZIFImWwoG6mbUoWf9nzpIoaSjB+weqqUUmpaaasXVal72J+UX2B+2RPW3RcT0eOzQgqlJL3RKrTJvdsjE3JEAvGq3lGHSZXy28G3skua2SmVi/w4yCE6gbODqnTWlg7+wC604ydGXA8VJiS5ap43JXiUFFAaQ==";

pub struct SshKnownHosts;

impl Step for SshKnownHosts {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: "ssh-known-hosts",
            order: 91,
            title: "github.com の SSH のホスト鍵を %USERPROFILE%\\.ssh\\known_hosts に足す",
            // ssh の設定の手順 (ssh-config) と同じ。github.com に ssh でつなぐ設定を置くホスト
            gate: Gate::Tool(PJP_PRIVATE_REPOS),
            ported: true,
        }
    }

    fn run(&self, ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
        sync(ctx, mode)
    }

    fn apply_decision(
        &self,
        _ctx: &Ctx,
        _force: bool,
        check_outcomes: &[Outcome],
    ) -> ApplyDecision {
        skip_if_no_action(check_outcomes)
    }
}

/// known_hosts の 1 行の欄 (ホストの欄・鍵の種類・base64)。コメント・空の行・`@revoked` などの印の行・欄の足りない行は None
fn fields_of(line: &str) -> Option<(&str, &str, &str)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') || t.starts_with('@') {
        return None;
    }
    let mut fields = t.split_whitespace();
    Some((fields.next()?, fields.next()?, fields.next()?))
}

/// known_hosts の 1 行の鍵 (種類と base64)
fn key_of(line: &str) -> Option<(&str, &str)> {
    fields_of(line).map(|(_, kind, blob)| (kind, blob))
}

/// ホストの欄のうち、名前をそのまま書いたもの (小文字にする)。名前を隠した欄 (`|1|…`)・否定 (`!…`)・ワイルドカード (`*`・`?`) は読まない
fn plain_hosts(field: &str) -> Vec<String> {
    if field.starts_with('|') {
        return Vec::new();
    }
    field
        .split(',')
        .filter(|h| !h.is_empty() && !h.starts_with('!') && !h.contains(['*', '?']))
        .map(str::to_ascii_lowercase)
        .collect()
}

/// GitHub のホスト鍵のファイルを読む (`github.com,… <種類> <base64>` の行)。読めない・行が無ければ誤りの文
fn load_keys(path: &Path) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("{KEYS_REL} が読めない ({}: {e})", path.display()))?;
    let lines: Vec<String> = text
        .lines()
        .filter(|l| key_of(l).is_some())
        .map(|l| l.trim().to_string())
        .collect();
    if lines.is_empty() {
        return Err(format!("{KEYS_REL} に鍵の行が無い"));
    }
    Ok(lines)
}

/// 足す行。鍵のファイルの行ごとに、同じ鍵 (種類と base64) の known_hosts の行が名前をそのまま書いて受け持っていないホストを並べる
/// (全部受け持っていれば足さない)
fn missing_lines(keys: &[String], known: &str) -> Vec<String> {
    let have: Vec<(Vec<String>, &str, &str)> = known
        .lines()
        .filter_map(fields_of)
        .map(|(hosts, kind, blob)| (plain_hosts(hosts), kind, blob))
        .collect();
    let mut out = Vec::new();
    for line in keys {
        let Some((hosts, kind, blob)) = fields_of(line) else {
            continue;
        };
        let covered: Vec<&String> = have
            .iter()
            .filter(|(_, k, b)| *k == kind && *b == blob)
            .flat_map(|(h, _, _)| h)
            .collect();
        let missing: Vec<&str> = hosts
            .split(',')
            .filter(|h| !covered.iter().any(|c| **c == h.to_ascii_lowercase()))
            .collect();
        if !missing.is_empty() {
            out.push(format!("{} {kind} {blob}", missing.join(",")));
        }
    }
    out
}

/// 足す行を出す字 (`<種類> (<ホスト>)`)
fn describe(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|l| fields_of(l))
        .map(|(hosts, kind, _)| format!("{kind} ({hosts})"))
        .collect()
}

/// 前の RSA の鍵が残っているか
fn has_revoked(known: &str) -> bool {
    known
        .lines()
        .filter_map(key_of)
        .any(|(kind, blob)| kind == "ssh-rsa" && blob == REVOKED_RSA)
}

/// 足した後の中身 (末尾に改行が無ければ足してから、無い行を足す)
fn appended(known: &str, add: &[String]) -> String {
    let mut out = known.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    for l in add {
        out.push_str(l);
        out.push('\n');
    }
    out
}

fn revoked_outcome() -> Outcome {
    Outcome::new(
        Kind::Manual,
        "known_hosts に、GitHub が 2023-03-24 に替えた前の RSA の鍵が残っている (秘密の鍵が漏れた鍵)",
    )
    .note("PowerShell で ssh-keygen -R github.com を打って消し、dotfiles apply --steps ssh-known-hosts を流し直す (今の鍵を足し直す)")
}

fn sync(ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
    let keys = match load_keys(&ctx.repo_path(KEYS_REL)) {
        Ok(k) => k,
        Err(e) => {
            ctx.say(format!("!! {e}"));
            return vec![Outcome::new(Kind::Failed, e)];
        }
    };
    let ssh_dir = join_segments(&ctx.roots.user_profile, ".ssh");
    let path = ssh_dir.join("known_hosts");
    let known = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            ctx.say(format!("!! {} が読めません: {e}", path.display()));
            return vec![
                Outcome::new(Kind::Failed, format!("known_hosts が読めない ({e})"))
                    .note(format!("{} のアクセス権を確かめる", path.display())),
            ];
        }
    };
    let add = missing_lines(&keys, &known);
    let mut out = Vec::new();
    if add.is_empty() {
        ctx.say(format!(
            "github.com のホスト鍵 ({} 個) は {} にあります。",
            keys.len(),
            path.display()
        ));
        out.push(Outcome::new(Kind::Ok, "揃っている"));
    } else {
        let kinds: Vec<&str> = add
            .iter()
            .filter_map(|l| key_of(l))
            .map(|(k, _)| k)
            .collect();
        let what = format!(
            "github.com のホスト鍵が {} 個足りない ({})",
            add.len(),
            kinds.join("・")
        );
        match mode {
            Mode::Check => out.push(Outcome::new(
                Kind::Missing,
                format!("{what} → apply で足す"),
            )),
            Mode::DryRun { .. } => {
                ctx.say(format!(
                    "[dry-run] {} に足す: {}",
                    path.display(),
                    describe(&add).join("・")
                ));
                out.push(Outcome::new(
                    Kind::Missing,
                    format!("{what} → apply で足す"),
                ));
            }
            Mode::Apply { .. } => {
                let written = std::fs::create_dir_all(&ssh_dir)
                    .and_then(|()| fsutil::write_atomic(&path, appended(&known, &add).as_bytes()));
                match written {
                    Ok(()) => {
                        ctx.say(format!(
                            "{} に github.com のホスト鍵を足しました: {}",
                            path.display(),
                            describe(&add).join("・")
                        ));
                        out.push(Outcome::new(Kind::Ok, "足した"));
                    }
                    Err(e) => {
                        ctx.say(format!("!! {} に書けません: {e}", path.display()));
                        out.push(
                            Outcome::new(Kind::Failed, format!("known_hosts に書けない ({e})"))
                                .note(format!("{} のアクセス権を確かめる", path.display())),
                        );
                    }
                }
            }
        }
    }
    if has_revoked(&known) {
        ctx.say("!! known_hosts に、GitHub が替えた前の RSA の鍵が残っています (ssh-keygen -R github.com で消す)。");
        out.push(revoked_outcome());
    }
    out
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - clone の github.com の鍵は 3 つ (ed25519・ecdsa・rsa) で、ホストの欄は github.com・ssh.github.com・[ssh.github.com]:443。指紋 (base64 の
    //!   中身の SHA-256) が GitHub の公開している値と同じ。前の RSA の鍵の指紋も公開された値
    //! - known_hosts が無ければ作り、足りないホストの行だけを末尾に足す (ほかの行は変えない。末尾に改行が無ければ足してから)。同じ鍵の行が
    //!   名前をそのまま書いたホストを受け持つ (行が分かれていても・大文字小文字が違っても)。名前を隠した行・ワイルドカード・否定・別の鍵・
    //!   コメント・`@revoked` の行は数えない
    //! - check と dry-run は書かない。足し終えた後はもう足さない
    //! - 前の RSA の鍵が残っていれば ⚠ (manual) で ssh-keygen -R を案内し、消さない
    //! - on/off は pjpPrivateRepos (ssh-config と同じ)

    use super::*;
    use crate::host::{Groups, HostValues};
    use crate::manifest::Roots;
    use crate::process::{Exit, RunResult};
    use crate::testutil::{FakeSys, TempDir};
    use sha2::{Digest, Sha256};

    /// 試験の中だけの base64 の decode (指紋を出すため)
    fn b64decode(s: &str) -> Vec<u8> {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = Vec::new();
        let mut buf = 0u32;
        let mut bits = 0;
        for c in s.bytes().filter(|c| *c != b'=') {
            let v = TABLE.iter().position(|t| *t == c).unwrap() as u32;
            buf = (buf << 6) | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((buf >> bits) as u8);
                buf &= (1 << bits) - 1;
            }
        }
        out
    }

    fn b64encode(bytes: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let b = [
                chunk[0],
                *chunk.get(1).unwrap_or(&0),
                *chunk.get(2).unwrap_or(&0),
            ];
            let v = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
            for i in 0..=chunk.len() {
                out.push(TABLE[((v >> (18 - 6 * i)) & 0x3f) as usize] as char);
            }
        }
        out
    }

    /// OpenSSH の指紋 (SHA256:<base64。= は除く>)
    fn fingerprint(blob: &str) -> String {
        format!("SHA256:{}", b64encode(&Sha256::digest(b64decode(blob))))
    }

    fn repo_keys() -> Vec<String> {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        load_keys(&repo.join(KEYS_REL)).unwrap()
    }

    #[test]
    fn github_keys_match_the_published_fingerprints() {
        let keys = repo_keys();
        let got: Vec<(String, String)> = keys
            .iter()
            .map(|l| {
                let (kind, blob) = key_of(l).unwrap();
                assert!(
                    l.starts_with("github.com,ssh.github.com,[ssh.github.com]:443 "),
                    "{l}"
                );
                (kind.to_string(), fingerprint(blob))
            })
            .collect();
        // GitHub の文書「GitHub の SSH キーのフィンガープリント」と api.github.com/meta の ssh_key_fingerprints の値
        assert_eq!(
            got,
            vec![
                (
                    "ssh-ed25519".to_string(),
                    "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU".to_string()
                ),
                (
                    "ecdsa-sha2-nistp256".to_string(),
                    "SHA256:p2QAMXNIC1TJYWeIOttrVc98/R1BUFWu3/LiyKgUfQM".to_string()
                ),
                (
                    "ssh-rsa".to_string(),
                    "SHA256:uNiVztksCsDhcc0u9e8BujQXVUpKZIDTMczCvj3tD2s".to_string()
                ),
            ]
        );
        assert_eq!(
            fingerprint(REVOKED_RSA),
            "SHA256:nThbg6kXUpJWGl7E1IGOCspRomTxdCARLviKw6E5SY8"
        );
    }

    #[test]
    fn missing_lines_add_hosts_not_covered_by_the_same_key() {
        let keys = repo_keys();
        assert_eq!(missing_lines(&keys, ""), keys);
        assert!(missing_lines(&keys, &format!("{}\n", keys.join("\n"))).is_empty());
        let (_, ed) = key_of(&keys[0]).unwrap();
        let (_, ec) = key_of(&keys[1]).unwrap();
        let (_, rsa) = key_of(&keys[2]).unwrap();
        // github.com だけの行 (前に手で足した・初めてつないだとき) なら、ssh.github.com と 443 番の名前だけを足す
        assert_eq!(
            missing_lines(&keys, &format!("github.com ssh-ed25519 {ed}\n")),
            vec![
                format!("ssh.github.com,[ssh.github.com]:443 ssh-ed25519 {ed}"),
                keys[1].clone(),
                keys[2].clone(),
            ]
        );
        // 行が分かれていても、大文字小文字が違っても、同じ鍵の行が名前を書いていれば受け持つ (IP を並べた行も)
        let known = format!(
            "GitHub.com,140.82.112.3 ssh-ed25519 {ed}\n[ssh.github.com]:443 ssh-ed25519 {ed}\nssh.github.com ssh-ed25519 {ed}\n\
             github.com,ssh.github.com,[ssh.github.com]:443 ecdsa-sha2-nistp256 {ec}\n"
        );
        assert_eq!(missing_lines(&keys, &known), vec![keys[2].clone()]);
        // 名前を隠した行・ワイルドカード・否定・別の鍵・コメント・@revoked の行は数えない
        let known = format!(
            "# github.com ssh-rsa {rsa}\n|1|abc=|def= ssh-rsa {rsa}\n*.github.com ssh-rsa {rsa}\n!github.com ssh-rsa {rsa}\n\
             @revoked github.com ssh-rsa {rsa}\ngithub.com ssh-rsa AAAAother\n"
        );
        assert_eq!(missing_lines(&keys, &known), keys);
        assert_eq!(
            describe(&missing_lines(
                &keys,
                &format!("github.com ssh-ed25519 {ed}\n")
            ))[0],
            "ssh-ed25519 (ssh.github.com,[ssh.github.com]:443)"
        );
        assert_eq!(
            appended("a b c", &keys[..1]),
            format!("a b c\n{}\n", keys[0])
        );
        assert_eq!(appended("", &keys[..1]), format!("{}\n", keys[0]));
        assert!(has_revoked(&format!("github.com ssh-rsa {REVOKED_RSA}\n")));
        assert!(!has_revoked(&format!("{}\n", keys.join("\n"))));
    }

    struct Env {
        t: TempDir,
    }

    impl Env {
        fn new() -> Self {
            let t = TempDir::new("known-hosts");
            let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
            t.write(
                &format!("repo/{KEYS_REL}"),
                &std::fs::read_to_string(repo.join(KEYS_REL)).unwrap(),
            );
            Env { t }
        }

        fn known(&self) -> std::path::PathBuf {
            self.t.path().join("home").join(".ssh").join("known_hosts")
        }

        fn run(&self, mode: Mode) -> (Vec<Outcome>, String) {
            let sys = FakeSys::new(|_| RunResult {
                exit: Exit::Code(0),
                output: vec![],
            });
            let mut out = Vec::new();
            let o = {
                let mut ctx = Ctx {
                    repo: self.t.path().join("repo"),
                    roots: Roots::from_home(&self.t.path().join("home")),
                    state_dir: self.t.path().join("state"),
                    host: HostValues::missing(Path::new("h.toml"), Groups::embedded().unwrap()),
                    sys: &sys,
                    out: &mut out,
                };
                SshKnownHosts.run(&mut ctx, mode)
            };
            (o, String::from_utf8(out).unwrap())
        }
    }

    #[test]
    fn adds_missing_keys_only_in_apply() {
        let e = Env::new();
        for mode in [Mode::Check, Mode::DryRun { force: false }] {
            let (o, _) = e.run(mode);
            assert_eq!(
                o,
                vec![Outcome::new(
                    Kind::Missing,
                    "github.com のホスト鍵が 3 個足りない (ssh-ed25519・ecdsa-sha2-nistp256・ssh-rsa) → apply で足す"
                )]
            );
            assert!(!e.known().exists());
        }
        let (o, out) = e.run(Mode::Apply { force: false });
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "足した")], "{out}");
        assert_eq!(
            std::fs::read_to_string(e.known()).unwrap(),
            format!("{}\n", repo_keys().join("\n"))
        );
        let (o, _) = e.run(Mode::Apply { force: false });
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃っている")]);

        // ほかの行は変えず、無い鍵だけを末尾に足す
        let e = Env::new();
        let keys = repo_keys();
        std::fs::create_dir_all(e.known().parent().unwrap()).unwrap();
        std::fs::write(
            e.known(),
            format!("example.com ssh-ed25519 AAAAx\n{}", keys[2]),
        )
        .unwrap();
        let (o, _) = e.run(Mode::Apply { force: false });
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "足した")]);
        assert_eq!(
            std::fs::read_to_string(e.known()).unwrap(),
            format!(
                "example.com ssh-ed25519 AAAAx\n{}\n{}\n{}\n",
                keys[2], keys[0], keys[1]
            )
        );

        // github.com だけの行 (前の形) には、ssh.github.com と 443 番の名前の行を足す。足した後はもう足さない
        let e = Env::new();
        let old: String = keys
            .iter()
            .map(|k| {
                let (kind, blob) = key_of(k).unwrap();
                format!("github.com {kind} {blob}\n")
            })
            .collect();
        std::fs::create_dir_all(e.known().parent().unwrap()).unwrap();
        std::fs::write(e.known(), &old).unwrap();
        let (o, out) = e.run(Mode::DryRun { force: false });
        assert_eq!(
            o,
            vec![Outcome::new(
                Kind::Missing,
                "github.com のホスト鍵が 3 個足りない (ssh-ed25519・ecdsa-sha2-nistp256・ssh-rsa) → apply で足す"
            )]
        );
        assert!(
            out.contains("ssh-ed25519 (ssh.github.com,[ssh.github.com]:443)"),
            "{out}"
        );
        let (o, _) = e.run(Mode::Apply { force: false });
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "足した")]);
        let text = std::fs::read_to_string(e.known()).unwrap();
        assert!(text.starts_with(&old), "{text}");
        assert_eq!(text.lines().count(), 6);
        assert!(
            text.lines()
                .skip(3)
                .all(|l| l.starts_with("ssh.github.com,[ssh.github.com]:443 ")),
            "{text}"
        );
        let (o, _) = e.run(Mode::Apply { force: false });
        assert_eq!(o, vec![Outcome::new(Kind::Ok, "揃っている")]);
    }

    #[test]
    fn revoked_rsa_key_is_reported_and_kept() {
        let e = Env::new();
        std::fs::create_dir_all(e.known().parent().unwrap()).unwrap();
        let old = format!("github.com ssh-rsa {REVOKED_RSA}\n");
        std::fs::write(e.known(), &old).unwrap();
        let (o, _) = e.run(Mode::Apply { force: false });
        assert_eq!(o.len(), 2);
        assert_eq!(o[0], Outcome::new(Kind::Ok, "足した"));
        assert_eq!(o[1], revoked_outcome());
        assert!(
            std::fs::read_to_string(e.known())
                .unwrap()
                .starts_with(&old)
        );
    }

    #[test]
    fn missing_key_file_fails_and_gate_is_private_repos() {
        let e = Env::new();
        std::fs::remove_file(e.t.path().join("repo").join(KEYS_REL)).unwrap();
        let (o, _) = e.run(Mode::Check);
        assert_eq!(o[0].kind, Kind::Failed);
        assert_eq!(SshKnownHosts.info().gate, Gate::Tool("pjpPrivateRepos"));
        assert!(SshKnownHosts.info().ported);
    }
}
