//! 手順 sshd の前段: ホストの値の `[sshd.tailnetTcpPorts]` から、tailnet から開ける TCP のポートの写し
//! (`%LOCALAPPDATA%\dotfiles\sshd\tailnet-tcp-ports.json`) を置く・消す。
//!
//! 鍵の写し (`sshd_keys`)・ユーザーと送り元の写し (`sshd_allow`) と同じ段・同じ置き場で流す。`Install-Sshd.ps1` は既定でこの写しを読み、
//! Windows Firewall の拒否の規則に写す (開けるポートを tailnet の拒否の規則から外し、ポートごとに、tailnet のうち送り元でないアドレスと、tailnet と
//! localhost の外から来るものを止める規則を足す)。手で打つ `Install-Sshd` (UAC で揃える本番) も同じ値を使う (引数で渡すだけだと、手で打つ
//! `Install-Sshd` が値を知らず、開けたポートを閉じ直す)。ユーザーと送り元の写し (`allow.json`) と別のファイルにするのは、値の無いホストの
//! `allow.json` を 1 バイトも変えないため。
//!
//! - 書かない (None): 写しを置かず、前の写しは消す。Install-Sshd は開けるポートを持たない (拒否の規則は前と同じ 3 つ)
//! - 書く: ポートの小さい順に、ポートと送り元の list
//!
//! 写しは中身が同じなら書かない。check と dry-run は差を出すだけ、apply は置く・消す。値を Windows Firewall に揃えるのは、PowerShell の
//! `Install-Sshd` (UAC。手順 sshd はずれを知らせるだけ)。

use super::{Mode, Outcome};
use crate::context::Ctx;
use crate::ojson::OValue;
use crate::report::Kind;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// 写しの置き場 (Install-Sshd.ps1 の -PortsCopy の既定と同じ)
pub fn copy_path(ctx: &Ctx) -> PathBuf {
    ctx.roots
        .local_app_data
        .join("dotfiles")
        .join("sshd")
        .join("tailnet-tcp-ports.json")
}

/// 写しの中身 (2 字下げの JSON と末尾の改行。BOM は付けない)。欄の並びは version・note・tailnetTcpPorts で、tailnetTcpPorts はポートの小さい順の
/// `{ "port": <数>, "from": [<送り元>…] }` の並び。見本 `win/openssh/fixtures/tailnet-tcp-ports.json` と 1 バイトも違わない形 (Install-Sshd.Tests.ps1 が
/// 同じ見本を ConvertFrom-PortsCopy で読む)
pub fn copy_text(ports: &BTreeMap<u16, Vec<String>>) -> String {
    let list = ports
        .iter()
        .map(|(port, from)| {
            OValue::Object(vec![
                ("port".to_string(), OValue::Number((*port).into())),
                (
                    "from".to_string(),
                    OValue::Array(from.iter().map(|s| OValue::String(s.clone())).collect()),
                ),
            ])
        })
        .collect();
    OValue::Object(vec![
        ("version".to_string(), OValue::Number(1.into())),
        (
            "note".to_string(),
            OValue::String(
                "dotfiles の写し (Windows の runner の手順 sshd が書く。手で直さない)。元は dotfiles-private の win/hosts/<ユーザー>@<PC>.toml の [sshd.tailnetTcpPorts]。Install-Sshd が Windows Firewall の拒否の規則に写す"
                    .to_string(),
            ),
        ),
        ("tailnetTcpPorts".to_string(), OValue::Array(list)),
    ])
    .to_pretty()
}

/// 出力に添える値の言い方 (「8443 (送り元 2 個)・50000 (送り元 1 個)」。ホストの要約と同じ数え方)
fn describe(ports: &BTreeMap<u16, Vec<String>>) -> String {
    ports
        .iter()
        .map(|(port, from)| format!("{port} (送り元 {} 個)", from.len()))
        .collect::<Vec<_>>()
        .join("・")
}

/// 写しを揃える。check・dry-run は差の行を返し、apply は置く・消す (落ちたときだけ行を返す)。揃っていれば行は無い。
pub fn sync(ctx: &mut Ctx, mode: Mode) -> Vec<Outcome> {
    let ports = ctx.host.sshd_tailnet_tcp_ports.clone();
    let path = copy_path(ctx);
    let shown = path.display().to_string();
    let current = match std::fs::read(&path) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            return vec![
                Outcome::new(
                    Kind::Failed,
                    format!("tailnet から開けるポートの写しを読めない ({shown}: {e})"),
                )
                .note("下の sshd の行は、写しの今の中身で確かめた"),
            ];
        }
    };
    let Some(ports) = ports else {
        if current.is_none() {
            return Vec::new();
        }
        return match mode {
            Mode::Check => vec![
                Outcome::new(
                    Kind::Fix,
                    "tailnet から開けるポートの写しが残っている (ホストの値に [sshd.tailnetTcpPorts] が無い。Install-Sshd は開けたポートを閉じる) → apply で消す",
                )
                .note(format!("tailnet から開けるポートの写し: {shown}"))
                .note("消した後に Windows Firewall へ揃えるのは、PowerShell の Install-Sshd (UAC)"),
            ],
            Mode::DryRun { .. } => {
                ctx.say(format!("[dry-run] tailnet から開けるポートの写しを消す (ホストの値に [sshd.tailnetTcpPorts] が無い): {shown}"));
                vec![Outcome::new(
                    Kind::Fix,
                    "tailnet から開けるポートの写しが残っている → apply で消す",
                )]
            }
            Mode::Apply { .. } => match std::fs::remove_file(&path) {
                Ok(()) => {
                    ctx.say(format!("tailnet から開けるポートの写しを消しました (ホストの値に [sshd.tailnetTcpPorts] が無い。Install-Sshd は開けたポートを閉じる): {shown}"));
                    Vec::new()
                }
                Err(e) => vec![Outcome::new(
                    Kind::Failed,
                    format!("tailnet から開けるポートの写しを消せなかった ({shown}: {e})"),
                )],
            },
        };
    };
    let want = copy_text(&ports);
    if current.as_deref() == Some(want.as_bytes()) {
        return Vec::new();
    }
    let what = if current.is_none() {
        "tailnet から開けるポートの写しが無い"
    } else {
        "tailnet から開けるポートの写しがホストの値と違う"
    };
    let values = describe(&ports);
    match mode {
        Mode::Check => vec![
            Outcome::new(
                Kind::Fix,
                format!("{what} → apply で置く (ホストの値の [sshd.tailnetTcpPorts])"),
            )
            .note(format!("ホストの値: tailnetTcpPorts = {values}"))
            .note(format!("tailnet から開けるポートの写し: {shown}"))
            .note("置いた後に Windows Firewall へ揃えるのは、PowerShell の Install-Sshd (UAC)"),
        ],
        Mode::DryRun { .. } => {
            ctx.say(format!(
                "[dry-run] tailnet から開けるポートの写しを置く (tailnetTcpPorts = {values}): {shown}"
            ));
            vec![Outcome::new(Kind::Fix, format!("{what} → apply で置く"))]
        }
        Mode::Apply { .. } => match crate::fsutil::write_atomic(&path, want.as_bytes()) {
            Ok(()) => {
                ctx.say(format!(
                    "tailnet から開けるポートの写しを置きました (tailnetTcpPorts = {values}): {shown}"
                ));
                Vec::new()
            }
            Err(e) => vec![
                Outcome::new(
                    Kind::Failed,
                    format!("tailnet から開けるポートの写しを置けなかった ({shown}: {e})"),
                )
                .note("下の sshd の行は、写しの今の中身で確かめた"),
            ],
        },
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 写しの中身は 2 字下げの JSON (version・note・tailnetTcpPorts の並び。tailnetTcpPorts はポートの小さい順の port・from) と末尾の改行で、
    //!   見本 win/openssh/fixtures/tailnet-tcp-ports.json (Install-Sshd.Tests.ps1 が読む写し) と 1 バイトも違わない
    //! - 写しの置き場は、Install-Sshd.ps1 の -PortsCopy の既定 (%LOCALAPPDATA%\dotfiles\sshd\tailnet-tcp-ports.json) と同じ
    //! - 値を書けば写しを置き、中身が同じなら書かない。書かなければ前の写しを消し、無ければ何もしない。check と dry-run は差の行を出すだけで
    //!   書かない (check はホストの値を添える)

    use super::*;
    use crate::host::{Groups, parse};
    use crate::manifest::Roots;
    use crate::testutil::{FakeSys, TempDir};
    use std::path::Path;

    fn run(t: &TempDir, host: &str, mode: Mode) -> (Vec<Outcome>, String) {
        let sys = FakeSys::new(|_| unreachable!("外のコマンドは打たない"));
        let mut out = Vec::new();
        let host = parse(host, Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        let o = {
            let mut ctx = Ctx {
                repo: t.path().to_path_buf(),
                roots: Roots::from_home(t.path()),
                state_dir: t.path().join("state"),
                host,
                sys: &sys,
                out: &mut out,
            };
            sync(&mut ctx, mode)
        };
        (o, String::from_utf8(out).unwrap())
    }

    fn copy(t: &TempDir) -> PathBuf {
        Roots::from_home(t.path())
            .local_app_data
            .join("dotfiles/sshd/tailnet-tcp-ports.json")
    }

    const APPLY: Mode = Mode::Apply { force: false };
    const HOST: &str = "[sshd.tailnetTcpPorts]\n8443 = [\"100.64.0.10\", \"fd7a:115c:a1e0::10\", \"100.64.0.20\", \"fd7a:115c:a1e0::20\"]\n50000 = [\"100.100.0.0/16\"]\n";

    fn sample() -> BTreeMap<u16, Vec<String>> {
        parse(HOST, Path::new("h.toml"), Groups::embedded().unwrap())
            .unwrap()
            .sshd_tailnet_tcp_ports
            .unwrap()
    }

    /// 見本 (Install-Sshd.Tests.ps1 が読む写し) と同じ中身。改行は LF で、BOM は付けない
    #[test]
    fn copy_text_is_the_json_that_install_sshd_reads() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("openssh")
            .join("fixtures")
            .join("tailnet-tcp-ports.json");
        // Windows の checkout は CRLF のことがある (runner は LF で書く)
        let want = std::fs::read_to_string(&fixture)
            .unwrap()
            .replace("\r\n", "\n");
        let got = copy_text(&sample());
        assert_eq!(got, want);
        assert!(!got.contains('\r') && !got.starts_with('\u{feff}'));
    }

    /// 写しの置き場は、Install-Sshd.ps1 が手で打たれたときに読む -PortsCopy の既定と同じ (ほかの試験が、runner が `copy` の場所に書くことを見る)
    #[test]
    fn copy_path_is_the_default_that_install_sshd_reads() {
        let ps1 = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("openssh")
            .join("Install-Sshd.ps1");
        let text = std::fs::read_to_string(&ps1).unwrap();
        assert!(
            text.contains(
                "$PortsCopy = Join-Path $env:LOCALAPPDATA 'dotfiles\\sshd\\tailnet-tcp-ports.json'"
            ),
            "Install-Sshd.ps1 の -PortsCopy の既定が、runner の置き場と違う"
        );
        let t = TempDir::new("sshd-ports");
        assert!(copy(&t).ends_with("dotfiles/sshd/tailnet-tcp-ports.json"));
    }

    #[test]
    fn host_values_place_the_copy_and_skip_when_same() {
        let t = TempDir::new("sshd-ports");
        // check・dry-run は書かない (check はホストの値を添える)
        let (o, _) = run(&t, HOST, Mode::Check);
        assert_eq!(o.len(), 1);
        assert_eq!(o[0].kind, Kind::Fix);
        assert!(
            o[0].text
                .starts_with("tailnet から開けるポートの写しが無い → apply で置く"),
            "{}",
            o[0].text
        );
        assert!(
            o[0].notes.contains(
                &"ホストの値: tailnetTcpPorts = 8443 (送り元 4 個)・50000 (送り元 1 個)"
                    .to_string()
            ),
            "{:?}",
            o[0].notes
        );
        let (o, out) = run(&t, HOST, Mode::DryRun { force: false });
        assert_eq!(o[0].kind, Kind::Fix);
        assert!(
            out.contains("[dry-run] tailnet から開けるポートの写しを置く (tailnetTcpPorts = 8443 (送り元 4 個)・50000 (送り元 1 個))"),
            "{out}"
        );
        assert!(!copy(&t).exists());
        // apply は置く (行は無い)
        let (o, out) = run(&t, HOST, APPLY);
        assert!(o.is_empty(), "{o:?}");
        assert!(
            out.contains("tailnet から開けるポートの写しを置きました"),
            "{out}"
        );
        assert_eq!(
            std::fs::read_to_string(copy(&t)).unwrap(),
            copy_text(&sample())
        );
        // 同じなら書かない・何も出さない
        let (o, out) = run(&t, HOST, APPLY);
        assert!(o.is_empty() && out.is_empty(), "{o:?} {out}");
        let (o, _) = run(&t, HOST, Mode::Check);
        assert!(o.is_empty());
        // 違えば check は差を出し、apply は書き直す
        std::fs::write(
            copy(&t),
            "{\"version\":1,\"tailnetTcpPorts\":[{\"port\":8443,\"from\":[\"100.64.0.0/10\"]}]}\n",
        )
        .unwrap();
        let (o, _) = run(&t, HOST, Mode::Check);
        assert!(
            o[0].text
                .starts_with("tailnet から開けるポートの写しがホストの値と違う"),
            "{}",
            o[0].text
        );
        run(&t, HOST, APPLY);
        assert_eq!(
            std::fs::read_to_string(copy(&t)).unwrap(),
            copy_text(&sample())
        );
    }

    #[test]
    fn host_without_values_removes_the_copy() {
        let t = TempDir::new("sshd-ports");
        // 無ければ何もしない (ほかの [sshd] の値だけ書いたホストも同じ)
        let (o, out) = run(&t, "", APPLY);
        assert!(o.is_empty() && out.is_empty());
        let allow_only = "[sshd]\nallowFrom = [\"100.64.0.10\"]\n";
        let (o, out) = run(&t, allow_only, APPLY);
        assert!(o.is_empty() && out.is_empty());
        std::fs::create_dir_all(copy(&t).parent().unwrap()).unwrap();
        std::fs::write(copy(&t), copy_text(&sample())).unwrap();
        let (o, _) = run(&t, allow_only, Mode::Check);
        assert_eq!(o[0].kind, Kind::Fix);
        assert!(o[0].text.contains("→ apply で消す"), "{}", o[0].text);
        let (o, out) = run(&t, allow_only, Mode::DryRun { force: false });
        assert_eq!(o[0].kind, Kind::Fix);
        assert!(out.contains("[dry-run] tailnet から開けるポートの写しを消す"));
        assert!(copy(&t).exists());
        let (o, out) = run(&t, allow_only, APPLY);
        assert!(o.is_empty());
        assert!(out.contains("tailnet から開けるポートの写しを消しました"));
        assert!(!copy(&t).exists());
    }
}
