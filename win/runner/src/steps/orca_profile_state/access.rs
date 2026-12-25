//! Orca の profile の排他 (`<userData>\.profile-state-access`)。Orca 1.4.286〜1.4.307 の
//! `src/main/persistence/profile-state/access/` と同じ形で読み書きする。
//!
//! - 動いている Orca (画面の本体と、画面なしで動く orcad) は、db を読む前に `participants\<token>\<token>.owner` に自分の印を置き、
//!   終えるときに消す。印は JSON で、`token`・`pid`・`host` (Node の `os.hostname()`)・`platform`・`pidNamespace` を必ず持つ
//! - db を Orca の外から書く者 (Orca の CLI の `orca agent hooks on` など) は、`candidates\<token>\<token>.owner` に印を書いてから、
//!   そのディレクトリを `maintenance` へ rename して取り (あれば取れない)、participants の印の持ち主が全部終わっていると確かめてから書く。
//!   起動する Orca は、participants に印を置いた後に maintenance を見て、持ち主が生きていれば起動を止める。どちらも「置いてから相手を
//!   見る」ので、書く間に Orca が起動することも、Orca が動いている間に書くこともない
//! - runner は、この runner の pid で maintenance を取る (書く間ずっと生きている)。runner が落ちて印が残っても、Orca は pid の
//!   プロセスがもう無いと確かめて片付ける (host が同じ・platform が同じ・pid が無い)。生きた pid と比べる `processStartIdentity` は
//!   書かない (Orca と同じ求め方で求められないと、生きている runner を終わったとみなされうるため)
//! - 印には、Orca が読み飛ばす目印 (`dotfilesStep`・`dotfilesStartMs`。この手順の名前と、runner のプロセスが作られた時刻) も書く。
//!   pid が使い回された・ホスト名の字が違う、で Orca が片付けられない古い印を、次の apply が自分の印と見分けて片付けるため
//! - participants の印は読むだけで、消さない (終わった Orca の印を片付けるのは Orca 自身)

use std::path::{Path, PathBuf};

/// Orca の userData の下の、排他のディレクトリ
pub const ACCESS_DIR: &str = ".profile-state-access";

/// この runner の Orca SQLite 手順が `dotfilesStep` に書く目印の一覧。
/// 前に落ちた runner の印を次の apply が見分けて片付けるために照合する。
pub const KNOWN_STEP_MARKS: [&str; 2] = [
    super::super::orca_update_delay::ID,
    super::super::orca_agent_models::ID,
];

/// `dotfilesStep` の値が、この runner の Orca SQLite 手順の目印か
pub fn is_known_step_mark(step: Option<&str>) -> bool {
    step.is_some_and(|s| KNOWN_STEP_MARKS.contains(&s))
}

/// participants の下の印 1 つ
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Participant {
    /// 印のファイル (読めないディレクトリならそのディレクトリ)
    pub path: PathBuf,
    /// 読めた持ち主 (読めない・形が違えば、そのわけ)
    pub owner: Result<Owner, String>,
}

/// 印の持ち主
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    pub pid: u32,
    pub host: String,
    pub platform: String,
    /// この手順の目印 (`dotfilesStep`。Orca の印には無い)
    pub step: Option<String>,
    /// 印を置いた runner のプロセスが作られた時刻 (`dotfilesStartMs`。Unix の ms)
    pub start_ms: Option<i64>,
}

/// 印の JSON (Orca の `publishAccessOwner` と同じ key の順。`pidNamespace` は Orca が必ず読むので null でも書く)。後ろに、Orca が
/// 読み飛ばす目印 (手順の名前 `step_mark` と、`start_ms` があれば作られた時刻) を足す
pub fn owner_json(
    token: &str,
    pid: u32,
    host: &str,
    start_ms: Option<i64>,
    step_mark: &str,
) -> String {
    let s = |v: &str| serde_json::to_string(v).expect("str は JSON にいつも書ける");
    let start = start_ms.map_or(String::new(), |ms| format!(r#","dotfilesStartMs":{ms}"#));
    format!(
        r#"{{"token":{},"pid":{pid},"host":{},"platform":"win32","pidNamespace":null,"dotfilesStep":{}{start}}}"#,
        s(token),
        s(host),
        s(step_mark)
    )
}

/// Orca の印の token の形 (`/^[a-f0-9-]{36}$/`)
pub fn valid_token(token: &str) -> bool {
    token.len() == 36
        && token
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c) || c == b'-')
}

/// participants の下の印を全部読む。排他のディレクトリや participants が無ければ空
pub fn participants(access: &Path) -> Result<Vec<Participant>, String> {
    let dir = access.join("participants");
    let entries = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{} を読めない ({e})", dir.display())),
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("{} を読めない ({e})", dir.display()))?;
        let path = entry.path();
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            out.push(Participant {
                owner: Err("participants の下のディレクトリでない".to_string()),
                path,
            });
            continue;
        }
        out.extend(owners_in(&path)?);
    }
    Ok(out)
}

/// `dir` の中の印 (`<token>.owner`) を全部読む
fn owners_in(dir: &Path) -> Result<Vec<Participant>, String> {
    let inner =
        std::fs::read_dir(dir).map_err(|e| format!("{} を読めない ({e})", dir.display()))?;
    let mut out = Vec::new();
    for file in inner {
        let file = file.map_err(|e| format!("{} を読めない ({e})", dir.display()))?;
        let name = file.file_name().to_string_lossy().into_owned();
        let path = file.path();
        let owner = match name.strip_suffix(".owner") {
            Some(token) if valid_token(token) && file.file_type().is_ok_and(|t| t.is_file()) => {
                read_owner(&path, token)
            }
            _ => Err(format!(
                "Orca の印の名前 (<token>.owner) のファイルでない: {name}"
            )),
        };
        out.push(Participant { path, owner });
    }
    Ok(out)
}

/// maintenance の印を全部読む。maintenance が無ければ None (空のディレクトリなら空)
pub fn maintenance_owners(access: &Path) -> Result<Option<Vec<Participant>>, String> {
    let dir = access.join("maintenance");
    match std::fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{} を読めない ({e})", dir.display())),
        Ok(m) if !m.is_dir() => Err(format!("{} がディレクトリでない", dir.display())),
        Ok(_) => owners_in(&dir).map(Some),
    }
}

/// 前に落ちた runner の印 (`files`) を消し、空になった maintenance を消す (ほかの印が残っていれば maintenance は残す)
pub fn remove_stale(access: &Path, files: &[PathBuf]) -> Result<(), String> {
    for f in files {
        match std::fs::remove_file(f) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{} を消せない ({e})", f.display())),
        }
    }
    let dir = access.join("maintenance");
    let empty = std::fs::read_dir(&dir).is_ok_and(|mut rd| rd.next().is_none());
    if empty {
        std::fs::remove_dir(&dir).map_err(|e| format!("{} を消せない ({e})", dir.display()))?;
    }
    Ok(())
}

/// 印のファイルを読む (Orca の `readOwner` が要る key がそろい、token が名前と同じか)
fn read_owner(path: &Path, token: &str) -> Result<Owner, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("読めない ({e})"))?;
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("JSON として読めない ({e})"))?;
    if v["token"].as_str() != Some(token) {
        return Err("中の token が名前と違う".to_string());
    }
    // Get-Process -Id は int で受けるので、その範囲の外は確かめられない
    let pid = v["pid"]
        .as_u64()
        .filter(|&p| p > 0 && p <= i32::MAX as u64)
        .and_then(|p| u32::try_from(p).ok())
        .ok_or("pid が 1〜2147483647 の整数でない")?;
    let host = v["host"]
        .as_str()
        .filter(|h| !h.is_empty())
        .ok_or("host が無い")?;
    let platform = v["platform"].as_str().ok_or("platform が無い")?;
    if !matches!(
        v.get("pidNamespace"),
        Some(serde_json::Value::Null | serde_json::Value::String(_))
    ) {
        return Err("pidNamespace が無い".to_string());
    }
    Ok(Owner {
        pid,
        host: host.to_string(),
        platform: platform.to_string(),
        step: v["dotfilesStep"].as_str().map(str::to_string),
        start_ms: v["dotfilesStartMs"].as_i64(),
    })
}

/// maintenance を取れなかったわけ
#[derive(Debug, PartialEq, Eq)]
pub enum AcquireError {
    /// maintenance が既にある (Orca の CLI が書いている・前に落ちた印が残っている)
    Held(PathBuf),
    /// ファイルを書けない・rename できない
    Io(String),
}

/// 取った maintenance (drop で手放す)
#[derive(Debug)]
pub struct Maintenance {
    dir: PathBuf,
    owner: PathBuf,
    released: bool,
}

impl Maintenance {
    /// `token` (36 字の小文字の 16 進と `-`)・`pid`・`host`・作られた時刻 (`start_ms`)・手順の目印 (`step_mark`) の印で maintenance を取る
    pub fn acquire(
        access: &Path,
        token: &str,
        pid: u32,
        host: &str,
        start_ms: Option<i64>,
        step_mark: &str,
    ) -> Result<Maintenance, AcquireError> {
        let io = |what: &str, p: &Path, e: std::io::Error| {
            AcquireError::Io(format!("{what} {} ({e})", p.display()))
        };
        if !valid_token(token) {
            return Err(AcquireError::Io(format!("印の token の形が違う: {token}")));
        }
        let candidates = access.join("candidates");
        for dir in [access.join("participants"), candidates.clone()] {
            std::fs::create_dir_all(&dir).map_err(|e| io("作れない", &dir, e))?;
        }
        let dir = access.join("maintenance");
        if std::fs::symlink_metadata(&dir).is_ok() {
            return Err(AcquireError::Held(dir));
        }
        let candidate = candidates.join(token);
        std::fs::create_dir(&candidate).map_err(|e| io("作れない", &candidate, e))?;
        let file = candidate.join(format!("{token}.owner"));
        let written = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)
            .and_then(|mut f| {
                use std::io::Write;
                f.write_all(owner_json(token, pid, host, start_ms, step_mark).as_bytes())?;
                f.sync_all()
            });
        if let Err(e) = written {
            remove_quietly(&file, &candidate);
            return Err(io("書けない", &file, e));
        }
        if let Err(e) = std::fs::rename(&candidate, &dir) {
            remove_quietly(&file, &candidate);
            if std::fs::symlink_metadata(&dir).is_ok() {
                return Err(AcquireError::Held(dir));
            }
            return Err(io("maintenance へ rename できない", &candidate, e));
        }
        Ok(Maintenance {
            owner: dir.join(format!("{token}.owner")),
            dir,
            released: false,
        })
    }

    /// 取った印のファイル
    pub fn owner_path(&self) -> &Path {
        &self.owner
    }

    /// 手放す (印を消し、空になった maintenance を消す)
    pub fn release(mut self) -> Result<(), String> {
        self.released = true;
        match std::fs::remove_file(&self.owner) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{} を消せない ({e})", self.owner.display())),
        }
        match std::fs::remove_dir(&self.dir) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("{} を消せない ({e})", self.dir.display())),
        }
    }
}

impl Drop for Maintenance {
    fn drop(&mut self) {
        if !self.released {
            remove_quietly(&self.owner, &self.dir);
        }
    }
}

/// 印のファイルと、空になったそのディレクトリを消す (消せなくても止めない)
fn remove_quietly(file: &Path, dir: &Path) {
    let _ = std::fs::remove_file(file);
    let _ = std::fs::remove_dir(dir);
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 印の JSON は Orca の読み手が要る key をすべて持つ (pidNamespace は null)
    //! - 取ると maintenance に印だけが入り、candidates に残りが無い。手放す (drop でも) と印と maintenance が消える
    //! - maintenance が既にあれば取らず、ある印に触らず、candidates も残さない。token の形が違えば取らない
    //! - participants の印を読む: 名前・JSON の形・欠けた key・ディレクトリでない物はわけを付けて返す。無ければ空
    //! - `is_known_step_mark` は runner の Orca SQLite 手順の目印だけを受け入れる

    use super::*;
    use crate::testutil::TempDir;

    const TOKEN: &str = "0123abcd-4567-89ef-0123-456789abcdef";
    const OTHER: &str = "fedcba98-7654-3210-fedc-ba9876543210";
    const STEP: &str = "orca-update-delay";

    fn access(t: &TempDir) -> PathBuf {
        t.path().join("orca").join(ACCESS_DIR)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    #[test]
    fn owner_record_has_every_key_orca_reads() {
        assert_eq!(
            owner_json(TOKEN, 4321, "pc-01", Some(1765500000123), STEP),
            r#"{"token":"0123abcd-4567-89ef-0123-456789abcdef","pid":4321,"host":"pc-01","platform":"win32","pidNamespace":null,"dotfilesStep":"orca-update-delay","dotfilesStartMs":1765500000123}"#
        );
        // host の引用符と日本語も JSON の字にする。作られた時刻が分からなければ書かない
        assert_eq!(
            owner_json(TOKEN, 1, r#"a"山"#, None, "orca-agent-models"),
            r#"{"token":"0123abcd-4567-89ef-0123-456789abcdef","pid":1,"host":"a\"山","platform":"win32","pidNamespace":null,"dotfilesStep":"orca-agent-models"}"#
        );
        assert!(is_known_step_mark(Some("orca-update-delay")));
        assert!(is_known_step_mark(Some("orca-agent-models")));
        assert!(!is_known_step_mark(Some("other-step")));
        assert!(!is_known_step_mark(None));
    }

    #[test]
    fn acquire_publishes_only_the_owner_and_release_removes_it() {
        let t = TempDir::new("orca-access-acquire");
        let a = access(&t);
        let m = Maintenance::acquire(&a, TOKEN, 4321, "pc-01", Some(5), STEP).unwrap();
        assert_eq!(
            names(&a.join("maintenance")),
            vec![format!("{TOKEN}.owner")]
        );
        assert_eq!(
            std::fs::read_to_string(a.join("maintenance").join(format!("{TOKEN}.owner"))).unwrap(),
            owner_json(TOKEN, 4321, "pc-01", Some(5), STEP)
        );
        assert_eq!(
            m.owner_path(),
            a.join("maintenance").join(format!("{TOKEN}.owner"))
        );
        // Orca も作るディレクトリ (participants・candidates) はあり、candidates に残りは無い
        assert!(a.join("participants").is_dir());
        assert!(names(&a.join("candidates")).is_empty());
        m.release().unwrap();
        assert!(!a.join("maintenance").exists());
        // 手放さずに drop しても消える
        {
            let _m = Maintenance::acquire(&a, TOKEN, 4321, "pc-01", None, STEP).unwrap();
            assert!(a.join("maintenance").is_dir());
        }
        assert!(!a.join("maintenance").exists());
    }

    #[test]
    fn acquire_refuses_when_maintenance_exists() {
        let t = TempDir::new("orca-access-held");
        let a = access(&t);
        let held = t.write(
            &format!("orca/{ACCESS_DIR}/maintenance/{OTHER}.owner"),
            r#"{"token":"x"}"#,
        );
        let e = Maintenance::acquire(&a, TOKEN, 4321, "pc-01", None, STEP).unwrap_err();
        assert_eq!(e, AcquireError::Held(a.join("maintenance")));
        assert_eq!(std::fs::read_to_string(&held).unwrap(), r#"{"token":"x"}"#);
        assert_eq!(
            names(&a.join("maintenance")),
            vec![format!("{OTHER}.owner")]
        );
        assert!(names(&a.join("candidates")).is_empty());
        // 空の maintenance (手放す途中で落ちた残り) も取らない
        std::fs::remove_file(&held).unwrap();
        assert!(matches!(
            Maintenance::acquire(&a, TOKEN, 4321, "pc-01", None, STEP),
            Err(AcquireError::Held(_))
        ));
        // token の形が違えば取らない (Orca が読めない印を置かない)
        std::fs::remove_dir(a.join("maintenance")).unwrap();
        for bad in ["0123ABCD-4567-89EF-0123-456789ABCDEF", "short", "../x"] {
            assert!(
                matches!(
                    Maintenance::acquire(&a, bad, 4321, "pc-01", None, STEP),
                    Err(AcquireError::Io(_))
                ),
                "{bad}"
            );
        }
        assert!(!a.join("maintenance").exists());
        assert!(names(&a.join("candidates")).is_empty());
    }

    #[test]
    fn reads_maintenance_owners_and_removes_a_stale_one() {
        let t = TempDir::new("orca-access-maintenance");
        let a = access(&t);
        // maintenance が無ければ None、空なら空
        assert_eq!(maintenance_owners(&a).unwrap(), None);
        std::fs::create_dir_all(a.join("maintenance")).unwrap();
        assert_eq!(maintenance_owners(&a).unwrap(), Some(Vec::new()));
        let ours = t.write(
            &format!("orca/{ACCESS_DIR}/maintenance/{TOKEN}.owner"),
            &owner_json(TOKEN, 7000, "pc-01", Some(5), STEP),
        );
        let got = maintenance_owners(&a).unwrap().unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, ours);
        assert_eq!(
            got[0].owner,
            Ok(Owner {
                pid: 7000,
                host: "pc-01".to_string(),
                platform: "win32".to_string(),
                step: Some("orca-update-delay".to_string()),
                start_ms: Some(5),
            })
        );
        // 古い印を消し、空になった maintenance も消す
        remove_stale(&a, std::slice::from_ref(&ours)).unwrap();
        assert!(!a.join("maintenance").exists());
        // 空の maintenance だけでも消す
        std::fs::create_dir_all(a.join("maintenance")).unwrap();
        remove_stale(&a, &[]).unwrap();
        assert!(!a.join("maintenance").exists());
        // ほかの印が残っていれば、maintenance は消さない
        t.write(
            &format!("orca/{ACCESS_DIR}/maintenance/{TOKEN}.owner"),
            "{}",
        );
        let other = t.write(
            &format!("orca/{ACCESS_DIR}/maintenance/{OTHER}.owner"),
            "{}",
        );
        remove_stale(&a, &[a.join("maintenance").join(format!("{TOKEN}.owner"))]).unwrap();
        assert_eq!(
            names(&a.join("maintenance")),
            vec![format!("{OTHER}.owner")]
        );
        assert!(other.exists());
    }

    #[test]
    fn reads_participants_with_reasons() {
        let t = TempDir::new("orca-access-participants");
        let a = access(&t);
        // 無ければ空
        assert!(participants(&a).unwrap().is_empty());
        let good = t.write(
            &format!("orca/{ACCESS_DIR}/participants/{TOKEN}/{TOKEN}.owner"),
            &format!(
                r#"{{"token":"{TOKEN}","pid":5000,"host":"pc-01","platform":"win32","pidNamespace":null,"machineIdentity":"win32-machine-guid:x","processStartIdentity":"win32-creation-ms:1"}}"#
            ),
        );
        let wrong_token = t.write(
            &format!("orca/{ACCESS_DIR}/participants/{OTHER}/{OTHER}.owner"),
            &format!(r#"{{"token":"{TOKEN}","pid":5001,"host":"pc-01","platform":"win32","pidNamespace":null}}"#),
        );
        let no_host = t.write(
            &format!("orca/{ACCESS_DIR}/participants/aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa/aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa.owner"),
            r#"{"token":"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa","pid":5002,"platform":"win32","pidNamespace":null}"#,
        );
        let broken = t.write(
            &format!("orca/{ACCESS_DIR}/participants/bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb/bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb.owner"),
            "{",
        );
        let huge_pid = t.write(
            &format!("orca/{ACCESS_DIR}/participants/dddddddd-dddd-dddd-dddd-dddddddddddd/dddddddd-dddd-dddd-dddd-dddddddddddd.owner"),
            r#"{"token":"dddddddd-dddd-dddd-dddd-dddddddddddd","pid":2147483648,"host":"pc-01","platform":"win32","pidNamespace":null}"#,
        );
        let odd_name = t.write(&format!("orca/{ACCESS_DIR}/participants/cc/notes.txt"), "x");
        let stray = t.write(&format!("orca/{ACCESS_DIR}/participants/stray.owner"), "x");
        let mut got = participants(&a).unwrap();
        got.sort_by(|x, y| x.path.cmp(&y.path));
        let ok: Vec<(&Path, &Owner)> = got
            .iter()
            .filter_map(|p| p.owner.as_ref().ok().map(|o| (p.path.as_path(), o)))
            .collect();
        assert_eq!(
            ok,
            vec![(
                good.as_path(),
                &Owner {
                    pid: 5000,
                    host: "pc-01".to_string(),
                    platform: "win32".to_string(),
                    step: None,
                    start_ms: None,
                }
            )]
        );
        let bad: Vec<&Path> = got
            .iter()
            .filter(|p| p.owner.is_err())
            .map(|p| p.path.as_path())
            .collect();
        let mut want = vec![
            wrong_token.as_path(),
            no_host.as_path(),
            broken.as_path(),
            huge_pid.as_path(),
            odd_name.as_path(),
            stray.as_path(),
        ];
        want.sort();
        assert_eq!(bad, want);
        // 空の participants のディレクトリ (終えた Orca が消し残したもの) は数えない
        let t2 = TempDir::new("orca-access-empty");
        std::fs::create_dir_all(access(&t2).join("participants").join(TOKEN)).unwrap();
        assert!(participants(&access(&t2)).unwrap().is_empty());
    }
}
