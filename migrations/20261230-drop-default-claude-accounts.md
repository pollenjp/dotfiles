---
id: 20261230-drop-default-claude-accounts
title: 既定の claude-personal・claude-work の自動生成廃止に伴い、必要なアカウントを登録または残骸を片付ける
os: [linux, wsl, macos, windows]
phase: post-apply
mode: confirm
condition: "旧既定アカウントの ~/.claude-personal・~/.claude-work、~/.config/claude-accounts/{personal,work}.env、または Windows の %LOCALAPPDATA%\\dotfiles\\bin\\claude-{personal,work}.exe が残っているホストのみ"
---

## 対象条件

次のいずれかが残っているホスト。

- `~/.claude-personal` または `~/.claude-work`（Windows は `%USERPROFILE%\.claude-personal` / `%USERPROFILE%\.claude-work`）
- `~/.config/claude-accounts/personal.env` または `work.env`（Windows は `%USERPROFILE%\.config\claude-accounts\...`）
- Windows の `%LOCALAPPDATA%\dotfiles\bin\claude-personal.exe` または `claude-work.exe`

この版から、Linux・Windows ともに既定の `personal`・`work` アカウントは自動生成されなくなった（Linux で `dotfiles.t3Code.enable = true` のときの `t3` と、素の `claude` / `dotfiles.claude.tokens.default` は従来どおり残る）。必要なアカウントはマシンごとに `claude-account add` で明示登録し、不要な旧既定アカウントの残骸は `claude-account remove <名前> --purge` で片付ける。

## 手順

1. 現在の登録状況と token 棚卸しを確認する。

   ```sh
   claude-account list
   claude-account audit
   ```

2. 引き続き使いたいアカウントを登録する（既存の `~/.claude-<名前>` のログイン・履歴と `.env` はそのまま残る）。

   ```sh
   # subscription (/login) で使う場合
   claude-account add <名前> --mode subscription

   # setup-token で使う場合 (未配置なら続けて set-token を実行する)
   claude-account add <名前> --mode token
   ```

3. 不要になった旧既定アカウントの残骸を片付ける（`~/.claude-<名前>`・`.env`・Windows の旧 `claude-<名前>.exe`・`tokens.json` の控えを削除する。`~/.claude` へのリンク先は辿らない）。

   ```sh
   claude-account remove personal --purge
   claude-account remove work --purge
   ```

   ホストの値（`dotfiles.claude.tokens.{personal,work}` や Windows の `[claude.tokens.{personal,work}]`）に不要な宣言が残っていれば併せて外す。

## 確認方法

- `claude-account list` に、必要なアカウントだけが意図した種類（`subscription` / `token`）と「使える」状態で表示されること。
- `claude-account audit` が終了コード 0 で完了し、不要な宣言漏れ・残骸が残っていないこと。
