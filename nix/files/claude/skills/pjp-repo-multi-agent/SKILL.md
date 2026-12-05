---
name: pjp-repo-multi-agent
description: >-
  対象 repo を Claude Code・Antigravity (agy)・Codex CLI の複数エージェント対応
  (AGENTS.md・skills・rules・hooks) へ点検・整備するときに使う。
metadata:
  pjp-pack: repo
---

# pjp-repo-multi-agent

対象リポジトリの設定・文書・カスタム拡張を点検し、Claude Code・Antigravity (`agy`)・Codex CLI の 3 エージェントいずれで起動しても破綻なく動作する状態へ整備する。既存リポジトリの移行と新規リポジトリの初期整備の両方に対応する。

## 進め方

1. **現状点検（読み取りのみ）**: ファイルを変更せず、下の「点検・整備項目」1〜4 をすべて走査して現状と課題を一覧化する
2. **変更計画の提示・確認**: 作成・移行・統合・スキップする項目と方針を簡潔に提示し、ユーザーの確認を取る。ユーザーが確認省略を明示している場合は、そのまま 3 へ進む
3. **整備**: 確認した計画に沿ってファイルの作成・更新を行う
4. **検証と報告**: 「検証」の全項目を実行し、変更内容・検証結果・残課題を報告する

## 点検・整備項目

### 1. 指示書 (`AGENTS.md` / `CLAUDE.md`)

リポジトリルートだけでなく、サブディレクトリ配下の `AGENTS.md`・`CLAUDE.md`・`GEMINI.md` もすべて対象に含める。

- **正本の一本化**:
  - `CLAUDE.md` のみに本文がある: 本文を同階層の `AGENTS.md` へ移し、`CLAUDE.md` は `@AGENTS.md` の 1 行にする
  - `AGENTS.md` と `CLAUDE.md` の両方に独立した本文がある: 重複・矛盾を整理して `AGENTS.md` を正本に統合し、`CLAUDE.md` を `@AGENTS.md` に揃える
  - どちらも無い: 最小限の `AGENTS.md`（リポジトリ概要・主要コマンド・基本規約など実態に沿う内容）と `CLAUDE.md`（`@AGENTS.md`）を作成する
  - `GEMINI.md` がある: `agy` は `AGENTS.md` と `GEMINI.md` の両方を階層的に読むため、重複・矛盾を確認し、`AGENTS.md` への統合または役割分担を計画に含める
- **サイズ上限の確認**:
  - `agy`: 1 ファイルあたり **24,000 bytes** 上限（`@` インクルード展開後。超過分は行境界で切り詰められる。常時適用ルール全体のトークン予算にも収める）
  - `codex`: 既定 **32,768 bytes** 上限（`project_doc_max_bytes`）
  - バイト数（`wc -c`）を測り、24,000 bytes を超える・迫る場合は詳細を別文書へ切り出してリンク参照とする
- **本文の中立化**:
  - Claude Code 固有の前提表現（`CLAUDE.md` 前提の文言、特定 CLI 専用ツール名や slash command への決め打ち、`~/.claude/` の直書き等）を CLI 非依存の表現へ書き換える
  - CLI ごとに手順や制約が異なる部分だけ、最小限の差分として併記する

### 2. repo ローカルの skill (`.claude/skills/` → `.agents/skills.json`)

`.claude/skills/`・`.agents/skills/`・`.codex/skills/` などの有無を走査する。

- **`.agents/skills.json` の配置・統合**:
  - `agy` は `.claude/skills/` を自動探索しない。`.claude/skills/` がある場合は、リポジトリルートに `.agents/skills.json` を置いて登録する

    ```json
    {
      "entries": [
        {
          "path": ".claude/skills"
        }
      ]
    }
    ```

  - 既存の `.agents/skills.json` がある場合は壊さず、既存の `entries` や `inherits` を保持したまま `".claude/skills"` エントリを重複なく統合する
  - サブディレクトリに `.claude/skills/` がある場合も、該当階層の `.agents/skills.json` またはルートからの相対パスで参照されるようにする
- **`SKILL.md` の frontmatter 点検**:
  - 先頭が `---` で始まり `---` で閉じること（BOM なし・LF 改行）
  - YAML として妥当で、キーの重複がないこと
  - `name` がディレクトリ名と一致し、小文字ケバブケースであること
  - `description` が空でなく、複数行なら `>-` の block scalar を使っていること
  - frontmatter 内に `---` が混入していないこと、素の文字列中の `: `（マッピング誤認）や ` #` / 行頭 `#`（コメント扱いでの欠落）による破損がないこと
- **`SKILL.md` 本文（および `references/`）の中立化**:
  - Claude Code 専用の表現（`Skill tool`・`AskUserQuestion`・`Agent tool` / `run_in_background`・`Bash tool`・`~/.claude/skills/...` 直書き・特定ツール専用前提等）を洗い出し、CLI 非依存の記述または CLI 別併記へ整理する
- **Codex CLI 向け repo skill の要否確認**:
  - 既定では `.claude/skills/` の重複コピーは作らない（二重管理によるずれを防ぐため）
  - Codex CLI でも repo ローカル skill を使う必要がある場合のみ、単一正本化（例: `.agents/skills/` へ集約して各設定から参照）や同期手段をユーザーへ提案して判断を仰ぐ

### 3. repo ローカルの rules (`.claude/rules/` → `.agents/rules/`)

`.claude/rules/` および `.agents/rules/` の有無を確認する。`agy` は `.claude/rules/` をそのまま読まないため、ルールの規模と用途に応じて次のいずれかを選ぶ。

- **`.agents/rules/` へ展開する**: パス限定ルールが多い・既存の `.claude/rules/` 構造を保ちたい場合。各 `.md` に `agy` 形式の frontmatter を付ける
  - `paths:` 指定があるルール:

    ```yaml
    ---
    trigger: glob
    globs: "src/**/*.ts, tests/**/*.ts"
    description: "ルールの簡潔な説明"
    ---
    ```

  - `paths:` 指定がない常時適用ルール:

    ```yaml
    ---
    trigger: always_on
    description: "ルールの簡潔な説明"
    ---
    ```

  - 1 ファイル 24,000 bytes 上限と、本文中の Claude Code 固有表現も点検する
- **`AGENTS.md` へ統合する**: ルールが少ない・全ファイル共通・Codex CLI にも確実に適用したい場合は、ルートまたは該当サブディレクトリの `AGENTS.md` へ統合して二重管理を避ける

### 4. repo ローカルの hooks (`.claude/settings.json` → `.agents/hooks.json` / `.codex/hooks.json`)

`.claude/settings.json` にプロジェクト固有の `hooks` が定義されているか確認する（`.claude/settings.local.json` は個人ローカル設定のためコミット対象にしない）。

- **移植要否の切り分け**:
  - 誤操作防止の安全ガード・コミット前検査・禁止パス保護など、全エージェントで効かせるべきフックは `agy`（`.agents/hooks.json`）・`codex`（`.codex/hooks.json`）への対応を検討・整備する
  - Claude Code 専用の UX 補助（通知・表示系など）や別エージェントで不要なものは無理に移植せず、対象外とした理由を計画と報告に残す
- **3 エージェント間の主な契約差**:

  | 項目 | Claude Code | Antigravity (`agy`) | Codex CLI |
  | --- | --- | --- | --- |
  | 設定ファイル | `.claude/settings.json` (`hooks.<Event>`) | `.agents/hooks.json` (`<hook名>.<Event>`) | `.codex/hooks.json` (`hooks.<Event>`) |
  | 入力 JSON | snake_case (`tool_name`, `tool_input`) | camelCase (`toolCall.name`, `toolCall.args`) | snake_case (`tool_name`, `tool_input`) |
  | 主なツール名 | `Bash`, `Write`, `Edit`, `MultiEdit` | `run_command`, `write_file`, `edit_file`, `write_to_file`, `replace_file_content`, `multi_replace_file_content` | `Bash`, `shell`, `exec_command`, `shell_command`, `Write`, `Edit` 等 |
  | `PreToolUse` の許可 / 拒否 | 許可は無出力 exit 0。拒否は `hookSpecificOutput.permissionDecision: "deny"` | 許可も `{"decision":"allow"}` を出力。拒否は `{"decision":"deny","reason":"..."}` | 許可は無出力 exit 0。拒否は `hookSpecificOutput.permissionDecision: "deny"` |
  | 実行時 cwd | 呼び出し元の作業ディレクトリ | `hooks.json` のあるディレクトリ（`.agents/`）。repo ルート基準の相対パスは `../` 等に注意 | 呼び出し元の作業ディレクトリ |

- 既存のチェックスクリプトを共有する場合は、入力 JSON と終了・出力形式を変換する薄いアダプタを挟むか、判定ロジックを共通スクリプトへ分離して二重実装を避ける

## 検証

整備後、次を順に確認する。

1. **JSON 構文チェック**: 作成・更新した JSON（`.agents/skills.json`・`.agents/hooks.json`・`.codex/hooks.json`・`.claude/settings.json` 等）を `jq empty` や `python3 -m json.tool` で検証する
2. **YAML frontmatter チェック**: すべての `SKILL.md` と `.agents/rules/*.md` について、frontmatter の開閉・YAML パース・`name` とディレクトリ名の一致・`---` 混入やコメント化破損がないことを検証する
3. **サイズ上限チェック**: すべての `AGENTS.md` と `.agents/rules/*.md` のバイト数を `wc -c` で確認し、`agy` (24,000 bytes) / `codex` (32,768 bytes) 上限に収まることを確認する
4. **repo 固有の lint / test**: 対象リポジトリに定義されたチェック・lint・テスト（frontmatter 検査スクリプトや CI 相当コマンド等）があれば実行する
5. **エージェント認識確認（実施可能な環境のみ）**: `agy` が導入・ログイン済みの環境であれば、`.agents/skills.json` や `AGENTS.md` がエラーなく認識されるかを確認する。未導入・未ログイン等で確認できない場合はその旨を結果に記録する

## 報告形式

最後に次の要点をまとめて返す。

- **変更したファイル一覧**（作成・更新・移行）
- **対象外・保留とした項目と理由**（例: Codex 用 skill の重複コピー未作成、Claude 専用 hook の未移植）
- **検証結果**（構文チェック、`AGENTS.md` 等のバイト数、repo 固有 lint/test、`agy` 認識確認の成否または未確認理由）
- **残課題・手動確認事項**（あれば）
