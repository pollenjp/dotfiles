//! `pjp hub` (bin `pjp-hub`): herdr-app と hc のハブ (pjp-hc-hub) の道具 (spec: `docs/superpowers/specs/2026-11-15-windows-herdr-app-hc-design.md`
//! の §6.2・§7.3)。
//!
//! - `pjp hub init` / `check`: ハブ (既定は `~/h`。Windows は `%USERPROFILE%\h`。`--flavor orca` は Orca のハブ `~/o`) を作る・雛形との
//!   差を見る (旧 herdr の `hub-init.sh` を写したもの)
//! - `pjp hub guard`: Claude Code の PreToolUse の hook。ハブの会話が、ハブの中と repo の中にファイルを書くのを止める
//!   (旧 herdr の `hub-guard.sh` を写し、Windows のパスと `\\wsl.localhost\…` を足したもの)
//! - `pjp hub hello`: ハブの会話の始めの点検 (ハブの中か・雛形・今の端末・hc の machine。T3 Code の会話では、今の
//!   端末の代わりに T3 のスレッド・T3 のリンク・T3 の設定。spec: `docs/superpowers/specs/2026-11-22-t3-code-hub-design.md` の §4.3。
//!   Orca の会話では、Orca の worktree・Orca・Orca の repo の登録)
//! - `pjp hub handoff-argv`・`handoff-wait`: 話題を新しいハブの会話へ切り離すときの、起動の引数を決める・起動を待つ (フォルダの信頼の
//!   確認だけは自動で承認する)
//! - `pjp hub bake`: panel に載せた図 (panel.json の image の節) の marks を SVG の中の CSS の動きに焼き込んだ写しを作る
//!   (会話のチケットにも図を上げるため。`references/panel-figures.md` の「図を載せる」)
//! - `pjp hub panel open`・`refocus`: panel のまとめのペインを 1 手で開く (初めの panel.json・端末を割って左へ・控え・label)。
//! - `pjp hub panel questions`: 問いのペインを hc の doc から引いて控えを合わせ、`--open` で開き・`--close` で閉じる。
//!   見ていない tab で開いたときは、ユーザーが来たときにキーボードを端末へ戻す (`references/panel-open.md` の「開く (まとめのペイン)」)
//! - `pjp hub panel check`: panel.json を欄の決まり (crate `pjp-panel-schema`) に照らし、誤りと警告を 1 行ずつ出す
//! - `pjp hub panel push`: panel の正本を herdr-app の panel の写しと cc-pages に出す (同じディレクトリの `pjp-mark` の `pjp mark panel` を打つ)。
//!   `pjp hub panel qa`・`memo`: 正本の Q&A・メモの節に項目を足して出す。`pjp hub panel marks`: mod のペインが書いた印を読む。`pjp hub panel open` は Orca の会話では cc-pages の会話のトップをタブで開く

pub mod bake;
pub mod child_watch;
pub mod cli;
pub mod compact_guard;
pub mod flavor;
pub mod git;
pub mod guard;
pub mod handoff;
pub mod handoff_wait;
pub mod hello;
pub mod init;
pub mod panel;
pub mod panel_check;
pub mod panel_edit;
pub mod panel_marks;
pub mod panel_orca;
pub mod panel_push;
pub mod pathx;
pub mod templates;
