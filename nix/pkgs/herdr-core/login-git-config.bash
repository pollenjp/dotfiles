# login-git-config の後ろ半分 (default.nix の「hc が login の環境を取り込むときの組」)。
#
# installPhase が、頭に shebang と `set -eu`、続けて包みと同じ組を足す shell (gitConfigRun) を置き、その後ろにこのファイルを
# つないで $out/libexec/herdr-core/login-git-config を作る。ここに来た時点で、env の GIT_CONFIG_COUNT と GIT_CONFIG_KEY_<n> /
# GIT_CONFIG_VALUE_<n> は、前からある組の後ろに gitConfig の組を (同じ組は重ねずに) 足した形になっている。
#
# 使い方: login-git-config sh|fish
#   sh    `export NAME='値'` の行を出す (~/.profile が eval する。POSIX の sh でも読める形)
#   fish  `set -gx NAME '値'` の行を出す (config.fish の login の初期化が source する)
# shellcheck shell=bash

mode=${1-}
case ${mode} in
  sh | fish) ;;
  *)
    echo "使い方: login-git-config sh|fish" >&2
    exit 2
    ;;
esac

# 値を一重引用符で囲む。sh は ' を '\'' に、fish は \ と ' の前に \ を置く
quote() {
  local s=$1
  if [[ ${mode} == sh ]]; then
    s=${s//\'/\'\\\'\'}
  else
    s=${s//\\/\\\\}
    s=${s//\'/\\\'}
  fi
  printf "'%s'" "${s}"
}

emit() {
  if [[ ${mode} == sh ]]; then
    printf 'export %s=%s\n' "$1" "$(quote "$2")"
  else
    printf 'set -gx %s %s\n' "$1" "$(quote "$2")"
  fi
}

for ((i = 0; i < GIT_CONFIG_COUNT; i++)); do
  k=GIT_CONFIG_KEY_${i}
  v=GIT_CONFIG_VALUE_${i}
  emit "${k}" "${!k-}"
  emit "${v}" "${!v-}"
done
emit GIT_CONFIG_COUNT "${GIT_CONFIG_COUNT}"
