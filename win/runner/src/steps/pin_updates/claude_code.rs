//! Claude Code の、固定した版より新しい版。WSL の `nix/scripts/check-claude-code-version.sh --json` を写した: `nix/pkgs/claude-code/releases.json`
//! から固定した版を読んで確かめ (5 つの target の sha256 の形と、余分な target が無いことも)、隣の見送りの一覧を読み (`read_local`)、
//! anthropics/claude-code の GitHub の release (呼ぶ側が GraphQL でまとめて、新しく作った順に `FIRST` 件を引いて渡す) のうち、tag が `v<X.Y.Z>` で
//! draft でなく出た時刻のあるものから、固定した版より新しい版を古い順に出す (`found`)。中身は codex と共通の `release_pins.rs` で、ここは
//! claude-code の値だけを持つ (前は winget の Anthropic.ClaudeCode の版を見ていた)。

use super::Found;
use super::github::Release;
use super::release_pins::{self, Spec};
use crate::context::Ctx;

pub use super::release_pins::Local;

/// 固定した版と sha256 (repo からの相対)
pub const RELEASES_REL: &str = "nix/pkgs/claude-code/releases.json";
/// 見送りの一覧 (「版 理由」)
pub const SKIPPED_REL: &str = "nix/pkgs/claude-code/skipped-versions.txt";
/// release を読む GitHub の repo
pub const REPO: &str = "anthropics/claude-code";
/// release の一覧を読む件数 (新しく作った順。GraphQL の 1 回ぶん。1 日に 1 つほど出るので、およそ 3 か月ぶん)
pub const FIRST: u32 = 100;
/// release の tag の頭 (`v<X.Y.Z>`)
pub const TAG_PREFIX: &str = "v";
/// 知らせる行の題
pub const TITLE: &str = "Claude Code";
/// 見送りの一覧の書き損じの文に出す版の例
pub const VERSION_EXAMPLE: &str = "2.1.360";
/// releases.json の sha256 の target (`claude-<target>.tar.gz`、Windows は `claude-<target>.zip` の `<target>`)。並びは誤りの文に並べる順
pub const TARGETS: [&str; 5] = [
    "darwin-arm64",
    "linux-arm64",
    "linux-x64",
    "win32-arm64",
    "win32-x64",
];

/// claude-code の値
pub const SPEC: Spec = Spec {
    releases_rel: RELEASES_REL,
    skipped_rel: SKIPPED_REL,
    tag_prefix: TAG_PREFIX,
    title: TITLE,
    version_example: VERSION_EXAMPLE,
    targets: &TARGETS,
};

/// releases.json から固定した版を読んで確かめ (sha256 の形も)、見送りの一覧を読む (ネットワークを使わない)
pub fn read_local(ctx: &Ctx) -> Result<Local, super::Trouble> {
    release_pins::read_local(ctx, &SPEC)
}

/// tag の版 (`v<X.Y.Z>` の `<X.Y.Z>`。後ろの付いた tag と頭の違う tag は None。試験が見る)
#[cfg(test)]
pub fn tag_version(tag: &str) -> Option<&str> {
    release_pins::tag_version(&SPEC, tag)
}

/// 固定した版より新しい版を古い順に (見送った版も理由つきで入れ、見送っていない版は出た時刻が `cutoff` 以前なら猶予がたった版にする)
pub fn found(local: &Local, releases: &[Release], cutoff: i64) -> Found {
    release_pins::found(&SPEC, local, releases, cutoff)
}
