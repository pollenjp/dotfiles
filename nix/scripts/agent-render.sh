#!/usr/bin/env bash
# shellcheck shell=bash
#
# 3 エージェント (claude / agy / codex) 向けの薄い条件ブロックレンダラと skill ビルド補助。
#
# 使い方:
#   agent-render.sh render --agent <claude|agy|codex> [--skill-dir <path>] [--host <条件>] <file|->
#   agent-render.sh targets <SKILL.md>
#   agent-render.sh check <file> [<file>...]
#   agent-render.sh render-rule --agent <claude|agy> --stem <stem> [--host <条件>] <file>
#   agent-render.sh build-skill --agent <claude|agy|codex> --src <dir> --dest <dir> [--skill-dir <path>] [--host <条件>]
#   agent-render.sh host-features [<group.json>]
#
# --host は、このホストで on の条件の名前を空白か , で並べたもの (今は onePassword だけ。全部 off なら空の字 '')。
# <!-- @host: onePassword --> / <!-- @host: !onePassword --> のブロックをこれで出し分ける。--host を渡さずに @host があれば落ちる
# (ホストの値を知らない呼び手が黙ってどちらかに倒さない)。check は on と off の両方で展開して確かめる。
# host-features は、home-manager が書く ~/.local/state/dotfiles/group.json の tools.onePassword から --host に渡す字を出す
# (読めない・無いときは onePassword。厳しい側の文を出す)。
#
# Windows の win/runner/src/agent_render.rs・Nix の nix/lib/agent-render.nix と完全に同じ契約・バイト列を出す。
# macOS の /bin/bash (3.2) と BSD awk / GNU awk の両方で動くよう、gawk 拡張・連想配列・mapfile は使わない。

set -eu -o pipefail

usage() {
  cat <<'EOS'
3 エージェント (claude / agy / codex) 向けの条件ブロックレンダラ。

使い方:
  agent-render.sh render --agent <claude|agy|codex> [--skill-dir <path>] [--host <条件>] <file|->
  agent-render.sh targets <SKILL.md>
  agent-render.sh check <file> [<file>...]
  agent-render.sh render-rule --agent <claude|agy> --stem <stem> [--host <条件>] <file>
  agent-render.sh build-skill --agent <claude|agy|codex> --src <dir> --dest <dir> [--skill-dir <path>] [--host <条件>]
  agent-render.sh host-features [<group.json>]

  --host: このホストで on の条件 (onePassword) を空白か , で並べる。全部 off なら ''。省くと @host のブロックで落ちる
EOS
}

die() {
  printf 'ERROR: %s\n' "$*" >&2
  exit 1
}

validate_agent() {
  case $1 in
    claude | agy | codex) return 0 ;;
    *) die "未知のエージェント名です: $1 (claude / agy / codex)" ;;
  esac
}

# --host の値を確かめ、空白 1 つで区切った並びにして返す (未知の条件なら落ちる)
normalize_host() {
  local raw=$1 tok out="" toks=()
  read -r -a toks <<<"${raw//,/ }"
  for tok in ${toks[@]+"${toks[@]}"}; do
    case ${tok} in
      onePassword) ;;
      *) die "--host に未知の条件があります: ${tok} (onePassword)" ;;
    esac
    out="${out:+${out} }${tok}"
  done
  printf '%s' "${out}"
}

host_features() {
  local file=${1:-${HOME}/.local/state/dotfiles/group.json} json=""
  # group.json は Nix の builtins.toJSON が書く 1 行 (空白なし)。読めない・tools.onePassword が無いときは厳しい側 (on)
  if json=$(cat -- "${file}" 2>/dev/null) && [[ ${json} == *'"onePassword":false'* ]]; then
    printf '\n'
  else
    printf 'onePassword\n'
  fi
}

normalize_skill_dir() {
  local raw=$1 s
  s="${raw//\\//}"
  if [[ ${s} == '//?/UNC/'* ]]; then
    s="//${s#'//?/UNC/'}"
  elif [[ ${s} == '//?/'* ]]; then
    s="${s#'//?/'}"
  fi
  while [[ ${#s} -gt 1 && ${s} == */ ]]; do
    s="${s%/}"
  done
  printf '%s' "${s}"
}

render_file() {
  # $4: --host の値 (normalize_host 済み)。$5: --host を渡されたら 1
  local agent=$1 skill_dir=$2 input=$3 host=${4:-} host_given=${5:-0} norm_sd=""
  validate_agent "${agent}"
  if [[ -n ${skill_dir} ]]; then
    norm_sd=$(normalize_skill_dir "${skill_dir}")
  fi
  local awk_prog
  # shellcheck disable=SC2016
  awk_prog='
function trim_ws(s) {
  sub(/^[ \t]+/, "", s)
  sub(/[ \t]+$/, "", s)
  return s
}

function replace_all(s, needle, repl,    out, pos, nlen) {
  if (needle == "") return s
  nlen = length(needle)
  out = ""
  while ((pos = index(s, needle)) > 0) {
    out = out substr(s, 1, pos - 1) repl
    s = substr(s, pos + nlen)
  }
  return out s
}

function is_fence_open(line,    s, ch, cnt, i, rest) {
  s = line
  sub(/^ {0,3}/, "", s)
  if (length(s) < 3) return 0
  ch = substr(s, 1, 1)
  if (ch != "`" && ch != "~") return 0
  cnt = 0
  for (i = 1; i <= length(s); i++) {
    if (substr(s, i, 1) == ch) cnt++
    else break
  }
  if (cnt < 3) return 0
  rest = substr(s, cnt + 1)
  if (ch == "`" && index(rest, "`") > 0) return 0
  open_ch = ch
  open_len = cnt
  return 1
}

function is_fence_close(line, fch, flen,    s, cnt, i, rest) {
  s = line
  sub(/^ {0,3}/, "", s)
  cnt = 0
  for (i = 1; i <= length(s); i++) {
    if (substr(s, i, 1) == fch) cnt++
    else break
  }
  if (cnt < flen) return 0
  rest = substr(s, cnt + 1)
  return (rest ~ /^[ \t]*$/)
}

function parse_list(raw, lno,    n, i, tok, hit, count) {
  gsub(/,/, " ", raw)
  n = split(raw, parts, /[ \t]+/)
  hit = 0
  count = 0
  for (i = 1; i <= n; i++) {
    tok = parts[i]
    if (tok == "") continue
    if (tok != "claude" && tok != "agy" && tok != "codex") {
      printf "ERROR: %d 行目: 未知のエージェント名 \x27%s\x27\n", lno, tok > "/dev/stderr"
      err = 1
      return -1
    }
    count++
    if (tok == target) hit = 1
  }
  if (count == 0) {
    printf "ERROR: %d 行目: エージェント名が指定されていません\n", lno > "/dev/stderr"
    err = 1
    return -1
  }
  return hit
}

function parse_host(raw, lno,    n, i, cnt, tok) {
  gsub(/,/, " ", raw)
  n = split(raw, hparts, /[ \t]+/)
  cnt = 0
  for (i = 1; i <= n; i++) {
    if (hparts[i] == "") continue
    cnt++
    tok = hparts[i]
  }
  if (cnt == 0) {
    printf "ERROR: %d 行目: ホストの条件が指定されていません\n", lno > "/dev/stderr"
    err = 1
    return -1
  }
  if (cnt > 1) {
    printf "ERROR: %d 行目: ホストの条件は 1 つだけ書けます\n", lno > "/dev/stderr"
    err = 1
    return -1
  }
  host_neg = 0
  host_name = tok
  if (substr(tok, 1, 1) == "!") {
    host_neg = 1
    host_name = substr(tok, 2)
  }
  if (host_name != "onePassword") {
    printf "ERROR: %d 行目: 未知のホストの条件 \x27%s\x27 (onePassword のみ指定できます)\n", lno, host_name > "/dev/stderr"
    err = 1
    return -1
  }
  return 1
}

function has_boundary(s,    c) {
  if (s == "") return 1
  c = substr(s, 1, 1)
  return (c == " " || c == "\t" || c == ":")
}

BEGIN {
  in_fence = 0
  fence_ch = ""
  fence_len = 0
  in_block = 0
  block_host = 0
  matched = 0
  active = 1
  seen_else = 0
  out_n = 0
  err = 0
}

{
  sub(/\r$/, "")
  line = $0

  if (in_fence) {
    if (is_fence_close(line, fence_ch, fence_len)) {
      in_fence = 0
      fence_ch = ""
      fence_len = 0
    }
    if (!in_block || active) {
      out_n++
      out_lines[out_n] = line
    }
    next
  }

  if (is_fence_open(line)) {
    in_fence = 1
    fence_ch = open_ch
    fence_len = open_len
    if (!in_block || active) {
      out_n++
      out_lines[out_n] = line
    }
    next
  }

  t = trim_ws(line)
  if (length(t) >= 7 && substr(t, 1, 4) == "<!--" && substr(t, length(t) - 2, 3) == "-->") {
    inner = trim_ws(substr(t, 5, length(t) - 7))
    if (substr(inner, 1, 7) == "@agent:") {
      if (in_block) {
        printf "ERROR: %d 行目: @agent ブロックはネストできません\n", NR > "/dev/stderr"
        err = 1
        exit 1
      }
      hit = parse_list(substr(inner, 8), NR)
      if (hit < 0) exit 1
      in_block = 1
      block_host = 0
      seen_else = 0
      matched = hit
      active = hit
      next
    } else if (substr(inner, 1, 12) == "@elif-agent:") {
      if (!in_block) {
        printf "ERROR: %d 行目: 対応する @agent が無い @elif-agent です\n", NR > "/dev/stderr"
        err = 1
        exit 1
      }
      if (block_host) {
        printf "ERROR: %d 行目: @host ブロックに @elif-agent は書けません\n", NR > "/dev/stderr"
        err = 1
        exit 1
      }
      if (seen_else) {
        printf "ERROR: %d 行目: @else の後に @elif-agent は書けません\n", NR > "/dev/stderr"
        err = 1
        exit 1
      }
      hit = parse_list(substr(inner, 13), NR)
      if (hit < 0) exit 1
      if (matched) {
        active = 0
      } else {
        matched = hit
        active = hit
      }
      next
    } else if (substr(inner, 1, 6) == "@host:") {
      if (parse_host(substr(inner, 7), NR) < 0) exit 1
      if (in_block) {
        printf "ERROR: %d 行目: @host ブロックはネストできません\n", NR > "/dev/stderr"
        err = 1
        exit 1
      }
      if (host_given != 1) {
        printf "ERROR: %d 行目: @host ブロックを展開するホストの値が渡されていません (--host)\n", NR > "/dev/stderr"
        err = 1
        exit 1
      }
      hit = (index(" " host " ", " " host_name " ") > 0) ? 1 : 0
      if (host_neg) hit = 1 - hit
      in_block = 1
      block_host = 1
      seen_else = 0
      matched = hit
      active = hit
      next
    } else if (inner == "@else") {
      if (!in_block) {
        printf "ERROR: %d 行目: 対応する @agent・@host が無い @else です\n", NR > "/dev/stderr"
        err = 1
        exit 1
      }
      if (seen_else) {
        printf "ERROR: %d 行目: @else が重複しています\n", NR > "/dev/stderr"
        err = 1
        exit 1
      }
      active = matched ? 0 : 1
      matched = 1
      seen_else = 1
      next
    } else if (inner == "@end") {
      if (!in_block) {
        printf "ERROR: %d 行目: 対応する @agent・@host が無い @end です\n", NR > "/dev/stderr"
        err = 1
        exit 1
      }
      in_block = 0
      block_host = 0
      seen_else = 0
      matched = 0
      active = 1
      next
    } else if ( \
      (substr(inner, 1, 6) == "@agent" && has_boundary(substr(inner, 7))) || \
      (substr(inner, 1, 11) == "@elif-agent" && has_boundary(substr(inner, 12))) || \
      (substr(inner, 1, 5) == "@host" && has_boundary(substr(inner, 6))) || \
      (substr(inner, 1, 5) == "@else" && has_boundary(substr(inner, 6))) || \
      (substr(inner, 1, 4) == "@end" && has_boundary(substr(inner, 5))) \
    ) {
      printf "ERROR: %d 行目: 不正な条件ディレクティブ構文です: %s\n", NR, t > "/dev/stderr"
      err = 1
      exit 1
    }
  }

  if (!in_block || active) {
    out_n++
    out_lines[out_n] = line
  }
}

END {
  if (err) exit 1
  if (in_block) {
    printf "ERROR: EOF: %s ブロックが @end で閉じられていません\n", (block_host ? "@host" : "@agent") > "/dev/stderr"
    exit 1
  }
  if (skill_dir != "") {
    for (i = 1; i <= out_n; i++) {
      if (index(out_lines[i], "@SKILL_DIR@") > 0) {
        out_lines[i] = replace_all(out_lines[i], "@SKILL_DIR@", skill_dir)
      }
    }
  }
  first_non = 0
  for (i = 1; i <= out_n; i++) {
    if (out_lines[i] != "") {
      first_non = i
      break
    }
  }
  if (first_non == 0) exit 0
  last_non = first_non
  for (i = out_n; i >= first_non; i--) {
    if (out_lines[i] != "") {
      last_non = i
      break
    }
  }
  prev_blank = 0
  for (i = first_non; i <= last_non; i++) {
    is_blank = (out_lines[i] == "")
    if (is_blank && prev_blank) continue
    printf "%s\n", out_lines[i]
    prev_blank = is_blank
  }
}
'
  if [[ ${input} == "-" ]]; then
    awk -v target="${agent}" -v skill_dir="${norm_sd}" -v host="${host}" -v host_given="${host_given}" "${awk_prog}"
  else
    [[ -f ${input} ]] || die "ファイルが見つかりません: ${input}"
    awk -v target="${agent}" -v skill_dir="${norm_sd}" -v host="${host}" -v host_given="${host_given}" "${awk_prog}" "${input}"
  fi
}

targets_file() {
  local file=$1
  [[ -f ${file} ]] || die "ファイルが見つかりません: ${file}"
  awk -v q="'" '
    BEGIN { found_key = 0; err = 0 }
    { sub(/\r$/, "") }
    NR == 1 {
      if ($0 !~ /^---[ \t]*$/) exit 0
      next
    }
    /^---[ \t]*$/ { exit 0 }
    /^[^ \t#]/ {
      in_meta = ($0 ~ /^metadata:[ \t]*(#.*)?$/)
      depth = -1
      next
    }
    !in_meta || /^[ \t]*(#.*)?$/ { next }
    {
      match($0, /^[ \t]*/)
      if (depth < 0) depth = RLENGTH
      if (RLENGTH != depth) next
      v = substr($0, RLENGTH + 1)
      if (v !~ /^pjp-targets:/) next
      found_key = 1
      sub(/^pjp-targets:[ \t]*/, "", v)
      sub(/[ \t]+#.*$/, "", v)
      sub(/[ \t]+$/, "", v)
      if (v ~ /^".*"$/ || v ~ ("^" q ".*" q "$")) v = substr(v, 2, length(v) - 2)
      n = split(v, parts, /[ \t]+/)
      out = ""
      seen = " "
      cnt = 0
      for (i = 1; i <= n; i++) {
        tok = parts[i]
        if (tok == "") continue
        if (tok != "claude" && tok != "agy" && tok != "codex") {
          printf "ERROR: %d 行目: metadata.pjp-targets に未知のエージェント名 \x27%s\x27 があります\n", NR, tok > "/dev/stderr"
          err = 1
          exit 1
        }
        if (index(seen, " " tok " ") > 0) {
          printf "ERROR: %d 行目: metadata.pjp-targets に \x27%s\x27 が重複しています\n", NR, tok > "/dev/stderr"
          err = 1
          exit 1
        }
        seen = seen tok " "
        out = (out == "" ? tok : out " " tok)
        cnt++
      }
      if (cnt == 0) {
        printf "ERROR: %d 行目: metadata.pjp-targets が空です\n", NR > "/dev/stderr"
        err = 1
        exit 1
      }
      print out
      exit 0
    }
    END {
      if (err) exit 1
      if (!found_key) print "claude agy codex"
    }
  ' "${file}"
}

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

convert_rule_to_agy() {
  local src=$1 stem=$2
  local has_fm=0 in_fm=0 in_paths=0 line_no=0
  local line trimmed val item desc="" existing_trigger="" existing_globs=""
  local paths=() body_lines=() first_heading=""
  local fm_closed=0

  while IFS= read -r line || [[ -n ${line} ]]; do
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

build_skill() {
  local agent=$1 src=$2 dest=$3 skill_dir=$4 host=${5:-} host_given=${6:-0}
  validate_agent "${agent}"
  [[ -d ${src} ]] || die "skill ディレクトリが見つかりません: ${src}"
  [[ -f ${src}/SKILL.md ]] || die "SKILL.md が見つかりません: ${src}/SKILL.md"
  if [[ -z ${skill_dir} ]]; then
    skill_dir=$(cd -- "${src}" && pwd -P)
  fi
  mkdir -p "${dest}"
  render_file "${agent}" "${skill_dir}" "${src}/SKILL.md" "${host}" "${host_given}" >"${dest}/SKILL.md"
  if [[ -f ${src}/pjp-env.txt ]]; then
    cp -f "${src}/pjp-env.txt" "${dest}/pjp-env.txt"
  fi
  if [[ -d ${src}/references ]]; then
    local rel f parent
    while IFS= read -r f; do
      [[ -n ${f} ]] || continue
      rel=${f#"${src}/"}
      parent=$(dirname -- "${dest}/${rel}")
      mkdir -p "${parent}"
      if [[ ${rel} == *.md ]]; then
        render_file "${agent}" "${skill_dir}" "${f}" "${host}" "${host_given}" >"${dest}/${rel}"
      else
        cp -f "${f}" "${dest}/${rel}"
      fi
    done < <(find "${src}/references" -type f | sort)
  fi
}

cmd=${1:-}
if [[ -z ${cmd} || ${cmd} == -h || ${cmd} == --help ]]; then
  usage
  exit 0
fi
shift

case ${cmd} in
  render)
    agent=""
    skill_dir=""
    input=""
    host=""
    host_given=0
    while [[ $# -gt 0 ]]; do
      case $1 in
        --agent)
          shift
          [[ $# -gt 0 ]] || die "--agent に値を渡してください"
          agent=$1
          ;;
        --host)
          shift
          [[ $# -gt 0 ]] || die "--host に値を渡してください (全部 off なら '')"
          host=$(normalize_host "$1")
          host_given=1
          ;;
        --skill-dir)
          shift
          [[ $# -gt 0 ]] || die "--skill-dir に値を渡してください"
          skill_dir=$1
          ;;
        -h | --help)
          usage
          exit 0
          ;;
        -*)
          if [[ $1 == "-" && -z ${input} ]]; then
            input="-"
          else
            die "知らないオプション: $1"
          fi
          ;;
        *)
          [[ -z ${input} ]] || die "入力ファイルは 1 つだけです: $1"
          input=$1
          ;;
      esac
      shift
    done
    [[ -n ${agent} ]] || die "--agent を指定してください"
    [[ -n ${input} ]] || die "入力ファイルを指定してください"
    render_file "${agent}" "${skill_dir}" "${input}" "${host}" "${host_given}"
    ;;

  targets)
    [[ $# -eq 1 ]] || die "targets は SKILL.md のパスを 1 つ受けます"
    targets_file "$1"
    ;;

  check)
    [[ $# -ge 1 ]] || die "check は 1 つ以上のファイルを受けます"
    rc=0
    for f in "$@"; do
      for a in claude agy codex; do
        for h in onePassword ''; do
          if ! render_file "${a}" "/dummy" "${f}" "${h}" 1 >/dev/null; then
            printf '  (ファイル: %s, target: %s, host: %s)\n' "${f}" "${a}" "${h:-なし}" >&2
            rc=1
            break 2
          fi
        done
      done
    done
    exit "${rc}"
    ;;

  host-features)
    [[ $# -le 1 ]] || die "host-features は group.json のパスを 1 つまで受けます"
    host_features "${1:-}"
    ;;

  render-rule)
    agent=""
    stem=""
    input=""
    host=""
    host_given=0
    while [[ $# -gt 0 ]]; do
      case $1 in
        --agent)
          shift
          [[ $# -gt 0 ]] || die "--agent に値を渡してください"
          agent=$1
          ;;
        --host)
          shift
          [[ $# -gt 0 ]] || die "--host に値を渡してください (全部 off なら '')"
          host=$(normalize_host "$1")
          host_given=1
          ;;
        --stem)
          shift
          [[ $# -gt 0 ]] || die "--stem に値を渡してください"
          stem=$1
          ;;
        *)
          [[ -z ${input} ]] || die "入力ファイルは 1 つだけです: $1"
          input=$1
          ;;
      esac
      shift
    done
    [[ -n ${input} ]] || die "入力ファイルを指定してください"
    case ${agent} in
      claude)
        render_file claude "" "${input}" "${host}" "${host_given}"
        ;;
      agy)
        command -v jq &>/dev/null || die "agy 向け rule 変換には jq が必要です"
        [[ -n ${stem} ]] || stem=$(basename -- "${input}" .md)
        tmp_rule=$(mktemp "${TMPDIR:-/tmp}/agent-rule.XXXXXX")
        trap 'rm -f "${tmp_rule}"' EXIT
        render_file agy "" "${input}" "${host}" "${host_given}" >"${tmp_rule}"
        convert_rule_to_agy "${tmp_rule}" "${stem}"
        ;;
      *)
        die "render-rule の --agent は claude か agy です: ${agent}"
        ;;
    esac
    ;;

  build-skill)
    agent=""
    src=""
    dest=""
    skill_dir=""
    host=""
    host_given=0
    while [[ $# -gt 0 ]]; do
      case $1 in
        --host)
          shift
          [[ $# -gt 0 ]] || die "--host に値を渡してください (全部 off なら '')"
          host=$(normalize_host "$1")
          host_given=1
          ;;
        --agent)
          shift
          [[ $# -gt 0 ]] || die "--agent に値を渡してください"
          agent=$1
          ;;
        --src)
          shift
          [[ $# -gt 0 ]] || die "--src に値を渡してください"
          src=$1
          ;;
        --dest)
          shift
          [[ $# -gt 0 ]] || die "--dest に値を渡してください"
          dest=$1
          ;;
        --skill-dir)
          shift
          [[ $# -gt 0 ]] || die "--skill-dir に値を渡してください"
          skill_dir=$1
          ;;
        *)
          die "知らないオプション: $1"
          ;;
      esac
      shift
    done
    [[ -n ${agent} && -n ${src} && -n ${dest} ]] || die "build-skill には --agent・--src・--dest が必要です"
    build_skill "${agent}" "${src}" "${dest}" "${skill_dir}" "${host}" "${host_given}"
    ;;

  *)
    die "知らないサブコマンド: ${cmd}"
    ;;
esac
