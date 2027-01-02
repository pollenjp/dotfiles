# Changelog

このリポジトリは [Semantic Versioning 2.0.0](https://semver.org/) に従って版番号 (`VERSION` と `nix/lib/version.nix`) を管理します。版番号の基準・版を切る時機と手順・`migrations/` との連動ルールは [`migrations/README.md`](migrations/README.md) を参照してください。

## Unreleased

## 3.4.0 — 2027-01-02

**反映のときにすること**

- **Linux / WSL / macOS**: `~/dotfiles/setup --self-update --update` を実行して `pjp-tools` と `pjp-hc-hub` skill を反映してください (#751)。
- **Windows**: PowerShell で `dotfiles --self-update apply` (部分適用なら `--steps pjp,herdr-app-mods,claude-skills,agy-skills,codex-skills`) を実行して `pjp` バイナリ・`pjp-hub-panel` mod・`pjp-hc-hub` skill を反映してください (#751)。
- #747 は CI の閉包スキャン whitelist コメントの更新のみのため、各マシンへの追加の反映作業は不要です。
- 既存の設定ファイルの書き換えや追加の手動 migration 手順 (`migrations/*.md`) はありません (#751, #747)。

**変わったこと**

- **`pjp-hub-panel` のメモ項目をネスト (`children`) に対応させ、ユーザーに実行してもらうコマンド等をメモ節へ出す指針を追記しました (#751)。**
  - **スキーマ (`nix/pkgs/pjp-tools/crates/pjp-panel-schema/panel.schema.json`・`win/herdr-app/mods/pjp-hub-panel/panel-schema.js`)**: `memoItem` に任意の `children` (`array` of `memoItem`) を追加し、正本と mod の写し・`tests/cases.json` を揃えました。
  - **Rust CLI (`pjp-panel-schema`・`pjp-hc-hub`)**: `remove_dismissed` と `figures::rewrite` / `refs` を `memo.children` の再帰探索に対応させ（親メモの ID が当たれば配下の `children` ごと除外、子の ID が当たればその子だけ除外）、`pjp hub panel memo` に `--parent <親メモの id>` を追加しました（見つからない場合は正本を書き換えずにエラー）。`used_ids` と `bake::find_mini` も再帰探索に対応させました。
  - **mod `pjp-hub-panel` (`win/herdr-app/mods/pjp-hub-panel/main.js`)**: `memoItem.children` の再帰描画・既定開閉 (`open` 未指定時は表示対象の子メモがあれば開く)・親見出し行の表示中子件数 `(N)` 表示・`value` が空の純粋グループ見出しでのコピーボタン抑止・親/子の個別 `×`・`toggleTree` (`Expand/Collapse`・閉じた親への `🔔` 伝播)・`sectionContent`・`liveIds`・`markdownTexts`・上端貼り付け (`pin`) をネスト構造に整合させ、冒頭コメントと単体/統合テスト (`win/herdr-app/pjp-hub-panel.test.mjs`) を更新しました。
  - **skill・文書 (`nix/files/claude/skills/pjp-hc-hub/`・`win/README.md`)**: `SKILL.md`・`references/panel.md`・`references/panel-figures.md` に、ユーザーに実行してもらうコマンドや 1 行のコピー対象値を原則 `memo` 節へ出す指針（全 CLI 共通）と `children` ネストの使い方を追記し、`assets/panel/sections.json` に見本を追加、`win/README.md` の説明を更新しました。
- **CI 閉包スキャン whitelist (`nix/vulnxscan-whitelist.csv`) を棚卸ししました (#747)。**
  - 理由未精査だった baseline 13 件について公式 advisory・上流コミット・閉包内 ELF を確認して判定・根拠・削除条件を追記し（実在到達 CVE 0 件）、版ずれしていた `glibc` (`2.44-57` → `2.44-94`・27 件)・`python3` (`3.14.10` → `3.14.11`・9 件)・`sqlite` (`3.54.0` → `3.54.1`・1 件) のコメント計 37 件を最新化しました（合計 50 行）。

## 3.3.0 — 2027-01-02

**反映のときにすること**

- **Linux / WSL / macOS**: `~/dotfiles/setup --self-update --update` を実行して `pjp-hc-hub` skill (および `herdr-app` mod 有効ホストでは `bootstrap-herdr-app`) を反映してください (#746)。
- **Windows**: PowerShell で `dotfiles --self-update apply` を実行して `pjp-hub-panel` mod (`herdr-app-mods`) と `pjp-hc-hub` skill (`claude-files` 等) を反映してください (#746)。
- 既存の設定ファイルの書き換えや追加の手動 migration 手順 (`migrations/*.md`) はありません (#746)。

**変わったこと**

- **`pjp-hub-panel` の段 UI に「入力欄に入れる」ボタンを追加し、`apply-single` のボタン表示に対象マシンを含めるようにしました (#746)。**
  - **段の「入力欄に入れる」ボタン (`win/herdr-app/mods/pjp-hub-panel/main.js`)**: 単一 `answer` の段 (`pressBox`) に `[入力欄に入れる]` ボタンを追加し (`[入力欄に入れる]` `[送る]` `[やめる]`)、選択肢のある段 (`choiceBox`) の各選択肢にも送信ボタンと分断されない組で小さい `[入力欄]` ボタンを添えました。既存の `pasteToInput` を共用して Enter を押さずにハブ端末の入力欄へ貼り、成功時は `panel.steps.json` の未送信印 (`sent: false`) を外して箱を閉じ、失敗時は印と箱を残してエラー理由を出します。処理中は `busy`・`sending` で二重実行を防ぎます。
  - **`apply-single` ボタンの対象マシン表示 (`win/herdr-app/mods/pjp-hub-panel/step-choices.js`・`nix/files/claude/skills/pjp-hc-hub/references/panel-steps.md`)**: 対象 `<マシン>` が決まっているときは `label` に `apply-single (<マシン>)` (1 台に決まらないときは `apply-single`) を書く決まりに改め、`step-choices.js` に `formatChoiceLabel` を追加して素の `apply-single` かつ `answer` が `/pjp-dotfiles-apply-single <target>` の場合は `apply-single (<target>)` へ自動補完するようにしました。
  - **文書・コメント・テストの整備**: `win/herdr-app/mods/pjp-hub-panel/main.js` 冒頭コメント・`win/README.md`・`nix/files/claude/skills/pjp-hc-hub/references/panel-open.md` を更新し、`win/herdr-app/pjp-hub-panel.test.mjs` に `pressBox`・`choiceBox` の入力欄ペースト、失敗時挙動、`busy` 排他、`formatChoiceLabel` 補完、`panel-steps.md` 結合テストを追加しました。

## 3.2.0 — 2027-01-01

**反映のときにすること**

- **Linux / WSL / macOS**: `~/dotfiles/setup --self-update --update` を実行して `pjp-tools` (`pjp-mq`) を反映してください (#744)。
- **Windows**: PowerShell で `dotfiles --self-update apply` を実行して `pjp-tools` (`pjp-mq.exe`) を反映してください (#744)。
- 既存の設定ファイルの書き換えや追加の手動 migration 手順 (`migrations/*.md`) はありません (#744)。

**変わったこと**

- **`pjp mq` の release 専用ワーカーで `backend = "auto"` の選定基準を `hc` 優先に統一しました (#744)。**
  - **`resolve_backend_for` の変更 (`nix/pkgs/pjp-tools/crates/pjp-mq/src/release_worker.rs`)**: `backend = "auto"` のとき、実行環境で `hc` が使える（`HC_TERMINAL_ID` 設定済み、または PATH に `hc` / Windows は `hc.exe` 優先）なら、依頼元・代表会話の `via` や Orca 端末内かに関わらず常に `ResolvedBackend::Hc` を返すよう統一しました。`hc` が使えない環境でのみ、Orca 端末内（`orca::active`）・依頼元の `via == "orca"`・PATH の `orca`（Windows は `orca.exe` 優先）のいずれかに当たれば `ResolvedBackend::Orca`、それも無ければ `ResolvedBackend::Hc` を返します。明示的な `backend = "hc"` / `backend = "orca"` 指定および Orca 非対応指定（`orca_cannot`）時の `escalated` 動作は従来どおり維持しました。
  - **表示・設定見本・文書・テストの整理**: 不要になった `auto_preferred_backend`・`auto_fell_back_to_hc` と `pjp mq doctor` の専用フォールバック表記（`auto (hc・Orca 非対応のためフォールバック)`）を削除し、`auto (hc)` / `auto (orca)` を表示するよう整理しました。あわせて `assets/mq.toml`・`assets/user-mq.toml`・`nix/README.md`・単体テストを新仕様に合わせて更新しました。

## 3.1.0 — 2026-12-31

**反映のときにすること**

- **Linux / WSL / macOS**: `~/dotfiles/setup --self-update --update` を実行して `pjp-tools` (`pjp-mq`)・各種設定を反映してください (#742)。
- **Windows**: PowerShell で `dotfiles --self-update apply` を実行して `win/runner`・`pjp-tools` (`pjp-mq.exe`)・`win/tofu/provider` 等を反映してください (#740, #742)。
  - `win/tofu/provider` が更新されているため、OpenTofu を使うホストでは `dotfiles apply` 時に手順 `tofu-provider` が Provider バイナリを更新し、`.terraform.lock.hcl` も自動追従します (#740)。
  - 既存の `claude-env` を `pilot_steps` に含めているホストは、`moved` ブロックにより `windotfiles_json_merge.claude_env[0]` から `windotfiles_json_merge.claude_settings[0]` へ無停止で移行されます (#740)。
  - 新規 9 手順を OpenTofu 管理へ移管するホストでは、`main.tf` の `pilot_steps` に対象手順 ID と必要な変数 (`notion_profile`・`hc_core_at_logon` 等) を追記して `dotfiles check` / `dotfiles apply` を実行してください (#740)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません (#740, #742)。

**変わったこと**

- **`win/tofu` の `base` モジュールへ Track B1+B2 の 9 手順を追加し、`windotfiles_release_binary` に `strip_prefix`・`symlink_policy` を実装しました (#740)。**
  - **Go Provider (`win/tofu/provider/`)**: `windotfiles_release_binary` に optional 属性 `strip_prefix`（既定 `""`）と `symlink_policy`（既定 `"reject"` / `"skip"`）を追加し、zip 展開時に全エントリの Path Traversal・`<strip_prefix>/` 外エントリ・シンボリックリンクを事前検証するよう拡張しました。既存リソース（`cua-driver`・`cc-pages`）の後方互換を維持しつつ、ゼロコピー読み込み・ストリーム書き出し・ディレクトリ作成キャッシュおよび 500 ファイル超アーカイブ時の `deployed_files` 収束処理、ユニットテスト（`resource_release_binary_test.go`）を追加しました。
  - **`win/tofu/modules/base/` (`supported_pilot_steps`: 40 → 49 手順)**: `agy-keybindings`・`claude-model-settings`・`claude-footer-links`・`claude-statusline`（既存 `claude-env` と単一の `windotfiles_json_merge.claude_settings[0]` へ統合し、`moved` ブロックで無停止移行）・`notion`・`op-cli`・`hc-core-at-logon`・`mupdf`・`gcloud` の 9 手順と変数バリデーション・テストを追加しました。
  - **`win/runner/`・`win/tofu/e2e/`・CI・文書**: `win/runner/src/steps/tofu.rs` の `SUPPORTED_PILOT_STEPS`（40 → 49）と整合テスト、`agy_keybindings.rs`・`claude_statusline.rs`・`hc_core_at_logon.rs` の `LINT.IfChange`、E2E テスト（`T2`・`T3`・`T4`・`T6`・`CUSTOM`）、`.github/workflows/win-tofu{,-e2e}.yml` の `paths:`、`win/README.md` を更新しました。
- **`pjp mq` の release 専用ワーカー周りの不具合 3 件を修正しました (#742)。**
  - **`backend = "auto"` 時の `hc` フォールバック**: Orca 候補でも `orca_cannot` 条件（`cli != claude` または `account` 指定）に該当し、かつ `hc` が利用可能な環境では `ResolvedBackend::Hc` へフォールバックするよう変更し、`pjp mq doctor` の表示・検査も揃えました（明示的 `backend = "orca"` や `hc` 非利用環境は従来どおり `escalated`）。
  - **`pjp.asking` 停止検知と再起動ループ防止**: `WorkerStuck::Asking(String)` を追加して hc の `pjp.asking` ラベルおよび Orca の `comment`（`答え待ち: …`）を lease 期限切れ判定より前に検知し、札を外して `escalated` へ返すよう修正しました（ワーカー端末・Orca worktree は確認用に保持）。`mirror.enabled = true` 環境でもミラーラベル解除・復活抑止・`release_breaker` オープンにより再起動ループを防ぎます。
  - **Windows の初期 `pwsh.exe` / `powershell.exe` 判定修正**: `worker_cleanup::shell_argv_is_interactive` で、`herdr` / `hc` の CWD 同期プロンプトフック（`$global:__hc_prompt = ...`）のみが `-NoExit -Command`（または `-c`）の 1 引数として渡された場合に限り未操作の初期空シェルとして許可し、空 space リークを解消しました。
  - 設定見本（`assets/mq.toml`・`assets/user-mq.toml`）・`nix/README.md`・単体テストを更新しました。

## 3.0.0 — 2026-12-31

**反映のときにすること**

- **Linux / WSL / macOS**: `~/dotfiles/setup --self-update --update` を実行して `pjp-tools`・`claude-account`・`agent-selector`・各種設定を反映してください (#734, #739)。
- **Windows**: PowerShell で `dotfiles --self-update apply` を実行して `win/runner`・`pjp-tools` (`pjp-child.exe`)・`agent-selector` 等を反映してください (#734, #739)。`pjp child rm-worktree` の既存 Orca Quick Commands 設定の変更は不要です (#739)。
- **追加の手動 migration 手順 (`migrations/20261230-drop-default-claude-accounts.md`、`id: 20261230-drop-default-claude-accounts`、`post-apply` / `confirm`)** (#734):
  - この版から、Linux・Windows ともに Claude Code の既定アカウント `personal`・`work` の自動生成が廃止されました（後方互換性のない変更。Linux の `dotfiles.t3Code.enable = true` 時の `t3` と、素の `claude` / `dotfiles.claude.tokens.default` は維持）。
  - 旧既定アカウントの残骸（`~/.claude-{personal,work}`、`~/.config/claude-accounts/{personal,work}.env`、Windows の `%LOCALAPPDATA%\dotfiles\bin\claude-{personal,work}.exe`）があるホストでは、通常 apply 後に [`migrations/20261230-drop-default-claude-accounts.md`](migrations/20261230-drop-default-claude-accounts.md) に沿って以下を実施してください。
    1. `claude-account list` と `claude-account audit` で登録状況と token を確認する。
    2. 引き続き使うアカウントを `claude-account add <名前> --mode subscription|token` で登録する（既存の `~/.claude-<名前>` のログイン・履歴と `.env` は保持されます）。
    3. 不要になった旧既定アカウントの残骸を `claude-account remove personal --purge` / `claude-account remove work --purge` で片付け、不要な `dotfiles.claude.tokens.{personal,work}` / `[claude.tokens.{personal,work}]` の宣言があればホスト定義から外す。

**変わったこと**

- **破壊的変更: Claude Code の既定アカウント `personal`・`work` の自動生成を Linux・Windows・`agent-selector` から廃止し、必要なアカウントをマシンごとに `claude-account add <名前> --mode subscription|token` で明示登録する形へ移行しました (#734)。**
  - **Linux (`nix/`)**: `nix/home/modules/claude.nix` の既定 `accounts` を `lib.optional config.dotfiles.t3Code.enable "t3"` のみに変更し（通常ホストは `[]`、T3 Code 有効ホストは `["t3"]`）、素の `claude` (`dotfiles.claude.tokens.default` / `bareToken` ラッパー) と `blockedDefaults` は維持しました。`nix/pkgs/claude-account/claude-account.sh`・`nix/scripts/bootstrap-claude-accounts.sh` を既定アカウント 0 件でも安全に動作し `personal`・`work` を通常アカウントとして登録・削除できるよう調整し、`nix/home/options.nix`・`nix/lib/{claude-tokens,groups}.nix`・`nix/groups.md`・`nix/files/claude/hooks/nix-managed-guard.sh`・`nix/scripts/bootstrap-claude-plugins.sh`・ホスト登録 skill を新仕様へ更新しました。
  - **Windows runner・`agent-selector`・`pjp-tools`**: `win/runner/src/steps/claude_accounts.rs` の `DEFAULT_ACCOUNTS` と `nix/pkgs/agent-selector/src/accounts.rs` の `WINDOWS_DEFAULT_ACCOUNTS` を空スライス `&[]` に変更しました。アカウント 0 件でも `claude-account.exe` の配置と PATH 登録を UAC なしで行い、`win/runner/src/accounts.rs`・`account_cli.rs` で `remove --purge` による未登録の旧 `claude-<名前>.exe` 掃除に対応しました。`nix/pkgs/pjp-tools/crates/pjp-hc-child/src/child/account.rs` の Windows 向け案内文も更新しました。
  - **テスト・文書・migration**: Nix・`win/runner`・`agent-selector`・`pjp-tools` の各テストと `nix/README.md`・`win/README.md` を更新し、既存ホスト向けの post-apply 手順として `migrations/20261230-drop-default-claude-accounts.md` を追加しました。
- **`pjp child rm-worktree` の削除確認を `yes` 入力から空 Enter のみに変更しました (#739)。**
  - `nix/pkgs/pjp-tools/crates/pjp-hc-child/src/orca/rm.rs`: 削除確認プロンプトを `消すなら Enter (ほかを打って Enter か Ctrl+C で止める): ` に変更し、`Runner::read_line()` が `Some(answer)` かつ `answer.trim().is_empty()` のときだけ削除へ進み、`None` (EOF) および 1 文字以上の入力 (`y`・`yes`・`n`・`no`・誤打鍵など) では「止めた (消していない)」を出して終了コード 0 で中止するようにしました。モジュールコメントと `USAGE` も更新しました。
  - `nix/pkgs/pjp-tools/crates/pjp-hc-child/src/orca/tests.rs`・`src/hc.rs`・`win/README.md`: 空 Enter (`\r\n` / `\n`) での実行と文字入力・EOF での中止を検証する単体テスト、`Runner::read_line` の doc コメント、および `win/README.md` の「Orca の Ctrl+Q で worktree を消す」の手順を更新しました。

## 2.18.0 — 2026-12-31

**反映のときにすること**

- **Windows runner を使うホスト**: Windows の PowerShell で `dotfiles --self-update apply` を実行してください。ホスト設定 TOML の `[tools]` に `windowsVsCode` が残っていても `retired` 互換ガードによりエラーにはなりませんが、案内メッセージが出るので該当行を削除してください (#737)。
- **OpenTofu 層で `module "base"` の `pilot_steps` に `"vscode"` を指定していたホスト** (#737):
  1. `module "base"` の `pilot_steps` から `"vscode"` を外し、`tools` の `windowsVsCode` を削除してください。
  2. `module "vscode"` を構成し、既存 state を無停止で移設する場合は以下を `main.tf` に追加して `dotfiles check` / `dotfiles apply` を実行してください（差分ゼロで移設後に `moved` ブロックは削除できます）。
     ```hcl
     moved {
       from = module.base.windotfiles_winget_package.packages["vscode"]
       to   = module.vscode.windotfiles_winget_package.vscode[0]
     }
     ```
- **Linux / WSL / macOS（ホスト要約・Windows ホスト登録 skill を使うホスト）**: `~/dotfiles/setup --self-update --update` を実行すると、`host-summary` や `pjp-dotfiles-register-win-host` の更新が反映されます (#737)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません (#737)。

**変わったこと**

- **Windows の Visual Studio Code 本体導入を OpenTofu 専用モジュール `win/tofu/modules/vscode/` へ統合し、`win/runner`・`win/tofu/modules/base` 側の旧手順 `vscode` と設定スイッチ `windowsVsCode` を撤去しました (#737)。**
  - `win/tofu/modules/vscode/`: `variables.tf` に `manage_package`（`bool`、既定 `true`、`nullable = false`）を追加し、`main.tf` に `resource "windotfiles_winget_package" "vscode"`（`count = var.enabled && var.manage_package ? 1 : 0`、`Microsoft.VisualStudioCode` / `source = "winget"`）を追加しました。属性は旧 `modules/base` の `winget_package_specs["vscode"]` と完全一致させて `moved` ブロックによる無停止 state 移設で差分ゼロとなる契約を保ち、`settings`・`keybindings`・`managed` 拡張機能の `depends_on` で「本体導入 → 設定配布 → 拡張同期」の依存順を 1 モジュール内で完結させました。`outputs.tf` に `package_id`・`package_origin`・`package_installed_version` を追加し、`tests/vscode.tftest.hcl` に検証ケースを追加しました。
  - `win/runner`・`win/tofu/modules/base`・`win/tofu/e2e`・`nix` グループ定義: `win/runner/src/steps/{ensure,mod,tofu}.rs` から手順 `vscode` と `SUPPORTED_PILOT_STEPS` の `"vscode"`（41 → 40）を削除し、`win/tofu/modules/base/locals.tf`・`win/tofu/e2e/internal/config/config.go`・`nix/lib/groups.nix` 等から `vscode` / `windowsVsCode` を撤去しました。`win/runner/groups.json`・`nix/groups.md`・`win/README.md`・`nix/README.md`・`nix/files/claude/skills/pjp-dotfiles-register-win-host/SKILL.md` と各テストを更新しました。
  - `win/runner/src/host.rs`・`nix/lib/host-summary/default.nix`: 既存ホスト TOML に `[tools] windowsVsCode` が残っていても未知キーエラーで止めず、削除案内付きで無視・受理する `retired` 互換ガードを追加し、`LINT.IfChange(retired-tool-keys)` と単体テストで連動させました。

## 2.17.0 — 2026-12-30

**反映のときにすること**

- **Linux / WSL / macOS (`pjp mq` を使うホスト)**: `~/dotfiles/setup --self-update --update`（または `home-manager switch`）を実行し、`pjp-tools`（`pjp-mq`）を更新してください (#729)。
- **Windows (`pjp mq` を使うホスト)**: merge 後に `pjp-tools-release` workflow の成果物が上がったら、Windows の PowerShell で `dotfiles apply --steps pjp-tools` を実行し、`pjp-mq.exe` を更新してください (#729)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません (#729)。

**変わったこと**

- **`pjp mq` で明示的に `canceled` となった release 専用ワーカーの `pjp.asking` を監査ログ付きで自動解除・回収できるようにし、`pjp mq prune --include-asking` と `pjp mq cancel` 時の片付け案内を追加しました (#729)。**
  - `worker_cleanup.rs`: `workers.json` の追跡レコード (`TrackedWorker`) に紐づく全 `intent_ids` が明示的 `canceled` で終わるケース (`all_canceled`) を厳密に判別（空 `intent_ids`・mirror 合成依頼や `released` / `expired` / `withdrawn` / `escalated` / `blocked` の混在は対象外）し、既存の安全ガード（占有札なし・非 `working`・非 `blocked`・生きた子端末なし・Orca の `SelfWorktree` / `OtherTerminals` 保護）をすべて通過した場合のみ、元の問い文字列を監査ログ (`clear-worker-asking`、`reason = "canceled"`) へ write-ahead で記録したうえで `pjp.asking`（Orca は `comment`）を解除し自動回収します（`escalated` / `blocked` や未キャンセル時は従来どおり保護）。
  - `worker_cleanup.rs`・`cli.rs`: `PruneOptions` / `PruneReport` に `include_asking`、`PruneEntry` に `cleared_asking` を追加し、`pjp mq prune` CLI に `--include-asking` を追加しました（`--dry-run`・`--terminal <addr>`・`--json` に対応し、他の安全ガードを維持したまま `SkipReason::Asking` のみを監査ログ `clear-worker-asking`、`reason = "prune-include-asking"` 付きでバイパス）。未指定・非 `--json` で `SkipReason::Asking` による見送りがある場合は末尾に `pjp mq prune [<R>] [--terminal <addr>] --include-asking` の 1 行案内を出します。`pjp-mq-sidebar` の手動クローズ (`×`) は `pjp.asking` 保護を維持するため変更していません。
  - `worker_cleanup.rs`・`cli.rs`: `pjp mq cancel` で release 依頼を取り消した直後に、紐づく生存中の release 専用ワーカーを best-effort で確認し、端末名・状態と `pjp mq prune <R> [--terminal <addr>] [--include-asking]` の 1 行案内を出すようにしました。
  - `nix/README.md`・`pjp mq --help` / `prune --help`・単体 / CLI テストを更新しました。

## 2.16.0 — 2026-12-30

**反映のときにすること**

- **Linux / WSL / macOS (`pjp mq` を使うホスト)**: `~/dotfiles/setup --self-update --update` を実行してください（`pjp` バイナリ更新・未編集テンプレート追従。既存設定と後方互換で追加の手動手順は不要） (#727)。
- **Windows (`pjp mq` を使うホスト)**: Windows の PowerShell で `dotfiles --self-update apply`（または `dotfiles apply --steps pjp-tools,mq-config`）を実行してください (#727)。
- 個別 repo で最新 `base` 追従ガードや自動 `update-branch` を外したい場合のみ、対象 repo の `.pjp/mq.toml` の `[merge]` に `require_up_to_date = false` または `auto_update_branch = false` を追記してください (#727)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません (#727)。

**変わったこと**

- **`pjp mq` に最新 `base` 追従ガード (`require_up_to_date` / `auto_update_branch` / `max_update_branch_attempts`) を追加し、テキスト衝突の無い論理コンフリクトによる既定 branch 事後 CI 破損を防ぎます (#727)。**
  - `[merge]` に `require_up_to_date`（既定 `true`）・`auto_update_branch`（既定 `true`）・`max_update_branch_attempts`（既定 `3`・許容範囲 `1..=20`）を追加し、組み込み既定で全 repo に有効化しました。広域 `[[defaults]]`（`owner/*`）では `require_up_to_date = false` を禁止し、完全一致（`owner/repo`）と `.pjp/mq.toml` でのみオプトアウトできます。手元キャップは厳格化方向のみ反映されます (`require_up_to_date`: `false → true`、`auto_update_branch`: `true → false`、`max_update_branch_attempts`: より小さい値のみ)。
  - `observe.rs`: GitHub の `mergeStateStatus == BEHIND` に依存せず、GraphQL `compare` で `headRefOid` が `base` 先端を含むかを直接判定し（`headTarget.oid` 不一致・観測失敗時は fail-closed の `Unknown`）、末尾 commit の親情報と `base` 履歴包含判定 (`base_contains`) を追加しました。
  - `decide.rs`・`execute.rs`・`store.rs`: `mode = "mechanical"` かつ両フラグ `true` で未追従・競合無し・非 draft・非 fork の通常 PR に対し、`PUT /repos/{owner}/{repo}/pulls/{pr}/update-branch` を `expected_head_sha` つきで同時 1 本に直列実行します（追従済み Ready PR を先行 merge、`delegate` / `shadow`・`auto_update_branch = false`・fork PR は `needs-fix` で返却）。新 `head` は 4 条件すべてを検証できた場合のみ承認を引き継ぎ（ラベル承認ミラーも同経路）、欠ければ `stale-approval` (21) で停止します。状態は `branch_updates.json` へ write-ahead 記録（完了時掃除）し、反映待ち 60 秒・CI 登録ラグ猶予 30 秒（`allow_no_checks = true` でも待機）を設けて、競合 HTTP 422 は遮断器を誤発火させず `needs-fix`、回数上限超過は `escalated` で返します。
  - `cli.rs`・`cli/status.rs`: `pjp mq doctor` に新 3 項目の実効値・由来・手元厳格化を表示し、`pjp mq status` に更新状態と `--json` フィールド (`approved_head` / `update_branch_attempts`) を追加しました。
  - `nix/README.md`・`assets/{mq,user-mq}.toml`・単体 / 結合テストを更新し、`LINT.IfChange(mq-up-to-date)` で文書・テンプレート・実装を連動させました。

## 2.15.0 — 2026-12-30

**反映のときにすること**

- **Windows (`herdr-app` を使うホスト)**: Windows の PowerShell で `dotfiles --self-update apply` を実行し、`herdr-app check $env:USERPROFILE\.config\herdr-app\mods\pjp-nav-history | Out-String` と `herdr-app status | Out-String` でエラーが無いことを確認してください (#728)。
- **Linux (`herdr-app` を使うホスト)**: `~/dotfiles/setup --self-update --update` を実行してください (#728)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません (#728)。

**変わったこと**

- **`herdr-app` でマウスサイドボタン (`back` / `forward`) による Space 単位の会話履歴ナビゲーションを実現する専用 mod `pjp-nav-history` を追加し、`layout:pjp-main` へ常駐組み込みしました (#728)。**
  - `win/herdr-app/mods/pjp-nav-history/{mod.json,history.js,main.js}`: `place: "none"` の透明・無枠要素に `on_window_mouse_up("back", ...)` / `on_window_mouse_up("forward", ...)` を登録し、`focused()?.space`（ペイン不在時は `spaces()` の `active` 要素）の変化を監視してブラウザ型履歴スタックを管理します。連続クリック時は `inFlight` キュー照合で「進む」履歴を保持し、閉じられた・削除済みの Space は自動スキップします。履歴は `localStorage` (`pjp.navHistory.spaces.v1`) に最大 100 件まで永続化され、`nextCommand()` の `back` / `forward` (`pjp-nav-history.back` / `pjp-nav-history.forward`) にも対応します。
  - `win/runner/src/steps/herdr_app_pjp_spaces.rs`・`nix/scripts/bootstrap-herdr-app.sh`: `pjp-nav-history` が `place: "none"` で配置されていれば、タブ (`pjp-sidebar-tabs`) の有無によらず `work` 末尾の既存 8px 空行 `work-bottom` へ `nav-history` ブロックを差し込みます（サイドバー外に常時マウントされるため、`Ctrl+Shift+B` でサイドバーを非表示にしても見た目変化 0px で動作します）。`work-bottom` が無い旧版 `main.json` では `work` column 末尾へ `size: { px: 0 }` でフォールバック挿入します。ブロック ID `nav-history` を `LINT.IfChange(nav-history-node-id)` で Windows runner と Linux bootstrap 間で連動させました。
  - `win/herdr-app/pjp-nav-history.test.mjs`・`.github/workflows/pjp-spaces.yml`・`nix/tests/bootstrap-herdr-app.test.sh`・`win/tofu/modules/base/tests/base.tftest.hcl`・`win/README.md`・`nix/README.md`・`nix/home/options.nix`: テスト・CI・文書を更新しました（OpenTofu テストの mod 数 7 → 8）。

## 2.14.0 — 2026-12-30

**反映のときにすること**

- **Windows OpenTofu Go Provider を使うホスト**: `win/tofu/provider/` の並行実行競合修正 (`windotfiles_user_path`・`ExecMsiClient`) を取り込むには、Windows の PowerShell で `dotfiles --self-update apply` を実行してください (#722)。
- `win/tofu/e2e/` と `.github/workflows/win-tofu-e2e.yml` は CI および手元検証ツールのみの追加であり、通常の運用環境への手動反映手順はありません。手元から試行する場合は `gh workflow run win-tofu-e2e.yml` を実行してください (#722)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません (#722, #725)。

**変わったこと**

- **Windows OpenTofu 層の純 Go 自動 E2E テストスイート (`win/tofu/e2e/`) と再利用可能 GitHub Actions workflow (`.github/workflows/win-tofu-e2e.yml`) を追加し、Go Provider の並行実行競合を修正しました (#722)。**
  - `win/tofu/e2e/`: テストケースごとに隔離した一時 `USERPROFILE` / `LOCALAPPDATA` / `APPDATA` / `tofu-dir` と HKCU レジストリ・MSI・タスクのスナップショット＆クリーンアップを使い、実 `dotfiles-win.exe` + 実 `tofu.exe` + 実 `terraform-provider-windotfiles.exe` で全 9 ケース (`T1`〜`T9`) と `-pilot-steps` による任意サブセット検証 (`CUSTOM`) を独立・冪等に実行する純 Go (`CGO_ENABLED=0`) スイートを追加しました。
  - `.github/workflows/win-tofu-e2e.yml`: `pull_request` / `push` (`main`) に加え `workflow_dispatch` と `workflow_call` に対応する Windows E2E workflow を追加し、`$GITHUB_STEP_SUMMARY` への結果表出力とログ artifact 保存に対応しました。
  - `.github/workflows/go.yml` の `paths:` に `win/tofu/e2e` の単体テストが参照する SSOT ファイルを追加し、`win/README.md` の OpenTofu 節にケース一覧・実行例を追記しました。
  - `win/tofu/provider/`: `windotfiles_user_path` の `HKCU\Environment\Path` 読み書き競合を `ProviderConfig.pathMu` で直列化し、`ExecMsiClient` の `Install` / `Uninstall` にコンテキスト対応セマフォ (並列数 1) を導入して `ERROR_INSTALL_ALREADY_RUNNING (1618)` を防ぐように修正し、並行ユニットテストを追加しました。
- **`win/tofu/e2e/` を #723 の `vscode` (`windowsVsCode`・`Microsoft.VisualStudioCode`) 追加に追従させ、`supported-pilot-steps` の `IfChange` 連動を 3 ファイル相互に拡張しました (#725)。**
  - `win/tofu/e2e/internal/config/config.go`: `StepGateTools` (`"vscode": {"windowsVsCode"}`) と `wingetPilotSteps` (`"vscode": true`) に `"vscode"` を追加しました。
  - `win/tofu/e2e/internal/config/config_test.go`・`win/tofu/e2e/internal/wingetstub/stub_test.go`: `StepGateTools` と `win/runner/groups.json`、`wingetPilotSteps` と `locals.tf` の `winget_package_specs` の 1:1 整合検証、および `Microsoft.VisualStudioCode` のスタブ試験を追加しました。
  - `win/tofu/modules/base/locals.tf`・`win/runner/src/steps/tofu.rs`・`win/tofu/e2e/internal/config/config.go`: `supported-pilot-steps` の `LINT.IfChange` / `ThenChange` を 3 ファイル相互連動に拡張し、今後の追従漏れを `ref-review` CI で検知できるようにしました。

## 2.13.0 — 2026-12-30

**反映のときにすること**

- **Windows runner を使うホスト**: 反映は、Windows の PowerShell で `dotfiles --self-update apply` (VS Code のみなら `dotfiles --self-update apply --steps vscode`) です (#723)。
  - 設定グループ `group = "all"` では既定で on、`almost`・`minimum` のホストで入れる場合はホスト設定の `[tools]` に `windowsVsCode = true` を明示してください。
- **OpenTofu 層を使うホスト**: ホスト別 `main.tf` の `pilot_steps` に `"vscode"` を追加し (`almost`・`minimum` の場合は `tools = { windowsVsCode = true }` も追加)、`dotfiles check` / `dotfiles apply` を実行してください (#723)。
- **Nix 側のホスト要約・設定文書**: Linux・WSL・macOS で `~/dotfiles/setup --self-update --update` を実行すると、`pjp-dotfiles-register-win-host` などの更新が反映されます (#723)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **Windows に Visual Studio Code を winget (`Microsoft.VisualStudioCode`) でインストールする手順 `vscode` (道具の switch は `windowsVsCode`) と OpenTofu 層対応を追加しました (#723)。**
  - `win/runner/src/steps/ensure.rs`: `SPECS` に `winget_app!("vscode", "windowsVsCode", "Visual Studio Code", "Microsoft.VisualStudioCode", uac: false, reboot: false)` を追加しました (winget 既定の `user` スコープで入るため UAC なし。VS Code 自身の自動更新に任せるため版は固定せず、インストールのみを対象とし `settings.json` や拡張機能の同期は含めません)。`steps/mod.rs`・`host.rs`・`steps/tofu.rs` の手順一覧・道具一覧・OpenTofu 契約テストを追従しました。
  - `nix/lib/groups.nix`: `runnerOnlyTools` に `windowsVsCode` を `allOnly = true` (`all` のみ既定 on、`almost`・`minimum` では既定 off) として追加し、`win/runner/groups.json` と `nix/groups.md` を再生成しました。`allOnly` の道具を列挙する記述 (`nix/lib/host-summary/default.nix`・`nix/lib/group-examples.nix`・`nix/home/options.nix`) とテスト (`nix/tests/groups.nix`・`nix/tests/host-summary.nix`) も更新しました。
  - `win/tofu/modules/base/locals.tf`: `supported_pilot_steps`・`step_gates`・`winget_package_specs` に `"vscode"` (`Microsoft.VisualStudioCode`, `version = null`, `source = "winget"`, `scope = ""`) を追加し、`tests/base.tftest.hcl` に `all` / `almost` / `minimum` と `tools = { windowsVsCode = true }` 上書きの検証を追加しました。
  - `win/README.md`・`nix/README.md`・`nix/files/claude/skills/pjp-dotfiles-register-win-host/SKILL.md`: 手順一覧・winget アプリ一覧・`allOnly` の説明・OpenTofu `pilot_steps` の表を更新しました。

## 2.12.2 — 2026-12-29

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です (#720)。設定の書き換えは要りません。
- この版 (`v2.12.2`) の tag を打つ時点では、まだ前の版の `pjp mq` が動くため、既定の branch の CI が終わってから tag が付いているかを手で確かめてください。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **`pjp mq` で、順番待ち (`concurrency`) の workflow の run も済むまで待ってから、tag の作成と PR の merge を進めるように修正しました (#720)。**
  - `nix/pkgs/pjp-tools/crates/pjp-mq/src/observe.rs`: 同じ 1 回の GraphQL 問い合わせに `checkSuites` を追加し、check のまとめ (`statusCheckRollup`) にまだ現れない workflow の run (順番待ち・job の合間・job を出さずに終わったもの) を `<workflow> / 順番待ち`・`<workflow> / 取り消し` のような名前の check 1 つとして数えるようにしました。始まる前の取り消しや workflow の誤りで始まらなかった run は失敗した check と同じに扱い、第 1 親がそうなっていれば同じ tree の近道 (`skip_main_ci_on_same_tree`) は使いません。
  - GitHub が commit の合否に入れるイベントの run だけを対象にし (`schedule`・`workflow_run`・`workflow_dispatch` などや、Actions でない app の check suite は待たない)、`pull_request_target` の run は済むのを待つだけで job を出さずに終わっても失敗扱いにしません。終了済みの run は同じ workflow・イベントの最後のものだけを見て、check や run が 100 件を超えて読み切れない場合は通さずに会話へ返します。
  - `nix/pkgs/pjp-tools/crates/pjp-mq/src/decide.rs`: 既定の branch の先頭は、作成から 60 秒間は push の workflow run が出そろうのを待つようにし、承認した PR・版上げ PR の merge 判定にも同じ待ち方を適用しました。
  - `nix/README.md` の「pjp mq」に「CI の待ち方」を追記し、`nix/pkgs/pjp-tools/crates/pjp-mq/assets/mq.toml` の `advisory_checks` の説明を合わせ、`decide/tests.rs`・`execute/tests.rs`・`testutil.rs` に回帰テストを追加しました。

## 2.12.1 — 2026-12-29

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です (#717)。
  - `agent-skills` の skill `pjp-merge-pr`・`pjp-release` の同じ直しが入ってから反映してください (片方だけだと、聞き方の決まりが食い違います)。
  - 動いている会話は、skill を読み直すまで前の形で聞きます。前の形の答え (`… release -> まとめて出す`・`… release -> する` など) も今までどおり受けるので、そのまま答えて構いません。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **release の要る repo の PR について、ハブの会話が merge と release の可否を 1 つの問いで聞く形に skill の文書と `win/README.md` を更新しました (#717)。**
  - `nix/files/claude/skills/pjp-hc-hub/references/panel-steps.md`: 「merge の段」を、release の要る repo (見分けがつかない repo も) と要らない repo で分けました。要る repo では段 `merge` に `choices` を書いて `merge + まとめて release`・`merge + 単独で release`・`merge だけ` を提示し、要らない repo では今までどおり何も書かない形 (mod が answer を作成) にしています。
  - merge する選択肢の `answer` には常に release の可否まで含めるようにし (例: `<PR の id> -> merge して release はまとめて出す`)、merge できなければ release もしないこと、release の可否が無いまま merge だけを頼まれたときは merge の後に 1 回だけ release を聞くこと、前の形の answer も引き続き受けることを明記しました。
  - `nix/files/claude/skills/pjp-hc-hub/SKILL.md`・`references/panel.md`・`nix/files/claude/skills/pjp-pack-hc/SKILL.md`・`nix/files/claude/skills/pjp-orca-hub/references/children.md`・`win/README.md` を同じ決まりに揃えました (mod `win/herdr-app/mods/pjp-hub-panel` と `pjp mq` のコードは変更なし)。
  - `win/herdr-app/pjp-hub-panel.test.mjs` に、`panel-steps.md` の表と `panel.md` の例の JSON の選択肢の字が一致し、mod が捨てずにそのまま選択肢にすることを確かめるテストを追加し、`.github/workflows/pjp-spaces.yml` の `paths` に `nix/files/claude/skills/pjp-hc-hub/references/panel-steps.md` を追加しました。

## 2.12.0 — 2026-12-29

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です (#715)。
  - Linux・WSL・macOS: ふつうの反映だけで、追加の手順はありません。
  - Windows: `group = "almost"` で、ホストの値の `[tools]` に `windowsOneDriveRemoval` を書いていない PC は、手順 `onedrive-removal` が off になります (すでに入っている OneDrive やアカウントのリンク状態には一切触れません)。
    - `almost`・`minimum` のホストで引き続き OneDrive の削除手順を流す場合は、ホストの値の `[tools]` に `windowsOneDriveRemoval = true` を書いてください。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **Windows の OneDrive 削除 (`windowsOneDriveRemoval`・手順 `onedrive-removal`) を設定グループ `all` だけの既定 (`allOnly = true`) にし、`almost` では既定で off にしました (#715)。**
  - `nix/lib/groups.nix` の `windowsOneDriveRemoval` に `allOnly = true` を付け、`minimum` = off・`almost` = off (旧: on)・`all` = on にしました (`windowsClaudeDesktop`・`windowsCuaDriver` と同じ扱い。ほかの道具の既定と Linux の道具の既定は変わりません)。
  - 生成物の `win/runner/groups.json` (差は `almost` の `windowsOneDriveRemoval` が `true` → `false` になった 1 つだけ) と `nix/groups.md` を出し直しました。
  - `almost` を「`all` だけの Windows 道具を除いたもの」と書いている箇所 (`nix/README.md`・`win/README.md`・`nix/home/options.nix`・`nix/lib/group-examples.nix`・`nix/lib/host-summary/default.nix`・skill `pjp-dotfiles-register-win-host`) を `windowsClaudeDesktop`・`windowsCuaDriver`・`windowsOneDriveRemoval` の 3 つに揃え、`win/README.md`・`win/manifest.toml`・`win/onedrive/Remove-OneDrive.ps1` の OneDrive 削除の既定の説明も合わせました。
  - `nix/tests/groups.nix`・`nix/tests/host-summary.nix`・`win/runner/src/host.rs` の期待値を更新し、`win/runner/src/steps/ensure.rs` と `win/tofu/modules/base/tests/base.tftest.hcl` に `windowsOneDriveRemoval` のグループ既定 (`minimum` = off / `almost` = off / `all` = on) を検証するテストを追加しました。

## 2.11.0 — 2026-12-29

**反映のときにすること**

- 反映は、Windows の昇格していない PowerShell で `dotfiles --self-update apply` です (#714。絞るなら `--steps files,mise-tools`)。ほかに手でする手順はありません。
  - 新しく開く端末で `jq --version` が `jq-1.8.2` を返すことを確かめてください。
  - 別の `jq` (winget で入れたものなど) が PC 全体の PATH にあるマシンでは、そちらが先に引かれ、手順 `mise-tools` が ※ で知らせます。
- Linux・WSL・macOS での反映は不要です (#714)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **Windows の mise グローバルツールに `jq` (`1.8.2`) を追加しました (#714)。**
  - `win/mise/dotfiles-tools.toml`: `jq = "1.8.2"` を追加しました (`minimum` を含む全グループで UAC なし・版固定で導入し、Git for Windows に同梱されない `jq` を Git Bash などから使えるようにします)。
  - `win/README.md`・`win/manifest.toml`・`win/runner/src/steps/mise_tools.rs`・`win/runner/src/steps/mod.rs`・`.claude/skills/pjp-dotfiles-deps/SKILL.md`: 対象ツール一覧 (`bottom・go・jq・node`)、release notes URL、確認コマンド (`jq --version`)、および試験を追従させました。
  - Windows の `jq` は出力の改行が CRLF のため、Git Bash の `read`・`mapfile` や 2 行以上の `$(…)` で受ける場合は `\r` が残ることと `jq -b` で LF になることを `win/README.md` に追記しました。Orca の `keybindings.json` 確認コマンドにも `-b` を付けました。
  - Windows に `jq` が無い前提だった説明を現状に合わせて更新しました (`win/README.md`・`win/runner/src/hooks/mod.rs`・`win/runner/tests/guard_suites.rs`・`win/runner/tests/nudge_suites.rs`・`nix/files/claude/skills/pjp-dotfiles-apply-all/scripts/detached-apply.sh`)。hook は引き続き Rust 実装を使い、mise の shims の `jq` には依存しません (`mise trust` 未完了ディレクトリで失敗するため)。
  - `detached-apply.sh` は `jq` が入った環境では pwsh の代わりに `jq` で接続先 state を読むようになります (返す値は同じ)。bash 版との突き合わせ試験は引き続き Windows では実行しません (`cfg!(unix)`)。

## 2.10.0 — 2026-12-29

**反映のときにすること**

- 反映は、Windows で `dotfiles --self-update apply` です (#710・#711)。
  - #711 の辞書反映だけなら、clone を最新にして `dotfiles apply --steps google-ime` でも反映できます。
  - #710 の新設定 `[herdr]` (`coreAtLogon`・`denySshCoreStart`) は既定 off です。既にある PC では追加作業は不要です (手順の行が `hc-core-at-logon`・`hc-core-deny-ssh-start` の 2 つ増え、「使わない」と表示されます)。
  - `[herdr]` を使う PC では、この版が入った後にホストの値へ `[herdr]` のキーを書き、`[runner] min_version` を `2.10.0` 以上にして `dotfiles --self-update apply` を流します (前の版の runner は知らないキーで止まります)。
    - `coreAtLogon` が効くのは次のログオンからです。`denySshCoreStart` はすぐに効きます。
    - SSH の会話から起きた core が動いている間は、`denySshCoreStart` は権限を付けずに ⚠ を出します。デスクトップにログオンし、管理者の PowerShell で `hc server stop`、普段の端末で `hc server start` を打ってから、もう一度 `dotfiles apply` を流してください。
  - `denySshCoreStart` を有効にした PC では、だれもログオンしていない間はほかの PC の `hc` / `herdr-app` からつながりません (通常の SSH は使えます)。
- Linux・WSL・macOS での反映は不要です (#710・#711)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **Windows で `hc` の core (`herdr-core`) をログオンのときに普段の権限で起こし、SSH の会話からは起こせないようにする手順を、ホストの値 `[herdr]` で選んで有効化できるようにしました (#710)。**
  - `win/runner/src/host.rs`: ホストの値に `[herdr]` セクション (`coreAtLogon`・`denySshCoreStart`、どの設定グループでも既定 off) を追加しました。`[tools] windowsHerdr` が off のホストで `true` にするとエラーで停止します。
  - `win/runner/src/steps/hc_core_at_logon.rs` (手順 `hc-core-at-logon`、order 98): `coreAtLogon = true` のホストに、ログオン時に今のユーザーの普段の権限 (Interactive・Limited・優先度 4・窓なし) で core を起こすタスクを 1 つ置きます。未設定のホストでは、説明の印が一致するこの手順作成のタスクのみを削除します。
  - `win/runner/src/steps/hc_core_deny_ssh_start.rs` (手順 `hc-core-deny-ssh-start`、order 98): `denySshCoreStart = true` のホストで、`hc` の状態のフォルダ (`%LOCALAPPDATA%\herdr-core\default`) に SSH の会話 (`NETWORK`) からの書き込み拒否を 1 つ付けます (起こすことだけが断られ、動いている core への接続は維持)。未設定のホストでは、記録と形が一致する場合のみ外します。別の `NETWORK` 権限・リンク・DACL 不在・錠ファイルの非継承・SSH 起動の core が稼働中の場合は触れずに ⚠ で知らせます。
  - `win/herdr-app/Install-HerdrApp.ps1`: SSH の会話で `herdr-core.exe update --from` を実行し、core 起動の拒否 (`refusing to start an elevated` / `cannot open core (start )?lock`) だけで失敗して実行ファイルの差し替えが済んでいる場合は失敗にせず知らせるようにしました (`Install-HerdrApp.Tests.ps1` に試験を追加)。
  - `.github/workflows/herdr-app-installers.yml`: 固定版の `hc` が状態のフォルダに書けない会話から core を起こせず稼働中 core にはつながる作りのままかを Windows で確かめる job `deny-start` (`win/herdr-app/Test-HerdrCoreDenyStart.ps1`) を追加しました。
  - `nix/lib/host-summary/default.nix`: `[herdr]` の `coreAtLogon` / `denySshCoreStart` が `true` の行のみを出し、`windowsHerdr` が off なら停止するようにしました (`nix/tests/host-summary.nix` に試験を追加)。
  - `win/README.md`・`nix/README.md`・`.claude/skills/pjp-dotfiles-deps/references/windows-pins.md`: ホストの値・手順の表・運用手順・CI の説明を更新しました。
- **Windows の Google 日本語入力の公開ユーザー辞書に「あーきず → アーキ図」を追加しました (#711)。**
  - `win/google-japanese-input/dictionaries/Public.tsv` の末尾に `あーきず` → `アーキ図` (品詞: `名詞`、コメント空) を 1 行追加しました。

## 2.9.1 — 2026-12-28

**反映のときにすること**

- 反映は、Windows で `dotfiles --self-update apply` です (#709)。
  - `pjpd-app.exe`・`pjpd-open.exe` が動いていると何も変えずに止まるため、窓を閉じてから打ち直してください (#709)。
  - Linux・WSL・macOS での反映は不要です (#709・#704)。
  - #704 は CI workflow のみの変更のため、各マシンでの反映作業は不要です。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **Windows の `pJPD` の固定版を `0.1.1` から `0.3.0` へ更新しました (#709)。**
  - `win/pins.json`: `tools.pjpd.releases` に `0.3.0` の `msi`・`zip`・`tree` の SHA-256 を追加し、`version` を `0.3.0` に更新しました (既存の `0.1.0`・`0.1.1` の行は入っている版を名前で出すために維持。間の版 `0.1.2`・`0.2.0`・`0.2.1`・`0.2.2` は固定したことが無いため追加なし)。
  - `win/pjpd/Install-Pjpd.Tests.ps1`: `0.3.0` の値の試験 3 件 (展開中身 36 ファイル) を追加し、固定版の期待値を `0.3.0` に更新しました。
  - `win/README.md`・`win/pjpd/Install-Pjpd.ps1` (コメント): 固定版の表記を `0.3.0` に更新し、`0.3.0` で展開中身が 30 から 36 ファイルに増えたため、文書とコメントからファイル数の固定表記を外しました (版ごとの数は試験の名前に残ります)。
- **全 `DeterminateSystems/nix-installer-action` step に外部テレメトリ遮断用の `env` を追加しました (#704)。**
  - `.github/workflows/` 配下の全 9 箇所 (`nix.yml` 7 箇所・`cargo-lock-vulns.yml` 1 箇所・`win-runner.yml` 1 箇所) に step レベル `env` として `OTEL_SDK_DISABLED: "true"` と `INPUT_DIAGNOSTIC-ENDPOINT: ""` を追加しました (`magic-nix-cache-action` 2 箇所と同じ形式)。
  - `with: { diagnostic-endpoint: "" }` は GitHub Actions Runner が `action.yml` の `default: "-"` で上書きするため、step レベル `env` 併用で OTLP と診断バッチの両系統を遮断します。

## 2.9.0 — 2026-12-28

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です (#706)。
  - Windows で MQ サイドバーを置いた後は、`herdr-app check $env:USERPROFILE\.config\herdr-app\mods\pjp-mq-sidebar | Out-String` で mod を確かめます (#706)。
  - すでに残っている旧 `mq-worker` を整理する場合は、`pjp mq prune --dry-run` で対象を確認してから `pjp mq prune` を実行します (#706)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **`pjp mq` の release 専用ワーカー自動片付けと `pjp mq prune` サブコマンドを追加し、MQ サイドバーで残置ワーカーの区別と手動クローズができるようにしました (#706)。**
  - 版上げ PR 作成で占有札を外す際 (`DropLease`・`lease release`) にワーカーを即削除せず、端末・space・`space.new` が生成した初期空シェル端末 ID・Orca worktree などの情報を per-repo ストア (`workers.json`) へ引き継ぐようにしました。
  - `pjp-hc-child` に `space_new_with_terminal` などを追加し、`hc` の `space.new` が作成した初期空シェル端末 ID を記録するようにしました。`hc run` タイムアウト時も作成した space / 初期シェル ID を占有札へ残します。
  - release 完了 (`released`、`release_workflow` 指定時はその通過後) または `canceled`・`expired`・`withdrawn` の後に、安全ガード付きで端末と space (Orca は `--delete-branch`・`--force` 無しの worktree 削除) を自動片付けします (`escalated` / `blocked` で終わったワーカーは調査用に自動削除せず残します)。
  - 安全ガードとして、active な占有札・`pjp.asking` (Orca は `comment` の `答え待ち: `)・`working`・`blocked`・生きた子端末・端末住所再利用・2 タブ以上やユーザー追加ペイン／使用中シェルのある space を保護し、未操作の初期空シェル 1 枚だけを除外して `space.close` します (既存のログイン切れ交代 `replace` でも同じ初期空シェル除外を適用します)。
  - `pjp mq prune [<R>] [--terminal <住所>] [--dry-run] [--json]` を追加し、追跡中ワーカーおよび過去バージョンや異常終了で残った孤児の `mq-worker` (hc / Orca) を同じ安全ガード付きで一括・単体片付けできるようにしました。
  - MQ サイドバー (`win/herdr-app/mods/pjp-mq-sidebar/main.js`) で、`lease` に紐づく稼働中ワーカーと完了済み残置ワーカーを区別し、完了済みのみ残る repo は `[ワーカー稼働中]` ではなく `[ワーカー残置 N]` とワーカー行の `完了` 表示にしました (`status` 未読込時は安全側で完了扱いしません)。repo 単位の `prune` ボタンと、片付け可能なワーカー行の `×` 手動クローズボタン (shell を通さない `exec("pjp", ["mq", "prune", "--terminal", "<addr>"])`) を追加しました。
  - `nix/README.md`・`win/README.md` に自動片付け・`pjp mq prune`・MQ サイドバーの完了区別と手動クローズを追記しました。

## 2.8.0 — 2026-12-28

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です (#699・#703・#705)。
  - 反映後、`pjp agent level L1` の `agy` に `gemini-helium-high`、`codex` に `gpt-6.2-sol` が出れば入っています (#699・#705)。
  - 新しい書き方 (`level`・`account`・`hub.toml` の `[levels]`・`cli` だけのホストの値) を設定に書くのは、**その設定を読む全部の PC にこの版が入ってから**にします。前の版は知らないキーで止まります (手元の `mq.toml` ならその PC の `pjp mq` が全 repo で止まり、repo の `.pjp/mq.toml` ならその repo だけが止まり、ホストの値なら Nix の評価か `dotfiles apply` が止まります) (#699・#703)。
- **`~/.config/pjp/child-rules.md` (Windows は `%USERPROFILE%\.config\pjp\child-rules.md`) の「CLI 別 `(model, effort)` 対応表」を手で書き換えているホスト**では、残したい組を `~/.config/pjp/hub.toml` の `[levels.<レベル>]` に `model` と `effort` の両方で移してください (`migrations/20261228-pjp-agent-levels-in-hub-toml.md`、`confirm`、`phase: post-apply`) (#699)。
  - 反映時に `child-rules.md` の衝突が出た場合は、`pjp child rules sync --force` (既定を取り込む) か `--accept-local` (手元を残す) で決めます (#699・#705)。`hub.toml` の `[levels.L1]` に書いた組は #705 の変更後もそのまま効きます (#705)。
- **`pjp mq` の release 専用ワーカーに `cli = "claude"` を指定していて、名前付きのアカウント (`claude-<名前>`) で起こしたいホスト**では、ホストの値 (`dotfiles.mq.worker` / `[mq.worker]`) または手元の `mq.toml` に `account = "<名前>"` を追記してください (`migrations/20261228-pjp-mq-worker-account.md`、`confirm`、`phase: post-apply`) (#703)。
  - 書いていなければ、hc で起こす `claude` のワーカーは素の `claude` (`~/.claude`) で起きます (素の `claude` にログインしていないホストでは起こさず元の会話へ返ります。Orca で起こすワーカーは変わりません)。

**変わったこと**

- **性能レベル (`L1`〜`L4`) × CLI の対応表を `pjp` が読める正本へ集約し、`pjp child` と `pjp mq` にレベルで渡せるようにしました (#699)。**
  - 正本 `nix/pkgs/pjp-tools/crates/pjp-core/assets/agent-levels.toml` を追加し、`child-rules.md` の表を写しとして試験で一致検証するようにしました。PC ごとの上書きは `~/.config/pjp/hub.toml` の `[levels.<レベル>]` に移します (`migrations/20261228-pjp-agent-levels-in-hub-toml.md`)。
  - 表を引く `pjp agent level [<レベル>] [--cli claude|agy|codex] [--json]` (exe `pjp-agent`) を追加しました。
  - `pjp child new`・`restart` に `--level` (Orca の子も対応、`--model`・`--effort` と排他) を追加しました。`max_effort` で effort が下がると、名前に effort を含む `agy` の model も同じ水準に揃えます。
  - `pjp mq` の `[release.worker]` に `level` を追加し (`.pjp/mq.toml`・`mq.host.toml`・`mq.toml` のいずれにも記載可能。手元の `mq.toml` は下げる方向のみ有効)、未指定時と `cli` のみ指定して `model` が無い場合は `L2` を使います。あわせてホストの値 (`dotfiles.mq.worker`・`[mq.worker]`) は `cli` のみを必須とし、`level` を書けるようにしました。
  - `pjp mq doctor`・起動の行・控え (`pjp mq log`) に、レベルと由来を出すようにしました。あわせて skill・README・子の運用ルール・`migrations/20261228-pjp-mq-worker-model-with-cli.md` を更新しました (`model` が無いときは止めずに `L2` で起動する旨を反映)。
  - `level` 未指定時の既存設定からの変化点は、`model` が無い場合に `L2` で起こすこと、自動選択した `codex` の effort が `high` から `medium` (`L2`) になること、上限等で effort が変わったときに `agy` の model 名も合わせることの 3 点です。
- **`pjp mq` の release 専用ワーカーを名前付きの `claude` で起こせるようにし、未指定時は素の `claude` に固定しました (#703)。**
  - `[release.worker]` (手元の `mq.host.toml`・`mq.toml` と、ホストの値 `dotfiles.mq.worker`・`[mq.worker]`) に `account` (アカウント名または `default`) を追加しました。repo の `.pjp/mq.toml` に書くと設定エラーになります。優先順は `mq.host.toml` → `mq.toml` の `[repos."…"]` → `[[defaults]]` (`.pjp/mq.toml` のある repo にも適用) → トップレベルです。
  - hc で `cli = "claude"` を指定したワーカーでも、hc core の環境に残った別アカウントの環境変数を外して素の `claude` で起こすようにしました (`migrations/20261228-pjp-mq-worker-account.md`)。
  - 起動前に `pjp child new --account` と同じ用意確認を行い、使えない場合は別アカウントへ切り替えず、指定時は元の会話へ返し自動選択時は次の CLI へ進みます。Orca バックエンドはアカウントを選べないため、`account` 指定時は起こさずに理由を返します。
  - `pjp mq doctor`・起動の行・控え (`pjp mq log`) にアカウント名と由来を追加しました (`pjp mq` は token のファイルを読みません)。誤った値や `hub.toml` の `default_account` の不正値はエラー文や控えに出力しないようにし、`pjp child new --account` でも `claude-account` が受けない名前を事前に断るようにしました。
- **性能レベル `L1 (light)` の `agy` と `codex` の組を更新しました (#705)。**
  - 正本 `agent-levels.toml` と写し `child-rules.md` で、`L1` の `agy` を `gemini-4-neon-medium` / `medium` → `gemini-helium-high` / `high`、`codex` を `gpt-6.3-astra` / `low` → `gpt-6.2-sol` / `medium` に変更しました (`claude` の `L1` と他のレベル、`pjp mq` の既定 `L2` は不変)。
  - `agy` と `codex` で `L1` と `L2` の差が model のみになるため、正本のコメントと関連テスト (`max_effort = "medium"` 時に `agy` が `gemini-helium-medium` / `medium` に揃う検証など) を更新しました。

## 2.7.1 — 2026-12-28

**反映のときにすること**

- 反映は、Windows で `dotfiles --self-update apply --steps link-picker` (`dotfiles --self-update apply` でも同じ) です (#701)。
  - `link-picker.exe` が動いていて入れ替えられないときは、開いている窓を閉じてから `Install-LinkPicker` を打ち直してください。システムトレイに常駐させている (設定 `tray` が `on`。既定は `off`) ときは、先にトレイのアイコンの右クリックメニューで終了してください (次のサインインでまた立ち上がります)。
  - Linux・WSL・macOS での反映は不要です。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **Windows の `link-picker` の固定版を `0.1.5` から `0.1.6` へ更新しました (#701)。**
  - `win/pins.json`: `tools.link-picker.releases` に `0.1.6` の `msi`・`zip`・`exe` の SHA-256 と MSI の `product_code` を追加し、`version` を `0.1.6` に更新しました (既存の `0.1.0`・`0.1.2`・`0.1.3`・`0.1.5` の行は維持)。
  - `win/link-picker/Install-LinkPicker.Tests.ps1`: `0.1.6` のテストケースを追加し、`-Version` の既定値の期待を `0.1.6` に更新しました (UTF-8 BOM 維持)。
  - `win/README.md`: `link-picker` の節の固定版の表記を `0.1.6` に更新し、設定の窓のボタンの名前を `0.1.6` の画面に合わせました (「登録を外す」→「登録を解除する」)。
  - `win/link-picker/Install-LinkPicker.ps1`: コメントのみ変更し、`link-picker` の README の見出しの名前を `0.1.6` に合わせました (「コマンドで」→「コマンドで設定する」)。
  - `link-picker` 側 (`0.1.6`) では、画面・コマンドの出力・README の日本語を Windows アプリで一般的な言い回しに直しています (例: 「選ぶ窓」→「選択ウィンドウ」、「やめる」→「キャンセル」)。英語の表示・コマンドと設定の名前・`--json` の出力・終了コード・動きおよび入れ方に変更はありません (`Install-LinkPicker.ps1` のコードと runner は変更なし)。

## 2.7.0 — 2026-12-28

**反映のときにすること**

- 反映は、Windows で `dotfiles --self-update apply` です (`win-tofu-provider` と `tofu` だけなら `dotfiles apply --steps tofu-provider,tofu`) (#691)。
  - `win-tofu-provider-release` CI が公開する新しい Pre-release (`win-tofu-provider-84a0aa43af76`) の反映後、2 回目の `dotfiles check --steps tofu` で差分ゼロを確認してください。
  - Linux・WSL・macOS での追加の反映作業は不要です。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **OpenTofu 層 (`win/tofu/provider/`・`win/tofu/modules/base/`) の `agy` と `cc-pages` を現行 Windows runner 仕様に整合させました (#691)。**
  - `windotfiles_winget_package`: 任意属性 `version_command` (シェル非経由の `exec.CommandContext` 実行・タイムアウト付き) を追加しました。`winget list` で導入済みを確認したうえで `version_command` の出力から実バイナリ版を優先採用し、実行・解析失敗時のみ `winget list` へフォールバックします (`version_command` 未設定の既存リソースには影響なし)。`win/tofu/modules/base/` の `agy` に `version_command = ["agy", "--version"]` を設定し、自己更新済みの `agy.exe` に対する誤ダウングレードを防ぎます。
  - `windotfiles_release_binary`: 共有ディレクトリ共存用の任意属性 `shared_dir` (既定 `false`) を追加しました。`shared_dir = true` では `expected_files` を必須とし、対象ファイルとツール固有メタファイル (`.dotfiles-release-meta-<name>.json`) のみを配置・追跡・削除し、同居する他ファイルや共有ディレクトリ自体には触れません。既存の未管理バイナリはダウンロード・上書きを行わず `origin = "adopted"` で取り込み、`win/tofu/modules/base/` の `cc_pages_install_dir` を `${var.local_app_data}\dotfiles\bin`・`shared_dir = true` に変更しました。
  - `windotfiles_scheduled_task`: 任意属性 `append_user_sid` (現在ユーザーの Win32 Token SID 自動付与・算出値 `resolved_task_name`)、複合トリガー `logon_and_interval` (`Get` 側も全トリガー走査に対応)、常駐設定 (`multiple_instances`・`execution_time_limit`・`hidden`・`priority`・`allow_start_if_on_batteries`・`dont_stop_if_going_on_batteries`)、および `SpecSHA256` の `Execute`・`WorkingDir` の大文字小文字非依存比較を追加しました。`cc_pages_task_description` を `win/runner/src/steps/cc_pages.rs` の `TASK_DESCRIPTION` と `LINT.IfChange` で連動し、`win/tofu/modules/base/` の `cc_pages` タスクをルート `\`・`cc-pages-serve-<USER_SID>`・`logon_and_interval` (1 分)・`IgnoreNew`・`PT0S`・`Hidden = true`・`Priority = 5`・バッテリー駆動時も起動/継続に揃えました。

## 2.6.0 — 2026-12-28

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です (#687・#697)。
  - `dotfiles.mq.worker` (Nix) と `[mq.worker]` (Windows) をホストの値に書くのは、この版が入ってからにします (前の版の runner は知らないキーで止まり、前の版の Nix は option が無いので評価で止まります) (#687)。
  - 共通の指示と hook (`public-vocab-guard`) の新しい文は、反映した後に起動し直した会話から効きます (#697)。
  - #695 は CI 設定とテスト・文書のみの変更のため、各ホストでの追加の反映作業は不要です。
- **手元の `~/.config/pjp/mq.toml` (Windows は `%USERPROFILE%\.config\pjp\mq.toml`) で、`cli` を書かずに `model` (`"default"` のほか) だけを書いているホスト**では、反映後に同じ表へ `cli` を追記してください (`migrations/20261228-pjp-mq-worker-model-with-cli.md`、`confirm`、`phase: post-apply`) (#687)。
  - `model = "default"` や既定テンプレートのままのホストは対象外です。確認は `pjp mq doctor <owner/repo>` で行えます。

**変わったこと**

- **`pjp mq` の release 専用ワーカーの CLI・model・effort をホスト別に決め、未指定ならログイン済みの agent を順に探すようにしました (#687)。**
  - ホストだけの値 `~/.config/pjp/mq.host.toml` (`cli`・`model`・`effort` の 3 つとも必須) を、共通の `~/.config/pjp/mq.toml` より先に読むようにしました。Nix は `dotfiles.mq.worker`、Windows はホストの値の `[mq.worker]` に書き、配布 (`bootstrap-mq-config.sh`・runner の手順 `mq-config`) が作成・削除 (配ったもののみ) を扱います。
  - `cli` と `model` を組で扱うようにし、決まった `cli` と同じ `cli` を書いた所の `model` のみを使います (`cli` の無い表の `model` は `"default"` のほかは使いません)。使わなかった値は理由を付けて `pjp mq doctor` に出力します (`migrations/20261228-pjp-mq-worker-model-with-cli.md`)。
  - `cli` がどこにも書かれていないホストでは、ワーカーを起こすマシンで `claude` → `agy` → `codex` の順に入っていてログイン済み (印の有る無しのみ確認) の最初の 1 つを使います。起動後にログイン切れが分かった場合は端末を片付けて次の CLI で起こし直します (占有札を維持し、日次の起動回数は増やしません。`cli` を指定したホストでは別 CLI へ移りません)。
  - 使える CLI が無いときや、版上げ PR 作成前にワーカー端末が終わっていたときは、期限まで待たずに理由と手順を添えて元の会話へ返します。あわせて `pjp mq doctor` に「ホスト別の設定」と「使える CLI」の行を追加しました。
- **重い自動テストは手元で全体を流さず CI に任せる決まりに文書と案内文を統一しました (#697)。**
  - `nix/files/agents/INSTRUCTIONS.md`: 独立した節「重いテストは CI に任せる」へ改め、手元で流す範囲と push 前の語彙・秘密の確かめ (CI に任せない) を明記しました。
  - `nix/files/claude/skills/pjp-hc-child/references/common.md`・`.claude/skills/pjp-dotfiles-ref-review/SKILL.md`・`nix/README.md`・`win/README.md` および `public-vocab-guard` の停止文 (`nix/files/claude/hooks/public-vocab-guard.sh`・`win/runner/src/hooks/guard/vocab.rs`・`nix/tests/public-vocab-guard.test.sh`) を同じ方針に揃えました (文面のみの変更で、hook が止める条件は不変)。
- **Nix CI に Magic Nix Cache v15 を導入し、`checks.x86_64-linux` を 4 シャードへ動的並列分割しました (#695)。**
  - `.github/workflows/nix.yml`: `DeterminateSystems/magic-nix-cache-action` (`v15`) を commit SHA でピン留めし (`use-flakehub: false`)、`check` (4 シャード) と `closure-scan` に追加しました。
  - `.github/scripts/nix-check-shard.sh` と `nix/tests/nix-check-shard.test.sh` を追加し、`checks.x86_64-linux` の全属性を `home-state`・`pkgs`・`scripts-1`・`scripts-2` の 4 シャードへ動的分割して並列実行します (`nix flake check ./nix` と `./nix/scripts/verify.sh` の互換は維持)。
  - `.github/scripts/nix-ci-plan.sh`・`nix/tests/nix-ci-plan.test.sh`・`nix/README.md` を新 6 CheckRun 名と `LINT.IfChange` / `ThenChange` に同期しました。

## 2.5.1 — 2026-12-28

**反映のときにすること**

- 反映は、Windows で `dotfiles --self-update apply --steps link-picker` (`dotfiles --self-update apply` でも同じ) です (#694)。
  - `link-picker.exe` が動いていて入れ替えられないときは、開いている窓を閉じてから `Install-LinkPicker` を打ち直してください。システムトレイに常駐させている (設定 `tray` が `on`。既定は `off`) ときは、先にトレイのアイコンの右クリックメニューで終了してください (次のサインインでまた立ち上がります)。
  - Linux・WSL・macOS での反映は不要です。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **Windows の `link-picker` の固定版を `0.1.3` から `0.1.5` へ更新しました (#694)。**
  - `win/pins.json`: `tools.link-picker.releases` に `0.1.5` の `msi`・`zip`・`exe` の SHA-256 と MSI の `product_code` を追加し、`version` を `0.1.5` に更新しました (既存の `0.1.0`・`0.1.2`・`0.1.3` の行は維持。`0.1.4` は固定版にしたことが無いため追加なし)。
  - `win/link-picker/Install-LinkPicker.Tests.ps1`: `0.1.5` のテストケースを追加し、`-Version` の既定値の期待を `0.1.5` に更新しました (UTF-8 BOM 維持)。
  - `win/README.md`: `link-picker` の節の固定版の表記を `0.1.5` に更新しました。
  - `link-picker` 側 (`0.1.4`・`0.1.5`) では、ブラウザを選ぶ窓が「開く」ボタンの上にマウスカーソルが来る位置に出る変更 (画面の左や上の端ではカーソルをボタンへ移動。設定 `open-button-at-cursor` を `off` にすると従来の出方に戻る) と、倍率の違う画面の境目で窓の大きさがずれる不具合などの修正・README 更新が入っています。入れ方に関わる変更はありません (`Install-LinkPicker.ps1` と runner の手順は変更なし)。

## 2.5.0 — 2026-12-28

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です (#692)。
  - Linux・WSL・macOS: ふつうの反映だけで、追加の手順はありません。
  - Windows: `group = "almost"` で、ホストの値の `[tools]` に `windowsPjpd` を書いていない PC は、手順 `pjpd` が on になり、pJPD が入ります (入っていなければ per-user の MSI で入り UAC は出ません。入っていれば固定した版・導入方式・`.json` ディスパッチャのずれを揃えます)。
    - 入れないなら、反映の前に `[tools]` に `windowsPjpd = false` を書いてください。ホスト別の `main.tf` の `pilot_steps` に `pjpd` がある PC では、OpenTofu が受け持つため `main.tf` の `tools` に `windowsPjpd = false` を書いてください (MSI の pJPD がすでに入っている場合は、入れ直さずに `origin = adopted` で管理下へ入ります)。
    - 既定では `.json` を見分けて開くディスパッチャも登録します。要らなければ `[pjpd]` に `jsonDispatcher = false` (`main.tf` では `pjpd_json_dispatcher = false`) を書いてください。
    - 入れ替えが要るときに pJPD の窓が開いていると、何も変えずに止まって知らせます。窓を閉じてから流し直してください。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **Windows の pJPD (`windowsPjpd`) を設定グループ `almost` でも既定で on にしました (#692)。**
  - `nix/lib/groups.nix` の `windowsPjpd` から `allOnly = true` を外し、`minimum` = off・`almost` = on (旧: off)・`all` = on にしました (`all` だけの道具は `windowsClaudeDesktop` と `windowsCuaDriver` の 2 つになります。ほかの道具の既定と Linux の道具の既定は変わりません)。
  - 生成物の `win/runner/groups.json` (差は `almost` の `windowsPjpd` が `false` → `true` になった 1 つだけ) と `nix/groups.md` を出し直しました。
  - `almost` を「`all` だけの Windows 道具を除いたもの」と書いている箇所 (`nix/README.md`・`win/README.md`・`nix/home/options.nix`・`nix/lib/group-examples.nix`・`nix/lib/host-summary/default.nix`・`win/manifest.toml`・skill `pjp-dotfiles-register-win-host`) を `windowsClaudeDesktop`・`windowsCuaDriver` の 2 つに揃え、`win/README.md` と `win/manifest.toml` にある pJPD の既定の説明も合わせました。
  - `nix/tests/groups.nix`・`nix/tests/host-summary.nix`・`win/runner/src/host.rs`・`win/runner/src/steps/ps1.rs` の期待値を新しい既定に合わせ、OpenTofu の `win/tofu/modules/base/tests/base.tftest.hcl` には `almost` で `ask-reason`・`link-picker`・`pjpd` が既定で on になり `cua-driver` は off のままであることを検証する `run` を追加しました。

## 2.4.0 — 2026-12-28

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です (#689)。
  - Linux・WSL・macOS: ふつうの反映だけで、追加の手順はありません。
  - Windows: `group = "almost"` で、ホストの値の `[tools]` に `windowsClaudeDesktop` を書いていない PC は、手順 `claude-desktop` が off になります (すでに入っている Claude Desktop と winget の pin は消えず、版・システムトレイ・スタートアップ時に実行の見張りだけ行わなくなります)。
    - `almost` のまま runner に Claude Desktop を入れさせる・見張らせるなら、`[tools]` に `windowsClaudeDesktop = true` を書いてください。
    - 入っている Claude Desktop も消すなら、Claude を終えてから (`☰ > File > Exit`)、PowerShell で `winget pin remove --id Anthropic.Claude --exact` の後に `winget uninstall --id Anthropic.Claude --exact` を実行してください。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **Windows の Claude Desktop (`windowsClaudeDesktop`) を設定グループ `all` だけの既定 (`allOnly = true`) にし、`almost` では既定で off にしました (#689)。**
  - `nix/lib/groups.nix` の `windowsClaudeDesktop` に `allOnly = true` を付け、`minimum` = off・`almost` = off (旧: on)・`all` = on にしました (`windowsCuaDriver`・`windowsPjpd` と同じ扱い。ほかの道具の既定と Linux の道具の既定は変わりません)。
  - 生成物の `win/runner/groups.json` (差は `almost` の `windowsClaudeDesktop` が `true` → `false` になった 1 つだけ) と `nix/groups.md` を出し直しました。
  - `almost` を「`all` だけの Windows 道具を除いたもの」と書いている箇所 (`nix/README.md`・`win/README.md`・`nix/home/options.nix`・`nix/lib/group-examples.nix`・`nix/lib/host-summary/default.nix`・`win/manifest.toml`・`win/claude-desktop/Install-ClaudeDesktop.ps1`・skill `pjp-dotfiles-register-win-host`) を `windowsClaudeDesktop`・`windowsCuaDriver`・`windowsPjpd` の 3 つに揃えました (`windowsPjpd` が抜けていた箇所も修正)。
  - `nix/tests/groups.nix`・`nix/tests/host-summary.nix`・`win/runner/src/host.rs` の期待値を新しい既定に合わせました。

## 2.3.0 — 2026-12-28

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
  - Linux・WSL・macOS では、`pjp-tools` (`pjp-mq`・`pjp-hc-child` クレートを利用する `pjp-child` / `pjp-mark` / `pjp-pack`) と `nix/scripts/check-{herdr-app,codex,claude-code,gcloud,winget}-version.sh`・`nix/scripts/windows-pin-updates.sh` が更新されます (#680・#686)。
  - Windows では、`pjp-tools` (`pjp-mq.exe`・`pjp-child.exe`・`pjp-mark.exe`・`pjp-pack.exe`) と `win/herdr-app/Install-HerdrApp.ps1` (注釈と案内の文のみ) が更新されます (#680・#686)。
- `.pjp/mq.toml` の `advisory_checks` の削除は `main` 反映時点で自動適用されます (#686)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **版を見張る 5 つの workflow (`herdr-app-installers`・`codex-version`・`claude-code-version`・`gcloud-version`・`winget-versions`) を、PR での固定した版の照合だけにしました (#686)。**
  - `nix/scripts/check-{herdr-app,codex,claude-code,gcloud,winget}-version.sh` に、固定した版だけを照合する引数 `--pinned-only` を追加しました。新しい版は問い合わせず、新しい版が存在しても失敗しません (終了コード: `0` = 一致、`1` = 不一致または取得元に無い版、`2` = 確かめられなかった)。引数なしの動きと `--json` 出力は従来どおりです。
  - 5 つの workflow から `schedule` を外し、どの起動 (`pull_request` / `workflow_dispatch`) でも `--pinned-only` で実行するよう変更しました。job 名「固定した版と新しい版」を「固定した版の照合」へ変更し、PR の `paths` を照合結果に影響するファイルだけに絞りました (`herdr-app-installers` は `win/herdr-app/**` を外したため、mod だけの変更では走りません)。
  - 新しい版だけでは落ちなくなったため、`.pjp/mq.toml` の `advisory_checks` を空にし、照合失敗時は merge を止める構成へ変更しました。`nix/pkgs/pjp-tools/crates/pjp-mq/src/model.rs` の試験と `.github/workflows/pjp-tools.yml` の `paths` も合わせて更新しました。
  - `nix/scripts/windows-pin-updates.sh --candidates` で固定した版が一覧に無いときの案内を、対象の `check-*-version.sh --pinned-only` コマンドへ変更しました。
  - あわせて `win/README.md`・`nix/README.md`・`.claude/skills/pjp-dotfiles-deps/`・`win/herdr-app/Install-HerdrApp.ps1`・`win/herdr-app/upstream-installers.txt`・`nix/scripts/check-herdr-app-installers.sh`・各 `skipped-versions` ファイルの注釈と手順を更新しました (herdr-app を上げる手順に公式 `install.ps1` の変更確認を追記)。

- **`pjp mq` の Orca 端末への push 通知を、事前状態チェック + `orca terminal send` へ切り替えました (#680)。**
  - `nix/pkgs/pjp-tools/crates/pjp-mq/src/execute.rs` の `deliver()` / `push_orca()` から `orca orchestration send --type notification` を廃止し、`ORCA_TERMINAL_HANDLE` を持たない hc 常駐 (`pjp mq work`) からも直接配送できる `orca terminal send` へ切り替えました。
  - 事前状態チェック (`orca_terminal_of`) を追加し、`orca terminal show` で接続・書き込み可否・孤立・終了状態を確認、`orca worktree ps` で `working` / `blocked` / `waiting` (および `agentWait` あり) の間は `MID_TURN_SECS` (120 秒) まで送信を見送り、チケット ID 不一致や裸のシェルへの誤送信を拒否します。
  - 複数行になり得る通知本文を改行 ` / ` で 1 行に畳んで制御文字を除いたうえで `orca terminal send --terminal <handle> --text <text> --enter --wait-submit 5 --json` で配送し、`agent_prompt_blocked` や `accepted: false` による拒否時は確認画面を壊さず `AckState::Failed` (未読維持・番の通知は `drop_turn` で占有札解放) として扱います。
  - `nix/pkgs/pjp-tools/crates/pjp-hc-child/src/orca.rs` の `Orca::try_json` が `ok: true` かつ `result.send.accepted: false` (終了コード 1) の拒否理由 (`refusedReason`) をエラーへ含めるよう修正しました。
  - あわせて `nix/pkgs/pjp-tools/crates/pjp-mq/src/testutil.rs`・`src/execute/tests.rs` (Windows で `orca.exe` を識別するテストフィルタ修正を含む)・`nix/pkgs/pjp-tools/crates/pjp-hc-child/src/orca/tests.rs`・`nix/README.md` を更新しました。

## 2.2.0 — 2026-12-27

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
  - Windows では、`herdr-app` の mod (`pjp-attention-tray`・`pjp-sidebar-tabs`) と OpenTofu Go Provider (`terraform-provider-windotfiles.exe`) が更新されます (#682・#684)。
  - Linux・WSL・macOS 向けの変更はありません (#682・#684 は Windows 側の変更のみ)。
- Windows で `tofu-provider` と `tofu` だけ先に反映する場合は、`dotfiles apply --steps tofu-provider,tofu` を実行してください (`win-tofu-provider-<key12>` Pre-release 公開前・オフライン時はローカルの `CGO_ENABLED=0 go build` へフォールバックし、`.terraform.lock.hcl` とキャッシュが自動整合更新されます) (#682)。
- 反映後、Windows では `herdr-app check $env:USERPROFILE\.config\herdr-app\mods\pjp-attention-tray | Out-String` と `herdr-app check $env:USERPROFILE\.config\herdr-app\mods\pjp-sidebar-tabs | Out-String` でエラーが無いことを確認してください (#684)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **herdr-app の全サイドバー共通「要判断」トレイ (`pjp-attention-tray`・`pjp-sidebar-tabs`) を MQ 要判断 / 会話の要判断の 2 ブロック独立スクロールに分離し、起動中のドラッグによるトレイ高さ・占有率変更に対応しました (#684)。**
  - `win/herdr-app/mods/pjp-attention-tray/attention.js`・`win/herdr-app/mods/pjp-sidebar-tabs/attention.js` で各項目に `isMq` / `group` を付与し、`partitionAttention()` で上段「MQ 要判断」(`pjp.role=mq-worker` 端末から出た全種別、他端末の `pjp.mq state="action"`、`pjp mq status --json` 由来の repo 異常 `mq-repo`) と下段「会話の要判断」(通常会話の `asking` / `error` / `blocked`) に分離しました。
  - `win/herdr-app/mods/pjp-attention-tray/main.js` で 2 つの独立した `ScrollHandle` (`scrollMq`・`scrollOther`) を用いて個別スクロール可能にし、両方 0 件時は `layout.hide` (0px 非表示)、片方のみ 1 件以上時は該当ブロックだけを表示します (単一ブロック上限 184px、2 ブロック同時表示時は上限 282px)。rail 幅 (160px 未満) では高さ 36px の `!N` コンパクトバッジを維持し、ホバーツールチップを MQ → 会話の順にグループ化、クリック時は MQ 項目があればその最優先項目へ優先ジャンプします。
  - トレイ上端ハンドル (`attention-top-handle`) の上下ドラッグで全体高さを変更して `shared("pjp.attention.height")` へ永続化し、`pjp-sidebar-tabs` の `trayLayoutPlan` が手動高さを尊重する順序で協調することで自動高さ引き戻し競合を防ぎます (0 件非表示と rail 36px は常に優先、ダブルクリックで自動高さへ復帰)。
  - 2 ブロック同時表示時の境界ハンドル (`attention-split-handle`) の上下ドラッグで MQ / 会話の占有率を変更して `shared("pjp.attention.mqRatio")` へ永続化します (両ブロックとも最低 1 行分をクランプ保証、ダブルクリックで既定比率へ復帰)。`on_window_mouse_move` / `on_window_mouse_up` / `on_size_change` は `settings()?.zoom || 1` で論理 px へ補正し、ウィンドウ外でのボタン離上も `pressed_button !== "left"` で安全に終了します。
  - あわせて `win/herdr-app/pjp-attention-tray.test.mjs` と `win/README.md` を更新しました。

- **Windows の OpenTofu Go Provider (`win/tofu/provider`) で `winget.exe` 実行を直列化し、読み取り専用の `winget list` に一時エラーのリトライを追加しました (#682)。**
  - `win/tofu/provider/internal/backend/winget.go` の `ExecWingetClient` で `wingetMaxConcurrency` を `3` から `1` に下げ、同一プロセス内から複数の `winget.exe` (`list` / `install` / `uninstall`) を並列起動しないようにしてローカル SQLite / COM 競合による `0x8A150001` を防ぎます。
  - 読み取り専用の `winget list` (`FindInstalled`) に、`0x8A150001` (`-1978335231`: `APPINSTALLER_CLI_ERROR_INTERNAL_ERROR`) と `0x8A15007E` (`-1978335106`: `APPINSTALLER_CLI_ERROR_SQLITE_CONNECTION_TERMINATED`) に対するコンテキストキャンセル対応の限定バックオフ付きリトライ (最大 3 回、250ms / 750ms / 1500ms、テスト向けに待機関数注入 `WithSleep` を用意) を追加しました。
  - `0x8A150014` (`-1978335212`: `APPINSTALLER_CLI_ERROR_NO_APPLICATIONS_FOUND`) はリトライせず即座に未導入扱いとし、非空エラー出力を伴う非ゼロ終了が未導入として誤判定されないよう修正しました。`acquireSem` / `releaseSem` も `defer` で確実に解放する形に整理しています。
  - `win/tofu/provider/internal/backend/backend_test.go` に直列化・リトライ・上限超過・キャッシュ非汚染・即時未導入・非一時エラー即時失敗・`context` キャンセルの単体テストを追加しました。

## 2.1.0 — 2026-12-27

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
  - Linux・WSL・macOS では、`pjp-tools` (`pjp-mq`・`pjp-hc-child`)・`nix/scripts/bootstrap-{mq-config,agy-settings,codex-config,herdr-app}.sh`・新規手順 `nix/scripts/bootstrap-claude-mq-trust.sh` (`order: 60`) が更新されます (#677・#679・#681)。
  - Windows では、`dotfiles-win.exe` (`mq-config`・`agy-settings`・`codex-config`・新規手順 `claude-mq-trust`・`herdr-app` の `sidebar-attention` レイアウト移行)・`pjp-tools` (`pjp-mq.exe`・`pjp-hc-child.exe`)・`herdr-app` の mod (`pjp-attention-tray` 追加・`pjp-sidebar-tabs`・`pjp-mq-sidebar`) が更新されます (#677・#679・#681)。
- 反映後、Windows では `herdr-app status | Out-String` と `herdr-app check $env:USERPROFILE\.config\herdr-app\mods\pjp-attention-tray | Out-String` でエラーが無いことを確認してください (#679)。
- `.pjp/mq.toml` の `daily_limit = 10` は `main` 反映時点で自動適用されます (#681)。Windows での `pjp mq` バイナリ変更は `pjp-tools` Release 公開後の `dotfiles --self-update apply` で反映されます (#681)。
- 追加の手動 migration 手順 (`migrations/*.md`) はありません。

**変わったこと**

- **`pjp mq` の release 専用ワーカー起動ディレクトリの事前作成と 3 CLI (`agy`・`codex`・`claude`) の事前 trust 追記に対応しました (#677)。**
  - 既定 `~/.local/state/pjp/mq/worker` (`XDG_STATE_HOME` が絶対パスなら `<XDG_STATE_HOME>/pjp/mq/worker`、空・相対パスなら既定へフォールバック) を Windows (`win/runner/src/steps/mq_config.rs`) と Linux (`nix/scripts/bootstrap-mq-config.sh`) の双方で冪等に事前作成するようにしました (非ディレクトリ衝突時は壊さず失敗/`warn`)。
  - Antigravity (`agy`): `win/runner/src/steps/agy_settings.rs` と `nix/scripts/bootstrap-agy-settings.sh` で `~/.gemini/antigravity-cli/settings.json` の `trustedWorkspaces` 末尾へ専用ディレクトリを未登録時のみ追記します (既存キー・順序・Linux の `0600` 維持)。
  - Codex CLI (`codex`): `win/runner/src/steps/codex_config.rs` と `nix/scripts/bootstrap-codex-config.sh` で `~/.codex/config.toml` に `[projects."<path>"]` と `trust_level = "trusted"` を部分管理で追記します (TOML 基本文字列ヘッダのアンエスケープ・CRLF/LF 保持・再パース検証)。
  - Claude Code (`claude`): Windows に新規手順 `claude-mq-trust` (`win/runner/src/steps/claude_mq_trust.rs`、`order: 60`、`Gate::Tool("windowsClaudeCode")`)、Linux に新規スクリプト `nix/scripts/bootstrap-claude-mq-trust.sh` (`order: 60`、`tool: claude`) を追加しました。既存の通常ファイル (`~/.claude.json` および `~/.claude-<名前>/.claude.json`) のみ `projects["<path>"].hasTrustDialogAccepted = true` (Windows は `/` 区切り) を原子的置換と並行書き込みリトライ 3 回で追記し、未作成・symlink・破損 JSON は壊さずスキップします。
  - あわせて `win/runner/src/ojson.rs` (`OValue::get_mut`)・単体テスト・`nix/flake.nix` (`bootstrap-claude-mq-trust-test`)・`win/README.md`・`nix/README.md` を更新しました。

- **全サイドバー共通「要判断」トレイ (`pjp-attention-tray`) と release 専用ワーカーの `pjp.asking` 印付けを追加しました (#679)。**
  - `win/herdr-app/mods/pjp-attention-tray/` を追加し、`layout:pjp-main` の `sidebar-lists` 直下・`sidebar-footer` 直上に `sidebar-attention` ブロック (初期 `hidden: true`) を配置しました。
  - `pjp.asking` が付いた生きている端末・`error` / `blocked` なエージェント端末・`pjp.mq` 要対応・`mq-worker` 滞留フォールバック (45 秒以上) を優先度順に統合表示し、1 クリックで対象端末または `MQ` タブへジャンプします。常時マウントの `pjp-sidebar-tabs` が件数変化に応じて表示/非表示・高さを制御し、`pjp.mq.snapshot` を `pjp-mq-sidebar` と共有して `mq-worker` 行に `pjp.asking` 要旨と `❓ 判断待ち` バッジを表示します。
  - `nix/pkgs/pjp-tools/crates/pjp-mq/src/release_worker.rs` の `build_prompt` に、人の判断を求めて停止する直前に `pjp mark asking` を実行し、再開時に `pjp mark answered` で解除する手順を追加しました。
  - `win/runner/src/steps/herdr_app_pjp_spaces.rs` と `nix/scripts/bootstrap-herdr-app.sh` に `sidebar-attention` 挿入・移行・検証ロジックを同期実装し、`win/tofu/modules/base/tests/base.tftest.hcl` (mod 数 6 → 7)・`.github/workflows/pjp-spaces.yml`・`nix/home/options.nix`・`nix/README.md`・`win/README.md`・各テストを更新しました。

- **`pjp mq` の `dotfiles` 向け `daily_limit` を `10` に引き上げ、`pjp mq resume` での日次カウンタリセットと使用回数の可視化を追加しました (#681)。**
  - `.pjp/mq.toml` の `[release.worker].daily_limit` を `3` から `10` に引き上げました (`nix/pkgs/pjp-tools/crates/pjp-mq/assets/mq.toml` と `DEFAULT_WORKER_DAILY_LIMIT` の既定値 `3` は維持)。
  - `CircuitState::reset_worker_daily` を追加し、`pjp mq resume [<R> | --all]` 実行時に `worker_daily` をクリア (当日カウント `0` へリセット) するようにしました。当日 (JST) で 1 回以上リセットした場合は監査ログ (`detail.worker_daily_reset`) と標準出力に記録・表示し、`view.json` を即時更新します。
  - `WorkerDailyView` (`{date, count, limit}`) を `view.json` (`schema = 1` 後方互換拡張) と `pjp mq status --json` へ追加し、`pjp mq status` (通常・`--compact`・`--json`)・`pjp mq doctor <R>`・`pjp-hc-child/src/push/mq.rs` (`pjp-hub-panel` の `resume` アクションボタン)・上限到達時の `escalated` メッセージで本日の起動回数 `N/M` と解除手順 (`pjp mq resume <R>`) を表示するよう改善しました。
  - あわせて `cli.rs` のヘルプ・`assets/mq.toml`・`nix/README.md`・単体および結合テストを更新しました。

## 2.0.0 — 2026-12-27

**反映のときにすること**

- **破壊的変更 (MAJOR)**: Windows のホスト定義 (`dotfiles-private` の `win/hosts/*.toml` または手元の `%USERPROFILE%\.config\dotfiles\host.toml`) に `windowsNodejs = true` / `false` を書いている場合は削除してください (`windowsNodejs` スイッチ廃止に伴い、未知キーで runner が停止します) (#672)。
- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
  - Linux・WSL・macOS では、`pjp-tools` (`pjp-hub`・`pjp-mq`・`pjp-hc-child`)・`setup.sh` (`--self-update` の `origin/dist/ready` 追従)・`nix/scripts/bootstrap-herdr-app.sh`・公開 skill (`pjp-hc-hub`) が更新されます (#647・#663・#664・#668・#675・#676)。
  - Windows では、`dotfiles-win.exe` (手順 `nodejs` 廃止・`mise-tools` の `node@26.15.1` 導入と PATH 優先通知・第 2 段フォールバック key 不一致修正・4 タブ `layout:pjp-main` 構成)・`pjp-tools` (`pjp-hub.exe`・`pjp-mq.exe`・`pjp-hc-child.exe`)・`herdr-app` の mod (`pjp-mq-sidebar` 追加・`pjp-sidebar-tabs` 4 タブ化・`ConvTree` 改名)・`link-picker` (`0.1.3`) が更新されます (#647・#664・#668・#672・#674・#675・#676)。
- **winget で `OpenJS.NodeJS.LTS` が導入済み (`C:\Program Files\nodejs\node.exe` が存在する) Windows ホスト**では、通常 apply 完了後にデスクトップ端末 (UAC 確認を押せる PowerShell) で旧 winget 版を外し、端末・ランチャーを開き直して `where.exe node` (`%LOCALAPPDATA%\mise\shims\node.exe`) と `node -v` (`v26.15.1`) を確認してください (`migrations/20261227-win-nodejs-to-mise.md`、`manual`、`phase: post-apply`) (#672)。
  ```powershell
  winget uninstall --id OpenJS.NodeJS.LTS --exact
  ```
- **Windows の `link-picker` 更新**: 既定の `dotfiles --self-update apply` に含まれます (`--steps link-picker` で絞ることもできます)。`link-picker.exe` が起動中で入れ替えられない場合は、開いている窓を閉じてから `Install-LinkPicker` を再実行してください (#674)。
- **`hc` バックエンドで `pjp mq` の `[release.worker] enabled = true` を使うホスト**: `~/.config/pjp/mq.toml` の `[release.worker]` (`cli`・`model`) または `~/.config/pjp/hub.toml` の `[child]` (`default_cli`) / `[child.<cli>]` (`model`) を設定してください (CLI 側の既定モデルを使う場合は `model = "default"` を明示します。未指定のままだと自動起動せず `escalated` で返ります) (#668)。稼働中の `pjp mq work` 常駐はバイナリ更新を検知して自発終了し、次回依頼時に新版で起動します。
- 反映後、Windows では `herdr-app status | Out-String` で layout・mod エラーが無いことと、`pjp mq doctor <owner/repo>` で `release 専用ワーカー` の解決済み `dir` が表示されることを確認してください (#676)。
- **`dist/ready` 自動前進の初回有効化 (repo 管理者向け)**: merge 後、`gh workflow run dist-ready.yml -R pollenjp/dotfiles -f dry_run=true` で候補を確認してから `-f dry_run=false` で初回の `dist/ready` ブランチを作成し、各 PC で `--self-update --dry-run` を確認したうえで `gh variable set DIST_READY_PUBLISH --body true -R pollenjp/dotfiles` を設定します (#647)。
- `.pjp/mq.toml` の `[release.worker]`・`[mirror]` 有効化と `.github/workflows/nix.yml` の CI 分離は `main` 反映時点で自動適用されます (#663・#667)。

**壊れた互換性 (BREAKING CHANGES)**

- **Windows ホスト定義スキーマから道具スイッチ `windowsNodejs` を廃止しました (#672)。** `nix/lib/groups.nix`・`win/runner/groups.json`・`win/runner/src/host.rs` から `windowsNodejs` と winget 手順 `nodejs` (`OpenJS.NodeJS.LTS`)、および `windowsAgy` の `windowsNodejs` 依存を削除しました (旧名エイリアスなし)。既存の `host.toml` に `windowsNodejs` を残したまま `dotfiles check` / `dotfiles apply` を実行すると未知キーエラーで停止します。

**変わったこと**

- **Windows の Node.js を winget から `mise` (`win/mise/dotfiles-tools.toml`) へ移行しました (#672)。**
  - `win/mise/dotfiles-tools.toml` に `node = "26.15.1"` を追加し、`minimum` を含む全グループで runner 手順 `mise-tools` により UAC なし・版固定・9 日猶予 (`minimum_release_age = "9d"`) 付きで常時導入されるようにしました (`windowsAgy` の `runnerRequires` は `windowsChrome` のみになります)。
  - `win/runner/src/steps/mise_tools.rs` に、PATH 上で mise の `shims` / `installs` 以外の実行ファイルが優先されているときの移行通知 (`※`、終了コードには影響しない) を追加し、`node`・`go`・`bottom` (`btm`) 等の旧版乗っ取りを検知して案内します。
  - 手動アンインストール手順として `migrations/20261227-win-nodejs-to-mise.md` (`phase: post-apply`、`mode: manual`、`os: [windows]`) を追加しました。あわせて `nix/groups.md`・`nix/lib/host-summary/default.nix`・`win/README.md`・`win/manifest.toml`・`win/templates/host.minimum.toml`・`.claude/skills/pjp-dotfiles-deps/SKILL.md` と関連テストを更新しました。
- **バイナリ公開済みポインタ `dist/ready` の運用と、第 2 段フォールバック時の key 不一致修正を追加しました (#647)。**
  - `.github/scripts/tree-key.sh` に `--rev <rev>` を追加し、`.github/scripts/dist-ready.sh` と `.github/workflows/dist-ready.yml` (`DIST_READY_PUBLISH == 'true'` で自動前進ゲート、`concurrency` 直列化) を新設しました。全必須バイナリと自前 Go Provider (`win-tofu-provider-<key12>`) の公開完了を確認した最新 commit へ `dist/ready` を fast-forward 更新します。
  - `win/powershell/Invoke-DotfilesSelfUpdate.ps1` と `nix/scripts/setup.sh` で、`dotfiles` 本体が `main` のときの `--self-update` 既定追従先を `origin/dist/ready` に統一しました (`--main` オプションで `origin/main` 先端も追従可能、`dist/ready` 不在時は自動フォールバック、ローカル先行時は正常通過)。
  - `win/powershell/Invoke-DotfilesRunner.ps1` と `win/runner/src/steps/release_bin.rs` で、第 1 段不在により第 2 段 (`v<VERSION>`) へフォールバックした際の `key` 不一致を改ざん停止ではなく「第 1 段未公開・CI ビルド中」として扱うよう修正しました (不整合キャッシュは削除し、自動モードで `cargo` があればフォールバック。第 1 段不一致や `.sha256` 不一致は従来どおり厳格停止を維持)。
  - `nix/tests/dist-ready.test.sh`・`nix/tests/setup-self-update-dist-ready.test.sh` と関連テスト・文書 (`win/README.md`・`nix/README.md`) を追加・更新しました (設計は dotfiles-private の `docs/adr/188_dist_ready_pointer_and_fallback_key_mismatch_20261226T115410JST/README.md`)。
- **Antigravity CLI (`agy`) 向け `dotfiles-compact-guard` に行内反復検知・ターン間ループ 2 段階介入・hc 子異常停止時の親ハブ通知を追加しました (#664)。**
  - `nix/pkgs/pjp-tools/crates/pjp-hc-hub/src/compact_guard/` で、1 行内の反復崩壊検知 (`RepetitionKind::Inline`、6-gram ハッシュ固定配列・256 KiB 上限・行末途中切れ対応) と、直近最大 16 件の `PLANNER_RESPONSE` を用いたターン間ループ検知 (同一ツール 5 連続・2 ステップ周期 4 周期・応答本文 3-gram Jaccard `>= 0.75` 4 連続) および 2 段階介入 (Stage 1: `injectSteps` 強制注入、Stage 2: さらに 3 ステップ継続で `terminate` 停止) を実装しました。
  - 非ハブかつ `HC_TERMINAL_ID` 非空の端末で強化 A 反復崩壊または強化 B Stage 2 停止を検知した際、重複抑止を経て切り離し裏プロセス `pjp hub compact-guard notify-parent --terminal <ID> --reason <要約>` を起動し、親ハブが `live` かつエージェント稼働中であることを確認したうえで `hc send` を 1 回送信します (`Stop` 自動 `/compact` はハブ限定のまま維持)。
  - `cli.rs` の USAGE・引数パース・テストおよび `nix/README.md`・`win/README.md` を更新しました。
- **`pjp mq` の `[release.worker]`・`[mirror]` 有効化、`hub.toml` 連携、`status` リッチ化、ワーカー起動ディレクトリ分離を行いました (#667・#668・#675・#676)。**
  - `.pjp/mq.toml` で `[release.worker]` (`enabled = true`、`daily_limit = 3`、`effort = "high"`) と `[mirror]` (`enabled = true`、`label_prefix = "pjp-mq:"`、`allowed_actors = []`) を有効化しました (#667)。
  - `pjp-hc-child` の `hub.toml` `[child]` ルール型・関数を公開し、`pjp-mq` の `[release.worker]` に `model` (`"default"` 特殊値許可) と 5 段階 `effort` (`Low < Medium < High < Xhigh < Max`、`hub.toml` の上限キャップ・丸め適用) を追加しました。CLI 未指定・model 未指定・`hub.toml` 構文エラー時は占有札と日次上限を消費せず `escalated` で返します (`pjp mq doctor <repo>` の表示・テンプレート・`nix/README.md` を更新) (#668)。
  - `view.json` (`schema = 1` 後方互換) を拡張し (`CheckSummaryView`・`LeaseActivityView`・`MergeView.title`/`checks`・`ReleaseView.require_prs`)、`pjp mq status` をリッチ表示化 (`--compact`・`--all`・`--json` 拡張、TTY かつ `NO_COLOR` 未設定時のみ着色) しました (#675)。
  - `hc` バックエンドの release 専用ワーカー (`pjp.role=mq-worker`) の既定起動ディレクトリを `<XDG_STATE_HOME>/pjp/mq/worker` (既定 `~/.local/state/pjp/mq/worker`) に分離し、手元 `~/.config/pjp/mq.toml` の `[release.worker].dir` で上書き可能にしました (repo 側 `.pjp/mq.toml` での指定や不正パスはエラーで拒否)。`pjp mq doctor <repo>` に解決済みディレクトリと由来を表示します (#676)。
- **herdr-app に MQ 専用サイドバータブ (`pjp-mq-sidebar`) を追加して 4 タブ化し、「会話の木」を `ConvTree` へ改名しました (#676)。**
  - `win/herdr-app/mods/pjp-mq-sidebar/` を追加し、`pjp-sidebar-tabs` を 4 タブ (`convo` → `mq` → `spaces` → `agents`、rail 幅調整・赤バッジ表示) に更新しました。`pjp-convo-tree` では `pjp.role=mq-worker` 専用 space を「その他」一覧とチケット ID 寄せから除外しています。
  - `win/runner/src/steps/herdr_app_pjp_spaces.rs` と `nix/scripts/bootstrap-herdr-app.sh` の `layout:pjp-main` を 4 タブ同期構成とし (既定 `active` は `convo` 維持)、表示名・文書を `ConvTree` に統一しました (mod 識別子・child id・`localStorage` キーは互換維持)。関連テスト・`.github/workflows/pjp-spaces.yml` を更新・追加しました。
- **`.github/workflows/nix.yml` の軽量 PR ゲートと `main` 事後チェックを分離・並列化し、`pjp-hc-hub` に監視ルールを追加しました (#663)。**
  - 実行計画ジョブ `plan` (`.github/scripts/nix-ci-plan.sh`) と `nix/tests/nix-ci-plan.test.sh` を追加し、通常 PR では軽量ゲート (`lint`・`win-ps-tests`・`lock-age`・`head-diff`) のみを並列実行するようにしました。重い 3 ジョブ (`eval-all-systems`・`check`・`closure-scan`) は `push` (`main`)・`workflow_dispatch`・`ci:full` ラベル・`nix/flake.lock` 変更時に実行し、版上げ 3 ファイルのみの `push` で `before` の重い 3 ジョブが成功している場合は省略します (`check` から `--no-eval-cache` 撤去、`win-ps-tests` と `eval-all-systems` を独立並列化)。
  - `nix/files/claude/skills/pjp-hc-hub/` (`SKILL.md`・`references/panel-steps.md`) に、事後チェック分離 repo での merge 後 `main` CI 監視・包含 run 確認・失敗時対応・子片付けタイミングのルールを追記し、関連文書を更新しました。
- **Windows の `link-picker` 固定版を `0.1.2` から `0.1.3` へ更新しました (#674)。**
  - `win/pins.json`・`win/link-picker/Install-LinkPicker.Tests.ps1` (UTF-8 BOM 維持)・`win/README.md` を更新しました (`0.1.0`・`0.1.2` のエントリは既存版識別のために維持)。

## 1.33.0 — 2026-12-27

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
- Linux・WSL・macOS と Windows の双方で、`pjp-tools` (`pjp-hub` / `pjp-hub.exe`) が更新されます (#670)。追加の手動手順はありません。

**変わったこと**

- **切り離した会話 (handoff) の起動を待ち、フォルダの信頼確認だけを 1 回自動承認する `pjp hub handoff-wait` を追加しました (#670)。**
  - `nix/pkgs/pjp-tools/crates/pjp-hc-hub` に `pjp hub handoff-wait --dir <worktree> --cli claude|agy|codex [--timeout 30] [--json]` を追加し、`nix/pkgs/pjp-tools/crates/pjp-core/src/hub_config.rs` に各 CLI が hc に名乗るエージェント名を返す `HubCli::app` を追加しました。
  - 設定ファイル (`trustedWorkspaces` 等) は書き換えず、`hc read` で画面末尾の選択肢・問い・カーソルとエージェントの待機状態がすべて一致して確認できたときだけ `hc keys` でフォルダの信頼確認を 1 回だけ承認します (Claude Code の初期選択 `No, exit` では `down` でカーソルが Yes に移ったことを画面で確認してから Enter を送信)。ログイン・hook の見直し・道具の許可・bypass permissions の注意書きや読み切れない画面には答えず `other_prompt` を返し、結果 (`ready`・`other_prompt`・`timeout`・`exited`) を終了コード 0 (`hc` 未検出・失敗は 1、引数誤りは 2) で返します。
  - 3 つの CLI の画面見本・改変テスト・結合テスト、および `nix/README.md`・`nix/pkgs/pjp-tools/README.md` の説明を追加しました (設計は dotfiles-private の `docs/adr/194_hub_handoff_wait_20261227T082140JST/README.md`)。

## 1.32.0 — 2026-12-27

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
- Linux・WSL・macOS では、`pjp-tools` (`pjp-hc-child`・`pjp-hc-hub`)・`public-vocab-guard.sh`・共通指示 (`INSTRUCTIONS.md`)・公開 skill (`pjp-hc-child`・`pjp-orca-hub`・`pjp-secrets`・`pjp-public-vocab-check`) が更新されます (#659・#661)。
- Windows では、`dotfiles-win.exe` (`public-vocab-guard` Rust 実装)・`pjp-tools` (`pjp-hc-child`・`pjp-hc-hub` 等)・手順 `orca-hub`・公開 skill (`claude-files`・`agy-files`・`codex-files`) が更新されます (#659・#661)。
- **Orca のハブ `~/o` がある Linux・WSL・macOS ホスト**では、反映後に `pjp hub init --flavor orca` を実行して Antigravity・Codex CLI 向けの `Stop` hook 等を取り込んでください (`migrations/20261226-orca-hub-stop-hooks.md`、`auto`。Windows は手順 `orca-hub` が自動適用します) (#659)。Antigravity に追加された hook は、反映後に新しく切る Orca ハブの worktree から有効になります (#659)。
- **Orca のハブ `~/o` (Windows は `%USERPROFILE%\o`) で Codex CLI を使うホスト (Linux・WSL・macOS・Windows 共通)** では、反映後に Orca ハブの会話で `codex` を起動し、`/hooks` を開いて `~/o/.codex/hooks.json` の `UserPromptSubmit` (`pjp mark hook prompt`) と `Stop` (`pjp mark hook stop`) を 1 回信頼 (trust) してください (`migrations/20261226-orca-hub-codex-trust.md`、`manual`) (#659)。
- `pjp child new`・`pjp child restart` に `--chrome`・`--no-chrome` を渡している手順があれば外してください (引数が廃止されエラーで止まります) (#659)。
- `public-vocab-guard` の新しい案内文は反映直後から効き、共通指示 (`INSTRUCTIONS.md`) の変更は反映後に始めた会話から有効になります (#661)。

**変わったこと**

- **Orca のハブの panel (cc-pages) と子の起動 (`pjp child new`) を Antigravity (`agy`)・Codex CLI に対応させ、`pjp child` の `--chrome`・`--no-chrome` 引数を廃止しました (#659)。**
  - `pjp mark panel`・`pjp hub panel push` の session id を `--session` → `CLAUDE_CODE_SESSION_ID` → `CODEX_THREAD_ID` → 正本パスの `brain/<会話の id>/scratch/` → `ANTIGRAVITY_CONVERSATION_ID` → (`ORCA_TERMINAL_HANDLE` / `ORCA_WORKTREE_ID` 由来の鍵、Orca のみ) の順で解決し、使用可能文字を cc-pages に合わせて英数字と `-` のみに統一しました。`pjp mark hook stop` の Orca 経路が 3 つの CLI の入力を読んで panel を出し直し (`agy` へ `{"decision":"allow"}`、Codex CLI へ `{}`、subagent・中断・エラー時は抑止)、hc の会話でも `agy`・Codex CLI のターン終了時に cc-pages panel を出し直します。あわせて Orca ハブ雛形 (`.agents/hooks.json`・`.codex/hooks.json`) に `Stop` hook を追加し、既存ハブ向けの migration 2 件 (`migrations/20261226-orca-hub-stop-hooks.md`・`migrations/20261226-orca-hub-codex-trust.md`) を追加しました。
  - Orca の `pjp child new` で `--cli claude|agy|codex` に対応し (省略時は `hub.toml` の `[child].default_cli` → 自端末の agent)、選んだ CLI の `[child.<cli>]` から model・effort の既定と上限を引くようにしました (Orca CLI の制限に合わせて `agy` の `xhigh` は `-xhigh` 末尾の model との組のみ通し、それ以外は `high` へ丸めて `note:` を出力)。起動時の CLI・model・effort と理由を出力・`--dry-run`・控え TSV に残し、`pjp child ls` にも CLI を表示します。
  - `pjp child new`・`pjp child restart` から `--chrome`・`--no-chrome` を削除し (Claude の子は従来どおり Claude in Chrome 無効で起動、控え TSV の `chrome` 列は後方互換のため空位置を保持)、Orca の `pjp child new` では `--repo` を必須にしました。あわせて `pjp-hc-child`・`pjp-orca-hub`・`pjp-secrets` の skill 文書と `nix/README.md`・`win/README.md` を `pjp-browser-playwright-cli` と `agy` の `/browser` を使う形へ改めました (設計は dotfiles-private の `docs/superpowers/specs/2026-12-26-orca-multi-agent-design.md`)。

- **`public-vocab-guard` による public 語彙の 2 段目検査を、ユーザー確認を挟まず既定で実行する案内へ変更しました (#661)。**
  - bash 版 (`nix/files/claude/hooks/public-vocab-guard.sh`) と Windows Rust 版 (`win/runner/src/hooks/guard/vocab.rs`) の双方で、印の無い push・PR 等を止めた際に返す文を「検査するかユーザーに聞く」から「聞かずに `pjp-public-vocab-check` の手順で検査し、問題が無ければ印を付けて再実行する (`PJP_PUBLIC_VOCAB=skip` はユーザー明示時のみ)」へ変更しました。
  - 印を付けられない操作 (repo の public 化・テンプレートからの public repo 作成) は確認を求める文に、glob・変数指定の asset や読めない印ファイルは事前修正を促す文に、公開範囲を引けない行き先は public とみなして検査する文にそれぞれ分け、bash 版も印ファイルを必要なときだけ読むよう Rust 版に揃えました (1 段目の禁止語一致時の文・CLI の出力と印形式・`skip`・`allow` の挙動は維持)。あわせて共通指示 (`nix/files/agents/INSTRUCTIONS.md`)・`pjp-public-vocab-check` skill・`pjp-hc-child/references/common.md`・`nix/README.md` を整合させ、`nix/tests/public-vocab-guard.test.sh` で bash 版と Rust 版のブロック文全文一致を検証するようにしました (設計は dotfiles-private の `docs/adr/192_public_vocab_check_by_default_20261226T204602JST/README.md`)。

## 1.31.0 — 2026-12-27

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
- Linux・WSL・macOS では、`pjp-tools` (`pjp-hub`・`pjp-child`)・公開 skill (`pjp-hc-hub`)・3 エージェント (`agy`・Claude Code・Codex CLI) のグローバル `Stop` hook (`child-watch`) が更新・登録されます (#646・#649)。
- Windows では、`dotfiles-win.exe` (手順 `mupdf` 追加・`pjp-tools` gate 拡張・3 エージェントのグローバル `Stop` hook 登録)・`pjp-tools` (`pjp-hub.exe`・`pjp-child.exe` 等)・手順 `mise-tools` (Go `1.27.5`) が更新されます (#646・#649・#665)。
- **Codex CLI を使っているホスト (Linux・WSL・macOS・Windows 共通)** では、反映後に Codex CLI で `/hooks` を開き、追加された `Stop` hook (`pjp hub child-watch stop --agent codex`) を信頼 (trust) してください (#649)。
- Windows で `windowsMupdf` が on のホスト (グループ `almost`・`all` の既定) には、手順 `mupdf` により MuPDF (`mutool.exe` `1.28.5`) が `%LOCALAPPDATA%\Programs\mupdf` へ入ります (UAC 不要・`--steps files,mupdf,mise-tools` で絞れます)。グループ `minimum` のホストで MuPDF を入れる場合はホストの値の `[tools]` に `windowsMupdf = true` を足してから反映してください (#665)。
- `pjp child rm-worktree` の既存の Quick Commands 設定の変更は不要です (#646)。

**変わったこと**

- **`~/h` ハブ向けの 3 エージェント (`agy`・Claude Code・Codex CLI) 対応の子完了通知監視 `pjp hub child-watch` を追加しました (#649)。**
  - `nix/pkgs/pjp-tools/crates/pjp-hc-hub` に `pjp hub child-watch stop|watch` を追加しました。`stop` サブコマンド (`[--agent agy|claude|codex]`) は各エージェントの `Stop` hook から同期実行され、常に終了コード 0 (fail-open。`agy` は `{"decision":"allow"}`、`claude` / `codex` は空 stdout) を返します。`HC_TERMINAL_ID` 未設定の非 herdr 会話ではファイル I/O・サブプロセス起動なしで即終了し、`~/h` 系ハブで未片付けの `live` な子がいるときだけハブ端末ごとのロックで重複排除した切り離し裏監視 (`pjp-hub child-watch watch`) を起動します。
  - `watch` サブコマンドはハブホスト側から控え TSV と各子の `hc get` 状態を定期ポーリング (既定 20 秒間隔・上限 4 時間、環境変数・CLI オプションで上書き可) し、子の完了・停止遷移を検知するとハブ端末が idle かつ空プロンプトになるのを待ってローカル `hc send` で通知します。通知済み状態を原子的保存して二重通知を防ぎ (子が再び `working` に戻ると解除)、`live` 子 0 件・全子通知済みかつ稼働子なし・ハブ消滅・タイムアウト上限で自動終了します。あわせて `compact_guard::dispatch` に送信後の入力欄残存確認ヘルパ `prompt_holds_text` と Codex CLI の空プロンプトプレースホルダ・フッター判定を追加しました。
  - 3 エージェントのグローバル設定 (`agy`: `~/.gemini/config/hooks.json` の `dotfiles-child-watch`、Claude Code: `~/.claude/settings.json` の `hooks.Stop`、Codex CLI: `~/.codex/hooks.json` の `hooks.Stop`) へ `child-watch` (`Stop`・timeout 10) を統一登録し (Linux `bootstrap-*-hooks.sh` / Windows `win/runner/src/steps/*_hooks.rs`)、Windows `win/runner/src/steps/pjp_tools.rs` の gate に `windowsClaudeCode`・`windowsCodex` を追加して 3 エージェントのいずれかが有効なホストへ `pjp-hub.exe` が配置されるようにしました。あわせて `agent-parity-matrix.toml`・`nix/README.md`・`win/README.md`・`pjp-hc-hub/references/hub-setup.md` と単体・結合テストを更新しました (設計は dotfiles-private の `docs/superpowers/specs/2026-12-26-agy-hub-child-watch-design.md`・`docs/adr/189_agy_hub_child_watch_20261226T132002JST/README.md`)。

- **Windows 向け MuPDF (`mutool.exe` `1.28.5`) の配布手順を追加し、Windows の mise グローバル Go 固定版を `1.27.5` に更新しました (#665)。**
  - `win/pins.json` に `mupdf` (`1.28.5`、`mupdf-1.28.5-windows.zip` の SHA-256 固定) を登録し、`win/mupdf/Install-MuPDF.ps1`・`Install-MuPDF.Tests.ps1` (`curl.exe` で取得・SHA-256 検証・Path Traversal / シンボリックリンク検査・`%LOCALAPPDATA%\Programs\mupdf` 展開・ユーザー PATH 追加、UAC 不要、Windows PowerShell 5.1 / PowerShell 7 両対応)、`win/manifest.toml` 配布定義、`win/powershell/dotfiles.ps1` の `Install-MuPDF` 関数、設定スイッチ `windowsMupdf` (`almost`・`all` 既定 on、`minimum` 既定 off) と Windows runner 手順 `mupdf` (order 97・`Policy::Sync`・`uac: false`) を追加しました。あわせて `nix/lib/groups.nix`・`win/runner/groups.json`・`nix/groups.md`・`win/README.md`・`.claude/skills/pjp-dotfiles-deps/` とテストを更新しました。
  - `win/mise/dotfiles-tools.toml` の `go` 固定版を `1.27.4` から `1.27.5` へ更新しました。

- **Windows の `pjp child rm-worktree` で PowerShell 7 (`pwsh.exe`) の `exit` が失敗し main 側端末が閉じずに残る不具合を修正しました (#646)。** `nix/pkgs/pjp-tools/crates/pjp-hc-child/src/orca/rm.rs` の `create_args` で Windows (`pwsh.exe`) 向けコマンド文字列を `&& exit` から `; if ($?) { exit }` へ分岐修正し (PowerShell 7 では `&&` の右辺に言語キーワード `exit` を直接置くとエラーになるため。non-Windows は従来の `&& exit` を維持)、`src/orca/tests.rs` の単体テストと `win/README.md` の手順表記を更新しました。

## 1.30.0 — 2026-12-27

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
- Linux・WSL・macOS では、`pjp-tools` (`pjp-mq`・`pjp-hc-child`) と公開 skill (`pjp-hc-child`) が更新されます (#658・#660)。稼働中の `pjp mq work` 常駐はバイナリ更新を検知して自発終了し、次回依頼時に新しい版で起動します (#658)。
- Windows では、`pjp-tools` (`pjp-mq.exe`・`pjp-hc-child` 等) と公開 skill (`pjp-hc-child`) が更新されます (#658・#660)。
- `pjp mq` の `[merge].allowed_pr_authors`・`[release].allowed_pr_authors` は省略時無制限 (`schema = 1` 後方互換) のため既存設定のまま動作しますが、同一 repo 必須 (`isCrossRepository == false`) と bot release PR の `bot_pr_authors` 必須化は常時有効になります。許可リストで PR 作成者を制限する場合は、repo の `.pjp/mq.toml` または `~/.config/pjp/mq.toml` に設定を追加してください (#658)。

**変わったこと**

- **`pjp mq` に外部 fork PR 遮断 (`isCrossRepository == false` 必須化) と PR 作成者許可リスト (`allowed_pr_authors`) を追加しました (#658)。**
  - 常時有効な fail-closed 防御として、`observe.rs` の GraphQL クエリ (`open`・`recentMerged`・`PR_FRAGMENT`) に `isCrossRepository` と `author` (`__typename`・`login`) を追加し、`is_cross_repository != Some(false)`（外部 fork PR または観測不能時）を版上げ PR・bot release PR・`recent_merged` 候補として認識しないようにしました。あわせて `is_bot_release_pr` / `is_merged_bot_release_pr` を `bot_pr_authors` 一致必須 (`bot_pr_labels` も非空なら両方一致、手元の積集合縮小で空になった場合は全拒否) へ安全化しました。
  - `model.rs` の `[merge]`・`[release]` に `allowed_pr_authors: Option<Vec<String>>` (`schema = 1` 後方互換・省略時無制限・`[]` で全員拒否・ASCII 小文字正規化と重複排除、`[bot]` 付き可、空白・制御文字等の不正値はパースエラー) を追加し、`[[defaults]]` の広域 (`owner/*`)・完全一致 (`owner/repo`) および Stage 2 / Stage 3 の `tighten` (無制限 → 許可リスト採用、許可リスト同士は積集合縮小・追加無視を `unused_notes` へ記録) に対応しました。`decide.rs` / `observe.rs` では制限時に許可外・作成者不明の PR を版上げ PR・bot release PR から除外し、`[merge]` では `mode = "mechanical"` を `escalated` へ、`mode = "shadow"` を手確認つきの `merge-turn` へ落とします。
  - `cli.rs` の `pjp mq doctor <repo>` に `PR 作成者の制限` 表示と項目由来・厳格化明細を追加し、`assets/mq.toml`・`assets/user-mq.toml`・`nix/README.md`・単体および結合テストを更新しました。

- **`pjp-hc-child` に子の確認画面で出る `mise` trust プロンプトの検知・専用ヒントと事前審査・自動承認ルールを追加しました (#660)。** `nix/pkgs/pjp-tools/crates/pjp-hc-child/src/child/new.rs` の `confirm()` で起動待ち後の画面 (末尾 30 行) から `mise` trust 確認プロンプト (長いパスでの行折り返しを含む) を検知した際に、初期選択 `No` への注意・事前審査・`All` 承認・エスカレーションの専用ヒントを出すようにしました。あわせて公開 skill `nix/files/claude/skills/pjp-hc-child/references/common.md`・`references/delegate.md` に `mise trust --show` と関連設定ファイル全件閲覧による事前審査・安全確認時の `All` 承認・判断不能時のエスカレーション手順を追記し、`src/child/tests.rs` に検知・行折り返し・通常確認画面との見分け・`finished` 時抑止の単体テストを追加しました。

## 1.29.0 — 2026-12-26

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
- Linux・WSL・macOS では、`pjp-tools` (`pjp-hc-child`・`pjp-hc-hub`・`pjp-mq`)・公開 skill (`pjp-hc-child`・`pjp-orca-hub`)・`bootstrap-child-rules`・新規の `bootstrap-mq-config` が更新されます (#650・#652・#654・#656)。稼働中の `pjp mq work` 常駐はバイナリ更新を検知して自発終了し、次回依頼時に新しい版で起動します (#652・#654・#656)。
- Windows では、`dotfiles-win.exe` (手順 `mq-config` 追加)・`pjp-tools` (`pjp-hc-child`・`pjp-hc-hub`・`pjp-mq` 等)・手順 `child-rules` / `orca-hub`・公開 skill が更新されます (#650・#652・#654・#656)。Orca ハブ `~/o` に新しい雛形が反映され、以降に切る worktree から `pjp mark hook prompt` が有効になります (#652)。
- ローカルで `~/.config/pjp/child-rules.md` を手動編集している PC では、反映時の `pjp child rules sync` が衝突 (終了コード 3) として差分を出すため、表示された `--force` または `--accept-local` で取り込んでください (#650)。
- `~/.config/pjp/mq.toml` は、`dotfiles-private` に `pjp/mq.toml` があるホストでは symlink で張られ (手書き変更がある場合は警告し `--force` で `.dotfiles-bak-<日時>` に退避)、非 private ホストでは未配置時のみ既定テンプレート (`assets/user-mq.toml`) が初期配置されます (#656)。

**変わったこと**

- **`pjp-hc-child` の子の運用ルール既定 (`child-rules.md`) を 4 段階性能レベル × CLI 別 `(model, effort)` 対応表へ刷新し、`agy` の `max` 丸め先を `xhigh` に修正しました (#650)。** `nix/pkgs/pjp-tools/crates/pjp-hc-child/assets/child-rules.md` の冒頭と `## CLI` に「子は既定で親と同じ CLI で立て、effort の名前や上限の違いを理由にハブが勝手に別 CLI へ切り替えない」最優先原則を明記し、CLI 非依存の 4 段階性能レベル (`L1 (light)`・`L2 (standard)` (既定)・`L3 (deep)`・`L4 (top)`) の作業分類表と CLI 別 (`claude` / `agy` / `codex`) の `(model, effort)` 対応表へ刷新しました。あわせて `pjp-hc-child` の `agy_effort` の `--effort max` 丸め先を `high` → `xhigh` へ修正し、`HUB_TOML_TEMPLATE` (`[child.agy].max_effort = "xhigh"`・`[child.codex].default_effort = "medium"`)・`USAGE`・テスト・公開 skill (`pjp-hc-child`・`pjp-orca-hub`)・`nix/README.md`・`.claude/skills/pjp-agent-models-check/SKILL.md` を整合しました (設計は dotfiles-private の `docs/adr/190_child_rules_4tier_agy_xhigh_20261226T134645JST/README.md`)。

- **`pjp mq` に `.pjp/mq.toml` 未配置 repo 向けの global `[[defaults]]` と `~/.config/pjp/mq.toml` 配布を追加しました (#656)。** `observe.rs` で既存単一 GraphQL クエリに `visibility`・`isFork` を追加して `.pjp/mq.toml` の有無を `RepoConfigSource::{Absent, Present, InvalidObject}` に分離し、`model.rs` で `schema = 1` 後方互換の `[[defaults]]` (`owner/*` 広域ルールと `owner/repo` 完全一致ルールの 2 種類限定、`name`・`exclude`・`visibility`・`include_forks` フィルタ、安全上限、`release.worker.enabled = true` と `mirror.*` の禁止) と 3 段階解決 (`[[defaults]]` → トップレベル `tighten` → `[repos."..."]` `tighten`)、`submit` 既定 TTL 算出、`pjp mq doctor <repo>` の項目由来表示を実装しました。あわせて手元設定テンプレート `assets/user-mq.toml` と配布ステップ (Linux `nix/scripts/bootstrap-mq-config.sh`・Windows `win/runner/src/steps/mq_config.rs` の手順 `mq-config`)・テスト・README を追加しました (設計は dotfiles-private の `docs/superpowers/specs/2026-12-26-pjp-mq-global-defaults-design.md`・`docs/adr/191_pjp_mq_global_defaults_20261226T174246JST/README.md`)。

- **`pjp mq` の Orca 対応 (識別・通知配送・未読 hook・cc-pages panel 表示・Orca 可視 worktree ワーカー起動) を追加しました (#652・#654)。**
  - 基盤・通知・安全ガード (#652): `ORCA_WORKTREE_ID` / `ORCA_TERMINAL_HANDLE` による `orca:<machine>/<handle>` 宛先識別と `orca worktree current --json` からのチケット抽出、`parentWorktreeId` あり子 worktree の承認依頼拒否、`pjp.mq` ラベル同期からの Orca 除外、`orca orchestration send` による通知配送 (失敗時は `mqbox` 回収と占有札解放)、Orca ハブ雛形 (`.claude/settings.json`・`.agents/hooks.json`・`.codex/hooks.json`) への `pjp mark hook prompt` 登録と Orca 環境での未読差し込みを追加しました。
  - cc-pages panel と release ワーカー (#654): `pjp-hc-child` の `push/mq.rs`・`orca/panel.rs` で cc-pages 互換の `type: "markdown"` (`id: "mq-auto"`) キュー状態節を自動注入できるようにし、`[release.worker]` に `backend` (`"auto"` 既定・`"hc"`・`"orca"`) を追加して Orca 由来では `orca worktree create` による独立した可視 worktree ワーカーを起動できるようにしました (日次上限・遮断器・write-ahead 占有札・非注入プロンプト等の安全弁は共通維持)。

## 1.28.0 — 2026-12-26

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
- 反映が完走すると、各マシンの `~/.local/state/dotfiles/applied.json` (Windows は `%USERPROFILE%\.local\state\dotfiles\applied.json`) が自動作成・更新され、以後の `/pjp-dotfiles-apply-all`・`/pjp-dotfiles-apply-single` で差分・migration 管理が有効になります (#645)。
- Linux・WSL・macOS では、`setup.sh` (`--self-update-only` 追加)・`pjp-mq` (`pjp-tools`)・`pjp-dotfiles-apply-all` / `pjp-dotfiles-apply-single` の skill が更新されます (#645・#655)。稼働中の `pjp mq work` 常駐はバイナリ更新を検知して自発終了し、次回依頼時に新しい版で起動します (#655)。
- Windows では、`dotfiles-win.exe` (`applied.json` 記録対応) と `pjp-tools` (`pjp-mq.exe` 等) が更新されます (#645・#655)。

**変わったこと**

- **dotfiles アップグレード時の migration 自動化基盤と各マシンの適用済み状態記録を追加しました (#645)。** アップグレード時に追加作業・手動手順が要る変更を `migrations/<YYYYMMDD>-<slug>.md` に構造化記録し、各マシンの適用済み状態 (`~/.local/state/dotfiles/applied.json`、Windows は `%USERPROFILE%\.local\state\dotfiles\applied.json`) と `CHANGELOG.md` の差分を照合しながら `/pjp-dotfiles-apply-all`・`/pjp-dotfiles-apply-single` が 4 段階フロー (`--self-update-only` → `pre-apply` → 通常 apply (`--no-self-update`) → `post-apply`) で適用と migration を行う基盤を導入しました (設計は dotfiles-private の `docs/superpowers/specs/2026-12-26-dotfiles-upgrade-migrations-design.md`・`docs/adr/187_dotfiles_upgrade_migrations_20261226T105500JST/README.md`)。
  - `migrations/README.md` に命名規則・YAML frontmatter スキーマ (`id`・`title`・`os`・`phase`・`mode`・`blocking`・`introduced_in`・`condition`)・自律度 (`auto` / `confirm` / `manual`)・版番号の基準と版を切る手順を集約し、`AGENTS.md`・`CHANGELOG.md` 冒頭を更新しました。
  - Linux・WSL・macOS (`nix/scripts/setup.sh`) に `--self-update-only` と全完走時の `applied.json` 原子的更新 (`nix/tests/setup-applied-state.test.sh` 追加) を、Windows (`win/runner/src/applied_state.rs` 等) に全手順完走時の `applied.json` 原子的更新を追加しました。
  - 標準ライブラリのみの純 Go CLI `tools/dotfiles-migrations` (`lint`・`plan`・`mark`。未作成マシン向けの初回ベースライン保護と基準不明時の `auto` → 実効 `confirm` 格上げ対応) を実装し、`.github/scripts/release-notes.sh`・`.github/workflows/nix.yml`・`.github/workflows/go.yml`・`nix/tests/semver-release.test.sh` に検証を連動しました。
  - `pjp-dotfiles-apply-all` (`detached-apply.sh`・`target.sh` の `--no-self-update` と `references/migrations.md` 追加)・`pjp-dotfiles-apply-single`・`nix/README.md`・`win/README.md` を更新しました。

- **`pjp mq` のファイル名ベースの版上げ PR 判定を全ファイル一致へ修正しました (#655)。** `nix/pkgs/pjp-tools/crates/pjp-mq/src/observe.rs` の `Observation::is_bump_pr_fields` に `files_truncated: bool` を追加し、`release/*`・`chore/release-*` 以外のブランチでは `files.iter().any(...)` ではなく `!files_truncated && !files.is_empty() && files.iter().all(...)` で判定するようにしました。`CHANGELOG.md` と通常コードを両方含む機能 PR を版上げ PR と誤認して機械 merge が止まる、あるいは `release` が想定外ファイル変更として `escalated` になる不具合を防ぎつつ、`release/*`・`chore/release-*` ブランチは従来どおり後段の安全検査で想定外ファイル混在・`files_truncated` を検知して `escalated` に落とせるよう維持しています。あわせて `observe.rs`・`execute.rs`・`decide.rs`・`model.rs`・`assets/mq.toml`・`nix/README.md` の記述とユニットテストを更新しました。

## 1.27.0 — 2026-12-26

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
- Linux・WSL・macOS では、`nix/lib/host-summary` (`[tailscale] unattended` の既定値表示) が更新されます (#642)。`.pjp/mq.toml` は `main` 取り込み後から `pjp mq` が自動で読み込みます (#648)。
- Windows では、`dotfiles-win.exe` と `%USERPROFILE%\.config\powershell\pins.json`・`WinPins.ps1` および更新済みの `Install-*.ps1` が配布されます (固定版・SHA-256 の値自体は変わらないため既存ツールの再インストールは起きません) (#640)。また全グループで手順 `mise-tools` により `bottom` (`btm`) `0.15.0` が入ります (新しく開いた端末で `btm --version` が `bottom 0.15.0` を返します。絞る場合は `dotfiles --self-update apply --steps files,mise-tools`) (#644)。
- **Windows で `[tools] windowsTailscale = true` かつ `[tailscale] unattended` 未指定のホスト**では、反映の初回に手順 `tailscale-unattended` が `HKLM\SOFTWARE\Policies\Tailscale\UnattendedMode = always` を書くため、デスクトップ端末で UAC の確認が 1 回出ます (管理者でない SSH セッションでは書かずに ※ で案内されます)。無人運転にしたくないホストは `[tailscale] unattended = false` を明示してから `dotfiles apply` を実行してください (既存ホストの明示的な `unattended = true` を整理する場合は、対象ホストの runner を新版へ更新した後に行ってください) (#642)。
- Windows の OpenTofu 層を使うホストでは、手順 `tofu-provider` が `win-tofu-provider-<key12>` Pre-release から Go Provider (`terraform-provider-windotfiles.exe`) を優先取得・配置し (Go 未導入のホストでも利用可能、取得不可時はローカル `go build` へフォールバック)、実機 E2E の不具合 4 件を修正した Go Provider と runner が反映されます (#639・#651)。既存の `host.toml` のみのホストでは OpenTofu 層は待機し、新規移管の 19 手順 (計 40 手順) も `pilot_steps` によるオプトインのため既存運用には影響しません (#643)。

**変わったこと**

- **Windows の固定版・SHA-256 の正本を `win/pins.json` (`schema_version: 1`) に統一しました (#640)。** 非 bootstrap かつ Nix と共有しない 26 ツール (winget 系 15・release 系 11) の固定版・`package_id`・SHA-256 を `win/pins.json` へ集約し (`win/cc-pages/release.json` は統合削除)、PowerShell 共通補助 `win/pins/WinPins.ps1` (`%USERPROFILE%\.config\powershell\` へ配布) を新設して対象 25 本の `Install-*.ps1` を参照に切り替えました (`Install-Bootstrap.ps1` と Linux 共有の `nix/pkgs/*/releases.json` は据え置き)。あわせて OpenTofu `win/tofu/modules/base/locals.tf` の `regex()` 抽出を `jsondecode` へ置換し、`.github/workflows/win-tofu.yml`・`win/runner/src/pins.rs`・Nix の pin 監視スクリプトと workflow・`win/README.md`・`pjp-dotfiles-deps` を `win/pins.json` 基準に統一しました。

- **Windows OpenTofu の自前 Go Provider (`terraform-provider-windotfiles`) に `key12` Pre-release 配布と優先取得を追加しました (#639)。** `win/tofu/provider/release-key-paths.txt`・`.github/workflows/win-tofu-provider-release.yml`・`.github/scripts/win-tofu-provider-publish.sh` を新設し、VC++ ランタイム DLL 非依存・煙試験・SLSA attestation (`actions/attest`) 付きの `win-tofu-provider-<key12>` Pre-release 公開と、30 日超かつ最新 20 本外の自動 GC を実装しました (`main` push 時の自動公開はリポジトリ変数 `WIN_TOFU_PROVIDER_PUBLISH == 'true'` で制御)。`win/runner/src/steps/tofu_provider.rs` は `DOTFILES_TOFU_PROVIDER_BIN` → `win-tofu-provider-<key12>` Pre-release 優先取得＋SHA-256 検証＋アトミック配置 (SHA-256 不一致時は `go build` へ戻らず停止) → 404 や未 commit 変更時・`DOTFILES_TOFU_PROVIDER_LOCAL_BUILD=1` 指定時のローカル `CGO_ENABLED=0 go build` フォールバックの順に解決するようになり、Go 未導入の `minimum` ホストでも利用可能になりました。

- **OpenTofu `module "base"` (`win/tofu/modules/base/`) に残存 Tier 1・Tier 2 の 19 手順を追加移管し (計 40 手順・全 10 リソース網羅)、実 OpenTofu `v1.13.12` 検証で見つかった 2 件を修正しました (#643)。** JSON 部分マージ (`terminal`・`herdr-app-keys`・`t3-code-settings`・`claude-env`)、自己更新許容 winget (`agy`・`t3-code`・`thorium`・`orca`)、per-user MSI (`ask-reason`・`link-picker`・`pjpd`)、HKCU レジストリ (`alt-tab`・`privacy-user`・`international`)、スケジュールタスク＋Release バイナリ (`cc-pages`)、ツール付属スキル・mod 配布 (`op-reason-skill`・`agy-op-reason-skill`・`codex-op-reason-skill`・`herdr-app-mods`) の 19 手順を `win/pins.json` 参照で追加し、`base.tftest.hcl` を 30 ケースへ拡充・`win/runner` の `SUPPORTED_PILOT_STEPS` と `win/README.md`・`win-tofu.yml` の `paths:` を更新しました。あわせて `main.tf.tmpl` の `module "base"` `source` を相対パス (`compute_module_source`・別ドライブ時は `file:///` フォールバック) にして Windows 絶対パスでの `tofu init` 失敗を修正し、Provider バイナリ更新時の `.terraform.lock.hcl` チェックサム不一致を `lock-sync.json` と `windotfiles` ブロック限定リセットで自動解消するようにしました。

- **Windows 実機 E2E 検証で特定された OpenTofu Go Provider と Windows runner の不具合・性能課題 4 件を修正しました (#651)。** `windotfiles_scheduled_task` は Windows PowerShell 5.1 の stdin パイプ永久ハングを解消するため `-InputFormat None` と環境変数 `DOTFILES_TASK_REQ_JSON` (16 KiB 超は一時ファイル `DOTFILES_TASK_REQ_FILE`) 渡しへ変更し、`windotfiles_msi_package` は Uninstall レジストリ走査を `HKLM`・`WOW6432Node`・現ユーザー SID の `Installer\UserData\<SID>\Products\*\InstallProperties` へ拡張しました。`windotfiles_winget_package` は `--id <packageID> --exact [--source <source>]` の対象限定クエリ化、`(source, package_id)` 単位の `sync.Once` 並列重複排除 (同時実行上限 3) と変更後の対象キャッシュ失効、`check` / `dry-run` 時の `DOTFILES_WINGET_CACHE_FILE` 連携 (`Mode::Apply` では明示除去) により高速化しました。あわせて `opentofu.rs` の `CHECK_SECS` を 60 秒から 120 秒へ引き上げ、`tofu.rs` のタイムアウト診断メッセージに秒数を明示するようにしました。

- **Windows の mise グローバルツールに `bottom` (`btm`) `0.15.0` を追加しました (#644)。** `win/mise/dotfiles-tools.toml` の `[tools]` に 9 日猶予経過済みの最新安定版 `bottom = "0.15.0"` を追加し、`minimum` を含む全グループで手順 `mise-tools` により常時導入されるようにしました。あわせて `win/runner/src/steps/mise_tools.rs` の複数ツール対応テストと `win/README.md`・`win/manifest.toml`・`.claude/skills/pjp-dotfiles-deps/SKILL.md` を更新しました。

- **Windows runner の `[tailscale] unattended` の既定値を `false` (opt-in) から `true` (opt-out) に変更しました (#642)。** `win/runner/src/host.rs`・`steps/ensure.rs` および `nix/lib/host-summary/default.nix`・`nix/tests/host-summary.nix` の既定値を `true` に揃え、`unattended = false` を明示したホストのみ無効化する動作にしました (`win/manifest.toml`・`win/README.md`・`win/tailscale/Set-TailscaleUnattended.ps1` の説明も更新。設計は dotfiles-private の `docs/adr/186_win_tailscale_unattended_default_true_20261226T101421JST/README.md`)。

- **このリポジトリ用の `pjp mq` 設定ファイル `.pjp/mq.toml` を追加しました (#648)。** 機械 merge (`merge.mode = "mechanical"`・外部 7 日版監視 4 件を `advisory_checks` に指定) と版上げ PR 後半機械化 (`release.strategy = "bump-pr"`・`bump_pr_auto_merge = true`・`skip_main_ci_on_same_tree = true`・`release_workflow = "release.yml"`、`[release.worker]` と `[mirror]` は既定 `enabled = false`) を設定しました。あわせて `pjp-mq` に `.pjp/mq.toml` の実ファイル整合テストを追加し、`.github/workflows/pjp-tools.yml` の `paths` を拡張しました。

## 1.26.0 — 2026-12-26

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
- Linux・WSL・macOS では、`pjp-tools` (`pjp-mq`・`pjp-hc-child` 等)・skill 文書・`herdr-app` の mod が更新されます (#634・#636・#637・#638)。稼働中の `pjp mq work` 常駐はバイナリ更新を検知して自発終了し、次回依頼時に新しい版で起動します (#634・#636)。
- Windows では、`dotfiles-win.exe` (`orca-agent-models` 手順追加)・`pjp-tools` (`pjp-mq.exe` 等)・`herdr-app` の mod (`pjp-spaces`・`pjp-convo-tree`・`pjp-hub-panel`) が更新されます (#633・#634・#636・#637・#638)。
- Windows で Orca を使うホスト (`windowsOrca` が on) では、Orca を完全終了 (× で閉じてもタスクトレイに残るため、トレイアイコンからも終了) してから `dotfiles apply --steps orca-agent-models` を実行すると、Orca の起動時デフォルトモデルと effort が `agent-selector` と揃います (Orca 稼働中は書き込まず `[段 2: 画面]` として終了が案内されます) (#633)。
- `pjp mq` の release 専用ワーカー自動起動 (`[release.worker] enabled = true`) と GitHub PR ラベル承認ミラーリング (`[mirror] enabled = true`) はいずれも既定 `false` のオプトインのため、既存ホスト・repo ではそのまま反映しても挙動は変わりません。使う repo のみ既定 branch の `.pjp/mq.toml` に明示設定してください (#636・#638)。

**変わったこと**

- **`pjp mq` に機械 release 実行の 4 戦略と `bump-pr` 後半機械化を追加しました (#634)。** `[release]` に省略可能キー 7 件 (`tag_prefix`・`workflow`・`workflow_ref`・`bot_pr_authors`・`bot_pr_labels`・`skip_main_ci_on_same_tree`・`release_workflow`) を追加し、手元設定 `~/.config/pjp/mq.toml` の厳格化規則 (`tighten`) と `Lease` の `dispatch` フィールド (`schema = 1` 後方互換) を拡張しました。既存 1 回 GraphQL クエリと `confirm()`・`observe_workflow_runs()` を拡張し、純関数 `decide` と `execute` に `strategy = "tag"` (GitHub REST API で annotated tag 作成)・`strategy = "release-pr-bot"` (bot release PR 自動 merge と tag 出現待機)・`strategy = "workflow-dispatch"` (write-ahead lease 記録付き `gh workflow run` 起動)・`strategy = "bump-pr"` 後半機械化 (open な版上げ PR の安全確認・自動 merge・同 tree 時の main CI 省略最適化・annotated tag 作成) を実装しました。初回・major・pre-release・`--max-level` 超過・同名 tag/Release 既存・タグ保護拒否時は `escalated` で安全停止します (設計は dotfiles-private の `docs/superpowers/specs/2026-12-25-pjp-mq-merge-release-orchestration-design.md`・`docs/adr/183_pjp_mq_merge_release_orchestration_20261225T131500JST/README.md`)。

- **`pjp mq` の `strategy = "bump-pr"` 向けに、可視 space 付き release 専用ワーカー自動起動を追加しました (#636)。** `[release.worker]` (`enabled` 既定 `false`・`daily_limit` 既定 `3`・`cli`・`effort` 既定 `"high"`・`machine`) と日次カウンタ (`circuit.json` の `worker_daily`、JST 日付境界)・ワーカー占有札 (`mq-worker:<端末住所>`) を `schema = 1` 後方互換で追加しました。検証済み・構造化済みデータ (`repo`・`default_branch`・対象 PR 番号・`max_level`・基準 `base_tag`・`bump_pr_patterns`) のみを受け取るプロンプト非注入ビルダー (`build_prompt`) と、`herdr-app do space.new` (不在時は space なし `hc run` へフォールバック) による可視 space 付き自動起動・write-ahead 記録と失敗時ロールバックを実装し、版上げ PR 作成後は #634 の後半機械化へ引き継ぐようにしました。

- **`pjp.mq` 端末ラベル連携と `pjp-spaces` / `pjp-convo-tree` / `pjp-hub-panel` のキュー表示・操作を追加しました (#637)。** `pjp-hc-child` に `LABEL_MQ = "pjp.mq"` を定義し、`pjp-mq` が未完了依頼・占有札・未読の要対応イベントを全 repo から集約してコンパクト 1 行 JSON で `hc label` へ同期 (ゼロで解除) するようにし、`pjp-spaces` / `pjp-convo-tree` (`marks.js`) に `🚦` (`waiting`)・`🚀` (`running`)・`⚠️` (`action`) の 2 行目表示とホバー `tip` を追加しました。あわせて `pjp-panel-schema` (`panel.schema.json`) と `win/herdr-app/mods/pjp-hub-panel/` に `type: "mq"` 節を追加し、`pjp hub panel push` で会話に関係する active な repo を `id: "mq-auto"` 節として自動注入、`pjp-hub-panel` 上のカード描画と `send-check` 経由の安全な操作ボタン (`pause` / `resume` / `flush`) を実装しました。

- **`pjp mq` に GitHub PR ラベル承認ミラーリング (`[mirror]`) と必須セキュリティ検証を追加しました (#638)。** トップレベルおよび repo 別の `[mirror]` (`enabled` 既定 `false`・`label_prefix` 既定 `"pjp-mq:"`・`allowed_actors` 既定 `[]`＝省略時は `viewer.login` 本人のみ許可) と手元設定の厳格化規則 (`tighten`) を追加しました。`<prefix>merge` / `<prefix>release-train` / `<prefix>release-now` の付与者 (通常 `User` かつ許可リスト一致)・付与後 push / force push 不在・承認 TTL (`approval_ttl_seconds`) を既存 1 回 GraphQL クエリで検証し、不合格ラベルは無視して `mirror_state.json` で dedup 警告を記録、検証済みラベルのみを合成承認 (`max_level` は安全側の既定 `minor`) として `decide` へ合流します。ローカル承認への自動ラベル付与と `cancel`・`MERGED`・`RELEASED`・`CLOSED`・失効時の冪等な自動削除にも対応しました。

- **Windows の Orca 起動時デフォルトモデルと effort を `agent-selector` と同期する手順 `orca-agent-models` を追加しました (#633)。** `win/runner/src/steps/orca_profile_state/` に、Orca 停止中に `%APPDATA%\orca\profiles\<profile>\profile-state.db` の `settings` 文書を排他・スキーマ検証・バックアップ付きで読み書きする共通基盤を切り出し、`orca-update-delay` も共通基盤利用へ整理しました。新手順 `orca-agent-models` (order 98・`Gate::Tool("windowsOrca")`・`apply_after_steps = &["orca"]`) を追加し、`settings.agentLaunchChoices` の `claude`・`antigravity` (`gemini-4-neon-high` を `model` と `options.effort` へ分解)・`codex` の `model` と `options.effort` のみを `agent-selector` の既定値と揃えます (他エージェント・他オプション・他設定は保持、Orca 稼働中は書き込まず `[段 2: 画面]` 案内)。あわせて `win/README.md`・`.claude/skills/pjp-agent-models-check/SKILL.md`・`nix/files/claude/skills/pjp-dotfiles-gui-setup/SKILL.md` を更新しました (設計は dotfiles-private の `docs/adr/184_win_orca_agent_models_20261226T070015JST/README.md`)。

## 1.25.0 — 2026-12-26

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
- Linux・WSL・macOS では、反映で `curl` `8.24.0` (`CVE-2026-125701` など 18 件の修正)・`openssl` `3.5.10`・`starship` `1.28.1`・`python3` `3.14.11`・`inetutils` `2.8` 等が入ります (#629)。
- Windows では、`dotfiles --self-update apply` で更新された `dotfiles-win.exe` (撤去前提ガード・`dotfiles tofu state list` / `rm`・改善版 `dotfiles import tofu`) が入り (#631)、OpenTofu 層を使うホストでは手順 `tofu-provider` がソースハッシュ更新を検知して自前 Go Provider (`windotfiles`) を自動再ビルドします (#628・#632)。
- 既存の Windows ホストでは `module "base"` の `pilot_steps = []` が既定のため、そのまま反映しても挙動は変わりません (#630)。OpenTofu 層へ段階移行するホストでは、ホスト別 `main.tf` の `module "base"` の `pilot_steps` に移管したい手順 ID を追加してから `dotfiles check` / `dotfiles apply` を実行してください。

**変わったこと**

- **Windows OpenTofu 自前 Go Provider (`win/tofu/provider/`・`windotfiles`) に Phase 2a の 4 リソース (#628) と Phase 3a の 2 機能 (#632) を追加し、計 10 リソース構成へ拡充しました (#628・#632)。** 新規の Go 依存を増やさず純 Go (`CGO_ENABLED=0`) のまま、以下のプリミティブとポリシーを実装・登録し、Backend 抽象化と単体・実機・`TF_ACC=1` 受け入れテストを追加しました (設計は dotfiles-private の `docs/superpowers/specs/2026-12-25-win-tofu-provider-hybrid-design.md`・`docs/adr/180_win_tofu_provider_hybrid_20261225T180627JST/README.md`)。
  - `windotfiles_registry_value` (#628): `HKCU` 配下のレジストリ値 (`REG_SZ` / `REG_EXPAND_SZ` / `REG_DWORD` / `REG_QWORD`) の宣言的管理・既存値保存と元値復元・`origin = "adopted"` 保護・`ModifyPlan` 3-way 衝突ガード (`[DOTFILES_CONFLICT_3WAY]`)。
  - `windotfiles_msi_package` (#628): per-user MSI の SHA-256 検証付きダウンロード (`https://` / `http://` / `file://`)・`msiexec.exe` 引数配列実行・`HKCU\...\Uninstall` 走査による既存検出 (`origin = "adopted"` 保護)。
  - `windotfiles_scheduled_task` (#628): ユーザー権限の Windows Task Scheduler タスク (`logon` / `daily` / `interval`) の宣言的管理・正規化スペック SHA-256 による `adopted` 判定と 3-way 衝突ガード・UTF-8 JSON 標準入力渡しによるコマンドインジェクション防止。
  - `windotfiles_skill_deploy` (#628): `source_dir` 配下の再帰走査 (シンボリックリンク脱出・Path Traversal 拒否、`exclude_patterns` 対応)・ファイル単位 SHA-256 manifest 管理・3-way 衝突停止と `force` 時 `.dotfiles-bak-<timestamp>` 退避バックアップ・管理ファイルと空サブディレクトリのみの安全撤去。
  - `windotfiles_json_merge` (#632): JSON オブジェクトファイル内の管理対象リーフのみを再帰マージ・復元・撤去 (管理外キーを完全保持)、管理対象リーフ単位の 3-way 衝突検知・`force` 時退避バックアップ・決定論的書き出し (2 スペース・末尾 LF・キー昇順・HTML 非エスケープ)。
  - `windotfiles_winget_package` の `version_policy` (#632): 純 Go バージョン比較 (`ParseVersion` / `CompareVersion` / `VersionAtLeast`) に基づく `version_policy` (`"exact"` 既定 / `"at_least"`) を追加し、`"at_least"` 指定時はアプリ自己更新等で `installed_version >= version` の場合にダウングレードを抑止します。

- **OpenTofu `module "base"` (`win/tofu/modules/base/`) で Tier 1・Tier 2 の計 21 手順を段階移管できるようにし、`win/runner` のストランギュラー連携を堅牢化しました (#630)。** `var.pilot_steps` (既定 `[]` の opt-in・`StepInfo::id` と 1:1 対応) で環境変数 (`orca-settings`)・ユーザー PATH (`mise-shims-path`・`orca-cli-path`)・状態/設定ファイル (`pr-assignee`・`claude-tokens`・`github-tokens`・`claude-t3`)・Release バイナリ (`cua-driver`)・版固定 winget CLI (`ntn`・`ghq`・`fzf`・`starship`・`mise`・`glab`・`aws-cli`)・版非固定 winget アプリ (`notion-app`・`discord`・`slack`・`gemini-desktop`・`treesize`・`line`) の 21 手順をサポートし、`win/*/Install-*.ps1` の固定版・SHA-256 を単一情報源として参照します。あわせて `local.supported_pilot_steps`・`check "pilot_steps_known"`・`base.tftest.hcl` (17 テストケース) を追加し、`win/runner` 側では `extract_pilot_steps` を軽量 HCL トークナイザへ置換して未知 ID 時の誤スキップ防止と `Kind::Failed` 停止、2 フェーズ `apply` での `delegated_step_ids` 変更伝播、実行時横断照合テスト、`win/README.md` の対応表を追加しました。

- **OpenTofu ステップに `[段 2: 画面]` 撤去前提ガード機構と `dotfiles tofu state` サブコマンドを追加し、`win-tofu.yml` の発火条件を拡張しました (#631)。** `win/runner/src/steps/tofu.rs` で全モード (`Check` / `DryRun` / `Apply`) の実行前に `tofu plan -out` → `tofu show -json` から純粋な削除 (`actions == ["delete"]` のみ、`replace`・`forget`・data source は除外) を抽出し、`DestroyGuard` trait と `LinkPickerDefaultBrowserGuard` により Link Picker (`LinkPickerURL`) が HTTP/HTTPS 既定ブラウザ (`UserChoice` / `UserChoiceLatest\ProgId`) のままなら `--force` 指定時を含めて `Kind::Manual` でフェイルクローズ停止するようにしました。あわせて補助 CLI に `dotfiles tofu state list` (管理リソースと `origin` 一覧)・`dotfiles tofu state rm <address>…` (実物を残したまま管理外へ切り離し)・`dotfiles import tofu [<resource_address>]` (省略時候補一覧と `for_each` / `count` 対応)・`--repo` 差し込み対応を追加し、`.github/workflows/win-tofu.yml` の `paths:` へ `win/*/Install-*.ps1`・`win/claude-code/t3/**` を追加、`win/README.md` を更新しました。

- **`nix/release-age.nix` の期間付き全体例外で `curl` `8.24.0` 等の脆弱性修正版を取り込み、`nix/vulnxscan-whitelist.csv` を更新しました (#629)。** `exceptions.all` に `2026-12-25T16:01:16+09:00` までの例外を追加して `nix/flake.lock` の `nixpkgs` / `nixpkgs-exceptions` を `nixpkgs-27.05pre1151133.c6886d43ba48` へ更新し、`curl` `8.23.0` の新規 CVE 18 件 (`CVE-2026-125701`・`125700`・`124335`・`124334`・`124332`・`115529`・`115528`・`111954`〜`111950`・`111878`・`111484`〜`111480`) を解消するとともに `openssl` `3.5.10`・`starship` `1.28.1`・`python3` `3.14.11`・`inetutils` `2.8` 等を取り込みました。あわせて `nix/vulnxscan-whitelist.csv` に未到達・未リリース修正の `sqlite` `3.54.1` 9 件 (`CVE-2026-156335`〜`CVE-2026-156327`) と `libxml2` `2.15.4` 1 件 (`CVE-2026-156182`) を閉包到達性の確認結果・削除条件つきで追加し、解消済みの stale 28 件 (`openssl` `3.5.9` 14 件・`unbound` `1.26.2` 11 件・`python3` `3.14.10` 2 件・`inetutils` 1 件) を削除しました。

## 1.24.0 — 2026-12-25

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
- Linux・WSL・macOS では、反映で `git` `2.56.1`・`starship` `1.28.0` などの脆弱性修正版が入り (#624)、`zellij` のパッケージ・設定・シェル関数が外れ (#617)、`pjp-mq` と更新した skill・hook が入ります (#625)。
- Windows では、`starship` が `1.28.1` に揃い (`starship.exe` 使用中で ⚠ になった場合は閉じてから `Install-Starship`) (#624)、`windowsGcloud` が on の PC (グループ `almost`・`all` の既定) に Google Cloud CLI (`gcloud` `596.0.1`) が入ります (落とす zip は約 107 MB。UAC は出ません。`--steps gcloud` で絞れます) (#620・#623)。また `pjp-tools` の更新で `pjp-mq.exe` が入ります (`--steps pjp-tools` で絞れます) (#625)。
- Windows で PowerShell 7 が既に入っているマシンでは、bootstrap の固定版 (`7.6.11.0`) は新規導入時にのみ使われるため、`CVE-2026-142658` 対応として `winget upgrade --id Microsoft.PowerShell` 等で `7.6.11.0` 以上へ更新してください (#624)。
- Windows の OpenTofu + 自前 Go Provider 層 (Phase 1) は、既存の `main.tf` 未配置ホストでは待機となり既存運用に影響しません (#626)。試用するホストでは、反映の後に `dotfiles tofu init` → `dotfiles check` → `dotfiles apply` で有効化できます。

**変わったこと**

- **Windows dotfiles に OpenTofu + 自前 Go Provider + 補助 CLI ハイブリッド構成 (Phase 1) を導入しました (#626)。** ホスト別 `main.tf` から定義を削除して `dotfiles apply` するだけで、OpenTofu のローカル State と依存 DAG に基づき依存の逆順で自動撤去 (uninstall・削除・元値復元) できる基盤を追加しました。OpenTofu `v1.13.12` (公式 SHA-256 固定・UAC なし) を導入する `win/opentofu/Install-OpenTofu.ps1`、純 Go (`CGO_ENABLED=0`) の自前 Provider (`win/tofu/provider/`・`registry.opentofu.org/pollenjp/windotfiles` v0.1.0。所有権保護 `origin = "installed" | "adopted"`・`ModifyPlan` 3-way 衝突ガード・`sync.Once` 共有 `winget list` キャッシュ・5 つの基本プリミティブ `windotfiles_release_binary` / `windotfiles_managed_file` / `windotfiles_env_var` / `windotfiles_user_path` / `windotfiles_winget_package`)、既存の `win/runner/groups.json` を読む共通モジュール (`win/tofu/modules/base/`) と最小構成雛形 (`win/tofu/templates/minimum/main.tf.tmpl`) を追加しました。`win/runner` に order 87 (`opentofu`)・88 (`tofu-provider`)・89 (`tofu`) と、`pilot_steps` 宣言済みの旧手順を自動スキップするストランギュラー統合、`dotfiles tofu init`・`dotfiles import tofu <resource_address>`・`--tofu-dir` を組み込み、CI workflow `.github/workflows/win-tofu.yml` と `win/README.md` の手順を追加しました (設計は dotfiles-private の `docs/superpowers/specs/2026-12-25-win-tofu-provider-hybrid-design.md`・`docs/adr/180_win_tofu_provider_hybrid_20261225T180627JST/README.md`)。

- **同じ repo の PR の merge と release を 1 本ずつ進める中央調停 CLI `pjp mq` (MVP) を追加し、`CHANGELOG.md` とハブ panel の運用を更新しました (#625)。** 並列の会話が同じ repo の PR の merge と release を同時に承認したときに版上げ PR の作り直しや二重の release を防ぐため、`nix/pkgs/pjp-tools/crates/pjp-mq` (追記 JSONL 承認集合・期限つき占有札・1 回の GraphQL 観測・純関数 `decide`・常駐ワーカー・CLI `submit` / `wait` / `status` / `done` / `release` / `cancel` / `pause` / `resume` / `config` / `worker`)・共有ファイルロック (`pjp-core/src/lock.rs`)・未読通知 (`pjp-hc-child` の `mqbox` と `pjp mark hook prompt` 連携)・`pjp mq` サブコマンドと `pjp-mq` バイナリを追加し、Linux・Windows の配布経路とリリース workflow (7 バイナリ構成) を揃えました。あわせて、機能・修正の PR では原則 `CHANGELOG.md` を書き換えず版上げ PR で横断してまとめる運用 (`CHANGELOG.md`・`AGENTS.md`・`pjp-agent-models-check`) と、ハブ panel の merge 後 release の 3 択 (`まとめて出す` / `単独で今すぐ出す` / `今回はしない`) へ更新しました (設計は dotfiles-private の `docs/superpowers/specs/2026-12-25-pjp-mq-merge-release-orchestration-design.md`・`docs/adr/180_pjp_mq_merge_release_orchestration_20261225T131500JST/README.md`)。

- **Nix の `flake.lock` と Windows の `starship`・bootstrap の `PowerShell 7` を脆弱性修正版へ更新しました (#624)。** `nix/flake.lock` を 7 日猶予 (`flake-lock-age.sh update`) で更新して `git` `2.56.1` (`CVE-2026-111760`・`CVE-2026-105437` 等の修正) と `starship` `1.28.0` (`GHSA-r2hw-7cvg-2mf3` の修正) を取り込み、`nix/release-age.nix` の期限切れの `neovim` 例外を削除、`nix/vulnxscan-whitelist.csv` から解消済み 12 行 (`git` `2.56.0` の 6 件・`sqlite` `CVE-2026-119586`・`libjpeg-turbo` `OSV-2026-1068`・`gnutls` `CVE-2026-1584`・`perl` 3 件) を削除して `sqlite` 新規 FTS5 CVE 4 件 (`CVE-2026-154739`〜`CVE-2026-154742`) の表記を `3.54.1` に揃えました。あわせて Windows の `win/starship/Install-Starship.ps1` の固定版を `1.27.0` から `1.28.1` (`GHSA-r2hw-7cvg-2mf3`・`GHSA-m9f3-8c77-j6v5` の修正。7 日猶予の nixpkgs pin が `1.28.0` までのため Windows 先行) へ、`win/bootstrap/Install-Bootstrap.ps1` の PowerShell 7 の固定版 (未導入マシンへ入れる版) を `7.6.10.0` から `7.6.11.0` (`CVE-2026-142658` の修正) へ上げ、`Install-Bootstrap.Tests.ps1` と `win/README.md` の版の写しを更新しました。

- **Windows の手順 `gcloud` がエラーで止まり、Google Cloud CLI (`gcloud`) を入れられない不具合を直しました (#620)。** `win/gcloud/Install-Gcloud.ps1` が、置き場所で動いているプロセスを数える所で、0 件のときに空の配列でなく `$null` を受け取り、`.Count` の例外で止まっていました (PowerShell の `if` の式は、中の `@( )` をほどいて返します)。gcloud の入っていない PC では必ず起きるので、1.21.0 で手順を足してから、この手順では入れられませんでした。0 件でも 1 件でも配列のまま数えるようにし、「入っていない」「揃っている」「ファイルが 1 つ欠けていて、プロセスが 1 つ動いている」の 3 つの場面の試験を足しました。

- **Windows の手順 `gcloud` が zip を展開できずに失敗し、Google Cloud CLI (`gcloud`) を入れられない不具合を直し、固定する版を `596.0.0` から `596.0.1` へ上げました (#623)。** 公式の zip にはシンボリックリンクが混ざっています (596.0.1 では 34,283 項目のうち 6 つ)。管理者でも開発者モードでもないアカウントではリンクを作れず、1 つでも作れないと `tar.exe` が終了コード 1 を返すので、展開の全体を失敗と見ていました。`win/gcloud/Install-Gcloud.ps1` は、展開の前の検査でリンクの項目を見つけて展開から外し、置かなかった数を 1 行出します。権限で中身が変わらないよう、リンクを作れる PC でも置きません (6 つは、gsutil に同梱されたライブラリの文書と試験用の証明書で、`gcloud`・`gsutil`・`bq` を動かすのには要りません)。あわせて、260 字を超えるパスができる深い所に `-InstallDir` で入れると、Windows PowerShell 5.1 が、入れ替えた前の中身を消し切れずに隣へ残していたのを直しました。本物の zip (596.0.1) を、ふつうの権限の PC で PowerShell 7 と 5.1 のどちらでも最後まで入れ、置いた 3 つのコマンドが起きることを確かめてあります。試験にはリンクの混ざった zip を足し、`tar.exe` で展開する道を CI の Windows でも流すようにしました。

- **`zellij` のパッケージ・設定・シェル関数・Vim 連携を削除しました (#617)。** `nix/home/modules/packages.nix` の `zellij` パッケージ、`nix/files/zellij/config.kdl`、bash / fish の alias・abbr・関数 (`zls`・`za`・`zkill`・`zkill-all`・`zdel`・`zdel-all`・`z`・`zss`)、`nix/files/vim/clipboard.vim` の zellij 用関数と `:ClipRegister` コマンドを削除しました。あわせて `nix/lib/groups.nix`・`nix/groups.md` の基本グループ表示・fixture・`setup.sh` / `preflight-unlink.sh` の対象一覧・`nix/README.md`・`win/README.md`・`nix/vulnxscan-whitelist.csv` (`sqlite` 直接依存の注記) を更新しました。

## 1.23.1 — 2026-12-24

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。
- **Windows で op-reason を入れ直せずに止まっていた PC は、`dotfiles --self-update apply` (`--steps op-reason` で絞れます) で入れ直せます (#618)。** 手順 op-reason の出力が「MSI を外せなかった (終了コード 1612: 導入元が見つからない)」の後、「登録の版 (…) の MSI を導入元に置いた」「入れた (MSI)」と続けば、通っています (`win/README.md` の「控えも導入元も無い登録を外す」)。
- **この repo で Codex CLI を使う人は、反映の後に Codex で `/hooks` を開いて信頼し直してください (#612)。** PR の関門の登録 (`.codex/hooks.json`) が変わりました。

**変わったこと**

- **repo に残っていた Python の道具を Go に替え、Go のコードを確かめる CI を足しました (#612)。** PR の関門と印の検査 (この repo の skill `pjp-dotfiles-ref-review` の `pr_gate`・`check_ifchange`)・WSL の承認ダイアログの要求元を出す `pjp-who-is-asking`・Google 日本語入力の設定とテキストを行き来させる `pjp-google-ime` を、標準ライブラリだけの Go で書き直しました。引数・出力・終了コードは前と同じです。関門は `go` で動くようになり、`go` の無い Linux・macOS では止めずに通します (Windows は今までどおり hook の exe が止めます)。Windows の関門の hook は、`pr_gate` を Go で持つほかの repo でも効くようになりました。トレーサ `pjp-exe-exec-trace` は、BPF を動いているカーネルに合わせてその場でコンパイルする bcc が要るので、Python のまま残しています。Go のコードは、新しい workflow `go` (手元では `./nix/scripts/check-go.sh`) が、静的解析・既知の脆弱性・テスト・Windows 向けの build で確かめます。

- **3 つのエージェント (Claude Code・Antigravity・Codex CLI) と 2 つの OS (Linux・Windows) の組ごとに、グローバルな hook と機能の回避策がそろっているかを宣言する表と、それを確かめるテストを足しました (#615)。** `nix/tests/agent-parity-matrix.toml` に、hook 18 件と主な機能・回避策 11 件について、6 つの組 (`linux`・`win` × `claude`・`agy`・`codex`) の状態 (`supported`・`workaround`・`intentional_gap`・`not_applicable`) とわけを書きます。flake の check `agent-parity-matrix-test` が Linux の実物と、`win/runner/tests/agent_parity_matrix.rs` が Windows の実物と、表を両方向に突き合わせます。まだそろっていない組は直さず、わけを付けた `intentional_gap` として書いてあります。hook や回避策を足す・消す・変えるときは、同じ PR で表も直します (設計は dotfiles-private の `docs/adr/178_agent_parity_matrix_20261224T172617JST/README.md`)。配る物は変わらないので、各マシンでの反映は要りません。

- **閉包の脆弱性スキャン (`closure-scan`) で検知された `sqlite` `3.54.0` の新規 CVE 4 件 (`CVE-2026-154739`・`CVE-2026-154740`・`CVE-2026-154741`・`CVE-2026-154742`) を、`nix/vulnxscan-whitelist.csv` へ外す条件つきで受け入れました (#616)。** 4 件は FTS5 拡張の脆弱性で、上流では直っていますが、直った版のリリースがまだ無く、pin を上げても外れません。閉包の `sqlite` はライブラリだけで、信頼できない SQL や外から渡された DB を FTS5 で処理するサービスを動かしていないことを確かめ、直った版 (`3.55.1` 以上か、パッチを当てた版) が nixpkgs に届いて検知されなくなったら消す条件を書いてあります。CI の閉包スキャンの基準線の更新だけなので、各マシンでの反映は要りません。

- **Windows の op-reason が、Windows Installer の手元の控え (`C:\Windows\Installer` の MSI) が無いと入れ直せない不具合を直しました (#618)。** 控えが外からの働き (セキュリティソフトなど) で消えると、登録を外す `msiexec /x` が 1612 (導入元が見つからない) で落ち、置き場所の `op-reason.exe` も消えていると、何度 `dotfiles apply` を流しても入れ直しまで進みませんでした。`win/op-reason/Install-OpReason.ps1` は、`/x` が 1612 を返したら、登録の版の MSI を Release から落として SHA-256 を表と確かめ (固定した版と同じなら、入れるために落とした MSI を使います)、Windows Installer が導入元を探す場所 (入れたときのフォルダーの下の、入れたときの名前) に置いて外し直し、置いた MSI を消します。そこに置けない・置いても見つからないときは隣のフォルダーに置いて MSI のパスで外し、登録の版が古くて MajorUpgrade で上がる道と、zip 方式へ切り替える道 (`-Method zip`) も同じ形で外します。控えも導入元も無いと分かっている登録の版の MSI を用意できない (表に無い・落とせない) ときは何も変えずに、置いても外せないときは前の中身に戻して止まり、手で直す手 (入れたときと同じ MSI を置く場所) を出します。導入元の場所の MSI (残っていたもの・手で置いたもの) は、途中の物の掃除で消しません。`-Check` は、控えも導入元も無い登録を ※ の行で知らせ、`op-reason.exe` が無いことを「入っている版」の行に書きます (`win/README.md` の「控えも導入元も無い登録を外す」。設計は dotfiles-private の `docs/adr/179_op_reason_msi_source_absent_20261224T180407JST/README.md`)。

## 1.23.0 — 2026-12-24

**反映のときにすること**

- 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。反映の後に開いた会話から効きます。
- **Linux・WSL・macOS でハブを使うマシンは、setup の後に `pjp hub init` も 1 回打ってください** (`~/h` はそのまま、`~/o` は `pjp hub init --flavor orca`、`~/t3-hub` は `pjp hub init --flavor t3`)。setup はハブを直さないので、打つまで前の設定が残ります。Windows は `dotfiles --self-update apply` が打ちます (#613)。
- **Codex CLI を使う人は、反映の後に Codex で `/hooks` を開き、dotfiles の hook を信頼し直してください。** 登録の中身が変わったので、信頼し直すまで、守り (guard) も念押しも動きません (#611)。
- **Antigravity (agy) を使う人へ: 話題ごとの skill (図・Notion・動画・言語など) が、skill の一覧から消えます。** 無くなったのではなく、どれも `/<名前>` で打てます。名指ししない依頼では、agy が話題の入口 (`pjp-pack-<話題>`) から選びます (#613)。
- 1.22.0 を入れている人も反映してください。hook の「止める」が捨てられることのある不具合 (下の #611) は、1.22.0 で入ったものです。
- private な skill の repo (`agent-skills-private`) を使うマシンでは、dotfiles を先に反映してから、その repo を新しくしてください。逆の順だと、dotfiles を新しくするまで、agy の skill の一覧が上限を超えます (#613)。

**変わったこと**

- **Antigravity (agy) と Codex CLI の hook も、Claude Code と同じ入口 1 つで流すようにしました (#611)。** 道具を 1 回使うたびに hook の数だけ起きていたプログラムが 1 回になります。agy は hook を 1 本ずつ順に起こすので特に効き、軽いコマンド 1 回の待ちは、Linux で 533 ms から 71 ms、Windows で約 110 ms から約 25 ms になりました。Linux・macOS は `bash-hooks.sh <event> agy|codex` が流し、エージェントごとの違い (入力の直し方・流す hook の表・答えの形) は `agy-hooks.sh`・`codex-hooks.sh` に置きます。登録は event ごとに 1 件 (agy はキー `dotfiles-hooks`) です。Windows は `dotfiles-agy.exe`・`dotfiles-codex.exe` に名前を並べて渡します。止めるもの・通すもの・返す文は変わりません (dotfiles-private の `docs/adr/176_agent_hook_entry_20261224T054732JST/README.md`)。

- **hook の入口が「止める」を出しても、捨てられて通ることのある不具合を直しました (#611)。** 遅い hook が起こした `git` や `gh` が残ってエージェントのパイプを握ると、エージェントは外側の時間切れ (600 秒) まで待ち、答えごと捨てていました。Linux・macOS では hook にパイプを渡さず、切るときは下のプロセスまで止めます。Windows では、hook の口の exe が受けたパイプを、起こした子に継がせません。Claude Code・agy・Codex のどれにも効きます。

- **agy のハブで、答えを待つ印 (`❓`) がすぐ消える不具合を直しました (#611)。** `pjp mark hook prompt` は、発言が届いた時にだけ印を外します。あわせて、agy が `write_file` で新しく作った設計の文書でも、解説動画の念押しが出るようにしました。

- **agy の skill の一覧から、話題ごとの skill を外しました (#613)。** agy は一覧の上限 (20,000 token) を超えると大きい skill から説明を落とすので、話題の入口 (`pjp-pack-<話題>`) を配るホストでは、その話題の skill に `disable-model-invocation: true` を足して配り、入口の目録から読ませます。一覧に出なくても、どの skill も `/<名前>` で打てます。一覧は 17,684 token から 7,131 token になります (`agent-skills-private` の側も新しくしたとき)。`pjp child new`・`restart` の `--pack` が agy の子でも効くようになり (入口の dir を `--add-dir` で渡します)、配った後の一覧が上限の 8 割を超えたら setup と Windows の `agy-skill-list` が知らせます (手で見るなら `pjp render agy-list ~/.gemini/config/skills`。設計は dotfiles-private の `docs/adr/177_agy_skill_list_20261224T062133JST/README.md`)。

- **ハブの雛形に private な `skillOverrides` を重ねる仕組みをやめました (#613)。** 話題ごとの skill は、ハブの会話でも名前だけになり、入口から呼びます。作り済みのハブに残った `skillOverrides` は `pjp hub check` が差として知らせ、`pjp hub init` (Windows は `dotfiles --self-update apply`) が消します。

## 1.22.0 — 2026-12-24

- **panel の Q&A・メモ・印の手を `pjp hub panel` (`qa`・`memo`・`push`・`marks`) と `pjp hub bake` に移し、手順書の PowerShell 雛形をやめました (#604)。** `pjp hub panel qa`・`memo` で新しい問い・答えの書き換え・追いの問い・「調べている」・メモを 1 コマンドで正本に足して出せるようにし、正本フォルダ隣のロック (`hub-panel.lock`) で並列実行時の上書きを防ぎます。`pjp hub panel push` は × の付いた節と項目を正本からも外し、押したが送っていない段を知らせ (`pjp hub panel marks` では `pending` 欄)、`pjp hub bake` は図の箱と線からずれた marks を知らせます。答えが届いたときの後始末は hook が印 (❓) を外して 1 文だけ知らせる形にし、ターンの終わりの後始末確認をやめました。手順書の `references/panel-scripts.md` を削除し、merge 段の答えの見本 (`crates/pjp-panel-schema/tests/merge-answer.json`) を Rust と mod の両方の試験で共有するようにしました (dotfiles-private の `docs/adr/175_hub_panel_tool_edits_20261224T000516JST/README.md`)。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

- **Claude Code の shell 向け hook を入口 1 つにまとめ、1 回の起動で並べて流すようにしました (#600)。** Linux・macOS は新しい入口 `nix/files/claude/hooks/bash-hooks.sh` が stdin を 1 回だけ読んで各 hook を subshell で並列実行し (`bootstrap-claude-hook.sh` が `PreToolUse`・`PostToolUse`・`PostToolUseFailure` の `Bash` へ 1 件ずつ登録して旧 1 本ずつの登録を置換、手動追加分は維持)、Windows は `dotfiles-claude.exe claude-hook` が複数名を受けて thread で並列実行します (口の exe が古い間は 1 本ずつ登録)。個別検査の異常終了・壊れた出力・検査ごとの時間切れ (540 秒) を他へ広げずに会話画面へ出し、複数の拒否理由は連結して返します。あわせて `nix-managed-guard`・`ssh-agent-notice`・`op-reason-guard`・`public-vocab-guard` の早期終了を前倒しし、`gist-guard` は `://` の無いコマンドで URL 探索を省くようにしました (dotfiles-private の `docs/adr/174_bash_hook_entry_20261223T172402JST/README.md`)。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です (次に開く会話から効き、`/hooks` で `Bash` の入口が event ごとに 1 件になります)。

- **skill の肥大化と切れた見出し参照を機械で検知する `pjp render lint` を追加しました (#606)。** `pjp render lint [--repo <dir>] [--over <表>] <dir|file>...` が、対象エージェント × ホスト条件 × 公開範囲の全展開で `description` (警告 450 字・`pjp-pack-*` は 350 字 / エラー 600 字)・`SKILL.md` (警告 12 KB / エラー 20 KB) の大きさと、名前で指した見出しの参照切れを検査し、例外表 (`--over`) の超過・下げ忘れや GitHub Actions 向けの注釈も出力します。あわせて `nix/files/claude/skills/README.md` に skill 追加時の 4 つの決まりを追記しました (CI での常時起動は #609 で有効化しました)。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

- **`pjp-render` のホスト条件に `videoAutoStart` を追加し、条件展開で中身が空になった `references/*.md` を配置しないようにしました (#601)。** `dotfiles.agents.videoOffer.autoStart.enable` (状態ファイル `video-offer.json` の `autoStart`。Windows の runner では常に off) を `<!-- @host: videoAutoStart -->` で切り替えられるようにし、Nix 側では 3 エージェント共通の `agentRender.hostOf` に集約しました。条件で中身が全部消えた `references/` の `.md` は `build-skill`・`export-public`・Windows runner のいずれも置かず、以前の古い写しや削除済みファイルも `build-skill` が片付けます。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

- **Windows の AWS CLI (`win/aws-cli/Install-AwsCli.ps1`) で user / machine スコープ判定を分離し、user スコープ導入後の `winget pin` 漏れを修正しました (#607)。** Uninstall 項目選択を user スコープ用 (`Select-AwsCliUserEntry`・`AWS Command Line Interface v2 (User)` のみ) と machine スコープ用 (`Select-AwsCliMachineEntry`・`AWS Command Line Interface v2` / `AWS Command Line Interface` のみ) に分離し、`HKLM` に登録された per-user MSI の `(User)` 項目を machine スコープと誤判定しないようにしました。あわせて探索元に `Installer\UserData\<現在ユーザーSID>` (user) と `Installer\UserData\S-1-5-18` (machine) を追加して `Invoke-InstallAwsCli` の `winget pin add` 前の存在確認も `Get-AwsCliUserEntry` に統一し、`Install-AwsCli.Tests.ps1` と `win/README.md` の `## AWS CLI` 節を更新しました。反映は Windows で `dotfiles --self-update apply` (`--steps aws-cli` で絞れる) です。

- **PR 作成後の念押し hook (`pr-assignee-nudge`・`video-offer-nudge`) が `gh pr create` を実行していないコマンドでは発火しないようにし、子の会話では解説動画を促さないように修正しました (#605)。** `git grep 'gh pr create'` のような調査コマンドの出力に PR URL 等が含まれるだけで発火していた不具合を、`gh pr create` (`gh pr new`) をコマンドとして実行したときだけ発火するよう bash 版と Windows (`win/runner`) 版の両方で修正しました。さらに `video-offer-nudge` は hc 端末の label `pjp.role` が `child` の会話では黙るようにしました。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

- **この repo の PR 関門 hook (`pr_gate.py`) が、`gh pr create` / `new` / `ready` でありえないコマンドで `python3` を起動しないように高速化しました (#597)。** `.claude/settings.json`・`.agents/hooks.json`・`.codex/hooks.json` の登録コマンド冒頭で `gh` (大小文字区別なし) と `create`・`new`・`ready` の有無を先に字面判定するようにし (`ls -la` 1 回あたり約 157〜174 ms → 12 ms)、`pr_gate.py check-hook` と CI (`ref-review.yml`) での検証、および `win/runner` 側の写し (`PORTED_SHA256`) を揃えました。merge 後の `main` を取り込んだ checkout で次に開く会話から効きます (配布物の反映は不要です)。

- **どの会話でも最初に読まれる共通指示 (`nix/files/agents/INSTRUCTIONS.md` と各エージェント・OS の冒頭) を、決まりを変えずに短縮しました (#598)。** 見出し構成と全決まりを維持したまま重複説明や経緯を削り、Linux・Windows 各エージェント向けの配布バイト数を削減しました。あわせて `agent-skills-private` を使うホスト向けに Notion API キーの権限・日数確認コマンド (`pjp notion-token-audit`) を追記しました。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

- **ハブの skill (`pjp-hc-hub`・`pjp-hc-hub-panel`・`pjp-hc-hub-panel-qa`・`pjp-pack-hc`・`pjp-orca-hub`) と panel の手順を、場面ごとに読む構成へ分割・短縮しました (#602)。** 207 KB あった `panel.md` を普段の往復用 (`panel.md`) と場面別 (`panel-steps.md`・`panel-open.md`・`panel-figures.md`、さらに #604 で道具化) に分け、ハブ構築手順を `references/hub-setup.md` へ分離して、普段の往復で読む量を 255 KB → 41 KB へ削減しました。あわせて `main.js` 冒頭コメントの事前読込を `panel.md` の欄の表 (node テストで schema 整合を検証) に置き換え、古い版向け分岐の整理と手順順の修正を行いました。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

- **子を立てる skill (`pjp-hc-child`)・Orca ハブの skill (`pjp-orca-hub`)・`pjp-hc-hub/references/spaces.md` を短縮しました (#603)。** 普段読む手順を `pjp-hc-child/SKILL.md` と `references/common.md` の 2 本へ集約し (130 KB → 31 KB)、継続・例外・印の詳細を `references/delegate.md` に整理しました。道具の内部動作の重複記述や古い経緯を削り、`hub.toml` の `[handoff]` 鍵の説明を追加、本物の hc での検証注意は `nix/README.md` へ移しました。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

- **ホスト登録 (`pjp-dotfiles-register-host`・`pjp-dotfiles-register-win-host`)・反映 (`pjp-dotfiles-apply-all`・`pjp-dotfiles-apply-single`・`pjp-dotfiles-gui-setup`)・語彙検査 (`pjp-public-vocab-check`) およびこの repo 内の skill (`pjp-agent-models-check`・`pjp-dotfiles-deps`・`pjp-dotfiles-ref-review`) を短縮・分割しました (#599)。** まれに使う手順を `references/` へ分け、同じ決まりの重複・経緯・道具出力の書き写しを削減しました。あわせて `pjp-dotfiles-register-host` の旧スクリプト記述を `go tool hostmap` と現行 option 名へ更新し、`nix/README.md`・`nix/hosts/default.nix`・`nix/lib/private-hosts.nix`・`nix/flake.nix`・`nix/scripts/setup.sh`・`nix/files/claude/skills/README.md` の古い表記も揃えました。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

- **シークレット管理の skill `pjp-secrets` を、決まりを変えずに場面ごとの `references/` へ分割・短縮しました (#608)。** 69 KB あった `SKILL.md` をいつも要る決まり (17 KB) だけに絞り、項目作成 (`references/new-item.md`)・`.env` 参照と cron 起動 (`references/run-with-env.md`)・既存項目の更新/削除 (`references/edit-item.md`)・ブラウザ発行 (`references/issue-in-browser.md`)・Windows PowerShell (`references/windows.md`) へ分離しました。1Password を使わないホストには `SKILL.md` のみを配り、3 種のメモ雛形の重複削減や架空の語への統一も行いました。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

- **skill の肥大化・切れた見出し参照の検査 (`pjp render lint`) を CI の `lint` に組み込み、`bash-hooks-test` の揺れと残っていた文書・description の細部を修正しました (#609)。** `nix/scripts/check-skill-docs.sh` で対象文書を一括検査するよう `.github/workflows/nix.yml` の `lint` に追加し、共通指示の「答えを待たずに短尺を作り始める」を条件 `videoAutoStart` で囲むようにしました。あわせて `pjp-dotfiles-deps`・`pjp-dotfiles-register-host` の `description` 短縮、`pjp-pack-hc` の不要な置き場所記述削除、Windows 向け `AGENTS.windows.md`・`pjp-dotfiles-deps` の切れた見出し参照修正、および `bash-hooks-test` の通常場面タイムアウト延長 (2 秒 → 300 秒、タイムアウト検査のみ 15 秒) と失敗項目末尾サマリ出力を行いました。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

## 1.21.0 — 2026-12-24

- **`agent-selector` にエージェント選択モード・初期プロンプト差異吸収 (`--prompt`)・非対話即起動 (`--yes`)・初期値上書きオプションを追加し、`~/.config/pjp/hub.toml` の `[handoff]` と `pjp hub handoff-argv` を実装しました。** `agent-selector` はサブコマンド (`claude` / `agy` / `codex`) を省略して起動すると先頭に「エージェント」項目を表示し、上下キーでエージェントを切り替えると後続の全項目とコマンド行プレビューがそのエージェントの仕様へ即座に切り替わります (`--default-agent` で初期エージェントを指定でき、`--` 以降の引数透過や既存の `c` / `cs` / `a` / `x` / `*-selector` / `--emit-line` との後方互換もそのまま維持します)。`--prompt <TEXT>` でエージェント別の初期プロンプト (`claude`・`codex` は位置引数で先頭 `-` は改行エスケープ、`agy` は `-i <TEXT>`) を末尾へ展開し、`--yes` (`-y`) で TUI を挟まない即起動、`--account`・`--permission` (`--skip-permissions` / `--no-skip-permissions`)・`--effort`・`--model` で初期カーソルと `--yes` 起動値の上書きができます。あわせて `pjp-tools` で `~/.config/pjp/hub.toml` に `[handoff]` (および `[handoff.claude]`・`[handoff.agy]`・`[handoff.codex]`) セクションを追加し (`pjp child rules`・`pjp hub hello` にも表示)、明示引数 > `[handoff.<cli>]` > `[handoff]` > 親ハブ環境 (`HC_TERMINAL_ID`・`CLAUDE_CONFIG_DIR`) の優先順位で `agent-selector` の起動引数 JSON を返す `pjp hub handoff-argv` を追加しました (`nix/README.md` の「コマンドと option を矢印キーで選んで起こす (agent-selector)」・dotfiles-private の `docs/superpowers/specs/2026-12-23-agent-selector-handoff-design.md`・`docs/adr/173_agent_selector_handoff_hub_toml_*`)。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です (#595)。

- **Windows に AWS CLI (`aws`) と Google Cloud CLI (`gcloud`) を導入・更新監視する設定を追加しました (#594)。**
  - **AWS CLI (`aws-cli`)**: `win/aws-cli/Install-AwsCli.ps1` (PowerShell では `Install-AwsCli`) が winget の `Amazon.AWSCLI` を `--scope user --silent` (UAC なし) で固定した版 (`2.44.1`) に揃えます (`Policy::Sync`)。machine スコープ (`HKLM`) が既に入っているときは二重導入を避けて外し方を案内し、MSI の 4 桁 `DisplayVersion` (`2.44.1.0`) を 3 桁に正規化して比較します。`pin-updates`・`winget-versions`・`windows-pin-updates.sh` へも組み込みました。
  - **Google Cloud CLI (`gcloud`)**: `win/gcloud/Install-Gcloud.ps1` (PowerShell では `Install-Gcloud`) が GCS の bundled-python 同梱版 zip (`google-cloud-sdk-596.0.0-windows-x86_64-bundled-python.zip`、ホストの Python 不要) を `curl.exe` で取得し、dotfiles 側の固定 SHA-256 と厳格に照合したうえで Path Traversal を検査してから `%LOCALAPPDATA%\Programs\google-cloud-sdk` へ展開し、`bin` をユーザー PATH に追加します (UAC なし・`Policy::Sync`)。GCS JSON API (`timeCreated`) ベースの 7 日猶予更新監視 (`nix/scripts/check-gcloud-version.sh`・`.github/workflows/gcloud-version.yml`・`pin-updates`・`windows-pin-updates.sh`) も追加しました。
  - **グループ既定**: 新しい switch `windowsAwsCli`・`windowsGcloud` は `almost`・`all` で既定 on、`minimum` で既定 off です (`nix/groups.md`・`win/runner/groups.json`)。反映は Windows で `dotfiles --self-update apply` (`--steps aws-cli,gcloud` で絞れる) です。

- **Windows 向けの `git-gh.exe`・PowerShell の git fetch 系略語・状態ファイル `git-via-gh.json` を追加しました。** `win/runner` の multi-call binary に `git-gh` (`git-gh.exe`) と runner 手順 `git-gh` (order 50・いつも on) を足し、Linux の `nix/pkgs/git-gh` と同じく `gh` の存在と `gh auth token --hostname github.com` を確かめた上で 4 組の `-c` と `GCM_INTERACTIVE=never` 付きで `git` を起動するようにしました (`~/.gitconfig` と `origin` URL は変えません)。手順 `git-gh` は `%LOCALAPPDATA%\dotfiles\bin\git-gh.exe` の配置・ユーザー PATH への追加と `%USERPROFILE%\.local\state\dotfiles\git-via-gh.json` の書き出しを行い、ホストの値の `[agents] gitViaGh` (未指定時は `tools.windowsGh` に従う) で切り替えられます。あわせて PowerShell (`win/powershell/dotfiles.ps1`) に `gcl`・`gf`・`gfp`・`gfp-base`・`gfp-gh`・`gpul`・`gpull` の略語を足し (`git-via-gh.json` の `enable` に応じて `git gh` / `git` を切り替え、`gfp-base` は `git` 固定・`gfp-gh` は `git gh` 固定)、`pjp-ghq-pull` の案内文と `win/README.md` を更新しました。反映は Windows で `dotfiles --self-update apply` を実行し、新しい PowerShell を開きます (#592)。

- **Windows の runner の手順 `pjpd` が入れる pJPD の固定版を `0.1.0` から `0.1.1` へ更新しました。** `win/pjpd/Install-Pjpd.ps1` の表 (`Get-PjpdReleases`) に `0.1.1` の行 (`Msi`・`Zip`・`Tree`) を追加して `-Version` の既定値を `0.1.1` に上げ (`0.1.0` の行は入っている版を名前で出すため維持)、あわせて `win/pjpd/Install-Pjpd.Tests.ps1` と `win/README.md` の固定版表記を更新しました。反映は Windows で `dotfiles --self-update apply` (または `dotfiles --self-update apply --steps pjpd`。`pjpd-app.exe`・`pjpd-open.exe` が起動中で入れ替えられない場合は窓を閉じてから再実行) です (#591)。

- **閉包の脆弱性スキャン (`closure-scan`) で検知された `libgit2` `1.9.7` の新規 CVE 3 件 (`CVE-2026-154428`・`CVE-2026-154429`・`CVE-2026-154462`) を、`nix/vulnxscan-whitelist.csv` へ外す条件つきで受け入れました。** 閉包で直接依存する 4 ELF (`.bat-wrapped`・`delta`・`eza`・`libnixfetchers.so`) に到達経路が無いことを確認し、pin の `libgit2` が `1.9.8` 以上になったら削除する条件を明記しています。CI の閉包スキャン基準線の更新のみのため、各マシンへの反映作業は不要です (#593)。

## 1.20.0 — 2026-12-23

- **子の CLI・effort・モデル・アカウントを、ハブ PC の `~/.config/pjp/hub.toml` の `[child]` と `~/.config/pjp/child-rules.md` で切り替えられるようにしました。** `hub.toml` の `[child]` (CLI ごとは `[child.claude]`・`[child.agy]`・`[child.codex]`) には既定の CLI・effort・モデル・アカウントと effort の上限 (`max_effort`) を書き、`pjp child new`・`pjp child restart` が次の子から使います。両方のコマンドに `--model <id>` と、上限を外す `--no-effort-cap` を足しました。`child-rules.md` には指揮役が読む運用ルールを文で書きます。読んでいない版があると、`pjp child new` は 1 回止まってルールを見せます。今のルールは `pjp child rules` で読めて、`pjp hub hello` にも出ます (#586)。

- **子の運用ルールの既定 (effort の選定表など) を、手元の変更を残して配るようにしました。** 既定は公開 skill から `child-rules.md` へ移し、Windows は runner の新しい手順 `child-rules`、Linux は `bootstrap-child-rules.sh` が `pjp child rules sync` で配ります。手で書き換えていなければ新しい既定で書き換え、手元だけを変えていれば残し、両方が変わったときは書かずに、どちらを取り込むかを聞きます (`pjp child rules sync --force` か `--accept-local`)。反映は、Linux で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です (#589)。

## 1.19.0 — 2026-12-23

- **Windows の hook の抜けを 4 つ塞ぎました。** `op-guard` は、WSL から起こした Windows の program (`cmd`・`powershell`・`pwsh` と、名前が `.exe` で終わるもの) の中の `op` も止めます (`wsl -- powershell.exe -Command "op item list"` が通っていました。WSL の中の `op` は op-reason の包みなので、今までどおり通します)。コマンドを読む guard は、`wsl ~ …` と `wsl --shell-type <種類> …` の後ろのコマンドも読みます。agy・Codex の guard は、agy の `run_command` の `Cwd` と Codex のシェルの `workdir` が在るディレクトリなら、それを guard の cwd にします (Linux と同じ。`git push`・`gh pr create` を見る guard が、コマンドの走る repo を見ます)。Codex の `apply_patch` のパッチは、`tool_input` の `command`・`input`・`patch`・`raw_input` のうち、空でない初めのものを読みます (`win/README.md` の「Claude Code の設定」)。反映は Windows で `dotfiles --self-update apply` です。

- **Linux の Antigravity (agy)・Codex CLI にも、public 語彙の関門 (`public-vocab-guard`) と Notion の認証の念押し (`ntn-auth-nudge`) を入れ、Codex のファイル編集 (`apply_patch`) を guard に読ませました。** `bootstrap-agy-hooks.sh`・`bootstrap-codex-hooks.sh` が、`public-vocab-guard.sh` をシェルの道具の PreToolUse に、`ntn-auth-nudge.sh` を念押しのアダプタ越しに (agy は PostToolUse に 2 件、Codex は PreToolUse と PostToolUse に) 置きます。`ntn-auth-nudge.sh` の文は、agy・Codex では Skill tool の言い方を外します (`PJP_HOOK_AGENT`)。`codex-pretool-adapter.sh` は `apply_patch` のパッチ (`tool_input.command`。版によって `input`・`patch`・`raw_input`) の `*** Add File:`・`*** Move to:` を Write、`*** Update File:`・`*** Delete File:` を Edit に直してファイルごとに guard を流し (Write・Edit の名で来たパッチも)、`docs-guard`・`nix-managed-guard` の matcher に `apply_patch` を足しました。agy の `run_command` の `Cwd` と Codex のシェルの `workdir` が在るディレクトリなら、それを guard の cwd にします。ハブの guard (`pjp hub guard`) も、`apply_patch` のパッチを `tool_input.command` から読みます。skill `pjp-public-vocab-check` の agy・Codex 向けの文は、hook があるものとして Claude Code と同じ流れにし、Linux の CLI を各エージェントの hook の置き場 (`~/.gemini/antigravity-cli/hooks/`・`~/.codex/hooks/`) にしました。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` (ハブの guard と skill の文だけ) です。Linux・WSL・macOS の Codex は、足した hook と中身を変えた hook を `/hooks` で信頼し直すと動きます。

- **frontmatter に `disable-model-invocation: true` がある skill を Codex CLI に配るとき、`pjp render` が `agents/openai.yaml` (`policy.allow_implicit_invocation: false`) も書くようにしました。** Codex は frontmatter のその鍵を読まないので、暗黙には呼ばず、`$<名前>` で名指ししたときだけ使うようにします (Linux の home-manager と setup の skill の配り方。Nix の評価は `nix/lib/skill-targets.nix` の `disablesModelInvocation` で同じ行を読みます)。agy には同じ働きの項目が無いので、`pjp-dotfiles-apply-all`・`pjp-dotfiles-apply-single` の description と本文の頭に、名指ししたときだけ使うと書く agy の枝を足し、`check-claude-frontmatter.sh` が agy の枝の無いものを落とすようにしました。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` (2 つの skill の文だけ。Windows の Codex には `agents/openai.yaml` を置きません) です。

- **`pjp child` が agy・Codex の子を立てるとき、子のマシンの PR の既定の Assignee (`PJP_PR_ASSIGNEE` か `~/.local/state/dotfiles/pr-assignee.json`) を `PJP_PR_ASSIGNEE` で渡すようにしました。** agy・Codex には設定の env 欄が無く、環境変数だけを見る skill `pjp-gh-pr-create` が既定の Assignee を引けないことがありました。値は dotfiles と同じ形 (`@me` か GitHub のユーザー名) のときだけ渡します。反映は、`pjp child` を打つ側 (親・ハブ) のマシンで、Linux・WSL・macOS は `~/dotfiles/setup --self-update --update`、Windows は `dotfiles --self-update apply` です。

## 1.18.0 — 2026-12-23

- **Windows に自作のアプリ pJPD (`pollenjp/pjpd`。直交自動配線を備えた構成図エディタのデスクトップアプリ) `0.1.0` を入れる設定を追加しました。** 新しい `win/pjpd/Install-Pjpd.ps1` (PowerShell では `Install-Pjpd`。`-Check` で差だけを見る) が、GitHub の Release の per-user の MSI を `%LOCALAPPDATA%\Programs\pJPD` に入れ、ユーザーの PATH・スタートメニュー・拡張子の関連付け (`.pjpdjson` と、既定では `.json` を見分けて開くディスパッチャも) を揃えます (UAC は出ません)。版は MSI・zip の SHA-256 と展開した中身の Tree ハッシュで固定し、`pjpd-app.exe`・`pjpd-open.exe` が動いていれば、何も変えずに止まります。runner の手順は `pjpd` (order 97) で、新しい switch `windowsPjpd` が on のホストだけで流れます。`windowsPjpd` は `windowsCuaDriver` と同じくグループ `all` だけで既定 on にし、`almost`・`minimum` では off です (`almost` は `all` からこの 2 つを除いたグループになりました)。入れ方はホストの値の `[pjpd]` で選べます: `installMethod` (`msi` が既定。`zip` は Smart App Control などで未署名の MSI が止まる環境向け)・`jsonDispatcher` (既定 `true`)。自作のアプリなので 7 日の猶予は置かず、`pin-updates` と定期の依存更新にも載せません (`win/README.md` の「pJPD」・`nix/groups.md`)。反映は、Windows で `dotfiles --self-update apply` (`--steps pjpd` で絞れる。`almost`・`minimum` のホストで使う場合は `[tools]` に `windowsPjpd = true`) です。

- **op-reason の手引き (`op-reason --skill` と同じ中身の `SKILL.md`) を、Windows の Claude Code・Antigravity (agy)・Codex CLI の skill の置き場に配るようにしました。** Windows のエージェントが op-reason を知らずに素の `op.exe` を打ち、理由の窓の無い 1Password の承認だけが出るのを防ぐためです。runner の新しい手順 `op-reason-skill`・`agy-op-reason-skill`・`codex-op-reason-skill` (order 98。`onePassword` と、`windowsClaudeCode`・`windowsAgy`・`windowsCodex` が on のホスト) が、手順 `op-reason` の入れた `%LOCALAPPDATA%\Programs\op-reason\SKILL.md` を `~/.claude/skills`・`~/.gemini/config/skills`・`~/.codex/skills` の `op-reason\SKILL.md` に置きます。置いた写しは dotfiles が持つ生成物で、手で直した写しも書き直し、op-reason の版を上げると次の `dotfiles apply` が写し直します (`claude-<名前>` のアカウントへは手順 `claude-accounts` が写します)。op-reason 自身の設定 `skill.windows` は off のままにします (同じ置き先を 2 か所から書かないため)。あわせて skill `pjp-secrets` に、Windows では `op` でなく `op-reason` を打つことと、PowerShell でテンプレートを渡す形 (`references/windows.md`) を足しました (`win/README.md` の「op-reason の手引き (skill)」・dotfiles-private の `docs/superpowers/specs/2026-12-22-win-op-reason-skill-design.md`)。反映は、Windows で `dotfiles --self-update apply`、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update` (skill `pjp-secrets` の文だけ) です。

- **Windows で 1Password CLI の直打ち (`op`・`op.exe`) を止める hook `op-guard` を足し、Antigravity (agy)・Codex CLI の hook を Claude Code に揃えました。** `op-guard` は Claude Code・agy・Codex の PreToolUse で、`op`・`op.exe` (パスつき・大文字も。`bash -c`・`pwsh -Command`・`cmd /c`・Invoke-Expression・Start-Process などの後ろも) を止め、`op-reason --reason "<理由>" …` で打ち直すよう返します。承認の要らないもの (`whoami`・`signout`・`--version`・`--help` など) は通し、`wsl` の後ろは `op.exe` だけを止めます。コマンドの文字を読む guard なので、script・関数・変数の中の `op` は見えません。agy・Codex には、guard の `public-vocab-guard`・`ref-review-gate` と、念押しの `video-offer-nudge`・`lang-nudge` も登録しました (public な repo への push・PR が、検査の印が無ければ agy・Codex でも止まるようになります)。agy・Codex のシェルのコマンドは Windows では PowerShell の書き方で読み、Codex の `apply_patch` は patch が触るファイルごとに `docs-guard` に渡します。Windows 向けの指示文 (`win/{claude-code,agy,codex}/*.windows.md`) の op-reason の hook の説明も、行き先が HTTPS だけと分かる git は理由なしで通る今のふるまいに直しました (`win/README.md` の「Claude Code の設定」・dotfiles-private の `docs/superpowers/specs/2026-12-22-win-hook-parity-design.md`)。反映は Windows で `dotfiles --self-update apply` です。Codex は hook の中身が変わるので `/hooks` で信頼し直してください。どのエージェントでも、効くのは新しく始めた会話からです。

- **Claude Code の入れ方を、Windows・Linux・macOS とも GitHub の release (`anthropics/claude-code`) の build 済みの binary を同じ版で入れる形に替えました。** 版と target ごとの sha256 は `nix/pkgs/claude-code/releases.json` の 1 か所に固定します (今は `2.1.354`)。Linux・macOS は home-manager が新しい package `nix/pkgs/claude-code` で入れ (`dotfiles.claude.enable` のホスト。flake の checks に `claude-code-test`)、Windows は `win/claude-code/Install-ClaudeCode.ps1` が zip を sha256・Authenticode の署名・`claude --version` で確かめて `%LOCALAPPDATA%\Programs\claude-code` に入れ、その置き場所をユーザーの PATH に足します (UAC は出ません。`releases.json` は `%USERPROFILE%\.config\powershell\claude-code-releases.json` に配ります)。前の入れ方からは自動で移ります: `bootstrap-mise.sh` は claude を入れなくなり、home-manager の profile に claude があれば前の mise の `claude` を `mise unuse -g --no-prune claude` で `[tools]` から外し (入れてあった版は `mise prune` か週 1 回の掃除で消えます)、`Install-ClaudeCode` は前に winget で入れた `Anthropic.ClaudeCode` を pin ごと外します (昇格した PowerShell では外さずに ※ で知らせます)。`claude-account`・`bootstrap-claude-plugins.sh`・`bootstrap-claude-accounts.sh`・`pjp child new` は、PATH に claude が無ければ home-manager の profile を見ます。新しい版の知らせは `winget-versions` から新しい workflow `claude-code-version` (週 1 回。`nix/scripts/check-claude-code-version.sh`) へ移し、固定した版の asset の digest と、Anthropic の鍵 (`nix/pkgs/claude-code/release-key.asc`) で署名した `SHASUMS256.txt` も照らします。見送りの一覧は `win/claude-code/skipped-versions.txt` から `nix/pkgs/claude-code/skipped-versions.txt` へ移しました。`2.1.354` は、Opus 5.6 を使うために公開から 7 日の猶予を待たずに固定した 1 回だけの例外で、次の版からは 7 日たってから上げます (`nix/README.md` の「`claude` は Nix の package で入れる」・`win/README.md` の「Claude Code」)。反映は、Windows で Claude Code の会話を全部閉じてから、昇格していない PowerShell で `dotfiles --self-update apply`、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update` です。

- **Claude Code の自動更新を止めるようにしました。** package manager の置き場所でない claude (Nix の store・Windows の `%LOCALAPPDATA%\Programs\claude-code`) は、自分を native の install と読み、新しい版を `~/.local/share/claude` に落として `~/.local/bin/claude` を張り、固定した版から外れるためです。`settings.json` の `env` に `DISABLE_AUTOUPDATER=1`・`DISABLE_INSTALLATION_CHECKS=1`・`FORCE_AUTOUPDATE_PLUGINS=1` (plugin の自動更新は続ける) を書き (Linux は `bootstrap-claude-env.sh`、Windows は runner の手順 `claude-env`)、Linux・macOS の `nix/pkgs/claude-code` は包み (makeWrapper) でも同じ値を立てます。`Install-ClaudeCode -Check` は止まっていなければ ⚠ を出します。確かめは `claude doctor` (`Auto-updates: disabled (set by env: DISABLE_AUTOUPDATER)` と出ます)。反映は上と同じです。

- **agent-selector (`c`・`cs`) の claude の既定のモデルを Opus 5.6 (`claude-opus-5-6`) にしました。** 選択肢は `claude-opus-5-6`・`claude-sonnet-5-6`・`claude-opus-5-5`・`claude-sonnet-5-5`・`claude-haiku-5-5`・`claude-fable-5-2` の 6 つです (`claude-fable-5-1` を外しました。5.5 は 5.6 を使えない組織のために残します)。herdr-app の prefix の mod (`win/herdr-app/mods/pjp-prefix/main.js`)・`pjp child new` が立てる子の claude の引数 (`claude-args.toml`)・T3 Code の既定のモデル (`nix/files/t3-code/managed-settings.json`) も合わせ、Claude Code の auto-compact の窓 (`nix/files/claude/model-settings.json`) に `claude-opus-5-6` を足しました (Claude Code `2.1.354` は、Opus 5.5 に保存した窓を Opus 5.6 に引き継ぎません)。反映は上と同じです。

- **op-reason を 0.12.0 から 0.13.0 に上げました。** Windows PowerShell 5.1 のパイプで `op item create`・`op item edit` のテンプレートの頭に付く UTF-8 の BOM を落とす直しと、Windows で `op`・`op.exe` の直打ちを hook (`op-reason --hook claude|codex|agy`) で止める直しが入った版です。呼び出しの取り決め (payload の版) と SSH の中継の取り決めは前の版と同じです。Windows は `win/op-reason/Install-OpReason.ps1` の表に `0.13.0` の行 (MSI・zip・中身の SHA-256) を足して既定の版にし、Linux・WSL は `nix/pkgs/op-reason` の版と sha256 を同じ版にしました。hook の設定 `nix/files/op-reason/hook.json` には `"deny-op": false` を足し、op-reason の hook では `op` の直打ちを止めないようにしました (Windows では、どのホストでも dotfiles の hook `op-guard` が止めるので、中継を使うホストで二重に止めないため。WSL・Linux では効きません)。手引き (`op-reason --skill`) も 0.13.0 のものに写し直ります (`win/README.md` の「op-reason」・`nix/README.md` の「op-reason の新しい版を出したとき」)。反映は、Windows で `dotfiles --self-update apply`、Linux・WSL で `~/dotfiles/setup --self-update --update` です。

## 1.17.0 — 2026-12-22

- **public 語彙の検査の skill `pjp-public-vocab-check` を、Claude Code のほか Antigravity (agy)・Codex CLI にも配るようにしました。** `SKILL.md` の `metadata.pjp-targets: claude` を外し、agy・Codex に配る文を条件ブロック (`@agent`) で書き分けました。検査の CLI は、Windows では hook の口の写し `dotfiles-agy.exe`・`dotfiles-codex.exe` の `public-vocab check|mark`、Linux・WSL・macOS では `~/.claude/hooks/public-vocab-guard.sh` (Claude Code も入れたホストだけ。無ければ dotfiles の clone の `nix/files/claude/hooks/public-vocab-guard.sh`) で打ちます。2 段目の subagent は各 agent のものを使い、立てられなければ自分で読みます。hook `public-vocab-guard` は今までどおり Claude Code にだけ入れるので、agy・Codex の文には、hook が止めないことと、検査をしないと決まったときも 1 段目 (`check`) は流してから出すことを書きました。Claude Code に配る文は、`metadata` の 2 行が消えたほかは変わりません。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

- **Windows の runner の手順 `link-picker` が入れる link-picker の固定版を `0.1.0` から `0.1.2` へ更新しました。** `win/link-picker/Install-LinkPicker.ps1` の表 (`Get-LinkPickerReleases`) に `0.1.2` の行 (`Msi`・`Zip`・`Exe` の SHA-256 と MSI の `ProductCode`) を追加して `-Version` の既定値を `0.1.2` に上げ (`0.1.0` の行は維持)、あわせて `win/link-picker/Install-LinkPicker.Tests.ps1`・`win/link-picker/Test-InstallLinkPicker.ps1`・`win/README.md` の固定版表記を更新しました。反映は、Windows で `dotfiles --self-update apply` (または `dotfiles --self-update apply --steps link-picker`。`link-picker.exe` が起動中で入れ替えられない場合は、窓を閉じてから再実行) です。

- **`nix/release-age.nix` の `exceptions.fromNixpkgs` (`date = "2026-12-15"`) を用いて `neovim` を `0.12.6` から `0.13.0` へ更新し、閉包の脆弱性スキャンで検知された `CVE-2026-152809` (TUI リモート UI クライアントのスタックバッファオーバーフロー) を解消しました。** `nixpkgs` 本体の pin は動かさず、`nixpkgs-exceptions` のみ `2026-12-15` 公開の `nixpkgs-unstable` (`72a34294124e`) へ向けているため binary cache のまま適用されます (普段の pin が `2026-12-15` を越えた時点で消し時の警告が出るため、次回以降の依存更新で例外を外せます)。あわせて、nixpkgs の全ブランチで未修正の `sqlite` `3.54.0` (`CVE-2026-152923`) と `vim` `9.2.1252` (`CVE-2026-151185`) は、到達性と外す条件を明記して `nix/vulnxscan-whitelist.csv` へ受け入れました。反映は Linux・WSL・macOS で `~/dotfiles/setup --self-update --update` です。

## 1.16.0 — 2026-12-22

- **共通の指示 (`nix/files/agents/INSTRUCTIONS.md`) の「public な repo へ出す」節を改定し、各 push 前の語彙・秘密チェック必須と、重い自動テストの CI 委任ルールを明文化しました。** 業務語・private 情報・秘密・チケット ID や URL の混入防止の語彙・秘密チェックは各 push の前に必ずローカルで実施する一方、それ以外の自動テスト (特に重い E2E やフルスイート) は対象 repo の CI 上で同じテストが走るならローカルでの完走を待たず push・PR 作成して CI に任せてよい方針にしました (不要な細かい push は避け、PR 作成時や CI・レビューの直し時にまとめて push します)。あわせて Claude Code の hook `public-vocab-guard` (`nix/files/claude/hooks/public-vocab-guard.sh` と Windows の Rust 写し `win/runner/src/hooks/guard/vocab.rs`・共通試験 `nix/tests/public-vocab-guard.test.sh`)、skill `pjp-hc-child` (`references/common.md`)・`pjp-public-vocab-check` (`SKILL.md`)、`nix/README.md` の記述を揃えました。反映は、Linux で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です (Claude Code の hook の新しい文言は起動し直した会話から効きます)。

- **GitLab CLI (`glab`) を Linux と Windows の両方へ導入する設定を追加しました。** Linux (`nix/`) では新しい switch `dotfiles.glab.enable` (`almost`・`all` で既定 on、`minimum` で既定 off) を追加し、`pkgs.glab` (現行 nixpkgs pin の版 `1.130.0`。`programs.glab` は使わず認証設定は `glab auth login` に任せる) を配置します。Windows (`win/`) では `windowsGlab` (`almost`・`all` で既定 on、`minimum` で既定 off) と `win/glab/Install-Glab.ps1` (winget の `GLab.GLab` 版 `1.140.0` 固定、user スコープの Inno Setup、`--scope user --silent`、HKLM machine スコープ・実行中プロセス検知、`winget pin` 管理)・PowerShell 関数 `Install-Glab`・runner 手順 `glab` (order 97)・`pin-updates` 監視 (`glab`) を追加しました (`nix/groups.md`・`win/runner/groups.json`・`nix/README.md`・`win/README.md`・dotfiles-private の `docs/adr/169_glab_linux_win_20261222T105308JST/README.md`)。反映は、Linux・WSL で `~/dotfiles/setup --self-update --update` (`minimum` ホストで使う場合は `dotfiles.glab.enable = true;`)、Windows で `dotfiles --self-update apply` (`--steps glab` で絞れる。`minimum` ホストで使う場合は `[tools]` に `windowsGlab = true`) です。

- **ハブの panel の正本を出す共通パイプライン (`pjp hub panel push`・`pjp mark panel`・`pjp mark hook stop`) に、Q&A 節 (`type: "qa"`) の差分を private な足し分 (`pjp-skills ticket panel-qa`) へ自動追記する出し先 (`ticketQa`) を追加しました。** hc 端末に `pjp.ticket` があり `pjp-skills` が使える環境で、正本の `qa` 節に 1 件以上の項目があり、かつ Q&A 節だけの指紋 (`open` を除いた項目と Q&A 回答内のミニ絵図の指紋) が最後に同期成功した `qaTicket` と異なるときだけ `pjp-skills ticket panel-qa <TICKET_ID> <panel.json>` を実行します (通常 push や `open` の開閉・他セクションの変更だけでは呼ばず、panel 上で × により項目が消えて空になっても削除は呼びません)。明示 push は 45 秒・`Stop` hook は 20 秒の timeout を設け、古い `pjp-skills` の未対応エラーはバイナリスタンプを `qaSyncMissing` に控えて非エラー終了し、その他の失敗でも `qaTicket` を更新せず次回 push・hook で自動再送し、herdr-app の写し更新や push の終了コード (0) を邪魔しません。あわせて skill `pjp-hc-hub-panel-qa` と `pjp-hc-hub` の `references/panel.md` に自動追記と × 削除時の扱いを補足しました (dotfiles-private の `docs/superpowers/specs/2026-12-21-panel-qa-push-sync-design.md`)。反映は Windows で `dotfiles --self-update apply` (手順 `pjp-tools` が `pjp-mark.exe`・`pjp-hub.exe` を置き直し、skill も配り直します)、Linux で `~/dotfiles/setup --self-update --update` です。

- **ハブの panel (herdr-app の mod `pjp-hub-panel`) を、Linux のハブでも使えるようにしました。** ハブの道具 (`pjp hub panel open`・`pjp hub hello` の panel の行・`pjp mark hook prompt|stop` の知らせ・`pjp hub panel push` の写し) は、panel を使えるハブの条件に PATH の `pwsh` を数えるのを Windows のハブだけにしました (Linux・macOS のハブは panel の手を Bash で打つので、pwsh が無くても開きます。`pjp_core::herdr::panel_blocker`)。mod の会話メモ節は、herdr-app の home の形でマシンを見分け、Linux・macOS では `/` で始まる絶対パスを `path` にして、「開く」「フォルダ」を `sh` から `xdg-open` (無ければ `open`) で打ちます (パスは script の字に埋めず位置引数で渡し、無いパス・安全でない拡張子・開くコマンドの無いマシンを分けて出します。Windows の振る舞いは変わりません。計算は `memo-item.js`、試験は `win/herdr-app/pjp-hub-panel.test.mjs`)。skill `pjp-hc-hub` の `SKILL.md` と `references/panel.md` に、Linux のハブで打つ手 (Bash と jq・`<home>` の決め方・メモのパス) を足しました。反映は、Linux で `~/dotfiles/setup --self-update --update` (道具と skill。mod は `dotfiles.herdrApp.mods.enable` のホストの手順 `bootstrap-herdr-app` が置き直します)、Windows で `dotfiles --self-update apply` (手順 `pjp-tools`・`herdr-app-mods`・skill の手順) です (`nix/README.md` の「herdr-app (Linux) のキーと mod」)。

- **Linux の herdr-app にも、Windows と同じ dotfiles のキーと自作の mod・ハブの印 (pjp-spaces) を配れるようにしました。** 配るのは、ホストのファイルで明示したホストだけです。新しい switch は 2 つで、どちらもグループでは on になりません: `dotfiles.herdrApp.mods.enable` は `win/herdr-app/keys.json` のキー (prefix の `Ctrl+K`・space とタブの移動など) の書き足しと、自作の mod (pjp-prefix・pjp-worktree-remove・pjp-convo-tree・pjp-sidebar-tabs・pjp-hub-panel) を、`dotfiles.herdrApp.hub.enable` はハブの mod pjp-spaces と、同梱の layout main を写した layout pjp-main (sidebar の Spaces を pjp-spaces にし、会話の木・Spaces・Agents をタブで切り替える) を配ります (`hub.enable` を書くと `mods.enable` も付いてきます。herdr-app を入れないホストで書くと評価で止めます)。配るのは setup の新しい手順 `bootstrap-herdr-app` (`nix/scripts/bootstrap-herdr-app.sh`) で、Windows の runner の `herdr-app-mods`・`herdr-app-keys`・`herdr-app-pjp-spaces` と同じ決まり (記録つきのコピー・keys.json への書き足しと控え・初めて作るときの `herdr-app do layout.clone`) と同じ名前と形の記録で、`win/herdr-app/` の同じ中身を `~/.config/herdr-app` に置きます。Windows の runner の試験 (win-runner の CI の Linux) が、本物の mod とキーでこの script と突き合わせます。GNOME は既定で `Ctrl+Alt+←→` をワークスペースの移動に取るので、layout pjp-main のサイドパネルのタブを左右へ送るキーは herdr-app に届きません (ほかのキーは GNOME の既定と重なりません)。反映は、ホストのファイルに `dotfiles.herdrApp.hub.enable = true;` (ハブを持たない desktop は `dotfiles.herdrApp.mods.enable = true;`。`dotfiles.herdrApp.enable` と `dotfiles.herdrCore.enable` も要ります) を書き、herdr-app を一度起こして窓を開いたまま `~/dotfiles/setup --update` です。初めて pjp-main を作るときは、開いている窓の表示が pjp-main に替わります (`nix/README.md` の「herdr-app (Linux) のキーと mod」)。

- **`dotfiles.herdrApp.mods.enable` のホストでは、GNOME のワークスペースを左右へ移るキーを `Ctrl+Alt+←→` から `Ctrl+Super+←→` に替えるようにしました。** GNOME の既定 (`org.gnome.desktop.wm.keybindings` の `switch-to-workspace-left`・`-right`) が `Ctrl+Alt+←→` を取り、layout pjp-main のサイドパネルのタブを左右へ送るキーが herdr-app に届かなかったためです。`Ctrl+Super+←→` は Windows の仮想デスクトップの `Ctrl+Win+←→` と同じ手で、GNOME 50.4 の既定ではどこにも当たっていません。ほかの既定のキー (`Super+PageUp/Down`・`Super+Alt+←→` など) は残します (home-manager の `dconf.settings`。値は `nix/home/modules/herdr-app.nix`)。mods.enable を外すと、home-manager が値を消して GNOME の既定に戻します。反映は `~/dotfiles/setup --update` です (`nix/README.md` の「herdr-app (Linux) のキーと mod」)。
- **ハブの panel (herdr-app の mod `pjp-hub-panel`) の進み具合の木で、畳める行ごとに入れ子の背景の箱を付け、組の切れ目が見えるようにしました。** 段・子・一言を持つ行 (畳める行。閉じていても) は、その行と下の段・一言・子を角の丸い箱で包み、地に前景の色を薄く (不透明度 `0x0c`) 重ねます。子の箱は親の箱の中に重なるので、深いほど地が前景の色に寄り (暗い theme では明るく、明るい theme では濃く)、同じ深さの箱は同じ色になります。畳めない行は左右の余白だけを取って兄弟の印の欄をそろえ、子の印の欄は今までどおり親の ID の頭にそろいます (4 段目からの線を引かない子は、箱の余白の分だけ右へ寄ります)。題の貼り付けは行の高さに箱の上下の余白を入れ、貼り付いた題は、その行と上の行の箱の地を中身と同じ左右の位置に敷いた帯の中に出します。最後の子への縦の線は、箱の上の余白の分も延ばしてつなぎます。開け閉めのボタン・ID を写すボタン・押せる段の hover は、箱の地の上でも見えるよう、raised から前景の色を薄く重ねる色に替えました。mod の試験 `win/herdr-app/pjp-hub-panel.test.mjs` に、箱の入れ子と余白・題の貼り付けの位置・写しの帯・線・色の試験を足しました。反映は Windows で `dotfiles --self-update apply` (mod は手順 `herdr-app-mods` が置き直し、skill `pjp-hc-hub` の文書は skill の手順が置き直します)、Linux で `~/dotfiles/setup --update` (skill の文書だけ) です (`main.js` の頭のコメントの「チケット・進み具合・PR の木」の「箱」・dotfiles-private の `docs/superpowers/specs/2026-12-21-hub-panel-tree-boxes-design.md`)。

- **`ask-reason` を `0.3.0` から `0.4.0` へ版上げし、追加規則 `rules.json` (Playwright Extension 接続許可の 2 段階承認 `playwright-cli-attach`) を WSL と Windows の両方へ配布するようにしました。** `nix/pkgs/ask-reason/default.nix` と `win/ask-reason/Install-AskReason.ps1` の版・ハッシュを `0.4.0` に更新し、`nix/files/ask-reason/rules.json` を追加して、Linux・WSL では `~/.config/ask-reason/rules.json` (`xdg.configFile`)、Windows では `%LOCALAPPDATA%\ask-reason\rules.json` (`win/manifest.toml`) へ配置します (`nix/README.md`・`win/README.md`)。反映は Windows を先に `dotfiles --self-update apply` (手順 `ask-reason`・`files`) で揃えてから、WSL で `~/dotfiles/setup --self-update --update` です。

- **Windows の runner の 2 フェーズの `dotfiles apply` を詰めました (飛ばせる手順を増やし、上流が変えたときの下流の流し方・中断と時間切れの後始末・進み具合を直しました)。** 手順 `t3-hub` と `mise-tools` に、Phase 1 の `check` が揃っていれば Phase 2 の `apply` を飛ばす判定を足しました (前は毎回 `apply` していました。どの手順も判定を書くことを試験で見ます)。Phase 2 で手順が `apply` したとき、その下流の手順 (`winget` の後の winget のアプリ、`openssh` の後の `sshd` など) を一律に `apply` せず、その場で `check` し直して、直すことがあるときだけ `apply` するようにしました。`apply` しても何も変えなかった手順 (ps1・ensure・bootstrap が `-Check` と同じ行を返した・記録の更新だけ) は、下流に確かめ直させません。`pin-updates` は、`check` で GitHub を確かめられなかったとき (オフラインなど) に Phase 2 で問い合わせ直さなくなりました (待ちが倍になりません)。`Install-WinGet` は、並列に確かめる間の winget のキャッシュの版を、runner が版を読んだ winget が `-Exe` と同じときだけ使うようにしました。Ctrl+C・Ctrl+Break・窓を閉じて止めたときも、並列に確かめる間の winget の一時 JSON (`%TEMP%\dotfiles-win-winget-cache-*.json`) を消してから終わります。時間切れで止めるとき、pwsh が打った winget などの子孫も `taskkill /T /F` で一緒に止めます (UAC で昇格した子孫は止められません)。`--jobs` は 1〜16 の整数だけを受けます (17 以上は終了コード 2)。並列に確かめる間 (10 秒ほど出力が出ない間) は、stderr が端末なら進み具合を 1 行で出して、終えたら消します (パイプ・ファイルには出しません。`win/README.md` の「runner を流す」・dotfiles-private の `docs/superpowers/specs/2026-12-18-win-runner-apply-polish-design.md`)。反映は Windows で `dotfiles --self-update apply` です。

- **Windows の runner の並列の check (`--jobs` が 2 以上の `dotfiles check`・`dotfiles apply --dry-run` と、`dotfiles apply` の Phase 1) で、返らずに止まる 3 つの形を、止まらずに runner の不具合として落とすようにしました。** 共有キャッシュの値を初期化している間に、その中から (遠回りでも) 同じ値を引く形 (std の `OnceLock` は返らずに止まります)、winget の同時実行の許しを持っている間に、また許しを取る形 (許しが尽きると止まります)、値を初期化している間に許しを取る形 (取る順は許しが先、値の初期化が後と決めました。逆にすると、許しを持って初期化を待つ thread と輪になり、許しが尽きると止まります) です。今の手順はどれもしませんが、手順を足し直すときの誤りで runner が固まらないようにします。落ちるときは、stderr に `runner の不具合 (直す PR が要る): …` で始まる Rust の panic の文 (どの値か許しかと、`--jobs 1` を付けて流し直せば共有キャッシュと並列を使わずに流せること) が出て、終了コード 101 で終わります。並列で流した手順の出力と締めの表は出ず、`apply` は書き込む Phase 2 に進む前に止まるので、途中まで書いた状態は残りません。あわせて、並列の check の thread が panic したら、ほかの thread は今の手順を終えたところで止まるようにしました (前は、残りの手順を全部流し終えてから落ちていました)。反映は Windows で `dotfiles --self-update apply` です (`win/README.md` の「`--jobs <N>`」)。

- **Windows の Orca のキー設定 `win/orca/keybindings.json` に、Orca が設定画面での割り当てで書き足した `platforms.win32` の `tab.openQuickCommandsMenu` (`Mod+Q`) と `migrations.legacySettings` を取り込みました。** 手元の `%USERPROFILE%\.orca\keybindings.json` と食い違い、`dotfiles apply` の手順 `files` が衝突を出していました。どちらも Windows では同じ `Ctrl+Q` で、効きは変わりません。取り込んだ中身は手元のファイルとバイト列まで同じなので、次の `dotfiles --self-update apply` で衝突が消え、記録だけが更新されます。

- **Rust の道具 (`win/runner`・`nix/pkgs/pjp-tools`・`nix/pkgs/agent-selector`) の `Cargo.lock` の `serde_json` を `1.0.154` から `1.0.157` へ上げ、`osv-scanner` (`cargo-lock-vulns`) の advisory 3 件 (`RUSTSEC-2026-0649`・`RUSTSEC-2026-0650`・`RUSTSEC-2026-0659`) を解消しました。** 反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

- **共通の指示文の「同梱 script の依存ツール」を、公開の skill 置き場 agent-skills で `pjp-nix-flake` から改名した `pjp-dep-tools` に向け、nix flake を mise で用意できないものだけの極小に保つ形に揃えました。** 単体のランタイム・CLI は mise に置き、flake の devShell には mise で入るランタイム・CLI を入れません (CVE の直しが nixpkgs を待ち、1 つ上げるにも nixpkgs ごと動くため)。既存の flake から mise へ移す決め方などの細部は skill に任せます。`nix/README.md`・`win/README.md`・`nix/files/claude/skills/README.md` の skill の名前も新しい名前にし、`nix/files/claude/skills/README.md` の依存の置き場の表で、skill の flake に置くのを mise で用意できないものに絞りました。反映は、Linux・WSL・macOS で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。指示文 (`CLAUDE.md`・`AGENTS.md`) が新しくなり、agent-skills の clone が進んだ上で配り直すので、前に配った `pjp-nix-flake` の写しは消え、`pjp-dep-tools` が置かれます。

- **Windows の dotfiles 段 2（画面設定）を Cua Driver MCP (`cua-driver-rs-v0.73.7`) 経由で Claude Code・Antigravity (`agy`)・Codex CLI の 3 AI 共通に自動操作できる仕組みと、新しい設定グループ `almost` を追加しました。** `nix/lib/groups.nix` の設定グループを `minimum` ⊂ `almost` ⊂ `all` の 3 つに拡張し、`almost` は `all` から Windows の画面操作道具 `windowsCuaDriver` のみを除外したグループ（Linux 側の既定は `all` と同じ、Windows 側は `windowsCuaDriver = false`）にしました (`nix/groups.md`・`win/runner/groups.json`・`nix/home/options.nix`・`nix/lib/host-summary/`)。`windowsCuaDriver = true` のホストでは、新設した `win/cua-driver/Install-CuaDriver.ps1`（SHA-256 検証・UAC 不要・常駐なし・AGPL 拡張なし・6 ファイル展開）と runner 手順 `cua-driver` (order 97) が `%LOCALAPPDATA%\Programs\cua-driver` への配置と Capability Manifest (`%USERPROFILE%\.config\cua-driver\dotfiles-gui.yaml`、UTF-8 BOM なし・LF、`bounded` モード・対象アプリのみホワイトリスト・`--text-only` UIA ツリー限定) の生成・管理を行い、`pin-updates` が `trycua/cua` の `cua-driver-rs-v*` を 7 日猶予で監視します。3 AI へは常時起動を避けた隔離形で配布します: Claude Code (`claude-files`) は `%USERPROFILE%\.claude\agents\pjp-gui-setup.md`、Antigravity (`agy-files`) は `%USERPROFILE%\.gemini\config\agents\pjp-gui-setup\agent.md` にそれぞれ inline MCP 定義つき subagent を配置し、Codex CLI (`codex-config`) は `%USERPROFILE%\.codex\config.toml` に `[mcp_servers.cua_driver_dotfiles]` を `enabled = false` で配置します (`windowsCuaDriver = false` のときは未配置・既存掃除)。あわせて 3 AI 共通の操作レシピ skill `pjp-dotfiles-gui-setup` を追加しました (`win/README.md` の「Cua Driver」・`nix/README.md` の「設定グループ」・dotfiles-private の `docs/superpowers/specs/2026-12-20-win-cua-driver-mcp-design.md`・`docs/adr/168_win_cua_driver_mcp_*`)。反映は Windows で `dotfiles --self-update apply`、Linux・WSL で `~/dotfiles/setup --self-update --update` です。

- **ハブの雛形の指示書を、この repo の中では `AGENTS.template.md`・`CLAUDE.template.md` の名前で置くようにしました。** `nix/pkgs/pjp-tools/crates/pjp-hc-hub/assets/hub/` (と `orca/`・`t3/`) に `AGENTS.md`・`CLAUDE.md` の名前で置いていたため、この repo で雛形を直すエージェント (Claude Code・Codex CLI・Antigravity) が、ハブの決まり (ファイルを作らないなど) を自分への指示として読み込み得ました。`orca/`・`t3/` には `AGENTS.md` だけがあり、Claude Code 向けの `CLAUDE.md` が無い形にも見えていました。`pjp hub init` がハブに書くファイルの名前 (`AGENTS.md`・`CLAUDE.md`) は変わりません。ハブの `AGENTS.md` の末尾の、雛形の場所を示す 1 行だけが新しい名前になります。反映は、Windows で `dotfiles --self-update apply` (道具は手順 `pjp-tools`、ハブは手順 `hc-hub`・`orca-hub`・`t3-hub`) です。作り済みのハブの worktree の `AGENTS.md` は古いまま残り、`pjp hub hello` が !! で出します。

- **Linux・WSL・macOS の switch で作る Rust の道具 (`pjp-tools`・`agent-selector`・`pjp-ghq-pull`) の build で、試験 (`cargo test`) を流さないようにしました。** 3 つの package (`nix/pkgs/*/default.nix`) を `doCheck = false` にし、試験は flake の checks の `pjp-tools-test`・`agent-selector-test`・`pjp-ghq-pull-test` (package を `doCheck = true` に戻したもの。CI の `nix flake check` と手元の `nix flake check`) だけで流します。手元で測ると、何も残っていない状態からの build は `pjp-tools` が 73 秒から 29 秒、`pjp-ghq-pull` が 65 秒から 27 秒、`agent-selector` が 16 秒から 13 秒になりました。置く binary は前とバイトまで同じです。反映は Linux・WSL・macOS で `~/dotfiles/setup --self-update --update` です。Windows の Release の exe は変わりません。

## 1.15.0 — 2026-12-20
- **ハブの panel を、ハブの会話が書く 1 つの正本から、herdr-app の panel と cc-pages の会話のトップの両方へ出すようにしました。** ハブの会話は正本 (`<scratchpad>/hub-panel/panel.json` と、図の `fig/`) だけを書き、`pjp hub panel push --scratchpad <dir>` (新しく足した入口。`pjp mark panel '<正本>'` も同じ) で出します。道具は正本を確かめ (`pjp hub panel check` と同じ検査。誤りがあれば、どこにも出さずに終了コード 1)、進み具合の木に、子の控えの子・子の報告から控えた PR (Orca は子の Orca の worktree と結んだ PR) のうち木に無い行を出す中身にだけ足し、herdr-app のハブでは mod のペインが読む写し (`hub-panel/herdr-app/panel.json`。図は herdr-app の home の `pjp-hub-panel-media/push/` へ中身の指紋の名前で写す) を書き、cc-pages があれば会話のトップにも出します (最後の行が URL)。ターンの終わりの `pjp mark hook stop` は、前に出した時から変わった正本を出し直します (herdr-app のハブでも)。`pjp hub panel open` は herdr-app のハブでは写しを読むまとめのペインを開き (正本を直に読む前の形のまとめは閉じて開き直し)、Orca の会話では cc-pages の会話のトップを Orca のタブで開きます。mod が書く消す印・段を押した印は写しの隣にでき、`pjp hub panel marks --scratchpad <dir>` で読みます。Orca の道具は、正本の木を外して差し替えるのをやめ、ハブの書いた木に足りない行だけを足します。前の形で開いた会話 (mod が正本を直に読む・図が herdr-app の home) はそのまま動きます。反映は、Windows で `dotfiles --self-update apply` (手順 `pjp-tools` が `pjp-hub.exe`・`pjp-mark.exe` を置き直し、skill も配り直します)、Linux は `~/dotfiles/setup --self-update --update` です。

- **ハブの panel (herdr-app の mod `pjp-hub-panel`) の panel.json の欄を確かめられるようにしました。** これまでは JSON として読めるかだけを見ていたので、mod の知らない欄で書いた項目 (メモの項目の中身を `text` に書いたなど) は、mod が黙って捨てて中身が空に出ても気づけませんでした。欄の名前・型・要る欄の決まりを 1 つのファイル (新しい crate `nix/pkgs/pjp-tools/crates/pjp-panel-schema/panel.schema.json`。mod の `panel-schema.js` はその写し) にまとめ、3 か所で同じ検査をします: `pjp hub panel check <panel.json>` が誤り (要る欄が無い・型が違う・知らない type の節) と警告 (決まりに無い欄) を、節と項目の id と欄の名前つきで 1 行ずつ出し (誤りがあれば終了コード 1、警告だけなら 0)、ハブの雛形の Stop の hook (`pjp mark hook stop`) がターンの終わりに同じ検査をして、まだ知らせていない行があれば 1 回だけターンを続けさせ、mod が panel の頭に `⚠` の行を 3 行まで出します。Rust と mod の検査が同じ行を出すかは、両方の試験が同じ見本 (`tests/cases.json`) で確かめ、mod の `main.js` の頭のコメントの欄の名前が決まりと合うかも mod の試験が見ます。skill `pjp-hc-hub` の `references/panel.md` の「panel.json を壊さない」と書く手の雛形・`SKILL.md` の確かめを `pjp hub panel check` に替えました (道具が古いときの `System.Text.Json` の手も残します)。反映は Windows で `dotfiles --self-update apply` (道具は手順 `pjp-tools`、mod は手順 `herdr-app-mods`、skill は skill の手順が置き直します)、Linux で `~/dotfiles/setup --self-update --update` です (`main.js` の頭のコメントの「欄の検査」)。

- **ハブの panel (herdr-app の mod `pjp-hub-panel`) の markdown の文の、日本語の中のインラインコード (`` `! gh auth refresh -h github.com` `` など) で herdr-app 0.1.20 が panic して窓ごと落ち、起動のたびに落ち続けていたのを、mod の側で避けるようにしました。** herdr-app 0.1.20 の TextView (gpui-base 0.12.0) は、インラインコードを折り返しで割らない塊にし、行の末に次の行の頭の約物 (`.` `,` `;` `:` `!` `?` `)` `]` `}` `”` `’` の 2 字まで) と空白をぶら下げます。行がインラインコードの頭で折り返り、中身が約物と空白か空白で始まると、ぶら下げが塊の途中で止まって次の行の折り返しの位置がずれ、ずれた位置が日本語の字の途中に当たると panic します (ペインの幅と字の大きさで、落ちたり落ちなかったりします。gpui-base 0.13.0 で直っています)。mod は markdown の文 (markdown の節・Q&A の答え・メモの detail・問いの本文) と図の説明を TextView に渡す前に、そうしたインラインコードだけを、頭の約物だけの囲みと残りの囲みに分けます (`` `! gh auth` `` → `` `!` `gh auth` ``。字と並びは変わらず、選んで写した字は同じです)。太字・斜体・リンク・`\` の escape・``` と ~~~ のコードは塊にならず、変えません。書き換えは `win/herdr-app/mods/pjp-hub-panel/inline-code.js` にあり、`win/herdr-app/pjp-hub-panel.test.mjs` で確かめます。skill `pjp-hc-hub` の `references/panel.md` の古い mod の見分けの 1 行に `インラインコードの回避` を足し、False の間はそうしたインラインコードを書かないようにしました。反映は Windows で `dotfiles --self-update apply` (mod は手順 `herdr-app-mods` が置き直して herdr-app が読み直し、skill `pjp-hc-hub` の文書は skill の手順が置き直します)、Linux で `~/dotfiles/setup --update` (skill の文書だけ) です (`main.js` の頭のコメントの「インラインコードの回避」)。

- **Orca のハブの会話が、cc-pages の会話のトップを panel にして毎ターン書けるようにしました。** Orca の会話の `pjp mark panel '<panel.json>'` は、ハブの会話が scratchpad に書いた panel.json (herdr-app の panel.json と同じ形) の進み具合の木 (type `work` の節) を、子の Orca の worktree と子に結んだ PR (`orca reference list`・`gh pr view`) から引いたものに差し替え、`cc-pages panel --session <session id> --stdin` で会話のトップ (`/s/<session id>/`) に出します。Orca のハブの雛形には Claude Code の Stop の hook `pjp mark hook stop` を足し、ターンの終わりに同じ形で出し直します (panel を出していない会話・cc-pages が無い・`panel` のサブコマンドが無いときは何もしません)。skill `pjp-orca-hub` に、会話の始めに `orca tab create --url … --split right` で Orca の内部ブラウザのタブに開く手と、毎ターン書く手 (`references/panel.md`) を足しました。反映は、Windows で `dotfiles --self-update apply` (手順 `pjp-tools` が `pjp-mark.exe` を、手順 `orca-hub` が `pjp hub init --flavor orca` で `%USERPROFILE%\o` の雛形を置き直します。hook は、これから切る Orca のハブの worktree から効きます)。cc-pages に `panel` のサブコマンドが入るまでは、`pjp mark panel` は知らせだけを出して何もしません。

- **エージェントが PR を作るときに付ける既定の Assignee と、GitHub の token の置き場を、ホストの値に書けるようにしました。** 既定の Assignee は、Linux ではホストの値の `dotfiles.agents.prAssignee` (`mkHome` の `agents.prAssignee`)、Windows ではホストの値の `[agents] prAssignee` に、`"@me"` か GitHub のユーザー名で書きます (書かなければ `@me`)。値は `~/.local/state/dotfiles/pr-assignee.json` (Windows は `%USERPROFILE%` から同じ相対パス。Windows の runner の新しい手順 `pr-assignee` が書きます) に出し、書いたときだけ Claude Code (`settings.json` の `env`)・`agy-git`・`codex-git`・`herdr-core` へ環境変数 `PJP_PR_ASSIGNEE` を渡します。hook `pr-assignee-nudge` (Linux と Windows) は、期待する Assignee を `PJP_PR_ASSIGNEE` → `pr-assignee.json` → `@me` の順で決め、assignee を付けずに作った PR と、期待する人が `@me` でないのに `--assignee @me` だけで作った PR に、`gh pr edit <URL> --add-assignee <期待する人>` で付ける手を知らせます。GitHub の token (PAT) の置き場は、Linux では `dotfiles.github.tokens`、Windows では `[github.tokens."<GitHub のホスト名>"]` に、GitHub のホスト名ごとの `account` (必須)・`label`・`item` (1Password の参照。token の値は書かない) を宣言すると、全部のホスト (`minimum` も) で `~/.local/state/dotfiles/github-tokens.json` (宣言が無くても `{"hosts":{}}`。Windows は新しい手順 `github-tokens` が書きます) に出します (`pjp token-push` が読みます)。反映は、Linux で `~/dotfiles/setup --self-update --update` (`prAssignee` を書いたマシンで `herdr-core` を使っているなら、hc の core を立て直します)、Windows で `dotfiles --self-update apply` です (`nix/README.md` の「PR に gh の認証ユーザーを assignee で付けさせるフック」「GitHub の token の置き場を宣言する (dotfiles.github.tokens)」、`win/README.md` の「GitHub の token の置き場の宣言 (`[github.tokens]`)」)。

- **Windows の Orca で、`Ctrl+Q` から今の worktree を消せるようにしました。** `win/orca/keybindings.json` で Quick Commands のメニューを開く `tab.openQuickCommandsMenu` を `Ctrl+Q` にし、消すコマンド `pjp child rm-worktree` を足しました。Quick Commands に `pjp child rm-worktree` を載せておくと、`Ctrl+Q` → 選ぶ → `yes` で、表示名・path・branch・止める端末を見せてから、同じ repo の main の worktree の端末で `orca worktree rm --delete-branch` を打ちます (消す worktree の端末からは Orca の CLI が断るため)。未 commit の変更・git に無いファイルがあれば消さずに止まります。terminal・内部ブラウザに focus があっても `Ctrl+Q` は Orca が取ります (端末に XON は届きません)。Orca の `workspace.delete` は、サイドバーの一覧に focus があるときしか効かないので変えていません (2026-12-18 に Orca 1.4.288 のコードで確かめました)。反映は Windows で `dotfiles --self-update apply` の後に Orca を起動し直し、Orca の Settings → Quick Commands に、名前「この worktree を消す」・command `pjp child rm-worktree`・範囲 global を 1 回足します (`win/README.md` の「Orca の Ctrl+Q で worktree を消す」)。

- **`pjp hub compact-guard auto-compact --backend orca` が、Orca 上の Antigravity CLI (`agy`) 端末で常にタイムアウトして `/compact` を送れなかった問題と、送信後の画面読み取りに失敗していた問題を直しました。** `orca terminal read --screen --json` の実機出力 (`result.terminal.tail` の文字列配列) を改行結合で読めるようにしつつ既存の文字列キーへのフォールバックを残し、`orca terminal wait --for tui-idle` の代わりに画面ポーリング (500ms 間隔・最大 30 回、空のプロンプト入力欄と直上に実行中インジケータが無い状態を連続 2 回確認、`result.terminal.status` が `"running"` 以外なら即終了) で idle 判定するようにしました。あわせて `prompt_holds_compact` の判定範囲を最後のプロンプト行から区切り線・フッターまでに絞り、ステータスバーに `/compact` を含む文字があっても誤って追撃 Enter を送らないようにしました。反映は、Windows で `dotfiles --self-update apply` (手順 `pjp-tools` が `pjp-hub.exe` を置き直します)、Linux で `~/dotfiles/setup --self-update --update` です。

- **Windows の runner に、TreeSize Free (ディスクのどこが場所を取っているかを見る道具。winget の `JAMSoftware.TreeSize.Free`) を入っていなければ入れる手順 `treesize` を足しました。** 道具の switch は `windowsTreeSize` で、ほかの版を固定しない winget のアプリと同じく all で on、minimum では off です。インストーラーは inno で、manifest の user スコープと machine スコープのうち winget が既定で user を選ぶので、このユーザーに入ります (UAC の確認は出ません。winget は manifest の `elevatesSelf` を読んで「インストーラーは管理者として実行するように要求します。」と出しますが、user スコープの setup は昇格を求めません)。版は固定しません。有料版の `JAMSoftware.TreeSize` は入れません。反映は Windows で `dotfiles --self-update apply` (TreeSize Free だけなら `dotfiles --self-update` の後に `dotfiles apply --steps treesize`) です (`win/README.md` の「winget のアプリ」)。

- **Windows の runner の手順 `cc-pages` が入れる cc-pages を v0.1.1 から v0.2.0 に上げました。** v0.2.0 は `cc-pages panel` (会話のトップを panel として書く) を足した版で、Orca のハブの `pjp mark panel` が Windows でも panel を出せるようになります。`win/cc-pages/release.json` の版と、amd64・arm64 の zip の SHA-256 を v0.2.0 の Release のものにしました (Release の `.sha256` と、落とした zip から出し直した値が合うことを確かめています)。Linux は main を build するので変わりません。反映は Windows で `dotfiles --self-update apply` (cc-pages だけなら `dotfiles --self-update` の後に `dotfiles apply --steps cc-pages`。新しい exe を置き、動いている serve を止めて起こし直します) です (`win/README.md` の「cc-pages の新しい版を出したとき」)。

## 1.14.0 — 2026-12-18

- **Windows のハブで `pjp child new --on local` (と `restart`) が、名前のアカウント (`~/.claude-<名前>` のハブの既定) の子を立てる前の確かめで `cannot start sh: program not found` で落ちていたのを直しました。** 子のマシンが Windows の手元なら、名前のアカウントの用意を `sh` を使わずに見ます: launcher `claude-<名前>.exe` を PATH か `%LOCALAPPDATA%\dotfiles\bin` で探して絶対パスで起こし、`claude-account` (同じ置き場) があれば `hc exec -- <claude-account> check <名前>` を直に打ち、無ければ `%USERPROFILE%\.claude-<名前>\.credentials.json`・`%USERPROFILE%\.config\claude-accounts\<名前>.env` の有る無しで見ます。止まるときの手は Windows の形で出します。素の claude の子 (`--account default`) も、Windows の手元で `claude-account` があれば、Linux と同じく `claude-account check default` で用意を確かめるようにしました (前は確かめずに立てていました)。skill `pjp-hc-child` の `references/delegate.md` も揃えました。反映は、Windows で `dotfiles --self-update apply` (手順 `pjp-tools` が `pjp-child.exe` を置き直します)、Linux で `~/dotfiles/setup --update` (skill の文書) です。

- **Antigravity CLI (`agy`) の hook に、文脈が長くなったときの早めの警告と、同じ行の繰り返しを止める歯止めと、ハブでの自動の `/compact` を足しました。** 新しい hook のキー `dotfiles-compact-guard` (`pjp hub compact-guard pre-invocation` / `stop`。timeout 10) を、Linux は `bootstrap-agy-hooks.sh`、Windows は runner の手順 `agy-hooks` が `hooks.json` に置きます。どの会話でも、文脈の残りが 25% 以下 (残りが取れなければ 300k tokens 以上) になると段ごとに警告を差し込み、同じ長い行を 3 回続けて出したら止めます。ハブ (`~/o`・`~/h` で、`ORCA_TERMINAL_HANDLE` か `HC_TERMINAL_ID` のある端末) では、`Stop` の後に、間隔と重複を確かめてから、会話が待ちに戻ったところで `/compact` を送ります。残りの % は statusline (Linux の `statusline-command.sh`・Windows の `agy-statusline`) が `${XDG_STATE_HOME:-~/.local/state}/pjp/agy-context/<session_id>.json` に控えます。Windows の手順 `pjp-tools` は、`windowsAgy` のホストにも `pjp-hub.exe` を置くようにしました (`nix/README.md` の「Antigravity (`agy`) の設定と導入」・`win/README.md` の「Antigravity (agy)」)。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **Windows の runner に、Gemini のデスクトップ版 (winget の `Google.GeminiDesktop`) を入っていなければ入れる手順 `gemini-desktop` を足しました。** 道具の switch は `windowsGeminiDesktop` で、ほかの版を固定しない winget のアプリと同じく all で on、minimum では off です。インストーラーは nullsoft の user スコープで、このユーザーに入ります (UAC の確認は出ません)。版は固定せず、Gemini が自分で上がります。サインインは手でします。反映は Windows で `dotfiles --self-update apply` (Gemini だけなら `dotfiles --self-update` の後に `dotfiles apply --steps gemini-desktop`) です (`win/README.md` の「winget のアプリ」)。

## 1.13.0 — 2026-12-18

- **エージェントの共通の指示 (`nix/files/agents/INSTRUCTIONS.md`) に、節「参照する repo を読む前に最新にする」を足しました。** ほかの repo の checkout を読んで答えるときは、読む直前に fetch し、既定の branch にいて変更が無く fast-forward できれば `merge --ff-only` で進めてから読み、それ以外は作業ツリーに触らず `origin/<既定の branch>` を `git show`・`git grep`・`git log` で読みます (fetch が落ちたら、手元の HEAD とその日時を添えて古いかもしれないと答えます)。skill `pjp-hc-hub` の「2. 子を立てずに済むとき」の「checkout を最新にするための `git fetch`・`git pull` は打たない」を、この決まりと `hc exec` で子のマシンの checkout を読むときの打ち方に書き換えました (`pjp-orca-hub`・`pjp-t3-hub` は 2. をそのまま参照します)。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **Windows の sshd の拒否の規則に、tailnet から開ける TCP のポートを、ホストの値で送り元を絞って足せるようにしました。** Windows のホストの値の新しい `[sshd.tailnetTcpPorts]` (ポートをキーに、そのポートに届いてよい送り元 (tailnet の中のアドレスか CIDR) の配列を値にした表) を、runner の手順 `sshd` が `%LOCALAPPDATA%\dotfiles\sshd\tailnet-tcp-ports.json` に写します。`Install-Sshd` (`win/openssh/Install-Sshd.ps1`) はそのポートを tailnet の拒否の規則 `dotfiles-sshd-tailnet-tcp` から外し、ポートごとに、tailnet のうち送り元でないアドレスから来るものと、tailnet と localhost の外から来るものを拒否する規則 (`dotfiles-sshd-tailnet-tcp<ポート>`・`dotfiles-sshd-outside-tcp<ポート>`) を足します。許可の規則は足さず、アプリが作った許可の規則にも触りません。形の違う規則は、新しい規則を仮の名前で作ってから前の規則を消して名前を替えるようにし、作るのに落ちても前の規則が残ります。ポートから外したポートの規則は、tailnet の拒否の規則で塞いでから消します。ポート (頭に 0 を付けない 1〜65535。22 は書けない) と送り元の書けない値は runner が止めます。値を書かないホストの規則と写しは前と 1 バイトも違いません (`win/README.md` の「tailnet から開けるポート」・dotfiles-private の `docs/adr/167_win_sshd_tailnet_tcp_ports_*`)。`[sshd.tailnetTcpPorts]` を書いたホストの値は、この版より前の runner では知らないキーとして止まるので、`[runner] min_version` をこの版にします。反映は、Windows で `dotfiles --self-update apply` (写しを置き、`Install-Sshd -Check` が作り直す規則を出す) の後、PowerShell で `Install-Sshd` を打って揃えます (UAC の確認が 1 回出ます)。

- **Windows の runner の手順 `google-ime` で、Google 日本語入力のユーザー辞書を公開の辞書と非公開の辞書に分けて持てるようにし、公開の辞書 `win/google-japanese-input/dictionaries/Public.tsv` に顔文字の語 (読み「おわた」) を入れました。** 公開してよい語の辞書は、この repo の `win/google-japanese-input/dictionaries/<名前>.tsv` (辞書ツールのエクスポートと同じ形) に置きます。非公開の辞書は今までどおり dotfiles-private の `google-japanese-input/dictionaries/` です。`pjpPrivateRepos` が on のホストは、公開と非公開の辞書を並べて 1 つの `user_dictionary.db` に組み立て、今と同じ判定 (digest・記録・衝突・`--force`) で置きます。同じ名前 (大文字小文字だけが違うものも) の辞書が両方にあれば、何も置かずに止まります。`dotfiles import google-ime` は辞書の名前で書く先を決め、`--into` の checkout の公開の辞書に同じ名前の TSV がある辞書はそこへ、ほか (画面で新しく作った辞書も) は dotfiles-private の clone へ書きます。`pjpPrivateRepos` が off のホストは、前は辞書に触りませんでした。これからは、公開の辞書の語 (読み・単語・品詞で見る) が Windows の辞書に無ければ、同じ名前の辞書 (無ければ作る) に足すだけにします。消したり書き換えたりはしないので、手で作った辞書と語は残り、衝突の ⚠ も出ません。check と dry-run は足す語の数だけを出し、足したら変換サーバーを落とします。Mozc は読みのカタカナをひらがなに寄せ、同じ語を 1 つにまとめるので、読みはひらがなの行だけにしました (`win/README.md` の「Google 日本語入力」)。反映は、Windows で `dotfiles --self-update apply` です。

## 1.12.0 — 2026-12-17

- **ハブの panel (herdr-app の mod `pjp-hub-panel`) の問いのペインに、推奨の選択肢をまとめて選ぶ「全部推奨」ボタンを足しました。** 答えの欄のボタンの組の頭 (「入力欄に入れる」の左) に出し、押すと、推奨 (`recommended`) の選択肢を持つ問いごとに、その選択肢 (2 つ以上あれば先頭) を選びます。推奨の無い問いの選びは変えず、送りも「入力欄に入れる」もしません (答えの文を見てから「送信」か Enter で送ります)。わけの字に選んだ数と、推奨の無い問いがあればその数と札 (`Q2` など) を出し、キーボードは選択肢を押したときと同じく panel に取ります。推奨の選択肢が 1 つも無いときと、送っている間は押せません。選ぶ決まりは `win/herdr-app/mods/pjp-hub-panel/pick-recommended.js` にあり、`win/herdr-app/pjp-hub-panel.test.mjs` で確かめます。反映は Windows で `dotfiles --self-update apply` (mod は手順 `herdr-app-mods` が置き直して herdr-app が読み直し、skill `pjp-hc-hub` の文書は skill の手順が置き直します)、Linux で `~/dotfiles/setup --update` (skill の文書だけ) です。

- **エージェントの共通の指示 (`nix/files/agents/INSTRUCTIONS.md`) の「同梱 script の依存ツール」の順を、mise → nix flake → system に変えました。** mise で入るものは `mise.toml` の `[tools]` に全部の桁まで版を固定して書き (Linux も Windows も)、nix flake は mise で用意できないもの (共有ライブラリ・フォント・system の library に依るもの・nixpkgs にしか無い道具) を Linux で用意するときに使います。install-iac-guard の hook (Linux の `install-iac-guard.sh`・Windows の runner) が install を止めたときの文と、`nix/files/claude/skills/README.md` の「script が外部ツールを要求するとき」の順も揃えました。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

## 1.11.0 — 2026-12-17

- **Windows の runner に、Alt+Tab で Microsoft Edge のタブを表示しない設定を揃える手順 `alt-tab` を足しました。** 新設した `win/alt-tab/Set-AltTab.ps1` (および PowerShell 関数 `Set-AltTab`・テスト `win/alt-tab/Set-AltTab.Tests.ps1`) を `win/manifest.toml` に追加し、runner の手順 `alt-tab` (`order: 99`・いつも on・UAC 不要、`win/runner/src/steps/ensure.rs`) が `HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced` の `MultiTaskingAltTabFilter` (DWORD) を `3` (タブを表示しない) に揃えます。初回変更時の前の値は `%LOCALAPPDATA%\dotfiles\state\alt-tab.previous.json` に保存し (値が無かったときは `null`、既存ファイルは上書きしません)、組織の管理 (グループ ポリシー `BrowserAltTabBlowout`・MDM) がある場合は書き換えずに状態判定・※ 案内します。適用時も `explorer.exe` は強制終了せず、すぐ効かせたい場合のエクスプローラー再起動またはサインアウトし直しを ※ で案内します (`win/README.md` の「Alt+Tab のタブ表示」)。反映は、Windows で `dotfiles --self-update apply` (または `dotfiles apply --steps files,alt-tab`) を流し、開いている PowerShell で `Set-AltTab` を使う場合は `. $PROFILE` で読み直します。

- **ハブの panel (herdr-app の mod `pjp-hub-panel`) に、外部タスク行 (`kind: "task"` / 別名 `"issue"`) と会話メモ節 (`type: "memo"`) を足しました。** `work` の木に外部のタスク管理アイテムを並べられるようにし (`win/herdr-app/mods/pjp-hub-panel/work-task.js` に分離)、`source` 枠チップ・ID コピーボタン・拡張状態チップ・`done` (boolean 優先＋英語/日本語の完了語彙) による自動畳みを備えました。また、会話で出てきたパス・URL・メモを並べる `type: "memo"` 節 (`win/herdr-app/mods/pjp-hub-panel/memo-item.js` に分離) を追加し、`path` / `url` / `text` の自動判定・値コピー・安全なローカルパスだけを開く/フォルダ表示 (`powershell.exe` へコードポイント復元で安全に渡し、データ拡張子ホワイトリストと拡張子なしディレクトリ候補のみ許可して実行系は拒否)・個別 `×`・補足 `detail` トグル・開閉覚え・🔔・貼り付け・ドラッグ選択コピーに対応しました。mod の試験 (`win/herdr-app/pjp-hub-panel.test.mjs`) と skill `pjp-hc-hub` (`SKILL.md`・`references/panel.md`・`references/panel-figures.md`・`assets/panel/sections.json`) の運用手順・古い mod の見分け・見本、`win/README.md`・`.github/workflows/pjp-spaces.yml` も揃えました (`main.js` の頭のコメントの「外部タスク (kind "task")」「メモ (type "memo")」・dotfiles-private の `docs/superpowers/specs/2026-12-17-pjp-hub-panel-external-tasks-and-memo-design.md`)。反映は Windows で `dotfiles --self-update apply` (mod は手順 `herdr-app-mods`、skill は skill の手順が置き直します)、Linux で `~/dotfiles/setup --self-update --update` です。

- **Windows に配る Orca の keybindings.json で、tab の移動に `Ctrl+Tab` (右へ)・`Ctrl+Shift+Tab` (左へ) を足しました。** `win/orca/keybindings.json` の `tab.nextAllTypes`・`tab.previousAllTypes` に足したので、terminal のタブも内部ブラウザのタブも並びの順に動きます (今の `Ctrl+↑↓` も残ります)。Orca の既定で `Ctrl+Tab` を使う `tab.previousRecent` (最近使ったタブへの切り替え) は、同じキーで先に動くので外しました。terminal で効くのは、Orca の設定の「Shortcuts in terminal」が既定の「Orca first」のときです (2026-12-15 に Orca 1.4.286 のコードで確かめました)。反映は Windows で `dotfiles --self-update apply` の後、Orca を起動し直します (`win/README.md` の「Orca の keybindings.json」)。

- **Dev Tracker が無効で `cc-pages` が有効なホスト (`!devTracker && ccPages`・Windows は `!devTracker && windowsCcPages`) で、`cc-pages` を簡易タスク管理として使う 3 択分岐・skill 制御・ハブ連携・HTTPS 取得を追加しました。** 新設した `nix/files/agents/INSTRUCTIONS.cc-pages-tracker.md` を含め、Linux (`nix/lib/agent-render.nix`・`nix/home/modules/{claude,agy,codex}.nix`) と Windows (`win/runner/src/steps/{claude,agy,codex}_files.rs`) の 3 エージェント (Claude Code・Antigravity・Codex) 共通で、共通指示の末尾連結を `devTracker` (`INSTRUCTIONS.dev-tracker.md`) / `!devTracker && ccPages` (`INSTRUCTIONS.cc-pages-tracker.md`) / それ以外 (連結なし) の 3 択にしました。あわせて、skill `pjp-cc-pages-tracker` の有効/無効を同じ条件で自動制御します (Linux は `claude-skill-overrides.json` と agy・Codex の `disabledSkills`、Windows は `claude-skill-overrides` と agy・Codex の `disabled_skills`。`win/runner/tests/claude_parity.rs` で Nix との一致を検証)。`nix/files/claude/hooks/nix-managed-guard.sh` の案内文にも `INSTRUCTIONS.cc-pages-tracker.md` を追記しました。公開ハブ・子土台 (`pjp-hc-hub/SKILL.md`・`pjp-hc-child/references/common.md`) では `<!-- @host: devTracker -->` / `<!-- @host: privateSkills -->` による出し分けで、Dev Tracker 無効ホスト向けの `cc-pages status` / `link`・`cc-pages new --mode standalone` 連携を追記しました。さらに `nix/scripts/bootstrap-cc-pages.sh` は public OSS としての実態に合わせて資格情報不要の HTTPS (`https://github.com/pollenjp/cc-pages.git`、既存 SSH origin も fetch 時に読み替え) で取得するように改め、`nix/home/modules/cc-pages.nix`・`nix/home/options.nix`・`nix/README.md`・`win/README.md` の説明を揃えました。反映は、Linux で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

## 1.10.0 — 2026-12-17

- **skill と共通指示の条件ブロックの render を、Rust の crate `pjp-render` (`nix/pkgs/pjp-tools/crates/pjp-render`。`pjp render`) の 1 つの実装にまとめ、`@host` の条件 `privateSkills`・`devTracker`・`<!-- @private -->`・`<!-- @include: … -->`・ブロックの入れ子と、private な skill から public な写しを作る `pjp render export-public` を足しました。** 前は Linux の `nix/scripts/agent-render.sh` (awk)・Nix の `nix/lib/agent-render.nix`・Windows の runner の 3 つが同じ文法を別々に読んでいました。`agent-render.sh` は `pjp-render` を呼ぶ薄い口になり (自分の source (dotfiles の checkout・固定した commit) の `pjp-render` を nix で作って控え、PATH の exe より先に使います。checkout からは commit の tree か、git が追うファイルだけを写して作り、gitignore した build の残りを store に写しません。nix が無いときだけ PATH の exe を使います)、`agent-render.nix` は render せず、home-manager の build のときに `pjp-render` を打つ derivation を作ります (どの skill を置くかの `metadata.pjp-targets` だけは評価で読む `nix/lib/skill-targets.nix`)。agy・Codex の AGENTS.md の大きさの上限は build で確かめます。Windows の runner は crate を path で読み、重複していた parser と rule の変換を外しました。runner の Release の key は `win/runner/release-key-paths.txt` に並べたパス (`win/runner`・pjp-render の crate・その crate が値を継ぐ workspace の `nix/pkgs/pjp-tools/Cargo.toml`) の git の object から作り (1 つならその hash、2 つ以上なら行をつないだ字の SHA-256 の頭 40 字。`.github/scripts/tree-key.sh`)、pjp-render を直すと runner の exe も作り直します。`pjp-tools` は、エージェント (Claude Code・agy・Codex) のどれかを使うホストにも入ります (Windows の zip にも `pjp-render.exe` が入ります)。agent-skills-private の `SKILL.md` に `metadata.pjp-public-export: true` がある skill は、agent-skills に同じ名前があっても、setup と runner が警告を出さずに private の方を配ります。`check-claude-frontmatter.sh` は `pjp-public-export` を確かめ、展開をホストの値の組み合わせ全部と private・public の全部で見ます (`nix/files/claude/skills/README.md` の「3 エージェント向けの条件分岐と対象指定」・dotfiles-private の `docs/superpowers/specs/2026-12-16-pjp-render-design.md`)。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

## 1.9.0 — 2026-12-17

- **`pjp hub hello` から、Notion のコメントを会話へ届ける見回り役 (`pjp-hubd`) の行を外しました。** 見回り役はやめたので、private な足し分のあるホストでも `hc ls --label pjp.role=hubd` を打たず、herdr-app・Orca・T3 Code のどの会話でも見回り役の行を出しません (見回り役が動いていなくても NG や !! になりません)。`pjp mark hook` と panel は、`<hc …>` の札で届いた発言を中身によらずユーザーの発言でないとみるようにしました (前は中身が `[Notion のコメント]` で始まる札だけをユーザーの発言とみていました)。skill `pjp-hc-hub`・`pjp-orca-hub` の見回り役の文も外しました。反映は、Windows で `dotfiles --self-update apply` (pjp-tools の exe は手順 `pjp-tools` が置き直します)、Linux で `~/dotfiles/setup --update` です。

- **Codex CLI の composer の submit から Ctrl+Enter を外しました。** 部分管理する `[tui.keymap.composer]` の値を `submit = ["enter", "ctrl-enter"]` から `submit = "enter"` にしました (`queue = "tab"` はそのまま)。Windows の herdr-app の上の `codex.exe` では、改行を含む文 (メモ帳に保存した CRLF の文など) を貼ると、行の区切りが ConPTY を通って Ctrl+Enter のキーとして届き、submit に Ctrl+Enter があると 1 行ごとに別の入力として送られていました。外すと Codex の既定どおり改行として入り、貼った文が 1 つの入力に残ります。Linux は貼り付けが bracketed paste で届くので当たりませんが、値をそろえました。前の値の `config.toml` (`submit = ["enter", "ctrl-enter"]`) も、この 2 キーだけ書き換えます (他のキーとコメントは残します)。反映は、Windows で `dotfiles --self-update apply` (手順 `codex-config`)、Linux で `~/dotfiles/setup --update` (`bootstrap-codex-config.sh`) です。動いている Codex には効かないので、起こし直してください。

- **Claude Code が素の `ntn` を打とうとしたときと、ntn の認証の失敗が出たときに、Notion の認証の決まりを読むよう知らせる hook (ntn-auth-nudge) を足しました。** `pjp notion-profile ntn …`・`pjp notion-profile exec -- …` で包むと、このマシンに Notion の API キー (`PJP_NOTION_TOKEN_<名前>`) があれば API キーで動きますが、素の `ntn` は ntn login だけを見るので、API キーのあるマシンでも「ntn login していない」で落ち、要らない ntn login をユーザーに頼むことになります。そこで、PreToolUse ではコマンドの語として素の `ntn` があるとき (包んだもの・`ntn whoami`・版と help・`command -v ntn`・commit の message に書いただけのものは数えない)、PostToolUse・PostToolUseFailure では出力に `Failed to create keychain entry`・`No auth token (found) for the current workspace` があるとき (中で ntn を呼ぶ道具の失敗も) に、skill `pjp-notion-profile` の節「ntn login を頼む前に」を読むよう 1 文で知らせます (止めません)。同じ会話ではそれぞれ 1 回だけ出し (`~/.local/state/pjp-ntn-auth-nudge/` の印)、skill の無いマシン・`skillOverrides` で止めたマシンでは黙ります。Linux は `nix/files/claude/hooks/ntn-auth-nudge.sh` を home-manager が置き、`bootstrap-claude-hook.sh` が登録します。Windows の Claude Code には Rust に写したもの (`win/runner/src/hooks/ntn_auth_nudge.rs`) を、手順 `claude-hook` が `Bash|PowerShell` に登録します (PowerShell の tool の `ntn.exe` も読みます)。bash の版の試験 (`nix/tests/ntn-auth-nudge.test.sh`) をそのまま Rust の口にも流します。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です (効くのは新しい Claude Code の会話から)。

- **Windows 側の定常 `dotfiles apply` を 2 フェーズ方式 (Phase 1: 全件並列 Check → Phase 2: 差分あり・要実行手順のみ従来の直列 Apply) で高速化しました。** `dotfiles apply` (`--jobs` が 2 以上。既定は CPU コア数に応じた 4〜6) は、まず Phase 1 で共有キャッシュ (重複環境確認キャッシュ・`winget` 一括事前取得 JSON・`pin-updates` 先行投入) を使って選択された手順を並列 `Mode::Check` 実行し、Phase 1 終了時に共有キャッシュと一時 JSON ファイルを確実に破棄 (および子プロセスから `DOTFILES_WINGET_CACHE_FILE` を除去) してから、Phase 2 で差分あり・記録更新が必要・`--force` 対象・先行 Apply の下流依存・常時実行が必要 (`pjp`・`google-ime`) な手順だけを従来の `order` + `<id>.sh` 順・直列・リアルタイム出力で `Apply` します。`Step` トレイトに明示的な安全性契約 (`apply_decision`・`apply_after_steps`・`always_runs_in_apply`。既定は保守的に常に `Run`) を設け、各手順の実装を精査したうえで、UAC・`winget`・MSI・レジストリ `PATH`・`settings.json` 等の書き込み競合を防ぎ、`rerun_after` (例: `openssh` 後の `git-config`) や終了コード・締めの表の整合を維持します。問題があれば `dotfiles apply --jobs 1` で共有キャッシュを使わない従来の 1 フェーズ直列実行へ戻せます (`win/README.md` の「runner」、dotfiles-private の `docs/superpowers/specs/2026-12-16-win-runner-two-phase-apply-design.md`)。反映は、Windows で `dotfiles --self-update apply` を流します。

## 1.8.0 — 2026-12-16

- **`pjp child send`・`pjp child report` とハブの panel の「送信」・段の「送る」が、送った文が相手の入力欄に残っていれば Enter だけを入れ直すようにしました。** Windows の Codex は、`hc send` が貼った文に続く Enter を改行として飲み込み、文が入力欄に残ることがありました (長い文で毎回)。送った後に `hc get` で端末を見て、確認の画面 (blocked) でなければ `hc read --lines 0` で画面を読み、最後のプロンプトの行 (`›`・`❯`・`>`) から下に送った文の末尾 (長い文は `[Pasted …` の置き字も) があれば `hc keys <端末> enter` を押します。押すのは 2 回までで、押すたびに見直し、文は送り直しません。入れ直して届いたら、そう 1 行添えます。2 回押しても残れば終了コード 1 (panel は送れなかったわけ) で止まります。`hc send` の返りの `started` は、作業中の相手へ送ると文が残っても true になるので、見分けに使いません。見分けは `nix/pkgs/pjp-tools/crates/pjp-hc-child/src/deliver.rs` と `win/herdr-app/mods/pjp-hub-panel/send-check.js` にあり、どちらの試験も同じ見本 (`deliver/composer.json`) を読みます (skill `pjp-hc-child` の `references/delegate.md` の「送った後の確かめ」、`pjp-hc-hub` の `references/panel.md`)。反映は、Windows で `dotfiles --self-update apply` (pjp-tools の exe と mod は手順 `pjp-tools`・`herdr-app-mods` が置き直します)、Linux で `~/dotfiles/setup --update` です。

- **ask-reason を 0.3.0、op-reason を 0.12.0 に上げ、ask-reason の MSI でスタートメニューのショートカットも入れるようにしました。** Windows は `win/ask-reason/Install-AskReason.ps1` と `win/op-reason/Install-OpReason.ps1` の固定した版 (MSI・zip・中身の SHA-256) を新しい版にし、ask-reason の MSI の Feature を `Core,PathExe,StartMenuShortcut` にしました (0.2.0 以前の版を名指ししたときは `Core,PathExe` のまま)。Linux・WSL は `nix/pkgs/ask-reason`・`nix/pkgs/op-reason` の版と sha256 を同じ版にしました (`win/README.md` の「ask-reason」「op-reason」・`nix/README.md`)。反映は、Windows で `dotfiles --self-update apply`、Linux・WSL で `~/dotfiles/setup --self-update --update` です。

- **Windows の runner が、go を mise のグローバルの設定で、固定した版 (1.27.4) で入れるようにしました。** `win/mise/dotfiles-tools.toml` (`[tools] go = "1.27.4"`) を `%USERPROFILE%\.config\mise\conf.d\dotfiles-tools.toml` に配り、新しい手順 `mise-tools` (order 98。いつも on) が `mise install go@<版>` で入れます。`dotfiles check` は入っているかと固定した版が入っているかを確かめ、`mise use -g` で `config.toml` に書いた版が勝っているとき・mise の `minimum_release_age` (9d) を過ぎた新しい版があるときは ※ で知らせます。go は shims (`%LOCALAPPDATA%\mise\shims\go.exe`) から PowerShell と Git Bash で引けます (`win/README.md` の「mise で入れる道具 (go)」・dotfiles-private の `docs/superpowers/specs/2026-12-16-win-go-mise-design.md`)。反映は、Windows で `dotfiles --self-update apply` (昇格していない PowerShell で) の後、新しい端末で `go version` を打ちます。

- **ハブの panel (herdr-app の mod `pjp-hub-panel`) の進み具合の木の段に、押すと選択肢のボタンが並ぶ欄 `choices` を足し、dotfiles を当てる段に `apply-all`・`apply-single`・`apply済み` の 3 つを出すようにしました。** 段に `choices` (`[{ "label": "<ボタンの字>", "answer": "<送る文>" }]`) があると、panel はその段を押せる札にし、押すと段の下に選択肢のボタンと「やめる」の箱を出します。ボタンを押すと、確かめを挟まずにその `answer` を、ほかの段の `answer` と同じく `hc send` でハブの端末へ送ります。`choices` のある段は `answer` を見ず、merge の段の `answer` も作りません。押した印 (`panel.steps.json`) には `choices` (選択肢の `answer` の並び) を足し、`answer` は送れたときだけ選んだものを書きます (選ばずに離れた印は、ハブは拾いません)。読み方は新しい `win/herdr-app/mods/pjp-hub-panel/step-choices.js` に分け、mod の試験 `win/herdr-app/pjp-hub-panel.test.mjs` に足しました。skill `pjp-hc-hub` の `references/panel.md` に、`choices` の書き方 (「段の選択肢 (選んで送る)」)・dotfiles を当てる段の 3 つ (`/pjp-dotfiles-apply-all`・`/pjp-dotfiles-apply-single <マシン>` (Windows の直しは `local`、1 台に決まらなければ引数なし)・`<名札> dotfiles の反映 -> 当てた`) と届いたときの扱い (「dotfiles を当てる段」。`/` で始まる `answer` は札の無い発言として届き、slash command として流れる。流れ終えたら段を done にする)・選択肢の段の押した印を拾わないこと・古い mod の見分けの 1 行の `段の選択肢` を書き、「済にする」手が `choices` の段も済ませ、同じ `answer` の段を全部済ませるようにしました (`SKILL.md` と `win/README.md` も)。反映は Windows で `dotfiles --self-update apply` (mod は手順 `herdr-app-mods`、skill は skill の手順が置き直します)、Linux で `~/dotfiles/setup --update` です (`main.js` の頭のコメントの「段の選択肢」)。

- **T3 Code の会話の集約ハブを、herdr-app と hc のハブ `~/h` から分け、`~/t3-hub` にしました。** ハブの道具 `pjp hub init`・`check` に `--flavor t3` を足し、既定の場所を `~/t3-hub`、`git config pjp.hub.skill` を `pjp-t3-hub` にして、T3 Code 用の雛形 (`nix/pkgs/pjp-tools/crates/pjp-hc-hub/assets/hub/t3/`。AGENTS.md の入口で `pjp hub hello` を打ち skill `pjp-t3-hub` を読ませ、hook は `pjp hub guard` だけ) を書きます。`pjp hub hello` は T3 Code の会話 (env に `T3CODE_THREAD_ID` があり `HC_TERMINAL_ID` が無い) に T3 Code のハブを求め、`~/h` の worktree で開いた T3 Code の会話ではハブの行を !! にして、T3 Code の画面で `~/t3-hub` をプロジェクトに足す手と、無いときの作り方を添えます。`~/h` の雛形の AGENTS.md からは T3 Code の入口を外しました。`pjp hub guard` の止める理由の文は、T3 Code のハブでは `pjp-t3-hub` の手順 (T3 につないだマシンに `t3_thread_launch` で立てる子のスレッド) を指します。Windows の runner に、`%USERPROFILE%\t3-hub` を `pjp-hub.exe init --dir %USERPROFILE%\t3-hub --flavor t3` で作る手順 `t3-hub` (order 98。道具の switch は `windowsT3Code` と `herdrHub`) を足しました。T3 Code にハブを足すのは手で、ハブを作ったときに ※ で知らせます。`t3` を知らない前の版の `pjp-hub.exe` は、設定の誤りでなく前の版と出します。反映は、Windows で `dotfiles --self-update apply` (道具は手順 `pjp-tools`、ハブは手順 `t3-hub`) の後、T3 Code の画面で `~/t3-hub` をプロジェクトとして足します (`win/README.md` の「T3 Code のハブ (~/t3-hub)」・dotfiles-private の `docs/superpowers/specs/2026-12-16-t3-hub-split-design.md`)。

- **Windows の runner に、link-picker (リンクを押すたびに、開くブラウザの profile と仮想デスクトップを選ぶ窓を出す自作の OSS) を入れて揃える手順 `link-picker` を足しました。** 道具の switch `windowsLinkPicker` (グループ all で on、minimum で off) のホストで、手順 `link-picker` (order 97。`win/link-picker/Install-LinkPicker.ps1`) が v0.1.0 の per-user の MSI を GitHub の Release から落とし、SHA-256 を確かめてから `msiexec /i … /qn /norestart` で入れます (UAC は出ません)。版・MSI と zip の SHA-256・中の `link-picker.exe` の SHA-256・MSI の ProductCode を ps1 の表で固定し、入っている exe と登録の版が固定した版で部品も揃っていれば何も打ちません。同じ版の別の build (PR の CI の MSI など) は `/x` せずに MajorUpgrade で固定した build に上げ、同じ build で部品を変えるときと新しい版から下げるときだけ先に `/x` で外します。開いている link-picker の窓があれば入れ替えずに止まります。Windows Installer を使えない PC は、ホストの値の新しい `[linkPicker] installMethod = "zip"` で、zip の `link-picker.exe install` で入れます (`desktopShortcut`・`userPath` で MSI の任意の部品も足せます)。既定のブラウザは替えず、入っている exe の `--settings check registered=on default-browser=on` で確かめ、違えば揃っている扱いのまま ⚠ (人が **設定 → アプリ → 既定のアプリ** で Link Picker を選ぶ) で知らせます。PowerShell の `Install-LinkPicker` も足しました。CI の `link-picker-msi` が、GitHub の Windows の runner で MSI と zip を本当に入れて試します (`win/README.md` の「link-picker」)。`windowsLinkPicker`・`[linkPicker]` を書いたホストの値は、この版より前の runner では知らない道具・キーとして止まるので、`[runner] min_version` をこの版にします。

## 1.7.0 — 2026-12-16

- **ハブで release の要る repo の PR を merge するとき、merge するかと別に「merge の後に release まで行うか」を毎回聞くようにしました。** skill `pjp-hc-hub` の `references/panel.md` に、merge を問いのペインで聞くときは 2 つ目の問い (answer は `dotfiles#12 release -> する`・`… -> しない`) を並べ、段 `merge` の札で頼まれたときは merge の後に release の問いを出す決まりを書きました。段の札は今までどおり merge だけを送り、merge の承認を release の承認として受けません。release の要る repo かの見分けと進め方は agent-skills の skill `pjp-release` に任せ、release する答えが届いたら、ハブは子にその手で頼みます (`SKILL.md` の 3. にも 1 行)。hc の pack の入口 `pjp-pack-hc` の目録にも `pjp-release` を載せました (主の入口は repo の手入れの pack)。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **Windows の Claude Code で、この repo の作業中に Bash・PowerShell を打つたびに `PreToolUse:Bash hook failed` が出なくなりました。** repo の `.claude/settings.json`・`.codex/hooks.json`・`.agents/hooks.json` の PR の関門の登録を、agent-skills の `pjp-ref-review-builder` の今の版の `hook-config` で書き直しました。登録の command は、`python3` が動かないホスト (Windows の WindowsApps の stub) では `pr_gate.py` を起こさずに黙って通し (Windows では runner が配る hook の exe `ref-review-gate` が門を持ちます)、Claude Code の matcher は `Bash|PowerShell` になりました (`check-hook --agent claude` が ok を出します)。あわせて `pr_gate.py` を雛形の今の版に写し直し、runner の試験が見る写した元の sha256 (`PORTED_SHA256`) を直しました (止める・通すの見分け・印・止める文は変わっていません)。repo の設定なので、反映は pull して Claude Code を起こし直すだけです。

- **Windows の Claude Code でも、repo の ref-review の skill の PR の関門 (印の無い commit で `gh pr create`・`gh pr new`・`gh pr ready` を止める) が効くようにしました。** 関門の本体は repo の skill の `scripts/pr_gate.py` で、repo の `.claude/settings.json` が python3 で起こしますが、Windows には本物の python3 が無い (WindowsApps の stub だけ) ので動いていませんでした。同じ見分けと同じ印を Rust に写し、runner の exe (`dotfiles-claude.exe claude-hook ref-review-gate`) に持たせ、手順 `claude-hook` が `~/.claude/settings.json` の `PreToolUse` の `Bash|PowerShell` に登録します。Claude Code の project に `.claude/skills/*/scripts/pr_gate.py` と `SKILL.md` があれば効き、止めるもの・通すもの (包むコマンド・`bash -c`・`pwsh -Command`・heredoc・`cd` の先の repo・`REF_REVIEW_SKIP` (PowerShell では `$env:REF_REVIEW_SKIP='<わけ>';`)・`--head` の branch)・印 (git の共通ディレクトリの下の `ref-review/<skill>/<SHA>.json`)・止める文 (印の付け方のほか) は `pr_gate.py hook --agent claude` と同じです。印は同じ exe の `dotfiles-claude.exe ref-review mark|status` で、python3 なしで付ける・見ることができます (止める文が Git Bash と PowerShell の打ち方を出します)。確かめられなかったとき (git が無いなど) は止めずに知らせます。写しが元と食い違わないよう、runner の試験が元の sha256・定数の表を比べ、Linux の CI が同じ入力 (見本と、組み合わせて作った数千のコマンド) を元の python3 にも流して突き合わせます。あわせて、この repo の `pr_gate.py` を agent-skills の雛形の今の版 (PowerShell の tool も見る) に写し直し、`AGENTS.md` と skill `pjp-dotfiles-ref-review` に Windows での印の付け方を書きました (`.claude/settings.json` の登録は変えていません)。反映は、Windows で `dotfiles --self-update apply` (手順 `claude-files`・`claude-hook`) で、起動し直した Claude Code から効きます。決めたことは dotfiles-private の ADR 165 (`docs/adr/165_win_ref_review_gate_*`) です。

- **Windows の Claude Code にも、解説動画の念押し (video-offer-nudge) と言語の skill の念押し (lang-nudge) を入れました。** Linux の `nix/files/claude/hooks/video-offer-nudge.sh`・`lang-nudge.sh` を、runner の hook の口 `dotfiles-claude.exe` に Rust で写し (`win/runner/src/hooks/video_offer_nudge.rs`・`lang_nudge.rs`)、手順 `claude-hook` が `settings.json` に登録します (video-offer-nudge は PostToolUse の Write と、`gh pr create` で絞った Bash・PowerShell、lang-nudge は PreToolUse の `Bash|PowerShell`)。文と、知らせる・黙る場面は bash の版と同じで、bash の版の試験 (`nix/tests/video-offer-nudge.test.sh`・`lang-nudge.test.sh`) をそのまま Rust の口にも流します。Windows だけの足しとして、PowerShell の tool で打った `gh pr create` と、作り始め・依存を足すコマンド (PowerShell の書き方で読み、`cargo.exe`・`npm.cmd` も) も読み、Write のパスの `\` を `/` と読みます。Windows には解説動画を聞かずに作り始める設定を置く手順が無いので、いつも作るかを聞く側です。Windows の Claude Code・Antigravity・Codex の冒頭 (`win/claude-code/CLAUDE.windows.md`・`win/agy/AGENTS.windows.md`・`win/codex/AGENTS.windows.md`) には、Git Bash は zoneinfo を持たず `TZ=Asia/Tokyo` が黙って UTC になるので、日本時間は `TZ=JST-9` か PowerShell の `Get-Date` で出す、の 1 行を足しました。`win/README.md` の「Claude Code の設定」の hook の表も揃え、表の途中に入っていた agy・Codex の表を hook の表の後ろへ移しました。反映は、Windows で `dotfiles --self-update apply` です (効くのは新しい Claude Code の会話から)。

- **ハブの panel (herdr-app の mod `pjp-hub-panel`) の進み具合の木で、merge を待つ段を押して merge を頼めるようにしました。** label が `merge` (前後の空白を除き、大文字小文字を問わない) で `state` が `active` の段に `answer` が無ければ、panel がその行と下 (深さを問わない `children`) の open の PR の行の `id` から `answer` (`dotfiles#12 -> merge して`。2 本以上なら `・` で並べる) を作り、押せる札にします。押して「送る」と、ほかの段の `answer` と同じく `hc send` でハブの端末へ届きます。draft の PR・`id` の無い PR は数えず、open の PR が無ければ押せないままです。ハブが `answer` を書いた段は、その `answer` のままです。計算は新しい `win/herdr-app/mods/pjp-hub-panel/merge-step.js` に分け、mod の試験 `win/herdr-app/pjp-hub-panel.test.mjs` に足しました。skill `pjp-hc-hub` の `references/panel.md` に、merge の段の決まり・届いた `… -> merge して` を merge の承認として受ける手・問いのペインで聞くのとの使い分けを書き、押した印 (`panel.steps.json`) を拾う PowerShell が mod の作った `answer` も拾うようにし、古い mod の見分けの 1 行に `merge の段` を足しました (`win/README.md` の拾う手も同じ)。反映は Windows で `dotfiles --self-update apply` (mod は手順 `herdr-app-mods`、skill は skill の手順が置き直します)、Linux で `~/dotfiles/setup --update` です (`main.js` の頭のコメントの「merge の段」)。

- **Windows の runner の `dotfiles check`・`dotfiles apply --dry-run` と `dotfiles --self-update` を並列に流すようにしました。** `check`・`apply` に `--jobs <N>` (既定は CPU の論理コア数に応じた 4〜6。`--jobs 1` で前の直列、`0` や整数以外は終了コード 2) を足し、手順ごとの出力を別のバッファに集めてから決まった順 (`order`・`<id>.sh` 順) で出すので、出力・締めの表・終了コードは直列のときと同じです。`check`・`apply --dry-run` の 1 回の実行の中では、重なっていた読むだけの確かめ (ユーザーの PATH・ユーザー環境変数・`$PROFILE`・`ask-reason`・`hc`/`herdr-app` の版と skill・`gh auth token`・`git status` など) と `winget` の一括の照会 (`winget --version`・`winget list`・`winget pin list`) を共有のキャッシュに集め、`winget` のキャッシュは一時の JSON (`DOTFILES_WINGET_CACHE_FILE`) で `-Check` の PowerShell に渡します (変数が無い・読めないときは前と同じく `winget` を直に打ちます)。`apply` の本番は直列のままで、キャッシュを使いません。`dotfiles --self-update` は 4 つの repo の `git fetch` を並べて流します (fast-forward と出力は前の順)。使い方は `win/README.md` の `--jobs` の行です。反映は、Windows で `dotfiles --self-update apply` です。

## 1.6.0 — 2026-12-15

- **Windows の runner に、Tailscale を無人運転 (Run unattended) にするシステムポリシーを、ホストの値で選んだマシンだけ書く手順 `tailscale-unattended` を足しました。** 無人運転が off の Windows では、Tailscale はログオンしたユーザーのタスクトレイの Tailscale がつなぐまで tailnet につながらず、再起動の後にログオンするまで、tailnet と localhost だけで受ける sshd にも hc にも届きませんでした。ホストの値の新しい `[tailscale] unattended = true` (道具の switch でなく値なので、書かなければ false で、グループ all でも false。効くのは `[tools] windowsTailscale` が on のとき) のマシンだけ、新しい手順 `tailscale-unattended` (order 98。`win/tailscale/Set-TailscaleUnattended.ps1`) が `HKLM\SOFTWARE\Policies\Tailscale` の `UnattendedMode` を `always` にし (値が無いときだけ書く。UAC の確認が 1 回出る)、`tailscale syspolicy reload` で Tailscale に読み直させます (Tailscale のサービスは再起動しないので、Tailscale 越しの接続は切れません)。tailscaled がポリシーを prefs の `ForceDaemon` に当て、次に Windows を起こしたときからログオンの前につなぎます。`always` の間は、タスクトレイの Tailscale のメニューから「Run unattended」が消えます。false に戻すと、dotfiles が書いた値だけを外します (書いた記録は `%LOCALAPPDATA%\dotfiles\state\tailscale-unattended.previous.json`。外しても無人運転そのものは on のまま残るので、切るならタスクトレイで外します)。組織の管理 (グループ ポリシー・MDM) や手で書いた値は、書き換えも外しもせずに知らせます。PowerShell の `Set-TailscaleUnattended [-Unattended always|unset] [-Check]` でも流せます (`win/README.md` の「Tailscale の無人運転」。dotfiles-private の `docs/adr/166_win_tailscale_unattended_*`)。`[tailscale]` を書いたホストの値は、この版より前の runner では知らないキーとして止まるので、`[runner] min_version` をこの版にします。反映は、Windows で `dotfiles --self-update apply` を流します。

### 移行手順 (Migration)

ホストの値を書き換えるのは、Tailscale を無人運転にする Windows のマシンだけです。ほかのマシンは書き換えずに済み、いつもの更新だけで揃います (Linux・WSL・macOS は、この版で変わるものがありません)。

1. **ホストの値に足す** (Tailscale を無人運転にする Windows のマシンだけ): dotfiles-private の `win/hosts/<ユーザー>@<PC>.toml` (か手元の `host.toml`) に次を書きます。効くのは `[tools] windowsTailscale` が on のときです。`[tailscale]` は、この版より前の runner では知らないキーとして止まるので、`[runner] min_version` もこの版にします。
   ```toml
   [tailscale]
   unattended = true

   [runner]
   min_version = "1.6.0"
   ```
2. **更新の実行** (Windows (PowerShell)): `[tailscale] unattended = true` のマシンは、デスクトップの端末で流します。手順 `tailscale-unattended` が UAC の確認を 1 回出します (UAC の前に ask-reason の窓が出たら「続ける」を押してから、UAC の確認で「はい」を押します)。管理者でない SSH の会話では UAC を出せないので、ポリシーを書かずに ※ で知らせます。書かないマシンでは、この手順は何も変えません。
   ```powershell
   dotfiles --self-update apply
   ```
3. **確かめ** (無人運転にしたマシン): `dotfiles check --steps tailscale-unattended` が ✔ になり、`tailscale debug prefs` に `"ForceDaemon": true` が出ます。次に Windows を起こしたときから、ログオンの前に tailnet につながります (確かめ方は `win/README.md` の「Tailscale の無人運転」)。PowerShell の関数 `Set-TailscaleUnattended` は、開き直した端末から使えます。

## 1.5.0 — 2026-12-15

- **`pjp mark`・`pjp child` を、Orca の会話でも使えるようにしました。** Orca の端末の会話 (env に `ORCA_WORKTREE_ID` があり `HC_TERMINAL_ID` が無い) では、hc の label と端末の代わりに Orca の CLI を打ちます (Windows は `orca.exe`)。`pjp mark` は、`name` を worktree の表示名 (`--display-name`) に、`asking` を worktree のコメント (`答え待ち: <要旨>`) に、`finished` を worktree の状態 `completed` に出し (`answered` はコメントを消し、`unfinished` は状態を `in-progress` に戻します)、`show` で今の印を見せます。`--checkout` は `orca worktree list` の path で引き (`C:/…` と `C:\…` の違いは吸収します)、repo の本体の checkout には済んだ印を付けません。`pjp child new` は、子を Orca の子 worktree で立てます。このマシンの子は `--repo` (`id:<repoId>`・`name:`・`path:`・`owner/repo`)、pair したサーバーの子は `--environment` で指し、`--model` と組む `--effort` と、このマシンの子だけの `--chrome` (agent を付けずに worktree を作り、端末で `claude --chrome` を起こす) も受けます。立てた直後に報告の宛先になる dispatch の mail を子に送り、子の handle・worktree の id・mail の id を控えます。`pjp child ls`・`send`・`read` も Orca の形で動き、`restart`・`cleanup`・`report` は Orca の会話では断ります。skill `pjp-orca-hub` の `SKILL.md`・`references/children.md` も、手で打っていた Orca の CLI から `pjp mark`・`pjp child` を使う形に直しました (dotfiles-private の `docs/superpowers/specs/2026-12-15-orca-mark-child-design.md`)。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` (手順 `pjp-tools`) です。

- **skill `pjp-secrets` に、既にある 1Password の項目の秘密でない欄 (ユーザー名・website など) を op で書き換える手を書きました。** 前は「`op item edit` は stdin が端末でないと stdin を項目のテンプレートの JSON として読んで落ちるので使わない。`</dev/null` も流さない」としていたため、既にある項目の欄はどれもユーザーにアプリで直してもらっていました。承認の後に落ちたのは op-reason 0.9.0 までの動きで、0.9.1 からは、`op item create`・`edit` の stdin が端末・`/dev/null`・閉じていれば Windows の op.exe に `NUL` を渡し、op はテンプレートを読みません。新しい節「既にある項目の欄を書き換える (`op item edit`)」は、`op --reason "…" item edit <項目の ID> --vault <vault> 'username=…' --url '…' </dev/null >/dev/null` の形で打つこととそのわけ (Claude の Bash の stdin は終わりの来ない socket のことがあり、そのままだと op-reason が読み切ろうとして承認の窓の前で止まる)、打たない形 (stdin に JSON や op の出力を流す・秘密の値を代入で書く・`--reveal`・`--dry-run`)、op で決められないもの (website の自動入力の動作) と、op で打てないときにアプリで頼む手を書いています。捨てる試しの項目で、Claude の Bash からの `</dev/null` の形と hc の端末からの形の両方で username と website を足し・書き換え、password とメモが変わらないこと、`</dev/null` を付けずに終わりの来ない stdin で打つと承認の窓を出さずに止まることを確かめました。メモはこれまでどおりアプリで貼ってもらいます (代入は欄を丸ごと置き換え、今のメモを読まないと足せないため)。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **Windows の runner が、UAC の確認の出る手順を打つ直前に ask-reason の窓を出して「続ける」を待つようにしました。** UAC の確認は画面を暗くしてほかの窓を隠すので、どの手順の何のための確認かを UAC より前に読めるようにします。`dotfiles apply` が UAC の出る ps1 の手順 (machine スコープの winget のアプリ・`chrome`・`claude-desktop`・`openssh`・`sshd`・`tailscale`・`google-ime-install`・`privacy-machine`・`utf8-locale`・`wsl`・`nodejs` など) を打つ前と、`claude-accounts` が symlink を昇格して張る前に、`ask-reason show --kind uac --wait` で理由 (「dotfiles apply の手順 <id>: …」)・打つコマンド・dotfiles の clone の窓を出し、「続ける」なら打って窓を閉じます。「やめる」か 120 秒答えが無ければ、その手順は打たず (UAC も出ません)、⚠ の行と打ち直し方 (`dotfiles apply --steps <id>`) を出して次の手順へ進みます。ホストの値の `windowsAskReason` が off・`ask-reason.exe` が無い・窓を開けない (SSH の会話など)・起こせないときは、今までどおり端末の行だけで打ちます。check・`--dry-run` では窓を出しません。窓の言語は、`ASK_REASON_LANG` を決めていなければ日本語です。runner の側は、人の操作の前の知らせの口 `steps/prompt_notice.rs` (trait `Notifier`。今の実装は ask-reason だけ) を足しました (`win/README.md` の「UAC の前の窓 (runner)」)。反映は、Windows で `dotfiles --self-update apply` です。

- **skill `pjp-orca-hub` に、役目を終えた子の worktree をハブが確かめて閉じる手順を書きました。** 前は、子の worktree もハブ自身の worktree と同じく、会話の中からは消さずにユーザーが Orca の画面で消すとしていました。今は、子の PR が merge され、merge の後の手 (子の「merge の後にすること」・子のチケットの sync・rollup) が済んだら、ハブが、commit していない変更と push していない commit が無い・子のチケットが Done・長く動かす子でない・子の agent が動いていない (`working` でない) を確かめてから `orca worktree rm … --delete-branch` で閉じ、どれかに外れたら閉じずにユーザーに聞きます。pair したサーバーの子の閉じ方 (`--environment`)、agent の落ちた子と、`preservedBranch` で残る branch (力ずくで消さない) の扱いも書き、長く動かす子の印 (worktree の名前に `常駐` を入れる) を足しました。会話の終わりは、子の worktree を閉じてから済んだことを出します。ハブ自身の worktree は、今までどおりユーザーが Orca の画面で消します。skill `pjp-hc-hub` の Orca の行も、この書き分けに合わせました (`nix/files/claude/skills/pjp-orca-hub/references/children.md` の「子の worktree を閉じる」)。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **Windows の runner の `dotfiles import terminal`・`international`・`google-ime` にも書き先の `--into <dir>` を足し、取り込みの案内を worktree を切って PR にする手順にしました。** 前はこの 3 つが runner の clone (main の checkout) の `win/windows-terminal/managed.json`・`win/international/managed.json`・`win/google-japanese-input/` にだけ書き、取り込んだ後は clone で commit して push する流れだったので、commit していない変更が clone に残ると `dotfiles --self-update` の pull などの邪魔になりました。振る舞いは `import fancyzones` の `--into` と同じで、`--into` の checkout か worktree に書き、commit していない変更もそこで確かめ、書くファイル (`managed.json`・`config.txtpb`) が無い・git の checkout でないときは何も書かずに止まります。手順 `terminal`・`international`・`google-ime` の衝突の ⚠ と取り込んだ後の文は、clone から worktree を切り (`chore/windows-terminal-settings`・`chore/international-format`・`chore/google-ime-settings`)、`--into` で取り込み、`git add -A`・commit・push・`gh pr create`、merge の後に `git worktree remove` で片付けるコマンドを、そのまま打てる形で出します。`--into` を省いたときは今までどおり runner の clone に書き、clone の変更を戻す行 (取り込みで新しくできたファイルは `git clean -f`) とこの手順を出します。google-ime の辞書は、`--into` によらず今までどおり dotfiles-private の clone に書きます。`import fancyzones` の案内の commit も、同じ `git add -A` と `git commit -m` の 2 行にしました (`win/README.md` の「runner」・「Windows Terminal の設定が衝突したら」・「日付と時刻の形式が衝突したら」・「Google 日本語入力」・「カスタムレイアウト」)。反映は、Windows で `dotfiles --self-update apply` です。

- **Windows の runner が mise を入れ、shims の置き場をユーザーの PATH の頭に置くようにしました。** 新しい手順 `mise` (order 97。いつも on) が、winget の `jdx.mise` の portable を固定した版 (2026.12.0) で入れて揃えます (`win/mise/Install-Mise.ps1`。winget の manifest の依存の VCRedist は、mise が読まないので入れず、UAC は出ません)。新しい手順 `mise-shims-path` (order 98。いつも on) が、mise の shims の置き場 (`%LOCALAPPDATA%\mise\shims`) をユーザーの PATH の頭に置くので、PowerShell と Git Bash (Claude Code の Bash tool も) から、`mise.toml` のあるディレクトリで mise の版の python・uv などがそのまま引けます (頭に置くのは、WindowsApps の `python.exe` (Microsoft Store の入口) より前にするためです。版の無いディレクトリでは shim が PATH の後ろのコマンドを起こします。`mise activate` は `$PROFILE` に足しません)。mise の設定のうち Linux と同じ値 (`minimum_release_age` の 9d・`lockfile`・`fetch_remote_versions_timeout`) と、mise 自身の新しい版の知らせを出さない `disable_update_warning` を、`%USERPROFILE%\.config\mise\conf.d\dotfiles-settings.toml` に配ります (`mise settings set` で `config.toml` に書いた値の方が勝ちます)。固定した版より新しい版の知らせ (runner の `pin-updates`・GitHub Actions の `winget-versions`・`nix/scripts/windows-pin-updates.sh`) にも `mise` を足しました (`win/README.md` の「mise」・dotfiles-private の `docs/superpowers/specs/2026-12-14-win-mise-design.md`)。反映は、Windows で `dotfiles --self-update apply` (昇格していない PowerShell で) の後、端末を開き直します (herdr-app の中の端末なら herdr-app を上げ直してから)。

- **Windows の runner が Google Drive (パソコン版) を winget で入れるようにしました。** 新しい手順 `google-drive` (order 97) が、winget の `Google.GoogleDrive` を入っていなければ入れます (`Install-WingetApp.ps1`。版は固定せず、入れた後は Drive が自分で上がります)。インストーラーは machine スコープの exe だけ (user スコープのものは無い) なので、入れるときに UAC の確認が出ます。winget が manifest の switch (`--silent --skip_launch_new --gsuite_shortcuts=false`) を渡すので、入れ終えても Drive は起動せず、ドキュメント・スプレッドシート・スライドのショートカットも置きません。サインインと同期するフォルダーは dotfiles で持たず、入れた後に Drive を開いて手で決めます。道具の switch は `windowsGoogleDrive` で、all のグループで on、minimum では off です (`win/README.md` の「winget のアプリ」)。反映は、Windows で `dotfiles --self-update apply` です (UAC の確認で「はい」を押します)。

- **Windows の runner の `dotfiles import fancyzones` に書き先を選ぶ `--into <dir>` を足し、取り込みの案内を worktree を切って PR にする手順にしました。** 前は runner の clone (main の checkout) の `win/powertoys/fancyzones/custom-layouts.json` にだけ書き、取り込んだ後は clone で commit して push する流れだったので、commit していない変更が clone に残ると `dotfiles --self-update` の pull などの邪魔になりました。`--into` には dotfiles の checkout か worktree の一番上のフォルダを渡し、その `custom-layouts.json` に書き、commit していない変更もそこで確かめます (`custom-layouts.json` が無い・git の checkout でないときは何も書かずに止まります)。runner が clone を読むための `--repo` (PowerShell の `dotfiles` 関数がいつも差し込む) とは別のオプションです。手順 `fancyzones` が PC で直したレイアウトを ⚠ で知らせるときは、clone から worktree を切り (`git worktree add … -b chore/fancyzones-layouts origin/main`)、`--into` で取り込み、commit・push・`gh pr create`、merge の後に `git worktree remove` で片付けるコマンドを、そのまま打てる形で出します。`--into` を省いたときは今までどおり runner の clone に書き、clone の変更を戻す行とこの手順を出します (`win/README.md` の「カスタムレイアウト」)。反映は、Windows で `dotfiles --self-update apply` です。

- **Windows の `Install-Codex.ps1` が、入れる途中のフォルダを置き場所へ名前を変えて移す所で、アクセス拒否で落ちることがあるのを直しました。** 展開した `codex.exe` に `--version` を打った直後は、Windows (Defender などのウイルス対策と見られる) がその exe を調べている間、フォルダの名前を変えられず、前から codex のある別の Windows の PC で `dotfiles --self-update apply` が落ちました (2〜2.4 秒ほどで通るようになります)。今は、名前を変える所 (`codex.new` → 置き場所・前の版を `codex.old` へ退ける・失敗したときに戻す) と `codex.new`・`codex.old` を消す所が、アクセス拒否・共有違反で断られたときだけ 250 ms おきに 30 秒まで打ち直します。30 秒を越えたら、ネットワークを確かめる案内ではなく、ファイルが使われているかもしれないので、しばらく待って打ち直す・codex と置き場所を開いているものを閉じる、と出します (`win/README.md` の「Codex CLI」)。反映は、Windows で `dotfiles --self-update apply` です。

- **Codex CLI を、Windows・Linux・macOS とも GitHub の release の package から同じ版 (0.177.3) で入れるようにしました。** 前は Windows が winget の `OpenAI.Codex` の portable (0.170.0)、Linux と macOS が nixpkgs の `codex` (dotfiles の nixpkgs の固定の版) でした。版と target ごとの sha256 は `nix/pkgs/codex/releases.json` の 1 か所で固定します (release の `codex-package_SHA256SUMS` と同じ値)。Windows の `Install-Codex.ps1` (runner の手順 `codex`) は、package を sha256・`codex-package.json`・exe の署名 (OpenAI の Authenticode)・`codex --version` で確かめてから `%LOCALAPPDATA%\Programs\codex` に package の形のまま置き、その `bin` をユーザーの PATH に足します。前に winget で入れた Codex CLI があれば、pin を外して `winget uninstall` で外し、前の `Install-Codex` が足した `codex-path` の行も抜きます (昇格した PowerShell では外さずに知らせます)。Linux と macOS は `nix/pkgs/codex` が同じ package を入れます。新しい版の知らせは、GitHub Actions の `codex-version` (`nix/scripts/check-codex-version.sh`。固定した版の asset の digest と `codex-package_SHA256SUMS` も毎回照らします)・runner の `pin-updates`・`nix/scripts/windows-pin-updates.sh` が GitHub の release を見ます。見送りの一覧は `nix/pkgs/codex/skipped-versions.txt` へ移しました (`win/README.md` の「Codex CLI」・`nix/README.md` の「Codex CLI の設定と導入」・dotfiles-private の `docs/superpowers/specs/2026-12-14-codex-github-release-design.md`)。反映は、Windows で `dotfiles --self-update apply` (前の winget のものを外すので、昇格していない PowerShell で)、Linux と macOS で `~/dotfiles/setup --update` です。

- **agent-selector の codex (`x`・`codex-selector`) の既定のモデルを `gpt-6.3-astra` にし、選択肢の先頭に足しました。** 打ってすぐ Enter で `codex-git -c 'model_reasoning_effort="high"' -m gpt-6.3-astra --dangerously-bypass-approvals-and-sandbox --no-daemon` になります (前は `gpt-6.2-astra`。選択肢には残ります)。`gpt-6.3-astra` は Codex CLI 0.177.0 から使えるモデルで、上の版上げで Windows と Linux の両方の codex が使えるようになります。`gpt-6.3-astra` だけが持つ effort の `persistent` は選択肢に足していません。反映は、Linux と macOS で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **AI coding agent (Claude Code・Antigravity (agy)・Codex CLI) の版を上げる手順に、新しい版で使えるモデルを確かめて agent-selector の選択肢と既定を直す段を足しました。** 前は版を上げる手順にこの段が無く、版を上げても新しいモデルを選べない・agent-selector の既定が古いモデルのままになりえました。`win/README.md` の「Claude Code の新しい版が出たとき」「Antigravity (agy) の新しい版が出たとき」「Codex CLI の新しい版が出たとき」の最後と、`nix/README.md` の「依存 (flake.lock) の更新」(Linux の codex は nixpkgs の版) に段を足し、いつ確かめるか・CLI ごとの一覧の引き方・直す所・既定を替えるかの決め方 (Windows と Linux の両方の版の一覧にあるモデルにする) を、`nix/README.md` の agent-selector の節の「モデルの選択肢と既定を直す」にまとめました。repo skill `pjp-agent-models-check` は月 1 回の点検に加えて CLI の版を上げたときにも読み、CLI ごとの引き方はその節の表を指します。依存の更新の repo skill `pjp-dotfiles-deps` の「上げ方」からも辿れます。あわせて、古くなっていた記述 (Linux の Codex CLI を入れるのは `bootstrap-mise.sh` でなく nixpkgs の `codex`・`x` の既定のコマンド行に `-c model_reasoning_effort="high" -m gpt-6.2-astra` が無かった) を直しました (dotfiles-private の `docs/adr/143_agent_selector_explicit_defaults_20261204T180322JST/README.md` の「その後」)。文書と repo skill だけの変更で、反映は要りません。

- **ask-reason を Windows と WSL に入れ、Claude Code・Codex・agy に hook を登録するようにしました。** ask-reason (自作の OSS) は、AI のコーディング エージェントが人に何かを求めるコマンド (UAC・ブラウザのサインインなど) を打つ直前に、理由・求められるもの・呼び手・場所・コマンドの窓を出します。版は 0.2.0 に固定し、Windows と Linux で同じ PR で上げます。Windows は、ホストの値の `[tools] windowsAskReason` (all で on、minimum では off) のホストで、新しい手順 `ask-reason` (order 49) が `win/ask-reason/Install-AskReason.ps1` で per-user の MSI (`ask-reason-windows.msi`。UAC は出ません) を SHA-256 で確かめてから `%LOCALAPPDATA%\Programs\ask-reason` に入れ、ユーザーの `PATH` にも足します (同じ版で揃っていれば何もせず、落ちたら前の中身に戻します)。手順 `claude-hook`・`codex-hooks`・`agy-hooks` は、置き場所の `ask-reason.exe` が `--version` に答えるときだけ `ask-reason.exe hook claude|codex|agy` を登録します (Claude Code は PreToolUse を timeout 90・`onFailure: "block"`、PostToolUse・PostToolUseFailure を timeout 30。Codex と agy も前は 90・後は 30)。WSL は、新しい道具の switch `dotfiles.askReason.enable` (all の WSL で既定で on。WSL でない Linux は窓が無いので入れません) で、Release の静的な実行ファイル (`nix/pkgs/ask-reason`) を入れ、`ASK_REASON_EXE` を Windows の置き場所の `ask-reason.exe` にし、hook の入口 `~/.local/share/dotfiles/hooks/ask-reason` (home-manager の世代に属さず、ask-reason が無ければ何も答えずに 0 で終わります) を置き、setup が入口を同じ 3 つの hook として登録します。switch が off のホストでは、dotfiles が置いた hook だけを外し、手で登録した ask-reason の hook は残します。表示の言語 (`ASK_REASON_LANG`) と規則のファイルは dotfiles では決めません (`nix/README.md`・`win/README.md` の「ask-reason」)。反映は、Windows で `dotfiles --self-update apply` の後、WSL で `~/dotfiles/setup --self-update --update` です (Windows が先。Claude Code・agy は起こし直し、Codex は `/hooks` で信頼し直します)。

- **FancyZones のカスタムレイアウト `4k-43inch` を、PC のエディターで直した形に取り込みました。** `win/powertoys/fancyzones/custom-layouts.json` の 4k-43inch の 4〜7 番目のゾーンの位置と大きさだけが変わり、uuid・ref の大きさ・ゾーンの数・`1080p` と、PowerToys の書く形 (字下げ 2・CRLF・末尾に改行なし) は変わりません (`dotfiles import fancyzones '4k-43inch'` が書くのと同じ中身)。反映は、Windows で `dotfiles --self-update apply` です (取り込んだ PC では、PC と repo が同じになり、手順 `fancyzones` は ⚠ を出さずに記録だけします)。

- **Windows の会話の決まりで、repo の作業を任せる子のマシンを作業で選ぶようにしました。** 前は Windows の Claude Code・Antigravity・Codex の `CLAUDE.md`・`AGENTS.md` の冒頭 (`win/claude-code/CLAUDE.windows.md`・`win/agy/AGENTS.windows.md`・`win/codex/AGENTS.windows.md`) が「repo の作業は Linux の子に任せる」としていました。今は、ハブは repo を直さず子に任せる決まりはそのままに、Windows にある中身・Windows 向けのファイル (`win/`・PowerShell など) の作業はこの PC の子 (`pjp child new --on local`)、nix や bash の試験が要る作業は Linux の子に任せます。skill `pjp-hc-child`・`pjp-hc-hub` の子のマシンの選び方にも `--on local` を付ける場面を足し、Windows で流せない確かめは CI に任せて PR の本文に書かせるとしました。1Password を使う Windows のホストの冒頭には、SSH の中継の op-reason の hook が相手が HTTPS の `git fetch`・`git push` なども理由が無ければ止めるので、理由を付けて打ち直す (GitHub は HTTPS で通り、窓は出ない) と足しました。`win/README.md` の hook の表の `video-offer-nudge.sh`・`lang-nudge.sh` の行には、Windows の子にはまだ念押しが無いと書きました (dotfiles-private の `docs/adr/164_win_child_machine_by_task_20261214T092911JST/README.md`)。反映は、Windows で `dotfiles --self-update apply`、Linux で `~/dotfiles/setup --update` (skill) です。

- **ハブの panel (herdr-app の mod `pjp-hub-panel`) の題の字を選べるようにし、panel で字を選んだら自動でクリップボードへ写すようにしました。** 問いの題 (Q1 などの札の右の字)・節の題・Q&A の項目の題・木 (work) の行の題 (url の無いもの) を、選べる TextView で出します。題の字は ASCII の約物を全部 `\` で escape して渡し、markdown として読ませずに字のまま出します (`*`・`_`・`` ` ``・`[`・`<` などが入っても崩れません)。panel の選べる字 (題と、markdown の本文・問いの本文・Q&A の答え・大きく見る小窓の図の説明) をドラッグ・ダブルクリックで選んで離すと、選んだ字をすぐクリップボードへ入れ、わけの行に「写した (N 字)」を 1.5 秒出します (herdr-app の端末の `copy_on_select` と同じ手触り)。panel のペインが答えを送っている間は写しません。押すと開け閉めする節の題の欄と Q&A の項目の頭の行は、押したまま 4 px より動かして離したら (ドラッグで字を選んだ) 開け閉めせず、ただのクリックは今までどおり開け閉めします。url のある題・ID・リンクの字は、今までどおり押すと開きます。反映は Windows で `dotfiles --self-update apply` (mod は手順 `herdr-app-mods` が置き直します) です (`main.js` の頭のコメントの「字を選んで写す」)。

- **Claude Code の launcher が、起こす前に `.claude.json` へ初めての画面を済ませた印を入れるようにしました。** `claude-<名前>` (Linux の `claude-account` の launcher と、Windows の `claude-<名前>.exe`) は、token のアカウントと `/login` の資格情報 (`.credentials.json`) があるアカウントで、Claude Code を起こす前にそのアカウントの `.claude.json` の `hasCompletedOnboarding` を `true` にします (印が `true` なら書かず、ほかのキーと順は残します)。Linux の素の claude の wrapper (宣言 `dotfiles.claude.tokens.default` のあるホスト) も、token で起こすときに `~/.claude.json` へ入れます。前は、そのアカウントをそのマシンで初めて起こすと、共有の `settings.json` に `theme` があっても色の選択と注意書きの画面が出て止まっていました (hc の子を新しいマシンで立てたときなど)。ログインしていない subscription のアカウントには入れません (印はオンボーディングのログインの段も飛ばすので、今までどおり色の選択とログインを案内します)。同じ dir の一時ファイルに書いてから入れ替え、入れ替える直前に元が変わっていれば読み直します。JSON として読めない・リンクなどで入れられなければ、1 行知らせて起こします。フォルダの信頼の確認は今までどおり出ます。Linux と Windows の実装は、同じ見本 (`nix/tests/fixtures/claude-onboarding/cases.json`) で確かめています (`nix/README.md` の「初めての画面を省く (hasCompletedOnboarding)」・dotfiles-private の `docs/superpowers/specs/2026-12-14-claude-onboarding-seed-design.md`)。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **Windows の runner が Firefox (日本語版) を winget で入れるようにしました。** 新しい手順 `firefox` (order 97) が、winget の `Mozilla.Firefox.ja` を入っていなければ入れます (`Install-WingetApp.ps1`。版は固定せず、入れた後は Firefox が自分で上がります)。インストーラーは machine スコープの nullsoft なので、入れるときに UAC の確認が出ます。道具の switch は `windowsFirefox` で、all のグループで on、minimum では off です (`win/README.md` の「winget のアプリ」)。反映は、Windows で `dotfiles --self-update apply` です (UAC の確認で「はい」を押します)。

- **skill `pjp-orca-hub` の子の手順に、別のマシンの子を pair したサーバー (Orca の environment) に立てる道を足しました。** 前は別のマシンの子を SSH 先 (`--host ssh:…`) に立てる形だけを書き、SSH 先に無い repo はユーザーに Orca の画面で用意してもらうとしていました。今は pair したサーバーを主な道にし、そのサーバーの Orca に直す repo が無ければ、ユーザーに 1 回聞いてから、ハブが `hc exec --on <machine> -- ghq get` で clone し、`orca repo add --environment` で登録して、`orca worktree create --environment … --parent-environment local --parent-worktree identity:<ハブの identity>` でハブの会話の下に子を立てます。新しいマシンを pair する手 (Orca の画面で SSH 先を Orca のサーバーにする。pairing code は資格情報として扱い、会話にもコマンドラインにも出さない) と、pair したサーバーの子を見る手 (`worktree ps`・`terminal read` に `--environment`) も書きました。子の報告は、ハブが立てた直後に送る dispatch の mail の id への reply にそろえました (pair したサーバーの子からハブの端末への send は届かないため)。SSH 先の道は控えとして残しています。形は、Windows の Orca のハブから pair した Linux の Orca に子を 1 つ立てて確かめました (`nix/files/claude/skills/pjp-orca-hub/references/children.md`・dotfiles-private の `docs/superpowers/specs/2026-12-13-orca-hub-paired-server-design.md`)。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **skill `pjp-dotfiles-register-win-host` を pack `machine` に入れました。** Claude Code の skill の一覧では名前だけになり、machine の pack の入口 (agent-skills-private) の目録から呼びます (`bootstrap-claude-skill-overrides`・Windows の手順 `claude-skill-overrides`)。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **skill `pjp-dotfiles-local-flake-migrate` を消し、ローカル flake を今の雛形へ移す手順と判断を、dotfiles の適用の skill の側 (`nix/files/claude/skills/pjp-dotfiles-apply-all/references/local-flake-migrate.md`) へ移しました。** 中身 (書き換える前に差分を見せて確認を取る・衝突の解き方・compare の読み方・確認の形) は変えていません。適用の skill (`pjp-dotfiles-apply-all`・`pjp-dotfiles-apply-single`) は Claude から呼べない明示呼び出し専用なので、setup・`setup-local-flake.sh`・`local-flake-migrate.sh` の案内 (「flake.nix は前の雛形から作られています」「ローカル flake が dotfiles-private の nix/ を読んでいません」・switch が落ちたとき・旧い flake が評価できないとき) は、skill の名前の代わりにこのファイルの repo のパスを出します。ローカル flake の雛形の頭のコメントは、直すと雛形の版の印が変わって全マシンに移し替えを求めるので、消した skill の名前のまま残しています (移した文書の頭にその名前を書いてあります)。`pjp-dotfiles-register-host`・`nix/README.md` の参照も移した先を指します。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **herdr-app を 0.1.18 から 0.1.20 に上げ、0.1.19 からの新しい layout でも pjp-spaces・会話の木・サイドパネルのタブが前と同じに出るようにしました。** herdr-app 0.1.19 から、同梱の layout `main` の sidebar は新しい mod `sheet-side` が描き (Spaces・Agents・上の行・下の行を `props.part` で分ける)、`content.mod` が `spaces` の block が無くなったため、Windows の runner の手順 `herdr-app-pjp-spaces` は差し替える所を見つけられず、layout `pjp-main` を前のままにしていました。手順は、`content.mod` が `sheet-side` で `props.part` が `spaces` の block も `pjp-spaces` に替え (`part` は外す)、今までどおり `sidebar-lists` を会話の木・Spaces・Agents のタブにします。前の形の `pjp-main` も新しい PC も同じ形になります。Agents のタブ・sidebar の上と下の行・タブの帯・ペインの見出しは新しい main のまま (0.1.19 からの新しい見た目) で、status の行は無くなります。pjp-spaces には、写した元の同梱の `spaces` の 0.1.17〜0.1.18 の差 (名前の頭の絵文字を avatar に丸ごと出す・bare repo の名前) を取り込み、写しの元 (`win/herdr-app/upstream/spaces/`) を 0.1.18 (0.1.20 の同梱も同じ中身) にしました。既定のキー (`keys.json`) は 0.1.18 から 0.1.20 まで変わっていないので、足すキーはありません。Linux の herdr-app も同じ版になります。反映は、Windows で `dotfiles --self-update apply` を流し、herdr-app を開き直してからもう一度 `dotfiles apply` (`--steps herdr-app-pjp-spaces` で絞れる) です (開き直すまでは前の形の `pjp-main` のまま動きます)。Linux は `~/dotfiles/setup --self-update --update` です。

- **hc の pack の入口 `pjp-pack-hc` の目録に、PR・MR を merge する skill `pjp-merge-pr` を載せました。** 本体は agent-skills の `skills/pjp-merge-pr` で、ユーザーが `/pjp-merge-pr [PR・MR の URL か番号]` と打って呼びます (Claude からは呼べません)。主の入口は repo の手入れの pack の入口 `pjp-pack-repo` で、hc の入口には、ハブで子の PR・MR の merge を頼む使いどころと主の入口への案内だけを書きました。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **Windows の runner が、固定した版より古い Git for Windows と GitHub CLI を上げるようにしました。** 前は bootstrap の `-Check` と runner の手順 `bootstrap` が版のずれを ⚠ で出すだけで、入っている Windows では手で `winget upgrade --include-pinned` を打って揃えていました。`Install-Bootstrap.ps1` に `-Upgrade` を足し、runner の手順 `bootstrap` (order 5) が、`-Check` で古いと分かったら `dotfiles apply` で `-Upgrade` (ホストの形に合わせて `-Gh`・`-Private` も) を流します。上げるのは入っている版が固定した版より古いときだけで、新しい版は下げず、入っていないものは入れません (gh は `-Gh`・`-Private` の形だけ。PowerShell 7・Build Tools・rustup は今までどおり上げません)。上げる前に、Git・gh の入れ先の下の exe から動いているプロセス (Git Bash・git・gh など) を探し、あればその道具は上げずに並べます (runner を Git Bash の中から流したときは、その bash に印を付け、PowerShell の窓で流し直すよう出します)。道具ごとに System32 の Windows PowerShell を UAC で昇格させて `winget upgrade --include-pinned` を打ち (UAC の確認は道具ごとに 1 回で、runner が先に知らせます。pin は外しません)、Git の installer には `/SKIPIFINUSE=1` を渡して、入れ先のファイルが使われていれば何も変えずに終わらせます。UAC の確認は `-Upgrade` を始めてから 15 分を期限にし、過ぎたら次の道具では聞かず、昇格した側も期限を過ぎてから押されたら winget を打ちません (runner が待つのをやめた後に installer が裏で走らないように。runner は 1800 秒待ちます)。上げた後に版・pin・再起動を待つ入れ替え (winget の `0x8A150109`・`PendingFileRenameOperations`) を読み直し、UAC の確認を断った・待ちきれなかった・出せなかった・使っているプロセスがある・再起動が要るときは ⚠ で知らせて、ほかの手順は続けます。SSH の会話の中の runner は上げません。`dotfiles check` と `--dry-run` は上げると出すだけです。`-Check` の、新しい版のずれの ※ も、下げないことと下げる手だけを出すようにし、引数なしの bootstrap は、残ったのが古い Git・gh だけなら次に打つコマンドも出すようにしました。反映は、Windows で `dotfiles --self-update apply` の後、Git・gh が古ければ UAC の確認で「はい」を押します (Git Bash・Windows の Claude Code の会話の git など、Git を使っているものは先に閉じます。`win/README.md` の「古い Git と gh を上げる (-Upgrade)」・dotfiles-private の `docs/adr/161_win_runner_git_gh_upgrade_*`)。

- **Linux に herdr-app (desktop app) を入れられるようにしました。** 新しい道具の switch `dotfiles.herdrApp.enable` (既定は all のグループの Linux で `dotfiles.herdrCore.enable` も on のとき。minimum のホストは、そのホストの modules で `true` にします) が、公式の Linux 版の herdr-app を、Windows の herdr-app と同じ版 (今は 0.1.20) で入れます (`nix/pkgs/herdr-app`・`nix/home/modules/herdr-app.nix`)。版と sha256 は今までどおり `nix/pkgs/herdr-core/releases.json` の 1 か所で、app の sha256 に `linux-aarch64`・`linux-x86_64` を足しました。配布物は動的リンクの binary なので、`autoPatchelfHook` で NixOS で起きるようにし、窓を描くときに読む Vulkan・EGL・Wayland のライブラリは RUNPATH に足しています (GPU の driver は NixOS の `/run/opengl-driver` から読みます)。`bin/herdr-app` は、自己更新の取得元 `HERDR_RELEASES_URL` を、固定した版だけを載せた package の中のフィードにする包みで、app は固定した版より先へ上がりません (Windows のフィードと同じ形)。アプリの一覧に `Herdr` とアイコンも出ます。Windows に配っている mod (pjp-spaces など) と `keys.json` は、Linux には配りません。CI の `check-herdr-app-version.sh` も、app の Linux の 2 つの成果物と manifest の sha256 を確かめるようにしました。反映は、入れるホストのファイルに `dotfiles.herdrApp.enable = true;` (と `dotfiles.herdrCore.enable = true;`) を書いて、Linux で `~/dotfiles/setup --update` です (`nix/README.md` の「herdr-app (Linux) を Nix で入れる」)。

- **Windows の runner が、Orca の Settings → Updates の「Update delay」を 7 日にするようにしました。** 前は Orca を入れた後に手で `7 days` を選んでいました。新しい手順 `orca-update-delay` (order 98。道具の switch は `windowsOrca`) が、Orca の profile の SQLite (`%APPDATA%\orca\profiles\<profile>\profile-state.db`) の settings の `updateDelayDays` を、dotfiles の版の猶予 (`pin-updates` の `GRACE_DAYS`。7 日) にします。Orca には外から設定する口が無いので、Orca の CLI が Orca の止まっているときに settings を書くのと同じ手順で書きます: Orca が動いていれば書かず (Orca の profile の排他 `%APPDATA%\orca\.profile-state-access` の印の pid と、Orca の CLI の `orca status --json` で見ます)、書くときは Orca の CLI と同じ `maintenance` の印を runner の pid で置いて Orca の起動を止めてから、もう一度読み、書く前の db を `%LOCALAPPDATA%\dotfiles\state\orca-update-delay\backup\` に写し、`BEGIN IMMEDIATE` の中で revision と hash を確かめて、値の字だけを差し替えた settings の行と revision を書きます。runner が書く途中で落ちて印が残っても、次の apply が片付けます。値が既に 7 なら書かず、確かめた形 (表の形の版 3・列・profile id・hash など) と違えば書かずに、Orca の画面で選ぶよう ※ で出します。Orca が動いているときは ⚠ と、Orca を終えて (タスクトレイからも) 流し直す ※ を出します。SQLite は Windows に入っている `winsqlite3.dll` を PowerShell から呼び、crate は足していません。check と dry-run は読むだけです。反映は、Windows で `dotfiles --self-update apply` の後、Orca が動いていて ⚠ が出たら、Orca を終えてから `dotfiles apply --steps orca-update-delay` を流します (`win/README.md` の「Orca の Update delay」・dotfiles-private の `docs/adr/160_win_orca_update_delay_*`)。

- **Windows の runner が、Orca の CLI をユーザーの PATH に足し、Orca のハブ `~/o` を Orca に登録するようにしました。** 新しい手順 `orca-cli-path` (order 98。道具の switch は `windowsOrca`) が、Orca の CLI の置き場 `%LOCALAPPDATA%\Programs\orca\resources\bin` (`orca.exe`) をユーザーの PATH の末尾に足します (展開した絶対パスで、値の型とほかの要素の `%VAR%` の書き方は変えません。`%VAR%` のまま書いた要素も入っているとみます)。Orca の外の端末 (herdr-app の中の端末・PowerShell) でも `orca` と打て、新しく開いた端末から効きます。手順 `orca-hub` は、ハブの行の後ろに Orca への登録の行を出し、`orca repo list` に `~/o` が無ければ `orca repo add` で登録します。Orca が止まっていれば `orca open` で起こしてから登録し (前面は取りません)、登録を確かめたら印 (`%LOCALAPPDATA%\dotfiles\state\orca-hub.registered.json`) を書いて、次からは Orca が止まっていても起こしません。SSH の会話では起こさず、登録できないときは前と同じく Orca の画面の Add Project で登録するよう ※ で出します。check と dry-run は `orca status`・`orca repo list` だけを打ちます。`pjp hub hello` の「Orca の repo の登録」も、登録していなければ Windows では `dotfiles apply --steps orca-hub` を案内します。反映は、Windows で `dotfiles --self-update apply` (手順 `pjp-tools`・`orca-cli-path`・`orca-hub`)、Linux で `~/dotfiles/setup --update` (skill `pjp-orca-hub`) です (`win/README.md` の「Orca の CLI を PATH に足す」「Orca のハブ (~/o)」・dotfiles-private の `docs/superpowers/specs/2026-12-12-orca-cli-path-and-hub-register-design.md`)。

- **Linux の版の知らせと上げ先の候補の script が、GitHub を GraphQL でまとめて引くようにし、`windows-pin-updates.sh --candidates` を 70 秒ほどから 7 秒ほどにしました。** `nix/scripts/check-winget-version.sh` は、版の一覧 (contents) と release の一覧を 1 回の問い合わせにまとめ、winget-pkgs に載った日は版ごとの history を 6 本ずつの問い合わせに分けて並べて引きます (90 日前の境目より後だけをたどり、それより前に足した版だけ全部をたどり直します。版の多い orca・agy は 16 秒から 3 秒)。`nix/scripts/check-herdr-app-version.sh` は、herdr-app と herdr-core の tag を 1 回の問い合わせで読み (100 件を超えた repo だけ続きを読みます)、猶予がたった版のソースも GraphQL で読みます。`nix/scripts/windows-pin-updates.sh` は名前ごとの口を並べて起こします。一部の別名だけが解けない応答 (部分の結果と errors) は、落ちた名前・部品だけを確かめられないとします。出す結果 (人が読む出力・依存の更新の skill が読む JSON・終了コード・CI の `winget-versions`・`herdr-app-installers` が落ちる条件) は変わりません。GraphQL は匿名で打てないので、手で打つときは今までどおり gh のログインが要ります。`nix/scripts/flake-lock-age.sh` は REST のままです (GitHub に打つのは入力ごとに curl の 1 回で、gh のログインの無い初めての setup や、ほかの repo からの `nix run` でも動かすため)。反映は、この repo の clone を新しくするだけです (どれも repo から打つ script)。

- **skill `pjp-secrets` の、1Password の項目のメモ (`notesPlain`) の書き方を、`【…】` の節と箇条書きの形にしました。** 前は `何の値か: …`・`権限: …` のように「見出し: 長い文」を 1 行ずつ並べる形で、アプリに貼ると 1 行が長く読みにくかったため、節 (何の値か・権限・使う所・作った時・消すと・回し方・一時的な項目の用が済んだら消す) ごとに `【<節>】` の行を置き、親を体言止めの一言、子を空白 2 つで字下げした 1 文の項目にする形にしました (`pjp-docs-for-repo` の箇条書きに合わせています)。op で作るときの JSON の雛形 (API 認証情報・パスワード) の `notesPlain` も同じ形の `\n` と字下げにし、逃げ道でユーザーに渡す字面も同じ形にします。Web の画面にログインするのにも使うパスワード (機械の root で管理画面にも入るものなど) は、種類をログイン (`LOGIN`) にし、ユーザー名の欄と website (`urls`) も入れて作る雛形を足しました。website の自動入力の動作は「この正確なホストにのみ入力」にしますが、op では決められないので、作った後にユーザーにアプリで切り替えてもらいます。【権限】の節が一番大事という決まり (権限の正本・期限・分からないときの `未確認`) は残しました。前の形で書いた既にある項目のメモは書き直しません。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **Windows に固定した版を上げました。** ntn を 0.23.30 から 0.23.36、Claude Code を 2.1.330 から 2.1.332、Tailscale を 1.104.7 から 1.106.4、Antigravity (agy) を 1.5.14 から 1.5.24、Orca を 1.4.286 から 1.4.288、bootstrap が入れる Git for Windows を 2.56.1 から 2.56.1.2、GitHub CLI を 2.105.0 から 2.106.1 にしました (どれも winget-pkgs か GitHub に出てから 7 日たった最新の版です)。反映は Windows で `dotfiles --self-update apply` です。ntn と Claude Code は runner が揃えます (動いていると ⚠ で止まるので、閉じてから `Install-Ntn`・`Install-ClaudeCode`)。Tailscale・agy・Orca は新しく入れるときの版で、入っている版は自分で上がります。Git for Windows と GitHub CLI は新しい Windows に bootstrap が入れる版で、入っている Windows は runner の手順 `bootstrap` が上げます (上の「Windows の runner が、固定した版より古い Git for Windows と GitHub CLI を上げるようにしました」)。

### 移行手順 (Migration)

ホストの値を書き換えずに済みます (minimum の Linux に herdr-app を入れるときだけ、ホストのファイルに足します)。いつもの更新に加えて、Windows では UAC の確認と、端末と herdr-app の開き直しがあります。

1. **更新の実行**:
   - Windows (PowerShell): 昇格していない PowerShell で流します (mise を winget の portable で入れ、Codex CLI の前の winget のものを外すため)。Google Drive・Firefox を入れるときと、Git for Windows・GitHub CLI が固定した版より古いときは、UAC の確認が出ます。UAC の前に ask-reason の窓が出たら「続ける」を押してから、UAC の確認で「はい」を押します。Git を上げるときは、Git を使っているもの (Git Bash・Windows の Claude Code の会話の git など) を先に閉じます。
     ```powershell
     dotfiles --self-update apply
     ```
   - Linux・WSL・macOS (bash): skill・hook・pjp-tools・Codex CLI・agent-selector を配り直すので、`--update` を付けて流します。WSL は、Windows の更新で ask-reason を入れた後に流します (WSL の hook は Windows の `ask-reason.exe` を呼びます)。
     ```sh
     ~/dotfiles/setup --self-update --update
     ```
2. **端末と herdr-app の開き直し** (Windows): mise の shims・Codex CLI・Orca の CLI の置き場をユーザーの PATH に足したので、開いている端末には効きません。端末を開き直します (herdr-app の中の端末なら herdr-app を上げ直してから)。herdr-app は 0.1.20 に上がり、上げ直すまでは前の形の layout `pjp-main` のまま動くので、上げ直した後に `dotfiles apply --steps herdr-app-pjp-spaces` をもう一度流します。
3. **AI のエージェントの起こし直し**: hook (ask-reason)・skill・共通の指示の変更は、動いている Claude Code・agy には効かないので、更新の後に起こし直します。Codex CLI は起こし直して、`/hooks` で hook を信頼し直します。
4. **⚠ が出た手順の流し直し** (Windows):
   - ntn・Claude Code が動いていて揃えられないと出たら、閉じてから `Install-Ntn`・`Install-ClaudeCode` を打ちます。
   - Orca が動いていて手順 `orca-update-delay` が ⚠ を出したら、Orca を終えて (タスクトレイからも) `dotfiles apply --steps orca-update-delay` を流します。
   - ask-reason の窓で「やめる」を押した・120 秒答えなかった手順は、`dotfiles apply --steps <id>` で流し直します。
5. **Linux の herdr-app** (herdr-app の窓を開く Linux の desktop のマシン): all のグループで `dotfiles.herdrCore.enable` も on の Linux は、更新で herdr-app も入ります。minimum のホストに入れるときは、そのホストのファイルに `dotfiles.herdrApp.enable = true;` (と `dotfiles.herdrCore.enable = true;`) を書いてから流します (`nix/README.md` の「herdr-app (Linux) を Nix で入れる」)。

## 1.4.0 — 2026-12-12

- **共通の指示の節「public な repo へ出す」で、業務の素材を書き写さない所に commit の message と branch の名前を足しました。** どちらも public な repo に残るためで、子への依頼の雛形 (skill `pjp-hc-child`) の節「public な repo へ出すとき」とそろえました。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **子への依頼の雛形 (skill `pjp-hc-child` の `references/common.md`) とハブの skill `pjp-hc-hub` に、public な repo の子への決まりを足しました。** ハブは、ユーザーが貼った素材 (スクショ・業務の文書・private な repo の中身) から public な repo の子への依頼に語を書き写さず、形だけを伝えて語は一般的な語に置き換えます (原文の語を置き換えたら、そう書き添えます)。依頼には、子の repo が public なときだけ残す節「public な repo へ出すとき」を足しました。試験の fixture・見本・PR の画像と本文・commit の message・branch の名前には一般的な語だけを使い、業務から来たかもしれない語を使いたくなったら PR を出す前に止まって聞くこと、commit は手元に積んで push は PR を出すときにまとめて 1 回にし、push と gh は別々のコマンドで打つこと、hook `public-vocab-guard` に止められたら AskUserQuestion を使わずに「今回 public 語彙の検査をするか」を報告に書いて止まること (`PJP_PUBLIC_VOCAB=skip`・`allow` は、ユーザーの答えが届いたときだけ付ける) を書いています。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **public な repo へ出す前に、業務や private の語・画像が混ざっていないかを確かめる関門 (hook `public-vocab-guard`) を足しました。** Claude Code が public な repo (GitHub・GitLab) へ `git push` (`git gh push` も)・`gh pr create`・`edit`・`comment`・`review`・`merge`・`close`・`reopen`・`gh issue create`・`edit`・`comment`・`close`・`reopen`・`gh release create`・`edit`・`upload`・`gh api` の書き込み (REST の `repos/<owner>/<repo>/…` への POST・PUT・PATCH と、repo を public にする・public で作る書き込み)・`gh repo create --public`・`gh repo edit --visibility public`・`glab mr`・`glab issue` の文 (merge の message・添付のファイルも) を出す前に、2 段で確かめます。押す commit は、押す先の remote と、public と分かったほかの remote (fork の upstream など) の追跡 ref から辿れないものです。1 段目は private な禁止語の一覧 (dotfiles-private の `public-vocab/deny.txt`。1 行 1 語) との文字のままの突き合わせで毎回流し、当たったら場所と一覧の何行目かだけを返して止めます (語そのものは会話に出しません)。2 段目は「確かめた」印で、出すもの (押す commit・タイトルと本文・asset など) に印が無ければ止め、ユーザー (指揮役から任された子の会話なら指揮役) に今回の検査をするかを聞かせます。検査は新しい skill `pjp-public-vocab-check` が、subagent に差分・commit の message・画像・本文を読ませてから印を付けます (印は `~/.local/state/pjp-public-vocab/marks`。repo の外なので push されません)。ユーザーが検査をしないと言ったときは `PJP_PUBLIC_VOCAB=skip`、禁止語も出してよいと明示したときは `PJP_PUBLIC_VOCAB=allow` で通します。同じコマンドの前の方に、commit を作る・branch を動かす・remote を足す・付け替える・ファイルを書き換えるコマンド (読むだけと分からないもの) があれば、hook の時点では押す commit や本文が決まっていないので止め、`allow` でだけ通します (分けて打つよう返します)。公開範囲は github.com を `gh repo view`、GitLab を資格情報なしの API (200 なら public、401・404 なら public でない。403 などは引けないものとして止める) で引き、private・internal とほかの host は通します。同じ script が skill の呼ぶ CLI (`check`・`mark`) を兼ね、hook から切り離して merge の前にも呼べます。共通の指示に節「public な repo へ出す」(commit を積んで push は PR を出すときにまとめて 1 回・業務の素材を依頼文や fixture に書き写さない) を足しました。Windows では同じふるまいを Rust に写し (`dotfiles-claude.exe claude-hook public-vocab-guard`。PowerShell の tool のコマンドも読み、CLI は `dotfiles-claude.exe public-vocab check|mark`)、Linux の CI が同じ試験 (`nix/tests/public-vocab-guard.test.sh`) を両方に流します。agy と Codex CLI には入れていません。反映は、Linux で `~/dotfiles/setup --update` (hook の登録は `bootstrap-claude-hook`)、Windows で `dotfiles --self-update apply` (手順 `claude-files`・`claude-hook`) で、起動し直した Claude Code から効きます。禁止語の一覧は dotfiles-private の clone に置くと効きます (無いマシンでは 1 段目を飛ばし、止めるときの文で知らせます)。

- **Orca の会話の集約ハブ `~/o` を足しました (第 1 段)。** herdr-app と hc のハブ `~/h` と同じ役割を Orca で持つハブで、`~/h` とは別に作ります。ハブの道具 `pjp hub init`・`check` に `--flavor hc|orca` を足し、`--flavor orca` は既定の場所を `~/o`、`git config pjp.hub.skill` を `pjp-orca-hub` にして、Orca 用の雛形 (`nix/pkgs/pjp-tools/crates/pjp-hc-hub/assets/hub/orca/`。AGENTS.md の入口で `pjp hub hello` を打ち skill `pjp-orca-hub` を読ませ、hook は `pjp hub guard` だけ) を書きます。ほかの種類のハブ (`~/h` に `--flavor orca`・`~/o` に hc) には何も書かずに止まり、正しい `--flavor` を添えます。AGENTS.md に書く Windows のハブの場所は、前はいつも `%USERPROFILE%\h` でしたが、`--dir` に渡した場所にしました (既定の場所と同じなら既定の字、ほかは symlink・junction・短い名前を解いた字。作り済みの `~/h` は変わりません)。`pjp hub hello` は、Orca の端末の会話 (env に `ORCA_WORKTREE_ID` があり `HC_TERMINAL_ID` が無い) では、この端末・panel・hc の machine の代わりに「Orca の worktree」(`orca worktree current`)・「Orca」(`orca status`)・「Orca の repo の登録」(`orca repo list` に `~/o` があるか) の行を出し、ハブの種類と会話の形が合わない (Orca で `~/h` を開いた・herdr-app で `~/o` を開いた) ときはハブの行を !! にして正しいハブを示します。`pjp hub guard` の止める理由の文は、Orca のハブでは `pjp-orca-hub` の手順 (Orca の子 worktree) を指します。Orca のハブの会話の決まりは新しい skill `pjp-orca-hub` (`nix/files/claude/skills/pjp-orca-hub/`) で、土台の `pjp-hc-hub` を読み替えて使い、repo を変える子は Orca の子 worktree (`orca worktree create --parent-worktree active`) で立て、報告と問いを Orca の mail で受けます。skill は Windows では `windowsOrca` と `herdrHub` の両方が on のホスト、Linux では `herdrCore` のホストに置きます。Windows の runner に、`%USERPROFILE%\o` を `pjp-hub.exe init --dir %USERPROFILE%\o --flavor orca` で作る手順 `orca-hub` (order 98。道具の switch は `windowsOrca` と `herdrHub`) を足しました。Orca への登録 (`orca repo add`) は動いている Orca に頼むため runner はせず、ハブを作ったときに Orca の画面の Add Project で登録するよう ※ で知らせます。反映は Windows で `dotfiles --self-update apply` (道具は手順 `pjp-tools`、ハブは手順 `orca-hub`) の後、Orca に `~/o` を登録します (`win/README.md` の「Orca のハブ (~/o)」・dotfiles-private の `docs/superpowers/specs/2026-12-11-orca-hub-design.md`)。

- **skill `pjp-dotfiles-apply-all` が、hc の接続先の Linux・WSL・macOS では setup を回線から切り離して流し、線が切れても終わりまで待ってログを拾うようにしました。** 前は `hc exec --timeout 600` の 1 本で setup の終わりまで待っていたので、途中で線が切れると (手元の回線が変わった・hc の core が立て直った) `lost the line to <machine> during the call` (終了コード 5) で返り、setup は向こうで動き続けていても出力が全部失われていました。今は向こうで `systemd-run --user` の unit (linger があるとき。無ければ `setsid nohup`、`setsid` の無い macOS は `nohup`) として起こし、ログを `~/.cache/dotfiles-apply/<時刻>.log`、終了コードを `<時刻>.rc` に書きます。手元は 10 秒ごとの短い `hc exec` で終わりを見に行き、返らなければ `hc machine ls --json` の state が connected に戻るのを待って見直し (全体で 30 分まで)、ログを手元のファイルへ拾います。起こす前に向こうで setup と `home-manager switch` が動いていないかを見て、前に切り離して起こしたものなら新しく起こさずにそれを待ち、ほかのものなら終わるのを待ってから起こします。これを 1 本でする script を skill に置きました (`scripts/detached-apply.sh` と、向こうで標準入力から流す `scripts/target.sh`。試験は `nix/tests/pjp-dotfiles-apply-all.test.sh`)。1 台ぶんの手順 (OS の判定・流す・待つ・ログを拾う・状態と備考) は `references/run-one.md` に分け、Windows の接続先で線が切れたときに向こうの runner が終わるのを待って流し直す手と、備考に拾うもの (`!! 取得 (fetch) に失敗しました` と gh のログイン切れの `gh auth refresh -h github.com`・ローカル flake が前の雛形・mise の残りの名前・plugin の案内) を足しました。ローカルの Linux と Windows は前と同じ形で流します。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **dotfiles の最新化と適用を 1 台にだけ流す公開 skill `pjp-dotfiles-apply-single` を足しました。** 引数に machine (`hc machine ls` の名前か、この PC を指す `local`) を渡せばそれに流し、無ければ `hc machine ls --json` のマシンを state つき (`connected` を先に) と `local` を選択肢に出して聞きます。`connected` でないマシン・`hc machine ls` に無い名前には流さず、状態を出して止まります (`hc` の無いマシンでは `local` だけが候補です)。1 台ぶんの手順は `pjp-dotfiles-apply-all` の `references/run-one.md` に従い、同じ列の表 (1 行) で報告します。pack は `machine` です。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **skill `pjp-dotfiles-apply-all` と `pjp-dotfiles-apply-single` を明示呼び出し専用にしました。** どちらも全マシン (か 1 台) に setup と Windows の runner を流す重い操作なので、frontmatter に `disable-model-invocation: true` を足し、ユーザーが `/pjp-dotfiles-apply-all`・`/pjp-dotfiles-apply-single` と打ったときだけ動くようにしました (Claude が自分の判断では呼びません)。description も「明示的に呼ばれたときだけ読む」形に直しました。Claude Code の `skillOverrides` では、この 2 つは pack `machine` に入っていても名前だけ (`name-only`) にしません。Antigravity と Codex CLI はこの鍵を読まないので、そちらでは今までどおりです。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **Windows の Claude Code の `settings.json` の `env` に `CLAUDE_CODE_USE_POWERSHELL_TOOL=1` を足し、PowerShell の tool を明示で有効にしました。** Git Bash のある Windows では既定で有効のはずの tool ですが、既定に頼らず決まった形にし、Bash の deny の規則を足しても PowerShell の tool が黙って切れないようにします (コマンドを読む hook は前から `Bash|PowerShell` に張っています)。runner の手順 `claude-env` が足し、ほかの名前と同じく、この手順が持つ名前として古い値 (手で入れた `0` など) を置き換えます。Linux・macOS・WSL では opt-in (pwsh 7 が要る) なので足しません (`win/runner/tests/claude_parity.rs` の突き合わせでも Windows だけの名前として除きます)。反映は Windows で `dotfiles --self-update apply` (この手順だけなら `dotfiles apply --steps claude-env`) で、起動し直した Claude Code から効きます (`win/README.md` の `claude-env` の行)。

- **Claude Code の `settings.json` の `env` に `CLAUDE_CODE_SEND_FEEDBACK=0` と `DISABLE_FEEDBACK_COMMAND=1` を足し、Claude の会話から Anthropic へ feedback を送る口を止めました。** どちらも Claude Code の公式の env で、`CLAUDE_CODE_SEND_FEEDBACK=0` は Claude が下書きする feedback (SendFeedback。送ると会話の transcript も付きうる) を、`DISABLE_FEEDBACK_COMMAND=1` は `/feedback` と同じ口の `/bug`・`/share`、それに Claude が下書きする feedback を止めます。host option は無く、どのホストでも入ります。Linux・WSL・macOS は home-manager が `~/.local/state/dotfiles/claude-env.json` の `managedVars`・`vars` に足し、`bootstrap-claude-env.sh` が `settings.json` の `env` へ写します。Windows は runner の手順 `claude-env` が同じ 2 つを足し、Linux の CI が `win/runner/tests/claude_parity.rs` で、Windows の名前と値が Linux の `vars` と過不足なく同じかを突き合わせます (片方だけにある `CLAUDE_CODE_SHELL`・`GCM_INTERACTIVE` は除きます)。`settings.json` の `env` に置くので、`claude`・`claude-<名前>`・`hc run`・T3 Code のどれで起こしても効き、起動し直した Claude Code から効きます。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です (`nix/README.md` の「Claude の会話からの feedback の送信を止める」)。

- **skill `pjp-secrets` と共通指示の「シークレット」を、1Password を使うホストと使わないホストで別の文にして配るようにしました。** 1.3.0 では両方の場合の文を全ホストに載せ、skill が実行時に控え `~/.local/state/dotfiles/one-password.json` を読んで決めていました。skill と共通指示を組み立てる render (Linux の `nix/lib/agent-render.nix`・`nix/scripts/agent-render.sh`、Windows の runner の `agent_render`) に、ホストの値で出し分ける条件ブロック `<!-- @host: onePassword -->` / `<!-- @host: !onePassword -->` (`<!-- @else -->`・`<!-- @end -->` で閉じる) を足し、値は Linux・WSL・macOS が `dotfiles.onePassword.enable` (setup が配る private・公開の skill は `group.json` の `tools.onePassword`。`agent-render.sh host-features`)、Windows がホストの値の `[tools] onePassword` から取ります。1Password を使うホストには 1.3.0 の前の文をそのまま、使わないホストには、会話に貼らせない・端末に出さないを必須に、ファイルに平文で書かないを努力義務にした短い文 (op の手順は載せない) を配ります。控え `one-password.json` は書かなくなり、Linux は home-manager が消し、Windows は手順 `one-password` が残ったファイルを apply で消します。書き方は `nix/files/claude/skills/README.md` の「3 エージェント向けの条件分岐と対象指定」です。反映は、Linux で `~/dotfiles/setup --self-update --update`、Windows で `dotfiles --self-update apply` です。

- **herdr-app の worktree を消す小窓 (`pjp-worktree-remove`) が、hc の core の握る空のフォルダで分かりにくく落ちていたのを直し、core が worktree を今のフォルダにして起きるのを防ぐ手を足しました。** hc の core (`herdr-core serve`) は起こした hc の今のフォルダを受け継ぎ (upstream の Windows の `spawn_detached` は `CreateProcessW` に今のフォルダを渡しません。`hc update`・`herdr-core.exe update --from` も、打った hc が新しい core を起こします)、core が起こす hold と machine のつなぎ (`wsl`・`wslhost`・`ssh`) もそのフォルダを握り続けるので、Windows ではその worktree を消すと空のフォルダが残り、小窓は 4 回待った後に PID を並べた ✗ で終わっていました。小窓は、フォルダを消せなかった初めの失敗で握り手を調べ (親の PID と、herdr-core・hc のコマンドラインも読みます)、hc の core の一族が握っていれば待たずに打ち切って、✗ でなく「空のフォルダが残った」の警告にしてわけを出し、フォルダを herdr-app の home の `pjp-worktree-remove.leftovers.json` に控えます。控えたフォルダは、次に小窓を開いたときに裏で見て、控えの repo の worktree の登録に無く、リンクでなく、中身が空なら消します。防ぐ手として、pjp の道具 (`pjp child`・`pjp mark`・`pjp hub`) は hc と herdr-app の CLI をいつもホームで起こし (`pjp-core` の `herdr::command`)、`Install-HerdrApp.ps1` は `herdr-core.exe update --from` を `%USERPROFILE%` で打ち、`pjp hub hello` (Windows のハブ) は core の今のフォルダが worktree の中なら「hc の core」の行に !! を出します。`hc server restart` では、そのとき動いている hold が残るので、握られたフォルダは消えません (`win/README.md` の「hc の core の今のフォルダ」・dotfiles-private の ADR 156)。反映は、Windows で `dotfiles --self-update apply` (mod は手順 `herdr-app-mods`、pjp の道具は手順 `pjp-tools`)、Linux で `~/dotfiles/setup --update` です。

- **Windows の runner に、LINE のデスクトップ版を入っていなければ入れる手順 `line` を足しました。** LINE は winget の source (winget-pkgs) に無く、Microsoft Store の source (`msstore`) にだけある (`XPFCC4CD725961`) ので、`Install-WingetApp.ps1` に `-Source` (既定は `winget`。`msstore` も受けます) を足し、`winget list`・`winget install` の `--source` に渡すようにしました。msstore の source の同意 (Terms of Transaction) とパッケージの同意 (Microsoft Store のライセンス条項と LINE の利用規約) は、今までどおり渡している `--accept-source-agreements`・`--accept-package-agreements` で済ませます。runner の `winget_app!` の表には省ける `source:` の欄を足しました (ほかのアプリは今までどおり winget の source です)。道具の switch は `windowsLine` で、ほかの版を固定しない winget のアプリと同じく all で on、minimum では off です。LINE はこのユーザー (`%LOCALAPPDATA%\LINE`) に入り (UAC の確認は出ません)、入れ終えても起動しません (サインインは LINE を開いて手でします)。入れた後は LINE が自分で上がります。winget 以外で入れた LINE は `winget list --source msstore` で見つからないことがあり、そのときは 1 度だけ msstore から入れ直します。反映は Windows で `dotfiles --self-update apply` (LINE だけなら `dotfiles --self-update` の後に `dotfiles apply --steps line`) です (`win/README.md` の「LINE (Microsoft Store の source)」)。

### 移行手順 (Migration)

ホストの値を書き換えずに済みます。いつもの更新と、Claude Code の起こし直しで揃います。

1. **更新の実行**:
   - Linux・WSL・macOS (bash): skill・hook・共通の指示・Claude Code の `settings.json` の `env` を配り直すので、`--update` を付けて流します。
     ```sh
     ~/dotfiles/setup --self-update --update
     ```
   - Windows (PowerShell): hook・Claude Code の設定と `env`・pjp-tools・herdr-app の mod・Orca のハブ・LINE の手順を流します。
     ```powershell
     dotfiles --self-update apply
     ```
2. **Claude Code の起こし直し**: hook `public-vocab-guard` と、`settings.json` の `env` に足した値 (feedback を送る口を止める 2 つと、Windows の `CLAUDE_CODE_USE_POWERSHELL_TOOL`) は、動いている Claude Code には効かないので、更新の後に起こし直します。
3. **禁止語の一覧を置く** (任意): hook と検査の CLI の 1 段目 (決まった語の突き合わせ) は、dotfiles-private の clone に `public-vocab/deny.txt` (1 行 1 語。空行と `#` の行は飛ばす) を置いたマシンで効きます。置かないマシンでは 1 段目を飛ばし、止めるときの文で知らせます。
4. **Orca のハブの登録** (Orca を使う Windows のマシンだけ): 更新で `%USERPROFILE%\o` ができたら、Orca の画面の Add Project で登録します (`win/README.md` の「Orca のハブ (~/o)」)。

## 1.3.0 — 2026-12-10

- **1Password を使わないホストでは、skill `pjp-secrets` の「値をファイルに平文で書かない」を努力義務にしました。** ホストの設定 (Linux・WSL・macOS は `dotfiles.onePassword.enable`、Windows はホストの値の `[tools] onePassword`) を、dotfiles が `~/.local/state/dotfiles/one-password.json` (Windows は `%USERPROFILE%` からの同じ相対パス) に `{"enable":<bool>}` で書きます (Linux は home-manager が全ホストに、Windows は runner の新しい手順 `one-password` (order 50・いつも) が)。skill はこれを読み、`false` のホストでは、平文を避ける手 (op・CI のシークレット・ユーザーの端末での `read -s`・道具のログイン) が無いときだけ、値をユーザーが自分の端末で書き、権限 600 (Windows は本人だけが読める ACL)・git に載らない・置き場所をチケットに残す、という条件で local のファイルに置くことを許します。控えが無い・読めないホストは今までどおり必須です。会話に貼らせない・端末に出さないはどのホストでも必須で、commit・チケット・cc-page・ログ・crontab の行・unit の `Environment=` にはどのホストでも書きません。共通の指示 (`nix/files/agents/INSTRUCTIONS.md` の「シークレット」) も同じ方針にしました。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です (skill `pjp-secrets` の「1Password の無いホスト」)。

- **Codex CLI の composer の Enter を「すぐ送る」(submit) に戻しました。** 1.1.0 で入れた部分管理は `[tui.keymap.composer]` を `queue = "enter"`・`submit = "ctrl-enter"` にしていましたが、hc send (herdr の space 間のやり取り・`pjp child send`・`pjp child report`・panel の送信) は文を貼り付けて Enter で送るので、作業中の Codex には列に積まれるだけでターンが終わるまで届きませんでした (Windows の herdr-app の上の `codex.exe` には Ctrl+Enter も届きません)。管理する値を `queue = "tab"` (Codex の既定の queue のキー)・`submit = ["enter", "ctrl-enter"]` にし、前の値の `config.toml` もこの 2 キーだけ書き換えます (他のキーとコメントは残します)。agy の `prompt.submit_alternate` は変えていません。反映は、Linux で `~/dotfiles/setup --update` (`bootstrap-codex-config.sh`)、Windows で `dotfiles --self-update apply` (手順 `codex-config`) です。動いている Codex には効かないので、起こし直してください。

- **ハブの panel (herdr-app の mod `pjp-hub-panel`) が、図の marks の `period` を秒のつもりで書いた値 (`1.6` など) で、panel 全体を描き直せなくなっていたのを直しました。** herdr-app の `loop()` (点滅する枠 pulse・行き来する点 dot) と `spin()` (流れる点 flow の輪) は、数でない・有限でない・100 ms より短い・24 時間 (86400000 ms) より長い period で投げ、描き直し全体が「This view could not be re-rendered」で止まって前に描けた版のままになります。mod の `mark()` は pulse・dot の period を 100〜86400000 に収め (`1.6` は 100 ms の速い点滅になります)、無い・数でない・0 以下なら既定 (pulse 1600・dot 2200) にします。flow の speed も、0・負・数でなければ既定の 40 px/s にし、輪が 1 回りする ms を同じ範囲に収めます。同じく herdr-app が投げる、`#` の後が 3・6・8 桁の 16 進でない color (打ち間違えた `#e5c07` など) は既定の色にし (`#rgba` は `#rrggbbaa` に広げます)、オブジェクトの label の text は空の字にし、オブジェクトでない mark・配列でない marks・字でない src でも投げないようにしました。`pjp hub bake` も period を同じ範囲に収めて焼き、`!!` の行で知らせます。skill `pjp-hc-hub` の `references/panel-figures.md` の「動きの置き方」に period の単位 (ミリ秒)・既定・範囲を書き、「確かめる」の script が period・speed・color の形も見るようにし、雛形 `assets/panel/sections.json` と `references/panel.md` の例の pulse に `"period": 1600` を書き、`panel.md` の古い mod の見分けの 1 行に `marks の period` を足しました。mod の試験 `win/herdr-app/pjp-hub-panel.test.mjs` に、herdr-app と同じく投げる偽の `loop()`・`spin()`・`child()` で marks の読み方を確かめる試験を足しました。反映は Windows で `dotfiles --self-update apply` (mod は手順 `herdr-app-mods`、`pjp hub bake` は手順 `pjp-tools`、skill は skill の手順が置き直します)、Linux で `~/dotfiles/setup --update` です (`main.js` の頭のコメントの「marks の period」)。

- **Linux・WSL・macOS の `~/dotfiles/setup --self-update` が、本体に続けて skill などの clone (dotfiles-private・agent-skills-private (旧 claude-skills)・agent-skills) も取る・進めるようにしました。** Windows の `dotfiles --self-update` と揃えます。dotfiles-private と agent-skills-private は clone があるときだけ fetch して fast-forward し (gitViaGh のマシンは gh の資格情報で先に試します。無ければこのホストでは使わないとして何もしません)、公開の agent-skills は無ければ資格情報なしの HTTPS で clone します。privateSkills が off のホストは agent-skills-private を、claude・agy・codex がどれも off のホストは agent-skills を見ません。取り方は配る手順の取得の部分そのもので、`bootstrap-agent-skills.sh`・`bootstrap-claude-skills.sh` に足した `--fetch-only` (取る・進めるだけで配らない) と、`bootstrap-dotfiles-private.sh` を呼びます。未 commit の変更・upstream 無し・fast-forward できない clone は触らずに警告し、オフラインでも止めず、警告は最後のまとめに `[clone の更新]` で載ります。本体を更新できたときは exec し直した新しい `setup.sh` が流すので、この版より前の本体からでも 1 回目の `--self-update` から効きます。配るのは今までどおり `--update` で、clone だけ進めると配った `SKILL.md` は古いまま `scripts/`・`assets/` は進めた clone を指すため、配る手順を流さない実行では残りの手作業で `--update` を知らせます。ふだんは `~/dotfiles/setup --self-update --update` で両方を流してください (`nix/README.md` の「clone も進める」)。

- **固定した `herdr-core` を 0.1.22 から 0.1.23 に上げ、0.1.23 の暗黙の起動でも gitViaGh の組が hc の子に届くようにしました。** 0.1.23 は、止まった core を暗黙に起こすとき (`hc ls`・`hc run`・`herdr-core connect` など) に呼んだ process の env を捨てて login の環境だけで立つので、包み (`nix/pkgs/herdr-core`) が足していた `GIT_CONFIG_*` (GitHub を gh の資格情報で通す組) が落ちます。gitViaGh のホストでは `~/.profile` と config.fish の login の初期化に、hc が login の環境を取り込むとき (`HC_LOGIN_CAPTURE` がある) だけ同じ組を足す行を置き、package の検査が本物の binary にその名前があるかを確かめます。`herdr-app` は 0.1.18 のままです。

- **この repo で PR を出す前に、diff で変えた名前の参照元 (呼ぶ側) と文字で結ばれた所 (言語をまたぐ label・雛形と配った写し・README と skill に同じことを書いた所・版の固定) を置き去りにしていないかを確かめる仕組みを入れました。** repo の skill `.claude/skills/pjp-dotfiles-ref-review` が rg と LSP で洗って同じ diff で直したかを確かめ、確かめ終えた HEAD に印を付けます。印の無い HEAD で `gh pr create`・`gh pr new`・`gh pr ready` を打つと止める hook を、Claude Code (`.claude/settings.json`)・Antigravity (`.agents/hooks.json`)・Codex CLI (`.codex/hooks.json`) の repo の設定に登録しました (確かめの要らない PR はコマンドの頭に `REF_REVIEW_SKIP='<わけ>'`)。文字で結ばれた所に付けた印 (`<name>.LINT.IfChange`・`<name>.LINT.ThenChange`) は新しい workflow `.github/workflows/ref-review.yml` が書き方と片方だけの変更を確かめ、`nix.yml` の lint は 4 つの `rust-toolchain.toml` の `channel` が同じかを比べます。T3 Code と ghq の版の写しも Windows の試験で突き合わせます。`AGENTS.md` に「変える前に参照元を洗う」「コメント」「review」の段を足しました。この repo で作業するときだけ効くもので、各 PC での反映は要りません。

### 移行手順 (Migration)

ホストの値を書き換えずに済みます。いつもの更新だけで揃います。

1. **更新の実行**:
   - Linux・WSL・macOS (bash): 本体を更新すると exec し直した新しい `setup.sh` が clone を進めるので、v1.2.0 以前の本体からでも 1 回目から skill などの clone (dotfiles-private・agent-skills-private・agent-skills) も進みます。配り直しも要るので `--update` を付けて流します。
     ```sh
     ~/dotfiles/setup --self-update --update
     ```
   - Windows (PowerShell): herdr-core の固定した版 (0.1.23)・ハブの panel の mod `pjp-hub-panel`・pjp-tools・Codex CLI の設定・skill `pjp-secrets` を入れ直します。
     ```powershell
     dotfiles --self-update apply
     ```
2. **hc の core の立て直し** (gitViaGh のホストで hc を使うマシンだけ): 立っている core は前の版と前の env のままなので、更新の後に login の環境で立て直します。立っている端末 (会話) は残り、新しい版と env は次に立てる端末から効きます。手順は `nix/README.md` の「hc の core の env と hc の子の PATH」です。
   - SSH 先の Linux: herdr-app の外の素の SSH のログインで `hc server restart --fresh`
   - WSL: Windows の PowerShell から `wsl.exe -d <ディストリビューション> --cd '~' -e bash -lc 'hc server restart --fresh'`
3. **Codex CLI の起こし直し** (Codex CLI を使うマシンだけ): composer の Enter を「すぐ送る」に戻した設定は、動いている Codex には効かないので、更新の後に起こし直します。

## 1.2.0 — 2026-12-10

- **Antigravity (agy) と Codex CLI にも superpowers の skill を配り、念押しの run-through (superpowers の skill を読んだ直後に「PR まで走り切る」を差し込む) を足しました。** superpowers (`obra/superpowers`) の版・tag の zip の SHA-256・配る skill を `nix/pkgs/superpowers/release.json` に固定し (今は v7.0.2。Claude Code の公式の plugin と同じ commit)、Linux では home-manager が `~/.gemini/config/skills`・`~/.codex/skills` に張り、Windows では runner の新しい手順 `agy-superpowers`・`codex-superpowers` (order 52) が zip を落として SHA-256 と skill の名前を照らしてから写します。skill の本文は書き換えません (upstream の skill は道具に中立で、`using-superpowers` の `references/antigravity-tools.md`・`codex-tools.md` が読み替えの表です)。Claude Code は今までどおり plugin で入れます。agy・Codex には Skill tool が無く skill の `SKILL.md` をファイルとして読むので、念押しのアダプタが「skill の置き場の `<名前>/SKILL.md` を読んだ」(agy は `read_file`・`view_file`、Codex はシェルのコマンド) を Skill に直し、`run-through-nudge.sh` (Windows は Rust の版) が `PJP_HOOK_AGENT` のときに素の名前を `superpowers:<名前>` と読んで、文の正本の場所をそのエージェントの `AGENTS.md` にします。人が `/<名前>` (agy)・`$<名前>` (Codex) で呼んだ skill は本文が直に入って道具の呼び出しが無いので、知らせません。反映は、Linux で `~/dotfiles/setup --update` (home-manager が skill と hook を置き、`bootstrap-agy-hooks.sh`・`bootstrap-codex-hooks.sh` が登録します)、Windows で `dotfiles --self-update apply` (手順 `agy-superpowers`・`codex-superpowers`・`agy-hooks`・`codex-hooks`) です。Codex は足した hook を `/hooks` で信頼すると動きます (`nix/README.md` の「superpowers を agy・Codex に配る」・`win/README.md` の「superpowers の skill (agy・Codex)」)。

- **Windows の runner に、Orca の匿名の使用状況データの送信 (テレメトリ) を切るユーザー環境変数を置く手順 `orca-settings` を足しました。** Orca の「匿名の使用状況データを共有する」の値は Orca の SQLite にあってファイルで書けないため、Orca が画面の値より先に見る環境変数 `ORCA_TELEMETRY_DISABLED=1` と `DO_NOT_TRACK=1` を、このユーザーの環境変数に置きます。`DO_NOT_TRACK` はほかの道具も読む汎用の変数なので、それを読むほかの道具の送信も止まりえます。道具の switch は Orca を入れる手順 `orca` と同じ `windowsOrca` (all で on・minimum では off) で、`orca` (order 97) の後 (order 98) に流れます。読み書きと、別の値が入っているときに上書きする扱いは `t3-code-settings` の `T3CODE_TELEMETRY_ENABLED` と同じで、runner の共通の `steps/user_env.rs` に移しました。動いている Orca には効かないので、書いたら Orca を終えて (タスクトレイからも) 起こし直してください (apply の行の ※ も知らせます)。反映は Windows で `dotfiles --self-update apply` です (`win/README.md` の「Orca のテレメトリ」・dotfiles-private の `docs/adr/154_win_orca_telemetry_env_*`)。

- **Windows に配る Orca の keybindings.json で、worktree (サイドバーの workspace の行) の上下移動を `Alt+↑↓` にしました。** `win/orca/keybindings.json` は worktree の移動 (`worktree.navigateUp`・`worktree.navigateDown`) を `Mod+Alt+ArrowUp`・`Mod+Alt+ArrowDown` (Windows では `Ctrl+Alt+↑↓`) にしていましたが、Windows の Orca 1.4.286 ではそのキーで worktree が移りませんでした。Orca 1.4.286 の renderer のキー処理は `e.getModifierState('AltGraph')` が true の keydown を何もせずに捨て、Windows は左の Ctrl と Alt を同時に押すと AltGr を押したとみなすので、Ctrl+Alt を含むキーは Orca に届きません (2026-12-12 に Orca のコードと Windows で確かめました)。そこで `Alt+ArrowUp`・`Alt+ArrowDown` にしました (Orca の既定は `Mod+Shift+ArrowUp`・`Mod+Shift+ArrowDown` で、既定のキーに `Alt+↑↓` を使うものはありません)。tab の移動 (`Ctrl+↑↓`) と `Ctrl+W` を端末へ渡す割り当ては変わりません。反映は Windows で `dotfiles --self-update apply` の後、Orca を起動し直します (手順 `files` が `%USERPROFILE%\.orca\keybindings.json` を配り直します。Orca 1.4.286 は、ファイルを書き換えただけではキーが替わりませんでした。`win/README.md` の「Orca の keybindings.json」)。

- **Antigravity (agy) と Codex CLI にも、Claude Code の念押しの hook (nudge) を入れました。** 判定は今の hook (Linux は `nix/files/claude/hooks/` の bash の版、Windows は runner の Rust の版) をそのまま使い、エージェントごとの入出力の形を直すアダプタを挟みます。Linux では agy・Codex とも、pr-assignee (assignee なしで PR を作った)・video-offer (PR を作った・設計を書き出した)・lang (作り始め・依存を足すコマンド) の 3 つを、Windows では Windows の Claude Code と同じく pr-assignee を入れます。Codex は PreToolUse・PostToolUse の `additionalContext` で文脈に文を足せるので、Claude Code と同じ event に置きます (`nix/files/codex/hooks/codex-nudge-adapter.sh`・Windows は `codex-hook pr-assignee-nudge`。video-offer は `apply_patch` の `*** Add File:` を「新しく作った」と読みます)。agy の PostToolUse には文脈に文を差し込む口が無い (出力は道具の結果を差し替える `overwriteResult` だけ) ので、道具の結果は書き換えず、PostToolUse では念押しの文を会話ごとの控え (`<artifactDirectoryPath>/scratch/dotfiles-nudge.jsonl`) に書くだけにし、PreInvocation (次にモデルを呼ぶ前) で控えを取り出して消し、同じ文を 1 回にまとめて `injectSteps` の `systemMessage` で差し込みます (`nix/files/agy/hooks/agy-nudge-adapter.sh`・Windows は `agy-hook pr-assignee-nudge` と `agy-hook nudge-inject`)。agy の PreToolUse にも差し込む口が無いので、agy の lang はコマンドを打った後の知らせになります。skill の有る無しはそのエージェントの skill の置き場で見て、lang の文の Claude Code 固有の言い方 (`Skill tool`・`CLAUDE.md`・`.claude/rules`) は、アダプタが渡す `PJP_HOOK_AGENT` で外します。run-through (superpowers の skill を読んだ直後) は、superpowers がまだ agy・Codex に配られていないので入れていません (後の PR で配る予定)。反映は、Linux で `~/dotfiles/setup --update` (home-manager が hook を置き、`bootstrap-agy-hooks.sh`・`bootstrap-codex-hooks.sh` が登録します)、Windows で `dotfiles --self-update apply` (手順 `agy-hooks`・`codex-hooks`) です。Codex は足した hook を `/hooks` で信頼すると動きます (`nix/README.md` の「Antigravity (`agy`) の設定と導入」「Codex CLI の設定と導入」・`win/README.md` の「Claude Code の設定」の念押しの表)。

- **Windows の runner に、cc-pages (cc-page のページを見せるローカルの web ビューア。自作の OSS) を入れて常駐させる手順 `cc-pages` を足しました。** 道具の switch は `windowsCcPages` で、Linux の `dotfiles.ccPages.enable` と同じく all で on、minimum では off です。`win/cc-pages/release.json` に固定した版の Release の zip (`cc-pages-windows-<amd64|arm64>.zip`) を落とし、SHA-256 を固定した値と比べ、`cc-pages.exe --version` が固定した版を名乗るのを確かめてから `%LOCALAPPDATA%\dotfiles\bin\cc-pages.exe` に置き、ユーザーの PATH に足します。常駐はタスク スケジューラの task (今のユーザーのログオンと 1 分ごと。`cc-pages-serve-<SID>`) で、`conhost.exe --headless` から `cc-pages serve` を窓なしで起こし、`http://localhost:<port>` が答えるのを確かめます (exe・config.toml・task を替えたら serve を止めて起こし直します)。待ち受けの port はホストの値の `[ccPages] port` (Linux の `dotfiles.ccPages.port`。書かなければ 7777) で、書いたホストだけ `%USERPROFILE%\.config\cc-pages\config.toml` に `addr` を書きます。同じ port を status line の 📄top (statusLine の command の `--cc-pages-port`) と footer の cc-page の規則にも入れます (`windowsCcPages` によりません)。固定した版は cc-pages の v0.1.1 (amd64・arm64) です。反映は Windows で `dotfiles --self-update apply` です (`win/README.md` の「cc-pages」)。

- **Windows の runner の手順 `rufus` が、Rufus のスタートメニューのショートカットも置くようにしました。** winget の portable は exe を置いて PATH に足すだけでショートカットを作らず、スタートメニューの検索は PATH を見ないので、入れた Rufus がスタートメニューに出ませんでした。`Install-WingetApp.ps1` に `-Shortcut <名前>` (`-Command` と組で渡す) を足し、このユーザーのスタートメニュー (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\<名前>.lnk`) に、winget の置き場所 (`%LOCALAPPDATA%\Microsoft\WinGet\Packages\<ID>_<source>\`) の exe を指すショートカットを置きます (アイコンは exe のもの。UAC は出ません)。置き場所の名前に版は入らないので `winget upgrade` でも指す先は変わりません。`WinGet\Links` の別名は、開発者モードでない Windows では作られないので指しません。ショートカットが無い・指す先が今の exe と違うときは、入っていても `-Check` が終了コード 1 と「→ … で揃える」を出し、apply が作り直します。手順 `rufus` は `-Shortcut Rufus` を渡します。反映は Windows で `dotfiles --self-update apply` です (Rufus が入っている PC なら、`dotfiles --self-update` の後に `dotfiles apply --steps rufus` でショートカットだけ足せます。`win/README.md` の「winget のアプリ」)。

- **Windows の runner に、Orca (`stablyai/orca` の desktop app。winget の `StablyAI.Orca`) を固定した版で入れる手順 `orca` を足しました。** 道具の switch は `windowsOrca` で、all で on、minimum では off です。版は `win/orca/Install-Orca.ps1` の `-Version` の既定値 (`1.4.286`。winget-pkgs に載って 7 日以上たった最新の版) で、Thorium Reader と同じく入っていないときだけ入れて `winget pin` を足し、入っていれば上げません。per-user の installer なので UAC の確認は出ません。入れた後は Orca が自分で上げるので、Orca の Settings → Updates の「Update delay」を 7 days にしてください。新しい版の知らせ (`pin-updates`・`winget-versions`・`check-winget-version.sh --dates orca`) にも載せました。反映は Windows で `dotfiles --self-update apply` (Orca だけなら `dotfiles --self-update` の後に `dotfiles apply --steps orca`) です (`win/README.md` の「Orca」)。

- **ハブの panel (herdr-app の mod `pjp-hub-panel`) のまとめのペインに「問い N 件」と「開く」のボタンを足しました。** panel.json に問いがあり、同じ tab に問いのペインが無いときだけ出し (自動では開かない)、押すとハブの端末を右に割って問いのペインを開きます。ハブが問いを書いたのに問いのペインを開き忘れた・割るのに失敗した・ユーザーが閉じたときに、ユーザーが自分で開けます。合わせて pjp-tools に `pjp hub panel questions --scratchpad '<会話の scratchpad>' [--open | --close]` を足しました。問いのペインを控え (`hub-panel-panes.json`) でなく hc の doc herdr-app から引き、控えを合わせ、`--open` は無ければ開き、`--close` は全部閉じます (ボタンで開いたペインも数えるので、問いのペインが 2 つにならず、答えの後に閉じられます)。skill `pjp-hc-hub` の `references/panel.md` の「問いを出す」「答えが届いたら」「開き直す」をこの道具の手に替えました。mod の試験 `win/herdr-app/pjp-hub-panel.test.mjs` を足し、CI の workflow `pjp-spaces` が流します。

- **Windows の runner に、Rufus (USB にイメージを書く道具。winget の `Rufus.Rufus`) を入っていなければ入れる手順 `rufus` を足しました。** 道具の switch は `windowsRufus` で、ほかの版を固定しない winget のアプリと同じく all で on、minimum では off です。Rufus は exe の portable で、このユーザーに入ります (入れるときに UAC の確認は出ず、Rufus を起こすたびに出ます。昇格した PowerShell では winget が入れないので、普通の PowerShell で流してください)。入っているかは `winget list` と PATH の `rufus` (`-Command rufus`) で見ます。反映は Windows で `dotfiles --self-update apply` (Rufus だけなら `dotfiles --self-update` の後に `dotfiles apply --steps rufus`) です (`win/README.md` の「winget のアプリ」)。

- **ハブの会話が panel (herdr-app の mod `pjp-hub-panel`) のまとめを、一発目に道具の 1 手で開くようにしました。** pjp-tools に `pjp hub panel open --scratchpad '<会話の scratchpad>'` を足しました。panel を使えるハブ (hc の端末の中・ハブの中・herdr-app の home に mod の `main.js`・PATH に herdr-app と pwsh 7.3 以降) で、初めの panel.json (title は space の名前、進み具合の木の根にその会話の行) を `<scratchpad>\hub-panel\panel.json` に書き (無いときだけ)、会話の端末のペインを割って role summary で開き、`pane.swap` で端末の左へ移し、split で動いたキーボードを戻し、控え `<scratchpad>\hub-panel-panes.json` と label `pjp.panel` を書くまでを 1 回で打ちます。もう開いているか (同じ panel.json か) は、herdr-app がこのマシンの tab のペインを書く hc の doc `herdr-app` で確かめ、開いていれば開きません (欠けた控えと label だけを埋めます)。見ていない tab で開いたときは、ユーザーが来たときにキーボードを端末へ戻す `pjp hub panel refocus` を出します。`pjp hub hello` に panel の行を足し、開いていなければ開くコマンドを出します。ハブの雛形の hook (`pjp mark hook prompt`・`stop`) は、panel を開いていない会話 (label `pjp.panel` が無い) に、最初の発言で開くコマンドを差し込み、ターンの終わりにその会話で 1 回だけ続けさせます (知らせたことは label `pjp.panel.nudged` に残し、2 回目は止めません)。T3 Code の会話・mod の無いハブ・pwsh 5.1 しか無いハブでは、どれも何もしません。skill pjp-hc-hub の「1. 会話の始め」と `references/panel.md` の「開く」を、道具で開く手に書き直しました (`/pjp-hc-hub-panel` と `/pjp-hc-hub-panel-qa` が panel を開く手も同じ道具にしました)。反映は、Windows で `dotfiles --self-update apply` (手順 pjp-tools が道具を、skill の手順が skill を置き直す。雛形の hook の登録は変えていないので、作り済みの worktree の会話でも効きます) です (dotfiles-private の `docs/superpowers/specs/2026-12-09-hub-panel-first-open-design.md`)。

- **Windows の runner に、Discord の「起動時に自動で開く」と「システムトレイに最小化」を off にする手順 `discord-settings` を足しました。** どちらも Discord の設定 (System → General) のトグルで、既定は on です。道具の switch は Discord を入れる手順 `discord` と同じ `windowsDiscord` (all で on・minimum では off) で、`discord` (order 97) の後 (order 98) に流れます。自動起動は settings.json ではなくこのユーザーのレジストリの値なので、`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` と `…\Explorer\StartupApproved\Run` の値 `Discord` を消します (Discord の画面でトグルを off にしたときと同じです。Discord が動いていても消します)。トレイへの最小化は `%APPDATA%\discord\settings.json` の `MINIMIZE_TO_TRAY` を `false` にします (ほかのキーと順は残し、Discord と同じ形で書きます。前の中身は `%LOCALAPPDATA%\dotfiles\state\discord-settings\backup\` へ写します)。Discord が動いている間に settings.json を書くと、Discord がその後に画面で変えた値を保存しなくなるため、動いていれば書かずに ⚠ で知らせます。そのときはタスクトレイの Discord を「Discord を終了」で終えてから、`dotfiles apply --steps discord-settings` を流し直してください。反映は Windows で `dotfiles --self-update apply` です (`win/README.md` の「Discord の自動起動とトレイ」・dotfiles-private の `docs/superpowers/specs/2026-12-09-win-discord-settings-design.md`)。

- **herdr-app の会話の木 (mod `pjp-convo-tree`) で、hc の親の無い space が「その他」に落ちていたのを、会話の木に寄せるようにしました。** `herdr-app do space.new` で立てた端末には hc の `parent` が付かず (hc には後から付ける手も無く)、ハブの会話がほかのマシンに作った space が木に並びませんでした。hc の `parent` の無い端末に label `pjp.parent=<住所>` (hc の `parent` と同じ形。例 `t42`・`u24/t10`) があり、その端末が生きていれば hc の `parent` と同じに扱います (後から `hc label u24/t10 pjp.parent=t42` と打てば寄ります)。それでもどの木にも入らない space は、space の名前の頭のチケット ID (`TKT-1431 aws (u24)` の形) か、中の生きている端末の label `pjp.ticket` で、同じ ID の `pjp.ticket` を持つ会話 (`pjp.role=hub` の端末) がちょうど 1 つなら、その会話のペインの下に子の space として入れます (0 個・2 個以上なら今までどおり「その他」)。寄せた space の行は、中が空の端末だけでも出し、名前のホバーに寄せ方を出します。反映は Windows で `dotfiles --self-update apply` です (`win/README.md` の「会話の木 (pjp-convo-tree)」)。

- **Claude Code on the web (claude.ai/code の cloud の VM) の対応をやめ、関わるものを外しました。** 外したのは、環境の setup script が流して VM の `~/.claude/` を組み立てる `nix/scripts/claude-cloud/` (`bootstrap-claude-cloud.sh`・`CLAUDE.cloud.md`・`skip-skills.txt`) と、その試験 (`nix/tests/bootstrap-claude-cloud.test.sh`・flake の check `bootstrap-claude-cloud-test`)、`nix/README.md` の節「Claude Code on the web (cloud) で使う」と「claude.ai/code の環境」です。cloud の bootstrap だけが渡していた `nix/scripts/bootstrap-claude-skill-overrides.sh` の `--no-host-option` も外しました (渡すと知らない引数で exit 2 になります。setup から流す形は変わりません)。hook の文言からも cloud の案内を外しました (`install-iac-guard` が IaC を止めたときの「`--no-iac-guard` で外せる」と、`docs-guard` が返す書き先の取り方の「cloud: session に足す」。Windows の runner の同じ hook も同じ)。手元の Linux・macOS・Windows の動きは変わりません。claude.ai/code に作った cloud の環境は repo からは消せないので、要らなければ claude.ai/code の環境の設定で消してください。

- **Windows の runner の手順 `op-reason` が、MSI で入れた後も導入方式を「zip」と読み、毎回の apply で MSI への移行をやり直して `msiexec` の終了コード 1603 で落ちていたのを直しました。** per-user の MSI の登録は `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall` に出るとは限らず、`Install-OpReason.ps1` はそこだけを読んでいたため登録を見落とし、同じ ProductCode の MSI を `/i` で入れ直そうとして (入れ直しは入れたときの MSI を探すが、それは消した一時ファイル) 落ち、前の中身に戻っていました (動きは変わらず、⚠ が出続けていました)。登録は Windows Installer の API で op-reason の MSI の UpgradeCode から引くようにしました (COM を使えないときだけ HKCU・HKLM の `Uninstall` と `Installer\UserData` を探します)。あわせて、登録のある MSI が新しい MSI の MajorUpgrade で上がれないとき (同じ版・新しい版・別の置き場所) は前の中身を退避して先に `msiexec /x` で外してから入れ、同じ版の Feature の変更 (`-PowerShellEntry` の付け外し) も `REMOVE=` の入れ直しをやめて同じ形にしました。落ちたときは入れかけた MSI の登録も外し (外せなければ、登録が残ったことと外すコマンドを出します)、登録だけが残って置き場所の中身と食い違う道を塞ぎました。反映は Windows で `dotfiles --self-update apply` です (`win/README.md` の「op-reason」)。

- **Windows のホストの値の受け持ち (`[runner] enable`。runner と WSL の setup のどちらが Windows へ配るかの switch) をやめました。** WSL から配る仕組みは上の項で無くなったので、runner はいつも全部の手順を流します (今 `enable = true` のホストの動きは変わりません)。`[runner] enable` を書いたホストの値は止めずに読み、check と apply に「やめた設定」と警告を出します (行を消してください。`[runner] min_version` はそのまま書けます)。受け持ちが WSL のホスト向けの分かれ道と文 (apply で流さない手順・取り込みを止める・`dotfiles list` の「(Windows だけ)」など) を外し、`win/openssh/Install-Sshd.ps1` の `-KeysFrom` (鍵の写しを置くのが runner か WSL か) も外しました。雛形 `win/templates/host.minimum.toml` から `[runner] enable` を外し、ホストの要約から受け持ちの列と行を外しました (行が残るホストには「やめた設定」の行が出ます)。

- **環境によらない公開の skill 8 個を新しい public な repo `pollenjp/agent-skills` へ移し、dotfiles はその clone から配るようにしました。** 移したのは `pjp-d3js`・`pjp-drawio`・`pjp-plantuml`・`pjp-dep-release-age`・`pjp-gh-pr-create`・`pjp-gh-repo-create`・`pjp-nix-flake`・`pjp-repo-multi-agent` で、名前 (`pjp-<名前>`) と配り方 (3 エージェント別の render・`@SKILL_DIR@`・条件ブロック・`pjp-targets`・pack の skill を名前だけにする `skillOverrides`) は変わりません。agent-skills では Claude Code の plugin `pjp` (`/pjp:drawio` の形) としても配りますが、dotfiles のマシンでは plugin を入れないでください (同じ skill が 2 つ並びます)。`pjp-secrets` と、dotfiles の道具と一緒に直す skill (`pjp-hc-*`・`pjp-dotfiles-*`・`pjp-pack-hc`) は dotfiles に残ります。
  - **Linux**: setup の新しい手順 `bootstrap-agent-skills` (`nix/scripts/bootstrap-agent-skills.sh`。order 56。Claude Code・Antigravity・Codex CLI のどれかを入れるホストで流れ、`privateSkills.enable` によりません) が、agent-skills を `$(ghq root)/github.com/pollenjp/agent-skills` へ資格情報なしの HTTPS で clone (あれば fetch して fast-forward) し、`~/.claude/skills`・`~/.gemini/config/skills`・`~/.codex/skills` へ実体展開します。clone の場所は `~/.local/state/dotfiles/agent-skills-dir` に控えます。home-manager は 8 個を配らなくなり、switch が前のリンクを外します。取れないとき (オフライン・まだ clone が無い) は警告して続け、前に配ったものは消しません。
  - **Windows**: bootstrap (`win/bootstrap/Install-Bootstrap.ps1`。どの形でも) が agent-skills を資格情報なしの HTTPS で clone し、`dotfiles --self-update` が進め (clone が無ければ同じく clone します)、runner の新しい手順 `claude-agent-skills`・`agy-agent-skills`・`codex-agent-skills` (order 51。各エージェントの道具で on) が配ります。**前からの PC は、初めの 1 回を `dotfiles --self-update` (apply を付けない) にしてから `dotfiles --self-update apply` を打ってください。** 開いている `dotfiles` 関数が呼ぶ self-update の script は pull する前の古いもので agent-skills を知らないので、初めから `dotfiles --self-update apply` を打つと、その apply では 8 個が片付けられたまま置かれません (もう一度 `dotfiles --self-update apply` を打てば揃います)。
  - dotfiles・agent-skills-private と同じ名前の skill が agent-skills にあれば、agent-skills の方は配らずに知らせます (移した後に古い写しが残る事故を、黙って片方にしないため)。移した skill の試験 (`pjp-drawio-export-test`) と skill の `flake.lock` の検査 (`lock-age`) は agent-skills の CI へ移しました。
  - 反映は Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update` の後に `dotfiles --self-update apply` です (`nix/README.md` と `win/README.md` の「公開の skill 置き場 (agent-skills)」・dotfiles-private の `docs/superpowers/specs/2026-12-08-agent-skills-plugin-design.md`)。

- **Windows の PowerShell で `ssh`・`scp`・`sftp` の後に Tab を押すと、ssh の設定の `Host` の名前が候補に出るようにしました。** PowerShell 本体にも Windows の OpenSSH にも Host の補完は無く、ファイルの名前の補完に落ちていました。`dotfiles.ps1` が `Register-ArgumentCompleter -Native` で登録し (PowerShell 7・Windows PowerShell 5.1。`ssh.exe` と打っても効く)、`%USERPROFILE%\.ssh\config` から `Include` (`config.d\*.ssh_config`) を辿って `Host` の行の名前を集め、打ちかけの語で前方一致で絞ります (`user@` は残す)。設定は Tab を押したときに読むので、PowerShell の起動は遅くなりません。`scp` では `host:` の形で出して手元のファイルの補完も並べ、どのコマンドでも `-J` の値 (踏み台) にも出します。値を取るオプションの値 (`-p 22`・`-i <鍵>` など)・ssh の宛先より後ろ (遠くで動かすコマンド)・sftp の 2 つ目のオペランドには出さず、PowerShell のファイルの補完のままです。反映は Windows で `dotfiles --self-update apply` を流し (手順 `files` が `dotfiles.ps1` を配り直す)、開いている PowerShell で `. $PROFILE` を打つか、開き直します (`win/README.md` の「ssh の Host の補完」・dotfiles-private の `docs/superpowers/specs/2026-12-08-win-powershell-ssh-host-completion-design.md`)。

- **Windows の既定のアカウント (`personal`・`work`) も、ホストの値の宣言 `[claude.tokens.<名前>]` で `claude setup-token` の token のアカウントにできるようにしました。** 宣言して `dotfiles apply` した PC では `claude-<名前>` が `%USERPROFILE%\.config\claude-accounts\<名前>.env` の token (DPAPI の暗号文・`op://`) で起き、`claude-account` の `list` (種類が `token`)・`check`・`set-token`・`audit` もそのアカウントを token のアカウントとして扱います (`pjp token-push` もそのまま流せます)。Linux の宣言 `dotfiles.claude.tokens.<名前>` と同じ決まりで、launcher と `claude-account` は手順 `claude-tokens` が宣言から書く `%USERPROFILE%\.local\state\dotfiles\claude-tokens.json` を使うたびに読んで決めます (読めない形なら、既定のアカウントは起こさずに止まります)。token が無ければ `claude-<名前>` は置き方を出して止まります (`/login` に黙って落としません)。宣言の無い PC は今までどおり subscription (`/login`)、素の `claude` (`default`) は今までどおり宣言できません。棚卸しは、宣言の無い既定のアカウントの token のファイルを宣言漏れとして、`remove` でなくファイルを消す手を出します。Linux の `tokenDefaults` との突き合わせを runner の試験 (`win/runner/tests/claude_parity.rs`) に足しました。手順は `win/README.md` の「既定のアカウントを token で起こす (personal・work)」です。

- **WSL の setup が repo 直下の `win/` を Windows へ配る仕組み (`dotfiles.wsl.windowsFiles`) をやめ、関わるものを外しました。** Windows の受け持ちは Windows の runner (`win/runner/`。`dotfiles apply`) だけになりました。外したのは module `nix/home/modules/windows-files.nix` (`~/.local/state/dotfiles/windows-files.json`・`windows-sshd.json` と、WSL の PATH の `pjp-google-ime`)・`nix/lib/windows-files.nix`・setup の手順 `nix/scripts/bootstrap-windows-*.sh` (18 本) とその試験・CI の `bootstrap-windows-*.sh --check` の手順・runner の試験のうち WSL の script と突き合わせていたもの・ローカル flake の雛形 (tmp の例と `--initial` の塊) の `windowsFiles` の行です。Windows の道具の switch (`windowsClaudeCode`・`windowsHerdr` など 30 個) は Nix の option から、表 `nix/lib/groups.nix` の Windows の runner だけが読む道具へ移しました (runner の `[tools]` の名前と、`win/runner/groups.json` の既定は変わりません。`nix/groups.md` に「Windows の runner だけが読む道具」の表を足しました)。`dotfiles.wsl.windowsFiles` (下のどの名前も) は書いても評価を止めず、何もせずに「はやめました」と警告します (ホストのファイルから行を消してください)。`dotfiles.wsl.windowsUserName` は 1Password の op-ssh-sign のパスに使うので残ります。op-reason の SSH の中継 (`dotfiles.opReason.sshRelay.enable`) の既定は、`windowsFiles.enable` の条件を外し、all の WSL + 1Password のホストで on になります。依存の更新の skill が読む Windows の固定した版の口は `nix/scripts/windows-pin-updates.sh` (`--candidates`・`--list --json`。setup の手順ではなくなりました) に移しました。runner の受け持ち (`[runner] enable`) は下の項で外しました。ローカル flake の雛形を変えたので、雛形の版の印が変わり、`setup --update` が移す道具 (`local-flake-migrate.sh`) を知らせます。

- **Windows の道具の switch `windowsChrome` (Google Chrome を入っていなければ入れる手順 `chrome`) を設定グループ minimum から外し、既定を all だけ on にしました。** Chrome は winget の `Google.Chrome` (machine スコープの MSI) で入れるので入れるときに UAC の確認が出て、UAC の確認を通せない PC (会社の PC など) では入れられないためです。minimum のホストで Chrome を入れるなら、ホストの値 (dotfiles-private の `win/hosts/*.toml` か手元の `host.toml`) の `[tools]` に `windowsChrome = true` を書いてください (Nix の `dotfiles.wsl.windowsFiles.chrome.enable` の既定も all だけ on)。**minimum で `windowsAgy = true` にしているホストは、`windowsNodejs = true` に加えて `windowsChrome = true` も書く必要があります。** 書かないと、runner は `windowsChrome` を自動で on にせず、ホストの値を読むときに「`[tools] windowsChrome が off (グループ minimum の既定) なのに、それを要る道具が on です: windowsAgy (…)`」と出して止まります (`dotfiles check`・`dotfiles apply` とも終了コード 2)。入っている Chrome は消しません (runner が見なくなるだけ)。雛形 `win/templates/host.minimum.toml`・`win/README.md` の「ホストの値」「Antigravity (agy)」「Google Chrome」・`nix/groups.md` を新しい既定に合わせました。

- **ハブの panel の Q&A に、本筋を崩さずに答える skill `pjp-hc-hub-panel-qa` を足しました。** ハブの会話で、ユーザーが本筋の横から問うたときに `/pjp-hc-hub-panel-qa <問い>` で呼び、答えを panel (herdr-app の mod `pjp-hub-panel`) の Q&A の節にだけ書きます (子を立てない・repo を直さない・チケットの待ちを変えない)。前の項目への追いの問いは、新しい項目にせず同じ項目に書き足します。配るのは `pjp-hc-hub` と同じホスト (Linux は `herdrCore`・Windows は `herdrHub`) です。反映は、Linux で `~/dotfiles/setup --update`、Windows で `dotfiles --self-update apply` です。

- **細かな不具合を直しました。** setup の手順 `bootstrap-agent-skills` の script が実行の mode を持たず、`~/dotfiles/setup --self-update --update` で「実行できません」と落ちていたのを直し、`nix/scripts/` の `*.sh` の mode を CI で確かめるようにしました。go が mise の shim のマシンで、手順 `bootstrap-cc-pages` のビルドが cc-pages の clone の `mise.toml` を trust していないと落ちていたのを、そのビルドの間だけ trust して直しました。子に Claude in Chrome を使わせる手順 (`pjp-hc-child` の `references/chrome.md`) に、金融系のサイトは最後にログアウトを押して確かめてからタブを閉じる決まりを足しました。

### 移行手順 (Migration)

ホストの値を書き換えずに済むホストでは、いつもの更新だけで揃います。

1. **更新の実行**:
   - Linux・WSL・macOS (bash):
     ```sh
     ~/dotfiles/setup --self-update --update
     ```
   - Windows (PowerShell): **v1.1.0 以前から使っている PC は、初めの 1 回を `dotfiles --self-update` (apply を付けない) にしてから** `dotfiles --self-update apply` を打ちます。開いている `dotfiles` 関数が呼ぶ self-update の script は pull する前の古いもので agent-skills を知らないので、初めから `dotfiles --self-update apply` を打つと、その apply では agent-skills へ移した公開の skill 8 個が片付けられたまま置かれません (もう一度 `dotfiles --self-update apply` を打てば揃います)。
     ```powershell
     dotfiles --self-update
     dotfiles --self-update apply
     ```
2. **ホストの値の見直し** (当たるホストだけ):
   - Windows の設定グループ minimum で `windowsAgy = true` にしているホストは、`[tools]` に `windowsChrome = true` も書きます (`windowsNodejs = true` と同じく)。書かないと `dotfiles check`・`dotfiles apply` が「`[tools] windowsChrome が off (グループ minimum の既定) なのに、それを要る道具が on です`」と出して終了コード 2 で止まります。
   - Windows のホストの値に `[runner] enable` が残っていれば、行を消します (`[runner] min_version` は残せます)。残っていても止まらず、check と apply が「やめた設定」と警告します。
   - Nix のホスト (`nix/hosts/*.nix`・ローカル flake) に `dotfiles.wsl.windowsFiles` の行が残っていれば消します。残っていても評価は止まらず、「はやめました」と警告します。
3. **Codex CLI の hook の信頼**: Codex CLI を使うマシンでは、足した念押しの hook を Codex の `/hooks` で信頼すると動きます。
4. **要らなくなったものの片付け** (任意): agent-skills の Claude Code の plugin `pjp` は、dotfiles のマシンでは入れません (同じ skill が 2 つ並びます)。claude.ai/code に作った cloud の環境が要らなければ、claude.ai/code の環境の設定で消します。

## 1.1.0 — 2026-12-08

- **herdr-app の「会話の木」(`pjp-convo-tree`) を開いているときのみ、`Ctrl+Alt+↑↓` で root 上下移動・`Alt+↑↓` で子等も含めた item 上下移動ができるようにしました。** `win/herdr-app/keys.json` の `layout:pjp-main` に 4 キー (`pjp-sidebar-tabs.root-prev` / `.root-next`・`.item-prev` / `.item-next`) を追加し、サイドパネル上端に常駐する `pjp-sidebar-tabs` が表示中タブを見て振り分けます (会話の木表示中のみ `pjp-convo-tree` へ委譲し、Spaces・Agents 等の別タブ表示中は既存の `space.prev/next`・`agent.prev/next` へフォールバックします。`global` の割り当ては残るため `main` レイアウトにも影響しません)。上下端はループし、「その他」節は開いているとき (または rail 最小化時) のみ対象になります。`Alt+↑↓` は展開中で表示ペインを持つ space 行と `sub` 行 (ペインの無い端末) をスキップし、隠れた `panel (まとめ)` ペイン等からのフォールバックにも対応します (`Ctrl+Shift+B` でサイドバーを完全非表示にしている間は発火しません)。説明は `win/README.md` の「herdr-app のキー」「サイドパネルのタブ (pjp-sidebar-tabs)」「会話の木 (pjp-convo-tree)」、設計は dotfiles-private の ADR 144 (`docs/adr/144_*`) 補記です。

- **herdr-app の `pjp-worktree-remove` で、PowerShell の UTF-8 出力統一・worktree 配下の Claude Code 裏セッション停止・削除失敗時の CWD 保持プロセス案内を追加しました。** 削除前に同じ machine の `$HOME/.claude*` の `daemon/roster.json` から worktree 配下の生きた Claude Code 裏セッション (`background`) も確認一覧へ出して `claude stop <id>` で安全に停止し (休止中の daemon は起こさず会話履歴も保持)、Windows の `powershell.exe` を BOM 無し UTF-8 に揃えて文字化けを防ぎ、最終試行でも消せないときだけ worktree 配下を握る自ユーザーの `プロセス名 (PID)` をエラー文に添えます (`win/README.md` の「herdr-app のキー」・dotfiles-private の ADR 149)。

- **herdr-app の会話の木 (`pjp-convo-tree`) に、`~/h` の新規 worktree の space を初期状態から載せるようにしました。** これまで `label pjp.role=hub` (`pjp mark name` が付ける) が付く前の `~/h` worktree は畳んだ節「その他」に入っていましたが、生きている端末が 1 つ以上あり、`space.folder` が worktree 配下の `h/<名前>` (既定 `~/.herdr/worktrees/h/<名前>`、および `settings.json` の `worktrees.directory` 配下) に一致する space も根の群 (`~/h` / `<machine> · ~/h`) へ `spaces()` 順で並べるようにしました。本体の `~/h`・他 repo の worktree・端末がすべて終了した space・既に別の木に入れ子になっている space は対象外です (`win/README.md` の「会話の木 (pjp-convo-tree)」)。

- **op-reason を v0.11.0 に上げ、Windows の導入方式を Per-User MSI インストーラー (`op-reason-windows.msi`) 既定へ移行しました。**
  - `win/op-reason/Install-OpReason.ps1` の既定導入方式を Per-User x64 MSI インストーラー (`op-reason-windows.msi`、管理者権限・UAC 不要、既定 Feature `ADDLOCAL=Core,PathExe,StartMenuShortcut`) へ切り替えました。ピン留めした MSI の SHA-256 を検証後に `msiexec /i ... /qn` で `%LOCALAPPDATA%\Programs\op-reason` へ導入し、ユーザーの `PATH` 末尾への自動追加・スタートメニューの `op-reason` ショートカット (`op-reason.exe --settings`)・「インストールされているアプリ」への登録を行います。配置後は `Tree` ハッシュも検証します。配置先パスは従来と同じため、WSL の `OPREASON_EXE` や SSH の理由の hook (`claude-hook`・`codex-hooks`・`agy-hooks`) はそのまま動作します。
  - **既存 zip 環境からの自動移行**: 既存の `%LOCALAPPDATA%\Programs\op-reason` が zip 展開 (MSI 登録なし) の場合は、① 承認ダイアログ表示中または管理外の `op-reason.exe` が動いていれば止めずに安全中断 → ② 管理下の SSH 中継が動いていれば安全停止 (`--settings relay stop` 等) → ③ 旧ディレクトリを隣 (`op-reason.old-<PID>`) へバックアップ退避 → ④ `msiexec /i ... /qn` 導入と `Tree` 検証 (失敗時は部分生成物を掃除してバックアップから自動復元ロールバックし、ログとフォールバック手順を案内) → ⑤ バックアップ削除と SSH 中継の再開・設定の順で自動移行します。
  - **Smart App Control (SAC) フォールバックとホスト設定 `[opReason]` 拡張**: 未署名 `op-reason.exe` や未署名 MSI が SAC に止められる環境向けに、`Install-OpReason.ps1` に `-PowerShellEntry` (`PathPowerShellEntry` Feature を追加して `powershell-entry` をユーザー `PATH` 先頭へ登録) と `-Method zip` (`op-reason-windows.zip` 展開方式へのフォールバック。既存 MSI 登録があれば先にアンインストール) を追加しました。あわせて `win/runner` のホスト設定 `[opReason]` に省略可能な `installMethod = "msi" | "zip"` (既定 `"msi"`) と `powershellEntry = true | false` (既定 `false`) を追加しました (既存のホスト定義は変更不要でそのまま MSI 既定へ移行します)。
  - **WSL 側の同期**: `nix/pkgs/op-reason/default.nix` を `0.11.0` (`x86_64-linux`・`aarch64-linux`) に更新しました (`win/README.md` の「op-reason」・`nix/README.md` の「op-reason の新しい版を出したとき」)。

- **op-reason を 0.10.0 に上げ、SSH の中継を使うホストの Claude Code・Codex CLI・Antigravity (`agy`) に op-reason の SSH の理由の hook (`op-reason --hook claude|codex|agy`) を登録するようにしました。**
  - WSL の実行ファイル (`nix/pkgs/op-reason/`) と Windows の zip (`win/op-reason/Install-OpReason.ps1`) を同じ版にしました。0.10.0 の `op-reason-ssh` は呼び出しの事実を `ssh.exe` の環境でなく頭の引数 `-o#OPREASON_SSH_CALL=<base64>` で渡すので、**SSH の中継を使うホストでは Windows の `dotfiles apply` を先に、WSL の `setup --update` を後に**流してください (前の中継は WSL からの ssh を `op-reason-ssh` を通らないものとして聞きます)。中継を使わないホストはどちらが先でも構いません。
  - hook は、理由 (`OPREASON_SSH_REASON`) の無いコマンドの頭に tool の説明を理由として付け (Codex は説明の欄が無いので付けません)、ssh が見えるコマンド (`ssh`・`scp`・`rsync` の `<host>:`・`git push` など) に理由が無ければ止め、`hc exec` に `--env` で理由を渡します。登録するのは SSH の中継を使うホスト (WSL は `dotfiles.opReason.sshRelay.enable`、Windows はホストの値の `[tools] opReasonSshRelay`) だけで、ほかのホストでは前に登録したものを外します。Linux は setup の `bootstrap-claude-hook.sh`・`bootstrap-codex-hooks.sh`・`bootstrap-agy-hooks.sh` が `~/.local/state/dotfiles/op-reason.json` の新しい欄 `hook` を読んで登録し、Windows は runner の手順 `claude-hook`・`codex-hooks`・`agy-hooks` が登録します。Codex に足したときは、Codex の `/hooks` で信頼し直してください。
  - hook の設定 `hook.json` (`nix/files/op-reason/hook.json`。forward は `hc exec` だけで、`--env` を受けない `hc run` は書きません。`ssh-commands` に `pf`) を、Linux は `~/.config/op-reason/hook.json` (op-reason を入れるマシン)、Windows は `%LOCALAPPDATA%\op-reason\hook.json` (手順 `files`) に置きます。
  - Claude の hook `ssh-agent-notice.sh` は、op-reason の hook を登録したマシンでは、その hook が止める呼び出しで黙り、ほかは説明を「理由 (Bash の説明から)」として知らせるようにしました (次から理由を付けるよう Claude に足す 1 文は出しません)。手順と確かめ方は `nix/README.md` の「SSH の呼び出しに理由を付けるフック」と `win/README.md` の「op-reason の SSH の理由の hook」です。

- **Windows の Antigravity CLI (`agy`) の `/browser` 機能に必要な前提を runner と設定グループに組み込みました。**
  - 版を固定しない winget のアプリとして Node.js (LTS) (`OpenJS.NodeJS.LTS`、`-Command npx`、machine スコープで UAC の確認あり) を入っていなければ入れる手順 `nodejs` と道具の switch `windowsNodejs` (`dotfiles.wsl.windowsFiles.nodejs.enable`。**all で on、minimum では off**) を追加しました。
  - `windowsAgy` に runner 側の依存 (`runnerRequires`) として `windowsNodejs` (`npx` 経由で Chrome DevTools MCP を起動する) と `windowsChrome` (ローカルの Google Chrome (v144+) へ接続する) を追加しました。
  - Chrome のリモートデバッグ有効化 (`%LOCALAPPDATA%\Google\Chrome\User Data\Local State` の `devtools.remote_debugging.user-enabled`) を読み取り専用で確認する手順 `agy-browser` (order 50、`windowsAgy`) を追加しました。未有効・不在・破損時は ⚠ と `[段 3: 人]` の ※ で、Google Chrome から `chrome://inspect/#remote-debugging` にアクセスしてリモートデバッグを ON にする手順を案内します (`win/README.md` の「winget のアプリ」「Antigravity (agy)」)。

- **Windows Terminal が「既定のプロファイルが見つかりませんでした」と出す不具合を直しました。** bootstrap が管理者の PC で入れる 7.6 (LTS) の MSIX の pwsh (package `Microsoft.PowerShell-LTS`) は、Windows Terminal の pwsh の profile の生成が見ないので、`defaultProfile` の `{574e775e-4f2a-5b96-ac1e-a2962a402336}` の profile が作られていませんでした (新しいタブが `C:\Windows\System32` で始まり、starship の走査が時間切れになっていました)。pwsh の profile を dotfiles が JSON fragment (`win/windows-terminal/fragments/pwsh.json`。`commandline` は `pwsh.exe` で、MSIX でも MSI でも動く) で置き、`win/manifest.toml` で `%LOCALAPPDATA%\Microsoft\Windows Terminal\Fragments\dotfiles\pwsh.json` へ配ります。`managed.json` の `defaultProfile` をその profile の GUID (`{8f7d9b5a-0d26-5d3e-adf0-6567cbedf5e8}`) にし、pwsh の profile が 2 つ並ばないよう `disabledProfileSources` で Windows Terminal の pwsh の profile の生成を止めました。`initial.json` は object の配列 (初期値が幾つも) も書けるようにし、前の既定 (`{574e775e-…}`。Windows Terminal が pwsh の profile を作れた PC の初期値でもある) を書いた記録の無い PC でも、衝突にせず移ります (WSL の `bootstrap-windows-terminal.sh` と runner の `terminal` の両方。`win/README.md` の「Windows Terminal」)。

- **入れたばかりの exe の版を、読めなければ少し待って読み直すようにしました。** 初めて起こす exe は、Windows の走査 (Defender など) で起こせない・遅れることがあり、新しい PC の初めての `dotfiles apply` で、入れた直後の版を読めずに ⚠ になる・入れるのを断ることがありました。winget の portable で入れる道具 (`ntn`・`ghq`・`fzf` など。`win/winget/WingetPortable.ps1`) は、入れた後に版を読めなければ 5 秒待って 2 回まで読み直し、herdr-app と herdr-core (`win/herdr-app/Install-HerdrApp.ps1`) は、落とした exe の版を読む待ち時間を 10・30・60 秒と延ばして 3 回まで読みます (読めなければ「版を読めない」と出して入れません)。

- **Windows の runner の締めの表の ※ の行に、誰が直すかの段の印 (`[段 1: コマンド]`・`[段 2: 画面]`・`[段 3: 人]`) を付けました。** 段 1 はコマンドで済む (Claude Code が流してよい)、段 2 は設定の画面でだけ変えられる (Claude Desktop の computer use か人の手)、段 3 は初めから人の手 (秘密の値・UAC の「はい」・再起動・組織の管理者に聞く) です。行の末尾には、その行の ※ のうちいちばん人の手が要る段を出します。まず新しい PC の流れで出る ※ (`onedrive-removal`・`privacy-user`・`privacy-machine`・`power`・`wsl`・`openssh`・`claude-desktop`、Windows にしか無い設定の手順の直し方と再起動の行、`-Check` の打ち方、UAC の確認が残ったときの行) に付けました。Claude Desktop の仮想マシン プラットフォームを on にする ※ は、コマンド (段 1) と再起動 (段 3) の 2 行に分けました (`win/README.md` の「runner を流す」)。Claude Desktop のシステムトレイ・スタートアップ時に実行の行の ※ には、Claude の設定の開き方 (☰ → ファイル → 設定 (Ctrl+カンマ)) と、左の一覧で「デスクトップアプリ」を選ぶ一手 (設定の窓は前に開いていた節で開く) も添えました。

- **Windows の runner に、プライバシーの設定を共有しない側に揃える手順を 2 つ足しました (道具の switch `windowsPrivacy`。all で on、minimum では off)。** 新しい PC のセットアップ (OOBE) の「デバイスのプライバシー設定の選択」で選ぶものと、その仲間のオンライン音声認識を、Windows の「設定」のトグルが書く値で off にします (OOBE の画面では何を選んでもよい)。このユーザーの値 (`privacy-user`。手書き入力とタイピングの改善・エクスペリエンスのカスタマイズ・広告 ID・オンライン音声認識。HKCU で、UAC は出ない) と、PC 全体の値 (`privacy-machine`。位置情報サービス (アプリへの許可の値)・デバイスの検索・診断データを必須だけに。HKLM で、UAC の確認が 1 回出る) に分けて揃えます。管理者の権限で動いていれば PC 全体の値も直に書き、管理者でない SSH の会話では PC 全体の値を揃えずに知らせます。組織の管理 (グループ ポリシー・MDM) の値は書かず、共有する側に決まっていれば書かずに知らせます。「設定」の「位置情報サービス」のトグルは、書いても Windows が戻すので書かずに読み、on なら「設定」の画面で切る手順を ※ で知らせます (締めの表で「揃えた」と出しません)。書く前の値を `%LOCALAPPDATA%\dotfiles\state\privacy.previous.json` に残し、戻し方は README にあります。PowerShell の `Set-Privacy [-Scope User|Machine] [-Check]` でも流せます (`win/README.md` の「プライバシーの設定」)。

- **Windows の runner に、WSL を入れる手順 `wsl` と、github.com の SSH のホスト鍵を `known_hosts` に足す手順 `ssh-known-hosts` を足しました。** `wsl` (道具の switch `windowsWsl`。all で on、minimum では off) は、WSL が無ければ (`%ProgramFiles%\WSL\wsl.exe` が無い) System32 の `wsl.exe` を UAC で昇格させて `wsl --install --no-distribution` を流し (効くのは再起動の後。runner は再起動せず「再起動で効く」の ⚠ を出す。WSL が無いのに、ほかの更新で再起動を待っていれば入れずに知らせる)、distro が無ければ昇格せずに `wsl --install --distribution <distro> --name <名前> --no-launch` で入れます。distro と名前はホストの値の新しい `[wsl]` (`distribution`・`name`。書かなければ `Ubuntu-24.04` を `u24`) で、初めてのユーザーを作るのは手作業 (`wsl -d <名前>`) です。`ssh-known-hosts` (`pjpPrivateRepos`。`ssh-config` と同じ) は、GitHub が公開しているホスト鍵 (`win/openssh/github-known-hosts`。`github.com` と、443 番でつなぐときに ssh が引く `ssh.github.com`・`[ssh.github.com]:443`。指紋は試験が公開の値と突き合わせる) のうち `%USERPROFILE%\.ssh\known_hosts` の同じ鍵の行が受け持っていないホストの行だけを足し、2023 年に替えた前の RSA の鍵が残っていれば ⚠ で `ssh-keygen -R github.com` を案内します。PowerShell の `Install-Wsl [-Check]` でも流せます (`win/README.md` の「WSL」「github.com の known_hosts」)。

- **Windows の runner に、新しい PC の手作業だった Windows の設定を揃える手順を 4 つ足しました (道具の switch はどれも all で on、minimum では off)。** 電源とスクリーンセーバー (`power`。`windowsPower`。電源につないだときの画面を消す・スリープ・休止状態までの時間と、スクリーンセーバーなしを、ホストの値の新しい `[power]` (`monitorOffMinutes`・`sleepMinutes`・`hibernateMinutes`・`screenSaver`。書かなければ 120 分・300 分・しない・なし) に揃える)、日本語の入力方式を Google 日本語入力だけにする (`google-ime-only`。`windowsGoogleImeOnly`。Microsoft IME を外す。Google 日本語入力が入っていなければ外さない)、既定の文字コードを UTF-8 にする (`utf8-locale`。`windowsUtf8Locale`。HKLM の ACP・OEMCP・MACCP を 65001 に。UAC の確認が 1 回出て、効くのは再起動の後。runner は再起動せず「再起動で効く」の ⚠ を出す。書く前の値を残し、戻し方は README)、OneDrive を外す (`onedrive-removal`。`windowsOneDriveRemoval`。このユーザーに入ったものだけを外し、UAC は出ない。アカウントをリンクしている・フォルダーをバックアップしている・PC 全体に入っているときは外さずに知らせる) です。PowerShell の `Set-Power`・`Set-GoogleImeOnly`・`Set-Utf8Locale`・`Remove-OneDrive` (`-Check` で確かめるだけ) でも流せます (`win/README.md` の「電源とスクリーンセーバー」「Microsoft IME を外す」「UTF-8 の既定の文字コード」「OneDrive を外す」)。

- **Windows の runner に MesloLGM Nerd Font を入れる手順 `nerd-font` を足し、Windows Terminal の既定の profile を PowerShell 7 に、字体をその Nerd Font にしました。** 字体は Nerd Fonts の Release の `Meslo.zip` (v3.5.1) を落とし、zip と中の 4 つ (`MesloLGMNerdFont-Regular`・`Bold`・`Italic`・`BoldItalic`) の SHA-256 を確かめてから、このユーザーの字体として入れます (`%LOCALAPPDATA%\Microsoft\Windows\Fonts` と HKCU の登録。UAC の確認は出ません)。starship がどのホストにも入るので、**minimum でも on** です (switch はありません)。Windows Terminal は `win/windows-terminal/managed.json` に `defaultProfile` (`{574e775e-4f2a-5b96-ac1e-a2962a402336}`。Windows Terminal が pwsh の profile に入れ方 (MSIX・MSI) によらず振る GUID) と `profiles.defaults.font.face` を足しました。新しい PC では pwsh を入れる前に Windows Terminal が `settings.json` を作り、`defaultProfile` が Windows PowerShell になるので、その初期値を `win/windows-terminal/initial.json` に書き、`settings.json` の値が初期値で記録が無ければ衝突にせず書き換えるようにしました (WSL の `bootstrap-windows-terminal.sh` と runner の `terminal` の両方。`--import` は初期値を取り込みません)。PowerShell の `Install-NerdFont [-Check]` で手でも確かめて入れられます (`win/README.md` の「Nerd Font」「Windows Terminal」)。

- **Windows の runner に、版を固定しない winget のアプリを「入っていなければ入れる」手順を 9 つ足しました。** Everything (`everything`)・7-Zip (`7zip`)・Notion のデスクトップ版 (`notion-app`)・Discord (`discord`)・OBS Studio (`obs-studio`)・Slack (`slack`)・ScreenToGif (`screentogif`)・Voicemeeter Banana (`voicemeeter`) と 1Password CLI (`op-cli`) です。道具の switch はアプリごとで (`windowsEverything`・`windowsSevenZip`・`windowsNotionApp`・`windowsDiscord`・`windowsObsStudio`・`windowsSlack`・`windowsScreenToGif`・`windowsVoicemeeter`。`dotfiles.wsl.windowsFiles.<アプリ>.enable`)、**all で on、minimum では off** です。1Password CLI は別の switch を持たず、op-reason と同じ `onePassword` で入れます (WSL の op の wrapper が Windows の `op.exe` を起こすため)。入っているかは `winget list --id <ID> --exact` (と 1Password CLI は PATH の `op`) で見て、入っていれば何もしません。版は固定せず (`winget pin`・新しい版の知らせにも載せない)、machine スコープのインストーラー (Everything・7-Zip・OBS Studio・Voicemeeter Banana と、winget が MSI を選んだときの ScreenToGif) は入れるときに UAC の確認が出ます。Voicemeeter Banana は入れた後に「再起動で効く」の ⚠ を出します (runner は再起動しません)。PowerShell の `Install-WingetApp -Id <ID> [-Check]` (`win/winget-app/Install-WingetApp.ps1`) で手でも確かめて入れられます (`win/README.md` の「winget のアプリ」)。runner の側は、Windows にしか無い手順を 1 つの約束 (`-Check` の終了コード 0・1・2・3) で流す型 `steps/ensure.rs` を足し、その表に並べました。

- **herdr-app の左のサイドパネルに、一番左の (既定で開く) タブ「会話の木」を足しました。** 新しい mod `pjp-convo-tree` (`win/herdr-app/mods/pjp-convo-tree/`。`herdr-app-mods` が配る) が、ハブの会話 (label `pjp.role=hub` の端末) の space から、その space のペイン (問い・端末。panel (まとめ) のペインと、前面が shell だけの空の端末は出さない) と、会話の agent が立てた子の space とそのペイン (孫も同じ) を 1 本の木に描き、どの会話の木にも入らない space は下の畳んだ節「その他」に出します。space の行の 2 行目・3 行目は pjp-spaces と同じ印と解説動画の行で、agent のペインは同梱の Agents と同じ状態の印 (回る印・点・輪・Needs you) です。agent を抜けて shell に戻った端末には、mod が hc の label `pjp.agent.last` に控えた最後の agent のアイコンと名前を半透明で出します。runner の `herdr-app-pjp-spaces` は、mod が置けていれば layout pjp-main の stack `sidebar-lists` の一番左に会話の木の子 (`convo`) を足して active にします (足した apply の後は、前に Spaces・Agents を選んでいた人も会話の木から始まります)。タブが 3 つになったので、`Ctrl+Alt+←→` は決まったタブを選ぶのをやめ、タブの mod `pjp-sidebar-tabs` に `prev`・`next` を渡して 1 つ左・右へ送るようにしました。pjp-spaces の印の計算は `marks.js` に分け、会話の木の mod に同じ中身の写しを置きます (herdr-app は mod のフォルダの外を import させないため。同じかは試験が見る)。試験は `win/herdr-app/pjp-convo-tree.test.mjs` (CI の `pjp-spaces`)、説明は `win/README.md` の「会話の木 (pjp-convo-tree)」、設計は dotfiles-private の ADR 144 (`docs/adr/144_*`)。

- **Windows の runner に、Google Chrome と 1Password のデスクトップアプリを「入っていなければ入れる」手順 `chrome`・`1password` を足しました。** どちらも版は固定せず (アプリが自分で上げる。`winget pin`・新しい版の知らせ・`skipped-versions.txt` にも載せない)、入っていれば何もしません。Chrome は winget の `Google.Chrome` (machine スコープの MSI。入れるときだけ UAC の確認が 1 回出る) で、`chrome.exe` が Program Files か `%LOCALAPPDATA%` にあれば winget 以外で入れたものも「入っている」とみます。1Password は winget の `AgileBits.1Password` の MSIX (このユーザーに入り、UAC は出ない) で、MSIX (`Get-AppxPackage`) か `1Password.exe` (旧来の exe・machine スコープの MSI) があれば「入っている」とみます。道具の switch は `windowsChrome` (`dotfiles.wsl.windowsFiles.chrome.enable`。**minimum でも既定で on**。入れたくないホストは `[tools]` に `windowsChrome = false`) と `windowsOnePassword` (`dotfiles.wsl.windowsFiles.onePassword.enable`。all で on。1Password を使う設定の `onePassword` とは別) です。PowerShell の `Install-Chrome`・`Install-1Password` (`-Check` で確かめるだけ) も足しました (`win/README.md` の「Google Chrome」「1Password」)。あわせて、ホストの要約の図で minimum の Windows の道具を「Windows のアプリ」の列に重ねて出さないようにしました。

- **`agent-selector` の effort と model の既定を、付けないのをやめて値で渡すようにしました。** 打ってすぐ Enter で、claude (`c`・`cs`) は `--effort high --model claude-opus-5-5`、codex (`x`) は `-c model_reasoning_effort="high" -m gpt-6.2-astra`、agy (`a`) は `--model gemini-4-neon-high` だけ (agy のモデル名が effort を含むので `--effort` は付けない) を付けます。「付けない」は各項目の先頭に残り、選ぶと今までどおり灰色の括弧で出て CLI の設定に任せます。あわせて選択肢を今の一覧に合わせました (codex のモデルを `gpt-6.2-astra`・`gpt-6.2-sol`・`gpt-6.1-terra`・`gpt-6.1-sol`・`gpt-6-luna` に替え、effort に `max`・`ultra` を足す。agy の一覧に無い `gemini-4-argon-high`・`gemini-3.8-flash-high` を外す)。herdr-app の prefix の mod の `Shift+G` が直に起こす claude も、同じ引数 (`claude --effort high --model claude-opus-5-5 --dangerously-skip-permissions`) にしました。選択肢と既定を各 CLI の今のモデルの一覧と月 1 回突き合わせる repo skill `pjp-agent-models-check` (`.claude/skills/`) を足しました。設計は dotfiles-private の ADR 143 (`docs/adr/143_*`)。

- **Claude Code の auto-compact の窓を、Opus 5.5 で 1M に固定するようにしました。** Claude Code が 1M のモデルで auto の窓の既定を 400k に下げ始めたので、`nix/files/claude/model-settings.json` (`claude-opus-5-5` の `autoCompactWindow` を `1000000`) を、setup の新しい手順 `bootstrap-claude-model-settings` (Linux) と runner の新しい手順 `claude-model-settings` (Windows) が `~/.claude/settings.json` の `modelSettings` に書きます。同じモデルのほかのキー (`effortLevel` など) とほかのモデルは残し、`~/.claude-<名前>` のアカウントにも symlink で効きます。起動時の「Autocompact now defaults to …」の選択は先に書いておいても出ますが、答えずに閉じても 1M のままです (`nix/README.md` の「auto-compact の窓を 1M に固定する」)。あわせて `pjp-hc-child` の「答えてよい範囲」と `pjp-hc-hub` に、この選択では Keep 1M を選んでよい (閉じてしまったら `/autocompact 1m` を `hc keys` で打つ) と書きました。

- **Windows の herdr の TUI (winget の `Herdr.Herdr`) をやめ、関わるものを外しました。** `win/herdr/` (`Install-Herdr.ps1`・`config.toml`・見送りの一覧・テスト)・manifest の 2 行・WSL の `bootstrap-windows-herdr.sh` と runner の手順 `herdr`・新しい版の知らせの `herdr` (`check-winget-version.sh`・`bootstrap-windows-pin-updates.sh`・runner の `pin-updates`・CI の `winget-versions` の job)・PowerShell の `h*` (function・alias と略語) と `Install-Herdr`・Windows の `%USERPROFILE%\.ssh\config` の `Host *` の `SetEnv PJP_SSH_CLIENT=%u@%L` を外しました。herdr-app・hc・herdr-app の mod と、on/off のホストの値 `windowsHerdr` (`dotfiles.wsl.windowsFiles.herdr.enable`) はそのままで、説明を herdr-app・herdr-core のものに直しました。runner と setup は winget の package も配ったファイル (`%APPDATA%\herdr\config.toml`・`Install-Herdr.ps1`) も消さないので、入れていた PC では `win/README.md` の「herdr の TUI をやめた」の手順で手で外してください。ssh の `config` は記録どおりなら次の apply で上書きされます。

- **旧 herdr (WSL・Linux の herdr の TUI と、そのハブ・子の仕組み) をやめ、関わるものを外しました。** systemd の見回り役 `pjp-dev-tracker-inbox`・setup の旧ハブの手順 `bootstrap-herdr-hub`・herdr の包みと ssh の agent の固定名の仕組み (`pjp-agent-link`・`~/.ssh/rc`・`pjp-agent-link-watch`・Linux の `SetEnv PJP_SSH_CLIENT`・starship の `custom.pjp_ssh_client`)・`~/.config/herdr/config.toml`・fish と bash の `h*` の abbr / alias・herdr の skill・herdr の pane の中だけの `FORCE_HYPERLINK`・`nix/scripts/check-herdr-keys.sh` と CI の手順を外し、hook (`ssh-agent-notice.sh`・`op-reason-guard.sh`)・`pjp hub hello`・`pjp hub bake`・`pjp pack`・公開の skill (`pjp-hc-child`・`pjp-hc-hub` ほか) から旧 herdr の道を外しました。`dotfiles.herdr.enable`・`dotfiles.devTracker.inbox.enable` は書いても評価を止めず、何もせずに「はやめました」と警告します (ホストのファイルから行を消してください)。`dotfiles.herdr.hub.enable` は Windows の runner だけが読みます (Linux では何もしない)。Windows の herdr-app・hc はそのままです (Windows の herdr の TUI は下の項で外しました)。ローカル flake の雛形から herdr の行を外したので、雛形の版の印が変わります (`pjp-dotfiles-local-flake-migrate` で移す)。手順と、switch の後に消えるもの・手で消すものは `nix/README.md` の「旧 herdr をやめた」。

- **新しいマシンの gh のログインを、最初から workflow の scope 付きにしました。** `nix/README.md` の新しいマシンの手順と、未ログインのときに script (`setup.sh`・`bootstrap-*.sh`・`git-gh`・`pjp-ghq-pull`・Windows runner の `claude-env` は Windows の bootstrap と同じ形) が出す案内を、写せる 1 行 `gh auth login --web -h github.com -p https -s workflow` (「Authenticate Git」の問いは n) にそろえ、Windows の bootstrap (`-Private`) が流す `gh auth login` に `--scopes workflow` を足しました。`.github/workflows/` を変える commit を、後から `gh auth refresh -h github.com -s workflow` せずに push できます。

- **`pjp-ghq-pull` を Windows に移植し、Windows バイナリを GitHub Release で配布するようにしました。** fetch の時間切れで git を孫ごと止める処理を、Unix は従来どおり `setsid`・`kill(-pgid)`、Windows は Job Object (`CREATE_SUSPENDED` で起こして job に入れてから再開。git は `CREATE_NO_WINDOW` の別 console) で書き分け、gitViaGh の事前確認の PATH 探索・前回の選択の置き場 (`%USERPROFILE%`)・絶対パスの判定を Windows でも通る形にしました。`nix/pkgs/pjp-ghq-pull` に tree hash (`PJP_GHQ_PULL_KEY`。`--version` の 2 行目 `key=`) 埋め込みと MSVC 静的 CRT リンク・`rust-toolchain.toml` を追加し、`.github/workflows/pjp-ghq-pull-release.yml`・`.github/release-artifacts.json`・`.github/workflows/release.yml` に登録しました。Windows runner に手順 `pjp-ghq-pull` (`release_bin::sync`。いつも on) を足し、CI の `win-runner` が Windows で crate の clippy と test を流します。公開の gate は repo の変数 `PJP_GHQ_PULL_PUBLISH` です。

- **`agent-selector` の Windows バイナリを GitHub Release で配布するようにしました。** `nix/pkgs/agent-selector` に tree hash (`AGENT_SELECTOR_KEY`) 埋め込みと MSVC 静的 CRT リンク・`rust-toolchain.toml` を追加し、`.github/workflows/agent-selector-release.yml`・`.github/release-artifacts.json`・`.github/workflows/release.yml` に登録しました。Windows runner の `agent-selector` 手順を `release_bin::sync` へ移行し、cargo / Build Tools の無い minimum PC でも Release から直接配置できるようにしました (旧 `claude-selector.exe`・旧控えの自動掃除を維持)。あわせて Pre-release 公開スクリプトを `.github/scripts/bin-release-publish.sh` に共通化しました。

- **既定のアカウント (`personal`・`work`) を、ホストの宣言 `dotfiles.claude.tokens.<名前>` で `claude setup-token` の token のアカウントにできるようにしました (Linux)。** 宣言したホストでは `claude-<名前>` が `~/.config/claude-accounts/<名前>.env` の token で起き、`claude-account` の `list` (種類が `token`)・`check`・`set-token`・`audit` もそのアカウントを token のアカウントとして扱います (`pjp token-push` もそのまま流せます)。宣言の無いホストと Windows の既定のアカウントは今までどおり subscription (`/login`) です。T3 Code を入れるホストの `t3` は宣言できません (評価で止まります)。

- **`agent-selector` で選んだコマンド行を、呼んだ shell (fish・bash・PowerShell) の history に入れるようにしました。** 略語 (`c`・`a`・`x` など) が呼ぶ `agent-selector` を shell ごとの function (fish・bash は `nix/pkgs/agent-selector/shell/`、PowerShell は `win/powershell/dotfiles.ps1`) にし、selector の新しい option `--emit-line <FILE>` で組み立てた 1 行を受け取って、history に入れてから shell が打ちます (上矢印で同じ組を打ち直せます)。bash は改行を含む行、PowerShell は CR を含む行を history に入れずに打ちます。非対話の shell・fish 4.0 より前・Windows PowerShell 5.1 (引数の渡し方が Legacy の PowerShell) では、今どおり selector が起こします。あわせて PowerShell の書き方の引用を直しました (`’` などの一重引用符も 2 つ重ね、`-` で始まり `.`・`:` を含む語と数に見える語を囲む)。

- **Windows のホスト定義キー `privateRepos` を `pjpPrivateRepos` へ改名し、`gh` 導入・ログイン用の `windowsGh` (`Install-Bootstrap.ps1 -Gh`) を分離しました。** `pjpPrivateRepos` は `windowsGh` に依存し、`pin-updates` の gate を `windowsGh` へ移したことで、社用アカウント等のみで `gh` を使う PC と pollenjp の private repo を使う PC を分けて管理できるようにしました。

- **`agy` と `codex` の `Ctrl+Enter` 即時送信キーバインドを Linux・Windows 共通で部分管理するようにしました。** `bootstrap-agy-keybindings.sh` / `bootstrap-codex-config.sh` (Linux) と runner の `agy-keybindings` / `codex-config` (Windows) で既存設定を保ったままキーバインドを揃えます。

- **`agent-selector` に起動後の任意引数追加機能 (`[+ args]` 項目と `+` キー) を追加しました。** 起動後に追加のフラグや引数をその場で足してからエージェントを実行できます。

- **公開 skill を 3 つ追加しました。** Windows ホストの値を `dotfiles-private` へ移す `pjp-dotfiles-register-win-host`、複数エージェント向けに repo を整備する `pjp-repo-multi-agent`、ローカル PC と `hc` 接続先全マシンへ dotfiles を並列適用する `pjp-dotfiles-apply-all` を追加しました。

- **`pjp-tools` の機能拡張・配布ツール更新・細かな不具合修正を行いました。** `pjp child` の自動選択に後回し (`[auto] last`) とディスク空き下限 (`min_free_disk_percent`) を追加し、ハブの hook (`pjp mark hook`) で `panel.json` 未記載の子・チケット・PR を通知するようにしました。あわせて `herdr-app` を 0.1.18・`herdr-core` を 0.1.22 へ更新し、Codex hook の Windows 引数クォート (`winquote`)・`hc` core の `gitViaGh` 環境対応・対話 PowerShell の `System32` 起動時ホーム移動・複数言語環境での `Set-GoogleImeOnly` 検出などを修正しました。

### 移行手順 (Migration)

#### op-reason v0.11.0 Per-User MSI への移行 (既存 zip 環境)

既存のホスト定義は変更不要です。通常どおり以下を実行すると、既存 zip 環境のバックアップ退避・MSI 導入・SSH 中継の再開まで自動で行われます (承認ダイアログ表示中や `op` 呼び出し中は止めずに中断するため、その場合は呼び出しが終わってから再実行してください)。

1. **自動移行の実行**:
   - Windows (runner 管理ホスト・PowerShell):
     ```powershell
     dotfiles --self-update apply
     # op-reason だけ先に試す場合:
     dotfiles apply --steps op-reason
     ```
   - WSL (`win/` 配布ホスト・bash):
     ```sh
     ~/dotfiles/setup --self-update --update
     ```
2. **移行の確認**:
   - PowerShell で状態を確認します (終了コード `0`・`導入方式 : msi (PATH・スタートメニュー)`・`固定した版 : 0.11.0 → そのまま` になっていれば完了):
     ```powershell
     Install-OpReason -Check
     ```
   - スタートメニューの「op-reason」ショートカットから設定ウィンドウが開けることも確認できます。
3. **`PATH` の反映 (端末再起動 / `wsl --shutdown`)**:
   - MSI が追加したユーザー `PATH` は、**新しく開く Windows 端末 (PowerShell / Windows Terminal / herdr-app 再起動後)** から有効になります。新しい PowerShell で以下を確認してください:
     ```powershell
     Get-Command op-reason
     op-reason --version   # op-reason 0.11.0
     ```
   - WSL の Windows 側 `PATH` にも反映したい場合は、PowerShell で `wsl --shutdown` を実行して WSL を再起動します (なお dotfiles の WSL `op` は `OPREASON_EXE` で直接指すため、`wsl --shutdown` 前でも動作します)。
4. **Smart App Control (SAC) 環境でのフォールバックとロールバック**:
   - **MSI は動くが `op-reason.exe` が SAC に止められる場合**: ホスト定義 (`win/hosts/<user>@<pc>.toml` または `%USERPROFILE%\.config\dotfiles\host.toml`) の `[opReason]` に `powershellEntry = true` を書き、`dotfiles apply --steps op-reason` (または PowerShell で `Install-OpReason -PowerShellEntry`) を実行してください。`<インストール先>\powershell-entry` がユーザー `PATH` の先頭に追加されます。
   - **未署名の MSI 自体が SAC に止められる場合 (`msiexec` が終了コード 1625 等で失敗)**: 自動移行が失敗した時点で旧 zip 環境は自動で復元 (ロールバック) されます。ホスト定義の `[opReason]` に `installMethod = "zip"` を書き、`dotfiles apply --steps op-reason` (または PowerShell で `Install-OpReason -Method zip`) を実行して zip 展開方式へ切り替えてください。
   - **MSI 導入後に手動で zip 方式へロールバックする場合**: ホスト定義の `[opReason]` に `installMethod = "zip"` を設定して `dotfiles apply --steps op-reason` (または `Install-OpReason -Method zip`) を実行すると、既存 MSI を自動アンインストールしたうえで v0.11.0 の zip 展開へ安全に切り替えます。
5. **WSL 側の同期**:
   - Windows と WSL でバージョンを揃えるため、WSL 側も更新します (v0.10.0 と v0.11.0 は payload・SSH 中継プロトコルが同じため、Windows・WSL のどちらを先に更新しても互換性があります):
     ```sh
     ~/dotfiles/setup --self-update --update
     op-reason --version   # op-reason 0.11.0
     ```

## 1.0.0 — 2026-12-01

- **Semantic Versioning (`v1.0.0`) と公式 2 層バイナリ配布を導入しました。** リポジトリ直下の `VERSION` と `nix/lib/version.nix` を版番号の正本とし、`~/dotfiles/setup --version` と `dotfiles-win version` で版を確認できます。CI はコミットごとの Pre-release (`win-runner-<key12>` / `pjp-tools-<key12>`) と、変更履歴・`release-manifest.json`・全配布バイナリを永久保存する公式 `v*` Release の 2 層で配布し、PC 側の launcher (`Invoke-DotfilesRunner.ps1`) と runner (`release_bin`) は第 1 段 (key12) 欠損時に第 2 段 (`v<VERSION>`) へフォールバックして `.sha256` と `key=` の一致を検証します。新規バイナリ配布の登録口として `.github/release-artifacts.json` を追加しました。
- **ホスト定義の最小バージョン検査 (`minVersion` / `min_version`) を導入しました。** Nix (`mkHome` の `minVersion` 引数および `dotfiles.minVersion` オプション) と Windows (`host.toml` の `[runner] min_version`) の両方で、未知キー検査より先に `VERSION` との比較を実行します。古い clone で新しいホスト定義を評価した際、紛らわしい未知キーエラーではなく更新コマンドを案内して停止します。
- **Nix `home-manager`・Windows `dotfiles-win` runner・`pjp-tools` の統合環境を `v1.0.0` ベースラインとして確定しました。** Linux / WSL / macOS の `home-manager` 管理、`minimum` / `all` の設定グループ、`dotfiles-win` バイナリ配布、`pjp-tools` バイナリ配布を 1 つのバージョン体系に揃えました。
- **3 つのコーディングエージェント (`claude` / `agy` / `codex`) の横断対応と設定・状態ファイルの中立化を完了しました。** 共通指示・skill・hook を 3 エージェント向けに実体ビルド配布し、`dotfiles.{privateSkills,devTracker,notion,agents}`・Windows `host.toml` の `[tools] privateSkills` / `[notion]`・`~/.local/state/dotfiles/` 配下の共通状態ファイルを中立名に統一しました (`agent-skills-private` リポジトリ構成に対応。旧キーと旧状態ファイル読み取りは `v1.x` 期間中、後方互換を維持します)。

### 移行手順 (Migration)

**自動移行 (推奨)**

通常は以下のコマンドで clone の更新と状態ファイル・設定の再生成が自動で行われます。

- Linux / WSL / macOS:
  ```sh
  ~/dotfiles/setup --self-update --update
  ```
- Windows (PowerShell):
  ```powershell
  dotfiles --self-update apply
  ```

**`~/.local/state/dotfiles/` の手動移行 (必要な場合のみ)**

自動適用前に旧状態ファイルを新しい中立名へ手動で移動・掃除したい場合は、以下を実行してください (存在しないファイルは無視されます)。

- Linux / WSL / macOS (bash):
  ```sh
  state_dir="${HOME}/.local/state/dotfiles"
  for pair in \
    "claude-notion.json:notion.json" \
    "claude-video-offer.json:video-offer.json" \
    "claude-heavy-jobs.json:heavy-jobs.json" \
    "claude-ssh-agent-notice.json:ssh-agent-notice.json" \
    "claude-iac-guard.json:iac-guard.json" \
    "claude-op-reason.json:op-reason.json" \
    "claude-skills-dir:agent-skills-private-dir"; do
    old="${state_dir}/${pair%%:*}"
    new="${state_dir}/${pair##*:}"
    if [[ -e "${old}" && ! -e "${new}" ]]; then
      mv "${old}" "${new}"
    fi
  done
  ```
- Windows (PowerShell):
  ```powershell
  $stateDir = Join-Path $env:USERPROFILE '.local\state\dotfiles'
  $pairs = @(
    @('claude-notion.json', 'notion.json'),
    @('claude-video-offer.json', 'video-offer.json'),
    @('claude-heavy-jobs.json', 'heavy-jobs.json'),
    @('claude-ssh-agent-notice.json', 'ssh-agent-notice.json'),
    @('claude-iac-guard.json', 'iac-guard.json'),
    @('claude-op-reason.json', 'op-reason.json'),
    @('claude-skills-dir', 'agent-skills-private-dir')
  )
  foreach ($p in $pairs) {
    $old = Join-Path $stateDir $p[0]
    $new = Join-Path $stateDir $p[1]
    if ((Test-Path -LiteralPath $old) -and -not (Test-Path -LiteralPath $new)) {
      Move-Item -LiteralPath $old -Destination $new
    }
  }
  ```
