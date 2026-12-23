#!/usr/bin/env bash
# shellcheck shell=bash
#
# Antigravity (agy) の PostToolUse から念押しの hook を 1 本だけ流す口と、控えを差し込む口。
#
#   agy-nudge-adapter.sh <nudge スクリプトのパス> [--event PreToolUse]   (PostToolUse)
#   agy-nudge-adapter.sh --inject                                        (PreInvocation)
#
# 前の版は hook を 1 本ずつ、この口を通して登録した。いまの登録は入口 bash-hooks.sh にまとめてあるが、home-manager switch の後で登録の手順
# (setup の bootstrap-agy-hooks) を流すまでの間も、前の登録の hook が効くように残す。入力と答えの直し方は隣の agy-hooks.sh が持つ。

entry=${BASH_SOURCE[0]%/*}/bash-hooks.sh
if [[ ${1:-} == --inject ]]; then
  exec "${BASH:-bash}" "${entry}" PreInvocation agy
fi
exec "${BASH:-bash}" "${entry}" PostToolUse agy "$@"
