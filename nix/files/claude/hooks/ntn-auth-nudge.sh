#!/usr/bin/env bash
# shellcheck shell=bash
#
# Claude Code の PreToolUse・PostToolUse・PostToolUseFailure フック (matcher Bash)。Notion の CLI の ntn を素で打とうとしたときと、
# tool の出力に ntn の認証の失敗が出たときに、Notion の認証の決まり (skill pjp-notion-profile の節「ntn login を頼む前に」) を読むよう
# 1 文で Claude の文脈へ差し込む。止めない。
#
# ntn を `pjp notion-profile ntn …`・`pjp notion-profile exec -- …` で包むと、このマシンに Notion の API キー (PJP_NOTION_TOKEN_<名前>) が
# あれば API キー、無ければ ntn login で動く。素の ntn は ntn login だけを見るので、API キーのあるマシンでも「ntn login していない」で
# 落ち、ユーザーに要らない ntn login を頼むことになる。決まりの正本は skill pjp-notion-profile (private な agent-skills-private のもの) の側で、
# ここはその瞬間を知らせるだけ (lang-nudge.sh と同じ考え)。
#
# ## 知らせる場面
#
#   打つ前 (PreToolUse)       コマンドの語として素の ntn がある (下の「コマンドの読み方」)。`ntn whoami` (ntn login で入った workspace を
#                            見るためのもので、skill が素で打つとしている)・`ntn --version` などの版と help・引数の無い `ntn` は数えない。
#                            「素の ntn を打とうとしている。… `pjp notion-profile ntn …` か `pjp notion-profile exec -- …` で打つ」
#   打った後 (PostToolUse・    tool の出力 (stdout・stderr。0 以外で終わった Bash は PostToolUseFailure の error) に ntn の認証の失敗
#   PostToolUseFailure)      (`Failed to create keychain entry`・`No auth token (found) for the current workspace`) がある。コマンドは問わない
#                            (中で ntn を呼ぶ道具が落ちたときも拾う)。「ユーザーに ntn login を頼む前に、… を読む」
#
# 同じ会話では、打つ前と打った後の文をそれぞれ 1 回だけ出す。一度読めば足り、Bash のたびに同じ文が文脈に積もるのを避ける。出したら
# ${XDG_STATE_HOME:-~/.local/state}/pjp-ntn-auth-nudge/<pre|post>-<session_id> を置き、あれば黙る (video-offer-nudge.sh の「このセッション
# では作らない」の印と同じ置き場の形)。7 日より古い印は、印を置くときに消す。session_id が無い・パスに使えない形なら、毎回出す。
#
# ## 黙る場面
#
#   - 名指しする skill を Claude が呼べないマシン: ${CLAUDE_CONFIG_DIR:-~/.claude}/skills/pjp-notion-profile/SKILL.md が無い
#     (agent-skills-private を取れない)・user の settings.json の skillOverrides で off か user-invocable-only にした
#   - 包んだ ntn (`pjp notion-profile ntn …`・`pjp notion-profile exec -- ntn …`。どちらも頭の語が pjp)・コマンドに書いただけの ntn
#     (commit の message・echo の引数・heredoc の本文)・`command -v ntn`・同じ会話で出し済み
#   - Bash でない tool・知らせる event でない・想定外の入力・32 KB を超える入力。tool の流れを止めないよう、何があっても exit 0 で終える
#
# ## コマンドの読み方
#
# lang-nudge.sh と同じ近似 (jq の式もそこから写した)。heredoc の本文を外し、'…'・"…" を中身ごと外し、\ の行の継ぎをつなぎ、
# ; & | 改行 ( ) で単純コマンドに分ける。単純コマンドの頭の代入 (VAR=値) と包み (env・sudo・time・nohup・command・exec・nice・
# timeout <時間>・nix develop … -c・mise exec … --) を外した語の頭が ntn (パスの付いた …/ntn も) なら素の ntn。lang-nudge.sh の読み方に
# 足したのは、`command -v`・`command -V` (ある所を引くだけで、起こさない) を当たりにしないことだけ。引用符の中にだけある ntn
# (bash -c '…') は読み落とす。読み違えても、余分な 1 文か、1 文が出ないだけ。
#
# ## 登録
#
# scripts/bootstrap-claude-hook.sh が settings.json の hooks の PreToolUse・PostToolUse・PostToolUseFailure に 1 件ずつ (matcher Bash) 足す。
# 0 以外で終わった Bash は PostToolUseFailure にだけ来るので、Post は 2 つとも登録する (ssh-agent-notice.sh と同じ)。
#
# Codex CLI (PreToolUse・PostToolUse。nix/files/codex/hooks/codex-nudge-adapter.sh) と Antigravity (PostToolUse と PreInvocation。
# nix/files/agy/hooks/agy-nudge-adapter.sh) でも、アダプタが入力を直してこの script を流す。そのとき CLAUDE_CONFIG_DIR はそのエージェントの
# 設定の dir (skill の有る無しをそこで見る) になり、環境変数 PJP_HOOK_AGENT (codex・agy) が付いて、文から Skill tool の言い方を外す。
#
# Windows の Claude Code では、同じふるまい (と文) を Rust に写した win/runner/src/hooks/ntn_auth_nudge.rs が動く (Git Bash に jq が無いため)。
# ここ (コマンドの読み方の jq の式も) を直したら、そちらも同じに直す (win-runner の CI が、同じ入力でこの script と突き合わせ、この script の
# 試験 nix/tests/ntn-auth-nudge.test.sh を Rust の口にも流す)。

set -u -o pipefail

# 黙って抜ける場合も、先に stdin を読み切る (書き手の Claude Code を待たせない)
input=$(cat) || exit 0

# 当たる語を含まない入力は読まない (この hook は Bash のたびに走る)
case ${input} in
  *ntn* | *'keychain entry'* | *'No auth token'*) ;;
  *) exit 0 ;;
esac
# 長い入力は読まない (jq の gsub は長いコマンドで二乗の時間がかかる)
((${#input} <= 32768)) || exit 0
command -v jq &>/dev/null || exit 0

config="${CLAUDE_CONFIG_DIR:-${HOME}/.claude}"
skill=pjp-notion-profile
[[ -f ${config}/skills/${skill}/SKILL.md ]] || exit 0

# 知らせるものを 1 語で出す (pre・post)。上の「知らせる場面」と「コマンドの読み方」
read -r -d '' parse <<'JQ' || true
# heredoc の本文 (<<EOF・<<'EOF'・<<"EOF"・<<-EOF の次の行から、終わりの印の行まで) を外す。<<< は heredoc と読まない
def strip_heredocs:
  reduce (split("\n")[]) as $line ({out: [], end: null, tabs: false};
    if .end != null then
      if (if .tabs then ($line | sub("^\t+"; "")) else $line end) == .end then .end = null else . end
    else
      .out += [$line]
      | (first($line | match("(?:^|[^<])<<(-?)[ \t]*(['\"]?)([^ \t;&|<>()'\"]+)\\2")) // null) as $m
      | if $m == null then . else .end = $m.captures[2].string | .tabs = ($m.captures[0].string == "-") end
    end)
  | .out | join("\n");
# '…'・"…" を中身ごと 1 語 (Q) にする
def strip_quotes: gsub("'[^']*'|\"(?:[^\"\\\\]|\\\\[\\s\\S])*\""; "Q");
def simple_commands: gsub("\\\\\n"; " ") | [splits("[;&|\n()]")];
def drop_flags: if length > 0 and (.[0] | startswith("-")) then .[1:] | drop_flags else . end;
# 頭の代入と包み (nix develop … -c <コマンド>・mise exec … -- <コマンド> も) を外す。command -v・-V は起こさないので空にする
def after($marks): (first(range(length) as $i | select(.[$i] | IN($marks[])) | $i) // null) as $i
  | if $i == null then [] else .[$i + 1:] end;
def lead:
  if length == 0 then .
  elif (.[0] | test("^[A-Za-z_][A-Za-z0-9_]*=")) then .[1:] | lead
  elif .[0] == "command" and ((.[1] // "") | test("^-[A-Za-z]*[vV]")) then []
  elif (.[0] | IN("env", "sudo", "doas", "time", "nohup", "command", "exec", "nice")) then .[1:] | drop_flags | lead
  elif .[0] == "timeout" then .[1:] | drop_flags | .[1:] | lead
  elif .[0] == "nix" and (.[1] | IN("develop", "shell")) then after(["-c", "--command"]) | lead
  elif .[0] == "mise" and (.[1] | IN("exec", "x")) then after(["--"]) | lead
  else . end;
# 素の ntn か (whoami・版・help・引数なしは数えない)
def bare_ntn:
  (.[0] | sub(".*/"; "")) == "ntn"
  and ((.[1] // "") | IN("", "whoami", "--version", "-V", "version", "--help", "-h", "help") | not);
def auth_failure: test("Failed to create keychain entry|No auth token (found )?for the current workspace");
if (.tool_name == "Bash") | not then empty
elif .hook_event_name == "PreToolUse" and (.tool_input.command | type) == "string" then
  if any(.tool_input.command | strip_heredocs | strip_quotes | simple_commands[]
      | [splits("[ \t]+") | select(length > 0)] | lead | select(length > 0); bare_ntn)
  then "pre" else empty end
elif .hook_event_name | IN("PostToolUse", "PostToolUseFailure") then
  # 出力。PostToolUse は tool_response の stdout・stderr (文字列のときはそのまま)、PostToolUseFailure は error に入る
  if [(.tool_response | objects | .stdout, .stderr), (.tool_response | strings), .error] | map(strings) | join("\n") | auth_failure
  then "post" else empty end
else empty end
JQ
# コマンドは入力の JSON から読む (--arg で渡すと、128 KB を超える 1 つの引数で exec が落ちる)
kind=$(jq -r "${parse}" <<<"${input}" 2>/dev/null) || exit 0
[[ ${kind} == pre || ${kind} == post ]] || exit 0

# Claude がその skill を呼べるか (上の「黙る場面」)。settings.json は当たったときだけ読む
if [[ -f ${config}/settings.json ]] \
  && jq -e --arg s "${skill}" '.skillOverrides | objects | .[$s] | IN("off", "user-invocable-only")' "${config}/settings.json" &>/dev/null; then
  exit 0
fi

# 同じ会話で出し済みなら黙る。session_id は Claude Code の UUID だが、パスに使うので形を確かめる
session_id=$(jq -r '.session_id | strings' <<<"${input}" 2>/dev/null) || session_id=""
marks="${XDG_STATE_HOME:-${HOME}/.local/state}/pjp-ntn-auth-nudge"
mark=""
if [[ ${session_id} =~ ^[A-Za-z0-9_-]+$ ]]; then
  mark="${marks}/${kind}-${session_id}"
  [[ -e ${mark} ]] && exit 0
fi

section="「ntn login を頼む前に」"
# skill の読み方。Codex・agy (アダプタが PJP_HOOK_AGENT を付ける) には Skill tool が無いので、skill を読む、とだけ書く
case ${PJP_HOOK_AGENT:-claude} in
  codex | agy) read_skill="skill \`${skill}\` の節${section}を読" ;;
  *) read_skill="Skill tool で \`${skill}\` を名前を指して呼び、節${section}を読" ;;
esac
case ${kind} in
  pre)
    event=PreToolUse
    msg="[Notion の認証] 素の \`ntn\` を打とうとしている。${read_skill}んでから、\`pjp notion-profile ntn …\` か \`pjp notion-profile exec -- …\` で打つ (このマシンに Notion の API キー (\`PJP_NOTION_TOKEN_<名前>\`) があれば、ntn login は要らない)。"
    ;;
  post)
    event=$(jq -r '.hook_event_name' <<<"${input}" 2>/dev/null) || exit 0
    msg="[Notion の認証] 出力に ntn の認証の失敗 (ntn login が使えない) がある (中で ntn を呼ぶ道具が落ちたときも)。ユーザーに ntn login を頼む前に、${read_skill}む (このマシンに Notion の API キーがあれば、\`pjp notion-profile ntn …\`・\`pjp notion-profile exec -- <道具>\` で通る)。"
    ;;
esac

jq -cn --arg ev "${event}" --arg msg "${msg}" '{hookSpecificOutput: {hookEventName: $ev, additionalContext: $msg}}' || exit 0

# 出した印を置く (置けなくても知らせは出した)。古い印は置くときに消す
if [[ -n ${mark} ]] && mkdir -p "${marks}" 2>/dev/null; then
  : >"${mark}" 2>/dev/null || true
  find "${marks}" -maxdepth 1 -type f -mtime +7 -delete 2>/dev/null || true
fi
exit 0
