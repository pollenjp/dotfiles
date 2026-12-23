#!/usr/bin/env bash
# shellcheck shell=bash
#
# private な skill 置き場 (pollenjp/agent-skills-private、旧 pollenjp/claude-skills) を取得して ~/.claude/ へ配置する。
#
# tool: privateSkills (dotfiles.privateSkills.enable)
#
# ^ setup.sh が読む道具の名前 (設定グループ。nix/README.md「設定グループ」)。~/.local/state/dotfiles/group.json の
#   tools でこの道具が off のホスト (グループ minimum でこの道具を足していないホストなど) では、setup はこの手順を飛ばす。
#
# ## 何をするか
#
#   1. agent-skills-private (旧 claude-skills) を ghq root 配下へ clone する (既にあれば fetch して fast-forward する)
#   2. skills/ を agent-render.sh で claude 向けにビルド展開して ~/.claude/skills/<名前>/ へ実体出力する
#      (.claude-plugin/plugin.json を持つ skill だけは Claude Code plugin 本体のため従来どおりディレクトリ symlink)。
#      rules/ も agent-render.sh render-rule で展開して ~/.claude/rules/<名前>.md へ実体出力する。
#      agents/・commands/ は 1 つずつ ~/.claude/<種類>/ へ symlink する。
#   3. 以前張った自管理 symlink があればリンク自体だけを安全に外して実体出力へ置き換え、消えた管理対象を掃除する
#   4. 公開の土台の skill (claude-base-skills.tsv) のうち、private 側に同じ名前が無いものを claude 向けに実体出力する
#
# --fetch-only は、clone があるときだけ取得して fast-forward し、配らずに終わる (clone は作らない。控えも書かない)。clone の無い
# ホストは private な skill を使わないホストとして何もしない。setup.sh の --self-update が、本体に続けて clone を進めるのに使う
# (nix/README.md「本体を最新にする」)。配るのは今までどおり、この手順を --fetch-only なしで流したとき (setup の --update)。
#
# 冪等。macOS の /bin/bash (3.2) でも動くように書く (連想配列・mapfile・名前参照・大文字小文字変換を使わない)。

set -eu -o pipefail

export GIT_TERMINAL_PROMPT=0
export GIT_SSH_COMMAND="${GIT_SSH_COMMAND:-ssh} -o BatchMode=yes"

script_dir=$(
  cd -- "$(dirname -- "$0")" &>/dev/null
  pwd -P
)
agent_render="${AGENT_RENDER_SH:-${script_dir}/agent-render.sh}"

repo_url_new="git@github.com:pollenjp/agent-skills-private.git"
repo_path_new="github.com/pollenjp/agent-skills-private"
repo_url_old="git@github.com:pollenjp/claude-skills.git"
repo_path_old="github.com/pollenjp/claude-skills"
symlink_kinds=(agents commands)
git_github_hint=""

claude_dir="${HOME}/.claude"
state_dir="${HOME}/.local/state/dotfiles"
state_file_new="${state_dir}/agent-skills-private-dir"
state_file_old="${state_dir}/claude-skills-dir"
state_file_agy="${state_dir}/agy-skills-dir"
state_file_codex="${state_dir}/codex-skills-dir"
group_file="${state_dir}/group.json"
base_file="${state_dir}/claude-base-skills.tsv"
skills_deployed_file="${state_dir}/claude-skills.deployed.json"
rules_deployed_file="${state_dir}/claude-rules.deployed.json"
store_dir="${NIX_STORE_DIR:-/nix/store}"

dir_arg=""
do_pull=1
dry_run=0
status_only=0
fetch_only=0

unreachable=0
stale=0

usage() {
  cat <<'EOS'
private な skill 置き場 (pollenjp/agent-skills-private、旧 pollenjp/claude-skills) を取得して ~/.claude/ へ配置する。

使い方:
  bootstrap-claude-skills.sh              取得 (or 更新) して配置を同期する
  bootstrap-claude-skills.sh --no-pull    pull せず、配置だけ同期する
  bootstrap-claude-skills.sh --fetch-only clone があれば取得して fast-forward するだけで、配らない (clone は作らない)
  bootstrap-claude-skills.sh --status     いま配置されているものを表示する
  bootstrap-claude-skills.sh --dir <path> クローン先を指定する
  bootstrap-claude-skills.sh --dry-run    実行せず、走るコマンドを表示するだけ
  bootstrap-claude-skills.sh -h, --help   これ

クローン先の決まり方 (上から順に):
  1. --dir
  2. $AGENT_SKILLS_PRIVATE_DIR
  3. $CLAUDE_SKILLS_DIR
  4. ~/.local/state/dotfiles/agent-skills-private-dir (存在すれば)
  5. ~/.local/state/dotfiles/claude-skills-dir (存在すれば)
  6. $(ghq root)/github.com/pollenjp/agent-skills-private (または ~/ghq/...)
  7. $(ghq root)/github.com/pollenjp/claude-skills (または ~/ghq/...)

dotfiles.claude.gitViaGh.enable のマシンでは gh の資格情報 (git gh) で先に取り、だめなら ssh で取る。
private repo にアクセスできないマシンではエラーにせず、警告を出して正常終了する。
EOS
}

note() {
  printf '  %s\n' "$*"
}

# 手順を止めない警告を出す。引数は 1 つが 1 行で、2 つ目からは字下げした続きの行になる。
# setup.sh から走るときは、最後の「警告のまとめ」にも同じ行を残す (summary_warn)。
warn_count=0
warn() {
  local IFS=$'\n' nl=$'\n' text
  text="$*"
  printf '!! %s\n' "${text//${nl}/${nl}   }" >&2
  warn_count=$((${warn_count:-0} + 1))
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

die() {
  printf 'ERROR: %s\n' "$*" >&2
  exit 1
}

run() {
  printf '+ %s\n' "$*"
  if [[ ${dry_run} == 1 ]]; then
    return 0
  fi
  "$@"
}

# GitHub と通信する git (clone / fetch) を流す。引数は git の引数そのまま (git_github -C <dir> fetch など)。
#
# dotfiles.claude.gitViaGh.enable のマシン (~/.local/state/dotfiles/git-via-gh.json の enable が true) では、
# gh の資格情報 (git gh。HTTPS) で先に試し、gh か git-gh が無い・gh が github.com にログインしていない・
# git gh で取れないときだけ git (ssh。ssh-agent) で流す (TKT-221)。どの経路で取ったかを 1 行出し、gh で
# 取れず ssh で取れたときは警告する (gh の token が切れていると Claude の git も通らないため)。
# 取れなければ git の終了コードを返し、呼び元の警告に添える案内を git_github_hint に入れる。
#
# setup.sh と bootstrap-*.sh に同じ形で持つ (nix/tests/git-github-helpers.test.sh が本文の一致を見る)。
# setup.sh は Nix より前にも走るので、状態ファイルは jq を使わずに読む。
git_github() {
  local state="${HOME}/.local/state/dotfiles/git-via-gh.json" json="" rc=0
  git_github_hint=""
  if [[ -r ${state} ]]; then
    json=$(<"${state}") || json=""
  fi
  if ! [[ ${json} =~ \"enable\"[[:space:]]*:[[:space:]]*true ]]; then
    git "$@" || rc=$?
    if ((rc != 0)); then
      git_github_hint="SSH 鍵 (ssh-agent) で取れませんでした。疎通は ssh -T git@github.com で確かめられます。"
    fi
    return "${rc}"
  fi
  if ! command -v gh &>/dev/null || ! command -v git-gh &>/dev/null; then
    printf '  %s\n' "gh (git gh) が見つからないので、ssh (ssh-agent) で取ります。"
  elif ! gh auth token --hostname github.com &>/dev/null; then
    printf '  %s\n' "gh が github.com にログインしていないので、ssh (ssh-agent) で取ります。"
  else
    git gh "$@" || rc=$?
    if ((rc == 0)); then
      printf '  %s\n' "gh の資格情報 (HTTPS) で取りました。"
      return 0
    fi
    printf '  %s\n' "gh の資格情報では取れませんでした。ssh (ssh-agent) で取り直します。"
    rc=0
    git "$@" || rc=$?
    if ((rc == 0)); then
      warn "gh の資格情報では取れず、ssh (ssh-agent) で取りました。" \
        "gh の token が切れていると Claude の git (gitViaGh) も通りません。gh auth status で確かめてください。"
      return 0
    fi
    git_github_hint="gh の資格情報でも SSH 鍵 (ssh-agent) でも取れませんでした。gh auth status と ssh -T git@github.com で確かめてください。"
    return "${rc}"
  fi
  git "$@" || rc=$?
  if ((rc != 0)); then
    git_github_hint="gh が使えず、SSH 鍵 (ssh-agent) でも取れませんでした。gh auth login --web -h github.com -p https -s workflow でログインすれば ssh-agent なしで取れます (Authenticate Git の問いは n)。"
  fi
  return "${rc}"
}

while [[ $# -gt 0 ]]; do
  case $1 in
    --no-pull) do_pull=0 ;;
    --status) status_only=1 ;;
    --fetch-only) fetch_only=1 ;;
    --dry-run) dry_run=1 ;;
    --dir)
      shift
      [[ $# -gt 0 ]] || die "--dir にパスを渡してください"
      dir_arg=$1
      ;;
    --dir=*) dir_arg=${1#*=} ;;
    -h | --help)
      usage
      exit 0
      ;;
    *) die "知らないオプション: $1  (--help)" ;;
  esac
  shift
done

if [[ ${fetch_only} == 1 && (${do_pull} == 0 || ${status_only} == 1) ]]; then
  die "--fetch-only は --no-pull・--status と一緒に使えません"
fi

have_git=1
command -v git &>/dev/null || have_git=0

########################
# クローン先を決める   #
########################

ghq_base() {
  local root
  if root=$(ghq root 2>/dev/null) && [[ -n ${root} ]]; then
    printf '%s' "${root%/}"
  else
    printf '%s/ghq' "${HOME}"
  fi
}

dir_explicit=0
resolve_dir() {
  local base saved cand
  if [[ -n ${dir_arg} ]]; then
    dir_explicit=1
    printf '%s' "${dir_arg}"
    return 0
  fi
  if [[ -n ${AGENT_SKILLS_PRIVATE_DIR:-} ]]; then
    dir_explicit=1
    printf '%s' "${AGENT_SKILLS_PRIVATE_DIR}"
    return 0
  fi
  if [[ -n ${CLAUDE_SKILLS_DIR:-} ]]; then
    dir_explicit=1
    printf '%s' "${CLAUDE_SKILLS_DIR}"
    return 0
  fi
  for saved in "${state_file_new}" "${state_file_old}"; do
    if [[ -r ${saved} ]]; then
      cand=$(head -n 1 "${saved}")
      cand=${cand%/}
      if [[ -n ${cand} && -d ${cand} ]]; then
        printf '%s' "${cand}"
        return 0
      fi
    fi
  done
  base=$(ghq_base)
  for cand in \
    "${base}/${repo_path_new}" \
    "${HOME}/ghq/${repo_path_new}" \
    "${base}/${repo_path_old}" \
    "${HOME}/ghq/${repo_path_old}"; do
    if [[ -d ${cand} ]]; then
      printf '%s' "${cand}"
      return 0
    fi
  done
  printf '%s/%s' "${base}" "${repo_path_new}"
}

dir=$(resolve_dir)
dir=${dir%/}

prev_dir_new=""
prev_dir_old=""
if [[ -r ${state_file_new} ]]; then
  prev_dir_new=$(head -n 1 "${state_file_new}")
  prev_dir_new=${prev_dir_new%/}
fi
if [[ -r ${state_file_old} ]]; then
  prev_dir_old=$(head -n 1 "${state_file_old}")
  prev_dir_old=${prev_dir_old%/}
fi

is_ours() {
  local target=$1
  if [[ -n ${dir} && ${target} == "${dir}/"* ]]; then
    return 0
  fi
  if [[ -n ${prev_dir_new} && ${target} == "${prev_dir_new}/"* ]]; then
    return 0
  fi
  if [[ -n ${prev_dir_old} && ${target} == "${prev_dir_old}/"* ]]; then
    return 0
  fi
  return 1
}

is_base_target() {
  [[ $1 == "${store_dir}"/????????????????????????????????-"$2" ]]
}

# 配列検索 (bash 3.2 互換)
in_list() {
  local needle=$1 item
  shift
  for item in "$@"; do
    if [[ ${item} == "${needle}" ]]; then
      return 0
    fi
  done
  return 1
}

# JSON 配列読み込みヘルパ (jq を使う)
read_json_array() {
  local file=$1 key=$2
  [[ -r ${file} ]] || return 0
  if command -v jq &>/dev/null; then
    jq -r --arg k "${key}" '.[$k] // [] | .[] | select(type == "string")' "${file}" 2>/dev/null || true
  fi
}

write_skills_deployed() {
  local priv_json base_json
  [[ ${dry_run} == 0 ]] || return 0
  command -v jq &>/dev/null || return 0
  mkdir -p "${state_dir}"
  if ((${#cur_priv_skills[@]} == 0)); then
    priv_json='[]'
  else
    priv_json=$(printf '%s\n' "${cur_priv_skills[@]}" | LC_ALL=C sort -u | jq -R . | jq -s .)
  fi
  if ((${#cur_base_skills[@]} == 0)); then
    base_json='[]'
  else
    base_json=$(printf '%s\n' "${cur_base_skills[@]}" | LC_ALL=C sort -u | jq -R . | jq -s .)
  fi
  jq -n --argjson skills "${priv_json}" --argjson baseSkills "${base_json}" \
    '{version: 1, skills: $skills, baseSkills: $baseSkills}' >"${skills_deployed_file}"
}

write_rules_deployed() {
  local files_json
  [[ ${dry_run} == 0 ]] || return 0
  command -v jq &>/dev/null || return 0
  mkdir -p "${state_dir}"
  if ((${#cur_rules[@]} == 0)); then
    files_json='[]'
  else
    files_json=$(printf '%s\n' "${cur_rules[@]}" | LC_ALL=C sort -u | jq -R . | jq -s .)
  fi
  jq -n --argjson files "${files_json}" '{version: 1, files: $files}' >"${rules_deployed_file}"
}

prev_priv_skills=()
while IFS= read -r item; do
  [[ -n ${item} ]] && prev_priv_skills+=("${item}")
done < <(read_json_array "${skills_deployed_file}" skills)

prev_base_skills=()
while IFS= read -r item; do
  [[ -n ${item} ]] && prev_base_skills+=("${item}")
done < <(read_json_array "${skills_deployed_file}" baseSkills)

prev_rules=()
while IFS= read -r item; do
  [[ -n ${item} ]] && prev_rules+=("${item}")
done < <(read_json_array "${rules_deployed_file}" files)

was_deployed_skill() {
  in_list "$1" ${prev_priv_skills[@]+"${prev_priv_skills[@]}"} \
    || in_list "$1" ${prev_base_skills[@]+"${prev_base_skills[@]}"}
}

# 描けなかった skill を、前に配っていれば配ったままにする。記録から外すと、後の掃除が、消えた skill とみなして消す (条件の名前を知らない
# 古い render で流したときに、使えている skill を失わせない)
keep_deployed() { # <名前> <priv か base>
  was_deployed_skill "$1" || return 0
  if [[ $2 == priv ]]; then
    cur_priv_skills+=("$1")
  else
    cur_base_skills+=("$1")
  fi
}

was_deployed_rule() {
  in_list "$1" ${prev_rules[@]+"${prev_rules[@]}"}
}

# 土台の skill の表
base_names=()
base_paths=()
if [[ -r ${base_file} ]]; then
  while IFS=$'\t' read -r base_name base_target || [[ -n ${base_name} ]]; do
    if [[ -n ${base_name} && -n ${base_target} ]]; then
      base_names+=("${base_name}")
      base_paths+=("${base_target}")
    fi
  done <"${base_file}"
fi

base_path_of() {
  local i
  for ((i = 0; i < ${#base_names[@]}; i++)); do
    if [[ ${base_names[i]} == "$1" ]]; then
      printf '%s' "${base_paths[i]}"
      return 0
    fi
  done
  return 1
}

##########
# 取得   #
##########

ensure_clone() {
  local fallback_dir
  if [[ -d ${dir}/.git ]]; then
    if [[ ${do_pull} == 0 ]]; then
      note "pull は飛ばします (--no-pull)"
      return 0
    fi
    if [[ -n $(git -C "${dir}" status --porcelain) ]]; then
      warn "未コミットの変更があるので pull を飛ばします: ${dir}"
      return 0
    fi
    if ! git -C "${dir}" rev-parse --abbrev-ref '@{upstream}' &>/dev/null; then
      warn "upstream が無いブランチなので pull を飛ばします: ${dir}"
      return 0
    fi
    if ! run git_github -C "${dir}" fetch; then
      warn "取得 (fetch) に失敗しました。手元のクローンのまま続けます: ${dir}" "${git_github_hint}"
      stale=1
    elif ! run git -C "${dir}" merge --ff-only '@{u}'; then
      warn "fast-forward できません。手元のクローンのまま続けます: ${dir}" \
        "履歴が分岐していないか確かめてください: git -C ${dir} status"
      stale=1
    fi
    return 0
  fi

  if [[ -e ${dir} ]]; then
    warn "${dir} は git リポジトリではありません。取得を飛ばします。" \
      "退けてから再実行してください。"
    unreachable=1
    return 0
  fi

  run mkdir -p "$(dirname "${dir}")"
  if run git_github clone "${repo_url_new}" "${dir}"; then
    return 0
  fi
  # 新名 repo がまだ存在しない (rename 前) 場合は旧名 repo へ fallback する
  if [[ ${dir_explicit} == 1 ]]; then
    fallback_dir="${dir}"
  else
    fallback_dir="$(dirname "${dir}")/claude-skills"
  fi
  if run git_github clone "${repo_url_old}" "${fallback_dir}"; then
    dir="${fallback_dir}"
    return 0
  fi
  warn "clone に失敗しました: ${repo_url_new} / ${repo_url_old}" "${git_github_hint}"
  unreachable=1
  return 0
}

##########
# 配置   #
##########

linked=0
skipped=0
removed=0
cur_priv_skills=()
cur_base_skills=()
cur_rules=()

# dest に Nix 管理 (または他管理) のファイルが既にあるか (home-manager 実体ファイル配置の検出を含む)
dest_is_nix_managed() {
  local dest=$1 real
  if [[ -L ${dest} ]]; then
    real=$(readlink -f "${dest}" 2>/dev/null || true)
    [[ ${real} == "${store_dir}/"* || ${real} == /nix/store/* ]]
    return
  fi
  if [[ -d ${dest} && -L ${dest}/SKILL.md ]]; then
    real=$(readlink -f "${dest}/SKILL.md" 2>/dev/null || true)
    [[ ${real} == "${store_dir}/"* || ${real} == /nix/store/* ]]
    return
  fi
  return 1
}

deploy_skill_one() {
  local src=$1 name=$2 kind_tag=$3
  local dest="${claude_dir}/skills/${name}" target targets_str vis=private
  # 公開の土台の skill は public で展開する (@private を畳む。Nix・Windows の runner が土台を配るときと同じ)
  [[ ${kind_tag} != base ]] || vis=public

  if [[ ! -f ${src}/SKILL.md ]]; then
    return 0
  fi
  if ! targets_str=$(bash "${agent_render}" targets "${src}/SKILL.md" 2>/dev/null); then
    warn "skills/${name}: metadata.pjp-targets を読めません。前に配ったものがあれば残します (${src}/SKILL.md)。"
    skipped=$((skipped + 1))
    keep_deployed "${name}" "${kind_tag}"
    return 0
  fi
  if [[ " ${targets_str} " != *" claude "* ]]; then
    return 0
  fi

  # 例外: Claude plugin mod (.claude-plugin/plugin.json) は従来どおりディレクトリ symlink
  if [[ -f ${src}/.claude-plugin/plugin.json ]]; then
    if [[ -L ${dest} ]]; then
      target=$(readlink "${dest}")
      if [[ ${target} == "${src}" ]]; then
        return 0
      fi
      if is_ours "${target}" || is_base_target "${target}" "${name}"; then
        run ln -sfn "${src}" "${dest}"
        linked=$((linked + 1))
        return 0
      fi
      warn "skills/${name}: 別の symlink が既にあります (-> ${target})。飛ばします。"
      skipped=$((skipped + 1))
      return 0
    fi
    if [[ -e ${dest} ]]; then
      if was_deployed_skill "${name}"; then
        run rm -rf "${dest}"
      else
        warn "skills/${name}: 実体が既にあります。飛ばします。"
        skipped=$((skipped + 1))
        return 0
      fi
    fi
    if [[ ! -d ${claude_dir}/skills ]]; then
      run mkdir -p "${claude_dir}/skills"
    fi
    run ln -s "${src}" "${dest}"
    linked=$((linked + 1))
    return 0
  fi

  # 通常 skill: 実体ディレクトリへビルド展開
  if [[ -L ${dest} ]]; then
    target=$(readlink "${dest}")
    if [[ ${kind_tag} == base && ${unreachable} == 1 ]] && is_ours "${target}"; then
      return 0
    fi
    if is_ours "${target}" || is_base_target "${target}" "${name}"; then
      # 移行時: リンク先の中身は一切触らずリンク自体だけを外す
      run rm -f "${dest}"
    elif dest_is_nix_managed "${dest}"; then
      warn "skills/${name}: Nix 管理のものと名前が衝突しています。飛ばします。" \
        "nix/files/claude/skills/${name} と、どちらか一方へ寄せてください。"
      skipped=$((skipped + 1))
      return 0
    else
      warn "skills/${name}: 別の symlink が既にあります (-> ${target})。飛ばします。"
      skipped=$((skipped + 1))
      return 0
    fi
  elif [[ -e ${dest} ]]; then
    if dest_is_nix_managed "${dest}"; then
      warn "skills/${name}: Nix 管理のものと名前が衝突しています。飛ばします。" \
        "nix/files/claude/skills/${name} と、どちらか一方へ寄せてください。"
      skipped=$((skipped + 1))
      return 0
    fi
    if ! was_deployed_skill "${name}"; then
      warn "skills/${name}: 実体が既にあります。飛ばします。" \
        "Anthropic 配信のものか、直接置いた試作と同名の可能性があります。"
      skipped=$((skipped + 1))
      return 0
    fi
  fi

  if [[ ! -d ${claude_dir}/skills ]]; then
    run mkdir -p "${claude_dir}/skills"
  fi
  if [[ ${dry_run} == 1 ]]; then
    printf '+ bash %s build-skill --agent claude --src %s --dest %s --host %q --visibility %s\n' "${agent_render}" "${src}" "${dest}" "${render_host}" "${vis}"
  else
    if ! bash "${agent_render}" build-skill --agent claude --src "${src}" --dest "${dest}" --host "${render_host}" --visibility "${vis}"; then
      warn "skills/${name}: ビルド展開に失敗しました (${src})。前に配ったものがあれば残します。"
      skipped=$((skipped + 1))
      keep_deployed "${name}" "${kind_tag}"
      return 0
    fi
  fi
  linked=$((linked + 1))
  if [[ ${kind_tag} == priv ]]; then
    cur_priv_skills+=("${name}")
  else
    cur_base_skills+=("${name}")
  fi
}

sync_private_skills() {
  local src_dir="${dir}/skills" src name
  [[ -d ${src_dir} ]] || return 0
  for src in "${src_dir}"/*; do
    [[ -d ${src} ]] || continue
    name=$(basename "${src}")
    [[ ${name} != "README.md" ]] || continue
    deploy_skill_one "${src}" "${name}" priv
  done
}

sync_base_skills() {
  local name path
  if [[ ${#base_names[@]} == 0 ]]; then
    return 0
  fi
  while IFS= read -r name; do
    [[ -n ${name} ]] || continue
    path=$(base_path_of "${name}")
    # private 側に同名がある間は譲る
    if [[ ${unreachable} == 0 && -e ${dir}/skills/${name} ]]; then
      continue
    fi
    deploy_skill_one "${path}" "${name}" base
  done < <(printf '%s\n' ${base_names[@]+"${base_names[@]}"} | LC_ALL=C sort)
}

prune_skills() {
  local dest_dir="${claude_dir}/skills" name dest target
  [[ -d ${dest_dir} ]] || return 0

  # 前回の管理記録にあった実体 skill の掃除
  if [[ ${unreachable} == 0 ]]; then
    for name in ${prev_priv_skills[@]+"${prev_priv_skills[@]}"}; do
      if in_list "${name}" ${cur_priv_skills[@]+"${cur_priv_skills[@]}"} \
        || in_list "${name}" ${cur_base_skills[@]+"${cur_base_skills[@]}"}; then
        continue
      fi
      dest="${dest_dir}/${name}"
      if [[ -d ${dest} && ! -L ${dest} ]]; then
        run rm -rf "${dest}"
        removed=$((removed + 1))
      fi
    done
  fi

  for name in ${prev_base_skills[@]+"${prev_base_skills[@]}"}; do
    if in_list "${name}" ${cur_priv_skills[@]+"${cur_priv_skills[@]}"} \
      || in_list "${name}" ${cur_base_skills[@]+"${cur_base_skills[@]}"}; then
      continue
    fi
    dest="${dest_dir}/${name}"
    if [[ -d ${dest} && ! -L ${dest} ]]; then
      run rm -rf "${dest}"
      removed=$((removed + 1))
    fi
  done

  # 旧 symlink と plugin symlink の掃除
  for dest in "${dest_dir}"/*; do
    [[ -L ${dest} ]] || continue
    name=$(basename "${dest}")
    target=$(readlink "${dest}")
    if [[ ${unreachable} == 0 ]] && is_ours "${target}"; then
      # plugin mod として有効に維持されている symlink だけ残す
      if [[ ${target} == "${dir}/skills/${name}" && -f ${target}/.claude-plugin/plugin.json ]]; then
        continue
      fi
      run rm -f "${dest}"
      removed=$((removed + 1))
    elif is_base_target "${target}" "${name}"; then
      if ! base_path_of "${name}" >/dev/null; then
        run rm -f "${dest}"
        removed=$((removed + 1))
      fi
    fi
  done
}

sync_private_rules() {
  local src_dir="${dir}/rules" dest_dir="${claude_dir}/rules"
  local src name stem dest target tmp old_name

  if [[ -d ${src_dir} ]]; then
    for src in "${src_dir}"/*.md; do
      [[ -f ${src} ]] || continue
      name=$(basename "${src}")
      [[ ${name} != "README.md" ]] || continue
      stem=${name%.md}
      dest="${dest_dir}/${name}"

      tmp=$(mktemp "${TMPDIR:-/tmp}/claude-rule.XXXXXX")
      if ! bash "${agent_render}" render-rule --agent claude --stem "${stem}" --host "${render_host}" --visibility private "${src}" >"${tmp}"; then
        warn "rules/${name}: 展開に失敗しました (${src})。前に配ったものがあれば残します。"
        rm -f "${tmp}"
        skipped=$((skipped + 1))
        ! was_deployed_rule "${name}" || cur_rules+=("${name}")
        continue
      fi
      # 条件ブロック展開後に空になったルールは配置しない
      if [[ ! -s ${tmp} ]]; then
        rm -f "${tmp}"
        continue
      fi

      if [[ -L ${dest} ]]; then
        target=$(readlink "${dest}")
        if is_ours "${target}"; then
          run rm -f "${dest}"
        else
          warn "rules/${name}: 別の symlink が既にあります (-> ${target})。飛ばします。"
          rm -f "${tmp}"
          skipped=$((skipped + 1))
          continue
        fi
      elif [[ -e ${dest} ]] && ! was_deployed_rule "${name}"; then
        if cmp -s "${tmp}" "${dest}" 2>/dev/null; then
          cur_rules+=("${name}")
        else
          warn "rules/${name}: 実体が既にあります。飛ばします。"
          skipped=$((skipped + 1))
        fi
        rm -f "${tmp}"
        continue
      fi

      cur_rules+=("${name}")
      if [[ -f ${dest} && ! -L ${dest} ]] && cmp -s "${tmp}" "${dest}"; then
        rm -f "${tmp}"
        continue
      fi
      if [[ ${dry_run} == 1 ]]; then
        printf '+ write %s\n' "${dest}"
        rm -f "${tmp}"
      else
        mkdir -p "${dest_dir}"
        mv -f "${tmp}" "${dest}"
      fi
      linked=$((linked + 1))
    done
  fi

  # 消えた・空になった管理対象ルールと旧自管理 symlink を掃除
  for old_name in ${prev_rules[@]+"${prev_rules[@]}"}; do
    if in_list "${old_name}" ${cur_rules[@]+"${cur_rules[@]}"}; then
      continue
    fi
    dest="${dest_dir}/${old_name}"
    if [[ -f ${dest} && ! -L ${dest} ]]; then
      run rm -f "${dest}"
      removed=$((removed + 1))
    fi
  done
  if [[ -d ${dest_dir} ]]; then
    for dest in "${dest_dir}"/*; do
      [[ -L ${dest} ]] || continue
      target=$(readlink "${dest}")
      if is_ours "${target}"; then
        run rm -f "${dest}"
        removed=$((removed + 1))
      fi
    done
  fi
}

link_kind() {
  local kind=$1
  local src_dir="${dir}/${kind}"
  local dest_dir="${claude_dir}/${kind}"
  local src name dest target real

  [[ -d ${src_dir} ]] || return 0
  for src in "${src_dir}"/*; do
    [[ -e ${src} ]] || continue
    name=$(basename "${src}")
    [[ ${name} != "README.md" ]] || continue
    dest="${dest_dir}/${name}"

    if [[ -L ${dest} ]]; then
      target=$(readlink "${dest}")
      if [[ ${target} == "${src}" ]]; then
        continue
      fi
      if is_ours "${target}"; then
        run ln -sfn "${src}" "${dest}"
        linked=$((linked + 1))
        continue
      fi
      real=$(readlink -f "${dest}" 2>/dev/null || true)
      if [[ ${real} == /nix/store/* ]]; then
        warn "${kind}/${name}: Nix 管理のものと名前が衝突しています。飛ばします。" \
          "nix/files/claude/${kind}/${name} と、どちらか一方へ寄せてください。"
      else
        warn "${kind}/${name}: 別の symlink が既にあります (-> ${target})。飛ばします。"
      fi
      skipped=$((skipped + 1))
      continue
    fi

    if [[ -e ${dest} ]]; then
      warn "${kind}/${name}: 実体が既にあります。飛ばします。"
      skipped=$((skipped + 1))
      continue
    fi

    if [[ ! -d ${dest_dir} ]]; then
      run mkdir -p "${dest_dir}"
    fi
    run ln -s "${src}" "${dest}"
    linked=$((linked + 1))
  done
}

prune_kind() {
  local kind=$1
  local dest_dir="${claude_dir}/${kind}"
  local dest target

  [[ -d ${dest_dir} ]] || return 0
  for dest in "${dest_dir}"/*; do
    [[ -L ${dest} ]] || continue
    target=$(readlink "${dest}")
    is_ours "${target}" || continue
    if [[ ${target} == "${dir}/"* && -e ${target} ]]; then
      continue
    fi
    run rm -f "${dest}"
    removed=$((removed + 1))
  done
}

##########
# 状態   #
##########

show_status() {
  local kind dest_dir dest target found item

  printf '==> クローン\n'
  note "${dir}"
  if [[ -d ${dir}/.git ]]; then
    note "$(git -C "${dir}" log -1 --format='%h %s' 2>/dev/null || echo '(コミットなし)')"
  else
    note "(未取得)"
  fi

  printf '==> ~/.claude/skills\n'
  found=0
  for item in ${prev_priv_skills[@]+"${prev_priv_skills[@]}"} ${prev_base_skills[@]+"${prev_base_skills[@]}"}; do
    found=1
    if [[ -d ${claude_dir}/skills/${item} ]]; then
      note "${item}"
    else
      note "${item}  (欠落)"
    fi
  done
  if [[ -d ${claude_dir}/skills ]]; then
    for dest in "${claude_dir}/skills"/*; do
      [[ -L ${dest} ]] || continue
      target=$(readlink "${dest}")
      if is_ours "${target}"; then
        found=1
        if [[ -e ${target} ]]; then
          note "$(basename "${dest}")  (plugin symlink)"
        else
          note "$(basename "${dest}")  (リンク切れ)"
        fi
      fi
    done
  fi
  if [[ ${found} == 0 ]]; then
    note "(このスクリプトが配置したものは無し)"
  fi

  printf '==> ~/.claude/rules\n'
  if ((${#prev_rules[@]} == 0)); then
    note "(このスクリプトが配置したものは無し)"
  else
    for item in "${prev_rules[@]}"; do
      if [[ -f ${claude_dir}/rules/${item} ]]; then
        note "${item}"
      else
        note "${item}  (欠落)"
      fi
    done
  fi

  for kind in "${symlink_kinds[@]}"; do
    printf '==> ~/.claude/%s\n' "${kind}"
    dest_dir="${claude_dir}/${kind}"
    found=0
    if [[ -d ${dest_dir} ]]; then
      for dest in "${dest_dir}"/*; do
        [[ -L ${dest} ]] || continue
        target=$(readlink "${dest}")
        is_ours "${target}" || continue
        found=1
        if [[ -e ${target} ]]; then
          note "$(basename "${dest}")"
        else
          note "$(basename "${dest}")  (リンク切れ)"
        fi
      done
    fi
    if [[ ${found} == 0 ]]; then
      note "(このスクリプトが張ったものは無し)"
    fi
  done
}

##########
# main   #
##########

if [[ ${status_only} == 1 ]]; then
  show_status
  exit 0
fi

# --fetch-only: clone があれば取得して fast-forward するだけで終わる (clone は作らない。取れない理由は ensure_clone が警告する)
if [[ ${fetch_only} == 1 ]]; then
  echo "==> クローン (${dir})"
  if [[ ! -e ${dir} ]]; then
    note "clone が無いので何もしません (このホストでは private な skill を使わない。使うなら --fetch-only なしで流すと clone する)。"
    exit 0
  fi
  if [[ ${have_git} == 0 ]]; then
    warn "git が見つかりません。取得を飛ばします。" \
      "先に home-manager switch を実行してください。"
    exit 0
  fi
  ensure_clone
  if [[ ${dry_run} == 0 && ${warn_count} == 0 ]]; then
    note "clone を最新にしました (配るのは --fetch-only なしで流したとき。setup では --update の手順 bootstrap-claude-skills)。"
  fi
  exit 0
fi

# group.json で claude = false のホストでは、クローン取得と agent-skills-private-dir の書き出しだけを行い、
# ~/.claude/ への展開はスキップする (agy / codex のみ有効なホストで ~/.claude/ を作らないため)
claude_enabled=1
if [[ -r ${group_file} ]]; then
  group_text=$(<"${group_file}") || group_text=""
  if [[ ${group_text} == *'"claude":false'* ]]; then
    claude_enabled=0
  fi
fi

if [[ ${claude_enabled} == 1 && ! -f ${agent_render} ]]; then
  die "agent-render.sh が見つかりません: ${agent_render}"
fi

# skill と rule の <!-- @host: … --> を出し分けるホストの値 (home-manager が書いた状態のファイルを
# agent-render.sh host-features が読む。読めなければ onePassword だけ on)
render_host=$(bash "${agent_render}" host-features 2>/dev/null || echo onePassword)

write_clone_state() {
  local old
  if [[ ${dry_run} == 1 ]]; then
    printf '+ write %s (%s)\n' "${state_file_new}" "${dir}"
    for old in "${state_file_old}" "${state_file_agy}" "${state_file_codex}"; do
      if [[ -e ${old} || -L ${old} ]]; then
        printf '+ rm -f %s\n' "${old}"
      fi
    done
    return 0
  fi
  mkdir -p "${state_dir}"
  printf '%s\n' "${dir}" >"${state_file_new}"
  for old in "${state_file_old}" "${state_file_agy}" "${state_file_codex}"; do
    if [[ -e ${old} || -L ${old} ]]; then
      rm -f -- "${old}"
    fi
  done
}

echo "==> クローン (${dir})"
if [[ ${have_git} == 0 ]]; then
  warn "git が見つかりません。取得を飛ばします。" \
    "先に home-manager switch を実行してください。"
  unreachable=1
else
  ensure_clone
fi

if [[ ${unreachable} == 0 ]]; then
  write_clone_state
  if [[ ${claude_enabled} == 1 ]]; then
    echo "==> ~/.claude/ へ配置"
    sync_private_skills
    sync_base_skills
    prune_skills
    sync_private_rules
    for kind in "${symlink_kinds[@]}"; do
      link_kind "${kind}"
      prune_kind "${kind}"
    done
    write_skills_deployed
    write_rules_deployed
    note "追加/更新 ${linked} / 削除 ${removed} / 飛ばした ${skipped}"
  else
    echo "==> ~/.claude/ への配置は飛ばします (claude = false)"
  fi
elif [[ ${claude_enabled} == 1 && (${#base_names[@]} -gt 0 || ${#prev_base_skills[@]} -gt 0) ]]; then
  echo "==> ~/.claude/skills/ へ公開の土台の skill を配置 (private repo を取れていない)"
  cur_priv_skills=(${prev_priv_skills[@]+"${prev_priv_skills[@]}"})
  sync_base_skills
  prune_skills
  write_skills_deployed
  note "追加/更新 ${linked} / 削除 ${removed} / 飛ばした ${skipped}"
fi

echo
if [[ ${unreachable} == 1 ]]; then
  warn "agent-skills-private / claude-skills を取得できていません。private な skill 無しで続けます。" \
    "公開している skill / agent / command は Nix が配置するので、そちらは使えます。" \
    "このリポジトリを使わないマシンなら、これで問題ありません。" \
    "鍵やネットワークを整えたら、この手順だけ実行し直せばよい:" \
    "  $0"
  exit 0
fi

echo "完了しました。Claude Code を再起動すると読み込まれます。"
note "いま配置されているもの: $0 --status"
if [[ ${stale} == 1 ]]; then
  echo
  warn "agent-skills-private / claude-skills を更新できていません (上の !! を参照)。手元のクローンのままです。"
fi
if [[ ${skipped} -gt 0 ]]; then
  echo
  warn "飛ばしたものがあります (上の !! を参照)。名前の衝突を解消してから再実行してください。"
fi
