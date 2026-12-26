---
id: 20261226-orca-hub-codex-trust
title: Orca のハブで使う Codex CLI に、足した hook (発言時・ターンの終わり) を /hooks で信頼させる
os: [linux, wsl, macos, windows]
phase: post-apply
mode: manual
condition: "Orca のハブ ~/o の会話で Codex CLI を使うホストだけ"
---

## 対象条件

Orca のハブ `~/o` (Windows は `%USERPROFILE%\o`) の会話で Codex CLI を使うホスト。使わないなら要らない。

## 手順

1. Orca のハブの会話で `codex` を起こす
2. `/hooks` を開き、`~/o/.codex/hooks.json` の UserPromptSubmit (`pjp mark hook prompt`) と Stop (`pjp mark hook stop`) を信頼する

Codex CLI は、worktree の会話でも本体の checkout (`~/o`) の hook を読むので、信頼するのはホストごとに 1 回でよい。信頼するまでは、`pjp mq` の
未読が差し込まれず、ターンの終わりに panel が出し直されないだけで、ほかは動く。

## 確認方法

`/hooks` の一覧で、`pjp mark hook prompt` と `pjp mark hook stop` が信頼済みになっている。
