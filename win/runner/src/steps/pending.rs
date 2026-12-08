//! runner にまだ無い手順 (WSL の setup にしか無かったもの。今は無い)。
//!
//! 一覧 (`list`) と締めの表 (`check`・`apply`) に出し、取りこぼしに気づけるようにする。受け持ちが runner でないホスト
//! (`runner.enable` が true でない) では知らせるだけ。切り替えたホストでは誰も流さないので、runner では直らない差として
//! 終了コードに数える。移す順と移し方は dotfiles-private の docs/adr/060_win_runner_core_* (spec の §8)。

use super::{Gate, Mode, Outcome, Step, StepInfo};
use crate::context::Ctx;
use crate::report::Kind;

/// まだ無い手順の名札。
#[derive(Clone, Copy, Debug)]
pub struct PendingSpec {
    pub id: &'static str,
    pub order: u16,
    pub title: &'static str,
    /// 道具の switch (無ければ `Gate::Always`)
    pub gate: Gate,
}

/// 今は空 (WSL の setup の Windows の手順は、後から足した op-reason まで全部 runner に移し、WSL の側は消した)
pub const PENDING: &[PendingSpec] = &[];

pub struct Pending(pub &'static PendingSpec);

impl Step for Pending {
    fn info(&self) -> StepInfo {
        StepInfo {
            id: self.0.id,
            order: self.0.order,
            title: self.0.title,
            gate: self.0.gate,
            ported: false,
            windows_only: false,
        }
    }

    fn run(&self, ctx: &mut Ctx, _mode: Mode) -> Vec<Outcome> {
        if ctx.host.runner_enable {
            vec![
                Outcome::new(
                    Kind::Manual,
                    "runner にまだ無いので、受け持ちを切り替えたこのホストでは誰も流さない",
                )
                .note("移すまでは、手で揃える"),
            ]
        } else {
            vec![Outcome::new(Kind::Info, "runner にまだ無い")]
        }
    }
}
