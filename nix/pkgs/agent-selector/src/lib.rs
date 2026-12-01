//! agent-selector: 組み立てるコマンド行をいつも見せ、その項目 (コマンド / アカウントと option) を矢印キーで選んで
//! claude・agy・codex を起こす単一バイナリ。何をどう決めたかは nix/pkgs/agent-selector/default.nix の冒頭、使い方は
//! nix/README.md と win/README.md の「agent-selector」の節。
//!
//! | module | 役目 |
//! | --- | --- |
//! | `choice` | エージェントごとの選択肢・既定・設定ファイル既定値・引数仕様 (`AgentSpec`) の組み立て |
//! | `accounts` | 選べる claude アカウント (既定と claude-account の登録)・PATH のコマンド探索・agy/codex の既定値読み取り |
//! | `ui` | 選ぶ画面の状態 (キー → 状態) と、描く中身 (`Frame`)。端末には触らない |
//! | `term` | 端末 (crossterm): raw mode・キーを読む・`Frame` を今の行から下に描く |
//! | `quote` | 見せるコマンド行と、shell の history に入れて打たせる 1 行の引用 (unix は bash・fish、Windows は PowerShell) |
//! | `launch` | 起こす (unix は exec、Windows は子 process を待って終了コードで終わる) |
//! | `app` | CLI 引数 (`[--emit-line <FILE>] <claude\|agy\|codex> [EXTRA_ARGS...]`) の解釈と入口の流れ |

pub mod accounts;
pub mod app;
pub mod choice;
pub mod launch;
pub mod quote;
pub mod term;
pub mod ui;
