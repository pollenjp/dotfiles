//! Codex CLI の、固定した版より新しい版。WSL の `nix/scripts/check-codex-version.sh --json` を写した: `nix/pkgs/codex/releases.json` から固定した
//! 版を読んで確かめ (5 つの target の sha256 の形と、余分な target が無いことも)、隣の見送りの一覧を読み (`read_local`)、openai/codex の GitHub
//! の release (呼ぶ側が GraphQL でまとめて、新しく作った順に `FIRST` 件を引いて渡す) のうち、tag が `rust-v<X.Y.Z>` で draft でなく出た時刻の
//! あるものから、固定した版より新しい版を古い順に出す (`found`)。中身は claude-code と共通の `release_pins.rs` で、ここは codex の値だけを持つ。

use super::Found;
use super::github::Release;
use super::release_pins::{self, Spec};
use crate::context::Ctx;

pub use super::release_pins::Local;

/// 固定した版と sha256 (repo からの相対)
pub const RELEASES_REL: &str = "nix/pkgs/codex/releases.json";
/// 見送りの一覧 (「版 理由」)
pub const SKIPPED_REL: &str = "nix/pkgs/codex/skipped-versions.txt";
/// release を読む GitHub の repo
pub const REPO: &str = "openai/codex";
/// release の一覧を読む件数 (新しく作った順。GraphQL の 1 回ぶん)
pub const FIRST: u32 = 100;
/// release の tag の頭 (`rust-v<X.Y.Z>`)
pub const TAG_PREFIX: &str = "rust-v";
/// 知らせる行の題
pub const TITLE: &str = "Codex CLI";
/// 見送りの一覧の書き損じの文に出す版の例
pub const VERSION_EXAMPLE: &str = "0.171.0";
/// releases.json の sha256 の target (`codex-package-<target>.tar.gz` の `<target>`)。並びは誤りの文に並べる順
pub const TARGETS: [&str; 5] = [
    "aarch64-apple-darwin",
    "aarch64-pc-windows-msvc",
    "aarch64-unknown-linux-musl",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-musl",
];

/// codex の値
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

/// tag の版 (`rust-v<X.Y.Z>` の `<X.Y.Z>`。alpha などの後ろの付いた tag と頭の違う tag は None。試験が見る)
#[cfg(test)]
pub fn tag_version(tag: &str) -> Option<&str> {
    release_pins::tag_version(&SPEC, tag)
}

/// 固定した版より新しい版を古い順に (見送った版も理由つきで入れ、見送っていない版は出た時刻が `cutoff` 以前なら猶予がたった版にする)
pub fn found(local: &Local, releases: &[Release], cutoff: i64) -> Found {
    release_pins::found(&SPEC, local, releases, cutoff)
}
