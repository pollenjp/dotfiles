//! 単体の試験で使う道具: 一時ディレクトリ (crate を足さない。drop で消す)、外のコマンドの偽の口 (`FakeSys`)、試験の偽物が状態を持つ錠
//! (`TrackedMutex`。同じ thread の取り直しで止まらずに panic する)。

use crate::process::{CommandSpec, RealSys, RunResult, Stream, Sys};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Deref, DerefMut};
use std::panic::Location;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// 試験の偽物が状態を持つための錠 (std の `Mutex` を包む)。どの thread がどの錠を持っているかを覚えておき、同じ thread がもう持っている錠を
/// 取り直そうとしたら、std の `Mutex` のように返らずに止まるのでなく panic する (どの錠を、どこで取ったまま、どこで取り直したかを書く)。
/// 取り直しは、錠を持ったまま偽物の答えの closure・callback や、同じ錠を取る関数を呼ぶと起きる。試験が止まると、どこで止まったかが分からない。
///
/// - 持っている錠の覚えは thread ごと (`thread_local`) に置く。覚えるために別の錠を取らないので、覚えそのものは取り直しでも取り合いでも止まらない
/// - ほかの thread が持っている錠は、std の `Mutex` と同じく外れるまで待つ (取り直しではない)。2 つの thread が 2 つの錠を逆の順に取って
///   止まる形は見分けない (錠は 1 つずつ取って外し、2 つを同時に持たない)
/// - 毒は見ない: 錠を持った thread が panic して錠が毒になっても、中身を読む (試験は先の panic で落ちる。毒の panic を重ねない)
pub struct TrackedMutex<T> {
    inner: Mutex<T>,
    /// 錠の名前 (`named` で付ける。`new` は空で、panic の文は作った所で錠を指す)
    name: &'static str,
    /// 錠を作った所
    made_at: &'static Location<'static>,
}

thread_local! {
    /// この thread が今持っている `TrackedMutex` (錠の番地と、取った所)。取った順に並ぶ
    static HELD: RefCell<Vec<(usize, &'static Location<'static>)>> = const { RefCell::new(Vec::new()) };
}

impl<T> TrackedMutex<T> {
    #[track_caller]
    pub fn new(value: T) -> Self {
        Self::named("", value)
    }

    /// 名前を付けて作る (panic の文に出す。偽の口の控えのように、作った所が多くの偽物で同じ錠に付ける)
    #[track_caller]
    pub fn named(name: &'static str, value: T) -> Self {
        TrackedMutex {
            inner: Mutex::new(value),
            name,
            made_at: Location::caller(),
        }
    }

    /// 錠を取る。この thread がもう持っていれば、止まらずに panic する。ほかの thread が持っていれば外れるまで待つ。毒は見ない
    #[track_caller]
    pub fn lock(&self) -> TrackedMutexGuard<'_, T> {
        let key = std::ptr::from_ref(self).addr();
        let at = Location::caller();
        let held_at = HELD.with(|held| {
            held.borrow()
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, first)| *first)
        });
        if let Some(first) = held_at {
            panic!(
                "{}を、同じ thread が {first} で取ったまま {at} で取り直した (std の Mutex なら返らずに止まる。錠を外してから呼ぶ)",
                self.describe()
            );
        }
        let guard = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        HELD.with(|held| held.borrow_mut().push((key, at)));
        TrackedMutexGuard { guard, key }
    }

    fn describe(&self) -> String {
        if self.name.is_empty() {
            format!("{} で作った錠", self.made_at)
        } else {
            format!("錠 {} ({} で作った)", self.name, self.made_at)
        }
    }
}

/// `TrackedMutex::lock` が返す守り。外すときに、この thread の覚えから錠を消してから std の錠を外す (守りは std の守りと同じく
/// ほかの thread へ渡せないので、覚えた thread で外れる)
#[must_use = "受けずに捨てると、錠はすぐに外れる"]
pub struct TrackedMutexGuard<'a, T> {
    guard: MutexGuard<'a, T>,
    key: usize,
}

impl<T> Deref for TrackedMutexGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T> DerefMut for TrackedMutexGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

// std の守りと同じく、中身で書く
impl<T: std::fmt::Debug> std::fmt::Debug for TrackedMutexGuard<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&**self, f)
    }
}

impl<T: std::fmt::Display> std::fmt::Display for TrackedMutexGuard<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&**self, f)
    }
}

impl<T> Drop for TrackedMutexGuard<'_, T> {
    fn drop(&mut self) {
        // 覚えから消す (std の錠は、この後の欄の drop で外れる)。thread の終わりで覚えが先に消えていれば、何もしない
        let _ = HELD.try_with(|held| {
            let mut held = held.borrow_mut();
            if let Some(i) = held.iter().rposition(|(k, _)| *k == self.key) {
                held.remove(i);
            }
        });
    }
}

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
/// `Send + Sync` にする (状態を持たせるなら `Arc<TrackedMutex<…>>`・atomic)。控え (`calls`・`sleeps`) は写しで読む。並列に流した手順が打った
/// コマンドの並びは、手順をまたいでは決まらない (手順の中の並びは決まる)。控えの錠は `responder`・`on_sleep` を呼ぶ前に外す (closure が控えを
/// 読んでも止まらない。外し忘れると `TrackedMutex` が panic する)。
pub struct FakeSys {
    responder: Responder,
    programs: BTreeMap<String, PathBuf>,
    env: BTreeMap<String, String>,
    /// 端末として見せる出す先 (`with_terminal`。既定は空で、どこにも色を付けない)
    terminals: BTreeSet<Stream>,
    exe: Option<PathBuf>,
    /// 打たれたコマンド (打たれた順)
    calls: TrackedMutex<Vec<CommandSpec>>,
    /// 待った長さ (待たずに控える)
    sleeps: TrackedMutex<Vec<Duration>>,
    /// 待つたびに呼ぶもの (待つ間に、ほかのプロセスがファイルを書き終えるのを真似る)
    on_sleep: Option<Box<dyn Fn(usize) + Send + Sync>>,
}

impl FakeSys {
    pub fn new(responder: impl Fn(&CommandSpec) -> RunResult + Send + Sync + 'static) -> Self {
        FakeSys {
            responder: Box::new(responder),
            programs: BTreeMap::new(),
            env: BTreeMap::new(),
            terminals: BTreeSet::new(),
            exe: None,
            calls: TrackedMutex::named("FakeSys の calls", Vec::new()),
            sleeps: TrackedMutex::named("FakeSys の sleeps", Vec::new()),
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
        self.calls.lock().clone()
    }

    /// 待った長さの写し (待った順)
    pub fn sleeps(&self) -> Vec<Duration> {
        self.sleeps.lock().clone()
    }

    /// 打たれたコマンドの引数 (1 つの文字列に並べたもの)
    pub fn call_args(&self) -> Vec<String> {
        self.calls
            .lock()
            .iter()
            .map(|c| c.args_lossy().join(" "))
            .collect()
    }
}

impl Sys for FakeSys {
    fn run(&self, spec: &CommandSpec, on_line: &mut dyn FnMut(&str)) -> RunResult {
        // 控えは 1 文で足して錠を外してから、responder を呼ぶ
        self.calls.lock().push(spec.clone());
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
            let mut sleeps = self.sleeps.lock();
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

/// `f` を別の thread で流し、panic したらその文を返す (panic しなければ None)。10 秒のうちに返らなければ (錠や待ちで止まったら) 落とす。
/// 作りを誤ると止まる試験 (錠・共有キャッシュの値・許しの取り直し) を、試験ごと止めずに落とすために使う (止まった thread は残る)
pub fn panic_text(f: impl FnOnce() + Send + 'static) -> Option<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        let text = r.err().map(|e| match e.downcast::<String>() {
            Ok(s) => *s,
            Err(e) => e
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .unwrap_or_default(),
        });
        let _ = tx.send(text);
    });
    rx.recv_timeout(Duration::from_secs(10))
        .expect("10 秒で返らなかった (錠や待ちで止まった)")
}

mod tracked_mutex_tests {
    //! ## 確かめること
    //!
    //! - 同じ thread がもう持っている錠を取り直すと、止まらずに panic する。文に錠 (名前か、作った所) と、取った所・取り直した所が入る。
    //!   錠を持ったまま、同じ錠を取る closure を呼んだときも同じ (作りを誤ると試験そのものが止まるので、別の thread で流して時間を切って待つ)
    //! - 外した錠は、同じ thread がまた取れる。ほかの thread が持っている錠は、外れるまで待ってから取れる (取り直しとは見ない)
    //! - 持った thread が panic して毒になった錠も、中身を読める

    use super::{TrackedMutex, panic_text};
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn relocking_on_the_same_thread_panics_instead_of_hanging() {
        let text = panic_text(|| {
            let m = TrackedMutex::named("試験の錠", 0);
            let _first = m.lock();
            let _second = m.lock();
        })
        .expect("取り直しで panic しない");
        assert!(text.contains("錠 試験の錠"), "{text}");
        // 作った所・取った所・取り直した所
        assert_eq!(text.matches("testutil.rs").count(), 3, "{text}");

        // 錠を持ったまま、同じ錠を取る closure を呼ぶ (名前の無い錠は、作った所で指す)
        let text = panic_text(|| {
            let m = TrackedMutex::new(Vec::new());
            let len = || m.lock().len();
            let mut held = m.lock();
            held.push(len());
        })
        .expect("closure の中の取り直しで panic しない");
        assert!(text.contains("で作った錠を、同じ thread が"), "{text}");
    }

    #[test]
    fn released_locks_and_other_threads_locks_are_not_relocking() {
        let text = panic_text(|| {
            let m = Arc::new(TrackedMutex::new(0));
            // 外した錠は、同じ thread がまた取れる
            *m.lock() += 1;
            *m.lock() += 1;
            // ほかの thread は、持っている間は待ち、外れたら取る
            let held = m.lock();
            let (tx, rx) = mpsc::channel();
            let other = {
                let m = Arc::clone(&m);
                std::thread::spawn(move || {
                    *m.lock() += 1;
                    tx.send(()).unwrap();
                })
            };
            assert!(
                rx.recv_timeout(Duration::from_millis(100)).is_err(),
                "持っている間に、ほかの thread が取れた"
            );
            drop(held);
            rx.recv_timeout(Duration::from_secs(5))
                .expect("外しても、ほかの thread が取れない");
            other.join().unwrap();
            assert_eq!(*m.lock(), 3);
        });
        assert_eq!(text, None);
    }

    #[test]
    fn a_poisoned_lock_is_still_read() {
        let text = panic_text(|| {
            let m = Arc::new(TrackedMutex::new(vec![1]));
            let dying = {
                let m = Arc::clone(&m);
                std::thread::spawn(move || {
                    let mut held = m.lock();
                    held.push(2);
                    panic!("錠を持ったまま落ちる");
                })
            };
            assert!(dying.join().is_err());
            assert_eq!(*m.lock(), vec![1, 2]);
        });
        assert_eq!(text, None);
    }
}
