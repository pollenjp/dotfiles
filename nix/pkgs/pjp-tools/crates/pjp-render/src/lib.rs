//! 3 エージェント (`claude`・`agy`・`codex`) 向けの skill と共通指示の条件ブロックの render (dotfiles の render の 1 つの実装)。
//!
//! Linux は `pjp render …` (入口 `pjp` が隣の `pjp-render` を起こす。`nix/scripts/agent-render.sh` はそれを呼ぶ薄い口) と Nix の
//! home-manager の build (`nix/lib/agent-render.nix` が `pjp-render` を `runCommand` で打つ)、Windows は runner (`win/runner`) が
//! この crate を直に読む。
//!
//! ## ディレクティブ (fenced code block の中は字のまま通す)
//!
//! | 書き方 | 意味 |
//! | --- | --- |
//! | `<!-- @agent: <list> -->`・`<!-- @elif-agent: <list> -->` | エージェント (`claude`・`agy`・`codex`。`,` か空白で並べる) で出し分ける |
//! | `<!-- @host: [!]<条件> -->` | ホストの値 (`onePassword`・`privateSkills`・`devTracker` の 1 つ。`!` で否定) で出し分ける |
//! | `<!-- @private -->` | 公開範囲が private のときだけ出す (public な写しでは出さない) |
//! | `<!-- @else -->`・`<!-- @end -->` | 各ブロックの残りの枝と終わり (`@else` は 1 回まで) |
//! | `<!-- @include: <相対パス> -->` | 今のファイルの dir からの相対パスのファイルの中身を入れる (中にも全ディレクティブを当てる) |
//! | `@SKILL_DIR@` | skill の dir のパス (`/` 区切り) に置き換える。fenced code block の中も |
//!
//! - ブロックは自由に入れ子にできる (stack)。`@elif-agent` は一番内側が `@agent` のときだけ。閉じていない・対応の無いものは誤り
//! - `@include` は出ない枝なら読まない。先は include の root (skill の dir か、ファイルの dir) の中で、`..`・symlink で外に出る・
//!   絶対パス・循環・[`render::MAX_INCLUDE_DEPTH`] 段を超える入れ子は誤り。ブロックは読んだファイルの中で閉じる
//! - ホストの値・公開範囲を渡さずに `@host`・`@private` があれば誤り (知らない呼び手が黙ってどちらかに倒さない)
//! - 出力: CRLF は LF に、頭と末尾の空行を除き、続く空行は 1 行に詰め、非空なら末尾に改行 1 つ

pub mod agent;
pub mod check;
pub mod cli;
pub mod export;
pub mod frontmatter;
pub mod host;
pub mod json;
pub mod render;
pub mod rule;
pub mod skill;
pub mod yaml;

mod directive;
mod fence;
mod ignore;
#[cfg(test)]
mod testutil;

pub use agent::Agent;
pub use check::{CheckFailure, check_file};
pub use export::{ExportOptions, ExportReport, GENERATED_COMMENT, export_public};
pub use frontmatter::{public_export, skill_supports_target, skill_targets};
pub use host::{Host, Visibility};
pub use render::{
    RenderOptions, default_include_root, normalize_skill_dir, render_file, render_markdown,
    render_str, skill_dir_str,
};
pub use rule::{convert_rule_to_agy, render_rule};
pub use skill::{
    BuildOptions, build_public_skills, build_skill, compose_instructions,
    compose_instructions_files,
};
