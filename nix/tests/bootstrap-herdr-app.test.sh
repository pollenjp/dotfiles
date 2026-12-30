#!/usr/bin/env bash
# shellcheck shell=bash
#
# nix/scripts/bootstrap-herdr-app.sh の振る舞いを、使い捨ての dotfiles (script を写した先に置く見本の win/herdr-app)・HOME・herdr-app の
# home と、偽の herdr-app (do layout.clone だけを真似る) で確かめる。
#
#   bash nix/tests/bootstrap-herdr-app.test.sh [<script のパス>]
#
# flake の checks (bootstrap-herdr-app-test) が Nix のサンドボックスで流す。使うのは bash・jq・coreutils・findutils・sed・grep だけ。
# Windows の runner の同じ 3 手順との突き合わせ (本物の win/herdr-app の中身で) は、win-runner の CI (Linux) の試験がする。
#
# ## 確かめること
#
#   - 流すか: ~/.local/state/dotfiles/herdr-app.json が無ければ何もせず 0。mods・hub が両方 false なら何もせず 0。形が違えば警告して 0。
#     知らない引数は 2
#   - mod: mods/ の下の mod (pjp-spaces を除く) のファイルを、herdr-app の home の mods/<名前>/ の同じパスへ置き (mod.json を先に)、記録に
#     置き先のパスと sha256 を書く。名前が . で始まるものと gpui-kit.d.ts・jsconfig.json は配らず、置き先のものにも触らない。2 回目は
#     全部「同じ」。repo を直したファイルは上書きし、このマシンで直したファイルは警告して残し (--force で上書き)、同じ中身なら記録だけ
#     作る。repo から消えたファイルは中身が記録どおりなら消し、変わっていれば残して警告する。置き先の mod のフォルダがリンクなら触らない。
#     --dry-run は何も書かない
#   - ハブ: pjp-spaces を置き、表示が main なら herdr-app do layout.clone を 1 回打って layouts/pjp-main.json を作る。sheet-side の spaces の
#     部分は pjp-spaces にして props.part を外し、sidebar-lists は stack (active は convo・header は pjp-sidebar-tabs) にして、一番左に spaces の
#     大きさを写した ConvTree (pjp-convo-tree) と MQ (pjp-mq-sidebar) を足し、sidebar-lists 直下に要判断トレイ (sidebar-attention・pjp-attention-tray・初期 hidden: true) を足し、work-bottom (無ければ work 末尾に 0px) へ履歴ナビゲーション (nav-history・pjp-nav-history) を足す。clone が書いた cloned_from は残し、数の書き方 (90.0) が違っても同じ形とみる。2 回目は
#     clone を打たず同じ形。main が変わったら変わった node を出して書き直し、手で直したら警告して残す (--force で上書き)。前に作って今は
#     無ければ、mod も layout も置き直さない。表示が main でなければ作らない。clone が落ちたら警告。0.1.18 までの main (mod spaces) は名前
#     だけ替え、work-bottom が無いので work 末尾に 0px で nav-history を足す。タブの mod が無ければ column のまま、ConvTree・MQ・要判断トレイ・履歴ナビゲーションの mod の place が none でなければ足さずに警告する。同梱の main が
#     無ければ mod も置かない。--dry-run は clone を打たない
#   - キー: repo のキーを section の末尾に repo の順で足し、無い section は末尾に作り、ほかのキー・section の順と制御文字の値を残す。
#     keys.defaults.json の既定の値は書き換える。書く前の中身を控えに写し、記録 ({"version":1,"files":{…}}) を書く。2 回目は書かない。
#     このマシンで書き換えたキーは警告して残し、記録は前の値のまま (--force で上書き)。repo から消したキーは、記録どおりなら外し (空の
#     section も外す)、keys.defaults.json に値があればその値に戻す。keys.json が無ければ作らず、壊れていれば書かない。控えはいちばん古い
#     ものと新しい方から 10 個。CRLF の keys.json は CRLF のまま。書かなかった実行で keys.error があれば警告する
#   - 警告は DOTFILES_SETUP_WARNINGS のファイルにも残る (setup の警告のまとめ)

set -u -o pipefail

here=$(
  cd -- "$(dirname "$0")" &>/dev/null || exit
  pwd -P
)
script=${1:-${here}/../scripts/bootstrap-herdr-app.sh}
work=$(mktemp -d "${TMPDIR:-/tmp}/bootstrap-herdr-app-test.XXXXXX")
trap 'rm -rf "${work}"' EXIT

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

# ---- 見本の dotfiles (script を写した先の win/herdr-app) ------------------------------------------------------------------------------

repo="${work}/repo"
src="${repo}/win/herdr-app"
mkdir -p "${repo}/nix/scripts" "${src}/mods"
cp "${script}" "${repo}/nix/scripts/bootstrap-herdr-app.sh"
sut="${repo}/nix/scripts/bootstrap-herdr-app.sh"

put() { # $1 のパスに $2 を書く (親を作る)
  mkdir -p "$(dirname "$1")"
  printf '%s' "$2" >"$1"
}

put "${src}/mods/alpha/mod.json" '{"place":"none"}'
put "${src}/mods/alpha/main.js" $'// alpha v1\n'
put "${src}/mods/alpha/lib/util.js" $'// util v1\n'
put "${src}/mods/alpha/.editorconfig" $'root = true\n'
put "${src}/mods/alpha/gpui-kit.d.ts" $'// repo に紛れた写し\n'
put "${src}/mods/alpha/jsconfig.json" '{}'
put "${src}/mods/pjp-sidebar-tabs/mod.json" '{"place":"none"}'
put "${src}/mods/pjp-sidebar-tabs/main.js" $'// tabs\n'
put "${src}/mods/pjp-convo-tree/mod.json" '{"place":"none"}'
put "${src}/mods/pjp-convo-tree/main.js" $'// tree\n'
put "${src}/mods/pjp-mq-sidebar/mod.json" '{"place":"none"}'
put "${src}/mods/pjp-mq-sidebar/main.js" $'// mq\n'
put "${src}/mods/pjp-attention-tray/mod.json" '{"place":"none"}'
put "${src}/mods/pjp-attention-tray/main.js" $'// attention\n'
put "${src}/mods/pjp-nav-history/mod.json" '{"place":"none"}'
put "${src}/mods/pjp-nav-history/main.js" $'// nav-history\n'
put "${src}/mods/pjp-spaces/mod.json" '{"place":"none"}'
put "${src}/mods/pjp-spaces/main.js" $'// spaces v1\n'
put "${src}/mods/pjp-spaces/marks.js" $'// marks\n'

put "${src}/keys.json" '{
  "global": {
    "ctrl-k": "mod.open:pjp-prefix",
    "ctrl-pageup": "space.prev"
  },
  "layout:pjp-main": {
    "ctrl-alt-left": "pjp-sidebar-tabs.prev"
  },
  "mod:pjp-prefix": {
    "ctrl-k": "pjp-prefix.literal"
  }
}
'
put "${src}/keys.defaults.json" '{
  "global": {
    "ctrl-pageup": "tab.prev"
  }
}
'
keys_v1=$(cat "${src}/keys.json")

# herdr-app が書く既定の keys.json の一部 (section と順・制御文字の値を残すかを見る)
default_keys='{
  "global": {
    "alt-1": "space.select:1",
    "ctrl-pageup": "tab.prev",
    "ctrl-shift-t": "tab.new"
  },
  "terminal": {
    "ctrl-backspace": "send:\u0017",
    "ctrl-shift-c": "terminal.copy"
  }
}
'

# herdr-app 0.1.19 からの同梱の main の形 (sidebar を sheet-side が part ごとに描く)
main_v1='{
  "id": "root",
  "type": "row",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "children": [
        {"id": "sidebar-top", "type": "block", "content": {"mod": "sheet-side", "props": {"part": "top"}}},
        {
          "id": "sidebar-lists",
          "type": "column",
          "divider": {"width": 1, "color": "border"},
          "children": [
            {"id": "spaces", "type": "block", "size": {"weight": 1}, "min": 90, "content": {"mod": "sheet-side", "props": {"part": "spaces"}}},
            {"id": "agents", "type": "block", "size": {"weight": 1}, "min": 90, "content": {"mod": "sheet-side", "props": {"part": "agents"}}}
          ]
        },
        {"id": "sidebar-footer", "type": "block", "content": {"mod": "sheet-side", "props": {"part": "foot"}}}
      ]
    },
    {
      "id": "work",
      "type": "column",
      "children": [
        {"id": "main", "type": "block", "veil": 0.15, "content": {"tab": "active"}},
        {"id": "work-bottom", "type": "row", "size": {"px": 8}, "children": []}
      ]
    }
  ]
}
'

# herdr-app 0.1.18 までの同梱の main の形 (sidebar の Spaces は mod spaces、work-bottom 無しで work のみ)
main_old='{
  "id": "root",
  "type": "row",
  "children": [
    {
      "id": "sidebar",
      "type": "column",
      "children": [
        {
          "id": "sidebar-lists",
          "type": "column",
          "children": [
            {"id": "spaces", "type": "block", "size": {"weight": 1}, "content": {"mod": "spaces", "props": {"compact": true}}},
            {"id": "agents", "type": "block", "size": {"weight": 1}, "content": {"mod": "agents"}}
          ]
        }
      ]
    },
    {
      "id": "work",
      "type": "column",
      "children": [
        {"id": "main", "type": "block", "content": {"tab": "active"}},
        {"id": "status", "type": "block", "size": {"px": 28}, "content": {"mod": "workspace-status"}}
      ]
    }
  ]
}
'

# 偽の herdr-app: do layout.clone だけを真似る (main を写して cloned_from を足し、数を herdr-app のように小数で書き、表示を替える)。
# FAKE_CLONE_FAIL=1 なら落ちる。打たれた引数を FAKE_LOG に残す。shebang は $BASH から作る (サンドボックスに /usr/bin/env が無い)
fake_bin="${work}/bin"
mkdir -p "${fake_bin}"
cat >"${fake_bin}/herdr-app" <<EOF
#!${BASH}
printf '%s\n' "\$*" >>"\${FAKE_LOG}"
if [[ \${FAKE_CLONE_FAIL-} == 1 ]]; then
  echo "error: no window" >&2
  exit 2
fi
if [[ \$1 == do && \$2 == layout.clone ]]; then
  h=\${HERDR_APP_HOME}
  jq '. + {cloned_from: {name: "main", version: "0.1.20"}}' "\${h}/layouts/main.json" | sed 's/"min": 90\$/"min": 90.0/' >"\${h}/layouts/pjp-main.json"
  echo '{"layout":"pjp-main"}' >"\${h}/shared.json"
  echo '{"ok": true}'
  exit 0
fi
exit 3
EOF
chmod +x "${fake_bin}/herdr-app"

# ---- 流し方 ---------------------------------------------------------------------------------------------------------------------------

# 1 つの場面の HOME と herdr-app の home を作る。$1: 名前、$2: herdr-app.json の中身 (空なら置かない)
new_case() {
  case_dir="${work}/case-$1"
  home="${case_dir}/home"
  app="${case_dir}/app"
  state="${home}/.local/state/dotfiles"
  mkdir -p "${state}" "${app}"
  if [[ -n $2 ]]; then
    printf '%s\n' "$2" >"${state}/herdr-app.json"
  fi
  warnings="${case_dir}/warnings.txt"
  : >"${warnings}"
  fake_log="${case_dir}/fake.log"
  : >"${fake_log}"
}

# script を流す。出力は out・err、終了コードは rc に入れる
run() {
  local o="${case_dir}/out.txt" e="${case_dir}/err.txt"
  rc=0
  HOME="${home}" HERDR_APP_HOME="${app}" XDG_CONFIG_HOME='' DOTFILES_SETUP_WARNINGS="${warnings}" FAKE_LOG="${fake_log}" \
    PATH="${fake_bin}:${PATH}" bash "${sut}" "$@" >"${o}" 2>"${e}" </dev/null || rc=$?
  out=$(cat "${o}")
  err=$(cat "${e}")
}

# ファイル $1 の sha256
sha() {
  local s
  s=$(sha256sum -- "$1")
  printf '%s\n' "${s%% *}"
}

both_on='{"hub":true,"mods":true,"version":1}'
mods_on='{"hub":false,"mods":true,"version":1}'

# ---- 流すか -------------------------------------------------------------------------------------------------------------------------

new_case gate-missing ""
run
if [[ ${rc} == 0 && ${out} == *"が無いので、何もしません"* && -z $(ls -A "${app}") ]]; then
  ok "herdr-app.json が無ければ何もせず 0"
else
  ng "herdr-app.json が無い" "rc=${rc} out=${out} app=$(ls -A "${app}")"
fi

new_case gate-off '{"hub":false,"mods":false,"version":1}'
run
if [[ ${rc} == 0 && ${out} == *"配りません"* && -z $(ls -A "${app}") ]]; then
  ok "mods・hub が両方 false なら何もせず 0"
else
  ng "mods・hub が false" "rc=${rc} out=${out}"
fi

new_case gate-broken '{"version":2}'
run
if [[ ${rc} == 0 && -z $(ls -A "${app}") ]] && grep -q 'の形が違います' "${warnings}"; then
  ok "herdr-app.json の形が違えば警告して 0 (警告はまとめのファイルにも残る)"
else
  ng "herdr-app.json の形" "rc=${rc} warnings=$(cat "${warnings}")"
fi

new_case gate-arg "${both_on}"
run --nope
if [[ ${rc} == 2 ]]; then
  ok "知らない引数は 2"
else
  ng "知らない引数" "rc=${rc}"
fi

# ---- mod -----------------------------------------------------------------------------------------------------------------------------

new_case mods "${mods_on}"
printf '%s' "${default_keys}" >"${app}/keys.json"
run
rec="${state}/herdr-app-mods.deployed.json"
deployed=$(cd "${app}/mods" && find . -type f | sed 's|^\./||' | sort | tr '\n' ' ')
want_deployed="alpha/lib/util.js alpha/main.js alpha/mod.json pjp-attention-tray/main.js pjp-attention-tray/mod.json pjp-convo-tree/main.js pjp-convo-tree/mod.json pjp-mq-sidebar/main.js pjp-mq-sidebar/mod.json pjp-nav-history/main.js pjp-nav-history/mod.json pjp-sidebar-tabs/main.js pjp-sidebar-tabs/mod.json "
if [[ ${rc} == 0 && ${deployed} == "${want_deployed}" ]] && cmp -s "${src}/mods/alpha/lib/util.js" "${app}/mods/alpha/lib/util.js"; then
  ok "mod のファイルを同じパスへ置く (pjp-spaces・. で始まる名前・gpui-kit.d.ts・jsconfig.json は置かない)"
else
  ng "mod を置く" "rc=${rc} deployed=${deployed} err=${err}"
fi
order=$(grep -o 'mods/alpha/[a-z./]*' <<<"${out}" | tr '\n' ' ')
if [[ ${order} == "mods/alpha/mod.json mods/alpha/lib/util.js mods/alpha/main.js " ]]; then
  ok "mod.json を先に置き、ほかは名前の順"
else
  ng "置く順" "${order}"
fi
if [[ $(jq -r --arg k "${app}/mods/alpha/main.js" '.[$k]' "${rec}") == "$(sha "${src}/mods/alpha/main.js")" ]] \
  && [[ $(jq 'length' "${rec}") == 13 ]] && [[ $(jq -S . "${rec}") == "$(cat "${rec}")" ]]; then
  ok "記録は置き先のパスと sha256 (キーの順に並べた 2 字下げ)"
else
  ng "mod の記録" "$(cat "${rec}")"
fi

# herdr-app が書くファイルには触らず、2 回目は全部同じ
printf 'generated\n' >"${app}/mods/alpha/gpui-kit.d.ts"
printf '{"user": true}\n' >"${app}/mods/alpha/jsconfig.json"
run
if [[ ${out} == *"mod: 追加 0 / 更新 0 / 削除 0 / 同じ 13 / 飛ばした 0"* && $(cat "${app}/mods/alpha/gpui-kit.d.ts") == generated && $(cat "${app}/mods/alpha/jsconfig.json") == '{"user": true}' ]]; then
  ok "2 回目は全部同じで、herdr-app が書いた gpui-kit.d.ts・jsconfig.json に触らない"
else
  ng "mod の 2 回目" "${out}"
fi

# repo を直したファイルは上書きする
put "${src}/mods/alpha/main.js" $'// alpha v2\n'
run
if [[ ${out} == *"上書きしました: mods/alpha/main.js"* && $(cat "${app}/mods/alpha/main.js") == "// alpha v2" ]]; then
  ok "repo を直したファイルは上書きする (記録どおりの中身)"
else
  ng "repo の更新" "${out}"
fi

# このマシンで直したファイルは残して警告し、--force で上書きする
printf '// edited here\n' >"${app}/mods/alpha/main.js"
put "${src}/mods/alpha/main.js" $'// alpha v3\n'
: >"${warnings}"
run
if [[ $(cat "${app}/mods/alpha/main.js") == "// edited here" && ${out} == *"飛ばした 1"* ]] && grep -q 'mods/alpha/main.js (中身が違う。このマシンで変わった' "${warnings}"; then
  ok "このマシンで直したファイルは残して警告する"
else
  ng "このマシンの直し" "out=${out} warnings=$(cat "${warnings}")"
fi
run --force
if [[ $(cat "${app}/mods/alpha/main.js") == "// alpha v3" && ${out} == *"上書きしました: mods/alpha/main.js"* ]]; then
  ok "--force で上書きする"
else
  ng "--force" "${out}"
fi

# 同じ中身で記録が無ければ記録だけ作る
rm -f "${rec}"
run
if [[ ${out} == *"mod: 追加 0 / 更新 0 / 削除 0 / 同じ 13 / 飛ばした 0"* && $(jq 'length' "${rec}") == 13 ]]; then
  ok "同じ中身で記録が無ければ、記録だけ作る (手で置いた同じ中身を引き取る)"
else
  ng "記録だけ作る" "out=${out} rec=$(cat "${rec}" 2>/dev/null)"
fi

# repo から消えたファイル: 記録どおりなら消し、変わっていれば残して警告する
rm -f "${src}/mods/alpha/lib/util.js"
run
if [[ ! -e ${app}/mods/alpha/lib/util.js && ${out} == *"消しました: mods/alpha/lib/util.js"* && $(jq --arg k "${app}/mods/alpha/lib/util.js" 'has($k)' "${rec}") == false ]]; then
  ok "repo から消えたファイルは、中身が記録どおりなら消して記録から外す"
else
  ng "消えたファイル" "${out}"
fi
printf '// edited tabs\n' >"${app}/mods/pjp-sidebar-tabs/main.js"
mv "${src}/mods/pjp-sidebar-tabs" "${work}/tabs-aside"
: >"${warnings}"
run
if [[ -e ${app}/mods/pjp-sidebar-tabs/main.js && ! -e ${app}/mods/pjp-sidebar-tabs/mod.json ]] \
  && grep -q 'mods/pjp-sidebar-tabs/main.js (repo から消えたが、このマシンで変わっているので消さない' "${warnings}" \
  && [[ $(jq --arg k "${app}/mods/pjp-sidebar-tabs/main.js" 'has($k)' "${rec}") == false ]]; then
  ok "repo から消えた mod のうち、変わったファイルは残して警告し、記録から外す"
else
  ng "消えた mod" "out=${out} warnings=$(cat "${warnings}")"
fi
mv "${work}/tabs-aside" "${src}/mods/pjp-sidebar-tabs"

# 置き先の mod のフォルダがリンクなら触らない
new_case mods-link "${mods_on}"
mkdir -p "${case_dir}/elsewhere" "${app}/mods"
ln -s "${case_dir}/elsewhere" "${app}/mods/alpha"
run
if [[ -z $(ls -A "${case_dir}/elsewhere") ]] && grep -q 'mods/alpha (置き先がリンク' "${warnings}"; then
  ok "置き先の mod のフォルダがリンクなら、その mod に触らない"
else
  ng "リンクの mod" "elsewhere=$(ls -A "${case_dir}/elsewhere") warnings=$(cat "${warnings}")"
fi

# --dry-run は何も書かない
new_case mods-dry "${mods_on}"
printf '%s' "${default_keys}" >"${app}/keys.json"
run --dry-run
if [[ ${rc} == 0 && ! -e ${app}/mods && ! -e ${state}/herdr-app-mods.deployed.json && ! -e ${state}/herdr-app-keys.applied.json ]] \
  && [[ $(cat "${app}/keys.json") == "${default_keys%$'\n'}" && ${out} == *"[dry-run] コピーする: mods/alpha/mod.json"* ]] \
  && [[ ${out} == *"[dry-run] 足す: global ctrl-k = mod.open:pjp-prefix"* ]]; then
  ok "--dry-run はすることを出すだけで、何も書かない"
else
  ng "--dry-run" "rc=${rc} out=${out}"
fi

# ---- ハブ (pjp-spaces と layout pjp-main) ---------------------------------------------------------------------------------------------

hub_case() { # $1: 名前、$2: main の中身。herdr-app を一度起こした home (main・表示が main) と、キーの既定
  new_case "$1" "${both_on}"
  mkdir -p "${app}/layouts"
  printf '%s' "$2" >"${app}/layouts/main.json"
  echo '{"layout":"main"}' >"${app}/shared.json"
  printf '%s' "${default_keys}" >"${app}/keys.json"
}

hub_case hub "${main_v1}"
run
layout="${app}/layouts/pjp-main.json"
lists=$(jq -c '.. | objects | select(.id? == "sidebar-lists")' "${layout}" 2>/dev/null)
want_lists='{"id":"sidebar-lists","type":"stack","active":"convo","header":{"content":{"mod":"pjp-sidebar-tabs","props":{"stack":"sidebar-lists"}},"height":36},"divider":{"width":1,"color":"border"},"children":[{"id":"convo","type":"block","size":{"weight":1},"min":90,"content":{"mod":"pjp-convo-tree"}},{"id":"mq","type":"block","size":{"weight":1},"min":90,"content":{"mod":"pjp-mq-sidebar"}},{"id":"spaces","type":"block","size":{"weight":1},"min":90,"content":{"mod":"pjp-spaces"}},{"id":"agents","type":"block","size":{"weight":1},"min":90,"content":{"mod":"sheet-side","props":{"part":"agents"}}}]}'
if [[ ${rc} == 0 && ${lists} == "${want_lists}" ]]; then
  ok "sidebar-lists をタブの stack にし、左から ConvTree・MQ、spaces は pjp-spaces (props.part を外す)"
else
  ng "pjp-main の sidebar-lists" "rc=${rc} lists=${lists} err=${err}"
fi
sb_ids=$(jq -c '.. | objects | select(.id? == "sidebar") | [.children[].id]' "${layout}" 2>/dev/null)
att_block=$(jq -c '.. | objects | select(.id? == "sidebar-attention")' "${layout}" 2>/dev/null)
if [[ ${sb_ids} == '["sidebar-top","sidebar-lists","sidebar-attention","sidebar-footer"]' ]] \
  && [[ ${att_block} == '{"id":"sidebar-attention","type":"block","size":{"px":68},"hidden":true,"content":{"mod":"pjp-attention-tray"}}' ]]; then
  ok "sidebar の sidebar-lists 直下 (sidebar-footer 直上) に初期 hidden: true の要判断トレイ (sidebar-attention) を置く"
else
  ng "pjp-main の sidebar-attention" "sb_ids=${sb_ids} att=${att_block}"
fi
wb_children=$(jq -c '.. | objects | select(.id? == "work-bottom") | .children' "${layout}" 2>/dev/null)
if [[ ${wb_children} == '[{"id":"nav-history","type":"block","content":{"mod":"pjp-nav-history"}}]' ]]; then
  ok "work-bottom の子に履歴ナビゲーション (nav-history) を置く"
else
  ng "pjp-main の nav-history" "wb_children=${wb_children}"
fi
if [[ $(jq -c '.cloned_from' "${layout}") == '{"name":"main","version":"0.1.20"}' ]] \
  && [[ $(jq -c '[.. | objects | select(.id? == "main") | .veil][0]' "${layout}") == 0.15 ]] \
  && [[ $(grep -c 'layout.clone' "${fake_log}") == 1 && $(jq -r .layout "${app}/shared.json") == pjp-main ]] \
  && [[ -f ${app}/mods/pjp-spaces/main.js && -f ${app}/mods/pjp-spaces/marks.js ]]; then
  ok "表示が main なら layout.clone を 1 回打ち、cloned_from と残りの形は main のまま、pjp-spaces を置く"
else
  ng "pjp-main を作る" "log=$(cat "${fake_log}") out=${out}"
fi
hub_rec="${state}/herdr-app-pjp-spaces.deployed.json"
if [[ $(jq -r --arg k "${layout}" '.[$k]' "${hub_rec}") == "$(sha "${layout}")" && $(jq 'length' "${hub_rec}") == 4 ]]; then
  ok "pjp-spaces の記録に、mod のファイルと layout の sha256 を書く"
else
  ng "pjp-spaces の記録" "$(cat "${hub_rec}")"
fi
run
if [[ ${out} == *"layout pjp-main は今の main と同じ形"* && $(grep -c 'layout.clone' "${fake_log}") == 1 ]]; then
  ok "2 回目は clone を打たず、同じ形"
else
  ng "pjp-main の 2 回目" "${out}"
fi

# main が変わったら、変わった node を出して書き直す
jq '(.. | objects | select(.id? == "agents")).min = 120' <<<"${main_v1}" >"${app}/layouts/main.json"
run
if [[ ${out} == *"上書きしました: layouts/pjp-main.json (同梱の main から作り直す。変わった node: agents)"* ]] \
  && [[ $(jq '.. | objects | select(.id? == "agents") | .min' "${layout}") == 120 && $(jq -c '.cloned_from.name' "${layout}") == '"main"' ]]; then
  ok "main が変わったら、変わった node を出して書き直す (cloned_from は残す)"
else
  ng "main の変化" "${out}"
fi

# 手で直した pjp-main は警告して残し、--force で上書きする
jq '.title = "mine"' "${layout}" >"${case_dir}/edited.json" && cp "${case_dir}/edited.json" "${layout}"
: >"${warnings}"
run
if [[ $(jq -r '.title' "${layout}") == mine ]] && grep -q 'layouts/pjp-main.json の中身が違う (このマシンで変わった)' "${warnings}"; then
  ok "手で直した pjp-main は警告して残す"
else
  ng "手で直した pjp-main" "warnings=$(cat "${warnings}")"
fi
run --force
if [[ $(jq -r '.title // "none"' "${layout}") == none && ${out} == *"--force で上書き"* ]]; then
  ok "--force で main から作り直す"
else
  ng "pjp-main の --force" "${out}"
fi

# 前に作って今は無い pjp-main は作り直さず、mod も置き直さない
rm -f "${layout}" "${app}/mods/pjp-spaces/marks.js"
run
if [[ ! -e ${layout} && ! -e ${app}/mods/pjp-spaces/marks.js && ${out} == *"前に作ったが、今は無い"* && $(grep -c 'layout.clone' "${fake_log}") == 1 ]]; then
  ok "前に作って今は無い pjp-main は作り直さず、mod も置き直さない"
else
  ng "外した pjp-main" "${out}"
fi

# 表示が main でなければ作らない
hub_case hub-shown "${main_v1}"
echo '{"layout":"terminals"}' >"${app}/shared.json"
run
if [[ ! -e ${app}/layouts/pjp-main.json && ! -s ${fake_log} && ${out} == *"表示している layout が terminals (main でない)"* ]]; then
  ok "表示が main でなければ pjp-main を作らない"
else
  ng "表示が main でない" "${out}"
fi

# clone が落ちたら警告する
hub_case hub-fail "${main_v1}"
FAKE_CLONE_FAIL=1 run
if [[ ! -e ${app}/layouts/pjp-main.json ]] && grep -q 'herdr-app do layout.clone が落ちた (終了コード 2' "${warnings}"; then
  ok "layout.clone が落ちたら警告し、pjp-main は無いまま"
else
  ng "clone が落ちる" "warnings=$(cat "${warnings}")"
fi

# 0.1.18 までの main は mod の名前だけを替え、work-bottom 無しのため work 末尾へ 0px で nav-history をフォールバック挿入する
hub_case hub-old "${main_old}"
run
spaces_block=$(jq -c '.. | objects | select(.id? == "spaces")' "${app}/layouts/pjp-main.json" 2>/dev/null)
nav_old=$(jq -c '.. | objects | select(.id? == "nav-history")' "${app}/layouts/pjp-main.json" 2>/dev/null)
if [[ ${spaces_block} == '{"id":"spaces","type":"block","size":{"weight":1},"content":{"mod":"pjp-spaces","props":{"compact":true}}}' ]] \
  && [[ ${nav_old} == '{"id":"nav-history","type":"block","size":{"px":0},"content":{"mod":"pjp-nav-history"}}' ]]; then
  ok "0.1.18 までの main (mod spaces) は名前だけを pjp-spaces に替え、work 末尾に 0px で nav-history をフォールバック挿入する"
else
  ng "0.1.18 の main" "spaces=${spaces_block} nav=${nav_old} err=${err}"
fi

# タブの mod が無ければ column のまま、ConvTree・MQ の place が none でなければ足さない
hub_case hub-notabs "${main_v1}"
printf '%s\n' '{"hub":true,"mods":false,"version":1}' >"${state}/herdr-app.json"
run
if [[ $(jq -r '.. | objects | select(.id? == "sidebar-lists") | .type' "${app}/layouts/pjp-main.json") == column ]] \
  && grep -q 'sidebar-lists をタブにしない (pjp-sidebar-tabs が herdr-app の home に無い' "${warnings}"; then
  ok "タブの mod が無ければ sidebar-lists は column のまま警告する"
else
  ng "タブの mod が無い" "warnings=$(cat "${warnings}")"
fi
hub_case hub-notree "${main_v1}"
mkdir -p "${app}/mods/pjp-convo-tree"
printf '// tree\n' >"${app}/mods/pjp-convo-tree/main.js"
printf '{"place":"left"}' >"${app}/mods/pjp-convo-tree/mod.json"
cp "${src}/mods/pjp-convo-tree/mod.json" "${case_dir}/tree-mod.json"
printf '{"place":"left"}' >"${src}/mods/pjp-convo-tree/mod.json"
run
cp "${case_dir}/tree-mod.json" "${src}/mods/pjp-convo-tree/mod.json"
if [[ $(jq -c '[.. | objects | select(.id? == "sidebar-lists") | .active, ([.children[].id] | join(","))]' "${app}/layouts/pjp-main.json") == '["spaces","mq,spaces,agents"]' ]] \
  && grep -q 'sidebar-lists に ConvTree のタブを足さない (置いた pjp-convo-tree の mod.json の place が none でない (left)' "${warnings}"; then
  ok "ConvTree の mod の place が none でなければ、active は spaces にして ConvTree を足さずに警告する"
else
  ng "ConvTree の place" "warnings=$(cat "${warnings}")"
fi
hub_case hub-nomq "${main_v1}"
cp "${src}/mods/pjp-mq-sidebar/mod.json" "${case_dir}/mq-mod.json"
printf '{"place":"left"}' >"${src}/mods/pjp-mq-sidebar/mod.json"
run
cp "${case_dir}/mq-mod.json" "${src}/mods/pjp-mq-sidebar/mod.json"
if [[ $(jq -c '[.. | objects | select(.id? == "sidebar-lists") | .active, ([.children[].id] | join(","))]' "${app}/layouts/pjp-main.json") == '["convo","convo,spaces,agents"]' ]] \
  && grep -q 'sidebar-lists に MQ のタブを足さない (置いた pjp-mq-sidebar の mod.json の place が none でない (left)' "${warnings}"; then
  ok "MQ の mod の place が none でなければ、MQ を足さずに警告する"
else
  ng "MQ の place" "warnings=$(cat "${warnings}")"
fi
hub_case hub-noatt "${main_v1}"
cp "${src}/mods/pjp-attention-tray/mod.json" "${case_dir}/att-mod.json"
printf '{"place":"left"}' >"${src}/mods/pjp-attention-tray/mod.json"
run
cp "${case_dir}/att-mod.json" "${src}/mods/pjp-attention-tray/mod.json"
if [[ $(jq -c '.. | objects | select(.id? == "sidebar") | [.children[].id]' "${app}/layouts/pjp-main.json") == '["sidebar-top","sidebar-lists","sidebar-footer"]' ]] \
  && grep -q 'sidebar に要判断トレイ (sidebar-attention) を足さない (置いた pjp-attention-tray の mod.json の place が none でない (left)' "${warnings}"; then
  ok "要判断トレイの mod の place が none でなければ、sidebar-attention を足さずに警告する"
else
  ng "要判断トレイの place" "warnings=$(cat "${warnings}")"
fi
hub_case hub-nonav "${main_v1}"
cp "${src}/mods/pjp-nav-history/mod.json" "${case_dir}/nav-mod.json"
printf '{"place":"left"}' >"${src}/mods/pjp-nav-history/mod.json"
run
cp "${case_dir}/nav-mod.json" "${src}/mods/pjp-nav-history/mod.json"
if [[ $(jq -c '.. | objects | select(.id? == "work-bottom") | .children' "${app}/layouts/pjp-main.json") == '[]' ]] \
  && grep -q 'work-bottom に履歴ナビゲーション (nav-history) を足さない (置いた pjp-nav-history の mod.json の place が none でない (left)' "${warnings}"; then
  ok "履歴ナビゲーションの mod の place が none でなければ、nav-history を足さずに警告する"
else
  ng "履歴ナビゲーションの place" "warnings=$(cat "${warnings}")"
fi

# 同梱の main が無ければ mod も置かない。--dry-run は clone を打たない
hub_case hub-nomain "${main_v1}"
rm -f "${app}/layouts/main.json"
run
if [[ ! -e ${app}/mods/pjp-spaces ]] && grep -q '同梱の layout main が無い' "${warnings}"; then
  ok "同梱の main が無ければ (herdr-app をまだ起こしていない) pjp-spaces も置かない"
else
  ng "main が無い" "warnings=$(cat "${warnings}")"
fi
hub_case hub-dry "${main_v1}"
run --dry-run
if [[ ! -e ${app}/layouts/pjp-main.json && ! -e ${app}/mods && ! -s ${fake_log} && ${out} == *"[dry-run] 作る: layouts/pjp-main.json"* ]]; then
  ok "--dry-run は layout.clone を打たず、何も書かない"
else
  ng "ハブの --dry-run" "${out}"
fi

# ---- キー ----------------------------------------------------------------------------------------------------------------------------

new_case keys "${mods_on}"
printf '%s' "${default_keys}" >"${app}/keys.json"
run
keys_rec="${state}/herdr-app-keys.applied.json"
backup_dir="${state}/herdr-app-keys/backup"
order=$(jq -c '[to_entries[] | [.key, (.value | keys_unsorted)]]' "${app}/keys.json")
want_order='[["global",["alt-1","ctrl-pageup","ctrl-shift-t","ctrl-k"]],["terminal",["ctrl-backspace","ctrl-shift-c"]],["layout:pjp-main",["ctrl-alt-left"]],["mod:pjp-prefix",["ctrl-k"]]]'
if [[ ${rc} == 0 && ${order} == "${want_order}" && $(jq -r '.global["ctrl-pageup"]' "${app}/keys.json") == space.prev ]] \
  && grep -qF '"ctrl-backspace": "send:\u0017"' "${app}/keys.json"; then
  ok "キーを section の末尾に足し、無い section は末尾に作り、ほかのキー・順・制御文字の値を残し、keys.defaults.json の既定の値を書き換える"
else
  ng "キーを足す" "rc=${rc} order=${order} err=${err}"
fi
want_rec='{"global":{"ctrl-k":"mod.open:pjp-prefix","ctrl-pageup":"space.prev"},"layout:pjp-main":{"ctrl-alt-left":"pjp-sidebar-tabs.prev"},"mod:pjp-prefix":{"ctrl-k":"pjp-prefix.literal"}}'
if [[ ${out} == *"書き換えました: global ctrl-pageup = space.prev (前は herdr-app の既定 tab.prev)"* ]] \
  && [[ $(jq -c --arg p "${app}/keys.json" '.files[$p]' "${keys_rec}") == "${want_rec}" ]] \
  && [[ $(jq .version "${keys_rec}") == 1 && $(find "${backup_dir}" -type f | wc -l) == 1 ]] \
  && cmp -s <(printf '%s' "${default_keys}") "$(find "${backup_dir}" -type f)"; then
  ok "書いたキーを記録し、書く前の中身を控えに写す"
else
  ng "キーの記録と控え" "out=${out} rec=$(cat "${keys_rec}" 2>/dev/null)"
fi
before=$(cat "${app}/keys.json")
run
if [[ $(cat "${app}/keys.json") == "${before}" && $(find "${backup_dir}" -type f | wc -l) == 1 && ${out} == *"キー: 追加 0 / 更新 0 / 削除 0 / 同じ 4 / 飛ばした 0"* ]]; then
  ok "2 回目は書かず、控えも増やさない"
else
  ng "キーの 2 回目" "${out}"
fi

# このマシンで書き換えたキーは残して警告し、記録は前の値のまま。--force で上書きする
jq '.global["ctrl-k"] = "app.palette"' "${app}/keys.json" >"${case_dir}/k.json" && cp "${case_dir}/k.json" "${app}/keys.json"
: >"${warnings}"
run
if [[ $(jq -r '.global["ctrl-k"]' "${app}/keys.json") == app.palette ]] \
  && [[ $(jq -r --arg p "${app}/keys.json" '.files[$p].global["ctrl-k"]' "${keys_rec}") == mod.open:pjp-prefix ]] \
  && grep -q 'global ctrl-k (keys.json は app.palette、dotfiles は mod.open:pjp-prefix。herdr-app の側で書き換えた' "${warnings}"; then
  ok "このマシンで書き換えたキーは残して警告し、記録は前の値のまま"
else
  ng "書き換えたキー" "warnings=$(cat "${warnings}")"
fi
run --force
if [[ $(jq -r '.global["ctrl-k"]' "${app}/keys.json") == mod.open:pjp-prefix && ${out} == *"上書きしました (--force): global ctrl-k = mod.open:pjp-prefix (前は app.palette)"* ]]; then
  ok "--force で dotfiles の値に上書きする"
else
  ng "キーの --force" "${out}"
fi

# repo から消したキー: 記録どおりなら外し (空の section も外す)、keys.defaults.json に値があればその値に戻す
jq 'del(.["mod:pjp-prefix"]) | del(.global["ctrl-pageup"])' <<<"${keys_v1}" >"${src}/keys.json"
run
if [[ $(jq 'has("mod:pjp-prefix")' "${app}/keys.json") == false && $(jq -r '.global["ctrl-pageup"]' "${app}/keys.json") == tab.prev ]] \
  && [[ ${out} == *"外しました: mod:pjp-prefix ctrl-k = pjp-prefix.literal (repo から消えた)"* ]] \
  && [[ ${out} == *"戻しました: global ctrl-pageup = tab.prev (repo から消えた。herdr-app の既定に戻す。前は space.prev)"* ]] \
  && [[ $(jq -c --arg p "${app}/keys.json" '.files[$p] | keys' "${keys_rec}") == '["global","layout:pjp-main"]' ]]; then
  ok "repo から消したキーは外し (空の section も外す)、keys.defaults.json の値があれば既定に戻す"
else
  ng "消したキー" "${out}"
fi
printf '%s' "${keys_v1}" >"${src}/keys.json"

# 控えは、いちばん古いものと新しい方から 10 個
for i in $(seq 10 21); do
  printf '{}' >"${backup_dir}/keys-0000000000${i}-000000000.json"
done
jq '.global["alt-1"] = "space.select:9"' "${app}/keys.json" >"${case_dir}/k.json" && cp "${case_dir}/k.json" "${app}/keys.json"
rm -f "${src}/keys.defaults.json"
put "${src}/keys.json" '{"global": {"alt-1": "space.select:1"}}'
run
backups=$(find "${backup_dir}" -type f -name 'keys-*.json' | sort)
oldest=$(head -n 1 <<<"${backups}")
if [[ $(grep -c . <<<"${backups}") == 11 && ${oldest} == "${backup_dir}/keys-000000000010-000000000.json" ]]; then
  ok "控えは、いちばん古いものと新しい方から 10 個を残す"
else
  ng "控えの数" "${backups}"
fi
printf '%s' "${keys_v1}" >"${src}/keys.json"
put "${src}/keys.defaults.json" '{"global": {"ctrl-pageup": "tab.prev"}}'

# keys.json が無ければ作らず、壊れていれば書かない
new_case keys-missing "${mods_on}"
run
if [[ ! -e ${app}/keys.json ]] && grep -q 'keys.json が無い (herdr-app をまだ起こしていない)' "${warnings}"; then
  ok "keys.json が無ければ作らない"
else
  ng "keys.json が無い" "warnings=$(cat "${warnings}")"
fi
new_case keys-broken "${mods_on}"
printf '{"global": ' >"${app}/keys.json"
run
if [[ $(cat "${app}/keys.json") == '{"global": ' ]] && grep -q 'keys.json が JSON として壊れている' "${warnings}"; then
  ok "壊れた keys.json は書かない"
else
  ng "壊れた keys.json" "warnings=$(cat "${warnings}")"
fi

# CRLF の keys.json は CRLF のまま。書かなかった実行で keys.error があれば警告する
new_case keys-crlf "${mods_on}"
printf '%s' "${default_keys}" | sed 's/$/\r/' >"${app}/keys.json"
run
lines=$(grep -c . "${app}/keys.json")
crlf=$(grep -c $'\r$' "${app}/keys.json")
if [[ ${lines} -gt 0 && ${lines} == "${crlf}" && $(jq -r '.global["ctrl-k"]' "${app}/keys.json") == mod.open:pjp-prefix ]]; then
  ok "CRLF の keys.json は CRLF のまま書く"
else
  ng "CRLF" "lines=${lines} crlf=${crlf}"
fi
printf 'parse error at line 3\n' >"${app}/keys.error"
: >"${warnings}"
run
if grep -q 'keys.error がある (herdr-app が keys.json を読めず、前に読めたキーで動いている): parse error at line 3' "${warnings}"; then
  ok "書かなかった実行で keys.error があれば警告する"
else
  ng "keys.error" "warnings=$(cat "${warnings}")"
fi

echo
echo "${pass} ok / ${fail} fail"
((fail == 0))
