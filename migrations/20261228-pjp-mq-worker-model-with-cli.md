---
id: 20261228-pjp-mq-worker-model-with-cli
title: pjp mq の release 専用ワーカーの model を、cli と同じ表に書く
os: [linux, wsl, macos, windows]
phase: post-apply
mode: confirm
condition: "~/.config/pjp/mq.toml に、cli の無い [release.worker] の表で model (\"default\" のほか) を書いているホストのみ"
---

## 対象条件

手元の `~/.config/pjp/mq.toml` (Windows は `%USERPROFILE%\.config\pjp\mq.toml`) の `[release.worker]`・`[defaults.release.worker]`・`[repos."<repo>".release.worker]` のうち、`cli` を書かずに `model` だけを書いている表があるホスト。`model = "default"` はそのまま効くので当たらない。dotfiles が配った既定テンプレートのままのホストも当たらない。

この版から、`model` は、決まった `cli` と同じ `cli` を書いた表の値だけを使う。`cli` の無い表の `model` は使わないので、`hub.toml` の `[child.<cli>].model` も無ければ、狙った model でなく性能レベル `L2` の model で起こす。

## 手順

1. 当たる表があるかを見る (使わない値とわけは「使わない手元の値」の行にも出る)

   ```sh
   pjp mq doctor <owner/repo>
   ```

2. その `model` の CLI (`claude`・`agy`・`codex`) を、同じ表に `cli` として書く。ファイルが dotfiles-private への symlink か写しなら、正本を直す

   ```toml
   [release.worker]
   cli = "claude"
   model = "claude-opus-5-6"
   ```

## 確認方法

`pjp mq doctor <owner/repo>` の「使わない手元の値」に `release.worker.model` の行が無く、「release 専用ワーカー」の行の `cli` と `model` が狙いどおりであること。
