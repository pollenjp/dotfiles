#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/files/claude/hooks/ssh-agent-notice.sh の振る舞いを、合成した hook の入力で確かめる。
#
#   bash nix/tests/ssh-agent-notice.test.sh [<ssh-agent-notice.sh のパス>]
#
# flake の checks (ssh-agent-notice-test) が Nix のサンドボックスで流す。使うのは bash・jq・git・coreutils と
# stdenv の awk だけ。HOME・XDG_STATE_HOME は使い捨ての dir に向け、git の設定は GIT_CONFIG_GLOBAL と
# GIT_CONFIG_COUNT で場面ごとに渡す。hc は呼ばれた引数を書き留める偽物で代え、herdr にも呼ばれないことを見る偽物を置く。
# 時刻は TZ=UTC0 で比べる。手元 (Claude の会話の中・WSL) で流しても同じになるよう、始めに GIT_CONFIG_*・HERDR_*・HC_*・
# SSH_AUTH_SOCK・WSL_DISTRO_NAME を外す。
#
# ## 確かめること
#
#   打つ前 (PreToolUse):
#   - ssh・scp・rsync の <host>:・nixos-rebuild の --target-host・nix の ssh://・ssh-keygen -Y sign・ssh-add -T を、
#     包むコマンド (timeout・sudo・env・bash -c・nix develop -c・flock FILE -c)・$( )・<( )・"…" の中の $( )・for の中・
#     heredoc (<<-  も) の後ろでも当て、種類を添えて知らせる
#   - 引用符の中・heredoc の本文・コメント・grep や echo の引数・ssh -G・command -v ssh・ローカルの rsync には当てない。
#     64 KB を超えるコマンドは読まずに抜ける
#   - git は署名するときだけ当てる (env の commit.gpgsign=false は外れ・global の true と -c と -S は当たり・
#     --no-gpg-sign と rebase --abort は外れ・tag は作るときだけ)
#   - git の相手が ssh の remote (cd と -C の先も・clone の URL も) なら当て、insteadOf で https になれば外す
#   - 一覧に足した道具 (claude-ssh-agent-notice.json の extraCommands) は、1 語目を頭の語に、残りを引数に順に (間に
#     別の語があってよい) glob で当てる。JSON が壊れていても組み込みの一覧は効く
#   - 知らせる文は「🔑 … (<種類>): <頭> — 承認の画面は <接続>」の 1 行の JSON だけで、頭は包むコマンドを外して 80 文字で切る
#   - 承認の画面の接続は、転送された接続 (sshd の口) のファイルの時刻・同じ dir のより新しい接続の時刻・手元の agent・
#     先が無い・SSH_AUTH_SOCK が空 (分からない)・WSL で空 (Windows の 1Password) の形で出す。コマンドの頭の
#     SSH_AUTH_SOCK= (~ と $HOME は置き換える) が env より勝つ
#   - hc の端末でも、打つ前は hc を呼ばず、会話の 1 行だけ出す
#
#   断られたあと (PostToolUse・PostToolUseFailure):
#   - Bash の出力 (OpenSSH の行の終わりの \r を外して見る) に、agent の断り (ssh・git の署名)・agent との通信が
#     切れた・agent に届かない (git の署名・口の先が無いときの鍵の認証の失敗) があれば、理由ごとの指示 (打ち直さない・
#     何をとどこからを書く・3 つの選択肢・hc の子の決まり) を additionalContext で足し、会話の 1 行 (理由ごとの title) も
#     出す。hookEventName は入力の event に合わせる
#   - 1 つ目の選択肢は、断られたら承認、通信が切れた・届かないなら agent の口の種類 (転送された接続・手元の agent・
#     WSL の Windows の 1Password・空) ごとの直し方
#   - hc の端末でない会話では、どこからを「hc の外の会話」にし、子の決まりを条件つきで書く
#   - hc の端末 (HC_TERMINAL_ID がある) では、hc get <端末> --json を 1 回だけ打ち、どこからを「hc の端末 <address>「<名前>」」に
#     する。親の端末がいるか label pjp.role=child なら hc の子の決まりを言い切り、どちらも無ければ条件つきで書く。hc が落ちる・
#     無い・返事をしない (2 秒で切る。timeout の無いマシンでも) ときは、どこからを env の address だけにして条件つきで書く (exit 0)
#   - subagent の中では問いを出させず報告に書かせ、どこからに subagent を添える (hc の端末なら端末の後ろに)
#   - 旧 herdr の pane の env (HERDR_ENV・HERDR_WORKSPACE_ID・HERDR_PANE_ID) が漏れていても、打つ前も断られたあとも herdr を
#     呼ばず、hc の端末でない会話と同じ文を出す (herdr を呼ぶ道が無いことの見張り)
#   - 失敗した Bash は行の終わりが文言のとき、成功した Bash はさらに ssh・git の出す行の頭のときだけ当て、diff・cat・
#     grep の結果や行の途中の文言、行をまたいだ Permission denied と publickey では黙る。口が生きている・空のときの
#     鍵の認証の失敗・断りの無い失敗・Bash 以外でも黙る
#
#   SSH の中継 (claude-op-reason.json の sshRelay が on の WSL で、SSH_AUTH_SOCK が空):
#   - PATH の ssh を通る接続 (ssh・rsync の <host>:・ssh-copy-id など) と設定の一覧の道具は「🔑 op-reason の窓が出るかも」(show-only
#     は「1Password の承認と op-reason の窓」) と、理由 (OPREASON_SSH_REASON。コマンドの頭・env・export・この会話の環境) を添えて
#     知らせ、1Password の画面が出なければアイコンの「SSHリクエストを待機中……」から承認する手を添える。理由が無ければ、次から付ける
#     よう Claude に足し (PreToolUse の additionalContext)、中継を通さない回り道を使わないよう言う。scp・sftp・autossh
#     (/usr/bin/ssh を起こす) と署名は今の文のまま。WSL でない・off・欄が無いときも今の文のまま
#   - 断られたら、op-reason の窓か 1Password に断られた (1Password が画面を伏せたまま約 60 秒で時間切れになったのかもしれない) と言い、
#     許可して、1Password の画面が出なければアイコンから承認して打ち直す選択肢と回り道を使わない指示を足す。鍵の認証の失敗は、
#     op-reason.exe --ssh-agent --status (op-reason.exe は claude-op-reason.json の exe。windows-files.json は読まない) が答えなければ
#     中継に届かないとして、op-reason の task が 1 分のうちに起こし直すと言い、待つか起こし直してから (起き直った中継の最初の署名は
#     1Password の承認がもう一度要る) 打ち直す選択肢にする。答えれば (たいてい相手に鍵が無いだけ) 黙る。exe が無ければ答えないとみなす
#
#   op-reason の SSH の理由の hook と並べたとき (claude-op-reason.json の hook.enable が true):
#   - hook も止める接続 (ssh・scp・rsync の <host>:・ssh の remote の git push など) で、コマンドが OPREASON_SSH_REASON に触れていなければ
#     黙る (会話の環境に理由があっても。中継を通らない scp も)。触れていれば今までどおり理由を出して知らせる
#   - hook が止めない中継を通る接続 (設定の一覧の道具・nixos-rebuild の --target-host) は、説明を「理由 (Bash の説明から): <説明>」と
#     出し、次から付けるよう Claude に足す 1 文は出さない。説明が空なら今までどおり (理由なしと、Claude に足す 1 文)
#   - hook.enable が false・欄が無いときは今までどおり
#
#   - Bash 以外・壊れた入力・空の入力・jq が無いときは黙り、いつも exit 0

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../files/claude/hooks/ssh-agent-notice.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/ssh-agent-notice-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

# compgen は readline の無い bash (Nix のサンドボックスの bash) に無いので、名前の頭で引く形を使う
for v in ${!GIT_CONFIG_@} ${!HERDR_@} ${!HC_@} SSH_AUTH_SOCK WSL_DISTRO_NAME; do
  unset "${v}"
done
export HOME="${work}/home" XDG_STATE_HOME="${work}/state" TZ=UTC0 GIT_CONFIG_NOSYSTEM=1
export GIT_CONFIG_GLOBAL="${work}/empty.gitconfig"
mkdir -p "${HOME}" "${XDG_STATE_HOME}"
: >"${GIT_CONFIG_GLOBAL}"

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

# pre <コマンド> [<cwd>] [NAME=VALUE…]: PreToolUse の入力で流す (NAME=VALUE は hook の env に足す)。tool の説明は pre_desc (既定 d)
pre_desc=d
pre() {
  local cmd=$1 cwd=${2:-${work}}
  shift
  (($# > 0)) && shift
  jq -cn --arg c "${cmd}" --arg d "${cwd}" --arg desc "${pre_desc}" \
    '{session_id: "s", hook_event_name: "PreToolUse", tool_name: "Bash", tool_input: {command: $c, description: $desc}, cwd: $d}' \
    >"${work}/in"
  env "$@" bash "${script}" <"${work}/in" >"${work}/stdout" 2>"${work}/stderr"
  echo $? >"${work}/rc"
}
notice() {
  jq -r '.systemMessage // empty' "${work}/stdout" 2>/dev/null
}
silent() {
  [[ ! -s ${work}/stdout && $(cat "${work}/rc") == 0 ]]
}
# 知らせたか: exit 0・1 行の JSON・キーは systemMessage だけ
noticed() {
  [[ $(cat "${work}/rc") == 0 ]] \
    && [[ $(wc -l <"${work}/stdout") == 1 ]] \
    && [[ $(jq -c 'keys' "${work}/stdout" 2>/dev/null) == '["systemMessage"]' ]]
}
detail() {
  echo "rc=$(cat "${work}/rc") stdout=$(cat "${work}/stdout") stderr=$(cat "${work}/stderr")"
}

title='🔑 1Password の承認が出るかも'
# SSH_AUTH_SOCK が空 (WSL でない) ときの接続の文
none_conn='承認の画面がどこに出るかは分からない (SSH_AUTH_SOCK が空)'

# expect_hit <種類> <コマンド> [<cwd>] [NAME=VALUE…]
expect_hit() {
  local kind=$1
  shift
  pre "$@"
  if noticed && [[ $(notice) == "${title} (${kind}): "* ]]; then
    ok "当てる (${kind}): ${1//$'\n'/⏎}"
  else
    ng "当てる (${kind}): ${1//$'\n'/⏎}" "$(detail)"
  fi
}
# expect_miss <コマンド> [<cwd>] [NAME=VALUE…]
expect_miss() {
  pre "$@"
  if silent; then
    ok "当てない: ${1//$'\n'/⏎}"
  else
    ng "当てない: ${1//$'\n'/⏎}" "$(detail)"
  fi
}
# expect_notice <説明> <期待する文> <コマンド> [<cwd>] [NAME=VALUE…]
expect_notice() {
  local what=$1 want=$2
  shift 2
  pre "$@"
  if noticed && [[ $(notice) == "${want}" ]]; then
    ok "${what}"
  else
    ng "${what}" "want=${want}"$'\n'"$(detail)"
  fi
}

echo "== ssh-agent-notice.sh: 打つ前 (PreToolUse)"

# --- 当てるもの
expect_hit "ssh の接続" 'ssh h true'
expect_hit "ssh の接続" 'scp a h:b'
expect_hit "ssh の接続" 'timeout 5 ssh h true'
expect_hit "ssh の接続" 'sudo -u x ssh h true'
expect_hit "ssh の接続" 'env A=1 ssh h true'
expect_hit "ssh の接続" "bash -c 'ssh h true'"
expect_hit "ssh の接続" 'nix develop -c ssh h true'
# shellcheck disable=SC2016 # hook に渡すコマンドの文字
expect_hit "ssh の接続" 'x=$(ssh h cat f); echo "${x}"'
expect_hit "ssh の接続" 'diff <(ssh h cat a) b'
# shellcheck disable=SC2016 # hook に渡すコマンドの文字
expect_hit "ssh の接続" 'echo "uptime: $(ssh h uptime)"'
# shellcheck disable=SC2016 # hook に渡すコマンドの文字
expect_hit "ssh の接続" 'echo "uptime: `ssh h uptime`"'
# shellcheck disable=SC2016 # hook に渡すコマンドの文字
expect_hit "ssh の接続" 'for h in a b; do ssh "$h" true; done'
expect_hit "ssh の接続" $'cat <<EOF | ssh h bash\necho hi\nEOF'
expect_hit "ssh の接続" 'rsync -a d/ h:d/'
expect_hit "ssh の接続" 'nixos-rebuild switch --flake .#x --target-host root@h'
expect_hit "ssh の接続" 'nix copy --to ssh://h .#x'
expect_hit "署名" 'ssh-keygen -Y sign -f k -n git f'
expect_hit "署名" 'ssh-add -T k.pub'
expect_hit "ssh の接続" 'flock /tmp/lock -c "ssh h true"'
expect_hit "ssh の接続" $'cat <<EOF >x\nbody\nEOF\nssh h true'
expect_hit "ssh の接続" $'cat <<-EOF >x\n\tbody\n\tEOF\nssh h true'

# --- 当てないもの
expect_miss 'ls -la'
expect_miss 'echo "ssh h"'
expect_miss "printf '%s\n' 'ssh h'"
expect_miss $'cat <<\'EOF\' >notes.md\nssh h true\nEOF'
expect_miss 'grep -rn ssh nix/'
expect_miss 'echo ssh'
expect_miss 'ls ~/.ssh'
expect_miss 'ssh -G h'
expect_miss 'command -v ssh'
expect_miss 'man ssh'
expect_miss '# ssh h'
expect_miss 'rsync -a a/ b/'
expect_miss 'rsync -a rsync://h/m d/'
expect_miss 'nixos-rebuild build --flake .#x'
expect_miss $'cat <<-EOF >x\n\tssh h true\n\tEOF\necho done'
expect_miss $'cat <<EOF >x\nssh h true\nEOF'
# 64 KB を超えるコマンドは読まずに抜ける (macOS の awk では読むのに数十秒かかる)
pre "cat <<'EOF' >x"$'\n'"$(printf 'filler line with git push and more text here%.0s\n' {1..1500})"$'\nEOF\nssh h true'
if silent; then
  ok "64 KB を超えるコマンドは読まずに抜ける"
else
  ng "64 KB を超えるコマンドは読まずに抜ける" "$(detail)"
fi

# --- git の署名
signing="${work}/signing.gitconfig"
printf '[commit]\n\tgpgsign = true\n[tag]\n\tgpgsign = true\n' >"${signing}"
off=(GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=commit.gpgsign GIT_CONFIG_VALUE_0=false)
expect_miss 'git commit -m x' "${work}" "GIT_CONFIG_GLOBAL=${signing}" "${off[@]}"
expect_hit "署名" 'git commit -m x' "${work}" "GIT_CONFIG_GLOBAL=${signing}"
expect_hit "署名" 'git -c commit.gpgsign=true commit -m x' "${work}" "${off[@]}"
expect_hit "署名" 'git commit -S -m "fix ssh"'
expect_miss 'git commit -m "fix ssh"'
expect_miss 'git commit --no-gpg-sign -m x' "${work}" "GIT_CONFIG_GLOBAL=${signing}"
expect_miss 'git rebase --abort' "${work}" "GIT_CONFIG_GLOBAL=${signing}"
expect_hit "署名" 'git rebase --continue' "${work}" "GIT_CONFIG_GLOBAL=${signing}"
expect_hit "署名" 'git tag -s v1 -m v1'
expect_hit "署名" 'git tag v1' "${work}" "GIT_CONFIG_GLOBAL=${signing}"
expect_miss 'git tag v1'
expect_miss 'git tag -l' "${work}" "GIT_CONFIG_GLOBAL=${signing}"
expect_miss 'git tag -d v1' "${work}" "GIT_CONFIG_GLOBAL=${signing}"
expect_miss 'git status' "${work}" "GIT_CONFIG_GLOBAL=${signing}"

# --- git の相手が ssh の remote
git init -q "${work}/sshrepo"
git -C "${work}/sshrepo" remote add origin git@example.invalid:x/y.git
git init -q "${work}/httpsrepo"
git -C "${work}/httpsrepo" remote add origin https://example.invalid/x/y.git
expect_hit "ssh の接続" 'git push' "${work}/sshrepo"
expect_hit "ssh の接続" "cd ${work}/sshrepo && git push origin HEAD"
expect_hit "ssh の接続" "git -C ${work}/sshrepo fetch"
expect_hit "ssh の接続" 'git fetch --all' "${work}/sshrepo"
expect_hit "ssh の接続" 'git clone ssh://h/x.git'
expect_miss 'git clone https://example.invalid/x.git'
expect_miss 'git push' "${work}/httpsrepo"
expect_miss 'git push' "${work}/sshrepo" GIT_CONFIG_COUNT=1 \
  GIT_CONFIG_KEY_0=url.https://example.invalid/.insteadOf GIT_CONFIG_VALUE_0=git@example.invalid:

# --- 一覧に足した道具 (dotfiles.claude.sshAgentNotice.extraCommands が置く JSON)
extras="${HOME}/.local/state/dotfiles/claude-ssh-agent-notice.json"
mkdir -p "${extras%/*}"
jq -cn '{extraCommands: ["nix run .#vm", "*/deploy.sh"]}' >"${extras}"
expect_hit "設定の一覧" 'nix run .#vm -- create a'
expect_hit "設定の一覧" 'nix run -L .#vm -- ip a'
expect_hit "設定の一覧" './scripts/deploy.sh x'
expect_hit "設定の一覧" 'cd infra && nix run .#vm -- deploy a'
expect_miss 'nix run .#vm-test'
expect_miss 'nix build .#vm'
expect_miss 'echo nix run .#vm'
printf '{"extraCommands": ' >"${extras}"
expect_hit "ssh の接続" 'ssh h true'
expect_miss 'nix run .#vm -- create a'
rm -f "${extras}"

# --- 知らせる文: 頭は包むコマンドを外し、80 文字で切る
long="ssh h $(printf 'x%.0s' {1..100})"
expect_notice "頭は包むコマンドを外したもの" \
  "${title} (ssh の接続): ssh h true — ${none_conn}" 'timeout 5 ssh h true'
expect_notice "頭は 80 文字で切る" \
  "${title} (ssh の接続): ${long:0:79}… — ${none_conn}" "${long}"
expect_notice "WSL で SSH_AUTH_SOCK が空なら、Windows の 1Password が出すと言う (ssh は ssh.exe へのラッパー)" \
  "${title} (ssh の接続): ssh h — 承認の画面は Windows の 1Password が出す (要求元は「Windows Terminal」としか出ない)" \
  'ssh h' "${work}" WSL_DISTRO_NAME=Ubuntu

# --- 承認の画面の接続
agent="${HOME}/.ssh/agent"
mkdir -p "${agent}" "${HOME}/.1password"
# 10/22 08:59 と 11:54 (UTC)
t0859=1792659540
t1154=1792670040
# sshd の口 (s.*.sshd.*) を作り、接続が入った時刻としてファイルの時刻を置く
: >"${agent}/s.k.sshd.A"
touch -d "@${t0859}" "${agent}/s.k.sshd.A"
ln -s "${agent}/s.k.sshd.A" "${HOME}/.ssh/agent.a.sock"
expect_notice "転送された接続は、sshd の口のファイルの時刻で出す" \
  "${title} (ssh の接続): ssh h — 承認の画面は 10/22 08:59 に入った接続の端末に出る" \
  'ssh h' "${work}" "SSH_AUTH_SOCK=${HOME}/.ssh/agent.a.sock"

: >"${agent}/s.k.sshd.C"
touch -d "@${t1154}" "${agent}/s.k.sshd.C"
# より新しい接続のある口の接続の文 (断られたあとの場面でも使う)
fwd_conn='承認の画面は 10/22 08:59 に入った接続の端末に出る (より新しい接続: 10/22 11:54)'
expect_notice "同じ dir により新しい接続があれば、その時刻を添える" \
  "${title} (ssh の接続): ssh h — ${fwd_conn}" \
  'ssh h' "${work}" "SSH_AUTH_SOCK=${HOME}/.ssh/agent.a.sock"

: >"${HOME}/.1password/agent.sock"
expect_notice "手元の agent は path で出す" \
  "${title} (ssh の接続): ssh h — 承認の画面はこのマシンの agent (~/.1password/agent.sock) が出す" \
  'ssh h' "${work}" "SSH_AUTH_SOCK=${HOME}/.1password/agent.sock"

ln -s "${agent}/s.k.sshd.GONE" "${HOME}/.ssh/agent.dead.sock"
expect_notice "先の無い口は、出ないと言う" \
  "${title} (ssh の接続): ssh h — 承認の画面は出ない (agent の口 ~/.ssh/agent.dead.sock の先が無い)" \
  'ssh h' "${work}" "SSH_AUTH_SOCK=${HOME}/.ssh/agent.dead.sock"

expect_notice "コマンドの頭の SSH_AUTH_SOCK= が env より勝つ" \
  "${title} (ssh の接続): ssh h — 承認の画面はこのマシンの agent (~/.1password/agent.sock) が出す" \
  "SSH_AUTH_SOCK=${HOME}/.1password/agent.sock ssh h" "${work}" "SSH_AUTH_SOCK=${HOME}/.ssh/agent.dead.sock"
expect_notice "コマンドの頭の SSH_AUTH_SOCK= の ~ を置き換える" \
  "${title} (ssh の接続): ssh h — ${fwd_conn}" \
  'SSH_AUTH_SOCK=~/.ssh/agent.a.sock ssh h'
# shellcheck disable=SC2016 # hook に渡すコマンドの文字 ($HOME は hook が置き換える)
expect_notice "コマンドの頭の SSH_AUTH_SOCK= の \$HOME を置き換える" \
  "${title} (ssh の接続): ssh h — ${fwd_conn}" \
  'SSH_AUTH_SOCK=$HOME/.ssh/agent.a.sock ssh h'

echo "== ssh-agent-notice.sh: 断られたあと (PostToolUse・PostToolUseFailure)"

# 偽の agent と使い捨ての sshd で集めた文言 (spec §9)。この file を cat しても行の頭に来ないよう、変数に入れて使う。
# OpenSSH は自分のエラー行を \r\n で終える (Claude Code は tool の出力の \r を残す)。git は ssh-keygen の出力の \r を
# ? に変えて出す
key_comment='"1pass SSH Key (test)"'
ssh_refused="sign_and_send_pubkey: signing failed for ED25519 ${key_comment} from agent: agent refused operation"$'\r'
ssh_broken="sign_and_send_pubkey: signing failed for ED25519 ${key_comment} from agent: communication with agent failed"$'\r'
git_refused=$'error: Signing file /tmp/.git_signing_buffer_tmpAB\nCouldn\'t sign message (signer): agent refused operation?\nSigning /tmp/.git_signing_buffer_tmpAB failed: agent refused operation?\n\nfatal: failed to write commit object'
git_nosock=$'error: Couldn\'t get agent socket?\n\nfatal: failed to write commit object'
git_nokey=$'error: Couldn\'t load public key /tmp/.git_signing_key_tmpQ1: No such file or directory?\n\nfatal: failed to write commit object'
denied=$'u@h: Permission denied (publickey).\r'

# Claude に足す文の部品 (spec §10 から写したもの)
desc_refused='1Password に断られた (承認の画面で断られたか、応えないまま時間切れになったか、1Password がロック中だった)'
desc_broken='agent との通信が切れた (agent への接続が途中で閉じた)'
desc_unreachable='agent に届かない (SSH_AUTH_SOCK の先に agent がいない)'
first_refused='1Password を開いて承認するので、打ち直す'
first_reconnect='手元の PC からこのマシンへ接続し直す (agent の口を張り替える) ので、打ち直す'
first_local='1Password を起動してロックを解除するので、打ち直す'
first_windows='Windows の 1Password を起動してロックを解除するので、打ち直す'
first_none='agent を使えるようにする (SSH_AUTH_SOCK を設定する) ので、打ち直す'
child_default='hc の指揮役から依頼を受けて動いている子は、AskUserQuestion を使わず、問いと選択肢を書いてターンを終える (指揮役がユーザーに聞く)。それ以外は AskUserQuestion で聞く。'
child_hc='この端末は hc の指揮役の子 (hc の親の端末がいるか、label pjp.role=child がある) なので、AskUserQuestion を使わず、問いと選択肢を書いてターンを終える (指揮役がユーザーに聞く)。'
outside='hc の外の会話'
# 接続の文 (fwd_sock と fwd_conn は「承認の画面の接続」の節で作った、より新しい接続のある転送された agent の口とその文)
fwd_sock="${HOME}/.ssh/agent.a.sock"
local_sock="${HOME}/.1password/agent.sock"
local_conn='承認の画面はこのマシンの agent (~/.1password/agent.sock) が出す'
dead_conn='承認の画面は出ない (agent の口 ~/.ssh/agent.dead.sock の先が無い)'
windows_conn='承認の画面は Windows の 1Password が出す (要求元は「Windows Terminal」としか出ない)'

# want_ctx <説明> <1 つ目> <頭> <どこから> <接続> <子の決まり>
want_ctx() {
  printf '%s\n%s\n%s\n%s\n%s' \
    "[ssh-agent] 直前の Bash は SSH agent (1Password) を使えずに失敗した: $1。" \
    "同じコマンドを打ち直さない (承認されないまま同じ失敗を繰り返す)。" \
    "1. 何を ($3 の接続先や署名する対象) と、どこから ($4) を書く。$5。" \
    "2. 選択肢の問いを出す: ① $2 (推奨) ② この手順を飛ばして進める ③ ここで止める。① が選ばれたら、同じコマンドを 1 回だけ打ち直す。" \
    "$6"
}
# want_sub_ctx <説明> <頭> <どこから> <接続>
want_sub_ctx() {
  printf '%s\n%s\n%s' \
    "[ssh-agent] 直前の Bash は SSH agent (1Password) を使えずに失敗した: $1。" \
    "同じコマンドを打ち直さない (承認されないまま同じ失敗を繰り返す)。" \
    "subagent の中なので、ユーザーには聞かない。ここまでの結果と、失敗したこと (何を: $2 の接続先や署名する対象。どこから: $3。$4) を報告に書いて作業を終える。問いは呼び出した会話が出す。"
}

# post <event> <コマンド> <出力> [NAME=VALUE…]: 失敗 (PostToolUseFailure) なら出力を error に、成功 (PostToolUse) なら
# tool_response.stdout に入れて流す。extra_json (既定 {}) を入力に重ねる
extra_json='{}'
post() {
  local ev=$1 cmd=$2 text=$3
  shift 3
  jq -cn --arg ev "${ev}" --arg c "${cmd}" --arg t "${text}" --arg d "${work}" --argjson x "${extra_json}" '
    {session_id: "s", hook_event_name: $ev, tool_name: "Bash", tool_input: {command: $c}, cwd: $d}
    + (if $ev == "PostToolUseFailure" then {error: $t, is_interrupt: false}
       else {tool_response: {stdout: $t, stderr: "", interrupted: false, isImage: false}} end)
    + $x' >"${work}/in"
  env "$@" bash "${script}" <"${work}/in" >"${work}/stdout" 2>"${work}/stderr"
  echo $? >"${work}/rc"
}
ctx() {
  jq -r '.hookSpecificOutput.additionalContext // empty' "${work}/stdout" 2>/dev/null
}
# 指示を足したか: exit 0・1 行の JSON・hookEventName が $1・会話の 1 行が $2・指示が $3
told() {
  [[ $(cat "${work}/rc") == 0 ]] \
    && [[ $(wc -l <"${work}/stdout") == 1 ]] \
    && [[ $(jq -r '.hookSpecificOutput.hookEventName // empty' "${work}/stdout" 2>/dev/null) == "$1" ]] \
    && [[ $(notice) == "$2" ]] \
    && [[ $(ctx) == "$3" ]]
}
# expect_told <説明> <event> <会話の 1 行> <指示> <コマンド> <出力> [NAME=VALUE…]
expect_told() {
  local what=$1 ev=$2 sys=$3 want=$4
  shift 4
  post "${ev}" "$@"
  if told "${ev}" "${sys}" "${want}"; then
    ok "${what}"
  else
    ng "${what}" "want_sys=${sys}"$'\n'"want_ctx=${want}"$'\n'"$(detail)"
  fi
}
# expect_quiet <説明> <event> <コマンド> <出力> [NAME=VALUE…]
expect_quiet() {
  local what=$1
  shift
  post "$@"
  if silent; then
    ok "${what}"
  else
    ng "${what}" "$(detail)"
  fi
}

expect_told "ssh が断られたら、打ち直さずに 3 つの選択肢を出させる" PostToolUseFailure \
  "🔑 1Password に断られた: ssh h true — ${fwd_conn}" \
  "$(want_ctx "${desc_refused}" "${first_refused}" "ssh h true" "${outside}" "${fwd_conn}" "${child_default}")" \
  'ssh h true' "Exit code 255"$'\n'"${ssh_refused}"$'\n'"${denied}" "SSH_AUTH_SOCK=${fwd_sock}"
expect_told "git の署名が断られても同じ" PostToolUseFailure \
  "🔑 1Password に断られた: git commit -S -m x — ${none_conn}" \
  "$(want_ctx "${desc_refused}" "${first_refused}" "git commit -S -m x" "${outside}" "${none_conn}" "${child_default}")" \
  'git commit -S -m x' "Exit code 128"$'\n'"${git_refused}"
expect_told "転送された agent との通信が切れたら、接続し直す選択肢にする" PostToolUseFailure \
  "🔑 SSH agent との通信が切れた: ssh h true — ${fwd_conn}" \
  "$(want_ctx "${desc_broken}" "${first_reconnect}" "ssh h true" "${outside}" "${fwd_conn}" "${child_default}")" \
  'ssh h true' "Exit code 255"$'\n'"${ssh_broken}"$'\n'"${denied}" "SSH_AUTH_SOCK=${fwd_sock}"
expect_told "手元の agent との通信が切れたら、1Password を起動する選択肢にする" PostToolUseFailure \
  "🔑 SSH agent との通信が切れた: ssh h true — ${local_conn}" \
  "$(want_ctx "${desc_broken}" "${first_local}" "ssh h true" "${outside}" "${local_conn}" "${child_default}")" \
  'ssh h true' "Exit code 255"$'\n'"${ssh_broken}"$'\n'"${denied}" "SSH_AUTH_SOCK=${local_sock}"
expect_told "git の署名で agent の口が無ければ (SSH_AUTH_SOCK が空)、届かない" PostToolUseFailure \
  "🔑 SSH agent に届かない: git commit -S -m x — ${none_conn}" \
  "$(want_ctx "${desc_unreachable}" "${first_none}" "git commit -S -m x" "${outside}" "${none_conn}" "${child_default}")" \
  'git commit -S -m x' "Exit code 128"$'\n'"${git_nosock}"
expect_told "WSL で鍵を ssh-add -L から引けずに署名に落ちたら、Windows の 1Password を起動する選択肢にする" PostToolUseFailure \
  "🔑 SSH agent に届かない: git tag -s v1 -m v1 — ${windows_conn}" \
  "$(want_ctx "${desc_unreachable}" "${first_windows}" "git tag -s v1 -m v1" "${outside}" "${windows_conn}" "${child_default}")" \
  'git tag -s v1 -m v1' "Exit code 128"$'\n'"${git_nokey}" WSL_DISTRO_NAME=Ubuntu
expect_told "鍵の認証の失敗は、agent の口の先が無いときだけ届かないとみなす" PostToolUseFailure \
  "🔑 SSH agent に届かない: ssh h true — ${dead_conn}" \
  "$(want_ctx "${desc_unreachable}" "${first_reconnect}" "ssh h true" "${outside}" "${dead_conn}" "${child_default}")" \
  'ssh h true' "Exit code 255"$'\n'"${denied}" "SSH_AUTH_SOCK=${HOME}/.ssh/agent.dead.sock"
expect_quiet "agent の口が生きているときの鍵の認証の失敗では黙る" PostToolUseFailure \
  'ssh h true' "Exit code 255"$'\n'"${denied}" "SSH_AUTH_SOCK=${local_sock}"
expect_quiet "SSH_AUTH_SOCK が空のときの鍵の認証の失敗では黙る (WSL の ssh.exe など。たいてい相手に鍵が無いだけ)" PostToolUseFailure \
  'ssh h true' "Exit code 255"$'\n'"${denied}"
expect_told "成功した Bash (2>&1 | tail で終了コードが隠れた) でも、ssh の出す形の行 (\\r で終わる) があれば当てる" PostToolUse \
  "🔑 1Password に断られた: ssh h true — ${fwd_conn}" \
  "$(want_ctx "${desc_refused}" "${first_refused}" "ssh h true" "${outside}" "${fwd_conn}" "${child_default}")" \
  'ssh h true 2>&1 | tail -3' "${ssh_refused}"$'\n'"${denied}" "SSH_AUTH_SOCK=${fwd_sock}"
expect_quiet "成功した grep の結果 (file:行: の後ろの断り) では黙る" PostToolUse \
  'grep -rn signing nix/' "nix/x.sh:12:${ssh_refused}"
expect_quiet "成功した Bash の行の途中の断りでは黙る" PostToolUse \
  'cat notes.md' "- ${ssh_refused%$'\r'} が出たら"$'\n'"  echo \"${git_nosock%%$'\n'*}\""
phrase=${ssh_refused%$'\r'}
phrase=${phrase##*: }
expect_quiet "失敗した diff の、行の途中の断りでは黙る" PostToolUseFailure 'git diff --exit-code' \
  "Exit code 1"$'\n'"-      *\"${phrase}\"*) echo refused ;;"$'\n'"+      *\"${phrase}\"*) echo r ;;"
expect_quiet "失敗した diff の、見本を変数に入れた行の鍵の読み込みの失敗では黙る" PostToolUseFailure 'git diff --exit-code' \
  "Exit code 1"$'\n'"+git_nokey=\$'${git_nokey%%$'\n'*}'"
expect_quiet "失敗した cat の、文書の表の中の断りでは黙る" PostToolUseFailure 'cat docs/x.md missing.md' \
  "Exit code 1"$'\n'"| 断られた | \`${git_nosock%%$'\n'*}\` (git) |"$'\n'"cat: missing.md: No such file or directory"
expect_quiet "失敗した出力の、行をまたいだ Permission denied と publickey では黙る" PostToolUseFailure 'cp a b' \
  $'Exit code 1\ncp: cannot open \'a\': Permission denied (os error 13)\n/home/u/.ssh/id_ed25519.publickey' \
  "SSH_AUTH_SOCK=${HOME}/.ssh/agent.dead.sock"
expect_quiet "断りの無い失敗では黙る" PostToolUseFailure 'ssh h true' $'Exit code 1\nssh: connect to host h port 22: Connection refused'
post PostToolUseFailure 'ssh h true' "Exit code 255"$'\n'"${ssh_refused}"
sed -i 's/"tool_name":"Bash"/"tool_name":"Write"/' "${work}/in"
bash "${script}" <"${work}/in" >"${work}/stdout" 2>"${work}/stderr"
echo $? >"${work}/rc"
if silent; then ok "Bash 以外の失敗では黙る"; else ng "Bash 以外の失敗では黙る" "$(detail)"; fi

# --- hc (herdr-core) の端末
# 偽の hc: 呼ばれた引数を JSON の配列で hc.log に足し、get <端末> --json には端末の JSON を返す。FAKE_HC_PARENT で親の端末
# (空なら null)、FAKE_HC_ROLE で label pjp.role (空なら置かない)、FAKE_HC_NAME で名前 (空なら null)、FAKE_HC_RC で終了コード、
# FAKE_HC_SLEEP で返事をするまでの秒を変える
fakebin="${work}/bin"
mkdir -p "${fakebin}"
hclog="${work}/hc.log"
cat >"${fakebin}/hc" <<EOF
#!${BASH}
jq -cn '\$ARGS.positional' --args -- "\$@" >>"${hclog}"
[[ -z \${FAKE_HC_SLEEP:-} ]] || sleep "\${FAKE_HC_SLEEP}"
if [[ \$1 == get ]]; then
  jq -cn --arg a "\$2" --arg n "\${FAKE_HC_NAME-dotfiles-x}" --arg p "\${FAKE_HC_PARENT-}" --arg r "\${FAKE_HC_ROLE-}" \
    '{address: \$a, name: (if \$n == "" then null else \$n end), parent: (if \$p == "" then null else \$p end),
      labels: ({"herdr.space": "sp1"} + (if \$r == "" then {} else {"pjp.role": \$r} end))}'
fi
exit "\${FAKE_HC_RC:-0}"
EOF
chmod +x "${fakebin}/hc"
: >"${hclog}"
# 偽の herdr: 呼ばれた引数を JSON の配列で herdr.log に足し、子の印のある workspace を返す。hook は herdr を呼ばないので、
# herdr.log は最後まで空のはず (旧 herdr の pane の env が漏れた場面で見る)
hlog="${work}/herdr.log"
cat >"${fakebin}/herdr" <<EOF
#!${BASH}
jq -cn '\$ARGS.positional' --args -- "\$@" >>"${hlog}"
jq -cn '{result: {workspace: {label: "🌱 dotfiles: x", tokens: {parent: "↑ 親の会話", kin: "🌱"}}, agent: {name: "dot-x"}}}'
EOF
chmod +x "${fakebin}/herdr"
: >"${hlog}"
# hc の無い PATH。手元 (hc のあるマシン) でも本物の hc を拾わないよう、使うコマンドだけを並べる
nohc="${work}/bin-nohc"
mkdir -p "${nohc}"
for c in bash env jq git awk gawk mawk cat date stat readlink touch mkdir rm mktemp sleep grep timeout; do
  p=$(command -v "${c}") && ln -sf "${p}" "${nohc}/${c}"
done
# timeout の無いマシン (macOS) を、timeout を置かない PATH で作る (偽の hc は置く)
farm="${work}/farm"
mkdir -p "${farm}"
for c in bash env jq git awk gawk mawk cat date stat readlink touch mkdir rm mktemp sleep grep; do
  p=$(command -v "${c}") && ln -sf "${p}" "${farm}/${c}"
done
ln -sf "${fakebin}/hc" "${farm}/hc"
# in_hc [NAME=VALUE…]: hc の端末の env (と偽の hc を先にした PATH) を並べる
in_hc() {
  printf '%s\n' HC_TERMINAL_ID=t1h "PATH=${fakebin}:${PATH}" "$@"
}
hc_calls() {
  jq -s 'length' "${hclog}"
}
# ms_since <date +%s%N の値>: そこからの ms
ms_since() {
  echo $((($(date +%s%N) - $1) / 1000000))
}

mapfile -t hc1 < <(in_hc)
pre 'ssh h true' "${work}" "${hc1[@]}"
if noticed && [[ $(notice) == "${title} (ssh の接続): ssh h true — ${none_conn}" && $(hc_calls) == 0 ]]; then
  ok "hc の端末でも、打つ前は hc を呼ばず、会話の 1 行だけ出す"
else
  ng "hc の端末でも、打つ前は hc を呼ばず、会話の 1 行だけ出す" "$(detail) hc=$(cat "${hclog}")"
fi

mapfile -t hc2 < <(in_hc FAKE_HC_PARENT=e56d/t8)
expect_told "hc の親の端末がいる子には、hc の子の決まりを言い切る (どこからは hc の端末の address と名前)" \
  PostToolUseFailure "🔑 1Password に断られた: ssh h true — ${none_conn}" \
  "$(want_ctx "${desc_refused}" "${first_refused}" "ssh h true" 'hc の端末 t1h「dotfiles-x」' "${none_conn}" "${child_hc}")" \
  'ssh h true' "Exit code 255"$'\n'"${ssh_refused}" "${hc2[@]}"
if [[ $(jq -sc '.' "${hclog}") == '[["get","t1h","--json"]]' ]]; then
  ok "断られたあとは hc get <端末> --json を 1 回だけ打つ"
else
  ng "断られたあとは hc get <端末> --json を 1 回だけ打つ" "hc=$(cat "${hclog}")"
fi

mapfile -t hc3 < <(in_hc FAKE_HC_ROLE=child)
expect_told "親が無くても label pjp.role=child の端末なら、hc の子の決まりを言い切る" PostToolUseFailure \
  "🔑 1Password に断られた: ssh h true — ${none_conn}" \
  "$(want_ctx "${desc_refused}" "${first_refused}" "ssh h true" 'hc の端末 t1h「dotfiles-x」' "${none_conn}" "${child_hc}")" \
  'ssh h true' "Exit code 255"$'\n'"${ssh_refused}" "${hc3[@]}"

mapfile -t hc4 < <(in_hc FAKE_HC_ROLE=hub FAKE_HC_NAME=)
expect_told "親も label pjp.role=child も無い端末 (ハブ・人が立てた会話) では、子の決まりを条件つきで書く (名前が無ければ address だけ)" \
  PostToolUseFailure "🔑 1Password に断られた: ssh h true — ${none_conn}" \
  "$(want_ctx "${desc_refused}" "${first_refused}" "ssh h true" 'hc の端末 t1h' "${none_conn}" "${child_default}")" \
  'ssh h true' "Exit code 255"$'\n'"${ssh_refused}" "${hc4[@]}"

mapfile -t hc5 < <(in_hc FAKE_HC_PARENT=e56d/t8 FAKE_HC_RC=1)
expect_told "hc が落ちたら、どこからを env の address だけにして、子の決まりを条件つきで書く" PostToolUseFailure \
  "🔑 1Password に断られた: ssh h true — ${none_conn}" \
  "$(want_ctx "${desc_refused}" "${first_refused}" "ssh h true" 'hc の端末 t1h' "${none_conn}" "${child_default}")" \
  'ssh h true' "Exit code 255"$'\n'"${ssh_refused}" "${hc5[@]}"

expect_told "hc が無いマシンでも、どこからを env の address だけにする" PostToolUseFailure \
  "🔑 1Password に断られた: ssh h true — ${none_conn}" \
  "$(want_ctx "${desc_refused}" "${first_refused}" "ssh h true" 'hc の端末 t1h' "${none_conn}" "${child_default}")" \
  'ssh h true' "Exit code 255"$'\n'"${ssh_refused}" HC_TERMINAL_ID=t1h "PATH=${nohc}"

mapfile -t hc6 < <(in_hc FAKE_HC_PARENT=e56d/t8 FAKE_HC_SLEEP=5)
t0=$(date +%s%N)
post PostToolUseFailure 'ssh h true' "Exit code 255"$'\n'"${ssh_refused}" "${hc6[@]}"
e1=$(ms_since "${t0}")
if ((e1 < 4000)) && told PostToolUseFailure "🔑 1Password に断られた: ssh h true — ${none_conn}" \
  "$(want_ctx "${desc_refused}" "${first_refused}" "ssh h true" 'hc の端末 t1h' "${none_conn}" "${child_default}")"; then
  ok "返事をしない hc は 2 秒で切り、どこからを env の address だけにして条件つきで書く"
else
  ng "返事をしない hc" "e1=${e1}ms $(detail)"
fi

mapfile -t hc7 < <(in_hc FAKE_HC_PARENT=e56d/t8 FAKE_HC_SLEEP=5 "PATH=${farm}")
t0=$(date +%s%N)
post PostToolUseFailure 'ssh h true' "Exit code 255"$'\n'"${ssh_refused}" "${hc7[@]}"
e1=$(ms_since "${t0}")
if [[ ! -e ${farm}/timeout ]] && ((e1 < 4000)) && told PostToolUseFailure "🔑 1Password に断られた: ssh h true — ${none_conn}" \
  "$(want_ctx "${desc_refused}" "${first_refused}" "ssh h true" 'hc の端末 t1h' "${none_conn}" "${child_default}")"; then
  ok "timeout の無いマシンでも、返事をしない hc を 2 秒で切る"
else
  ng "timeout の無いマシンでも、返事をしない hc を 2 秒で切る" "e1=${e1}ms $(detail)"
fi

extra_json='{"agent_id": "agent-1", "agent_type": "general-purpose"}'
expect_told "subagent の中では問いを出させず、報告に書いて終えさせる (どこからは subagent)" PostToolUseFailure \
  "🔑 1Password に断られた: ssh h true — ${none_conn}" \
  "$(want_sub_ctx "${desc_refused}" "ssh h true" "subagent general-purpose" "${none_conn}")" \
  'ssh h true' "Exit code 255"$'\n'"${ssh_refused}"
expect_told "hc の端末の subagent では、どこからを hc の端末と subagent にする" PostToolUseFailure \
  "🔑 1Password に断られた: ssh h true — ${none_conn}" \
  "$(want_sub_ctx "${desc_refused}" "ssh h true" "hc の端末 t1h「dotfiles-x」・subagent general-purpose" "${none_conn}")" \
  'ssh h true' "Exit code 255"$'\n'"${ssh_refused}" "${hc2[@]}"
extra_json='{}'

# --- 旧 herdr の pane の env が漏れた会話
# hook は herdr を呼ばない。PATH の偽の herdr (子の印のある workspace を返す) が呼ばれず、hc の端末でない会話と同じ文になるかを見る
mapfile -t leaked < <(printf '%s\n' HERDR_ENV=1 HERDR_WORKSPACE_ID=w9 HERDR_PANE_ID=w9:p1 "PATH=${fakebin}:${PATH}")
pre 'ssh h true' "${work}" "${leaked[@]}"
s1=$(noticed && [[ $(notice) == "${title} (ssh の接続): ssh h true — ${none_conn}" ]] && echo yes)
post PostToolUseFailure 'ssh h true' "Exit code 255"$'\n'"${ssh_refused}" "${leaked[@]}"
if [[ ${s1} == yes && ! -s ${hlog} ]] && told PostToolUseFailure "🔑 1Password に断られた: ssh h true — ${none_conn}" \
  "$(want_ctx "${desc_refused}" "${first_refused}" "ssh h true" "${outside}" "${none_conn}" "${child_default}")"; then
  ok "旧 herdr の pane の env (HERDR_ENV など) が漏れていても、打つ前も断られたあとも herdr を呼ばない"
else
  ng "旧 herdr の pane の env (HERDR_ENV など) が漏れていても、打つ前も断られたあとも herdr を呼ばない" \
    "s1=${s1} $(detail) herdr=$(cat "${hlog}")"
fi

# --- 黙るもの
run_raw() {
  printf '%s' "$1" | bash "${script}" >"${work}/stdout" 2>"${work}/stderr"
  echo $? >"${work}/rc"
}
run_raw "$(jq -cn '{hook_event_name: "PreToolUse", tool_name: "Write", tool_input: {file_path: "/tmp/x", content: "ssh h"}}')"
if silent; then ok "Bash 以外の tool では黙る"; else ng "Bash 以外の tool では黙る" "$(detail)"; fi
run_raw '{"tool_name": "Bash", '
s1=$(silent && echo yes)
run_raw ''
if [[ ${s1} == yes ]] && silent; then
  ok "壊れた入力・空の入力でも黙って exit 0"
else
  ng "壊れた入力・空の入力でも黙って exit 0" "s1=${s1} $(detail)"
fi
# jq が無い: PATH には cat だけを置き、bash は絶対パスで起動する
nojq="${work}/nojq"
mkdir -p "${nojq}"
ln -s "$(command -v cat)" "${nojq}/cat"
bash_bin=$(command -v bash)
jq -cn '{hook_event_name: "PreToolUse", tool_name: "Bash", tool_input: {command: "ssh h"}}' >"${work}/in"
PATH="${nojq}" "${bash_bin}" "${script}" <"${work}/in" >"${work}/stdout" 2>"${work}/stderr"
echo $? >"${work}/rc"
if silent; then ok "jq が無いときは黙って exit 0"; else ng "jq が無いときは黙って exit 0" "$(detail)"; fi

echo "== ssh-agent-notice.sh: op-reason の SSH の中継 (claude-op-reason.json の sshRelay)"

# 中継の状態を置く。$1: claude-op-reason.json の中身 (空なら消す)
relay_state() {
  local f="${HOME}/.local/state/dotfiles/claude-op-reason.json"
  mkdir -p "${f%/*}"
  if [[ -n $1 ]]; then printf '%s\n' "$1" >"${f}"; else rm -f "${f}"; fi
}
# 偽の op-reason.exe と、それを exe に書いた claude-op-reason.json (中継は on・per-call)。$1: 1 なら --status に答える (0)、
# 0 なら答えない (1)。windows-files.json は置かない (Windows の受け持ちが runner のマシンでは、そこに Windows のホームが無い)
relay_exe="${work}/relay-win/AppData/Local/Programs/op-reason/op-reason.exe"
relay_exe_set() {
  mkdir -p "${relay_exe%/*}"
  relay_state "$(jq -cn --arg exe "${relay_exe}" '{enable: true, exe: $exe, sshRelay: {enable: true, mode: "per-call"}}')"
  {
    printf '#!%s\n' "${BASH}"
    printf 'printf "%%s\\n" "$*" >>%q\n' "${work}/relay-calls"
    if [[ $1 == 1 ]]; then printf '%s\n' 'echo "the SSH relay answers (pid 42)"' 'exit 0'; else printf '%s\n' 'echo "nothing answers"' 'exit 1'; fi
  } >"${relay_exe}"
  chmod +x "${relay_exe}"
}
relay_on='{"enable":true,"sshRelay":{"enable":true,"mode":"per-call"}}'
relay_so='{"enable":true,"sshRelay":{"enable":true,"mode":"show-only"}}'
relay_off='{"enable":true,"sshRelay":{"enable":false,"mode":"per-call"}}'
relay_title='🔑 op-reason の窓が出るかも'
relay_hint="OPREASON_SSH_REASON='<何のための ssh か>'"
relay_tray='1Password の画面が出なければ、タスクバーの 1Password のアイコンから「SSHリクエストを待機中……」を開いて承認'
detour='ユーザーが言わない限り使わない'
# 知らせと、Claude に足した文 (PreToolUse の additionalContext。無ければ空)
pre_ctx() { jq -r 'if .hookSpecificOutput.hookEventName == "PreToolUse" then .hookSpecificOutput.additionalContext else empty end' "${work}/stdout" 2>/dev/null; }

relay_state "${relay_on}"
pre 'ssh example-laptop.local true' "${work}" WSL_DISTRO_NAME=Ubuntu
if [[ $(cat "${work}/rc") == 0 && $(wc -l <"${work}/stdout") == 1 ]] \
  && [[ $(notice) == "${relay_title} (ssh の接続): ssh example-laptop.local true — 許可はユーザーが op-reason の窓で押す (理由なし)。${relay_tray}" ]] \
  && [[ $(pre_ctx) == *"${relay_hint}"* && $(pre_ctx) == *"${detour}"* ]]; then
  ok "中継が on の WSL の ssh は、op-reason の窓が出ると知らせて 1Password の画面が出ないときのトレイの手を添え、理由が無ければ次から付けるよう Claude に足す"
else
  ng "中継 on の ssh (理由なし)" "$(detail)"
fi

pre "OPREASON_SSH_REASON='example-laptop のログを見る' ssh example-laptop.local true" "${work}" WSL_DISTRO_NAME=Ubuntu
if noticed && [[ $(notice) == "${relay_title} (ssh の接続): ssh example-laptop.local true — 許可はユーザーが op-reason の窓で押す (理由: example-laptop のログを見る)。${relay_tray}" ]]; then
  ok "コマンドの頭の OPREASON_SSH_REASON は理由として出し、Claude には足さない"
else
  ng "頭の理由" "$(detail)"
fi
pre 'env OPREASON_SSH_REASON=push ssh h' "${work}" WSL_DISTRO_NAME=Ubuntu
s1=$(noticed && [[ $(notice) == *"(理由: push)。${relay_tray}" ]] && echo yes)
pre 'export OPREASON_SSH_REASON="同期する"; rsync -a a h:b' "${work}" WSL_DISTRO_NAME=Ubuntu
s2=$(noticed && [[ $(notice) == "${relay_title} (ssh の接続): rsync -a a h:b — "*"(理由: 同期する)。${relay_tray}" ]] && echo yes)
pre 'ssh h' "${work}" WSL_DISTRO_NAME=Ubuntu OPREASON_SSH_REASON=会話の環境
s3=$(noticed && [[ $(notice) == *"(理由: 会話の環境)。${relay_tray}" ]] && echo yes)
if [[ ${s1} == yes && ${s2} == yes && ${s3} == yes ]]; then
  ok "env・export・この会話の環境の OPREASON_SSH_REASON も理由として出す (rsync の <host>: も中継を通る)"
else
  ng "env・export・環境の理由" "s1=${s1} s2=${s2} s3=${s3} $(detail)"
fi

relay_state "${relay_so}"
pre 'ssh h' "${work}" WSL_DISTRO_NAME=Ubuntu
if [[ $(notice) == '🔑 1Password の承認と op-reason の窓が出るかも (ssh の接続): ssh h — '*"(理由なし)。${relay_tray}" && $(pre_ctx) == *"${relay_hint}"* ]]; then
  ok "show-only では、1Password の承認と op-reason の窓が出ると知らせ、トレイの手も添える"
else
  ng "show-only" "$(detail)"
fi

relay_state "${relay_on}"
expect_notice "scp は /usr/bin/ssh を起こして中継を通らないので、今の文のまま" \
  "${title} (ssh の接続): scp a h:b — ${windows_conn}" 'scp a h:b' "${work}" WSL_DISTRO_NAME=Ubuntu
expect_notice "WSL でなければ、中継が on でも今の文のまま" \
  "${title} (ssh の接続): ssh h — ${none_conn}" 'ssh h'
relay_state "${relay_off}"
expect_notice "中継が off なら今の文のまま" \
  "${title} (ssh の接続): ssh h — ${windows_conn}" 'ssh h' "${work}" WSL_DISTRO_NAME=Ubuntu
relay_state "${relay_on}"
expect_hit "署名" 'ssh-keygen -Y sign -n git -f k x' "${work}" WSL_DISTRO_NAME=Ubuntu

# 断られたあと
post PostToolUseFailure 'ssh h true' "Exit code 255"$'\n'"${ssh_refused}" WSL_DISTRO_NAME=Ubuntu
if [[ $(cat "${work}/rc") == 0 && $(notice) == "🔑 op-reason の窓か 1Password に断られた: ssh h true — 許可の窓は Windows の op-reason の中継が出す。${relay_tray}" ]] \
  && [[ $(ctx) == *'1Password が画面を伏せたまま、約 60 秒で時間切れになったのかもしれない'* ]] \
  && [[ $(ctx) == *'① op-reason の窓で許可し、1Password の画面が出なければ'*'「SSHリクエストを待機中……」(英語の表示では "SSH request waiting") を開いて約 60 秒のうちに承認する'* ]] \
  && [[ $(ctx) == *"${detour}"* && $(ctx) == *'同じコマンドを打ち直さない'* ]]; then
  ok "中継が断ったら、op-reason の窓か 1Password に断られた (1Password が伏せたまま時間切れかも) と言い、許可してトレイから承認して打ち直す選択肢と回り道を使わない指示を足す"
else
  ng "中継で断られた" "$(detail)"
fi

relay_exe_set 0
rm -f "${work}/relay-calls"
post PostToolUseFailure 'ssh h true' "Exit code 255"$'\n'"${denied}" WSL_DISTRO_NAME=Ubuntu
if [[ $(notice) == '🔑 op-reason の SSH の中継に届かない: ssh h true — 許可の窓は Windows の op-reason の中継が出す。中継は op-reason の task が 1 分のうちに起こし直す' ]] \
  && [[ $(ctx) == *'① 1 分ほど待つ (op-reason の task が 1 分のうちに中継を起こし直す。中継を止めた (通知領域の鍵のアイコンの「止める」・relay stop) ときは起き直らないので、op-reason --settings relay start で起こす。'* ]] \
  && [[ $(ctx) == *'起き直った中継の最初の署名は、1Password の承認がもう一度要る'* && $(ctx) == *"${detour}"* ]] \
  && [[ $(cat "${work}/relay-calls") == '--ssh-agent --status' ]]; then
  ok "中継が答えないときの鍵の認証の失敗は、中継に届かない (task が 1 分のうちに起こし直す) と言い、待つか起こし直してから打ち直す選択肢にする"
else
  ng "中継が答えない" "$(detail) calls=$(cat "${work}/relay-calls" 2>/dev/null)"
fi
relay_exe_set 1
expect_quiet "中継が答えるときの鍵の認証の失敗は黙る (たいてい相手に鍵が無いだけ)" PostToolUseFailure \
  'ssh h true' "Exit code 255"$'\n'"${denied}" WSL_DISTRO_NAME=Ubuntu
relay_exe_set 0
expect_quiet "中継を通らない scp の鍵の認証の失敗は、中継が答えなくても黙る" PostToolUseFailure \
  'scp a h:b' "Exit code 255"$'\n'"${denied}" WSL_DISTRO_NAME=Ubuntu
relay_state '{"enable":true,"exe":null,"sshRelay":{"enable":true,"mode":"per-call"}}'
rm -f "${work}/relay-calls"
post PostToolUseFailure 'ssh h true' "Exit code 255"$'\n'"${denied}" WSL_DISTRO_NAME=Ubuntu
if [[ $(notice) == '🔑 op-reason の SSH の中継に届かない: ssh h true — 許可の窓は Windows の op-reason の中継が出す。中継は op-reason の task が 1 分のうちに起こし直す' && ! -e "${work}/relay-calls" ]]; then
  ok "claude-op-reason.json に exe が無ければ (Windows のユーザー名の無いマシン)、中継に届かないとみなす"
else
  ng "exe が無い" "$(detail) calls=$(cat "${work}/relay-calls" 2>/dev/null)"
fi

echo "== ssh-agent-notice.sh: op-reason の SSH の理由の hook と並べたとき (claude-op-reason.json の hook.enable)"

relay_hook='{"enable":true,"sshRelay":{"enable":true,"mode":"per-call"},"hook":{"enable":true,"command":"/p/bin/op-reason"}}'
relay_state "${relay_hook}"
pre 'ssh example-laptop.local true' "${work}" WSL_DISTRO_NAME=Ubuntu
s1=$(silent && echo yes)
pre 'ssh h true' "${work}" WSL_DISTRO_NAME=Ubuntu OPREASON_SSH_REASON=会話の環境
s2=$(silent && echo yes)
pre 'scp a h:b' "${work}" WSL_DISTRO_NAME=Ubuntu
s3=$(silent && echo yes)
pre 'rsync -a a h:b' "${work}" WSL_DISTRO_NAME=Ubuntu
s4=$(silent && echo yes)
if [[ ${s1} == yes && ${s2} == yes && ${s3} == yes && ${s4} == yes ]]; then
  ok "hook を登録したマシンでは、hook も止める接続 (ssh・scp・rsync の <host>:) に理由の無いコマンドで黙る (会話の環境に理由があっても)"
else
  ng "hook が止める接続で黙る" "s1=${s1} s2=${s2} s3=${s3} s4=${s4} $(detail)"
fi

pre "OPREASON_SSH_REASON='example-laptop のログを見る' ssh example-laptop.local true" "${work}" WSL_DISTRO_NAME=Ubuntu
if noticed && [[ $(notice) == "${relay_title} (ssh の接続): ssh example-laptop.local true — 許可はユーザーが op-reason の窓で押す (理由: example-laptop のログを見る)。${relay_tray}" ]]; then
  ok "hook を登録したマシンでも、コマンドが OPREASON_SSH_REASON に触れていれば今までどおり理由を出して知らせる"
else
  ng "hook と理由つきの ssh" "$(detail)"
fi

jq -cn '{extraCommands: ["nix run .#vm"]}' >"${HOME}/.local/state/dotfiles/claude-ssh-agent-notice.json"
pre_desc='infra-v2 の VM を作る'
pre 'nix run .#vm -- create a' "${work}" WSL_DISTRO_NAME=Ubuntu
if noticed && [[ $(notice) == "${relay_title} (設定の一覧): nix run .#vm -- create a — 許可はユーザーが op-reason の窓で押す (理由 (Bash の説明から): infra-v2 の VM を作る)。${relay_tray}" ]]; then
  ok "hook が止めない道具 (設定の一覧) は、説明を「理由 (Bash の説明から)」と出し、Claude には足さない"
else
  ng "設定の一覧と説明の理由" "$(detail)"
fi
pre 'nixos-rebuild switch --target-host h' "${work}" WSL_DISTRO_NAME=Ubuntu
if noticed && [[ $(notice) == *"(理由 (Bash の説明から): infra-v2 の VM を作る)。${relay_tray}" ]]; then
  ok "nixos-rebuild の --target-host (hook は止めない) も、説明を理由として出す"
else
  ng "nixos-rebuild と説明の理由" "$(detail)"
fi
pre_desc=' '
pre 'nix run .#vm -- create a' "${work}" WSL_DISTRO_NAME=Ubuntu
if [[ $(notice) == *"(理由なし)。${relay_tray}" && $(pre_ctx) == *"${relay_hint}"* ]]; then
  ok "説明が空なら (hook は付けない)、今までどおり理由なしと出し、次から付けるよう Claude に足す"
else
  ng "説明が空" "$(detail)"
fi
pre_desc=d
rm -f "${HOME}/.local/state/dotfiles/claude-ssh-agent-notice.json"

relay_state '{"enable":true,"sshRelay":{"enable":true,"mode":"per-call"},"hook":{"enable":false,"command":null}}'
pre 'ssh h true' "${work}" WSL_DISTRO_NAME=Ubuntu
if [[ $(notice) == "${relay_title} (ssh の接続): ssh h true — 許可はユーザーが op-reason の窓で押す (理由なし)。${relay_tray}" && $(pre_ctx) == *"${relay_hint}"* ]]; then
  ok "hook.enable が false なら今までどおり (理由なしと、次から付けるよう Claude に足す)"
else
  ng "hook.enable が false" "$(detail)"
fi
relay_state ""

echo "== ${pass} passed, ${fail} failed"
[[ ${fail} == 0 ]]
