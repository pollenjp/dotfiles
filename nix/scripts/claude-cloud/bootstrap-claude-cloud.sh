#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code on the web (cloud) の VM の ~/.claude/ に、dotfiles と agent-skills-private (旧 claude-skills)・agent-skills の Claude の設定を
# 組み立てる。
# 冪等。環境の setup script から流す (nix/README.md「Claude Code on the web (cloud) で使う」)。
#
# 手元のマシンでは使わない。setup.sh は nix/scripts/ の直下の bootstrap-*.sh だけを手順にするので、claude-cloud/ の
# 中のこの script は手順に載らない (この dir には cloud でしか読まないものだけを置く)。
#
# ## なぜ要るのか
#
# cloud の session は毎回新しい VM で動き、手元の ~/.claude/ (home-manager が配る CLAUDE.md・skill・
# settings.json に登録した hook) は届かない。repo の .claude/settings.json の hook も、repo が 1 つの session でしか
# 読まれない。VM の ~/.claude/ に置いたものは読まれるので、setup script がそこへ組み立てる。経緯は ADR 034。
#
# ## 何をするか
#
#   1. dotfiles の nix/files/claude/skills/ と agent-skills-private (旧 claude-skills)・agent-skills (public) の skills/ を agent-render.sh で
#      claude 向けにビルド展開して ~/.claude/skills/<名前>/ へ実体出力する (同じ名前は、この並びの先のものを配り、後ろは警告して
#      配らない。agent-skills は dotfiles と private に譲る。手元の bootstrap-agent-skills.sh と同じ)。rules/ も agent-render.sh render-rule で
#      展開して ~/.claude/rules/<名前>.md へ実体出力する。agents/・commands/ は 1 つずつ symlink する。repo から消えた
#      管理対象は外す (管理記録 ~/.local/state/dotfiles/claude-cloud-{skills,rules}.deployed.json で追跡)。
#   2. ~/.claude/CLAUDE.md を書く。CLAUDE.cloud.md + 空行 + nix/files/agents/INSTRUCTIONS.md の claude 向け展開結果。
#      --dev-tracker なら空行と nix/files/agents/INSTRUCTIONS.dev-tracker.md の claude 向け展開結果を末尾に足す
#   3. ~/.local/state/dotfiles/claude-notion.json を書く (Notion の宛先の resolver が読む。profile は --notion-profile)。
#      ~/.local/state/dotfiles/claude-iac-guard.json も書く (install-iac-guard.sh が読む。既定は {"enable":true}、
#      --no-iac-guard なら {"enable":false}。手元の dotfiles.claude.iacGuard.enable と同じ形)
#   4. cloud で意味のある hook を ~/.claude/hooks/ へ張り、~/.claude/settings.json に登録する (下の「hook」)
#   5. ~/.claude/settings.json の skillOverrides に、pack の skill の name-only と、claude.ai から同期された skill の
#      user-invocable-only を書く。手元の setup と同じ nix/scripts/bootstrap-claude-skill-overrides.sh を
#      --no-host-option で流す (host option を置く home-manager は cloud に無い。pjp-dev-tracker は張るかどうかで決める)
#
# 同期された skill (anthropic-skills:<名前>) は、Claude Code が session を起こすときに ~/.claude/skills/synced/ へ同期する。
# setup script の時点ではまだ無いので、名前を読めるのは SessionStart で流し直したときから (下の「hook」)。
#
# git の設定と settings.json の env (GIT_CONFIG_*・CLAUDE_CODE_SHELL・CLAUDE_CODE_PLUGIN_PREFER_HTTPS) には触らない。
# cloud の git は GitHub proxy への書き換えと commit の署名を GIT_CONFIG_* と ~/.gitconfig で設定していて、上書きすると
# 壊れる。CLAUDE_CODE_PLUGIN_PREFER_HTTPS は要らない (cloud の session には CLAUDE_CODE_REMOTE があり、Claude Code は
# それでも plugin を取る前の ssh の確認を飛ばして https で取る)。
#
# ## 張らない skill
#
#   - mod を兼ねるもの (dir に .claude-plugin/plugin.json がある)。mod の画面の hook は cloud で確かめていない
#   - metadata.pjp-targets に claude を含まないもの
#   - この dir の skip-skills.txt に書いたもの (cloud に無いものを前提にするもの)
#   - pjp-dev-tracker (--dev-tracker のときだけ張る。手元の dotfiles.claude.devTracker.enable の既定 false に合わせる)
#
# ## hook
#
# 登録の形 (event・matcher・if) は bootstrap-claude-hook.sh と同じ。同じ組が在れば足さない。
#
#   PreToolUse   Bash                            xref-guard.sh
#   PostToolUse  Skill                           run-through-nudge.sh
#   PostToolUse  Bash (if "Bash(gh pr create *)")  video-offer-nudge.sh
#   PostToolUse  Write                           video-offer-nudge.sh
#   PreToolUse   Write|Edit|MultiEdit|NotebookEdit  docs-guard.sh
#   PreToolUse   Bash                            gist-guard.sh
#   PreToolUse   mcp__.*[Gg]ist.*                gist-guard.sh
#   PreToolUse   Bash                            install-iac-guard.sh
#   PreToolUse   Bash                            lang-nudge.sh
#   SessionStart startup|resume                  この script (--quiet と、今回と同じ option)
#
# ## 止まるとき
#
# 次のときは何も書かずに exit 1。警告だけなら exit 0 (setup script を止めない)。
#
#   - jq が無い・読むファイル (INSTRUCTIONS.md・agent-render.sh・bootstrap-claude-skill-overrides.sh など) が無い・
#     INSTRUCTIONS.md 等の条件ブロック構文が壊れている・知らない引数
#   - ~/.claude/CLAUDE.md が /nix/store を指す symlink (home-manager のマシン。手元で誤って流したとき)
#
# skillOverrides を書けなかったとき (settings.json が壊れている、など) は、警告して exit 0 (ほかは済んでいる)。

set -eu -o pipefail

usage() {
  cat <<'EOS'
Claude Code on the web (cloud) の VM の ~/.claude/ に、dotfiles と agent-skills-private (旧 claude-skills)・agent-skills の Claude の設定を組み立てる。

使い方:
  bootstrap-claude-cloud.sh [--notion-profile <名前>] [--dev-tracker] [--no-iac-guard] [--claude-skills <dir>] [--agent-skills <dir>]
                            [--dotfiles <dir>] [--quiet]
  bootstrap-claude-cloud.sh -h, --help   これ

  --notion-profile <名前>          claude-notion.json の profile (repo の外と、規則に当たらない repo の宛先)。無ければ null
  --dev-tracker                    pjp-dev-tracker を配り、CLAUDE.md に「タスク管理」の節を足す
  --no-iac-guard                   install-iac-guard.sh の IaC の分 (terraform などの apply を止める) を外す (install は止める)
  --claude-skills <dir>            agent-skills-private (旧 claude-skills) の checkout (--agent-skills-private も可)
  --agent-skills <dir>             agent-skills (public) の checkout (無ければ AGENT_SKILLS_DIR、dotfiles の隣の agent-skills)
  --dotfiles <dir>                 dotfiles の checkout (無ければ、この script の在る checkout)
  --quiet                          stdout に何も出さない (警告は stderr に出す)

環境の setup script から流す (repo の 1 つ上の dir から走る):
  bash dotfiles/nix/scripts/claude-cloud/bootstrap-claude-cloud.sh --notion-profile personal || true
EOS
}

quiet=0
note() {
  if [[ ${quiet} == 0 ]]; then
    printf '%s\n' "$*"
  fi
}

# 手順を止めない警告を出す。引数は 1 つが 1 行で、2 つ目からは字下げした続きの行になる。
# setup の外で流す script なので、まとめに残す summary_warn は持たない。
warn() {
  local IFS=$'\n' nl=$'\n' text
  text="$*"
  printf '!! %s\n' "${text//${nl}/${nl}   }" >&2
}

die() {
  printf 'ERROR: %s\n' "$*" >&2
  exit 1
}

notion_profile=""
dev_tracker=0
iac_guard=1
claude_skills_arg=""
agent_skills_arg=""
dotfiles_arg=""
while [[ $# -gt 0 ]]; do
  case $1 in
    --notion-profile | --claude-skills | --agent-skills-private | --agent-skills | --dotfiles)
      [[ $# -ge 2 ]] || die "$1 に値を渡してください"
      case $1 in
        --notion-profile) notion_profile=$2 ;;
        --claude-skills | --agent-skills-private) claude_skills_arg=$2 ;;
        --agent-skills) agent_skills_arg=$2 ;;
        --dotfiles) dotfiles_arg=$2 ;;
      esac
      shift 2
      ;;
    --dev-tracker)
      dev_tracker=1
      shift
      ;;
    --no-iac-guard)
      iac_guard=0
      shift
      ;;
    --quiet)
      quiet=1
      shift
      ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      usage >&2
      die "知らない引数です: $1"
      ;;
  esac
done

# ---- 場所 ----

self_dir=$(
  cd -- "$(dirname -- "${BASH_SOURCE[0]}")" &>/dev/null
  pwd -P
)
self="${self_dir}/$(basename -- "${BASH_SOURCE[0]}")"
if [[ -n ${dotfiles_arg} ]]; then
  dotfiles_dir=$(cd -- "${dotfiles_arg}" &>/dev/null && pwd -P) || die "dotfiles の checkout がありません: ${dotfiles_arg}"
else
  # nix/scripts/claude-cloud/ -> checkout の root
  dotfiles_dir=$(cd -- "${self_dir}/../../.." && pwd -P)
fi
files="${dotfiles_dir}/nix/files/claude"
agents_dir="${dotfiles_dir}/nix/files/agents"
cloud="${dotfiles_dir}/nix/scripts/claude-cloud"
overrides="${dotfiles_dir}/nix/scripts/bootstrap-claude-skill-overrides.sh"
agent_render="${dotfiles_dir}/nix/scripts/agent-render.sh"

parent_dir=$(dirname -- "${dotfiles_dir}")
if [[ -n ${claude_skills_arg} ]]; then
  claude_skills_want=${claude_skills_arg}
elif [[ -n ${AGENT_SKILLS_PRIVATE_DIR:-} ]]; then
  claude_skills_want=${AGENT_SKILLS_PRIVATE_DIR}
elif [[ -n ${CLAUDE_SKILLS_DIR:-} ]]; then
  claude_skills_want=${CLAUDE_SKILLS_DIR}
elif [[ -d "${parent_dir}/agent-skills-private" ]]; then
  claude_skills_want="${parent_dir}/agent-skills-private"
else
  claude_skills_want="${parent_dir}/claude-skills"
fi
claude_skills_dir=""
if [[ -d ${claude_skills_want} ]]; then
  claude_skills_dir=$(cd -- "${claude_skills_want}" && pwd -P)
fi
if [[ -n ${agent_skills_arg} ]]; then
  agent_skills_want=${agent_skills_arg}
elif [[ -n ${AGENT_SKILLS_DIR:-} ]]; then
  agent_skills_want=${AGENT_SKILLS_DIR}
else
  agent_skills_want="${parent_dir}/agent-skills"
fi
agent_skills_dir=""
if [[ -d ${agent_skills_want} ]]; then
  agent_skills_dir=$(cd -- "${agent_skills_want}" && pwd -P)
fi

# ---- 書く前に全部確かめる ----

command -v jq &>/dev/null || die "jq が見つかりません"
# cloud で意味のある hook (上の「hook」)
hooks=(xref-guard run-through-nudge video-offer-nudge docs-guard gist-guard install-iac-guard lang-nudge)
inputs=("${agents_dir}/INSTRUCTIONS.md" "${agents_dir}/INSTRUCTIONS.dev-tracker.md" "${cloud}/CLAUDE.cloud.md" "${cloud}/skip-skills.txt" "${overrides}" "${agent_render}")
for hook in "${hooks[@]}"; do
  inputs+=("${files}/hooks/${hook}.sh")
done
for f in "${inputs[@]}"; do
  [[ -f ${f} ]] || die "読むファイルがありません: ${f}"
done
bash "${agent_render}" check "${agents_dir}/INSTRUCTIONS.md" "${agents_dir}/INSTRUCTIONS.dev-tracker.md" \
  || die "共通指示の条件ブロック構文に誤りがあります"
claude_md_link=$(readlink -- "${HOME}/.claude/CLAUDE.md" 2>/dev/null || true)
if [[ ${claude_md_link} == /nix/store/* ]]; then
  die "${HOME}/.claude/CLAUDE.md は home-manager が配ったもの (${claude_md_link}) です。cloud の VM 用の script なので、手元のマシンでは流しません"
fi

if [[ -z ${claude_skills_dir} ]]; then
  warn "agent-skills-private / claude-skills の checkout がありません: ${claude_skills_want}" \
    "private の skill は配りません。環境の Repositories に agent-skills-private (または claude-skills) を足すか、--claude-skills で場所を渡してください。"
fi
if [[ -z ${agent_skills_dir} ]]; then
  warn "agent-skills の checkout がありません: ${agent_skills_want}" \
    "agent-skills の skill は配りません。環境の Repositories に pollenjp/agent-skills を足すか、--agent-skills で場所を渡してください。"
fi

# ---- ファイル書き込み補助 ----

# write_if_changed <パス>: stdin の中身が今のファイルと違えば (無ければ)、同じ dir の一時ファイルから置き換える。
# 書いたら 0、同じだったので書かなかったら 1
write_if_changed() {
  local path=$1 tmp
  mkdir -p -- "$(dirname -- "${path}")"
  tmp=$(mktemp "${path}.XXXXXX")
  cat >"${tmp}"
  if [[ -f ${path} && ! -L ${path} ]] && cmp -s -- "${tmp}" "${path}"; then
    rm -f -- "${tmp}"
    return 1
  fi
  if [[ -f ${path} && ! -L ${path} ]]; then
    chmod --reference="${path}" -- "${tmp}"
  else
    chmod 644 -- "${tmp}"
  fi
  mv -f -- "${tmp}" "${path}"
}

# ---- skill・agent・command・rules を配る ----

declare -A skip=()
while IFS= read -r line || [[ -n ${line} ]]; do
  line=${line%%#*}
  line=${line//[[:space:]]/}
  if [[ -n ${line} ]]; then
    skip["${line}"]=1
  fi
done <"${cloud}/skip-skills.txt"
if [[ ${dev_tracker} == 0 ]]; then
  skip["pjp-dev-tracker"]=1
fi

# managed_target <symlink の向き先>: dotfiles の nix/files/claude/ か agent-skills-private / claude-skills・agent-skills の中を指すか
managed_target() {
  [[ $1 == "${files}/"* ]] && return 0
  [[ -n ${claude_skills_dir} && $1 == "${claude_skills_dir}/"* ]] && return 0
  [[ -n ${agent_skills_dir} && $1 == "${agent_skills_dir}/"* ]]
}

# root_label <根>: 警告に出す置き場の名前
root_label() {
  case $1 in
    "${files}") printf 'dotfiles' ;;
    "${agent_skills_dir}") printf 'agent-skills' ;;
    *) printf 'agent-skills-private' ;;
  esac
}

# link_one <張る元> <置き場所>: 置き場所を張る元への symlink にする。張れた (同じだった) なら 0、飛ばしたら 1
link_one() {
  local src=$1 dest=$2 cur
  if [[ -L ${dest} ]]; then
    cur=$(readlink -- "${dest}")
    if [[ ${cur} == "${src}" ]]; then
      return 0
    fi
    if [[ -e ${dest} ]] && ! managed_target "${cur}"; then
      warn "${dest} は別の場所を指す symlink なので張りません (向き先: ${cur})"
      return 1
    fi
    ln -sfn -- "${src}" "${dest}"
    note "張り直しました: ${dest} -> ${src}"
    return 0
  fi
  if [[ -e ${dest} ]]; then
    warn "${dest} に実体があるので張りません (張る元: ${src})"
    return 1
  fi
  ln -s -- "${src}" "${dest}"
  note "張りました: ${dest} -> ${src}"
}

state_dir="${HOME}/.local/state/dotfiles"
mkdir -p -- "${state_dir}"

load_deployed() {
  local path=$1
  [[ -f ${path} ]] || return 0
  jq -r '.[]? | select(type == "string")' "${path}" 2>/dev/null || true
}

save_deployed() {
  local path=$1
  shift
  local json
  if [[ $# -eq 0 ]]; then
    json='[]'
  else
    json=$(printf '%s\n' "$@" | LC_ALL=C sort -u | jq -R . | jq -s -c .)
  fi
  printf '%s\n' "${json}" | write_if_changed "${path}" || true
}

# skills: 実体ビルド出力 (管理記録で追跡・掃除)
skills_state="${state_dir}/claude-cloud-skills.deployed.json"
declare -A prev_skills=()
while IFS= read -r item; do
  [[ -n ${item} ]] && prev_skills["${item}"]=1
done < <(load_deployed "${skills_state}")

declare -A seen_skills=()
deployed_skills=()
mkdir -p -- "${HOME}/.claude/skills"
for root in "${files}" ${claude_skills_dir:+"${claude_skills_dir}"} ${agent_skills_dir:+"${agent_skills_dir}"}; do
  for src in "${root}/skills"/*; do
    [[ -d ${src} ]] || continue
    name=$(basename -- "${src}")
    [[ ${name} != README.md ]] || continue
    [[ -z ${skip["${name}"]+x} ]] || continue
    [[ ! -f ${src}/.claude-plugin/plugin.json ]] || continue
    [[ -f ${src}/SKILL.md ]] || continue
    targets_str=$(bash "${agent_render}" targets "${src}/SKILL.md" 2>/dev/null || true)
    [[ " ${targets_str} " == *" claude "* ]] || continue
    if [[ -n ${seen_skills["${name}"]+x} ]]; then
      warn "skills/${name} は $(root_label "${seen_skills["${name}"]}") にもあるので、$(root_label "${root}") の方は配りません (${src})" \
        "どちらかから消してください。"
      continue
    fi
    seen_skills["${name}"]=${root}
    dest="${HOME}/.claude/skills/${name}"
    if [[ -L ${dest} ]]; then
      cur=$(readlink -- "${dest}")
      if [[ -e ${dest} ]] && ! managed_target "${cur}"; then
        warn "${dest} は別の場所を指す symlink なので配りません (向き先: ${cur})"
        continue
      fi
      rm -f -- "${dest}"
    elif [[ -e ${dest} && -z ${prev_skills["${name}"]+x} ]]; then
      warn "${dest} に実体があるので配りません (配置元: ${src})"
      continue
    fi
    if bash "${agent_render}" build-skill --agent claude --src "${src}" --dest "${dest}"; then
      deployed_skills+=("${name}")
    else
      warn "skills/${name} の展開に失敗しました (${src})"
    fi
  done
done

# 消えた・除外された管理対象 skill の掃除 (実体と旧自管理 symlink)
declare -A cur_skills=()
for name in "${deployed_skills[@]}"; do
  cur_skills["${name}"]=1
done
for name in "${!prev_skills[@]}"; do
  [[ -z ${cur_skills["${name}"]+x} ]] || continue
  dest="${HOME}/.claude/skills/${name}"
  if [[ -L ${dest} ]]; then
    cur=$(readlink -- "${dest}")
    if managed_target "${cur}"; then
      rm -f -- "${dest}"
      note "外しました: ${dest}"
    fi
  elif [[ -d ${dest} ]]; then
    rm -rf -- "${dest}"
    note "外しました: ${dest}"
  fi
done
for dest in "${HOME}/.claude/skills"/*; do
  [[ -L ${dest} ]] || continue
  name=$(basename -- "${dest}")
  [[ -z ${cur_skills["${name}"]+x} ]] || continue
  cur=$(readlink -- "${dest}")
  managed_target "${cur}" || continue
  rm -f -- "${dest}"
  note "外しました: ${dest} (向き先: ${cur})"
done
save_deployed "${skills_state}" "${deployed_skills[@]}"

# rules: 条件ブロック展開して実体出力
rules_state="${state_dir}/claude-cloud-rules.deployed.json"
declare -A prev_rules=()
while IFS= read -r item; do
  [[ -n ${item} ]] && prev_rules["${item}"]=1
done < <(load_deployed "${rules_state}")

declare -A seen_rules=()
deployed_rules=()
mkdir -p -- "${HOME}/.claude/rules"
for root in "${files}" ${claude_skills_dir:+"${claude_skills_dir}"}; do
  for src in "${root}/rules"/*; do
    [[ -f ${src} ]] || continue
    name=$(basename -- "${src}")
    [[ ${name} != README.md ]] || continue
    if [[ -n ${seen_rules["${name}"]+x} ]]; then
      warn "rules/${name} は dotfiles にもあるので、${root} の方は配りません"
      continue
    fi
    seen_rules["${name}"]=1
    dest="${HOME}/.claude/rules/${name}"
    if [[ -L ${dest} ]]; then
      cur=$(readlink -- "${dest}")
      if [[ -e ${dest} ]] && ! managed_target "${cur}"; then
        warn "${dest} は別の場所を指す symlink なので配りません (向き先: ${cur})"
        continue
      fi
      rm -f -- "${dest}"
    elif [[ -e ${dest} && -z ${prev_rules["${name}"]+x} ]]; then
      warn "${dest} に実体があるので配りません (配置元: ${src})"
      continue
    fi
    if rendered_rule=$(bash "${agent_render}" render-rule --agent claude --stem "${name%.md}" "${src}"); then
      if [[ -n ${rendered_rule} ]]; then
        printf '%s\n' "${rendered_rule}" | write_if_changed "${dest}" || true
        deployed_rules+=("${name}")
      fi
    else
      warn "rules/${name} の展開に失敗しました (${src})"
    fi
  done
done

declare -A cur_rules=()
for name in "${deployed_rules[@]}"; do
  cur_rules["${name}"]=1
done
for name in "${!prev_rules[@]}"; do
  [[ -z ${cur_rules["${name}"]+x} ]] || continue
  dest="${HOME}/.claude/rules/${name}"
  if [[ -f ${dest} && ! -L ${dest} ]]; then
    rm -f -- "${dest}"
    note "外しました: ${dest}"
  fi
done
for dest in "${HOME}/.claude/rules"/*; do
  [[ -L ${dest} ]] || continue
  name=$(basename -- "${dest}")
  [[ -z ${cur_rules["${name}"]+x} ]] || continue
  cur=$(readlink -- "${dest}")
  managed_target "${cur}" || continue
  rm -f -- "${dest}"
  note "外しました: ${dest} (向き先: ${cur})"
done
save_deployed "${rules_state}" "${deployed_rules[@]}"

# agents・commands: symlink
declare -A wanted=()
link_entries() {
  local kind=$1 root src name
  local -A seen=()
  mkdir -p -- "${HOME}/.claude/${kind}"
  for root in "${files}" ${claude_skills_dir:+"${claude_skills_dir}"}; do
    for src in "${root}/${kind}"/*; do
      [[ -e ${src} ]] || continue
      name=$(basename -- "${src}")
      [[ ${name} != README.md ]] || continue
      if [[ -n ${seen["${name}"]+x} ]]; then
        warn "${kind}/${name} は dotfiles にもあるので、${root} の方は張りません"
        continue
      fi
      seen["${name}"]=1
      if link_one "${src}" "${HOME}/.claude/${kind}/${name}"; then
        wanted["${kind}/${name}"]=1
      fi
    done
  done
}

prune_links() {
  local kind=$1 dest cur
  for dest in "${HOME}/.claude/${kind}"/*; do
    [[ -L ${dest} ]] || continue
    [[ -z ${wanted["${kind}/$(basename -- "${dest}")"]+x} ]] || continue
    cur=$(readlink -- "${dest}")
    managed_target "${cur}" || continue
    rm -f -- "${dest}"
    note "外しました: ${dest} (向き先: ${cur})"
  done
}

for kind in agents commands; do
  link_entries "${kind}"
  prune_links "${kind}"
done

# ---- CLAUDE.md・状態ファイルを書く ----

cloud_claude_md() {
  cat -- "${cloud}/CLAUDE.cloud.md"
  printf '\n'
  bash "${agent_render}" render --agent claude "${agents_dir}/INSTRUCTIONS.md"
  if [[ ${dev_tracker} == 1 ]]; then
    printf '\n'
    bash "${agent_render}" render --agent claude "${agents_dir}/INSTRUCTIONS.dev-tracker.md"
  fi
}
if cloud_claude_md | write_if_changed "${HOME}/.claude/CLAUDE.md"; then
  note "書きました: ${HOME}/.claude/CLAUDE.md"
fi

# home-manager (agents.nix) が書くものと同じ形 (キーの順に並べた 1 行)。profile が無ければ null
notion_json=$(jq -c -n --arg p "${notion_profile}" '{override: {}, profile: (if $p == "" then null else $p end), routes: {}}')
if printf '%s\n' "${notion_json}" | write_if_changed "${HOME}/.local/state/dotfiles/notion.json"; then
  note "書きました: ${HOME}/.local/state/dotfiles/notion.json"
fi
rm -f -- "${HOME}/.local/state/dotfiles/claude-notion.json"

# home-manager (agents.nix) が書くものと同じ形。install-iac-guard.sh が読み、enable が false なら IaC の分を止めない
iac_json='{"enable":true}'
if [[ ${iac_guard} == 0 ]]; then
  iac_json='{"enable":false}'
fi
if printf '%s\n' "${iac_json}" | write_if_changed "${HOME}/.local/state/dotfiles/iac-guard.json"; then
  note "書きました: ${HOME}/.local/state/dotfiles/iac-guard.json"
fi
rm -f -- "${HOME}/.local/state/dotfiles/claude-iac-guard.json"

# ---- hook ----

mkdir -p -- "${HOME}/.claude/hooks"
for hook in "${hooks[@]}"; do
  link_one "${files}/hooks/${hook}.sh" "${HOME}/.claude/hooks/${hook}.sh" || true
done

# hook_cmd <名前>: 登録するコマンド (上の「hook」の通り「bash <パス>」)
hook_cmd() {
  printf 'bash %q' "${HOME}/.claude/hooks/$1.sh"
}

# SessionStart で流し直すコマンド。今回と同じ option を渡す。agent-skills-private / claude-skills・agent-skills と dotfiles の場所は、既定から決まったとき
# 以外だけ渡す (AGENT_SKILLS_PRIVATE_DIR / CLAUDE_SKILLS_DIR・AGENT_SKILLS_DIR は SessionStart の環境に無いかもしれないので、決まった場所を渡す)
self_cmd="bash $(printf %q "${self}")"
session_cmd="${self_cmd} --quiet"
if [[ -n ${notion_profile} ]]; then
  session_cmd+=" --notion-profile $(printf %q "${notion_profile}")"
fi
if [[ ${dev_tracker} == 1 ]]; then
  session_cmd+=" --dev-tracker"
fi
if [[ ${iac_guard} == 0 ]]; then
  session_cmd+=" --no-iac-guard"
fi
if [[ -n ${claude_skills_arg} || -n ${AGENT_SKILLS_PRIVATE_DIR:-} || -n ${CLAUDE_SKILLS_DIR:-} ]]; then
  if [[ -n ${claude_skills_dir} ]]; then
    session_cmd+=" --claude-skills $(printf %q "${claude_skills_dir}")"
  elif [[ ${claude_skills_want} == /* ]]; then
    session_cmd+=" --claude-skills $(printf %q "${claude_skills_want}")"
  else
    session_cmd+=" --claude-skills $(printf %q "${PWD}/${claude_skills_want}")"
  fi
fi
if [[ -n ${agent_skills_arg} || -n ${AGENT_SKILLS_DIR:-} ]]; then
  if [[ -n ${agent_skills_dir} ]]; then
    session_cmd+=" --agent-skills $(printf %q "${agent_skills_dir}")"
  elif [[ ${agent_skills_want} == /* ]]; then
    session_cmd+=" --agent-skills $(printf %q "${agent_skills_want}")"
  else
    session_cmd+=" --agent-skills $(printf %q "${PWD}/${agent_skills_want}")"
  fi
fi
if [[ -n ${dotfiles_arg} ]]; then
  session_cmd+=" --dotfiles $(printf %q "${dotfiles_dir}")"
fi

# settings.json に足す。SessionStart のほかは、同じ組 (event・matcher・if・command) が在れば足さない。SessionStart は
# 自分の登録 (コマンドが $self で始まるもの) を外してから今の 1 件を末尾に足す
# shellcheck disable=SC2016 # jq の式の $ は jq の変数
hooks_filter='
  def add_hook($ev; $m; $cond; $c):
    .hooks[$ev] //= []
    | if any(.hooks[$ev][]; .matcher == $m and any((.hooks // [])[]; .command == $c and ((.["if"] // "") == $cond)))
      then .
      else .hooks[$ev] += [{matcher: $m, hooks: [{type: "command", command: $c} + (if $cond == "" then {} else {"if": $cond} end)]}]
      end;
  def mine: . == $self or startswith($self + " ");
  .hooks //= {}
  | add_hook("PreToolUse"; "Bash"; ""; $xref)
  | add_hook("PostToolUse"; "Skill"; ""; $run_through)
  | add_hook("PostToolUse"; "Bash"; "Bash(gh pr create *)"; $nudge)
  | add_hook("PostToolUse"; "Write"; ""; $nudge)
  | add_hook("PreToolUse"; "Write|Edit|MultiEdit|NotebookEdit"; ""; $docs_guard)
  | add_hook("PreToolUse"; "Bash"; ""; $gist_guard)
  | add_hook("PreToolUse"; "mcp__.*[Gg]ist.*"; ""; $gist_guard)
  | add_hook("PreToolUse"; "Bash"; ""; $iac_guard)
  | add_hook("PreToolUse"; "Bash"; ""; $lang_nudge)
  | .hooks.SessionStart = (
      [(.hooks.SessionStart // [])[]
        | .hooks = [(.hooks // [])[] | select((.command // "") | mine | not)]
        | select(.hooks | length > 0)]
      + [{matcher: "startup|resume", hooks: [{type: "command", command: $session}]}]
    )
'
settings="${HOME}/.claude/settings.json"
current='{}'
if [[ -e ${settings} ]]; then
  current=$(cat -- "${settings}")
fi
if ! jq -e 'type == "object"' <<<"${current}" &>/dev/null \
  || ! new_settings=$(
    jq --arg xref "$(hook_cmd xref-guard)" --arg run_through "$(hook_cmd run-through-nudge)" \
      --arg nudge "$(hook_cmd video-offer-nudge)" --arg docs_guard "$(hook_cmd docs-guard)" \
      --arg gist_guard "$(hook_cmd gist-guard)" --arg iac_guard "$(hook_cmd install-iac-guard)" \
      --arg lang_nudge "$(hook_cmd lang-nudge)" \
      --arg self "${self_cmd}" --arg session "${session_cmd}" \
      "${hooks_filter}" <<<"${current}" 2>/dev/null
  ); then
  warn "${settings} が JSON のオブジェクトとして読めない (か hooks の形が違う) ので、hook を登録しません" \
    "直してから流し直してください。"
elif jq -e --argjson new "${new_settings}" '. == $new' <<<"${current}" &>/dev/null; then
  : # 登録済み
elif printf '%s\n' "${new_settings}" | write_if_changed "${settings}"; then
  note "登録しました: ${settings} の hooks"
fi

# ---- skillOverrides ----

# pack の skill を name-only に、claude.ai から同期された skill を user-invocable-only にする (上の「何をするか」の 5)。
# 書けなくても (settings.json が壊れている、など) ほかは済んでいるので、警告だけにして setup script を止めない
overrides_args=(--no-host-option)
if [[ ${quiet} == 1 ]]; then
  overrides_args+=(--quiet)
fi
if ! bash "${overrides}" "${overrides_args[@]}"; then
  warn "${settings} の skillOverrides を書けませんでした (上のエラー)" "直してから流し直してください。"
fi
