#!/usr/bin/env bash
# shellcheck shell=bash
#
# Antigravity (agy) の ~/.gemini/config/skills/ と rules/ を同期する。
#
# tool: agy (dotfiles.agy.enable)
# order: 55
#
# ^ setup.sh が読む道具の名前と実行順。bootstrap-claude-skills.sh (既定の 50) の直後に走り、
#   取得済みの pollenjp/claude-skills から skills の symlink と Antigravity 向け rules の変換を行う。
#   dotfiles.agy.enable が off のホストでは setup.sh がこの手順を飛ばす。
#
# ## 何をするか
#
#   1. ~/.local/state/dotfiles/agy-skills.json から無効 skill 一覧 (disabledSkills) を読み、
#      以前このスクリプトが張ったリンクがあれば掃除する
#   2. claudePrivateSkills が on (または --dir / CLAUDE_SKILLS_DIR 指定) のとき:
#      - claude-skills/skills/* のうち README.md と無効 skill を除いたものを
#        ~/.gemini/config/skills/<名前> へ symlink し、消えたもの・無効化されたものを掃除する
#      - claude-skills/rules/*.md (README.md を除く) を Antigravity 形式の frontmatter
#        (paths: あり -> trigger: glob + クォート付き globs: + description:、
#         paths: なし -> trigger: always_on + description:) へ変換して
#        ~/.gemini/config/rules/<名前>.md へ配置し、上流から消えた管理対象ルールを掃除する
#   3. 公開の土台の skill (~/.local/state/dotfiles/agy-base-skills.tsv) のうち、無効 skill でも
#      claude-skills 側にも無いものを ~/.gemini/config/skills/ へ張る
#
# 冪等。claude-skills が手元に無いマシン (未取得・アクセス権なし) でもエラーにせず警告を出して
# exit 0 する。macOS の /bin/bash (3.2) でも動くよう、連想配列・mapfile・名前参照は使わない。

set -eu -o pipefail

repo_path="github.com/pollenjp/claude-skills"
gemini_dir="${HOME}/.gemini"
skills_dest_dir="${gemini_dir}/config/skills"
rules_dest_dir="${gemini_dir}/config/rules"
state_dir="${HOME}/.local/state/dotfiles"
skills_state_file="${state_dir}/agy-skills.json"
base_file="${state_dir}/agy-base-skills.tsv"
rules_deployed_file="${state_dir}/agy-rules.deployed.json"
agy_dir_state_file="${state_dir}/agy-skills-dir"
claude_dir_state_file="${state_dir}/claude-skills-dir"
group_file="${state_dir}/group.json"
store_dir="${NIX_STORE_DIR:-/nix/store}"

dir_arg=""
dry_run=0
status_only=0

usage() {
  cat <<'EOS'
Antigravity (agy) の ~/.gemini/config/skills/ と rules/ を同期する。

使い方:
  bootstrap-agy-skills.sh              skills のリンクと rules の変換を行う
  bootstrap-agy-skills.sh --status     いま配置されている skills / rules を見る
  bootstrap-agy-skills.sh --dir <path> claude-skills の場所を指定する
  bootstrap-agy-skills.sh --dry-run    変更せず、実行する内容を表示するだけ
  bootstrap-agy-skills.sh -h, --help   これ

claude-skills の探し方 (上から順に):
  1. --dir
  2. $CLAUDE_SKILLS_DIR
  3. ~/.local/state/dotfiles/claude-skills-dir
  4. $(ghq root)/github.com/pollenjp/claude-skills
  5. ~/ghq/github.com/pollenjp/claude-skills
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

# private skill/rule を使うか。group.json で claudePrivateSkills が明示的に false なら off。
# ただし --dir か CLAUDE_SKILLS_DIR が明示されたときは on として扱う。
private_enabled=1
if [[ -z ${dir_arg} && -z ${CLAUDE_SKILLS_DIR:-} && -r ${group_file} ]]; then
  if jq -e '.tools.claudePrivateSkills == false' "${group_file}" >/dev/null 2>&1; then
    private_enabled=0
  fi
fi

resolve_dir() {
  local root saved
  if [[ -n ${dir_arg} ]]; then
    printf '%s' "${dir_arg}"
    return 0
  fi
  if [[ -n ${CLAUDE_SKILLS_DIR:-} ]]; then
    printf '%s' "${CLAUDE_SKILLS_DIR}"
    return 0
  fi
  if [[ -r ${claude_dir_state_file} ]]; then
    saved=$(head -n 1 "${claude_dir_state_file}")
    if [[ -n ${saved} ]]; then
      printf '%s' "${saved}"
      return 0
    fi
  fi
  if root=$(ghq root 2>/dev/null) && [[ -n ${root} ]]; then
    printf '%s/%s' "${root}" "${repo_path}"
    return 0
  fi
  printf '%s/ghq/%s' "${HOME}" "${repo_path}"
}

dir=$(resolve_dir)
dir=${dir%/}

prev_dir=""
if [[ -r ${agy_dir_state_file} ]]; then
  prev_dir=$(head -n 1 "${agy_dir_state_file}")
  prev_dir=${prev_dir%/}
fi

# このスクリプトが claude-skills から張った symlink かどうか
is_ours() {
  local target=$1
  if [[ -n ${dir} && ${target} == "${dir}/"* ]]; then
    return 0
  fi
  if [[ -n ${prev_dir} && ${prev_dir} != "${dir}" && ${target} == "${prev_dir}/"* ]]; then
    return 0
  fi
  return 1
}

# リンク先 $1 が、公開の土台の skill $2 の store パスの形 (<store>/<32 字>-<名前>) か
is_base_target() {
  [[ $1 == "${store_dir}"/????????????????????????????????-"$2" ]]
}

# 無効 skill 一覧 (既定で pjp-t3-hub は常に含める)
disabled_skills=()
if [[ -r ${skills_state_file} ]]; then
  while IFS= read -r item; do
    [[ -n ${item} ]] && disabled_skills+=("${item}")
  done < <(jq -r '.disabledSkills // [] | .[] | select(type == "string")' "${skills_state_file}" 2>/dev/null || true)
else
  disabled_skills=("pjp-t3-hub")
fi

is_disabled() {
  local needle=$1 s
  for s in ${disabled_skills[@]+"${disabled_skills[@]}"}; do
    if [[ ${s} == "${needle}" ]]; then
      return 0
    fi
  done
  return 1
}

# 公開の土台の skill の表 (名前と store パスを同じ添字の 2 配列で持つ)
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

# 前回このスクリプトが配置したルールファイル名の一覧
prev_rules=()
if [[ -r ${rules_deployed_file} ]]; then
  while IFS= read -r item; do
    [[ -n ${item} ]] && prev_rules+=("${item}")
  done < <(jq -r '.files // [] | .[] | select(type == "string")' "${rules_deployed_file}" 2>/dev/null || true)
fi

was_deployed_rule() {
  local needle=$1 r
  for r in ${prev_rules[@]+"${prev_rules[@]}"}; do
    if [[ ${r} == "${needle}" ]]; then
      return 0
    fi
  done
  return 1
}

# YAML の 1 値から前後の空白と外側のクォートを取り除く
unquote_yaml_scalar() {
  local s=$1
  s=${s#"${s%%[![:space:]]*}"}
  s=${s%"${s##*[![:space:]]}"}
  if [[ ${#s} -ge 2 && ${s:0:1} == '"' && ${s: -1} == '"' ]]; then
    s=${s:1:${#s}-2}
  elif [[ ${#s} -ge 2 && ${s:0:1} == "'" && ${s: -1} == "'" ]]; then
    s=${s:1:${#s}-2}
  fi
  printf '%s' "${s}"
}

# claude-skills/rules/<name>.md を Antigravity 形式 (trigger / globs / description) へ変換する
convert_rule() {
  local src=$1 stem=$2
  local has_fm=0 in_fm=0 in_paths=0 line_no=0
  local line trimmed val item desc="" existing_trigger="" existing_globs=""
  local paths=() body_lines=() first_heading=""
  local fm_closed=0

  while IFS= read -r line || [[ -n ${line} ]]; do
    # CRLF の CR を除去する
    line=${line%$'\r'}
    line_no=$((line_no + 1))

    if ((line_no == 1)) && [[ ${line} == "---" ]]; then
      has_fm=1
      in_fm=1
      continue
    fi

    if ((in_fm == 1)); then
      if [[ ${line} == "---" ]]; then
        in_fm=0
        in_paths=0
        fm_closed=1
        continue
      fi

      if ((in_paths == 1)); then
        if [[ ${line} =~ ^[[:space:]]*-[[:space:]]+(.*)$ ]]; then
          val=$(unquote_yaml_scalar "${BASH_REMATCH[1]}")
          [[ -n ${val} ]] && paths+=("${val}")
          continue
        elif [[ ${line} =~ ^[[:space:]]*$ ]]; then
          continue
        else
          in_paths=0
        fi
      fi

      if [[ ${line} =~ ^paths:[[:space:]]*(.*)$ ]]; then
        val=${BASH_REMATCH[1]}
        val=${val#"${val%%[![:space:]]*}"}
        val=${val%"${val##*[![:space:]]}"}
        if [[ -z ${val} ]]; then
          in_paths=1
        elif [[ ${val} == "["*"]" ]]; then
          # インライン配列: ["**/*.rs", "**/Cargo.toml"]
          val=${val#[}
          val=${val%]}
          local rest="${val}" part
          while [[ -n ${rest} ]]; do
            if [[ ${rest} == *","* ]]; then
              part=${rest%%,*}
              rest=${rest#*,}
            else
              part=${rest}
              rest=""
            fi
            item=$(unquote_yaml_scalar "${part}")
            [[ -n ${item} ]] && paths+=("${item}")
          done
        else
          item=$(unquote_yaml_scalar "${val}")
          [[ -n ${item} ]] && paths+=("${item}")
        fi
        continue
      fi

      if [[ ${line} =~ ^description:[[:space:]]*(.*)$ ]]; then
        desc=$(unquote_yaml_scalar "${BASH_REMATCH[1]}")
        continue
      fi

      if [[ ${line} =~ ^trigger:[[:space:]]*(.*)$ ]]; then
        existing_trigger=$(unquote_yaml_scalar "${BASH_REMATCH[1]}")
        continue
      fi

      if [[ ${line} =~ ^globs:[[:space:]]*(.*)$ ]]; then
        existing_globs=$(unquote_yaml_scalar "${BASH_REMATCH[1]}")
        continue
      fi
      continue
    fi

    body_lines+=("${line}")
    if [[ -z ${first_heading} && ${line} =~ ^#[[:space:]]+(.+)$ ]]; then
      trimmed=${BASH_REMATCH[1]}
      trimmed=${trimmed%"${trimmed##*[![:space:]]}"}
      first_heading=${trimmed}
    fi
  done <"${src}"

  # 先頭が --- だったが閉じ --- が無かった場合は frontmatter なし扱いとして元ファイル全文を本文にする
  if ((has_fm == 1 && fm_closed == 0)); then
    paths=()
    body_lines=()
    first_heading=""
    while IFS= read -r line || [[ -n ${line} ]]; do
      line=${line%$'\r'}
      body_lines+=("${line}")
      if [[ -z ${first_heading} && ${line} =~ ^#[[:space:]]+(.+)$ ]]; then
        trimmed=${BASH_REMATCH[1]}
        trimmed=${trimmed%"${trimmed##*[![:space:]]}"}
        first_heading=${trimmed}
      fi
    done <"${src}"
  fi

  if [[ -z ${desc} ]]; then
    if [[ -n ${first_heading} ]]; then
      desc=${first_heading}
    else
      desc=${stem}
    fi
  fi

  local desc_quoted globs_str="" globs_quoted i
  desc_quoted=$(jq -Rn --arg s "${desc}" '$s')

  printf -- '---\n'
  if ((${#paths[@]} > 0)); then
    for ((i = 0; i < ${#paths[@]}; i++)); do
      if ((i > 0)); then
        globs_str+=", "
      fi
      globs_str+="${paths[i]}"
    done
    globs_quoted=$(jq -Rn --arg s "${globs_str}" '$s')
    printf 'trigger: glob\n'
    printf 'globs: %s\n' "${globs_quoted}"
    printf 'description: %s\n' "${desc_quoted}"
  elif [[ -n ${existing_trigger} ]]; then
    printf 'trigger: %s\n' "${existing_trigger}"
    if [[ -n ${existing_globs} ]]; then
      globs_quoted=$(jq -Rn --arg s "${existing_globs}" '$s')
      printf 'globs: %s\n' "${globs_quoted}"
    fi
    printf 'description: %s\n' "${desc_quoted}"
  else
    printf 'trigger: always_on\n'
    printf 'description: %s\n' "${desc_quoted}"
  fi
  printf -- '---\n'

  for line in ${body_lines[@]+"${body_lines[@]}"}; do
    printf '%s\n' "${line}"
  done
}

linked=0
skipped=0
removed=0
rules_written=0
rules_removed=0
rules_skipped=0

# 無効 skill のうち、以前このスクリプトが張ったリンクがあれば外す
prune_disabled_skills() {
  local name dest target
  if [[ ! -d ${skills_dest_dir} ]]; then
    return 0
  fi
  for name in ${disabled_skills[@]+"${disabled_skills[@]}"}; do
    dest="${skills_dest_dir}/${name}"
    [[ -L ${dest} ]] || continue
    target=$(readlink "${dest}")
    if is_ours "${target}" || is_base_target "${target}" "${name}"; then
      run rm -f "${dest}"
      removed=$((removed + 1))
    fi
  done
}

# claude-skills/skills/* を ~/.gemini/config/skills/ へ symlink する
link_private_skills() {
  local src_dir="${dir}/skills"
  local src name dest target real

  if [[ ! -d ${src_dir} ]]; then
    return 0
  fi

  for src in "${src_dir}"/*; do
    [[ -e ${src} ]] || continue
    name=$(basename "${src}")
    if [[ ${name} == "README.md" ]] || is_disabled "${name}"; then
      continue
    fi
    dest="${skills_dest_dir}/${name}"

    if [[ -L ${dest} ]]; then
      target=$(readlink "${dest}")
      if [[ ${target} == "${src}" ]]; then
        continue
      fi
      if is_ours "${target}" || is_base_target "${target}" "${name}"; then
        run ln -sfn "${src}" "${dest}"
        linked=$((linked + 1))
        continue
      fi
      real=$(readlink -f "${dest}" 2>/dev/null || true)
      if [[ ${real} == /nix/store/* ]]; then
        warn "skills/${name}: Nix 管理の skill と名前が衝突しています。飛ばします。"
      else
        warn "skills/${name}: 別の symlink が既にあります (-> ${target})。飛ばします。"
      fi
      skipped=$((skipped + 1))
      continue
    fi

    if [[ -e ${dest} ]]; then
      warn "skills/${name}: 実体が既にあります。飛ばします。"
      skipped=$((skipped + 1))
      continue
    fi

    if [[ ! -d ${skills_dest_dir} ]]; then
      run mkdir -p "${skills_dest_dir}"
    fi
    run ln -s "${src}" "${dest}"
    linked=$((linked + 1))
  done
}

# claude-skills 由来の symlink で、消えた・無効化された・private 無効になったものを外す
prune_private_skills() {
  local remove_all=$1
  local dest target name

  if [[ ! -d ${skills_dest_dir} ]]; then
    return 0
  fi

  for dest in "${skills_dest_dir}"/*; do
    [[ -L ${dest} ]] || continue
    target=$(readlink "${dest}")
    if ! is_ours "${target}"; then
      continue
    fi
    name=$(basename "${dest}")
    if [[ ${remove_all} == 0 && ${target} == "${dir}/"* && -e ${target} ]] && ! is_disabled "${name}"; then
      continue
    fi
    run rm -f "${dest}"
    removed=$((removed + 1))
  done
}

# claude-skills/rules/*.md を Antigravity 形式へ変換して ~/.gemini/config/rules/ へ配置する
sync_private_rules() {
  local src_dir="${dir}/rules"
  local src name stem dest tmp new_files=() old_name keep_it cur
  local deployed_json

  if [[ -d ${src_dir} ]]; then
    for src in "${src_dir}"/*.md; do
      [[ -f ${src} ]] || continue
      name=$(basename "${src}")
      if [[ ${name} == "README.md" ]]; then
        continue
      fi
      stem=${name%.md}
      dest="${rules_dest_dir}/${name}"

      tmp=$(mktemp "${TMPDIR:-/tmp}/agy-rule.XXXXXX")
      convert_rule "${src}" "${stem}" >"${tmp}"

      if [[ -e ${dest} ]] && ! was_deployed_rule "${name}"; then
        # 前回の管理記録に無い既存ファイルはユーザー定義とみなし上書きしない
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
      if [[ -f ${dest} ]] && cmp -s "${tmp}" "${dest}"; then
        rm -f "${tmp}"
        continue
      fi

      if [[ ${dry_run} == 1 ]]; then
        printf '+ write %s\n' "${dest}"
        rm -f "${tmp}"
      else
        mkdir -p "${rules_dest_dir}"
        mv "${tmp}" "${dest}"
      fi
      rules_written=$((rules_written + 1))
    done
  fi

  # 前回の管理記録にあって今回無くなったファイルだけを掃除する
  for old_name in ${prev_rules[@]+"${prev_rules[@]}"}; do
    keep_it=0
    for cur in ${new_files[@]+"${new_files[@]}"}; do
      if [[ ${cur} == "${old_name}" ]]; then
        keep_it=1
        break
      fi
    done
    if ((keep_it == 0)) && [[ -f ${rules_dest_dir}/${old_name} ]]; then
      run rm -f "${rules_dest_dir}/${old_name}"
      rules_removed=$((rules_removed + 1))
    fi
  done

  if [[ ${dry_run} == 0 ]]; then
    mkdir -p "${state_dir}"
    if ((${#new_files[@]} == 0)); then
      deployed_json='{"version":1,"files":[]}'
    else
      deployed_json=$(printf '%s\n' "${new_files[@]}" | sort | jq -R . | jq -s '{version: 1, files: .}')
    fi
    printf '%s\n' "${deployed_json}" >"${rules_deployed_file}"
  fi
}

# claudePrivateSkills が off のとき、以前配置した管理対象ルールだけを掃除する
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

# 公開の土台の skill (agy-base-skills.tsv) を張る
link_base_skills() {
  local clone_ok=$1
  local name path dest target

  if [[ ${#base_names[@]} == 0 && ! -d ${skills_dest_dir} ]]; then
    return 0
  fi

  while IFS= read -r name; do
    [[ -n ${name} ]] || continue
    if is_disabled "${name}"; then
      continue
    fi
    path=$(base_path_of "${name}")
    dest="${skills_dest_dir}/${name}"
    if [[ ${clone_ok} == 1 && -e ${dir}/skills/${name} ]]; then
      continue
    fi
    if [[ -L ${dest} ]]; then
      target=$(readlink "${dest}")
      if [[ ${target} == "${path}" ]]; then
        continue
      fi
      if [[ ${clone_ok} == 0 && ${private_enabled} == 1 ]] && is_ours "${target}"; then
        continue
      fi
      if is_base_target "${target}" "${name}" || is_ours "${target}"; then
        run ln -sfn "${path}" "${dest}"
        linked=$((linked + 1))
        continue
      fi
      warn "skills/${name}: 別の symlink が既にあります (-> ${target})。土台の skill を張らずに飛ばします。"
      skipped=$((skipped + 1))
      continue
    fi
    if [[ -e ${dest} ]]; then
      warn "skills/${name}: 実体が既にあります。土台の skill を張らずに飛ばします。"
      skipped=$((skipped + 1))
      continue
    fi
    if [[ ! -d ${skills_dest_dir} ]]; then
      run mkdir -p "${skills_dest_dir}"
    fi
    run ln -s "${path}" "${dest}"
    linked=$((linked + 1))
  done < <(printf '%s\n' ${base_names[@]+"${base_names[@]}"} | sort)

  # 表から外れた名前・無効化された名前の土台リンクを外す
  if [[ -d ${skills_dest_dir} ]]; then
    for dest in "${skills_dest_dir}"/*; do
      [[ -L ${dest} ]] || continue
      name=$(basename "${dest}")
      if base_path_of "${name}" >/dev/null && ! is_disabled "${name}"; then
        continue
      fi
      target=$(readlink "${dest}")
      if is_base_target "${target}" "${name}"; then
        run rm -f "${dest}"
        removed=$((removed + 1))
      fi
    done
  fi
}

show_status() {
  local dest target found r
  printf '==> claude-skills\n'
  note "${dir}"
  if [[ -d ${dir} ]]; then
    note "(存在します)"
  else
    note "(未取得)"
  fi

  printf '==> ~/.gemini/config/skills\n'
  found=0
  if [[ -d ${skills_dest_dir} ]]; then
    for dest in "${skills_dest_dir}"/*; do
      [[ -L ${dest} ]] || continue
      target=$(readlink "${dest}")
      if ! is_ours "${target}" && ! is_base_target "${target}" "$(basename "${dest}")"; then
        continue
      fi
      found=1
      if [[ -e ${target} ]]; then
        note "$(basename "${dest}")"
      else
        note "$(basename "${dest}")  (リンク切れ)"
      fi
    done
  fi
  if ((found == 0)); then
    note "(このスクリプトが張ったものは無し)"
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

prune_disabled_skills

clone_ok=0
if [[ ${private_enabled} == 0 ]]; then
  echo "==> private skills/rules は無効 (claudePrivateSkills = false)"
  prune_private_skills 1
  prune_all_private_rules
  link_base_skills 0
  note "skills: 追加/更新 ${linked} / 削除 ${removed} / 飛ばした ${skipped}"
  note "rules: 書き込み ${rules_written} / 削除 ${rules_removed} / 飛ばした ${rules_skipped}"
elif [[ -d ${dir} ]]; then
  clone_ok=1
  echo "==> ~/.gemini/config/ へ skills と rules を同期 (${dir})"
  link_private_skills
  prune_private_skills 0
  sync_private_rules
  link_base_skills 1
  note "skills: 追加/更新 ${linked} / 削除 ${removed} / 飛ばした ${skipped}"
  note "rules: 書き込み ${rules_written} / 削除 ${rules_removed} / 飛ばした ${rules_skipped}"
  if [[ ${dry_run} == 0 ]]; then
    mkdir -p "${state_dir}"
    printf '%s\n' "${dir}" >"${agy_dir_state_file}"
  fi
else
  warn "claude-skills が見つかりません (${dir})。private な skills / rules は同期せず続けます。" \
    "公開 skill は Nix が配置します。claude-skills を取得したあとに再実行してください。"
  link_base_skills 0
  note "skills (土台): 追加/更新 ${linked} / 削除 ${removed} / 飛ばした ${skipped}"
fi

if ((skipped > 0 || rules_skipped > 0)); then
  warn "衝突のため飛ばした項目があります (上の !! を参照)。"
fi
