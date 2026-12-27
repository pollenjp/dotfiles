#!/usr/bin/env bash
# shellcheck shell=bash
#
# pjp mq の手元設定 (~/.config/pjp/mq.toml と、このホストだけの値の mq.host.toml) を配り、release 専用ワーカーの既定起動ディレクトリ
# (~/.local/state/pjp/mq/worker) を事前作成する。
#
# order: 60
#
# ^ setup.sh が読む実行順。dotfiles-private を取得する bootstrap-dotfiles-private.sh (order: 50) より後に流す。
#   仕組みは nix/README.md「bootstrap の実行順」。
#
# ## 何をするか
#
# 1. dotfiles-private の clone に pjp/mq.toml (通常のファイル) があるホストでは、それを ~/.config/pjp/mq.toml へ symlink で張る。
#    前にこの script が置いた既定テンプレート (手書き変更のない通常のファイル) があれば、自動で symlink へ張り替える。
#    手で書き換えたファイルや、ほかを指す symlink があれば上書きせずに警告する (--force なら .dotfiles-bak-<日時> に退避して張る)。
# 2. dotfiles-private にアクセスできない (clone または pjp/mq.toml が無い) ホストでは、この repo 同梱の既定テンプレート
#    (nix/pkgs/pjp-tools/crates/pjp-mq/assets/user-mq.toml) を通常のファイルとして ~/.config/pjp/mq.toml に置く。
#    置いた後にそのホスト向けに手で書き換えた内容は上書きせずそのまま残し、未編集のままテンプレート側だけ更新されたときは追従する。
#    dotfiles-private を指す既存の symlink があるときは、一時的な取り損ねで消さないよう警告して残す。
# 3. release 専用ワーカーの値 (dotfiles.mq.worker) を宣言したホストでは、home-manager が置いた ~/.local/state/dotfiles/mq.host.toml を
#    ~/.config/pjp/mq.host.toml から symlink で張る。宣言が無くなったら、張ったリンクだけを外す。手で書いたファイルやほかを指す symlink は、
#    宣言があれば上書きせずに警告し (--force なら .dotfiles-bak-<日時> に退避して張る)、宣言が無ければ --force でも触らない。
# 4. release 専用ワーカーの既定起動ディレクトリ (~/.local/state/pjp/mq/worker。XDG_STATE_HOME が絶対パスなら
#    <XDG_STATE_HOME>/pjp/mq/worker、空または相対パスなら既定へフォールバック) を冪等に mkdir -p する。
#    置き先や親パスに通常ファイル等の非ディレクトリがあるときは壊さず警告する。
#
# Windows 側 (%USERPROFILE%\.config\pjp\mq.toml・mq.host.toml と専用ワーカーディレクトリ) は Windows の runner の手順 mq-config が扱う。

set -eu -o pipefail

usage() {
  cat <<'EOS'
pjp mq の手元設定 (~/.config/pjp/mq.toml) を配り、専用ワーカーディレクトリ (~/.local/state/pjp/mq/worker) を事前作成する (冪等)。
dotfiles-private に pjp/mq.toml があれば symlink で張り、無ければ既定テンプレートを通常のファイルとして置く。
このホストだけの値 (dotfiles.mq.worker) を宣言していれば ~/.config/pjp/mq.host.toml も張り、宣言が無くなれば外す。

使い方:
  bootstrap-mq-config.sh              配る (手書きの変更があれば残す) + 専用ディレクトリを作る
  bootstrap-mq-config.sh --dry-run    書かずに、することを出すだけ
  bootstrap-mq-config.sh --force      手元のファイルを .dotfiles-bak-<日時> に退避して正本または既定テンプレートに置き換える
  bootstrap-mq-config.sh -h, --help   これ

dotfiles-private の場所: $DOTFILES_PRIVATE_DIR → $(ghq root)/github.com/pollenjp/dotfiles-private →
                         ~/ghq/github.com/pollenjp/dotfiles-private
EOS
}

dry_run=0
force=0
for arg in "$@"; do
  case ${arg} in
    --dry-run) dry_run=1 ;;
    --force) force=1 ;;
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

# $0 が symlink 経由でも実体の場所を返す (macOS の readlink には -f が無いので手で辿る)。
resolve_dir() {
  local src=$1 dir
  while [[ -L ${src} ]]; do
    dir=$(
      cd -P -- "$(dirname -- "${src}")" &>/dev/null
      pwd
    )
    src=$(readlink -- "${src}")
    case ${src} in
      /*) ;;
      *) src="${dir}/${src}" ;;
    esac
  done
  cd -P -- "$(dirname -- "${src}")" &>/dev/null
  pwd
}

# dotfiles-private の clone の場所 (bootstrap-dotfiles-private.sh・bootstrap-ssh-config.sh と同じ決め方)
private_dir() {
  local root
  if [[ -n ${DOTFILES_PRIVATE_DIR:-} ]]; then
    printf '%s' "${DOTFILES_PRIVATE_DIR%/}"
  elif root=$(ghq root 2>/dev/null) && [[ -n ${root} ]]; then
    printf '%s/github.com/pollenjp/dotfiles-private' "${root}"
  else
    printf '%s/ghq/github.com/pollenjp/dotfiles-private' "${HOME}"
  fi
}

sha256_of() {
  local sum=""
  if command -v sha256sum &>/dev/null; then
    read -r sum _ < <(sha256sum -- "$1") || return 1
  elif command -v shasum &>/dev/null; then
    read -r sum _ < <(shasum -a 256 -- "$1") || return 1
  else
    echo "sha256sum も shasum も見つかりません" >&2
    return 1
  fi
  printf '%s' "${sum}"
}

backup_path_for() {
  local dst=$1 stamp bak n=0
  stamp=$(date -u +%Y%m%d-%H%M%SZ)
  bak="${dst}.dotfiles-bak-${stamp}"
  while [[ -e ${bak} || -L ${bak} ]]; do
    n=$((n + 1))
    bak="${dst}.dotfiles-bak-${stamp}-${n}"
  done
  printf '%s' "${bak}"
}

record_template_sha() {
  local sha=$1
  mkdir -p "$(dirname -- "${state_file}")"
  printf '%s\n' "${sha}" >"${state_file}"
}

write_atomic_from() {
  local src=$1 dst=$2 tmp
  mkdir -p "$(dirname -- "${dst}")"
  tmp="${dst}.tmp.$$"
  cat -- "${src}" >"${tmp}"
  mv -f -- "${tmp}" "${dst}"
}

# dotfiles-ref.LINT.IfChange(mq-worker-dir)
# release 専用ワーカーの既定起動ディレクトリを解決する。
# XDG_STATE_HOME が絶対パスなら <XDG_STATE_HOME>/pjp/mq/worker、未設定・空・相対パスなら ~/.local/state/pjp/mq/worker へフォールバックする
# (XDG Base Directory 仕様および pjp-core::paths::resolve_xdg と同じ契約)。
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
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/mq_config.rs:mq-worker-dir, nix/scripts/bootstrap-agy-settings.sh:mq-worker-dir, nix/scripts/bootstrap-codex-config.sh:mq-worker-dir, nix/scripts/bootstrap-claude-mq-trust.sh:mq-worker-dir)

ensure_worker_dir() {
  local worker_dir anc
  worker_dir=$(resolve_mq_worker_dir)
  if [[ -d ${worker_dir} ]]; then
    echo "${prefix}あります: ${worker_dir} (pjp mq 専用ワーカーディレクトリ)"
    return 0
  fi
  if [[ -e ${worker_dir} || -L ${worker_dir} ]]; then
    warn "通常のファイル等があるため、pjp mq 専用ワーカーディレクトリを作れません: ${worker_dir}" \
      "退避・削除してから流し直してください: $0"
    return 0
  fi
  anc=$(dirname -- "${worker_dir}")
  while [[ -n ${anc} && ${anc} != "/" && ${anc} != "." ]]; do
    if [[ -e ${anc} || -L ${anc} ]]; then
      if [[ ! -d ${anc} ]]; then
        warn "親パスにディレクトリでないものがあるため、pjp mq 専用ワーカーディレクトリを作れません: ${anc}" \
          "退避・削除してから流し直してください: $0"
        return 0
      fi
      break
    fi
    anc=$(dirname -- "${anc}")
  done
  if ((dry_run)); then
    echo "${prefix}作ります: ${worker_dir} (pjp mq 専用ワーカーディレクトリ)"
    return 0
  fi
  if mkdir -p -- "${worker_dir}"; then
    echo "作りました: ${worker_dir} (pjp mq 専用ワーカーディレクトリ)"
  else
    warn "pjp mq 専用ワーカーディレクトリを作れませんでした: ${worker_dir}"
  fi
}

script_dir=$(resolve_dir "$0")
repo_dir=$(dirname "$(dirname "${script_dir}")")
config_home="${XDG_CONFIG_HOME:-${HOME}/.config}"
case ${XDG_STATE_HOME-} in
  /*)
    state_home=${XDG_STATE_HOME%/}
    [[ -n ${state_home} ]] || state_home="/"
    ;;
  *)
    state_home="${HOME%/}/.local/state"
    ;;
esac
# dotfiles-ref.LINT.IfChange(mq-config-sync)
dst_file="${config_home}/pjp/mq.toml"
state_file="${state_home}/dotfiles/mq-config.template-sha256"
template_file="${repo_dir}/nix/pkgs/pjp-tools/crates/pjp-mq/assets/user-mq.toml"
private_file="$(private_dir)/pjp/mq.toml"
host_dst="${config_home}/pjp/mq.host.toml"
# dotfiles-ref.LINT.ThenChange(win/runner/src/steps/mq_config.rs:mq-config-sync)
# このホストだけの値の正本: home-manager が、宣言のあるホストにだけ置くファイル
# dotfiles-ref.LINT.IfChange(mq-host-state-file)
host_src="${HOME}/.local/state/dotfiles/mq.host.toml"
# dotfiles-ref.LINT.ThenChange(nix/home/modules/pjp-tools.nix:mq-host-state-file)

ours_private_link() {
  case $1 in
    "${private_file}" | */pollenjp/dotfiles-private/pjp/mq.toml) return 0 ;;
  esac
  return 1
}

recorded_sha=""
if [[ -r ${state_file} ]]; then
  read -r recorded_sha <"${state_file}" || recorded_sha=""
fi

prefix=""
if ((dry_run)); then
  prefix="[dry-run] "
fi

sync_mq_toml() {
  if [[ -n ${XDG_CONFIG_HOME:-} && ${XDG_CONFIG_HOME} != /* ]]; then
    warn "XDG_CONFIG_HOME (${XDG_CONFIG_HOME}) が相対パスなので、pjp/mq.toml を配りません。" \
      "絶対パスにするか外してから流し直してください: $0"
    return 0
  fi

  local cur_link bak dst_sha priv_sha tpl_sha

  # 1. dotfiles-private に pjp/mq.toml があるホスト: symlink で張る
  if [[ -f ${private_file} && ! -L ${private_file} ]]; then
    if [[ -L ${dst_file} ]]; then
      cur_link=$(readlink -- "${dst_file}")
      if [[ ${cur_link} == "${private_file}" ]]; then
        echo "${prefix}同じです: ${dst_file} -> ${private_file}"
        return 0
      fi
      if ours_private_link "${cur_link}"; then
        echo "${prefix}張り直します: ${dst_file} -> ${private_file} (前: ${cur_link})"
        if ((! dry_run)); then
          unlink "${dst_file}"
          ln -s "${private_file}" "${dst_file}"
        fi
        return 0
      fi
      if ((force)); then
        bak=$(backup_path_for "${dst_file}")
        echo "${prefix}退避して張り替えます: ${dst_file} -> ${private_file} (退避: ${bak})"
        if ((! dry_run)); then
          mv -- "${dst_file}" "${bak}"
          ln -s "${private_file}" "${dst_file}"
        fi
        return 0
      fi
      warn "ほかを指す symlink があるので張りません: ${dst_file} -> ${cur_link}" \
        "中身を見て、dotfiles-private の pjp/mq.toml へ取り込むか、退避して張り替えてください: $0 --force"
      return 0
    fi

    if [[ -e ${dst_file} ]]; then
      if [[ ! -f ${dst_file} ]]; then
        warn "通常のファイルではないものがあるので張りません: ${dst_file}"
        return 0
      fi
      dst_sha=$(sha256_of "${dst_file}") || exit 1
      priv_sha=$(sha256_of "${private_file}") || exit 1
      tpl_sha=""
      if [[ -f ${template_file} ]]; then
        tpl_sha=$(sha256_of "${template_file}") || tpl_sha=""
      fi
      if [[ ${dst_sha} == "${priv_sha}" ]] \
        || [[ -n ${tpl_sha} && ${dst_sha} == "${tpl_sha}" ]] \
        || [[ -n ${recorded_sha} && ${dst_sha} == "${recorded_sha}" ]]; then
        echo "${prefix}既定テンプレートまたは同内容のファイルを symlink に切り替えます: ${dst_file} -> ${private_file}"
        if ((! dry_run)); then
          rm -f -- "${dst_file}"
          ln -s "${private_file}" "${dst_file}"
        fi
        return 0
      fi
      if ((force)); then
        bak=$(backup_path_for "${dst_file}")
        echo "${prefix}手元のファイルを退避して symlink に張り替えます: ${dst_file} -> ${private_file} (退避: ${bak})"
        if ((! dry_run)); then
          mv -- "${dst_file}" "${bak}"
          ln -s "${private_file}" "${dst_file}"
        fi
        return 0
      fi
      warn "手元で変更されたファイルがあるので張りません: ${dst_file}" \
        "中身を ${private_file} へ取り込んでから消すか、退避して張り替えてください: $0 --force"
      return 0
    fi

    echo "${prefix}張ります: ${dst_file} -> ${private_file}"
    if ((! dry_run)); then
      mkdir -p "$(dirname -- "${dst_file}")"
      ln -s "${private_file}" "${dst_file}"
    fi
    return 0
  fi

  # 2. dotfiles-private に pjp/mq.toml が無いホスト: 既定テンプレートを通常のファイルとして置く
  if [[ ! -r ${template_file} ]]; then
    warn "既定テンプレートが読めないので、mq.toml を置いていません: ${template_file}" \
      "dotfiles の checkout を直してから流し直してください: $0"
    return 0
  fi
  tpl_sha=$(sha256_of "${template_file}") || exit 1

  if [[ -L ${dst_file} ]]; then
    cur_link=$(readlink -- "${dst_file}")
    if ((force)); then
      bak=$(backup_path_for "${dst_file}")
      echo "${prefix}既存の symlink を退避して既定テンプレートを置きます: ${dst_file} (退避: ${bak})"
      if ((! dry_run)); then
        mv -- "${dst_file}" "${bak}"
        write_atomic_from "${template_file}" "${dst_file}"
        record_template_sha "${tpl_sha}"
      fi
      return 0
    fi
    if ours_private_link "${cur_link}"; then
      warn "dotfiles-private の pjp/mq.toml が見つかりません: ${private_file}" \
        "今ある symlink (${dst_file}) はそのまま残します。取るには: ${script_dir}/bootstrap-dotfiles-private.sh"
    else
      echo "${prefix}既存の symlink を維持します: ${dst_file} -> ${cur_link}"
    fi
    return 0
  fi

  if [[ -e ${dst_file} ]]; then
    if [[ ! -f ${dst_file} ]]; then
      warn "通常のファイルではないものがあるので置きません: ${dst_file}"
      return 0
    fi
    dst_sha=$(sha256_of "${dst_file}") || exit 1
    if [[ ${dst_sha} == "${tpl_sha}" ]]; then
      echo "${prefix}既定テンプレートと同じです: ${dst_file}"
      if ((! dry_run)) && [[ ${recorded_sha} != "${tpl_sha}" ]]; then
        record_template_sha "${tpl_sha}"
      fi
      return 0
    fi
    if [[ -n ${recorded_sha} && ${dst_sha} == "${recorded_sha}" ]]; then
      echo "${prefix}既定テンプレートが更新されたので書き換えます: ${dst_file}"
      if ((! dry_run)); then
        write_atomic_from "${template_file}" "${dst_file}"
        record_template_sha "${tpl_sha}"
      fi
      return 0
    fi
    if ((force)); then
      bak=$(backup_path_for "${dst_file}")
      echo "${prefix}手元のファイルを退避して既定テンプレートで上書きします: ${dst_file} (退避: ${bak})"
      if ((! dry_run)); then
        mv -- "${dst_file}" "${bak}"
        write_atomic_from "${template_file}" "${dst_file}"
        record_template_sha "${tpl_sha}"
      fi
      return 0
    fi
    echo "${prefix}手元の設定を維持します (dotfiles-private/pjp/mq.toml が無いため上書きしません): ${dst_file}"
    return 0
  fi

  echo "${prefix}既定テンプレートを置きます: ${dst_file}"
  if ((! dry_run)); then
    write_atomic_from "${template_file}" "${dst_file}"
    record_template_sha "${tpl_sha}"
  fi
}

sync_host_toml() {
  # 相対パスの XDG_CONFIG_HOME は sync_mq_toml が警告した
  [[ ${config_home} == /* ]] || return 0

  local cur_link="" bak
  if [[ -L ${host_dst} ]]; then
    cur_link=$(readlink -- "${host_dst}")
  fi

  # 宣言の無いホスト: 前に張ったリンクだけを外す
  if [[ ! -e ${host_src} ]]; then
    if [[ ${cur_link} == "${host_src}" ]]; then
      echo "${prefix}外します (このホストの宣言が無くなった): ${host_dst}"
      if ((! dry_run)); then
        unlink "${host_dst}"
      fi
    fi
    return 0
  fi

  if [[ ${cur_link} == "${host_src}" ]]; then
    echo "${prefix}同じです: ${host_dst} -> ${host_src}"
    return 0
  fi
  if [[ -e ${host_dst} || -L ${host_dst} ]]; then
    if ((! force)); then
      warn "手で置いたものがあるので、このホストの値を張りません: ${host_dst}" \
        "中身を見て、ホストの値 (dotfiles.mq.worker) へ移してから消すか、退避して張り替えてください: $0 --force"
      return 0
    fi
    bak=$(backup_path_for "${host_dst}")
    echo "${prefix}退避して張り替えます: ${host_dst} -> ${host_src} (退避: ${bak})"
    if ((! dry_run)); then
      mv -- "${host_dst}" "${bak}"
      ln -s "${host_src}" "${host_dst}"
    fi
    return 0
  fi
  echo "${prefix}張ります: ${host_dst} -> ${host_src}"
  if ((! dry_run)); then
    mkdir -p "$(dirname -- "${host_dst}")"
    ln -s "${host_src}" "${host_dst}"
  fi
}

sync_mq_toml
sync_host_toml
ensure_worker_dir
