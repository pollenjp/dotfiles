#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code の PostToolUse フック。設計を書き出した・PR を作った瞬間に、
# 「解説動画を作るか聞く場面か判断せよ」と Claude の文脈へ 1 文を差し込む。
#
# 作るかどうかはここでは決めない。決めるのは skill (pjp-video-explainer-offer。
# private な claude-skills にある) の側で、ここは瞬間を見つけて知らせるだけ。
#
# ## 聞くか、作り始めるか
#
# dotfiles が置く ~/.local/state/dotfiles/video-offer.json (dotfiles.agents.videoOffer.autoStart.enable。
# 旧名 claude-video-offer.json へもフォールバック。ADR 023) の autoStart が真偽値の true のときだけ、「解説動画の短尺を裏で作り始めること」と知らせる。
# false・ファイルが無い・壊れているときは「解説動画を作るかを聞くこと」と知らせる。skill も同じファイルを読む。
#
# ## 知らせる場面
#
#   PR の作成     Bash で gh pr create が成功した (stdout に PR の URL がある)
#   設計のページ  Write でタグ「設計」を含む cc-page の index.html を新しく作った
#   設計の文書    Write で docs/superpowers/specs/*.md か、ADR そのもの (docs/adr/<名前>.md か
#                 docs/adr/<名前>/README.md) を新しく作った
#
# ## 黙る場面
#
#   - subagent の中 (入力に agent_id がある)。subagent の中では作らない (受け取る人がいない)
#   - 指揮役から依頼を受けた子の会話 (hc の端末の label pjp.role が child。pjp child new が付ける)。聞くのは指揮役の 1 か所。
#     hc の端末の外・hc が無い・2 秒で答えないときは、子と分からないので知らせる
#   - skill が入っていないマシン (claude-skills を取れない、public な dotfiles だけの環境)
#   - skill を Claude が呼べないマシン。settings.json の skillOverrides で pjp-video-explainer-offer を
#     off か user-invocable-only にしたとき (dotfiles はこの key を書かない。聞くことも止めたいマシンが
#     手で書く)。知らせても skill は呼べず、SKILL.md を直接読ませることになる。
#     見るのは user の settings.json (${CLAUDE_CONFIG_DIR:-~/.claude}/settings.json) だけ
#   - ユーザーが「このセッションでは聞かない・作らない」を選んだセッション。skill がそのとき
#     ${XDG_STATE_HOME:-~/.local/state}/pjp-video-offer/off-<session_id> を置く。
#     会話の圧縮で選んだことが消えても、ここで黙らせる
#   - gh pr create を流していないコマンド。引数・コメント・heredoc の本文に字があるだけのもの (git grep 'gh pr create') も
#     (コマンドの読み方と、登録の if だけに頼らないわけは pr-assignee-nudge.sh)
#   - 既存の PR を返しただけの gh pr create (stdout に「a pull request for branch … already exists」)。
#     gh は exit 1 で終わるが、2>&1 | tail でつなぐと exit code が tail の 0 になり、成功として届く
#   - 新しく作ったのではない書き込み (type が create でない)。版を直すたびに知らせない
#   - ADR の dir の中の textbook や図、ADR の一覧 (docs/adr/README.md)。1 本の ADR で何度も知らせない
#   - 想定外の入力。tool の流れを止めないよう、何があっても exit 0 で終える
#
# ## 登録
#
# scripts/bootstrap-claude-hook.sh が settings.json の hooks.PostToolUse に 2 件足す
# (matcher Bash + if "Bash(gh pr create *)" と、matcher Write)。
#
# Codex CLI (nix/files/codex/hooks/codex-nudge-adapter.sh) と Antigravity (nix/files/agy/hooks/agy-nudge-adapter.sh) でも、アダプタが
# 入力の形を直してこの script を流す (CLAUDE_CONFIG_DIR をそのエージェントの skill の置き場の親にする)。
#
# Windows の Claude Code では、同じふるまい (と文) を Rust に写した win/runner/src/hooks/video_offer_nudge.rs が動く (Git Bash に jq が
# 無いため)。ここを直したら、そちらも同じに直す (win-runner の CI が、同じ入力でこの script と突き合わせ、この script の試験
# nix/tests/video-offer-nudge.test.sh を Rust の口にも流す)。

set -u -o pipefail

# 黙って抜ける場合も、先に stdin を読み切る (書き手の Claude Code を待たせない)
input=$(cat) || exit 0

skill_md="${CLAUDE_CONFIG_DIR:-${HOME}/.claude}/skills/pjp-video-explainer-offer/SKILL.md"
[[ -f ${skill_md} ]] || exit 0
command -v jq &>/dev/null || exit 0

# skill を Claude が呼べない値なら黙る。読めない・壊れている・知らない値なら、今どおり知らせる
# (止めるかどうかを hook で決めない。作るかどうかは skill が決める)
settings="${CLAUDE_CONFIG_DIR:-${HOME}/.claude}/settings.json"
case $(jq -r '.skillOverrides["pjp-video-explainer-offer"] // empty' "${settings}" 2>/dev/null) in
  off | user-invocable-only) exit 0 ;;
esac

# 入力の 1 項目を取り出す。無い・壊れている → 空文字
field() {
  jq -r "$1 // empty" <<<"${input}" 2>/dev/null || true
}

[[ -z $(field '.agent_id') ]] || exit 0

# 「このセッションでは作らない」の印。session_id は Claude Code の UUID だが、パスに使うので形を確かめる
session_id=$(field '.session_id')
if [[ ${session_id} =~ ^[A-Za-z0-9_-]+$ && -e "${XDG_STATE_HOME:-${HOME}/.local/state}/pjp-video-offer/off-${session_id}" ]]; then
  exit 0
fi

# gh pr create を流すコマンドか。strip_heredocs と created は pr-assignee-nudge.sh と同じ式 (読み方とわけもそこ)
read -r -d '' parse <<'JQ' || true
# heredoc の本文 (<<EOF・<<'EOF'・<<"EOF"・<<-EOF の次の行から、終わりの印の行まで) を外す。1 行に heredoc が
# 2 つあれば前の 1 つだけ。<<< (here-string) は heredoc と読まない
def strip_heredocs:
  reduce (split("\n")[]) as $line ({out: [], end: null, tabs: false};
    if .end != null then
      if (if .tabs then ($line | sub("^\t+"; "")) else $line end) == .end then .end = null else . end
    else
      .out += [$line]
      | (first($line | match("(?:^|[^<])<<(-?)[ \t]*(['\"]?)([A-Za-z_][A-Za-z0-9_]*)\\2")) // null) as $m
      | if $m == null then . else .end = $m.captures[2].string | .tabs = ($m.captures[0].string == "-") end
    end)
  | .out | join("\n");
# 流れる gh pr create の後ろの語を、1 つにつき 1 つ出す (上の「コマンドの読み方」)
def created:
  "gh\\s+pr\\s+create" as $create
  | strip_heredocs
  | select(test($create))
  # '…' の中に ' を書く形 ('\'' と '"'"') は、' を落としてつなぐ
  | gsub("'\\\\''"; "") | gsub("'\"'\"'"; "")
  # コメント (c)・"… の中で gh pr create を流す $( か ` まで (o)・'…' (s)・"…" (d)。左から先に始まる方を取るので、"it's" や
  # コメントの中の ' では切れない。gh pr create を含む引用符は、中身を base64 で持ち歩く
  | gsub("(?<c>(?:^|(?<=[\\s;&|(]))#[^\n]*)|\"(?:[^\"\\\\]|\\\\[\\s\\S])*?(?<o>\\$\\(|`)(?=(?:[^()`]|\\([^()`]*\\))*\($create))|'(?<s>[^']*)'|\"(?<d>(?:[^\"\\\\]|\\\\[\\s\\S])*)\"";
      if .c then "" elif .o then "Q\(.o)"
      elif (.s // .d) == "@me" then "@me"
      elif (.s // .d | test($create)) then
        "\u0002\(.s // (.d | gsub("\\\\(?<e>[\"\\\\$`])"; .e)) | @base64)\u0003"
      else "Q" end)
  # \ の行の継ぎをつなぎ、; & | 改行で単純コマンドに分ける (2>&1 の & でも切れるので、その後ろの語は読まない)
  | gsub("\\\\\n"; " ") | splits("[;&|\n]") as $simple
  | ($simple | select(test("^\\s*(?:echo|printf)\\s[^(`]*$") | not)
      | capture("(?:^|[\\s/(`])\($create)(?<a>(?:[\\s)`].*)?)$").a),
    # shell に渡して流す引用符の中
    ($simple | match("\u0002([^\u0003]*)\u0003"; "g")
      | select($simple[:.offset]
          | test("(?i)(?:^|[\\s/\\\\(`])(?:(?:(?:ba|z|da|k|fi|pw)?sh|powershell)(?:\\.exe)?\\s(?:.*\\s)?-[a-z]*c(?:ommand)?|cmd(?:\\.exe)?\\s(?:.*\\s)?/c|eval|ssh(?:\\.exe)?\\s.*)\\s*\\$?$"))
      | .captures[0].string | @base64d | created);
any(.tool_input.command | created; true)
JQ

kind=""
target=""
case $(field '.tool_name') in
  Bash)
    if [[ $(field '.tool_input.command') == *gh*pr*create* ]] && jq -e "${parse}" <<<"${input}" &>/dev/null; then
      stdout=$(field '.tool_response.stdout')
      # 既存の PR を返しただけなら、作ったのではない (gh の文: a pull request for branch "x" into branch "y" already exists:)
      [[ ${stdout} != *"a pull request for branch"*"already exists"* ]] || exit 0
      target=$(
        grep -oE 'https://[^[:space:]/]+/[^[:space:]/]+/[^[:space:]/]+/pull/[0-9]+' <<<"${stdout}" \
          | tail -n 1
      )
      [[ -z ${target} ]] || kind="pr"
    fi
    ;;
  Write)
    [[ $(field '.tool_response.type') == create ]] || exit 0
    path=$(field '.tool_input.file_path')
    case ${path} in
      */cc-pages/sessions/*/*/index.html)
        dir=$(dirname -- "${path}")
        if jq -e '(.tags | type) == "array" and (.tags | any(type == "string" and contains("設計")))' \
          "${dir}/page.json" &>/dev/null; then
          kind="design-page"
          target=${dir}
        fi
        ;;
      */docs/superpowers/specs/*.md)
        kind="design-doc"
        target=${path}
        ;;
      */docs/adr/*)
        # ADR そのものだけ。case の * は / もまたぐので、docs/adr/ から後ろの形で絞る
        rest=${path#*/docs/adr/}
        if [[ ${rest} =~ ^[^/]+/README\.md$ || (${rest} =~ ^[^/]+\.md$ && ${rest} != README.md) ]]; then
          kind="design-doc"
          target=${path}
        fi
        ;;
    esac
    ;;
esac

[[ -n ${kind} ]] || exit 0

if [[ -n ${HC_TERMINAL_ID:-} ]] \
  && timeout 2 hc get "${HC_TERMINAL_ID}" --json </dev/null 2>/dev/null | jq -e '.labels["pjp.role"] == "child"' &>/dev/null; then
  exit 0
fi

# 真偽値の true のときだけ作り始める。jq -e の終了コードで決めるので、false・読めない・空・壊れている
# (true の後ろのゴミを含む)・別の型はどれも 0 以外になり、聞く側になる
video_offer_state="${HOME}/.local/state/dotfiles/video-offer.json"
if [[ ! -f ${video_offer_state} ]]; then
  video_offer_state="${HOME}/.local/state/dotfiles/claude-video-offer.json"
fi
if jq -e '.autoStart == true' "${video_offer_state}" &>/dev/null; then
  act="解説動画の短尺を裏で作り始めること"
else
  act="解説動画を作るかを聞くこと"
fi

case ${kind} in
  pr)
    msg="[解説動画] PR を作った (${target})。pjp-video-explainer-offer skill を読み、作る条件に合えば、PR の URL を返すときに${act}。合わなければ何もしない。"
    ;;
  design-page)
    msg="[解説動画] タグ「設計」の cc-page を作った (${target})。pjp-video-explainer-offer skill を読み、作る条件に合えば、承認を聞く前に${act}。合わなければ何もしない。"
    ;;
  design-doc)
    msg="[解説動画] 設計の文書を作った (${target})。pjp-video-explainer-offer skill を読み、作る条件に合えば、レビューや承認を頼む前に${act}。合わなければ何もしない。"
    ;;
  *)
    exit 0
    ;;
esac

jq -cn --arg msg "${msg}" '{hookSpecificOutput: {hookEventName: "PostToolUse", additionalContext: $msg}}' || true
exit 0
