//! hook の口の exe が受けた標準の入出力を、この exe が起こす子 (git・gh など) に継がせない。
//!
//! Windows の子のプロセスは、標準の入出力として渡されたものだけでなく、親が持つ handle のうち継げる印 (`HANDLE_FLAG_INHERIT`) の付いたものを全部
//! 受け取る。エージェントから受けた stdout・stderr にもこの印が付いている。エージェントは、口が終わるだけでなく、このパイプが閉じるのも待つので、
//! 入口 (`hooks::entry`) が答えを出して終わっても、待たずに切った検査の git や gh が残っていると、外側の時間切れまで待たれて「止める」ごと捨てられる。
//! 印を外しておけば、口が終わった時にパイプが閉じる (Linux の入口は、hook にパイプを渡さない)。
//!
//! std の `Stdio::inherit()` は、渡すときに継げる写しを作るので、外した後も働く。Windows でない OS の std は、子に渡さない fd を閉じて起こす。

/// この process の標準の入出力を、これから起こす子に継がせない
pub fn keep_from_children() {
    #[cfg(windows)]
    ffi::clear_inherit();
}

/// 印を外す API は std に無いので、kernel32 の `SetHandleInformation` を FFI で呼ぶ
#[cfg(windows)]
#[allow(unsafe_code)]
mod ffi {
    use std::os::windows::io::{AsRawHandle, RawHandle};

    const HANDLE_FLAG_INHERIT: u32 = 1;

    // BOOL SetHandleInformation(HANDLE hObject, DWORD dwMask, DWORD dwFlags)
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetHandleInformation(object: RawHandle, mask: u32, flags: u32) -> i32;
    }

    pub fn clear_inherit() {
        for handle in [
            std::io::stdin().as_raw_handle(),
            std::io::stdout().as_raw_handle(),
            std::io::stderr().as_raw_handle(),
        ] {
            if !handle.is_null() {
                // SAFETY: handle はこの process の標準の入出力で、process の終わりまで閉じない。変えるのは継げる印だけで、外せなくても
                // (console でない古い handle など) 前と同じに働く
                unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
            }
        }
    }
}
