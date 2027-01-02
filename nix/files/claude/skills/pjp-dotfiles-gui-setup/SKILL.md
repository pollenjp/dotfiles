---
name: pjp-dotfiles-gui-setup
description: >-
  Windows の dotfiles 段 2（画面設定。レジストリや CLI で変えられない設定）を、Cua Driver MCP 経由で安全に自動操作するレシピ。
  dotfiles check / apply の出力に `[段 2: 画面]` の ⚠ が出たとき、「画面設定を自動でやって」「段 2 の画面設定を進めて」
  「Claude Desktop のトレイと自動起動を OFF にして」「Link Picker を既定のブラウザにして」「Orca / T3 Code の画面設定をして」と
  頼まれたときに読む。
---

# pjp-dotfiles-gui-setup

`dotfiles check` / `dotfiles apply` で `[段 2: 画面]` の ⚠ が出た項目を、Cua Driver MCP（`--direct --text-only` / `bounded` モード +
Capability Manifest のホワイトリスト）経由で自動操作する。Claude Code・Antigravity (`agy`)・Codex CLI で共通。

> **前提:** この skill と Cua Driver MCP は `[tools] windowsCuaDriver = true`（設定グループ `all` の既定。`almost`・`minimum` では off）の Windows ホストにのみ配布される。

## 全体の流れ

1. **対象の確認:** `dotfiles check`（または `dotfiles check --steps <id>`）を流し、締めの表の `[段 2: 画面]` の ⚠ 項目を特定する。
2. **操作:** 下の「3 AI 別の呼び出し方」で、対象項目のレシピを実行する。どの操作も `start_session` → 対象アプリ操作 → `verify_state` / `get_window_state` → `end_session` の順で進める。
3. **検証（必須）:** 操作を終えたら、**必ず `dotfiles check --steps <対象の id>`（2 つ以上はカンマでつなぐ）を実行し、⚠ が消えて ✔ になったことを機械的に確かめてから報告する**。

## 3 AI 別の呼び出し方

<!-- @agent: claude -->
親セッションから `pjp-gui-setup` subagent（`%USERPROFILE%\.claude\agents\pjp-gui-setup.md`）を起動し、対象項目とレシピを渡す。Cua Driver MCP は、通常セッションのコンテキストや権限を汚さないよう、この subagent の中にだけ置いてある。
<!-- @elif-agent: agy -->
親セッションから `invoke_subagent` で `pjp-gui-setup`（`%USERPROFILE%\.gemini\config\agents\pjp-gui-setup\agent.md`）を起動し、対象項目とレシピを渡す。Cua Driver MCP は、通常セッションのコンテキストや権限を汚さないよう、この subagent の中にだけ置いてある。
<!-- @else -->
画面設定を行う回だけ `codex -c mcp_servers.cua_driver_dotfiles.enabled=true` で起動して MCP ツールを呼ぶ。通常セッションのコンテキストや権限を汚さないよう、`%USERPROFILE%\.codex\config.toml` の `[mcp_servers.cua_driver_dotfiles]` は `enabled = false` で置いてある。
<!-- @end -->

## 安全規約

- **段 3（人）の操作は絶対に行わない:** サインイン・パスワード・PIN・OTP・2 段階認証・Windows Hello・UAC・OS 再起動・課金・トークン発行・アカウント削除は、Cua Driver で操作も代行もしない。どの項目でも、該当画面が出たらその場で `end_session` してユーザーへ引き継ぐ。
- **`--text-only` を無断解除しない:** 画面読取は常に UIA ツリーのみで行う。スクリーンショット取得（`--text-only` 解除）や `CUA_DRIVER_PERMISSION_MODE` / Capability Manifest の緩和を無断で行わない。
- **UIA 非対応時は手動案内へフォールバックする:** Electron / WebView 等の画面で UIA ツリーから目的の要素が取れない・ホワイトリストに当たらない場合は、推測座標クリックや未許可ツールへの迂回をせず、画面上の手動手順を簡潔に案内してユーザーへ引き継ぐ。
- **秘密を書き写さない:** UIA テキストに含まれるメールアドレス・トークン・個人情報をログや報告へ書き写さない。

## 項目別レシピ

「対象」の id が、検証で `--steps` に渡す id。Windows 設定のアプリの id は `windows.immersivecontrolpanel_cw5n1h2txyewy!Microsoft.Windows.ImmersiveControlPanel`（`SystemSettings.exe`）。

### 1. 位置情報サービス OFF（Windows 設定）

対象: `privacy-user`・`privacy-machine`（組織管理外で位置情報サービスが ON のまま残る場合）

1. `launch_app` で Windows 設定を開く（または `ms-settings:privacy-location` を開いた状態を使う）。
2. 左ナビゲーションから「プライバシーとセキュリティ」→「位置情報」を開く。
3. `get_window_state` で「位置情報サービス」トグルを確認し、ON なら `click` で OFF に切り替える。

### 2. パスキー 1Password ON（Windows 設定）

対象: Windows のパスキーマネージャーとして 1Password を有効化する設定（決まった手順の id は無い。検証は UIA の状態で ON を確認し、必要な `dotfiles check` を流す）

1. Windows 設定で「アカウント」→「パスキー」→「詳細オプション」を開く。
2. `get_window_state` で 1Password のパスキーマネージャー（またはプラグイン資格情報マネージャー）のトグルを確認し、OFF なら `click` で ON に切り替える（Windows Hello や UAC のプロンプトは段 3）。

### 3. Link Picker を既定のアプリ（ブラウザ）に設定（Windows 設定）

対象: `link-picker`（既定のブラウザが Link Picker になっていない）。アプリは Windows 設定と `link-picker.exe`

1. Windows 設定で「アプリ」→「既定のアプリ」を開く。
2. アプリ一覧または検索ボックス（`set_value`）で `Link Picker` を探して開く。
3. `http`・`https` 等のリンク種別（または「既定値として設定」ボタン）を `click` で Link Picker に設定する。

### 4. Claude Desktop のシステムトレイ・スタートアップ時に実行を OFF

対象: `claude-desktop`（システムトレイ ON / スタートアップ時に実行 ON）。アプリは `Claude_pzs8sxrjxfjjc!Claude`

1. `launch_app` で Claude Desktop を起動し、`bring_to_front` で前面に出す。
2. `press_key`（`key: ","`・`modifiers: ["ctrl"]`）または ☰ →「ファイル」→「設定」で設定画面を開く。
3. 左メニューから「デスクトップアプリ」を選択する（前回開いていた節が開くため必ず明示選択する）。
4. `get_window_state` で「システムトレイ」「スタートアップ時に実行」のトグル状態を確認し、ON の項目だけ `click` で OFF にする。

### 5. T3 Code ハブ (`~/t3-hub`) の登録

対象: `t3-hub`（T3 Code のプロジェクト一覧に `~/t3-hub` が未登録）。アプリは `T3 Code.exe` または `T3 Code (Beta).exe`

1. `launch_app` で T3 Code を開く。
2. ワークスペース／プロジェクト追加画面から `%USERPROFILE%\t3-hub` を登録する。

### 6. Orca ハブ (`~/o`) の登録・Update delay・既定モデルの確認

対象: `orca-hub`・`orca-update-delay`・`orca-agent-models`。アプリは `Orca.exe`

1. `launch_app` で Orca を開き、`get_window_state` で設定・リポジトリ一覧を確認する。
2. `~/o` が未登録ならリポジトリ追加から `%USERPROFILE%\o` を登録する。
3. Update delay と既定モデル・effort は、Orca を閉じた状態で `dotfiles apply --steps orca-update-delay,orca-agent-models` を流すと自動適用できるので、可能なら Orca 終了後の CLI 適用を優先する。画面で確認・設定する場合は設定画面の更新設定・Agents 設定を開く。

### 7. OneDrive のリンク解除

対象: `onedrive-removal`（OneDrive がアカウントにリンクされているため自動アンインストールを止めている場合）。アプリは `OneDrive.exe`

1. OneDrive の設定画面が開いている場合は `list_windows` / `bring_to_front` で対象ウィンドウを確認する（未起動なら手動でタスクバーの OneDrive アイコン → 設定を開くよう案内してもよい）。
2. 「アカウント」タブの「この PC のリンク解除」を開く。
3. 確認ダイアログが出たら内容をユーザーへ確認した上で進める（アカウント削除やデータ削除に関わる操作は行わない）。
4. 検証の前に `dotfiles apply --steps onedrive-removal` を流す。
