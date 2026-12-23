#!/usr/bin/env bash
# shellcheck shell=bash
#
# Antigravity (agy) の PreToolUse から guard を 1 本だけ流す口。
#
#   agy-pretool-adapter.sh <guard スクリプトのパス>
#
# 前の版は hook を 1 本ずつ、この口を通して登録した。いまの登録は入口 bash-hooks.sh にまとめてあるが、home-manager switch の後で登録の手順
# (setup の bootstrap-agy-hooks) を流すまでの間も、前の登録の hook が効くように残す。入力と答えの直し方は隣の agy-hooks.sh が持つ。

exec "${BASH:-bash}" "${BASH_SOURCE[0]%/*}/bash-hooks.sh" PreToolUse agy "$@"
