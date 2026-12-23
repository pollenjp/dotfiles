#!/usr/bin/env bash
# shellcheck shell=bash
#
# skill の太り直し (SKILL.md と description の大きさ) と、名前で指した見出しの切れを確かめる (pjp render lint)。
#
#   check-skill-docs.sh
#
# 見る所は下の paths の 1 か所に置く。手元と CI (lint ジョブ) で見る所が違うと、手元で通った直しが CI で初めて落ちる。境の大きさと、
# 超えたまま残すときの書き方は nix/files/claude/skills/README.md の「太らせない」。誤りがあれば exit 1、警告だけなら 0。
# pjp-render は agent-render.sh が用意する (控えが無ければ nix で作る)。
#
# CHANGELOG.md は、書いたときの見出しを指す記録なので見ない。

set -eu -o pipefail

cd -- "$(dirname -- "$0")/../.."

paths=(
  # 配る skill・agent・command と共通指示 (Windows の冒頭も)
  nix/files/claude/skills
  nix/files/claude/agents
  nix/files/claude/commands
  nix/files/agents
  win/claude-code
  win/agy
  win/codex
  # pjp が配る文書 (ハブの雛形・子の決まり)
  nix/pkgs/pjp-tools
  # この repo で作業するときに読む skill と文書
  .claude/skills
  AGENTS.md
  README.md
  nix/README.md
  nix/groups.md
  win/README.md
)

exec ./nix/scripts/agent-render.sh lint "${paths[@]}"
