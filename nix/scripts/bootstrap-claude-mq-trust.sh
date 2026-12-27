#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code の既存 .claude.json (~/.claude.json と各アカウント ~/.claude-<名前>/.claude.json) に
# pjp mq 専用ワーカーディレクトリ (~/.local/state/pjp/mq/worker) の事前 trust を追記する。
#
# order: 60
#
# ^ setup.sh が読む実行順。bootstrap-claude-accounts.sh (order: 60) や bootstrap-mq-config.sh (order: 60) と並ぶ。
#   仕組みは nix/README.md「bootstrap の実行順」。
#
# tool: claude (dotfiles.claude.enable)
#
# ^ setup.sh が読む道具の名前 (設定グループ。nix/README.md「設定グループ」)。dotfiles.claude.enable が
#   off のホストでは setup.sh がこの手順を飛ばす。
#
# ## 何をするか
#
# - 対象は ~/.claude.json および全アカウント (~/.local/state/dotfiles/claude-accounts.json の既定と
#   ~/.config/claude-accounts/accounts.json の登録分) の ~/.claude-<名前>/.claude.json のうち、
#   **既に存在する通常ファイルのみ** (未ログインアカウント用に新規ファイルを作らない)。
# - jq で .projects[$dir].hasTrustDialogAccepted = true をマージし、既存のトップレベルキー・他プロジェクト・
#   対象プロジェクト内の他フィールドと順序を保持する。既に true なら書き換えず冪等に終える。
# - claude-account.sh の seed_onboarding と同じく、同じ dir の一時ファイルへ書いてから入れ替える直前に cksum で
#   並行書き込みを検知する (最大 3 回リトライ)。symlink・非ファイル・JSON 破損・スキーマ異常・リトライ超過時は
#   壊さずに警告してスキップする。
#
# Windows 側は Windows の runner の手順 claude-mq-trust が扱う。
# macOS の /bin/bash (3.2) でも動くように書く (mapfile・連想配列を使わない、空配列は ${a[@]+…} で受ける)。

set -eu -o pipefail

usage() {
  cat <<'EOS'
Claude Code の既存 .claude.json に pjp mq 専用ワーカーディレクトリの事前 trust を追記する (冪等)。
未存在のアカウントには新規作成しない。

使い方:
  bootstrap-claude-mq-trust.sh              追記する
  bootstrap-claude-mq-trust.sh --dry-run    書かずに、することを出すだけ
  bootstrap-claude-mq-trust.sh -h, --help   これ
EOS
}

dry_run=0
for arg in "$@"; do
  case ${arg} in
    --dry-run) dry_run=1 ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      echo "不明な引数です: ${arg}" >&2
      usage >&2
      exit 2
      ;;
  esac
done

# 手順を止めない警告を出す。引数は 1 つが 1 行で、2 つ目からは字下げした続きの行になる。
# setup.sh から走るときは、最後の「警告のまとめ」にも同じ行を残す (summary_warn)。
warn() {
  local IFS=$'\n' nl=$'\n' text
  text="$*"
  printf '!! %s\n' "${text//${nl}/${nl}   }" >&2
  summary_warn "$@"
}

# setup.sh の最後の「警告のまとめ」にだけ警告を残す (その場には出さない。引数は warn と同じ)。
# setup.sh が手順ごとに DOTFILES_SETUP_WARNINGS でファイルを渡す。単体で流したときは何もしない。
summary_warn() {
  [[ -n ${DOTFILES_SETUP_WARNINGS-} ]] || return 0
  local IFS=$'\n' nl=$'\n' text
  text="$*"
  { printf '%s\n' "${text//${nl}/${nl}   }" >>"${DOTFILES_SETUP_WARNINGS}"; } 2>/dev/null || true
}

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
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/mq_config.rs:mq-worker-dir, nix/scripts/bootstrap-mq-config.sh:mq-worker-dir, nix/scripts/bootstrap-agy-settings.sh:mq-worker-dir, nix/scripts/bootstrap-codex-config.sh:mq-worker-dir)

if ! command -v jq &>/dev/null; then
  echo "jq が見つかりません。先に home-manager switch を実行してください。" >&2
  exit 1
fi

mq_worker_dir=$(resolve_mq_worker_dir)
generated="${HOME}/.local/state/dotfiles/claude-accounts.json"
registry="${HOME}/.config/claude-accounts/accounts.json"

prefix=""
if ((dry_run)); then
  prefix="[dry-run] "
fi

accounts=()
add_account_unique() {
  local name=$1 existing
  if [[ ! ${name} =~ ^[a-z0-9][a-z0-9_-]*$ ]] \
    || [[ ${name} == account || ${name} == selector || ${name} == default ]]; then
    return 0
  fi
  for existing in ${accounts[@]+"${accounts[@]}"}; do
    if [[ ${existing} == "${name}" ]]; then
      return 0
    fi
  done
  accounts+=("${name}")
}

if [[ -e ${generated} ]]; then
  if jq -e 'type == "array" and all(.[]; type == "string")' "${generated}" >/dev/null 2>&1; then
    while IFS= read -r a; do
      add_account_unique "${a}"
    done < <(jq -r '.[]' "${generated}")
  else
    warn "${generated} がアカウント名の配列ではないため、既定アカウント分は飛ばします"
  fi
fi

if [[ -e ${registry} ]]; then
  if jq -e '(.version == 1) and (.accounts | type == "object")
      and (.accounts | to_entries | all(.value | type == "object" and (.mode == "subscription" or .mode == "token")))' \
    "${registry}" >/dev/null 2>&1; then
    while IFS= read -r a; do
      add_account_unique "${a}"
    done < <(jq -r '.accounts | keys[]' "${registry}")
  else
    warn "登録の一覧 (${registry}) が読めない形なので、claude-account で足したアカウントは飛ばします" \
      "直すか、消してから claude-account add で足し直してください。"
  fi
fi

trust_claude_json() {
  local file=$1 worker_dir=$2 dir before state tmp why=""
  dir=$(dirname -- "${file}")

  for _ in 1 2 3; do
    if [[ -L ${file} ]]; then
      warn "${file} が symlink なので触りません"
      return 0
    fi
    if [[ ! -e ${file} ]]; then
      return 0
    fi
    if [[ ! -f ${file} ]]; then
      warn "${file} が通常のファイルではないので触りません"
      return 0
    fi

    if ! before=$(cksum 2>/dev/null <"${file}"); then
      if [[ ! -e ${file} && ! -L ${file} ]]; then
        return 0
      fi
      warn "${file} が読めないので触りません"
      return 0
    fi

    # shellcheck disable=SC2016 # $dir は jq の変数
    state=$(jq -s -r --arg dir "${worker_dir}" '
      if length != 1 or (.[0] | type) != "object" then
        "bad_json"
      elif (.[0] | has("projects")) and (.[0].projects | type) != "object" then
        "bad_projects"
      elif (.[0].projects? // {} | has($dir)) and (.[0].projects[$dir] | type) != "object" then
        "bad_entry"
      elif .[0].projects[$dir]?.hasTrustDialogAccepted == true then
        "done"
      else
        "todo"
      end
    ' -- "${file}" 2>/dev/null || printf 'bad_json')

    case ${state} in
      done)
        echo "${prefix}登録済みです: ${file}"
        return 0
        ;;
      bad_json | bad_projects | bad_entry)
        if [[ $(cksum 2>/dev/null <"${file}") != "${before}" ]]; then
          continue
        fi
        case ${state} in
          bad_json) why="が JSON の object として読めないので触りません" ;;
          bad_projects) why="の projects が object ではないので触りません" ;;
          bad_entry) why="の projects[\"${worker_dir}\"] が object ではないので触りません" ;;
        esac
        warn "${file} ${why}"
        return 0
        ;;
      todo) ;;
      *)
        if [[ $(cksum 2>/dev/null <"${file}") != "${before}" ]]; then
          continue
        fi
        warn "${file} の判定に失敗したので触りません"
        return 0
        ;;
    esac

    if ((dry_run)); then
      echo "${prefix}追記します: ${file} (projects[\"${worker_dir}\"].hasTrustDialogAccepted = true)"
      return 0
    fi

    if ! tmp=$(mktemp -- "${dir}/.claude.json.XXXXXX"); then
      warn "${file} の一時ファイルを作れないので触りません"
      return 0
    fi

    # shellcheck disable=SC2016 # $dir は jq の変数
    if ! jq -s --arg dir "${worker_dir}" '
      .[0]
      | .projects = ((.projects // {}) | .[$dir] = ((.[$dir] // {}) + {hasTrustDialogAccepted: true}))
    ' -- "${file}" >"${tmp}" 2>/dev/null; then
      rm -f -- "${tmp}"
      if [[ $(cksum 2>/dev/null <"${file}") != "${before}" ]]; then
        continue
      fi
      warn "${file} の JSON 更新に失敗したので触りません"
      return 0
    fi

    # 入れ替える直前に元を読み直す。変わっていれば (ほかの会話が書いた) 入れ替えずに初めから読み直す
    if [[ $(cksum 2>/dev/null <"${file}") != "${before}" ]]; then
      rm -f -- "${tmp}"
      if [[ ! -e ${file} && ! -L ${file} ]]; then
        return 0
      fi
      continue
    fi

    if mv -f -- "${tmp}" "${file}"; then
      echo "追記しました: ${file} (projects[\"${worker_dir}\"].hasTrustDialogAccepted = true)"
      return 0
    fi
    rm -f -- "${tmp}"
    warn "${file} に書き込めませんでした"
    return 0
  done

  warn "${file} が書き換わり続けているので、pjp mq 専用ワーカーディレクトリの trust を追記せずにスキップしました"
  return 0
}

targets=("${HOME}/.claude.json")
for name in ${accounts[@]+"${accounts[@]}"}; do
  targets+=("${HOME}/.claude-${name}/.claude.json")
done

for target in "${targets[@]}"; do
  trust_claude_json "${target}" "${mq_worker_dir}"
done
