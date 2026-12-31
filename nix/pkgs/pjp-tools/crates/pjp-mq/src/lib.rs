//! `pjp mq`: 同じ repo の PR の merge と release を、複数の会話から 1 本ずつ進める中央調停。
//!
//! 並列の会話が同じ repo の merge と release を同時に頼むと、release の途中 (版上げ PR が開いてから、タグが付くまで) に別の PR が入り、
//! 版上げ PR の作り直しや二重の release が起きる。ここでは、会話は自分で merge・release せずに承認を出し (`pjp mq submit`)、道具が
//! 1 手ずつ進める。
//!
//! - **進み具合の正は GitHub。** 手元に持つのは、承認・取り消しの追記 (`intents.jsonl`)・期限つきの占有札 (`lease.json`)・知らせ
//!   (`outbox.jsonl` と `acks/`)・遮断器 (`circuit.json`) と、見せるための写し (`view.json`) だけ。順番の台帳は持たないので、人が Web で
//!   merge しても、途中で落ちても、次の回に GitHub を読めば続きから進む
//! - **次の 1 手は純関数 [`decide::decide`] が決める。** 1 回の GraphQL で読んだ GitHub の今 ([`observe`]) と、手元の承認の集まり
//!   ([`store`]) だけを見る。副作用 (merge・知らせ・札) は [`execute`] に閉じる
//! - **書き込みは条件つき。** merge は `gh pr merge --match-head-commit <承認した head>` だけ。承認の後に中身が替わった PR は merge しない
//! - **会話に任せる所は番を渡す。** 機械で merge・release してよいと repo が言っていないとき (既定) は、代表の
//!   会話に占有札つきの番 (`merge-turn`・`release-turn`) を渡し、札がある間はほかを止める
//!
//! 錠は 2 つで、両方取るときは `lock` (1 手を進める間。[`store::RepoStore::exec_lock`]) → `state.lock` (手元のファイルを読み書きする間。
//! [`pjp_hc_child::mqbox::RepoBox::state_lock`]) の順に取る。`state.lock` を持ったまま外のコマンドを起こさない。

pub mod cli;
pub mod decide;
pub mod decision_log;
pub mod execute;
pub mod graph;
pub mod labels;
pub mod mirror;
pub mod model;
pub mod observe;
pub mod release_worker;
pub mod store;
pub mod who;
pub mod worker;
pub mod worker_cleanup;

#[cfg(test)]
mod testutil;
