#!/usr/bin/env bash
# shellcheck shell=bash
#
# Antigravity (agy) の ~/.gemini/config/skills/ と rules/ を同期する。
#
# tool: agy (dotfiles.agy.enable)
# order: 55
#
# ^ setup.sh が読む道具の名前と実行順。bootstrap-claude-skills.sh (既定の 50) の直後に走り、
#   取得済みの pollenjp/agent-skills-private (旧 pollenjp/claude-skills) から agy 向けにビルド展開した
#   skills 実体と Antigravity 向け rules を配置する。
#   dotfiles.agy.enable が off のホストでは setup.sh がこの手順を飛ばす。
#
# 話題ごとの skill (metadata の pjp-pack) は、その pack の入口 (pjp-pack-<pack>) を配るなら、印 (disable-model-invocation: true) を足して
# agy の一覧から外す (agent-render.sh build-skill の --entries)。agy は一覧に載せる名前・場所・説明に上限があり、超えると大きい skill から
# 説明が落ちるため。最後に一覧の大きさを見て、上限に近ければ知らせる (setup の --update では、この後に agent-skills の skill を配る
# bootstrap-agent-skills.sh も、配った後に見る)。
#
# 冪等。private repo が手元に無いマシン (未取得・アクセス権なし) でもエラーにせず警告を出して
# exit 0 する。macOS の /bin/bash (3.2) でも動くよう、連想配列・mapfile・名前参照は使わない。

set -eu -o pipefail

script_dir=$(
  cd -- "$(dirname -- "$0")" &>/dev/null
  pwd -P
)
agent_render="${AGENT_RENDER_SH:-${script_dir}/agent-render.sh}"

repo_path_new="github.com/pollenjp/agent-skills-private"
repo_path_old="github.com/pollenjp/claude-skills"
gemini_dir="${HOME}/.gemini"
skills_dest_dir="${gemini_dir}/config/skills"
rules_dest_dir="${gemini_dir}/config/rules"
state_dir="${HOME}/.local/state/dotfiles"
skills_state_file="${state_dir}/agy-skills.json"
base_file="${state_dir}/agy-base-skills.tsv"
skills_deployed_file="${state_dir}/agy-skills.deployed.json"
rules_deployed_file="${state_dir}/agy-rules.deployed.json"
agy_dir_state_file="${state_dir}/agy-skills-dir"
codex_dir_state_file="${state_dir}/codex-skills-dir"
new_dir_state_file="${state_dir}/agent-skills-private-dir"
old_dir_state_file="${state_dir}/claude-skills-dir"
group_file="${state_dir}/group.json"
store_dir="${NIX_STORE_DIR:-/nix/store}"

dir_arg=""
dry_run=0
status_only=0

usage() {
  cat <<'EOS'
Antigravity (agy) の ~/.gemini/config/skills/ と rules/ を同期する。

使い方:
  bootstrap-agy-skills.sh              skills の展開配置と rules の変換を行う
  bootstrap-agy-skills.sh --status     いま配置されている skills / rules を見る
  bootstrap-agy-skills.sh --dir <path> agent-skills-private (旧 claude-skills) の場所を指定する
  bootstrap-agy-skills.sh --dry-run    変更せず、実行する内容を表示するだけ
  bootstrap-agy-skills.sh -h, --help   これ

private repo の探し方 (上から順に):
  1. --dir
  2. $AGENT_SKILLS_PRIVATE_DIR
  3. $CLAUDE_SKILLS_DIR
  4. ~/.local/state/dotfiles/agent-skills-private-dir
  5. ~/.local/state/dotfiles/claude-skills-dir
  6. $(ghq root)/github.com/pollenjp/agent-skills-private (または ~/ghq/...)
  7. $(ghq root)/github.com/pollenjp/claude-skills (または ~/ghq/...)
EOS
}

note() {
  printf '  %s\n' "$*"
}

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

while [[ $# -gt 0 ]]; do
  case $1 in
    --status) status_only=1 ;;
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

if ! command -v jq &>/dev/null; then
  die "jq が見つかりません。先に home-manager switch を実行してください。"
fi

private_enabled=1
if [[ -z ${dir_arg} && -z ${AGENT_SKILLS_PRIVATE_DIR:-} && -z ${CLAUDE_SKILLS_DIR:-} && -r ${group_file} ]]; then
  if jq -e '(.tools.privateSkills // .tools.claudePrivateSkills) == false' "${group_file}" >/dev/null 2>&1; then
    private_enabled=0
  fi
fi

ghq_base() {
  local root
  if root=$(ghq root 2>/dev/null) && [[ -n ${root} ]]; then
    printf '%s' "${root%/}"
  else
    printf '%s/ghq' "${HOME}"
  fi
}

resolve_dir() {
  local base saved cand
  if [[ -n ${dir_arg} ]]; then
    printf '%s' "${dir_arg}"
    return 0
  fi
  if [[ -n ${AGENT_SKILLS_PRIVATE_DIR:-} ]]; then
    printf '%s' "${AGENT_SKILLS_PRIVATE_DIR}"
    return 0
  fi
  if [[ -n ${CLAUDE_SKILLS_DIR:-} ]]; then
    printf '%s' "${CLAUDE_SKILLS_DIR}"
    return 0
  fi
  for saved in "${new_dir_state_file}" "${old_dir_state_file}"; do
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

prev_dirs=()
for _sf in "${new_dir_state_file}" "${agy_dir_state_file}" "${old_dir_state_file}"; do
  if [[ -r ${_sf} ]]; then
    _pd=$(head -n 1 "${_sf}")
    _pd=${_pd%/}
    if [[ -n ${_pd} && ${_pd} != "${dir}" ]]; then
      prev_dirs+=("${_pd}")
    fi
  fi
done

is_ours() {
  local target=$1 pd
  if [[ -n ${dir} && ${target} == "${dir}/"* ]]; then
    return 0
  fi
  for pd in ${prev_dirs[@]+"${prev_dirs[@]}"}; do
    if [[ ${target} == "${pd}/"* ]]; then
      return 0
    fi
  done
  return 1
}

is_base_target() {
  [[ $1 == "${store_dir}"/????????????????????????????????-"$2" ]]
}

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

read_json_array() {
  local file=$1 key=$2
  [[ -r ${file} ]] || return 0
  jq -r --arg k "${key}" '.[$k] // [] | .[] | select(type == "string")' "${file}" 2>/dev/null || true
}

disabled_skills=()
if [[ -r ${skills_state_file} ]]; then
  while IFS= read -r item; do
    [[ -n ${item} ]] && disabled_skills+=("${item}")
  done < <(read_json_array "${skills_state_file}" disabledSkills)
else
  disabled_skills=("pjp-t3-hub")
fi

is_disabled() {
  in_list "$1" ${disabled_skills[@]+"${disabled_skills[@]}"}
}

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

write_skills_deployed() {
  local priv_json base_json
  [[ ${dry_run} == 0 ]] || return 0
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

# 入口 (pjp-pack-<pack>) を agy に配る pack の名前 (空白区切り)。配る元と、home-manager が置いた入口から決める
entry_packs=""

add_entry() { # <skill の名前> <その dir>
  local targets
  [[ -f $2/SKILL.md ]] || return 0
  if is_disabled "$1"; then
    return 0
  fi
  targets=$(bash "${agent_render}" targets "$2/SKILL.md" 2>/dev/null) || return 0
  if [[ " ${targets} " == *" agy "* ]]; then
    entry_packs+=" ${1#pjp-pack-}"
  fi
}

find_entries() { # <private の clone を配るか (1 か 0)>
  local path name
  if [[ $1 == 1 ]]; then
    for path in "${dir}"/skills/pjp-pack-*; do
      add_entry "$(basename "${path}")" "${path}"
    done
  fi
  for name in ${base_names[@]+"${base_names[@]}"}; do
    [[ ${name} != pjp-pack-* ]] || add_entry "${name}" "$(base_path_of "${name}")"
  done
  for path in "${skills_dest_dir}"/pjp-pack-*; do
    ! dest_is_nix_managed "${path}" || add_entry "$(basename "${path}")" "${path}"
  done
}

linked=0
skipped=0
removed=0
rules_written=0
rules_removed=0
rules_skipped=0
cur_priv_skills=()
cur_base_skills=()

deploy_skill_one() {
  local src=$1 name=$2 kind_tag=$3 clone_ok=$4
  local dest="${skills_dest_dir}/${name}" target targets_str vis=private
  # 公開の土台の skill は public で展開する (@private を畳む。Nix・Windows の runner が土台を配るときと同じ)
  [[ ${kind_tag} != base ]] || vis=public

  [[ -f ${src}/SKILL.md ]] || return 0
  if is_disabled "${name}"; then
    return 0
  fi
  if ! targets_str=$(bash "${agent_render}" targets "${src}/SKILL.md" 2>/dev/null); then
    warn "skills/${name}: metadata.pjp-targets を読めません。前に配ったものがあれば残します (${src}/SKILL.md)。"
    skipped=$((skipped + 1))
    keep_deployed "${name}" "${kind_tag}"
    return 0
  fi
  if [[ " ${targets_str} " != *" agy "* ]]; then
    return 0
  fi

  if [[ -L ${dest} ]]; then
    target=$(readlink "${dest}")
    if [[ ${kind_tag} == base && ${clone_ok} == 0 && ${private_enabled} == 1 ]] && is_ours "${target}"; then
      return 0
    fi
    if is_ours "${target}" || is_base_target "${target}" "${name}"; then
      # 移行時: リンク先の中身は一切触らずリンク自体だけを外す
      run rm -f "${dest}"
    elif dest_is_nix_managed "${dest}"; then
      warn "skills/${name}: Nix 管理の skill と名前が衝突しています。飛ばします。"
      skipped=$((skipped + 1))
      return 0
    else
      warn "skills/${name}: 別の symlink が既にあります (-> ${target})。飛ばします。"
      skipped=$((skipped + 1))
      return 0
    fi
  elif [[ -e ${dest} ]]; then
    if dest_is_nix_managed "${dest}"; then
      warn "skills/${name}: Nix 管理の skill と名前が衝突しています。飛ばします。"
      skipped=$((skipped + 1))
      return 0
    fi
    # SKILL.md の無い dir は、入口の中の、一覧に戻すための写しだけがあるもの (入口より先に配った・入口だけが消えた)
    if ! was_deployed_skill "${name}" && [[ ! -d ${dest} || -e ${dest}/SKILL.md ]]; then
      warn "skills/${name}: 実体が既にあります。飛ばします。"
      skipped=$((skipped + 1))
      return 0
    fi
  fi

  if [[ ! -d ${skills_dest_dir} ]]; then
    run mkdir -p "${skills_dest_dir}"
  fi
  if [[ ${dry_run} == 1 ]]; then
    printf '+ bash %s build-skill --agent agy --src %s --dest %s --host %q --visibility %s --entries %q\n' "${agent_render}" "${src}" "${dest}" "${render_host}" "${vis}" "${entry_packs}"
  else
    if ! bash "${agent_render}" build-skill --agent agy --src "${src}" --dest "${dest}" --host "${render_host}" --visibility "${vis}" --entries "${entry_packs}"; then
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
    deploy_skill_one "${src}" "${name}" priv 1
  done
}

sync_base_skills() {
  local clone_ok=$1 name path
  [[ ${#base_names[@]} -gt 0 ]] || return 0
  while IFS= read -r name; do
    [[ -n ${name} ]] || continue
    path=$(base_path_of "${name}")
    if [[ ${clone_ok} == 1 && -e ${dir}/skills/${name} ]]; then
      continue
    fi
    deploy_skill_one "${path}" "${name}" base "${clone_ok}"
  done < <(printf '%s\n' ${base_names[@]+"${base_names[@]}"} | LC_ALL=C sort)
}

# 配った skill と、入口の中の、一覧に戻すための写しを消す
remove_deployed() { # <skill の名前>
  local copy
  for copy in "${skills_dest_dir}/$1" "${skills_dest_dir}"/pjp-pack-*/.agents/skills/"$1"; do
    if [[ -d ${copy} && ! -L ${copy} ]]; then
      run rm -rf "${copy}"
    fi
  done
}

prune_skills() {
  local prune_priv=$1 name dest target
  [[ -d ${skills_dest_dir} ]] || return 0

  if [[ ${prune_priv} == 1 ]]; then
    for name in ${prev_priv_skills[@]+"${prev_priv_skills[@]}"}; do
      if in_list "${name}" ${cur_priv_skills[@]+"${cur_priv_skills[@]}"} \
        || in_list "${name}" ${cur_base_skills[@]+"${cur_base_skills[@]}"}; then
        continue
      fi
      if [[ -d ${skills_dest_dir}/${name} && ! -L ${skills_dest_dir}/${name} ]]; then
        remove_deployed "${name}"
        removed=$((removed + 1))
      fi
    done
  fi

  for name in ${prev_base_skills[@]+"${prev_base_skills[@]}"}; do
    if in_list "${name}" ${cur_priv_skills[@]+"${cur_priv_skills[@]}"} \
      || in_list "${name}" ${cur_base_skills[@]+"${cur_base_skills[@]}"}; then
      continue
    fi
    if [[ -d ${skills_dest_dir}/${name} && ! -L ${skills_dest_dir}/${name} ]]; then
      remove_deployed "${name}"
      removed=$((removed + 1))
    fi
  done

  # 以前張った自管理 symlink や disabled skill の symlink を安全に外す
  for dest in "${skills_dest_dir}"/*; do
    [[ -L ${dest} ]] || continue
    name=$(basename "${dest}")
    target=$(readlink "${dest}")
    if is_disabled "${name}" && { is_ours "${target}" || is_base_target "${target}" "${name}"; }; then
      run rm -f "${dest}"
      removed=$((removed + 1))
      continue
    fi
    if [[ ${prune_priv} == 1 ]] && is_ours "${target}"; then
      run rm -f "${dest}"
      removed=$((removed + 1))
    elif is_base_target "${target}" "${name}"; then
      run rm -f "${dest}"
      removed=$((removed + 1))
    fi
  done
}

sync_private_rules() {
  local src_dir="${dir}/rules"
  local src name stem dest tmp new_files=() old_name deployed_json

  if [[ -d ${src_dir} ]]; then
    for src in "${src_dir}"/*.md; do
      [[ -f ${src} ]] || continue
      name=$(basename "${src}")
      [[ ${name} != "README.md" ]] || continue
      stem=${name%.md}
      dest="${rules_dest_dir}/${name}"

      tmp=$(mktemp "${TMPDIR:-/tmp}/agy-rule.XXXXXX")
      if ! bash "${agent_render}" render-rule --agent agy --stem "${stem}" --host "${render_host}" --visibility private "${src}" >"${tmp}"; then
        warn "rules/${name}: 変換に失敗しました (${src})。前に配ったものがあれば残します。"
        rm -f "${tmp}"
        rules_skipped=$((rules_skipped + 1))
        ! was_deployed_rule "${name}" || new_files+=("${name}")
        continue
      fi
      if [[ ! -s ${tmp} ]]; then
        rm -f "${tmp}"
        continue
      fi

      if [[ -e ${dest} ]] && ! was_deployed_rule "${name}"; then
        if cmp -s "${tmp}" "${dest}" 2>/dev/null; then
          new_files+=("${name}")
        else
          warn "rules/${name}: 管理外のファイルが既にあります。上書きせず飛ばします。"
          rules_skipped=$((rules_skipped + 1))
        fi
        rm -f "${tmp}"
        continue
      fi

      new_files+=("${name}")
      if [[ -f ${dest} && ! -L ${dest} ]] && cmp -s "${tmp}" "${dest}"; then
        rm -f "${tmp}"
        continue
      fi

      if [[ ${dry_run} == 1 ]]; then
        printf '+ write %s\n' "${dest}"
        rm -f "${tmp}"
      else
        mkdir -p "${rules_dest_dir}"
        mv -f "${tmp}" "${dest}"
      fi
      rules_written=$((rules_written + 1))
    done
  fi

  for old_name in ${prev_rules[@]+"${prev_rules[@]}"}; do
    if ! in_list "${old_name}" ${new_files[@]+"${new_files[@]}"} && [[ -f ${rules_dest_dir}/${old_name} ]]; then
      run rm -f "${rules_dest_dir}/${old_name}"
      rules_removed=$((rules_removed + 1))
    fi
  done

  if [[ ${dry_run} == 0 ]]; then
    mkdir -p "${state_dir}"
    if ((${#new_files[@]} == 0)); then
      deployed_json='{"version":1,"files":[]}'
    else
      deployed_json=$(printf '%s\n' "${new_files[@]}" | LC_ALL=C sort -u | jq -R . | jq -s '{version: 1, files: .}')
    fi
    printf '%s\n' "${deployed_json}" >"${rules_deployed_file}"
  fi
}

prune_all_private_rules() {
  local old_name
  for old_name in ${prev_rules[@]+"${prev_rules[@]}"}; do
    if [[ -f ${rules_dest_dir}/${old_name} ]]; then
      run rm -f "${rules_dest_dir}/${old_name}"
      rules_removed=$((rules_removed + 1))
    fi
  done
  if [[ ${dry_run} == 0 && -f ${rules_deployed_file} ]]; then
    mkdir -p "${state_dir}"
    printf '{"version":1,"files":[]}\n' >"${rules_deployed_file}"
  fi
}

# agy の一覧の大きさを見て、上限に近ければ知らせる (見られなくても止めない)
check_list_size() {
  local size
  [[ ${dry_run} == 0 && -d ${skills_dest_dir} ]] || return 0
  size=$(bash "${agent_render}" agy-list "${skills_dest_dir}" 2>/dev/null) || return 0
  note "${size%%$'\n'*}"
  if [[ ${size} == *$'\n'* ]]; then
    warn "${size#*$'\n'}"
  fi
}

show_status() {
  local item r found=0
  printf '==> agent-skills-private / claude-skills\n'
  note "${dir}"
  if [[ -d ${dir} ]]; then
    note "(存在します)"
  else
    note "(未取得)"
  fi

  printf '==> ~/.gemini/config/skills\n'
  for item in ${prev_priv_skills[@]+"${prev_priv_skills[@]}"} ${prev_base_skills[@]+"${prev_base_skills[@]}"}; do
    found=1
    if [[ -d ${skills_dest_dir}/${item} ]]; then
      note "${item}"
    else
      note "${item}  (欠落)"
    fi
  done
  if ((found == 0)); then
    note "(このスクリプトが配置したものは無し)"
  fi

  printf '==> ~/.gemini/config/rules\n'
  if ((${#prev_rules[@]} == 0)); then
    note "(このスクリプトが配置したものは無し)"
  else
    for r in "${prev_rules[@]}"; do
      if [[ -f ${rules_dest_dir}/${r} ]]; then
        note "${r}"
      else
        note "${r}  (欠落)"
      fi
    done
  fi
}

if [[ ${status_only} == 1 ]]; then
  show_status
  exit 0
fi

if [[ ! -f ${agent_render} ]]; then
  die "agent-render.sh が見つかりません: ${agent_render}"
fi

# skill と rule の <!-- @host: … --> を出し分けるホストの値 (home-manager が書いた状態のファイルを
# agent-render.sh host-features が読む。読めなければ onePassword だけ on)
render_host=$(bash "${agent_render}" host-features 2>/dev/null || echo onePassword)

if [[ ${private_enabled} == 0 ]]; then
  echo "==> private skills/rules は無効 (privateSkills = false)"
  find_entries 0
  sync_base_skills 0
  prune_skills 1
  prune_all_private_rules
  write_skills_deployed
  note "skills: 追加/更新 ${linked} / 削除 ${removed} / 飛ばした ${skipped}"
  note "rules: 書き込み ${rules_written} / 削除 ${rules_removed} / 飛ばした ${rules_skipped}"
elif [[ -d ${dir} ]]; then
  echo "==> ~/.gemini/config/ へ skills と rules を同期 (${dir})"
  find_entries 1
  sync_private_skills
  sync_base_skills 1
  prune_skills 1
  sync_private_rules
  write_skills_deployed
  note "skills: 追加/更新 ${linked} / 削除 ${removed} / 飛ばした ${skipped}"
  note "rules: 書き込み ${rules_written} / 削除 ${rules_removed} / 飛ばした ${rules_skipped}"
  if [[ ${dry_run} == 0 ]]; then
    mkdir -p "${state_dir}"
    printf '%s\n' "${dir}" >"${new_dir_state_file}"
    for _old in "${old_dir_state_file}" "${agy_dir_state_file}" "${codex_dir_state_file}"; do
      [[ -e ${_old} || -L ${_old} ]] && rm -f -- "${_old}"
    done
  fi
else
  warn "agent-skills-private / claude-skills が見つかりません (${dir})。private な skills / rules は同期せず続けます。" \
    "公開 skill は Nix が配置します。private repo を取得したあとに再実行してください。"
  cur_priv_skills=(${prev_priv_skills[@]+"${prev_priv_skills[@]}"})
  find_entries 0
  sync_base_skills 0
  prune_skills 0
  write_skills_deployed
  note "skills (土台): 追加/更新 ${linked} / 削除 ${removed} / 飛ばした ${skipped}"
fi

check_list_size

if ((skipped > 0 || rules_skipped > 0)); then
  warn "衝突のため飛ばした項目があります (上の !! を参照)。"
fi
