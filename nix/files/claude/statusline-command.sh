#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code の statusLine。1 行を stdout へ出す。
#
#   📄top · <model> · <dir basename> · <git branch>[*] · <context% left>
#
# shell prompt (starship) が既に出しているもの (時刻・user@host・フルパス) は
# 意図的に繰り返さない。Claude Code 側で薄く描画されるので色も控えめにする。
#
# 📄top は cc-pages の会話のトップページへのリンク (OSC 8)。押すと http://localhost:<port>/s/<session_id>/ が開き、
# cc-pages がその会話のトップページへ送る。footer のバッジ (5 個まで) から溢れたリンクも、Stop フック
# (hooks/footer-links-archive.sh) がそのページの「リンク」の節に残している。狭い pane でも切れないよう先頭に置く。
# 色は付けず下線だけにする。Claude Code は status line の 1 行を dimColor (テーマの inactive 色) で包んで描き、
# footer のバッジ (チケット・PR) も dimColor に下線で描くので、テーマによらずバッジと同じ見え方になる
# (dim を足すとバッジより暗く、色を足すとテーマで見え方が変わる)。
# 出すのは session_id が英数字と - だけで、cc-pages が PATH にあり、CC_PAGES_DISABLE が空のときだけ (フックと同じ見方)。
# port は home-manager が @ccPagesPort@ を dotfiles.ccPages.port (null なら cc-pages の既定の 7777) で埋める
# (home/modules/claude.nix)。
#
# 入力は stdin の JSON。数百 ms ごとに呼ばれるので jq は 1 回にまとめて起動する。
#
# **登録** は ~/.claude/settings.json に書く必要があるが、そのファイルは Claude Code
# 自身が書き換えるため Nix 管理下に置けない。スクリプト本体だけを Nix が配置し、
# 登録は nix/scripts/bootstrap-claude-statusline.sh が行う。フックと同じ切り分け。
#
# 途中で失敗しても statusLine が消えるだけで済むよう set -e は付けない。
#
# Windows の Claude Code では、同じ 1 行を出す Rust の写し (win/runner/src/hooks/statusline.rs。Git Bash に jq が無いため) が動く。
# ここを直したら、そちらも同じに直す (win-runner の CI が、同じ入力でこの script と突き合わせる)。
set -uo pipefail

RESET=$'\033[0m'
C_MODEL=$'\033[2m'     # dim
C_DIR=$'\033[2;36m'    # dim cyan
C_BRANCH=$'\033[2;33m' # dim yellow
C_CTX=$'\033[2;32m'    # dim green
C_SEP=$'\033[2;90m'    # dim gray
C_LINK=$'\033[4m'      # underline only (📄top。footer のバッジと同じ見え方。上記)

# process substitution の中の jq がこのスクリプトの stdin をそのまま読む。
# 値の中の制御文字を空白にしてから US (\x1f) でつなぐ。区切りが空白類 (タブ) だと、read は空の値の
# 並びを 1 つの区切りにまとめ、後ろの値が前の欄にずれる (会話の始めの remaining_percentage は空)。
model=""
cwd=""
remaining=""
session_id=""
IFS=$'\x1f' read -r model cwd remaining session_id < <(
  jq -r '[
    .model.display_name // "",
    .workspace.current_dir // .cwd // "",
    (.context_window.remaining_percentage // "" | tostring),
    .session_id // ""
  ] | map(tostring | gsub("[[:cntrl:]]"; " ")) | join("\u001f")' 2>/dev/null
)

dir_name=""
[[ -n ${cwd} ]] && dir_name="$(basename "${cwd}")"

branch=""
if [[ -n ${cwd} ]] && git -C "${cwd}" --no-optional-locks rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  branch="$(git -C "${cwd}" --no-optional-locks branch --show-current 2>/dev/null)"
  [[ -z ${branch} ]] && branch="$(git -C "${cwd}" --no-optional-locks rev-parse --short HEAD 2>/dev/null)"
  if [[ -n ${branch} ]] && [[ -n "$(git -C "${cwd}" --no-optional-locks status --porcelain 2>/dev/null)" ]]; then
    branch="${branch}*"
  fi
fi

# 数値でないときに printf がエラーを吐かないよう、確かめてから整形する
ctx=""
if [[ ${remaining} =~ ^[0-9]+(\.[0-9]+)?$ ]]; then
  ctx="$(printf '%.0f%% left' "${remaining}")"
fi

# Antigravity (agy) の compact-guard 用に、session_id ごとの残量 % を state ファイルへ控える。
# 失敗しても statusLine 出力には影響させない (最小 PATH 環境でもエラーを出さない)。
if [[ ${session_id} =~ ^[A-Za-z0-9-]+$ && ${remaining} =~ ^[0-9]+(\.[0-9]+)?$ ]] \
  && type -P mkdir &>/dev/null && type -P mv &>/dev/null; then
  state_root="${XDG_STATE_HOME:-}"
  if [[ ${state_root} != /* ]]; then
    state_root="${HOME}/.local/state"
  fi
  # dotfiles-ref.LINT.IfChange(agy-context-cache)
  cache_dir="${state_root}/pjp/agy-context"
  # JSON の数値は先頭ゼロ (07 等) を許さないため整数部だけ正規化する
  rem_int="${remaining%%.*}"
  rem_int="${rem_int#"${rem_int%%[!0]*}"}"
  [[ -z ${rem_int} ]] && rem_int="0"
  if [[ ${remaining} == *.* ]]; then
    rem_json="${rem_int}.${remaining#*.}"
  else
    rem_json="${rem_int}"
  fi
  now_ts=""
  printf -v now_ts '%(%s)T' -1 2>/dev/null || now_ts=""
  if [[ ${now_ts} =~ ^[0-9]+$ ]] && mkdir -p "${cache_dir}" 2>/dev/null; then
    tmp_cache="${cache_dir}/.tmp-${session_id}-$$"
    if printf '{"session_id":"%s","remaining_percentage":%s,"updated_at":%s}\n' \
      "${session_id}" "${rem_json}" "${now_ts}" >"${tmp_cache}" 2>/dev/null; then
      mv -f "${tmp_cache}" "${cache_dir}/${session_id}.json" 2>/dev/null || rm -f "${tmp_cache}" 2>/dev/null || true
    fi
    # dotfiles-ref.LINT.ThenChange(win/runner/src/hooks/statusline.rs:agy-context-cache, nix/pkgs/pjp-tools/crates/pjp-hc-hub/src/compact_guard/mod.rs:agy-context-cache)
    # 1 時間ごとに 7 日以上前の残量キャッシュと古い一時ファイルを掃除する
    gc_marker="${cache_dir}/.last-gc"
    last_gc=0
    if [[ -r ${gc_marker} ]]; then
      read -r last_gc <"${gc_marker}" 2>/dev/null || last_gc=0
      [[ ${last_gc} =~ ^[0-9]+$ ]] || last_gc=0
    fi
    if ((now_ts - last_gc >= 3600)); then
      printf '%s\n' "${now_ts}" >"${gc_marker}" 2>/dev/null || true
      if type -P find &>/dev/null; then
        find "${cache_dir}" -maxdepth 1 -type f \( -name '*.json' -mtime +7 -o -name '.tmp-*' -mmin +60 \) -delete 2>/dev/null || true
      fi
    fi
  fi
fi

# cc-pages の会話のトップページへの入口。OSC 8 は ESC ]8;;<URL> BEL <文字> ESC ]8;; BEL
top=""
if [[ ${session_id} =~ ^[A-Za-z0-9-]+$ && -z ${CC_PAGES_DISABLE:-} ]] && type -P cc-pages &>/dev/null; then
  top=$'\033]8;;'"http://localhost:@ccPagesPort@/s/${session_id}/"$'\a'"${C_LINK}📄top${RESET}"$'\033]8;;\a'
fi

segments=()
[[ -n ${top} ]] && segments+=("${top}")
[[ -n ${model} ]] && segments+=("${C_MODEL}${model}${RESET}")
[[ -n ${dir_name} ]] && segments+=("${C_DIR}${dir_name}${RESET}")
[[ -n ${branch} ]] && segments+=("${C_BRANCH}${branch}${RESET}")
[[ -n ${ctx} ]] && segments+=("${C_CTX}${ctx}${RESET}")

sep="${C_SEP} · ${RESET}"

out=""
for i in "${!segments[@]}"; do
  if [[ ${i} -eq 0 ]]; then
    out="${segments[i]}"
  else
    out="${out}${sep}${segments[i]}"
  fi
done

printf '%s' "${out}"
