---
id: 20261227-win-nodejs-to-mise
title: 旧 winget 版の Node.js (OpenJS.NodeJS.LTS) を外して mise 版へ切り替える
os: [windows]
phase: post-apply
mode: manual
condition: 'winget で OpenJS.NodeJS.LTS が導入済み（C:\Program Files\nodejs\node.exe が存在する）Windows ホストのみ'
---

## 対象条件

winget で `OpenJS.NodeJS.LTS` が導入済み（`C:\Program Files\nodejs\node.exe` が存在する）Windows ホスト。

Windows では PC 全体の PATH（Machine PATH の `C:\Program Files\nodejs`）がユーザーの PATH（`%LOCALAPPDATA%\mise\shims`）より先に評価されるため、旧 winget 版が残っていると通常 apply (`dotfiles apply`) で `mise` 側の Node.js を入れた後も旧版が優先される。

`C:\Program Files\nodejs\node.exe` が存在しない端末（新規端末を含む）は対象外で、通常 apply の手順 `mise-tools` だけで移行・導入が完了する。

## 手順

通常 apply (`dotfiles apply`) が完了し、`mise` 側に固定版の Node.js が入った後に、デスクトップの端末（UAC 確認を押せる環境）の PowerShell で旧 winget 版を外す。

```powershell
winget uninstall --id OpenJS.NodeJS.LTS --exact
```

1. UAC の確認画面が出たら「はい」を押してアンインストールを完了させる。
2. 完了後、開いている端末（および herdr-app 等のランチャー）を新しく開き直す（PATH の変更を反映する）。

## 確認方法

新しく開いた端末（PowerShell または cmd）で次を実行する。

```powershell
where.exe node
node -v
```

- `where.exe node` が `%LOCALAPPDATA%\mise\shims\node.exe` を返すこと（`C:\Program Files\nodejs\node.exe` が残っていないこと）。
- `node -v` が `v26.15.1`（または `win/mise/dotfiles-tools.toml` の固定版）を返すこと。
- `dotfiles check --steps mise-tools` で PATH 優先の `※` 通知が出ないこと。
