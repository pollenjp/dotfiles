//! dotfiles の Windows 側の runner (dotfiles-private の docs/adr/058_win_runner_bootstrap_* §2 H と docs/adr/060_win_runner_core_*)。
//!
//! Windows の環境を Windows の側から作る。手順 (`steps`) を順に確かめ (`check`)、揃える (`apply`)。
//! 手順の多くは、もとは WSL の setup の script (今は無い) を 1 つずつ写したもの。使い方は `win/README.md` の「runner」。

pub mod account_cli;
pub mod accounts;
pub mod agent_render;
pub mod applied_state;
pub mod build_info;
pub mod cache;
pub mod cli;
pub mod color;
pub mod console_ctrl;
pub mod context;
pub mod fsutil;
pub mod hooks;
pub mod host;
pub mod jv;
pub mod launcher;
pub mod link;
pub mod manifest;
pub mod ojson;
pub mod onboarding;
pub mod pins;
pub mod process;
pub mod record;
pub mod report;
pub mod runner;
pub mod std_handles;
pub mod steps;
pub mod token;
pub mod token_audit;

#[cfg(test)]
mod testutil;
