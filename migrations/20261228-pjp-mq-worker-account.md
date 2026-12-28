---
id: 20261228-pjp-mq-worker-account
title: pjp mq の release 専用ワーカーを名前付きの claude で起こすなら、account を書く
os: [linux, wsl, macos, windows]
phase: post-apply
mode: confirm
condition: "pjp mq の release 専用ワーカーに cli = \"claude\" を指定していて (mq.toml・mq.host.toml・repo の .pjp/mq.toml・hub.toml の default_cli)、名前付きのアカウント (claude-<名前>) で起こしたいホストのみ"
---

## 対象条件

次の 2 つに当たるホスト。

- release 専用ワーカーに `cli = "claude"` を指定している。書く所は、手元の `~/.config/pjp/` (Windows は `%USERPROFILE%\.config\pjp\`) の `mq.toml`・`mq.host.toml` の `[release.worker]` と `hub.toml` の `[child].default_cli`、repo の `.pjp/mq.toml` の `[release.worker]`
- そのワーカーを、素の `claude` (`~/.claude`) でなく、名前付きのアカウント (`claude-work` など) で動かしたい

この版から、hc で起こす `claude` のワーカーは、`account` を書いていなければ、いつも素の `claude` で起きる。今までは、`claude-work` などの会話やシェルから hc の core を立てていると (`hc server start`・`hc server restart --fresh`)、`cli = "claude"` のワーカーもそのアカウントで起きていた。素の `claude` にログインしていないホストでは、ワーカーを起こさずに、わけを添えて元の会話へ返す。Orca で起こすワーカーは変わらない (Orca の環境のアカウントで起きる)。

## 手順

1. どのアカウントで起こすかと、起こせるかを見る (「指定した CLI」と「release 専用ワーカー」の行の `account`)

   ```sh
   pjp mq doctor <owner/repo>
   ```

2. 素の `claude` でよければ、何も書かない (ログインしていなければ、`claude` を起こして `/login` する)。名前付きのアカウントで起こすなら、その名前を `account` に書く。書く所は、次のどちらか (repo の `.pjp/mq.toml` には書けない)

   - **ホストの値** (dotfiles が `mq.host.toml` を配る。手で書いた `mq.host.toml` なら、その `[release.worker]` に足す)。`cli` も要るので、**今その PC で使っている値をそのまま書く**。`claude` に替えると、`cli` を書いていない repo のワーカーまで `claude` に替わる。共通の設定が `cli = "agy"` なら `agy` のままでよく、`account` は `cli = "claude"` を決めている repo にだけ効く

     ```nix
     # Linux・WSL・macOS (home-manager)
     dotfiles.mq.worker = {
       cli = "claude"; # 今使っている値 (agy・codex でもよい)
       account = "work";
     };
     ```

     ```toml
     # Windows のホストの値
     [mq.worker]
     cli = "claude" # 今使っている値 (agy・codex でもよい)
     account = "work"
     ```

   - **手元の `mq.toml`** の `[release.worker]` か `[repos."<owner/repo>".release.worker]` に `account = "work"` だけを足す (`cli` は要らない)。このファイルを何台かの PC で共有しているなら、全部の PC をこの版にしてから書く (前の版の `pjp` は知らないキーとして、その PC の `pjp mq` を全部の repo で止める)

## 確認方法

`pjp mq doctor <owner/repo>` の「指定した CLI」の行が OK で、「release 専用ワーカー」の行の `account` が狙いどおりであること。
