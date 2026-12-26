#!/usr/bin/env bash
# shellcheck shell=bash
#
# 3 エージェント (Claude Code・Antigravity `agy`・Codex CLI) × 2 OS (Linux・Windows) の
# パリティ宣言マトリクス (`nix/tests/agent-parity-matrix.toml`) のスキーマ整合と、
# Linux 側の実物 (hook 入口・bootstrap スクリプト・home-manager module・pjp-render) との双方向照合を行う。
#
#   bash nix/tests/agent-parity-matrix.test.sh [<nix のパス>]
#
# flake の checks (`agent-parity-matrix-test`) が Nix のサンドボックスで流す。使うのは bash・yq (yq-go)・jq・coreutils。
#
# ## 確かめること
#
#   - `nix/tests/agent-parity-matrix.toml` のスキーマ (schema_version=1・valid_statuses・id 重複なし・
#     全 6 セル完備・supported 以外の reason 必須・hooks の有効セルの events 必須・非有効セルの events なし)
#   - `nix/files/claude/hooks/*.sh` (`bash-hooks.sh` 除く) の全 hook ファイルがマトリクスに宣言されていること
#   - Linux Claude Code (`bash-hooks.sh` のイベント別 hook 集合 + `bootstrap-claude-hook.sh` の直接登録と
#     `op-reason`/`ask-reason` 条件登録) とマトリクス `linux.claude` 列の双方向完全一致
#   - Linux Antigravity (`agy-hooks.sh` のイベント別 hook 集合 + `bootstrap-agy-hooks.sh` の `guards`/`nudges`/
#     `compact-guard`/`op-reason`/`ask-reason` + `agy.nix` の配布集合) とマトリクス `linux.agy` 列の双方向完全一致
#   - Linux Codex CLI (`codex-hooks.sh` のイベント別 hook 集合 + `bootstrap-codex-hooks.sh` の `guards`/`nudges`/
#     `op-reason`/`ask-reason` + `codex.nix` の配布集合) とマトリクス `linux.codex` 列の双方向完全一致
#   - マトリクス `[[workarounds]]` の全項目について、Linux 側 3 列の宣言状態と実物コードの契約が一致すること

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
nix_dir=${1:-${here}/..}
matrix=${nix_dir}/tests/agent-parity-matrix.toml

pass=0
fail=0
failed=()
ok() {
  pass=$((pass + 1))
  echo "  ok   $1"
}
ng() {
  fail=$((fail + 1))
  failed+=("$1")
  echo "  FAIL $1"
  if [[ -n ${2:-} ]]; then
    echo "       ${2//$'\n'/$'\n'       }"
  fi
}
is() {
  if [[ $2 == "$3" ]]; then
    ok "$1"
  else
    ng "$1" "得たもの: ${2}"$'\n'"期待:     ${3}"
  fi
}

if ! command -v yq >/dev/null 2>&1; then
  echo "ERROR: yq (yq-go) が見つかりません (nix develop ./nix の中で流してください)" >&2
  exit 1
fi
if ! command -v jq >/dev/null 2>&1; then
  echo "ERROR: jq が見つかりません" >&2
  exit 1
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/agent-parity-matrix-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

json=${work}/matrix.json
if ! yq -p toml -o json "${matrix}" >"${json}"; then
  echo "ERROR: ${matrix} を TOML として読めません" >&2
  exit 1
fi

echo "== 1. マトリクス TOML のスキーマ検証"

is "schema_version は 1" "$(jq -r '.schema_version' "${json}")" "1"
is "valid_statuses は 4 語彙" \
  "$(jq -c '.valid_statuses | sort' "${json}")" \
  '["intentional_gap","not_applicable","supported","workaround"]'

schema_errs=$(jq -r '
  (.valid_statuses) as $valid
  | def check_entry($kind):
      . as $e
      | (if ($e.id | type) != "string" or $e.id == "" then ["\($kind): id が空"] else [] end)
      + (if ($e.summary | type) != "string" or $e.summary == "" then ["\($kind).\($e.id): summary が空"] else [] end)
      + ([
          ["linux","claude"], ["linux","agy"], ["linux","codex"],
          ["win","claude"],   ["win","agy"],   ["win","codex"]
        ][] as [$os, $ag]
        | ($e[$os][$ag]) as $cell
        | if ($cell | type) != "object" then
            ["\($kind).\($e.id).\($os).\($ag): セルが無い"]
          else
            (if ($cell.status | type) != "string" or (($valid | index($cell.status)) == null) then
               ["\($kind).\($e.id).\($os).\($ag): 不正な status=\($cell.status)"]
             else [] end)
            + (if ($cell.status == "workaround" or $cell.status == "intentional_gap" or $cell.status == "not_applicable")
                  and (($cell.reason | type) != "string" or ($cell.reason | length) == 0) then
                 ["\($kind).\($e.id).\($os).\($ag): status=\($cell.status) には reason が必須"]
               else [] end)
            + (if $kind == "hooks" then
                 if ($cell.status == "supported" or $cell.status == "workaround") then
                   if ($cell.events | type) != "array" or ($cell.events | length) == 0 then
                     ["\($kind).\($e.id).\($os).\($ag): 有効 hook には events が必須"]
                   else [] end
                 else
                   if ($cell.events // []) != [] then
                     ["\($kind).\($e.id).\($os).\($ag): status=\($cell.status) なのに events が設定されている"]
                   else [] end
                 end
               else [] end)
          end);
  (if (.hooks | type) != "array" or (.hooks | length) == 0 then ["hooks が空"] else [] end)
  + (if (.workarounds | type) != "array" or (.workarounds | length) == 0 then ["workarounds が空"] else [] end)
  + ([.hooks[].id] | group_by(.) | map(select(length > 1) | "hooks.id 重複: \(.[0])"))
  + ([.workarounds[].id] | group_by(.) | map(select(length > 1) | "workarounds.id 重複: \(.[0])"))
  + ([.hooks[] | check_entry("hooks")[]])
  + ([.workarounds[] | check_entry("workarounds")[]])
  | .[]
' "${json}")
is "全エントリの 6 セル・語彙・reason・events がスキーマに適合する" "${schema_errs}" ""

echo "== 2. Linux 実物ファイルの網羅性と hook 集合の抽出"

bash_hooks_sh=${nix_dir}/files/claude/hooks/bash-hooks.sh
agy_hooks_sh=${nix_dir}/files/agy/hooks/agy-hooks.sh
codex_hooks_sh=${nix_dir}/files/codex/hooks/codex-hooks.sh
boot_claude=${nix_dir}/scripts/bootstrap-claude-hook.sh
boot_agy=${nix_dir}/scripts/bootstrap-agy-hooks.sh
boot_codex=${nix_dir}/scripts/bootstrap-codex-hooks.sh
mod_agy=${nix_dir}/home/modules/agy.nix
mod_codex=${nix_dir}/home/modules/codex.nix

# nix/files/claude/hooks/*.sh (bash-hooks.sh を除く) がすべてマトリクス [[hooks]] に宣言されているか
disk_hooks=$(
  for f in "${nix_dir}"/files/claude/hooks/*.sh; do
    base=$(basename -- "${f}" .sh)
    [[ ${base} == bash-hooks ]] && continue
    printf '%s\n' "${base}"
  done | LC_ALL=C sort -u
)
undeclared_disk=$(
  jq -r --arg disk "${disk_hooks}" '
    ($disk | split("\n") | map(select(. != ""))) as $d
    | [.hooks[].id] as $m
    | $d - $m | .[]
  ' "${json}"
)
is "nix/files/claude/hooks/*.sh の全ファイルがマトリクスに宣言されている" "${undeclared_disk}" ""

# 引数: <pair 行 (hook_id\tevent) を標準入力から受け、{hook_id: [sorted unique events]} の JSON へ畳む>
pairs_to_map() {
  jq -R -s '
    split("\n")
    | map(select(. != "") | split("\t"))
    | reduce .[] as [$k, $ev] ({}; .[$k] = ((.[$k] // []) + [$ev] | unique))
  '
}

# マトリクスから指定エージェント (claude|agy|codex) の linux 列で有効な {hook_id: [sorted unique events]} を得る
matrix_linux_map() {
  local agent=$1
  jq -cS --arg ag "${agent}" '
    [
      .hooks[]
      | select(.linux[$ag].status == "supported" or .linux[$ag].status == "workaround")
      | {key: .id, value: (.linux[$ag].events | unique)}
    ] | from_entries
  ' "${json}"
}

# <file> の awk 抽出: bash の配列代入 <var>=( ... ) の要素を 1 行ずつ出す
extract_bash_array() {
  local file=$1 var=$2
  awk -v var="${var}" '
    $0 ~ ("^[[:space:]]*" var "=\\(") {
      in_arr = 1
      sub("^[[:space:]]*" var "=\\(", "")
    }
    in_arr {
      line = $0
      sub(/#.*$/, "", line)
      if (index(line, ")") > 0) {
        sub(/\).*/, "", line)
        in_arr = 0
      }
      n = split(line, a, /[[:space:]]+/)
      for (i = 1; i <= n; i++) {
        if (a[i] != "") print a[i]
      }
    }
  ' "${file}"
}

# <file> の Nix リスト <var> = [ ... ]; の "..." 要素 (.sh を除き bash-hooks も除く) を 1 行ずつ出す
extract_nix_hook_list() {
  local file=$1 var=$2
  awk -v var="${var}" '
    $0 ~ ("^[[:space:]]*" var "[[:space:]]*=[[:space:]]*\\[") { in_list = 1; next }
    in_list && /^[[:space:]]*\];/ { in_list = 0; next }
    in_list {
      line = $0
      sub(/#.*$/, "", line)
      if (match(line, /"[^"]+\.sh"/)) {
        s = substr(line, RSTART + 1, RLENGTH - 5)
        if (s != "bash-hooks") print s
      }
    }
  ' "${file}"
}

# <file> の dotfiles_agent_prepare 内の case ${dotfiles_hook_event}:${dotfiles_in_tool[0]} in から
# (hook_name \t event) を抽出する (agy-hooks.sh / codex-hooks.sh 共通)
extract_agent_entry_pairs() {
  local file=$1
  awk '
    /case \$\{dotfiles_hook_event\}:\$\{dotfiles_in_tool\[0\]\} in/ { in_case = 1; next }
    in_case && /^[[:space:]]*esac/ { in_case = 0; next }
    !in_case { next }
    /^[[:space:]]*(PreToolUse|PostToolUse):/ {
      line = $0
      sub(/^[[:space:]]*/, "", line)
      if (match(line, /^(PreToolUse|PostToolUse):/)) {
        ev = substr(line, RSTART, RLENGTH - 1)
      }
    }
    /dotfiles_hook_names\+?=\(/ {
      line = $0
      sub(/^.*dotfiles_hook_names\+?=\(/, "", line)
      sub(/\).*/, "", line)
      n = split(line, a, /[[:space:]]+/)
      for (i = 1; i <= n; i++) {
        if (a[i] != "" && ev != "") printf "%s\t%s\n", a[i], ev
      }
    }
  ' "${file}"
}

echo "== 3. linux.claude の実物照合"

# bash-hooks.sh の claude アームから hook 名を抽出
claude_pre_entry=$(
  awk '
    /^[[:space:]]*claude:PreToolUse\)/ { in_arm = 1; next }
    in_arm && /^[[:space:]]*;;/ { in_arm = 0; next }
    in_arm { print }
  ' "${bash_hooks_sh}" | awk '
    /dotfiles_hook_names=\(/ { in_arr = 1; sub(/^.*dotfiles_hook_names=\(/, "") }
    in_arr {
      line = $0
      if (index(line, ")") > 0) { sub(/\).*/, "", line); in_arr = 0 }
      n = split(line, a, /[[:space:]]+/)
      for (i = 1; i <= n; i++) if (a[i] != "") print a[i]
    }
  '
)
claude_post_entry=$(
  awk '
    /^[[:space:]]*claude:PostToolUse \| claude:PostToolUseFailure\)/ {
      line = $0
      sub(/^.*dotfiles_hook_names=\(/, "", line)
      sub(/\).*/, "", line)
      n = split(line, a, /[[:space:]]+/)
      for (i = 1; i <= n; i++) if (a[i] != "") print a[i]
    }
  ' "${bash_hooks_sh}"
)

# bootstrap-claude-hook.sh が Pre/Post/PostFailure の入口を登録し、bash_singles が PreToolUse 並びと一致すること
for ev in PreToolUse PostToolUse PostToolUseFailure; do
  if grep -Fqx "register_entry ${ev}" "${boot_claude}"; then
    ok "bootstrap-claude-hook.sh が register_entry ${ev} を呼ぶ"
  else
    ng "bootstrap-claude-hook.sh が register_entry ${ev} を呼ぶ" "行が見つからない"
  fi
done
claude_singles=$(extract_bash_array "${boot_claude}" bash_singles | LC_ALL=C sort -u)
claude_pre_sorted=$(printf '%s\n' "${claude_pre_entry}" | LC_ALL=C sort -u)
is "bootstrap-claude-hook.sh の bash_singles が bash-hooks.sh の PreToolUse 集合と一致する" \
  "${claude_singles}" "${claude_pre_sorted}"

# bootstrap-claude-hook.sh の直接登録 + 入口 + 条件付き外部 hook を全部合算してマップ化
actual_linux_claude=$(
  {
    while IFS= read -r h; do
      [[ -n ${h} ]] && printf '%s\tPreToolUse\n' "${h}"
    done <<<"${claude_pre_entry}"
    while IFS= read -r h; do
      [[ -n ${h} ]] || continue
      printf '%s\tPostToolUse\n' "${h}"
      printf '%s\tPostToolUseFailure\n' "${h}"
    done <<<"${claude_post_entry}"
    # register <event> "<matcher>" "<if>" "${var}" [async]
    awk '
      /^[a-z_]+="\$\{hooks_dir\}\/[^"]+\.sh"$/ {
        eq = index($0, "=")
        v = substr($0, 1, eq - 1)
        val = substr($0, eq + 1)
        sub(/^"\$\{hooks_dir\}\//, "", val)
        sub(/\.sh"$/, "", val)
        vars[v] = val
        next
      }
      /^register / {
        line = $0
        sub(/^register[[:space:]]+/, "", line)
        ev = line
        sub(/[[:space:]].*$/, "", ev)
        if (match(line, /"\$\{[a-z_]+\}"/)) {
          v = substr(line, RSTART + 3, RLENGTH - 5)
          if (v in vars) printf "%s\t%s\n", vars[v], ev
        }
      }
    ' "${boot_claude}"
    # 条件付き外部 hook: op-reason-ssh-hook (PreToolUse)
    # shellcheck disable=SC2016 # jq 内の $cmd をリテラル一致で探す
    if grep -Fq '.hooks.PreToolUse += [{matcher: "Bash", hooks: [{type: "command", command: $cmd, args: ["--hook", "claude"], timeout: 10}]}]' "${boot_claude}"; then
      printf 'op-reason-ssh-hook\tPreToolUse\n'
    fi
    # 条件付き外部 hook: ask-reason-hook (PreToolUse / PostToolUse / PostToolUseFailure)
    for ev in PreToolUse PostToolUse PostToolUseFailure; do
      if grep -Fq "| sync(\"${ev}\")" "${boot_claude}"; then
        printf 'ask-reason-hook\t%s\n' "${ev}"
      fi
    done
    # ハブ向け子完了通知監視: child-watch (Stop)
    if grep -Fq 'sync_child_watch_hook' "${boot_claude}" && grep -Fq '"child-watch", "stop", "--agent", "claude"' "${boot_claude}"; then
      printf 'child-watch\tStop\n'
    fi
  } | pairs_to_map | jq -cS .
)
want_linux_claude=$(matrix_linux_map claude)
is "linux.claude の実物 hook・イベント集合がマトリクスと完全一致する" "${actual_linux_claude}" "${want_linux_claude}"

echo "== 4. linux.agy の実物照合"

for ev in PreToolUse PostToolUse PreInvocation; do
  if grep -Fq "\" ${ev} agy\"" "${boot_agy}"; then
    ok "bootstrap-agy-hooks.sh が dotfiles-hooks に ${ev} agy を登録する"
  else
    ng "bootstrap-agy-hooks.sh が dotfiles-hooks に ${ev} agy を登録する" "行が見つからない"
  fi
done

agy_entry_pairs=$(extract_agent_entry_pairs "${agy_hooks_sh}")
agy_entry_names=$(cut -f1 <<<"${agy_entry_pairs}" | LC_ALL=C sort -u)
agy_boot_names=$(
  {
    extract_bash_array "${boot_agy}" guards
    extract_bash_array "${boot_agy}" nudges
  } | sed 's/\.sh$//' | LC_ALL=C sort -u
)
agy_mod_names=$(
  {
    extract_nix_hook_list "${mod_agy}" guardScripts
    extract_nix_hook_list "${mod_agy}" nudgeScripts
  } | LC_ALL=C sort -u
)
is "bootstrap-agy-hooks.sh の guards+nudges が agy-hooks.sh の hook 集合と一致する" "${agy_boot_names}" "${agy_entry_names}"
is "agy.nix の guardScripts+nudgeScripts が agy-hooks.sh の hook 集合と一致する" "${agy_mod_names}" "${agy_entry_names}"

actual_linux_agy=$(
  {
    printf '%s\n' "${agy_entry_pairs}"
    if grep -Fq 'compact_guard_key=dotfiles-compact-guard' "${boot_agy}"; then
      if grep -Fq 'cmd_compact_pre=' "${boot_agy}"; then printf 'compact-guard\tPreInvocation\n'; fi
      if grep -Fq 'cmd_compact_stop=' "${boot_agy}"; then printf 'compact-guard\tStop\n'; fi
    fi
    if grep -Fq 'child_watch_key=dotfiles-child-watch' "${boot_agy}"; then
      if grep -Fq 'cmd_child_watch_stop=' "${boot_agy}"; then printf 'child-watch\tStop\n'; fi
    fi
    if grep -Fq '"dotfiles-op-reason"' "${boot_agy}" && grep -Fq -- '--hook agy' "${boot_agy}"; then
      printf 'op-reason-ssh-hook\tPreToolUse\n'
    fi
    if grep -Fq 'ask_key=dotfiles-ask-reason' "${boot_agy}" && grep -Fq 'hook agy' "${boot_agy}"; then
      # shellcheck disable=SC2016 # jq 内の変数をリテラル一致で探す
      if grep -Fq '$ask_pre_timeout' "${boot_agy}"; then printf 'ask-reason-hook\tPreToolUse\n'; fi
      # shellcheck disable=SC2016 # jq 内の変数をリテラル一致で探す
      if grep -Fq '$ask_post_timeout' "${boot_agy}"; then printf 'ask-reason-hook\tPostToolUse\n'; fi
    fi
  } | pairs_to_map | jq -cS .
)
want_linux_agy=$(matrix_linux_map agy)
is "linux.agy の実物 hook・イベント集合がマトリクスと完全一致する" "${actual_linux_agy}" "${want_linux_agy}"

echo "== 5. linux.codex の実物照合"

for ev in PreToolUse PostToolUse; do
  if grep -Fq "entry_group ${ev} " "${boot_codex}"; then
    ok "bootstrap-codex-hooks.sh が entry_group ${ev} を登録する"
  else
    ng "bootstrap-codex-hooks.sh が entry_group ${ev} を登録する" "行が見つからない"
  fi
done

codex_entry_pairs=$(extract_agent_entry_pairs "${codex_hooks_sh}")
codex_entry_names=$(cut -f1 <<<"${codex_entry_pairs}" | LC_ALL=C sort -u)
codex_boot_names=$(
  {
    extract_bash_array "${boot_codex}" guards
    extract_bash_array "${boot_codex}" nudges
  } | sed 's/\.sh$//' | LC_ALL=C sort -u
)
codex_mod_names=$(
  {
    extract_nix_hook_list "${mod_codex}" guardScripts
    extract_nix_hook_list "${mod_codex}" nudgeScripts
  } | LC_ALL=C sort -u
)
is "bootstrap-codex-hooks.sh の guards+nudges が codex-hooks.sh の hook 集合と一致する" "${codex_boot_names}" "${codex_entry_names}"
is "codex.nix の guardScripts+nudgeScripts が codex-hooks.sh の hook 集合と一致する" "${codex_mod_names}" "${codex_entry_names}"

actual_linux_codex=$(
  {
    printf '%s\n' "${codex_entry_pairs}"
    # shellcheck disable=SC2016 # script 内の変数展開文字列をリテラル一致で探す
    if grep -Fq -- '--hook codex' "${boot_codex}" && grep -Fq 'other_group Bash "${cmd_op_hook}"' "${boot_codex}"; then
      printf 'op-reason-ssh-hook\tPreToolUse\n'
    fi
    if grep -Fq 'hook codex' "${boot_codex}"; then
      # shellcheck disable=SC2016 # script 内の変数展開文字列をリテラル一致で探す
      if grep -Fq 'other_group "${ask_matcher}" "${cmd_ask_hook}" "${ask_pre_timeout}"' "${boot_codex}"; then
        printf 'ask-reason-hook\tPreToolUse\n'
      fi
      # shellcheck disable=SC2016 # script 内の変数展開文字列をリテラル一致で探す
      if grep -Fq 'other_group "${ask_matcher}" "${cmd_ask_hook}" "${ask_post_timeout}"' "${boot_codex}"; then
        printf 'ask-reason-hook\tPostToolUse\n'
      fi
    fi
    if grep -Fq 'cmd_child_watch_stop="pjp hub child-watch stop --agent codex"' "${boot_codex}" && grep -Fq '.hooks.Stop =' "${boot_codex}"; then
      printf 'child-watch\tStop\n'
    fi
  } | pairs_to_map | jq -cS .
)
want_linux_codex=$(matrix_linux_map codex)
is "linux.codex の実物 hook・イベント集合がマトリクスと完全一致する" "${actual_linux_codex}" "${want_linux_codex}"

echo "== 6. Linux 側の機能・回避策 ([[workarounds]]) の契約照合"

# マトリクスで宣言された全 workaround ID を確実に網羅する (未検証の追加を落とす)
expected_workarounds='["agy-nudge-preinvocation-inject","agy-skill-list-budget","codex-apply-patch-translation","codex-claude-md-fallback","disable-model-invocation-workaround","hook-batch-entry","skill-read-emulation","skill-visibility-control","statusline","win-agy-unquoted-cmd-path","windows-powershell-shell-hooks"]'
actual_workaround_ids=$(jq -c '[.workarounds[].id] | sort' "${json}")
is "マトリクスの workarounds ID 集合がテスト対象と一致する" "${actual_workaround_ids}" "${expected_workarounds}"

# workaround の linux 3 列の status ("<claude>,<agy>,<codex>") を返す
w_linux_status() {
  jq -r --arg id "$1" '.workarounds[] | select(.id == $id) | "\(.linux.claude.status),\(.linux.agy.status),\(.linux.codex.status)"' "${json}"
}

# 6-1. statusline
st_claude=missing
st_agy=missing
st_codex=absent
grep -Fq '.statusLine = {' "${nix_dir}/scripts/bootstrap-claude-statusline.sh" && st_claude=present
grep -Fq '.statusLine = {' "${nix_dir}/scripts/bootstrap-agy-settings.sh" && st_agy=present
if grep -Fq 'statusLine' "${nix_dir}/scripts/bootstrap-codex-config.sh" || grep -Fq 'statusLine' "${mod_codex}"; then
  st_codex=present
fi
is "statusline: Linux 実物 (Claude/agy あり・Codex なし)" "${st_claude},${st_agy},${st_codex}" "present,present,absent"
is "statusline: マトリクス linux 列" "$(w_linux_status statusline)" "supported,supported,intentional_gap"

# 6-2. hook-batch-entry
is "hook-batch-entry: マトリクス linux 列" "$(w_linux_status hook-batch-entry)" "supported,supported,supported"

# 6-3. agy-nudge-preinvocation-inject
if grep -Fq 'dotfiles_agy_inject()' "${agy_hooks_sh}" \
  && grep -Fq 'scratch/dotfiles-nudge.jsonl' "${agy_hooks_sh}" \
  && grep -Fq 'injectSteps' "${agy_hooks_sh}" \
  && grep -Fq '"PreInvocation"' "${boot_agy}"; then
  ok "agy-nudge-preinvocation-inject: agy-hooks.sh と bootstrap-agy-hooks.sh の契約が揃っている"
else
  ng "agy-nudge-preinvocation-inject: 契約が欠けている"
fi
is "agy-nudge-preinvocation-inject: マトリクス linux 列" \
  "$(w_linux_status agy-nudge-preinvocation-inject)" "not_applicable,workaround,not_applicable"

# 6-4. codex-apply-patch-translation
# shellcheck disable=SC2016 # jq 内の $name をリテラル一致で探す
if grep -Fq 'def patch_targets:' "${codex_hooks_sh}" \
  && grep -Fq '$name == "apply_patch"' "${codex_hooks_sh}" \
  && grep -Fq 'apply_patch' "${boot_codex}"; then
  ok "codex-apply-patch-translation: codex-hooks.sh と bootstrap-codex-hooks.sh の契約が揃っている"
else
  ng "codex-apply-patch-translation: 契約が欠けている"
fi
is "codex-apply-patch-translation: マトリクス linux 列" \
  "$(w_linux_status codex-apply-patch-translation)" "not_applicable,not_applicable,workaround"

# 6-5. skill-read-emulation
# shellcheck disable=SC2016 # jq 内の $name をリテラル一致で探す
if grep -Fq '$name == "read_file" or $name == "view_file"' "${agy_hooks_sh}" \
  && grep -Fq 'read_file|view_file' "${boot_agy}" \
  && grep -Fq 'def skill_reads:' "${codex_hooks_sh}"; then
  ok "skill-read-emulation: agy (read_file/view_file) と Codex (skill_reads) の契約が揃っている"
else
  ng "skill-read-emulation: 契約が欠けている"
fi
is "skill-read-emulation: マトリクス linux 列" \
  "$(w_linux_status skill-read-emulation)" "not_applicable,workaround,workaround"

# 6-6. disable-model-invocation-workaround
if grep -Fq 'agents/openai.yaml' "${nix_dir}/lib/agent-render.nix" \
  && grep -Fq 'agents/openai.yaml' "${nix_dir}/pkgs/pjp-tools/crates/pjp-render/src/skill.rs" \
  && grep -Fq 'allow_implicit_invocation: false' "${nix_dir}/pkgs/pjp-tools/crates/pjp-render/src/skill.rs"; then
  ok "disable-model-invocation-workaround: Linux Codex の agents/openai.yaml 生成契約が揃っている"
else
  ng "disable-model-invocation-workaround: Linux Codex の agents/openai.yaml 生成契約が欠けている"
fi
is "disable-model-invocation-workaround: マトリクス linux 列" \
  "$(w_linux_status disable-model-invocation-workaround)" "supported,supported,workaround"

# 6-7. skill-visibility-control
if grep -Fq 'skillOverrides' "${nix_dir}/scripts/bootstrap-claude-skill-overrides.sh" \
  && grep -Fq 'disabledSkills' "${mod_agy}" \
  && grep -Fq 'disabledSkills' "${mod_codex}"; then
  ok "skill-visibility-control: Claude (skillOverrides) と agy/Codex (disabledSkills) の契約が揃っている"
else
  ng "skill-visibility-control: 契約が欠けている"
fi
is "skill-visibility-control: マトリクス linux 列" \
  "$(w_linux_status skill-visibility-control)" "supported,workaround,workaround"

# 6-8. codex-claude-md-fallback
if grep -Fq 'project_doc_fallback_filenames = ["CLAUDE.md"]' "${nix_dir}/scripts/bootstrap-codex-config.sh"; then
  ok "codex-claude-md-fallback: bootstrap-codex-config.sh の契約が揃っている"
else
  ng "codex-claude-md-fallback: bootstrap-codex-config.sh に project_doc_fallback_filenames が無い"
fi
is "codex-claude-md-fallback: マトリクス linux 列" \
  "$(w_linux_status codex-claude-md-fallback)" "not_applicable,not_applicable,workaround"

# 6-9. agy-skill-list-budget
if grep -Fq 'check_list_size()' "${nix_dir}/scripts/bootstrap-agy-skills.sh" \
  && grep -Fq 'check_list_size()' "${nix_dir}/scripts/bootstrap-agent-skills.sh" \
  && grep -Fq 'pub fn list_size(' "${nix_dir}/pkgs/pjp-tools/crates/pjp-render/src/agy.rs" \
  && grep -Fq 'pub fn topic(' "${nix_dir}/pkgs/pjp-tools/crates/pjp-render/src/agy.rs"; then
  ok "agy-skill-list-budget: agy の一覧サイズ監視と pack 入口化の契約が揃っている"
else
  ng "agy-skill-list-budget: 契約が欠けている"
fi
is "agy-skill-list-budget: マトリクス linux 列" \
  "$(w_linux_status agy-skill-list-budget)" "not_applicable,workaround,not_applicable"

# 6-10. Windows 固有回避策の linux 列はすべて not_applicable
is "windows-powershell-shell-hooks: マトリクス linux 列" \
  "$(w_linux_status windows-powershell-shell-hooks)" "not_applicable,not_applicable,not_applicable"
is "win-agy-unquoted-cmd-path: マトリクス linux 列" \
  "$(w_linux_status win-agy-unquoted-cmd-path)" "not_applicable,not_applicable,not_applicable"

echo
((fail == 0)) || printf '  FAIL %s\n' "${failed[@]}"
echo "pass=${pass} fail=${fail}"
((fail == 0))
