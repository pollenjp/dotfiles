#!/usr/bin/env bash
# shellcheck shell=bash
#
# 公開の skill 置き場 (pollenjp/agent-skills) を取得して、Claude Code・Antigravity (agy)・Codex CLI の skill 置き場へ配置する。
#
# tool: claude|agy|codex (dotfiles.claude.enable・dotfiles.agy.enable・dotfiles.codex.enable)
# order: 56
#
# ^ setup.sh が読む道具の名前と実行順。3 つの道具のどれかが on のホストで流れ (全部 off なら setup が飛ばす)、off のエージェントの
#   置き場所には触らない。agent-skills は public なので、private な skill の道具 (privateSkills) によらない。順は private の
#   bootstrap-claude-skills.sh (50)・bootstrap-agy-skills.sh と bootstrap-codex-skills.sh (55) の後 (skill が private から
#   agent-skills へ移ったとき、private の側が片付けた後に置けるように) で、~/.claude/skills を読む bootstrap-claude-accounts.sh と
#   bootstrap-claude-skill-overrides.sh (60) の前。
#
# ## 何をするか
#
#   1. agent-skills を ghq root 配下へ clone する (既にあれば fetch して fast-forward する)。public なので HTTPS で、資格情報を使わない
#   2. clone の場所を ~/.local/state/dotfiles/agent-skills-dir に書く (agent-skills-private の skill も、この控えから clone を探す)
#   3. skills/ を agent-render.sh で各エージェント向けにビルド展開して、置き場所へ実体出力する (private の bootstrap と同じ render):
#        claude  ~/.claude/skills/<名前>/
#        agy     ~/.gemini/config/skills/<名前>/   無効 skill は ~/.local/state/dotfiles/agy-skills.json の disabledSkills (home/modules/agy.nix)
#        codex   ~/.codex/skills/<名前>/           無効 skill は ~/.local/state/dotfiles/codex-skills.json の disabledSkills (home/modules/codex.nix)
#      @SKILL_DIR@ は clone の skill のディレクトリ (scripts/・assets/ は写さず、clone を指す)。metadata.pjp-targets にそのエージェントを
#      含まない skill は出さない。agy では、置き場に pack の入口 (pjp-pack-<pack>) がある pack の skill を一覧から外し
#      (bootstrap-agy-skills.sh と同じ)、配った後に一覧の大きさを見て、上限に近ければ知らせる
#   4. 前に出した記録 (~/.local/state/dotfiles/<エージェント>-agent-skills.deployed.json) にあって、今回は出さないものを消す
#
# ## 出さないもの (警告で知らせる)
#
#   - dotfiles の nix/files/claude/skills/ か agent-skills-private の skills/ に同じ名前があるもの。dotfiles の写しは home-manager が、
#     private の写しは private の bootstrap が配るので、agent-skills の方を配らない (移した後に古い写しが残る事故を、黙って片方に
#     せずに知らせる)。ただし agent-skills-private の SKILL.md の metadata に pjp-public-export: true があれば、agent-skills の方は
#     private の正本から pjp render export-public で作った写し (意図した両持ち) なので、警告を出さずに 1 行知らせて飛ばす。どちらかから消せば、次の setup で揃う。ただし dotfiles に足し直した名前は、ここが前に置いた実体に当たって
#     home-manager の switch が先に止まる (Existing file … is in the way)。その名前の写し (~/.claude/skills/<名前> など) を消してから switch する
#   - .claude-plugin/plugin.json を持つもの (mod を兼ねる skill は dotfiles か agent-skills-private に置く)
#   - 置き場所に、記録に無い中身のあるディレクトリ・別の symlink・Nix 管理のもの (store を指す) があるもの。空のディレクトリ
#     (home-manager が中のリンクを外した後の残り) は使う
#
# 取得できないとき (オフライン・git が無い・未 commit の変更・履歴の分岐) はエラーにせず、警告を出して手元の clone のまま配置する。
# clone が無い・clone に skills/ が無い (agent-skills の main がまだ skill を持たない) ときは配置もせず、前に出したものも消さない。
# 手元の clone の origin が ssh の URL でも、取得は HTTPS に読み替える (public なので資格情報は要らない。ssh の鍵の承認を出さない)。
#
# --fetch-only は上の 1. (clone か、fetch と fast-forward) だけをして終わる (控えも書かず、配らない)。setup.sh の --self-update が、
# 本体に続けて clone を取る・進めるのに使う (nix/README.md「本体を最新にする」)。配るのは今までどおり、この手順を --fetch-only なしで
# 流したとき (setup の --update)。jq は配るときにだけ要るので、--fetch-only は jq の無いマシン (Nix を入れる前) でも動く。
#
# 冪等。macOS の /bin/bash (3.2) でも動くように書く (連想配列・mapfile・名前参照・大文字小文字変換を使わない)。
# Windows では runner の手順 claude-agent-skills・agy-agent-skills・codex-agent-skills (win/runner/src/steps/agent_skills.rs) が配る。
# 設計は dotfiles-private の docs/superpowers/specs/2026-12-08-agent-skills-plugin-design.md の 2.5。

set -eu -o pipefail

export GIT_TERMINAL_PROMPT=0
export GIT_SSH_COMMAND="${GIT_SSH_COMMAND:-ssh} -o BatchMode=yes"

script_dir=$(
  cd -- "$(dirname -- "$0")" &>/dev/null
  pwd -P
)
agent_render="${AGENT_RENDER_SH:-${script_dir}/agent-render.sh}"
# 名前の衝突を見る dotfiles の skill 置き場 (この script の隣の nix/files/claude/skills)
dotfiles_skills_dir="${DOTFILES_SKILLS_DIR:-$(dirname -- "${script_dir}")/files/claude/skills}"

repo_url="${AGENT_SKILLS_URL:-https://github.com/pollenjp/agent-skills.git}"
repo_path="github.com/pollenjp/agent-skills"

state_dir="${HOME}/.local/state/dotfiles"
state_file="${state_dir}/agent-skills-dir"
group_file="${state_dir}/group.json"
private_state_new="${state_dir}/agent-skills-private-dir"
private_state_old="${state_dir}/claude-skills-dir"
store_dir="${NIX_STORE_DIR:-/nix/store}"

# 配るエージェント (並びは配る順)
agents=(claude agy codex)

dir_arg=""
do_pull=1
dry_run=0
status_only=0
fetch_only=0

unreachable=0
stale=0
skipped_total=0

usage() {
  cat <<'EOS'
公開の skill 置き場 (pollenjp/agent-skills) を取得して、Claude Code・Antigravity (agy)・Codex CLI の skill 置き場へ配置する。

使い方:
  bootstrap-agent-skills.sh              取得 (or 更新) して配置を同期する
  bootstrap-agent-skills.sh --no-pull    pull せず、配置だけ同期する
  bootstrap-agent-skills.sh --fetch-only clone (無ければ) か fetch と fast-forward だけをして、配らない
  bootstrap-agent-skills.sh --status     いま配置されているものを表示する
  bootstrap-agent-skills.sh --dir <path> クローン先を指定する
  bootstrap-agent-skills.sh --dry-run    実行せず、走るコマンドを表示するだけ
  bootstrap-agent-skills.sh -h, --help   これ

クローン先の決まり方 (上から順に):
  1. --dir
  2. $AGENT_SKILLS_DIR
  3. ~/.local/state/dotfiles/agent-skills-dir (存在すれば)
  4. $(ghq root)/github.com/pollenjp/agent-skills (または ~/ghq/...)

配置先 (group.json でそのエージェントが off なら触らない):
  claude  ~/.claude/skills/<名前>/
  agy     ~/.gemini/config/skills/<名前>/
  codex   ~/.codex/skills/<名前>/

dotfiles (nix/files/claude/skills) か agent-skills-private (skills/) に同じ名前の skill があれば、agent-skills の方は配らずに知らせる
(agent-skills-private の SKILL.md に metadata.pjp-public-export: true があれば、意図した両持ちとして警告を出さずに飛ばす)。
取得できないときはエラーにせず、警告を出して手元の clone のまま配置する。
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
# jq は配るときにだけ要る (--fetch-only は Nix を入れる前の setup --self-update からも流れる)
if [[ ${fetch_only} == 0 ]]; then
  command -v jq &>/dev/null || die "jq が見つかりません。先に home-manager switch を実行してください。"
fi

##########
# 場所   #
##########

ghq_base() {
  local root
  if root=$(ghq root 2>/dev/null) && [[ -n ${root} ]]; then
    printf '%s' "${root%/}"
  else
    printf '%s/ghq' "${HOME}"
  fi
}

# 控えのファイルの 1 行目 (末尾の / を落とす)。無い・読めない・空なら何も出さない
state_line() {
  local line=""
  [[ -r $1 ]] || return 0
  IFS= read -r line <"$1" || true
  printf '%s' "${line%/}"
}

resolve_dir() {
  local base cand
  if [[ -n ${dir_arg} ]]; then
    printf '%s' "${dir_arg}"
    return 0
  fi
  if [[ -n ${AGENT_SKILLS_DIR:-} ]]; then
    printf '%s' "${AGENT_SKILLS_DIR}"
    return 0
  fi
  cand=$(state_line "${state_file}")
  if [[ -n ${cand} && -d ${cand} ]]; then
    printf '%s' "${cand}"
    return 0
  fi
  base=$(ghq_base)
  for cand in "${base}/${repo_path}" "${HOME}/ghq/${repo_path}"; do
    if [[ -d ${cand} ]]; then
      printf '%s' "${cand}"
      return 0
    fi
  done
  printf '%s/%s' "${base}" "${repo_path}"
}

dir=$(resolve_dir)
dir=${dir%/}
prev_dir=$(state_line "${state_file}")

# group.json の tools で <key> が false (setup.sh の tool_off と同じ読み方。ファイルが無い・読めない・key が無いなら on)
tool_off() {
  local text
  [[ -r ${group_file} ]] || return 1
  text=$(<"${group_file}") || return 1
  [[ ${text} == *"\"$1\":false"* ]]
}

# agent-skills-private の clone (名前の衝突を見る)。privateSkills (旧 claudePrivateSkills) が off なら見ない (private の skill は配られない)
private_dir=""
if ! tool_off privateSkills && ! tool_off claudePrivateSkills; then
  for _cand in "${AGENT_SKILLS_PRIVATE_DIR:-}" "${CLAUDE_SKILLS_DIR:-}" \
    "$(state_line "${private_state_new}")" "$(state_line "${private_state_old}")"; do
    if [[ -n ${_cand} && -d ${_cand}/skills ]]; then
      private_dir=${_cand%/}
      break
    fi
  done
  unset _cand
fi

agent_dest() {
  case $1 in
    claude) printf '%s' "${HOME}/.claude/skills" ;;
    agy) printf '%s' "${HOME}/.gemini/config/skills" ;;
    codex) printf '%s' "${HOME}/.codex/skills" ;;
    *) return 1 ;;
  esac
}

record_file() {
  printf '%s/%s-agent-skills.deployed.json' "${state_dir}" "$1"
}

##########
# 補助   #
##########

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

# JSON の <key> の文字列の配列を 1 行ずつ出す。無い・読めないなら何も出さない
read_json_array() {
  local file=$1 key=$2
  [[ -r ${file} ]] || return 0
  jq -r --arg k "${key}" '.[$k] // [] | .[] | select(type == "string")' "${file}" 2>/dev/null || true
}

# symlink の向き先がこの clone (か前の clone) の中か
is_ours() {
  [[ -n ${dir} && $1 == "${dir}/"* ]] && return 0
  [[ -n ${prev_dir} && $1 == "${prev_dir}/"* ]]
}

# dest が Nix 管理 (store を指す symlink か、中の SKILL.md が store を指す。home-manager の実体ファイル配置) か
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

# 空のディレクトリか (隠しファイルも数える)
is_empty_dir() {
  local entries
  [[ -d $1 && ! -L $1 ]] || return 1
  entries=$(ls -A -- "$1" 2>/dev/null) || return 1
  [[ -z ${entries} ]]
}

##########
# 取得   #
##########

ensure_clone() {
  if [[ -d ${dir}/.git ]]; then
    if [[ ${do_pull} == 0 ]]; then
      note "pull は飛ばします (--no-pull)"
      return 0
    fi
    # 未追跡のファイルは数えない (進めると上書きされるなら merge --ff-only が断る。setup.sh の pull_repo と同じ)
    if [[ -n $(git -C "${dir}" status --porcelain --untracked-files=no) ]]; then
      warn "未コミットの変更があるので pull を飛ばします: ${dir}"
      stale=1
      return 0
    fi
    if ! git -C "${dir}" rev-parse --abbrev-ref '@{upstream}' &>/dev/null; then
      warn "upstream が無いブランチなので pull を飛ばします: ${dir}"
      stale=1
      return 0
    fi
    # 手元の clone の origin が ssh の URL (開発に使っている clone など) でも、HTTPS で取る
    if ! run git -c url.https://github.com/.insteadOf=git@github.com: -c url.https://github.com/.insteadOf=ssh://git@github.com/ \
      -C "${dir}" fetch; then
      warn "取得 (fetch) に失敗しました。手元のクローンのまま続けます: ${dir}" \
        "github.com につながるか確かめてください (public な repo なので資格情報は要りません)。"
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

  run mkdir -p "$(dirname -- "${dir}")"
  if ! run git clone "${repo_url}" "${dir}"; then
    warn "clone に失敗しました: ${repo_url}" \
      "github.com につながるか確かめてください (public な repo なので資格情報は要りません)。"
    unreachable=1
  fi
}

write_clone_state() {
  if [[ ${dry_run} == 1 ]]; then
    printf '+ write %s (%s)\n' "${state_file}" "${dir}"
    return 0
  fi
  if [[ $(state_line "${state_file}") == "${dir}" ]]; then
    return 0
  fi
  mkdir -p "${state_dir}"
  printf '%s\n' "${dir}" >"${state_file}"
}

##########
# 配置   #
##########

# 配る skill (clone の skills/ の、出してよいもの) の名前。名前の衝突と plugin はここで 1 回だけ知らせる
skill_names=()

collect_skills() {
  local src name
  skill_names=()
  [[ -d ${dir}/skills ]] || return 0
  for src in "${dir}/skills"/*; do
    [[ -d ${src} && -f ${src}/SKILL.md ]] || continue
    name=$(basename -- "${src}")
    if [[ -d ${dotfiles_skills_dir}/${name} ]]; then
      warn "skills/${name}: dotfiles にも同じ名前の skill があるので、agent-skills の方は配りません。" \
        "dotfiles の ${dotfiles_skills_dir}/${name} か agent-skills の ${src} の、どちらかから消してください。"
      skipped_total=$((skipped_total + 1))
      continue
    fi
    if [[ -n ${private_dir} && -d ${private_dir}/skills/${name} ]]; then
      # private の正本に public な写しを作る印 (metadata.pjp-public-export: true) があれば、agent-skills の skill は private の正本から
      # pjp render export-public で作った写し (意図した両持ち)。private の方を配るので、⚠ を出さずに飛ばす
      if [[ $(bash "${agent_render}" public-export "${private_dir}/skills/${name}/SKILL.md" 2>/dev/null) == true ]]; then
        note "skills/${name}: agent-skills-private の正本 (metadata.pjp-public-export: true) を配るので、agent-skills の写しは配りません。"
        continue
      fi
      warn "skills/${name}: agent-skills-private にも同じ名前の skill があるので、agent-skills の方は配りません。" \
        "agent-skills-private の ${private_dir}/skills/${name} か agent-skills の ${src} の、どちらかから消してください。" \
        "両方に置くなら、agent-skills-private の SKILL.md の metadata に pjp-public-export: true を書き、agent-skills の方は pjp render export-public で作ってください。"
      skipped_total=$((skipped_total + 1))
      continue
    fi
    if [[ -f ${src}/.claude-plugin/plugin.json ]]; then
      warn "skills/${name}: .claude-plugin/plugin.json がある (mod を兼ねる skill) ので配りません。" \
        "mod を兼ねる skill は dotfiles か agent-skills-private に置いてください。"
      skipped_total=$((skipped_total + 1))
      continue
    fi
    skill_names+=("${name}")
  done
}

# 1 つのエージェントの配置。$1 = エージェント名
cur_skills=()
prev_skills=()
disabled_skills=()
entry_packs=""
linked=0
removed=0
skipped=0

# 描けなかった skill を、前に配っていれば配ったままにする。記録から外すと、後の掃除が、消えた skill とみなして消す (条件の名前を知らない
# 古い render で流したときに、使えている skill を失わせない)
keep_deployed() { # <名前>
  ! in_list "$1" ${prev_skills[@]+"${prev_skills[@]}"} || cur_skills+=("$1")
}

deploy_one() {
  local agent=$1 name=$2 dest_dir=$3
  local src="${dir}/skills/${name}" dest="${dest_dir}/${name}" target targets_str

  if ! targets_str=$(bash "${agent_render}" targets "${src}/SKILL.md" 2>/dev/null); then
    warn "${agent}: skills/${name}: metadata.pjp-targets を読めません。前に配ったものがあれば残します (${src}/SKILL.md)。"
    skipped=$((skipped + 1))
    keep_deployed "${name}"
    return 0
  fi
  if [[ " ${targets_str} " != *" ${agent} "* ]]; then
    return 0
  fi

  if [[ -L ${dest} ]]; then
    target=$(readlink -- "${dest}")
    if is_ours "${target}"; then
      # 手で張った clone への symlink は外して実体にする (向き先の中身には触らない)
      run rm -f "${dest}"
    elif dest_is_nix_managed "${dest}"; then
      warn "${agent}: skills/${name}: Nix 管理のものと名前が衝突しています。飛ばします。" \
        "dotfiles の nix/files/claude/skills/${name} と agent-skills の、どちらか一方へ寄せてください。"
      skipped=$((skipped + 1))
      return 0
    else
      warn "${agent}: skills/${name}: 別の symlink が既にあります (-> ${target})。飛ばします。"
      skipped=$((skipped + 1))
      return 0
    fi
  elif [[ -e ${dest} ]]; then
    if dest_is_nix_managed "${dest}"; then
      warn "${agent}: skills/${name}: Nix 管理のものと名前が衝突しています。飛ばします。" \
        "dotfiles の nix/files/claude/skills/${name} と agent-skills の、どちらか一方へ寄せてください。"
      skipped=$((skipped + 1))
      return 0
    fi
    if ! in_list "${name}" ${prev_skills[@]+"${prev_skills[@]}"}; then
      if is_empty_dir "${dest}"; then
        run rmdir -- "${dest}"
      else
        warn "${agent}: skills/${name}: 実体が既にあります (${dest})。飛ばします。" \
          "private の skill の写しか、直接置いた試作と同じ名前の可能性があります。"
        skipped=$((skipped + 1))
        return 0
      fi
    fi
  fi

  if [[ ! -d ${dest_dir} ]]; then
    run mkdir -p "${dest_dir}"
  fi
  if [[ ${dry_run} == 1 ]]; then
    printf '+ bash %s build-skill --agent %s --src %s --dest %s --host %q --visibility public --entries %q\n' "${agent_render}" "${agent}" "${src}" "${dest}" "${render_host}" "${entry_packs}"
  elif ! bash "${agent_render}" build-skill --agent "${agent}" --src "${src}" --dest "${dest}" --host "${render_host}" --visibility public --entries "${entry_packs}"; then
    warn "${agent}: skills/${name}: ビルド展開に失敗しました (${src})。前に配ったものがあれば残します。"
    skipped=$((skipped + 1))
    keep_deployed "${name}"
    return 0
  fi
  linked=$((linked + 1))
  cur_skills+=("${name}")
}

deploy_agent() {
  local agent=$1 dest_dir record name dest item json disabled_file=""
  dest_dir=$(agent_dest "${agent}")
  record=$(record_file "${agent}")
  cur_skills=()
  prev_skills=()
  disabled_skills=()
  entry_packs=""
  linked=0
  removed=0
  skipped=0

  while IFS= read -r item; do
    [[ -n ${item} ]] && prev_skills+=("${item}")
  done < <(read_json_array "${record}" skills)

  case ${agent} in
    agy) disabled_file="${state_dir}/agy-skills.json" ;;
    codex) disabled_file="${state_dir}/codex-skills.json" ;;
  esac
  if [[ -n ${disabled_file} ]]; then
    if [[ -r ${disabled_file} ]]; then
      while IFS= read -r item; do
        [[ -n ${item} ]] && disabled_skills+=("${item}")
      done < <(read_json_array "${disabled_file}" disabledSkills)
    else
      # home-manager の状態ファイルがまだ無い (agy.nix・codex.nix を含む世代へ switch していない) ときの既定
      disabled_skills=("pjp-t3-hub")
    fi
  fi

  if [[ ${agent} == agy ]]; then
    for item in "${dest_dir}"/pjp-pack-*/SKILL.md; do
      item=${item%/SKILL.md}
      [[ ! -f ${item}/SKILL.md ]] || entry_packs+=" ${item##*/pjp-pack-}"
    done
  fi

  for name in ${skill_names[@]+"${skill_names[@]}"}; do
    if in_list "${name}" ${disabled_skills[@]+"${disabled_skills[@]}"}; then
      continue
    fi
    deploy_one "${agent}" "${name}" "${dest_dir}"
  done

  # 前に出して、今回は出さないものを消す (Nix 管理になっているものには触らない)
  for name in ${prev_skills[@]+"${prev_skills[@]}"}; do
    if in_list "${name}" ${cur_skills[@]+"${cur_skills[@]}"}; then
      continue
    fi
    dest="${dest_dir}/${name}"
    if [[ -d ${dest} && ! -L ${dest} ]] && ! dest_is_nix_managed "${dest}"; then
      run rm -rf "${dest}"
      # agy の入口の中の、一覧に戻すための写し
      for item in "${dest_dir}"/pjp-pack-*/.agents/skills/"${name}"; do
        [[ ! -d ${item} ]] || run rm -rf "${item}"
      done
      removed=$((removed + 1))
    fi
  done
  # 手で張った clone (か前の clone) への symlink のうち、今回は出さない名前のものを外す (向き先には触らない)
  if [[ -d ${dest_dir} ]]; then
    for dest in "${dest_dir}"/*; do
      [[ -L ${dest} ]] || continue
      name=$(basename -- "${dest}")
      if in_list "${name}" ${cur_skills[@]+"${cur_skills[@]}"}; then
        continue
      fi
      if is_ours "$(readlink -- "${dest}")"; then
        run rm -f "${dest}"
        removed=$((removed + 1))
      fi
    done
  fi

  if [[ ${dry_run} == 0 ]]; then
    if ((${#cur_skills[@]} == 0)); then
      json='[]'
    else
      json=$(printf '%s\n' "${cur_skills[@]}" | LC_ALL=C sort -u | jq -R . | jq -s -c .)
    fi
    if ((${#cur_skills[@]} > 0)) || [[ -e ${record} ]]; then
      mkdir -p "${state_dir}"
      jq -n -c --argjson skills "${json}" '{version: 1, skills: $skills}' >"${record}"
    fi
  fi
  note "${agent}: 追加/更新 ${linked} / 削除 ${removed} / 飛ばした ${skipped}"
  skipped_total=$((skipped_total + skipped))
  [[ ${agent} != agy ]] || check_list_size "${dest_dir}"
}

# agy の一覧の大きさを見て、上限に近ければ知らせる (見られなくても止めない)。setup の --update では、agy の skill を配る手順はこれが最後
check_list_size() {
  local size
  [[ ${dry_run} == 0 && -d $1 ]] || return 0
  size=$(bash "${agent_render}" agy-list "$1" 2>/dev/null) || return 0
  note "${size%%$'\n'*}"
  if [[ ${size} == *$'\n'* ]]; then
    warn "${size#*$'\n'}"
  fi
}

##########
# 状態   #
##########

show_status() {
  local agent dest_dir item found
  printf '==> クローン\n'
  note "${dir}"
  if [[ -d ${dir}/.git ]]; then
    note "$(git -C "${dir}" log -1 --format='%h %s' 2>/dev/null || echo '(コミットなし)')"
  else
    note "(未取得)"
  fi
  for agent in "${agents[@]}"; do
    dest_dir=$(agent_dest "${agent}")
    printf '==> %s (%s)\n' "${agent}" "${dest_dir}"
    if tool_off "${agent}"; then
      note "(このホストでは off)"
      continue
    fi
    found=0
    while IFS= read -r item; do
      [[ -n ${item} ]] || continue
      found=1
      if [[ -f ${dest_dir}/${item}/SKILL.md ]]; then
        note "${item}"
      else
        note "${item}  (欠落)"
      fi
    done < <(read_json_array "$(record_file "${agent}")" skills)
    if [[ ${found} == 0 ]]; then
      note "(このスクリプトが配置したものは無し)"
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

if [[ ${fetch_only} == 0 ]]; then
  [[ -f ${agent_render} ]] || die "agent-render.sh が見つかりません: ${agent_render}"
fi

# skill と rule の <!-- @host: … --> を出し分けるホストの値 (home-manager が書いた状態のファイルを
# agent-render.sh host-features が読む。読めなければ onePassword だけ on)
render_host=$(bash "${agent_render}" host-features 2>/dev/null || echo onePassword)

echo "==> クローン (${dir})"
if ! command -v git &>/dev/null; then
  warn "git が見つかりません。取得を飛ばします。" "先に home-manager switch を実行してください。"
  if [[ -d ${dir}/skills ]]; then
    stale=1
  else
    unreachable=1
  fi
else
  ensure_clone
fi

# --fetch-only: 取る・進めるだけで終わる。取れなかった・進められなかった理由は ensure_clone が警告している
if [[ ${fetch_only} == 1 ]]; then
  if [[ ${dry_run} == 0 && ${unreachable} == 0 && ${stale} == 0 ]]; then
    note "clone を最新にしました (配るのは --fetch-only なしで流したとき。setup では --update の手順 bootstrap-agent-skills)。"
  fi
  exit 0
fi

if [[ ${unreachable} == 0 && ! -d ${dir} && ${dry_run} == 1 ]]; then
  note "--dry-run なので clone していません。配置する skill は clone した後に出ます。"
  exit 0
fi
if [[ ${unreachable} == 1 || ! -d ${dir} ]]; then
  echo
  warn "agent-skills を取得できていません。agent-skills の skill は配置せず (前に配置したものは残して) 続けます。" \
    "ネットワークを整えたら、この手順だけ実行し直せばよい:" \
    "  $0"
  exit 0
fi

# 控えに書く場所を実体の絶対パスにそろえる (--dir に相対パスや .. を渡したとき。@SKILL_DIR@ も agent-render.sh が実体のパスで書く)
dir=$(cd -- "${dir}" && pwd -P)
write_clone_state
if [[ ! -d ${dir}/skills ]]; then
  # agent-skills の main がまだ skill を持たない (merge の順の取り違えなど)。消えたと読んで片付けると、前に出したものが全部消える
  echo
  warn "agent-skills の clone に skills/ がありません (${dir})。agent-skills の skill は配置せず (前に配置したものは残して) 続けます。" \
    "agent-skills の main に skill が入っているか、clone の branch を確かめてください: git -C ${dir} log -1"
  exit 0
fi
collect_skills
for agent in "${agents[@]}"; do
  if tool_off "${agent}"; then
    echo "==> ${agent} は飛ばします (このホストでは off。${group_file} の tools.${agent})"
    continue
  fi
  echo "==> ${agent} へ配置 ($(agent_dest "${agent}"))"
  deploy_agent "${agent}"
done

echo
echo "完了しました。エージェントを再起動すると読み込まれます。"
note "いま配置されているもの: $0 --status"
if [[ ${stale} == 1 ]]; then
  echo
  warn "agent-skills を更新できていません (上の !! を参照)。手元のクローンのまま配置しました。"
fi
if ((skipped_total > 0)); then
  echo
  warn "飛ばしたものがあります (上の !! を参照)。名前の衝突を解消してから再実行してください。"
fi
