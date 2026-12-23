//! コンソールの知らせ (Ctrl+C・Ctrl+Break・窓を閉じる・ログオフ・シャットダウン) の受け方。runner の crate で unsafe を書くのは、この module
//! と `std_handles` だけ (Cargo.toml の `unsafe_code = "deny"` の例外。kernel32 の `SetConsoleCtrlHandler` を FFI で呼ぶ。自分のプロセスの handler は外の
//! コマンドでは登録できない。dotfiles-private の docs/adr/081_win_claude_accounts_*)。
//!
//! - [`pass_to_children`] (launcher): Ctrl+C・Ctrl+Break を受け流し、子 (Claude Code・agy・codex) に任せる (launcher だけが落ちない)
//! - [`remove_on_interrupt`] (runner): 置いた一時ファイル (並列に確かめる間の winget のキャッシュ。`cache::WINGET_CACHE_ENV`) を、止められた
//!   ときにも消す。Rust の既定では Ctrl+C でプロセスがすぐ終わり、Drop が流れずに %TEMP% に残る。消してから既定の扱い (終わる) に任せる
//!
//! 2 つは別の入口 (launcher の exe の写しと runner) で使い、同じプロセスで両方を登録することは無い。
//!
//! 登録の錠 (`ON_INTERRUPT`) は、登録・外し・写しを取る間だけ持つ。持つ間は比べるだけで、渡された closure を呼ばず、ファイルを消さず、
//! ほかの錠を取らない (handler は system が作った別のスレッドで動き、同じ錠を取る。消すのを待つ間も、ほかのスレッドを止めない)。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// 止められたときに消すファイル (登録した順。印 ([`RemoveOnInterrupt`]) を Drop すると外す)
static ON_INTERRUPT: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// [`remove_on_interrupt`] の登録を、Drop で外す印。ファイルは消さない (消すのは、ファイルの持ち主の Drop)
#[must_use = "Drop すると登録を外す"]
#[derive(Debug)]
pub struct RemoveOnInterrupt {
    path: PathBuf,
}

impl Drop for RemoveOnInterrupt {
    fn drop(&mut self) {
        let mut list = ON_INTERRUPT.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(i) = list.iter().position(|p| *p == self.path) {
            list.remove(i);
        }
    }
}

/// `path` を、プロセスがコンソールの知らせ (Ctrl+C・Ctrl+Break・窓を閉じる・ログオフ・シャットダウン) で止められるときに消すファイルとして
/// 登録する。Windows では、初めて登録したときに handler を入れる (入れられなくても登録はする。そのときは止められると残る)。
/// ファイルを書く前に登録すれば、書いている間に止められても残らない。返した印を Drop すると外す
pub fn remove_on_interrupt(path: &Path) -> RemoveOnInterrupt {
    ON_INTERRUPT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(path.to_path_buf());
    #[cfg(windows)]
    ffi::install_cleanup();
    RemoveOnInterrupt {
        path: path.to_path_buf(),
    }
}

/// `path` が、止められたときに消すファイルとして登録されているか (試験で、一時ファイルを置く側が登録したかを見る)
#[cfg(test)]
pub(crate) fn registered(path: &Path) -> bool {
    ON_INTERRUPT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|p| p == path)
}

/// 消せないとき (ほかのプロセスが開いている) に消し直す回数と、その間に待つ長さ (合わせて 1 秒まで。止められるときは、ファイルを読んでいる
/// pwsh も同じ知らせで止まるので、すぐ閉じる)
const REMOVE_TRIES: usize = 20;
const REMOVE_WAIT: std::time::Duration = std::time::Duration::from_millis(50);

/// 登録したファイルのうち `pick` に当たるものを消す (止められるときに handler が全部を消す。無いファイルは飛ばし、消せないファイルは
/// `REMOVE_TRIES` 回まで消し直す)。消した数。handler を入れるのは Windows だけ (ほかの OS では試験だけが呼ぶ)。
/// 錠は登録の写しを取る間だけ持ち、`pick` と、消すのを待つ `remove_soon` は錠の外で呼ぶ (待つ間も、ほかのスレッドの登録・外しを止めない。
/// `pick` が錠を取っても止まらない)
#[cfg_attr(not(windows), allow(dead_code))]
fn remove_registered(pick: &dyn Fn(&Path) -> bool) -> usize {
    let list = ON_INTERRUPT
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    list.iter().filter(|p| pick(p) && remove_soon(p)).count()
}

/// `p` を消す。ほかのプロセスが開いていて消せなければ、少し待って消し直す。無い・待っても消せないなら false
#[cfg_attr(not(windows), allow(dead_code))]
fn remove_soon(p: &Path) -> bool {
    for i in 0..REMOVE_TRIES {
        match std::fs::remove_file(p) {
            Ok(()) => return true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return false,
            Err(_) if i + 1 < REMOVE_TRIES => std::thread::sleep(REMOVE_WAIT),
            Err(_) => {}
        }
    }
    false
}

/// Ctrl+C・Ctrl+Break を受け流す handler を登録する (launcher。子を起こす前に打つ)。登録できたら true
#[cfg(windows)]
pub fn pass_to_children() -> bool {
    ffi::add_handler(ffi::pass)
}

/// `SetConsoleCtrlHandler(NULL, TRUE)` の形は「Ctrl+C を無視する」印を子 process に引き継がせ、子 (Claude Code) が Ctrl+C を受けなくなるので
/// 使わない。handler の登録は子に引き継がれない (rustup の proxy の cargo.exe なども同じ形で、子に Ctrl+C を任せる)。閉じる・ログオフ・
/// シャットダウンは FALSE を返して既定の扱い (終わる) に任せる。
#[cfg(windows)]
#[allow(unsafe_code)]
mod ffi {
    use std::sync::Once;

    const CTRL_C_EVENT: u32 = 0;
    const CTRL_BREAK_EVENT: u32 = 1;

    // BOOL WINAPI SetConsoleCtrlHandler(PHANDLER_ROUTINE HandlerRoutine, BOOL Add)
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: Option<extern "system" fn(u32) -> i32>, add: i32) -> i32;
    }

    /// handler を足す。足せたら true
    pub fn add_handler(handler: extern "system" fn(u32) -> i32) -> bool {
        // SAFETY: handler は 'static な extern "system" の関数で、形は HandlerRoutine と同じ (DWORD を受けて BOOL を返し、panic しない)。
        // 登録は process が終わるまで外さない
        unsafe { SetConsoleCtrlHandler(Some(handler), 1) != 0 }
    }

    /// HandlerRoutine (BOOL WINAPI HandlerRoutine(DWORD dwCtrlType))。Ctrl+C・Ctrl+Break を受け流すときは TRUE (1)
    pub extern "system" fn pass(ctrl_type: u32) -> i32 {
        i32::from(matches!(ctrl_type, CTRL_C_EVENT | CTRL_BREAK_EVENT))
    }

    /// HandlerRoutine。登録したファイルを消してから FALSE (0) を返し、次の handler (既定: プロセスを終わらせる) に任せる。system が作った
    /// 別のスレッドで呼ばれる (錠を持つのは、ほかのスレッドも登録・外し・写しの間だけなので、待てばすぐ取れる。消すのは錠の外)
    pub extern "system" fn cleanup(_ctrl_type: u32) -> i32 {
        super::remove_registered(&|_| true);
        0
    }

    /// [`cleanup`] を 1 度だけ足す
    pub fn install_cleanup() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            let _ = add_handler(cleanup);
        });
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 登録したファイルは、止められるときの片付け (`remove_registered`) が消す。印を Drop して外したファイルは消さない。ほかのプロセスが
    //!   開いていて消せなければ、閉じるのを少し待って消す (Windows)
    //! - 同じパスを 2 度登録しても、印 1 つで 1 つだけ外れる
    //! - 片付けは登録の写しを取ったら錠を外し、`pick` と消すのは錠の外で呼ぶ
    //! - Windows の launcher の handler (`pass`) は Ctrl+C・Ctrl+Break だけを受け流す。runner の handler (`cleanup`) は、片付け (全部) をして
    //!   FALSE を返すだけ (流すと、並列に流れるほかの試験の一時ファイルまで消すので、ここでは流さない)

    use super::*;
    use crate::testutil::TempDir;

    /// 登録は process 全体で 1 つなので、片付けはこの試験の一時ディレクトリの中のファイルに絞る (並列に流れるほかの試験の一時ファイルを消さない)
    #[test]
    fn removes_registered_files_until_the_mark_is_dropped() {
        let t = TempDir::new("console-ctrl");
        let kept = t.write("kept.json", "{}");
        let gone = t.write("gone.json", "{}");
        let twice = t.write("twice.json", "{}");
        let first = remove_on_interrupt(&gone);
        {
            let dropped = remove_on_interrupt(&kept);
            drop(dropped);
        }
        let a = remove_on_interrupt(&twice);
        let b = remove_on_interrupt(&twice);
        drop(a);
        // 片付け (止められたとき): 登録が残っているファイルだけを消す
        assert_eq!(remove_registered(&|p| p.starts_with(t.path())), 2);
        assert!(!gone.exists(), "登録したファイルは消す");
        assert!(!twice.exists(), "印が 1 つ残っているので消す");
        assert!(kept.exists(), "印を Drop して外したファイルは消さない");
        drop(first);
        drop(b);
        let list = ON_INTERRUPT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        assert!(
            !list.iter().any(|p| p.starts_with(t.path())),
            "印を全部 Drop すると登録は残らない: {list:?}"
        );
    }

    /// 片付けは登録の写しを取ったら錠を外し、`pick` と消すのは錠の外で呼ぶ。錠を持ったまま呼ぶと、`pick` の中で錠を取れない (取り直すと
    /// 止まるので `try_lock` で見る。並列に流れるほかの試験が錠を短く持つこともあるので、少し取り直す)
    #[test]
    fn cleanup_calls_pick_outside_the_lock() {
        let t = TempDir::new("console-ctrl-pick");
        let file = t.write("cache.json", "{}");
        let mark = remove_on_interrupt(&file);
        let lock_was_free = std::cell::Cell::new(false);
        let removed = remove_registered(&|p| {
            if !p.starts_with(t.path()) {
                return false;
            }
            lock_was_free.set((0..200).any(|_| {
                let free = matches!(
                    ON_INTERRUPT.try_lock(),
                    Ok(_) | Err(std::sync::TryLockError::Poisoned(_))
                );
                if !free {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                free
            }));
            true
        });
        assert!(
            lock_was_free.get(),
            "片付けが錠を持ったまま pick を呼んでいる"
        );
        assert_eq!(removed, 1);
        assert!(!file.exists());
        drop(mark);
    }

    /// ほかのプロセスが開いていて消せないファイルも、閉じるのを少し待って消す (止められる瞬間に pwsh が一時 JSON を読んでいても残さない)
    #[cfg(windows)]
    #[test]
    fn removes_a_file_once_the_reader_closes_it() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = TempDir::new("console-ctrl-busy");
        let file = t.write("cache.json", "{}");
        // FILE_SHARE_READ だけで開く (.NET の Get-Content と同じ。開いている間は消せない)
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&file)
            .unwrap();
        assert!(
            std::fs::remove_file(&file).is_err(),
            "開いている間は消せない"
        );
        let closer = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            drop(held);
        });
        assert!(remove_soon(&file));
        closer.join().unwrap();
        assert!(!file.exists());
        assert!(!remove_soon(&file), "無いファイルは消さない");
    }

    /// Windows の launcher の handler は Ctrl+C (0)・Ctrl+Break (1) だけ TRUE (受け流す) を返し、窓を閉じる (2) などは既定の扱いに任せる
    #[cfg(windows)]
    #[test]
    fn launcher_handler_passes_only_ctrl_c_and_break() {
        assert_eq!(ffi::pass(0), 1);
        assert_eq!(ffi::pass(1), 1);
        assert_eq!(ffi::pass(2), 0, "窓を閉じるのは既定の扱いに任せる");
    }
}
