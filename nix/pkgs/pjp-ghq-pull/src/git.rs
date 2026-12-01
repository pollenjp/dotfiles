//! ユーザーの git を子プロセスで呼ぶ。
//!
//! 子は端末から切り離す (Unix は新しい session、Windows は窓の無い別の console (CREATE_NO_WINDOW)・stdin は null・
//! GIT_TERMINAL_PROMPT=0)。pjp-ghq-pull の端末を持たないので、ssh や git が端末 (/dev/tty・CONIN$) を開いてパスワードや
//! host key の確認を待てず、入力待ちは失敗 (fetch なら時間切れ) として返る。画面 (raw mode の端末) を子に奪われることもない。
//! GIT_SSH_COMMAND などは触らない (ユーザーの core.sshCommand をそのまま効かせる)。
//!
//! 時間切れを付けるのは通信 (fetch) だけ。切れたら git を孫 (ssh・git-remote-https など) ごと止める:
//!
//! - Unix: 子の process group に SIGTERM を送り (git は lock を消して終わる)、2 秒で終わらなければ SIGKILL を送る
//! - Windows: 子を Job Object に入れておき、job ごと TerminateJobObject で止める (SIGTERM に当たる、別の console の子へ
//!   届く穏やかな止め方が無い)。起こした直後に孫を作られて job から漏れないよう、子は止めた形 (CREATE_SUSPENDED) で起こし、
//!   job に入れてから thread を起こす

use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// git が -C より先に使う、repo を指す env
const REPO_ENV: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
];

/// 子が終わったかを見る間隔
const POLL: Duration = Duration::from_millis(20);
/// 子が終わった後、stdout・stderr を読み切るのを待つ時間 (子の下に pipe を握ったままのプロセスが残ったときに止まらない)
const READ_GRACE: Duration = Duration::from_secs(2);

#[derive(Clone, Debug)]
pub struct Git {
    /// fetch を git gh で打つ (gitViaGh)
    pub via_gh: bool,
    /// fetch の時間切れ
    pub fetch_timeout: Duration,
    /// 子に足す env (テストが HOME・git の設定・PATH を差し替える。ふだんは空)
    pub env: Vec<(OsString, OsString)>,
    /// q・Ctrl-C で立てる。立った後、flow は次の git (fetch・merge など) を起こさない
    pub stop: Arc<AtomicBool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub success: bool,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
}

impl Git {
    pub fn new(via_gh: bool, fetch_timeout: Duration, env: Vec<(OsString, OsString)>) -> Git {
        Git {
            via_gh,
            fetch_timeout,
            env,
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// q・Ctrl-C で止めた後か
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// 時間切れなしで流す (ローカルだけの git と、問いで選んだ merge・rebase)
    pub fn run(&self, dir: &Path, args: &[&str]) -> Output {
        self.run_timeout(dir, args, None)
    }

    pub fn run_timeout(&self, dir: &Path, args: &[&str], timeout: Option<Duration>) -> Output {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(dir).args(args);
        for (k, v) in &self.env {
            cmd.env(k, v);
        }
        run_detached(cmd, timeout)
    }

    /// origin を fetch --prune する。gitViaGh なら git gh で打つ。時間切れは fetch_timeout
    pub fn fetch(&self, dir: &Path) -> Output {
        let args: &[&str] = if self.via_gh {
            &["gh", "fetch", "--prune", "origin"]
        } else {
            &["fetch", "--prune", "origin"]
        };
        self.run_timeout(dir, args, Some(self.fetch_timeout))
    }
}

/// cmd を端末から切り離して流し、終わるのを待つ (git のほか、gitViaGh の事前確認の gh も)
pub(crate) fn run_detached(mut cmd: Command, timeout: Option<Duration>) -> Output {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0");
    // 呼んだ側 (git の hook や alias の中など) の repo を指す env を外し、git -C の dir の repo を見させる
    for var in REPO_ENV {
        cmd.env_remove(var);
    }
    let (mut child, group) = match sys::spawn(&mut cmd) {
        Ok(child) => child,
        Err(e) => {
            let program = cmd.get_program().to_string_lossy().into_owned();
            return Output {
                stderr: format!("{program} を起こせません: {e}"),
                ..Output::default()
            };
        }
    };
    let stdout = read_in_background(child.stdout.take());
    let stderr = read_in_background(child.stderr.take());
    let (status, timed_out) = wait(&mut child, &group, timeout);
    Output {
        success: !timed_out && status.is_some_and(|s| s.success()),
        timed_out,
        stdout: stdout.finish(),
        stderr: stderr.finish(),
    }
}

/// 子が終わるのを待つ。時間切れなら孫ごと止めて (status, true) を返す
fn wait(
    child: &mut Child,
    group: &sys::Group,
    timeout: Option<Duration>,
) -> (Option<ExitStatus>, bool) {
    let deadline = timeout.map(|t| Instant::now() + t);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return (Some(status), false),
            Ok(None) => {}
            Err(_) => return (None, false),
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return (group.stop(child), true);
        }
        thread::sleep(POLL);
    }
}

/// pipe を別の thread で読み切る (読まないと pipe が詰まって子が止まる)
struct Reader {
    buf: Arc<Mutex<Vec<u8>>>,
    done: mpsc::Receiver<()>,
}

impl Reader {
    /// 読み終わるのを READ_GRACE まで待ち、そこまでに読めた分を返す
    fn finish(self) -> String {
        let _ = self.done.recv_timeout(READ_GRACE);
        let buf = self.buf.lock().map(|b| b.clone()).unwrap_or_default();
        String::from_utf8_lossy(&buf).into_owned()
    }
}

fn read_in_background<R: Read + Send + 'static>(pipe: Option<R>) -> Reader {
    let buf = Arc::new(Mutex::new(Vec::new()));
    let (tx, done) = mpsc::channel();
    let shared = Arc::clone(&buf);
    thread::spawn(move || {
        if let Some(mut pipe) = pipe {
            let mut chunk = [0u8; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if let Ok(mut b) = shared.lock() {
                            b.extend_from_slice(&chunk[..n]);
                        }
                    }
                }
            }
        }
        let _ = tx.send(());
    });
    Reader { buf, done }
}

#[cfg(unix)]
mod sys {
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command, ExitStatus};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::POLL;

    /// SIGTERM の後、SIGKILL を送るまで待つ時間
    const TERM_GRACE: Duration = Duration::from_secs(2);

    /// 子の process group (setsid で子が頭になる。group の id は子の pid)
    pub struct Group;

    /// 新しい session (と process group) の頭として起こす
    pub fn spawn(cmd: &mut Command) -> std::io::Result<(Child, Group)> {
        // SAFETY: fork の後・exec の前に呼ぶのは async-signal-safe な setsid だけ
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        cmd.spawn().map(|child| (child, Group))
    }

    impl Group {
        /// process group に SIGTERM、終わらなければ SIGKILL。子が終わった後も group に残ったもの (ssh など) へ SIGKILL を送る
        pub fn stop(&self, child: &mut Child) -> Option<ExitStatus> {
            signal_group(child, libc::SIGTERM);
            let deadline = Instant::now() + TERM_GRACE;
            let mut status = None;
            while Instant::now() < deadline {
                if let Ok(Some(s)) = child.try_wait() {
                    status = Some(s);
                    break;
                }
                thread::sleep(POLL);
            }
            signal_group(child, libc::SIGKILL);
            status.or_else(|| child.wait().ok())
        }
    }

    /// setsid で子は自分の process group の頭なので、-pid で孫 (ssh・git-remote-https など) にも届く
    fn signal_group(child: &Child, sig: libc::c_int) {
        let pgid = child.id() as libc::pid_t;
        // SAFETY: kill は引数の数値だけを使う。group が空なら ESRCH で何もしない
        unsafe {
            libc::kill(-pgid, sig);
        }
    }
}

#[cfg(windows)]
mod sys {
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, ExitStatus};

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME,
    };

    /// 時間切れの子を止める終了コード (TerminateJobObject が job の全プロセスに付ける)
    const KILLED: u32 = 1;

    /// 子と、子が起こした孫を入れた Job Object (入れられなかったときは None。止めるのは子だけになる)。
    /// 閉じても中のプロセスは止めない (JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE を付けない。Unix の group も、
    /// 時間切れでないときは何も送らない)
    pub struct Group(Option<HANDLE>);

    impl Drop for Group {
        fn drop(&mut self) {
            if let Some(job) = self.0.take() {
                // SAFETY: CreateJobObjectW が返した handle を 1 回だけ閉じる
                unsafe {
                    CloseHandle(job);
                }
            }
        }
    }

    /// 窓の無い別の console で、止めた形で起こし、job に入れてから thread を起こす
    pub fn spawn(cmd: &mut Command) -> std::io::Result<(Child, Group)> {
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
        // SAFETY: 名前も security attributes も持たない job を作る。失敗は null
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        let mut group = Group((!job.is_null()).then_some(job));
        let mut child = cmd.spawn()?;
        if let Some(job) = group.0 {
            // SAFETY: job は Group が持つ handle、子の handle は Child が持っている間は開いている
            let assigned =
                unsafe { AssignProcessToJobObject(job, child.as_raw_handle() as HANDLE) } != 0;
            if !assigned {
                // job に入れられない (入れ子の job を許さない外側の job の中など) ときは、子だけを止める形で進める
                group = Group(None);
            }
        }
        if let Err(e) = resume(child.id()) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        Ok((child, group))
    }

    impl Group {
        /// job ごと (孫も) 止める。job に入れられなかったときは子だけを止める
        pub fn stop(&self, child: &mut Child) -> Option<ExitStatus> {
            match self.0 {
                // SAFETY: job は Group が持っている間は開いている
                Some(job) if unsafe { TerminateJobObject(job, KILLED) } != 0 => {}
                _ => {
                    let _ = child.kill();
                }
            }
            child.wait().ok()
        }
    }

    /// pid のプロセスの thread を起こす (CREATE_SUSPENDED で起こしたばかりの子は、止まった thread を 1 つだけ持つ)
    fn resume(pid: u32) -> std::io::Result<()> {
        // SAFETY: 全プロセスの thread の snapshot を取る。失敗は INVALID_HANDLE_VALUE
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snap == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error());
        }
        let mut resumed = 0;
        let mut err = None;
        // SAFETY: THREADENTRY32 は数値だけの構造体なので 0 で埋めてよい。dwSize は API の決まり
        let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        // SAFETY: snap は上で開いた snapshot、entry は dwSize を入れた構造体
        let mut more = unsafe { Thread32First(snap, &mut entry) } != 0;
        while more {
            if entry.th32OwnerProcessID == pid {
                // SAFETY: thread id は snapshot が返したもの。開けなければ null
                let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
                if thread.is_null() {
                    err = Some(std::io::Error::last_os_error());
                } else {
                    // SAFETY: thread は上で開いた handle。ResumeThread は失敗で u32::MAX
                    let previous = unsafe { ResumeThread(thread) };
                    if previous == u32::MAX {
                        err = Some(std::io::Error::last_os_error());
                    } else {
                        resumed += 1;
                    }
                    // SAFETY: 上で開いた handle を 1 回だけ閉じる
                    unsafe {
                        CloseHandle(thread);
                    }
                }
            }
            // SAFETY: 同じ snapshot と構造体で続きを読む
            more = unsafe { Thread32Next(snap, &mut entry) } != 0;
        }
        // SAFETY: 上で開いた snapshot を 1 回だけ閉じる
        unsafe {
            CloseHandle(snap);
        }
        match (resumed, err) {
            (0, Some(e)) => Err(e),
            (0, None) => Err(std::io::Error::other(format!(
                "起こした子 (pid {pid}) の thread が見つかりません"
            ))),
            _ => Ok(()),
        }
    }
}
