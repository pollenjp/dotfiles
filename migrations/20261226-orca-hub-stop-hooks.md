---
id: 20261226-orca-hub-stop-hooks
title: Orca のハブ ~/o に Antigravity・Codex CLI の Stop の hook などを入れる (pjp hub init --flavor orca)
os: [linux, wsl, macos]
phase: post-apply
mode: auto
condition: "Orca のハブ ~/o があるホストだけ (git -C ~/o config pjp.hub.skill が pjp-orca-hub を返す)"
---

## 対象条件

`git -C ~/o config pjp.hub.skill` が `pjp-orca-hub` を返すホスト。返さなければ対象外 (`~/o` を作らない)。

Windows は runner の手順 `orca-hub` が同じことをするので、対象に入れていない。

## 手順

```sh
pjp hub init --flavor orca
```

ハブの決まりのファイルを雛形に合わせて commit する。差が無ければ何もしない。

## 確認方法

`pjp hub check --flavor orca` が終了コード 0 で終わる。

足した hook (発言時の `pjp mark hook prompt`・ターンの終わりの `pjp mark hook stop`) は、Claude Code と Antigravity ではこれから切る Orca の
ハブの worktree から効く。Codex CLI は `20261226-orca-hub-codex-trust` の手順も要る。
