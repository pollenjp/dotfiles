#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/setup.sh の --self-update が、本体に続けて skill などの clone (dotfiles-private・agent-skills-private・agent-skills) を
# 取る・進めるところ (self_update_clones) を、使い捨ての checkout と偽の bootstrap-*.sh で確かめる。
#
#   bash nix/tests/setup-self-update-clones.test.sh [<nix/scripts のパス>]
#
# flake の checks (setup-self-update-clones-test) が Nix のサンドボックスで流す。
#
# ## 確かめること
#
#   - --self-update で本体を更新しなかったとき (git の作業ツリーでない) も、clone の取得を流す: dotfiles-private は clone (.git) が
#     あるときだけ bootstrap-dotfiles-private.sh を (引数なしで)、agent-skills-private は bootstrap-claude-skills.sh --fetch-only を、
#     agent-skills は bootstrap-agent-skills.sh --fetch-only を、この順に流す。dotfiles-private の clone が無ければ流さない
#   - その途中の警告は、まとめに [clone の更新] で載る ([本体の更新] の警告と別に)
#   - この実行で配る手順 (bootstrap-agent-skills・bootstrap-claude-skills) を流さないなら、残りの手作業で --update で配り直すよう
#     知らせる。配る手順を選んでいれば知らせない。--self-update を付けなければ、clone の取得を流さず知らせもしない
#   - 本体を更新して exec し直したときは、exec した先の新しい setup.sh が 1 度だけ流す (古い setup.sh は流さずに exec する)
#   - --dry-run では、流すコマンドを出すだけで script を流さない
#   - group.json で privateSkills が off なら agent-skills-private を、claude・agy・codex がどれも off なら agent-skills を流さない
#   - script が落ちても止めずに警告し、手順は続ける。script が無ければ黙って飛ばす (警告しない)
#   - 本物の bootstrap-agent-skills.sh (nix/scripts を渡したとき): agent-skills の clone の無いマシンで、--self-update が
#     手元の bare repo (AGENT_SKILLS_URL) から clone し、配らない (~/.claude を作らない)
#
# ## 作り
#
# setup.sh と private-host.sh を使い捨ての checkout (<ケース>/repo/nix/scripts/) に写し、偽の bootstrap-*.sh (引数を
# <ケース>/calls に書く) を置いて --steps で流す。dotfiles-private の clone は <ケース>/private (DOTFILES_PRIVATE_DIR)。
# PATH は要るコマンドだけを symlink で並べる。shebang は $BASH から作る (サンドボックスに /usr/bin/env が無い)。

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
dir=${1:-${here}/../scripts}
work=$(mktemp -d "${TMPDIR:-/tmp}/setup-self-update-clones-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

for f in setup.sh private-host.sh bootstrap-agent-skills.sh; do
  if [[ ! -f ${dir}/${f} ]]; then
    echo "見つからない: ${dir}/${f}" >&2
    exit 1
  fi
done

pass=0
fail=0
ok() {
  pass=$((pass + 1))
  echo "  ok   $1"
}
ng() {
  fail=$((fail + 1))
  echo "  FAIL $1"
  if [[ -n ${2:-} ]]; then
    echo "       ${2//$'\n'/$'\n'       }"
  fi
}

# 要るコマンドだけを並べた PATH (gh・nix・home-manager は入れない。git は git_bin で足す)
sys_bin="${work}/sys-bin"
mkdir -p "${sys_bin}"
for c in env jq awk sed grep sort head tr cat dirname basename readlink uname id mktemp mkdir rm chmod cksum date ls; do
  if ! p=$(command -v "${c}"); then
    echo "見つからない: ${c}" >&2
    exit 1
  fi
  ln -s "${p}" "${sys_bin}/${c}"
done
git_bin="${work}/git-bin"
mkdir -p "${git_bin}" "${work}/githome"
ln -s "$(command -v git)" "${git_bin}/git"

tgit() {
  HOME="${work}/githome" GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null \
    git -c user.name=tester -c user.email=tester@example.test -c init.defaultBranch=main -c commit.gpgsign=false "$@"
}

# 1 ケースぶんの checkout と HOME を作り、その場所を出す
new_case() {
  local c="${work}/$1"
  mkdir -p "${c}/repo/nix/scripts" "${c}/repo/nix/hosts" "${c}/home" "${c}/tmp"
  cp "${dir}/setup.sh" "${dir}/private-host.sh" "${c}/repo/nix/scripts/"
  chmod u+w "${c}/repo/nix/scripts/setup.sh" "${c}/repo/nix/scripts/private-host.sh"
  sed -i "1s|.*|#!${BASH}|" "${c}/repo/nix/scripts/setup.sh"
  printf '{ mkHome }:\n{\n  testhost = mkHome {\n    username = "test";\n  };\n}\n' >"${c}/repo/nix/hosts/default.nix"
  echo "${c}"
}

# 偽の手順を置く。$1: ケース、$2: ファイル名、$3: 本体 (bash)。どれも「<名前> <引数>」を <ケース>/calls に足してから本体を流す
fake_step() {
  {
    printf '#!%s\n' "${BASH}"
    printf 'printf '\''%%s %%s\\n'\'' %q "$*" >>%q\n' "${2%.sh}" "$1/calls"
    printf '%s\n' "$3"
  } >"$1/repo/nix/scripts/$2"
  chmod +x "$1/repo/nix/scripts/$2"
}

# clone を取る 3 つの偽物と、ふつうの手順 bootstrap-a を置く
fake_clone_steps() {
  fake_step "$1" bootstrap-dotfiles-private.sh 'echo "dotfiles-private を流した"'
  fake_step "$1" bootstrap-claude-skills.sh 'echo "claude-skills を流した"'
  fake_step "$1" bootstrap-agent-skills.sh 'echo "agent-skills を流した"'
  fake_step "$1" bootstrap-a.sh 'echo "a を流した"'
}

# dotfiles-private の clone (.git だけあればよい)
fake_private_clone() {
  mkdir -p "$1/private/.git"
}

# $1: ケース、残り: setup.sh の引数。stdout・stderr・終了コードを <ケース>/{out,err,rc} に残す
run() {
  local c=$1
  shift
  env -i HOME="${c}/home" USER=test TMPDIR="${c}/tmp" NO_COLOR=1 \
    PATH="${PATH_EXTRA:+${PATH_EXTRA}:}${git_bin}:${sys_bin}" \
    DOTFILES_LOCAL_DIR="${c}/local" DOTFILES_PRIVATE_DIR="${c}/private" GIT_CONFIG_NOSYSTEM=1 \
    ${AGENT_SKILLS_URL+"AGENT_SKILLS_URL=${AGENT_SKILLS_URL}"} \
    "${BASH}" "${c}/repo/nix/scripts/setup.sh" "$@" >"${c}/out" 2>"${c}/err"
  echo $? >"${c}/rc"
}

rc() { cat "$1/rc"; }
calls() { cat "$1/calls" 2>/dev/null; }
detail() { printf 'rc=%s\ncalls=%s\nout=%s\nerr=%s' "$(rc "$1")" "$(calls "$1")" "$(cat "$1/out")" "$(cat "$1/err")"; }
after_result() { sed -n '/^==> 結果/,$p' "$1/out"; }
after_post_notes() { sed -n '/^==> 残りの手作業/,$p' "$1/out"; }

echo "== setup.sh --self-update の clone の取得 (${dir})"

# 1. 本体を更新しなかった (git の作業ツリーでない) ときも、3 つの clone を順に取る
c=$(new_case t1)
fake_clone_steps "${c}"
fake_private_clone "${c}"
run "${c}" --self-update --steps bootstrap-a
want=$'bootstrap-dotfiles-private \nbootstrap-claude-skills --fetch-only\nbootstrap-agent-skills --fetch-only\nbootstrap-a '
if [[ $(rc "${c}") == 0 && $(calls "${c}") == "${want}" ]] && grep -qF '==> clone を更新' "${c}/out"; then
  ok "本体を更新しなかったときも、dotfiles-private・agent-skills-private (--fetch-only)・agent-skills (--fetch-only) の順に取る"
else
  ng "clone の取得" "$(detail "${c}")"
fi
if grep -qF '配り直す: ~/dotfiles/setup --update' <<<"$(after_post_notes "${c}")"; then
  ok "配る手順を流さない実行では、残りの手作業で --update で配り直すよう知らせる"
else
  ng "配り直しの知らせ" "$(detail "${c}")"
fi

# 2. dotfiles-private の clone が無ければ、bootstrap-dotfiles-private.sh を流さない
c=$(new_case t2)
fake_clone_steps "${c}"
run "${c}" --self-update --steps bootstrap-a
want=$'bootstrap-claude-skills --fetch-only\nbootstrap-agent-skills --fetch-only\nbootstrap-a '
if [[ $(rc "${c}") == 0 && $(calls "${c}") == "${want}" ]] && grep -qF 'dotfiles-private: clone が無い' "${c}/out"; then
  ok "dotfiles-private の clone が無ければ、bootstrap-dotfiles-private.sh を流さない"
else
  ng "dotfiles-private の clone が無い" "$(detail "${c}")"
fi

# 3. 途中の警告は [clone の更新] で載り、[本体の更新] の警告とは別になる
c=$(new_case t3)
fake_clone_steps "${c}"
# shellcheck disable=SC2016 # 偽の手順の中で展開する
fake_step "${c}" bootstrap-agent-skills.sh \
  '[[ -z ${DOTFILES_SETUP_WARNINGS-} ]] || printf "%s\n" "未コミットの変更があるので pull を飛ばします: agent-skills" >>"${DOTFILES_SETUP_WARNINGS}"'
run "${c}" --self-update --steps bootstrap-a
if [[ $(rc "${c}") == 0 ]] \
  && grep -qx '⚠️  \[clone の更新\] 未コミットの変更があるので pull を飛ばします: agent-skills' <<<"$(after_result "${c}")" \
  && grep -q '^⚠️  \[本体の更新\] git の作業ツリーではない' <<<"$(after_result "${c}")" \
  && grep -qF '途中で出た警告が 2 件' "${c}/out"; then
  ok "clone の取得の警告は、まとめに [clone の更新] で載る ([本体の更新] と別に)"
else
  ng "clone の取得の警告" "$(detail "${c}")"
fi

# 4. 配る手順を選んでいれば、配り直しを知らせない (配る手順は --fetch-only なしで流れる)
c=$(new_case t4)
fake_clone_steps "${c}"
run "${c}" --self-update --steps bootstrap-agent-skills,bootstrap-claude-skills
want=$'bootstrap-claude-skills --fetch-only\nbootstrap-agent-skills --fetch-only\nbootstrap-agent-skills \nbootstrap-claude-skills '
if [[ $(rc "${c}") == 0 && $(calls "${c}") == "${want}" ]] && ! grep -qF '配り直す: ~/dotfiles/setup --update' "${c}/out"; then
  ok "配る手順を選んでいれば、配り直しを知らせない"
else
  ng "配る手順を選んだとき" "$(detail "${c}")"
fi

# 5. --self-update を付けなければ、clone の取得を流さず知らせもしない
c=$(new_case t5)
fake_clone_steps "${c}"
fake_private_clone "${c}"
run "${c}" --steps bootstrap-a
if [[ $(rc "${c}") == 0 && $(calls "${c}") == 'bootstrap-a ' ]] && ! grep -qF 'clone を更新' "${c}/out" \
  && ! grep -qF '配り直す: ~/dotfiles/setup --update' "${c}/out"; then
  ok "--self-update を付けなければ、clone の取得を流さず知らせもしない"
else
  ng "--self-update なし" "$(detail "${c}")"
fi

# 6. --dry-run では、流すコマンドを出すだけで script を流さない
c=$(new_case t6)
fake_clone_steps "${c}"
fake_private_clone "${c}"
run "${c}" --dry-run --self-update --steps bootstrap-a
if [[ $(rc "${c}") == 0 && -z $(calls "${c}") ]] \
  && grep -qF "+ ${BASH} ${c}/repo/nix/scripts/bootstrap-dotfiles-private.sh" "${c}/out" \
  && grep -qF "+ ${BASH} ${c}/repo/nix/scripts/bootstrap-claude-skills.sh --fetch-only" "${c}/out" \
  && grep -qF "+ ${BASH} ${c}/repo/nix/scripts/bootstrap-agent-skills.sh --fetch-only" "${c}/out"; then
  ok "--dry-run では、流すコマンドを出すだけで script を流さない"
else
  ng "--dry-run" "$(detail "${c}")"
fi

# 7. group.json で off の道具の clone は取らない
c=$(new_case t7)
fake_clone_steps "${c}"
mkdir -p "${c}/home/.local/state/dotfiles"
printf '{"group":"minimum","tools":{"claude":false,"agy":false,"codex":false,"privateSkills":false},"version":2}\n' \
  >"${c}/home/.local/state/dotfiles/group.json"
run "${c}" --self-update --steps bootstrap-a
if [[ $(rc "${c}") == 0 && $(calls "${c}") == 'bootstrap-a ' ]] \
  && grep -qF 'agent-skills-private: このホストでは off' "${c}/out" \
  && grep -qF 'agent-skills: このホストでは claude・agy・codex がどれも off' "${c}/out"; then
  ok "privateSkills が off なら agent-skills-private を、claude・agy・codex がどれも off なら agent-skills を取らない"
else
  ng "off の道具" "$(detail "${c}")"
fi
c=$(new_case t7b)
fake_clone_steps "${c}"
mkdir -p "${c}/home/.local/state/dotfiles"
printf '{"group":"minimum","tools":{"claude":false,"agy":true,"codex":false,"privateSkills":false},"version":2}\n' \
  >"${c}/home/.local/state/dotfiles/group.json"
run "${c}" --self-update --steps bootstrap-a
if [[ $(rc "${c}") == 0 && $(calls "${c}") == $'bootstrap-agent-skills --fetch-only\nbootstrap-a ' ]]; then
  ok "claude・agy・codex のどれかが on なら agent-skills を取る"
else
  ng "agy だけ on" "$(detail "${c}")"
fi

# 8. script が落ちても止めずに警告し、手順は続ける。script が無ければ黙って飛ばす
c=$(new_case t8)
fake_step "${c}" bootstrap-agent-skills.sh 'exit 3'
fake_step "${c}" bootstrap-a.sh 'echo "a を流した"'
run "${c}" --self-update --steps bootstrap-a
if [[ $(rc "${c}") == 0 ]] && grep -qF 'a を流した' "${c}/out" \
  && grep -q '^⚠️  \[clone の更新\] agent-skills の clone の更新が失敗しました' <<<"$(after_result "${c}")" \
  && ! grep -qF 'agent-skills-private の clone の更新' "${c}/out" \
  && grep -qF 'bootstrap-claude-skills.sh が無いので取らない' "${c}/out"; then
  ok "script が落ちても止めずに警告し、手順は続ける。script が無ければ黙って飛ばす"
else
  ng "script が落ちる・無い" "$(detail "${c}")"
fi

# 9. 本体を更新して exec し直したときは、exec した先の新しい setup.sh が 1 度だけ取る
c=$(new_case t9)
fake_clone_steps "${c}"
tgit init -q --bare "${c}/origin.git"
tgit -C "${c}/repo" init -q
tgit -C "${c}/repo" add -A
tgit -C "${c}/repo" commit -qm init
tgit -C "${c}/repo" remote add origin "${c}/origin.git"
tgit -C "${c}/repo" push -q -u origin main 2>/dev/null
tgit clone -q "${c}/origin.git" "${c}/other"
# 進めた先の setup.sh だけが出す印 (exec した先が流したと分かるように)
sed -i 's|==> clone を更新 (|==> clone を更新 [新しい setup.sh] (|' "${c}/other/nix/scripts/setup.sh"
tgit -C "${c}/other" commit -qam next
tgit -C "${c}/other" push -q 2>/dev/null
run "${c}" --self-update --steps bootstrap-a
if [[ $(rc "${c}") == 0 ]] && grep -qF '新しい setup.sh で続けます' "${c}/out" \
  && [[ $(grep -c '==> clone を更新' "${c}/out") == 1 ]] && grep -qF '==> clone を更新 [新しい setup.sh]' "${c}/out" \
  && [[ $(calls "${c}") == $'bootstrap-claude-skills --fetch-only\nbootstrap-agent-skills --fetch-only\nbootstrap-a ' ]] \
  && [[ -z $(find "${c}/tmp" -mindepth 1 2>/dev/null | head -1) ]]; then
  ok "本体を更新して exec し直したときは、exec した先の新しい setup.sh が 1 度だけ取る"
else
  ng "exec し直したとき" "$(detail "${c}")"
fi

# 10. 本物の bootstrap-agent-skills.sh: clone の無いマシンで、手元の bare repo から clone し、配らない
c=$(new_case t10)
cp "${dir}/bootstrap-agent-skills.sh" "${c}/repo/nix/scripts/"
chmod u+w "${c}/repo/nix/scripts/bootstrap-agent-skills.sh"
fake_step "${c}" bootstrap-a.sh 'echo "a を流した"'
tgit init -q --bare "${c}/agent-skills.git"
tgit clone -q "${c}/agent-skills.git" "${c}/author" 2>/dev/null
mkdir -p "${c}/author/skills/pjp-x"
printf -- '---\nname: pjp-x\ndescription: x\n---\n' >"${c}/author/skills/pjp-x/SKILL.md"
tgit -C "${c}/author" add -A
tgit -C "${c}/author" commit -qm x
tgit -C "${c}/author" push -q origin HEAD:main 2>/dev/null
AGENT_SKILLS_URL="${c}/agent-skills.git" run "${c}" --self-update --steps bootstrap-a
if [[ $(rc "${c}") == 0 && -f ${c}/home/ghq/github.com/pollenjp/agent-skills/skills/pjp-x/SKILL.md ]] \
  && [[ ! -e ${c}/home/.claude ]] && grep -qF 'a を流した' "${c}/out" && ! grep -qF '[clone の更新]' "${c}/out"; then
  ok "本物の bootstrap-agent-skills.sh で、clone の無いマシンに agent-skills を clone し、配らない"
else
  ng "本物の bootstrap-agent-skills.sh" "$(detail "${c}")"
fi

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
