//! 単体の試験で使う道具: 一時ディレクトリ (crate を足さない。drop で消す) と、外のコマンドの偽の口 (`FakeSys`)。

use crate::process::{CommandSpec, RealSys, RunResult, Stream, Sys};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

type Responder = Box<dyn Fn(&CommandSpec) -> RunResult + Send + Sync>;

/// 偽の口の答えの行を stderr の行にする印 (`stderr_line` が付ける)。
const STDERR_MARK: &str = "\u{0}stderr\u{0}";

/// 偽の口の答えの、stderr に出す行。`FakeSys` は印を外して流す口へ渡し、`stdout_only` のコマンドなら写しに入れない (本物の口と同じ)。
/// 印の無い行は今までどおり (stdout の行として写しに入れる)。
pub fn stderr_line(line: &str) -> String {
    format!("{STDERR_MARK}{line}")
}

/// 外のコマンドの偽の口。打たれたコマンドを控え、`responder` が返す結果を返す (出力の行は `on_line` にも流す。`stderr_line` で印を付けた行は
/// stderr の行として扱う)。
///
/// `Sys` の約束どおり `Send + Sync` で、本物の口と同じく並列の check・apply (Phase 1) に渡せる。`responder` と `with_on_sleep` の closure も
/// `Send + Sync` にする (状態を持たせるなら `Arc<Mutex<…>>`・atomic)。控え (`calls`・`sleeps`) は写しで読む。並列に流した手順が打ったコマンドの
/// 並びは、手順をまたいでは決まらない (手順の中の並びは決まる)。
pub struct FakeSys {
    responder: Responder,
    programs: BTreeMap<String, PathBuf>,
    env: BTreeMap<String, String>,
    /// 端末として見せる出す先 (`with_terminal`。既定は空で、どこにも色を付けない)
    terminals: BTreeSet<Stream>,
    exe: Option<PathBuf>,
    /// 打たれたコマンド (打たれた順)
    calls: Mutex<Vec<CommandSpec>>,
    /// 待った長さ (待たずに控える)
    sleeps: Mutex<Vec<Duration>>,
    /// 待つたびに呼ぶもの (待つ間に、ほかのプロセスがファイルを書き終えるのを真似る)
    on_sleep: Option<Box<dyn Fn(usize) + Send + Sync>>,
}

/// 控えの錠を取る。`responder` などの panic で錠が毒になっても控えは読む (試験は先の panic で落ちる。毒の panic を重ねない)
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FakeSys {
    pub fn new(responder: impl Fn(&CommandSpec) -> RunResult + Send + Sync + 'static) -> Self {
        FakeSys {
            responder: Box::new(responder),
            programs: BTreeMap::new(),
            env: BTreeMap::new(),
            terminals: BTreeSet::new(),
            exe: None,
            calls: Mutex::new(Vec::new()),
            sleeps: Mutex::new(Vec::new()),
            on_sleep: None,
        }
    }

    /// 待つたびに `f(何回目か (1 から))` を呼ぶ
    pub fn with_on_sleep(mut self, f: impl Fn(usize) + Send + Sync + 'static) -> Self {
        self.on_sleep = Some(Box::new(f));
        self
    }

    /// `current_exe()` が返すパス (渡さなければ None)
    pub fn with_exe(mut self, path: &Path) -> Self {
        self.exe = Some(path.to_path_buf());
        self
    }

    /// `which(name)` が返すパス
    pub fn with_program(mut self, name: &str, path: &str) -> Self {
        self.programs.insert(name.to_string(), PathBuf::from(path));
        self
    }

    pub fn with_env(mut self, name: &str, value: &str) -> Self {
        self.env.insert(name.to_string(), value.to_string());
        self
    }

    /// `is_terminal(stream)` を true にする (出す先が端末のときの色を試す)
    pub fn with_terminal(mut self, stream: Stream) -> Self {
        self.terminals.insert(stream);
        self
    }

    /// 打たれたコマンドの写し (打たれた順)
    pub fn calls(&self) -> Vec<CommandSpec> {
        lock(&self.calls).clone()
    }

    /// 待った長さの写し (待った順)
    pub fn sleeps(&self) -> Vec<Duration> {
        lock(&self.sleeps).clone()
    }

    /// 打たれたコマンドの引数 (1 つの文字列に並べたもの)
    pub fn call_args(&self) -> Vec<String> {
        lock(&self.calls)
            .iter()
            .map(|c| c.args_lossy().join(" "))
            .collect()
    }
}

impl Sys for FakeSys {
    fn run(&self, spec: &CommandSpec, on_line: &mut dyn FnMut(&str)) -> RunResult {
        lock(&self.calls).push(spec.clone());
        let r = (self.responder)(spec);
        let mut output = Vec::with_capacity(r.output.len());
        for l in &r.output {
            match l.strip_prefix(STDERR_MARK) {
                Some(err) => {
                    on_line(err);
                    if !spec.stdout_only {
                        output.push(err.to_string());
                    }
                }
                None => {
                    on_line(l);
                    output.push(l.clone());
                }
            }
        }
        RunResult {
            exit: r.exit,
            output,
        }
    }

    fn which(&self, name: &str) -> Option<PathBuf> {
        self.programs.get(name).cloned()
    }

    fn env(&self, name: &str) -> Option<String> {
        self.env.get(name).cloned()
    }

    fn current_exe(&self) -> Option<PathBuf> {
        self.exe.clone()
    }

    fn is_terminal(&self, stream: Stream) -> bool {
        self.terminals.contains(&stream)
    }

    fn sleep(&self, d: Duration) {
        // 錠は f を呼ぶ前に外す (f が控えを読んでも止まらない)
        let n = {
            let mut sleeps = lock(&self.sleeps);
            sleeps.push(d);
            sleeps.len()
        };
        if let Some(f) = &self.on_sleep {
            f(n);
        }
    }
}

/// 本物の口 (`RealSys`) で、出す先を端末と見ないもの (`is_terminal` は既定の false)。本物のコマンドを打つ試験 (今は Windows だけ) が
/// `Ctx` に渡す。`RealSys` を渡すと、試験を端末で流したときに `Ctx::say` が `!!` の行を色の字で包み、出力を比べる試験が端末でだけ落ちる
#[cfg_attr(not(windows), allow(dead_code))]
pub struct RealSysPlain;

impl Sys for RealSysPlain {
    fn run(&self, spec: &CommandSpec, on_line: &mut dyn FnMut(&str)) -> RunResult {
        RealSys.run(spec, on_line)
    }

    fn which(&self, name: &str) -> Option<PathBuf> {
        RealSys.which(name)
    }

    fn env(&self, name: &str) -> Option<String> {
        RealSys.env(name)
    }

    fn current_exe(&self) -> Option<PathBuf> {
        RealSys.current_exe()
    }

    fn sleep(&self, d: Duration) {
        RealSys.sleep(d);
    }
}

/// 偽の口で `cmd /c mklink /J <link> <target>` を受けたら junction を真似て張る (Unix は symlink、Windows は本物の `cmd` で junction)。
/// `cmd /c mklink <link> <target>` (ファイルの symlink) は std の symlink で張る (Windows で権限が無ければ 1 で落ちる。本物の mklink と同じ)。
/// mklink でないコマンドなら None (呼ぶ側がほかの答えを返す)。
pub fn fake_mklink(c: &CommandSpec) -> Option<RunResult> {
    let args = c.args_lossy();
    if args.len() == 4 && args[0] == "/c" && args[1] == "mklink" {
        return Some(fake_file_symlink(&args[2], &args[3]));
    }
    if args.len() != 5 || args[0] != "/c" || args[1] != "mklink" || args[2] != "/J" {
        return None;
    }
    #[cfg(unix)]
    let exit = match std::os::unix::fs::symlink(&args[4], &args[3]) {
        Ok(()) => crate::process::Exit::Code(0),
        Err(_) => crate::process::Exit::Code(1),
    };
    #[cfg(windows)]
    let exit = crate::process::RealSys.run(c, &mut |_| {}).exit;
    Some(RunResult {
        exit,
        output: vec![format!(
            "Junction created for {} <<===>> {}",
            args[3], args[4]
        )],
    })
}

/// `link` に `target` を指すファイルの symlink を std で張り、mklink の答えの形で返す。
pub fn fake_file_symlink(link: &str, target: &str) -> RunResult {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    match made {
        Ok(()) => RunResult {
            exit: crate::process::Exit::Code(0),
            output: vec![format!("symbolic link created for {link} <<===>> {target}")],
        },
        Err(e) => RunResult {
            exit: crate::process::Exit::Code(1),
            output: vec![format!("You do not have sufficient privilege ({e})")],
        },
    }
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "dotfiles-win-{tag}-{}-{n}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("一時ディレクトリを作れない");
        TempDir(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// `rel` (`/` 区切り) にファイルを書く。親のディレクトリも作る。
    pub fn write(&self, rel: &str, content: &str) -> PathBuf {
        let mut p = self.0.clone();
        for seg in rel.split('/') {
            p.push(seg);
        }
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, content).unwrap();
        p
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// ps1 の字からコメント (`<# … #>` の塊と、`#` で始まる行) を除く。runner が読む字が ps1 にあるかの突き合わせを、コメントに写した文言で
/// 通さないため
pub fn ps1_code(text: &str) -> String {
    let mut out = String::new();
    let mut in_block = false;
    for line in text.lines() {
        let t = line.trim_start_matches('\u{feff}').trim_start();
        if in_block {
            in_block = !t.contains("#>");
            continue;
        }
        if t.starts_with("<#") {
            in_block = !t.contains("#>");
            continue;
        }
        if t.starts_with('#') {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[test]
fn ps1_code_drops_comments() {
    let text = "\u{feff}<#\n.SYNOPSIS\n→ Install-X で揃える\n#>\nparam()\n  # → Install-X で入れる\n'⚠️ → Install-X で揃える ⚠️'\n<# 1 行 #>\nx # 行末\n";
    assert_eq!(
        ps1_code(text),
        "param()\n'⚠️ → Install-X で揃える ⚠️'\nx # 行末\n"
    );
}
