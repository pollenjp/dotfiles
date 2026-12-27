#!/usr/bin/env bash
# shellcheck shell=bash
#
# Antigravity (agy) の statusLine と pjp mq 専用ワーカーディレクトリの trustedWorkspaces を ~/.gemini/antigravity-cli/settings.json へ登録する。
#
# tool: agy (dotfiles.agy.enable)
#
# ^ setup.sh が読む道具の名前 (設定グループ。nix/README.md「設定グループ」)。dotfiles.agy.enable が
#   off のホストでは setup.sh がこの手順を飛ばす。
#
# ## なぜ部分管理するか
#
# ~/.gemini/antigravity-cli/settings.json は agy 自身がモデル選択や認証設定、信頼済みワークスペースを書き込むため、
# Nix store 上の read-only ファイルにはしない。このスクリプトは statusLine と pjp mq 専用ワーカーディレクトリ 1 件の
# trustedWorkspaces 追記だけを更新し、既存の他キー・既存 trustedWorkspaces エントリ・順序を保ち、不要な既定キーは書き足さない。
#
# 変更があるときだけ settings.json.bak.<YYYYMMDD-HHMMSS> へ退避してから原子的に書き換え、
# パーミッションを 0600 に揃える。trustedWorkspaces が配列以外や JSON 破損時は上書きせずエラー終了する。

set -eu -o pipefail

# dotfiles-ref.LINT.IfChange(mq-worker-dir)
# release 専用ワーカーの既定起動ディレクトリを解決する。
# XDG_STATE_HOME が絶対パスなら <XDG_STATE_HOME>/pjp/mq/worker、未設定・空・相対パスなら ~/.local/state/pjp/mq/worker へフォールバックする。
resolve_mq_worker_dir() {
  local state_dir
  case ${XDG_STATE_HOME-} in
    /*)
      state_dir=${XDG_STATE_HOME%/}
      [[ -n ${state_dir} ]] || state_dir="/"
      ;;
    *)
      state_dir="${HOME%/}/.local/state"
      ;;
  esac
  if [[ ${state_dir} == "/" ]]; then
    printf '/pjp/mq/worker'
  else
    printf '%s/pjp/mq/worker' "${state_dir}"
  fi
}
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/mq_config.rs:mq-worker-dir, nix/scripts/bootstrap-mq-config.sh:mq-worker-dir, nix/scripts/bootstrap-codex-config.sh:mq-worker-dir, nix/scripts/bootstrap-claude-mq-trust.sh:mq-worker-dir)

settings="${HOME}/.gemini/antigravity-cli/settings.json"
statusline="${HOME}/.gemini/antigravity-cli/statusline-command.sh"
mq_worker_dir=$(resolve_mq_worker_dir)

if ! command -v jq &>/dev/null; then
  echo "jq が見つかりません。先に home-manager switch を実行してください。" >&2
  exit 1
fi

if [[ ! -x ${statusline} ]]; then
  echo "statusLine スクリプトが配置されていません: ${statusline}" >&2
  echo "先に home-manager switch を実行してください。" >&2
  exit 1
fi

mkdir -p "$(dirname "${settings}")"

had_file=0
if [[ -f ${settings} ]]; then
  had_file=1
  if ! jq -e 'type == "object"' "${settings}" >/dev/null 2>&1; then
    echo "${settings} が JSON オブジェクトとして壊れています。手で直してください。" >&2
    exit 1
  fi
  if ! jq -e '(has("trustedWorkspaces") | not) or (.trustedWorkspaces | type == "array")' "${settings}" >/dev/null 2>&1; then
    echo "${settings} の trustedWorkspaces が配列ではありません。手で直してください。" >&2
    exit 1
  fi
fi

tmp=$(mktemp "${settings}.XXXXXX")
trap 'rm -f "${tmp}"' EXIT

if [[ ${had_file} == 1 ]]; then
  # shellcheck disable=SC2016 # $cmd・$dir は jq の変数
  jq --arg cmd "${statusline}" --arg dir "${mq_worker_dir}" '
    .statusLine = {
      type: "command",
      command: $cmd
    }
    | .trustedWorkspaces = (
        (.trustedWorkspaces // [])
        | if any(. == $dir) then . else . + [$dir] end
      )
  ' "${settings}" >"${tmp}"

  if [[ $(jq -S . "${settings}") == "$(jq -S . "${tmp}")" ]]; then
    chmod 600 "${settings}"
    echo "登録済みです: ${settings} の statusLine・trustedWorkspaces"
    exit 0
  fi

  bak="${settings}.bak.$(date +%Y%m%d-%H%M%S)"
  cp -p "${settings}" "${bak}"
  chmod 600 "${bak}"
  echo "既存の設定を退避しました: ${bak}"
else
  # shellcheck disable=SC2016 # $cmd・$dir は jq の変数
  jq -n --arg cmd "${statusline}" --arg dir "${mq_worker_dir}" '{
    statusLine: {
      type: "command",
      command: $cmd
    },
    trustedWorkspaces: [$dir]
  }' >"${tmp}"
fi

chmod 600 "${tmp}"
mv "${tmp}" "${settings}"
echo "登録しました: ${settings} の statusLine -> ${statusline} / trustedWorkspaces += ${mq_worker_dir}"
