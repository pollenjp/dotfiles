#!/usr/bin/env bash
# shellcheck shell=bash
#
# repo の Go の module (go.mod のあるディレクトリ。git が追うものと、まだ追っていない新しいもの) を全部確かめる。
#
#   check-go.sh
#
# module ごとに、次を順に流す。どれかが落ちても残りを流し、最後に落ちたものを並べて exit 1。
#
#   gofmt             整形していないファイルが無いか
#   go vet
#   golangci-lint     設定は repo の root の .golangci.yml
#   govulncheck       標準ライブラリを含む既知の脆弱性 (脆弱性の DB (vuln.go.dev) を引くので、ネットワークが要る)
#   go test
#   go build          Windows (amd64) 向けに build できるか。cgo は使わない
#
# 道具は .github/mise.toml と mise.lock に固定した版を、mise で入れて使う (mise だけが要る)。どの module も純 Go
# (CGO_ENABLED=0) で、C のコンパイラは要らない。CI (.github/workflows/go.yml) が流す。

set -eu -o pipefail

repo=$(git -C "$(dirname -- "$0")" rev-parse --show-toplevel)

# mise の環境に 1 回だけ入り直す
if [[ -z ${CHECK_GO_IN_MISE:-} ]]; then
  if ! command -v mise &>/dev/null; then
    echo "!! mise がありません。Go と静的解析の道具は .github/mise.toml の版を mise で使います。" >&2
    exit 1
  fi
  export CHECK_GO_IN_MISE=1
  exec mise exec -C "${repo}/.github" -- bash "${repo}/nix/scripts/check-go.sh"
fi

export CGO_ENABLED=0

modules=()
while IFS= read -r -d '' mod; do
  modules+=("$(dirname -- "${mod}")")
done < <(git -C "${repo}" ls-files -z --cached --others --exclude-standard -- go.mod '*/go.mod')
if ((${#modules[@]} == 0)); then
  echo "!! go.mod が 1 つも見つかりません (${repo})。" >&2
  exit 1
fi

formatted() {
  local files
  files=$(gofmt -l .) || return 1
  if [[ -n ${files} ]]; then
    printf '整形していないファイル (gofmt -w で直す):\n%s\n' "${files}" >&2
    return 1
  fi
}

failed=()
# check <名前> <コマンド…>
check() {
  local name=$1
  shift
  echo "-- ${name}"
  "$@" || failed+=("${module}: ${name}")
}

for module in "${modules[@]}"; do
  echo "== ${module}"
  cd -- "${repo}/${module}"
  check gofmt formatted
  check "go vet" go vet ./...
  check golangci-lint golangci-lint run
  check govulncheck govulncheck ./...
  check "go test" go test ./...
  check "go build (Windows)" env GOOS=windows GOARCH=amd64 go build -o /dev/null ./...
done

if ((${#failed[@]} > 0)); then
  echo "!! 落ちたもの:" >&2
  printf '   %s\n' "${failed[@]}" >&2
  exit 1
fi
echo "OK: Go の module ${#modules[@]} 個"
