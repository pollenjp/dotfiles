# agent-selector の呼び口 (fish)。home には modules/agent-selector.nix が ~/.config/fish/functions/ に置く (fish が名前で読む)。
# 略語 c・cs・a・x と別名 *-selector (modules/fish.nix の abbr) は agent-selector <claude|agy|codex> に広がり、この function を呼ぶ。
#
# 対話の fish で、選んだコマンド行を history に入れてから打つ (上矢印で打ち直せる):
#
#   1. selector に --emit-line <一時ファイル> を付けて呼ぶ。selector は起こさず、組み立てた 1 行 (bash と fish のどちらで読んでも
#      同じ引数になる形) を書いて 0 で終わる
#   2. 0 で 1 行があれば builtin history append で history に入れ、eval で打つ (終了コードは打ったコマンドのもの)
#
# - やめた (130)・端末でない (2) など 0 でなければ、何も打たずにその終了コードで返す。0 でもファイルが空 (使い方を出した・1 行に
#   書き表せない引数があって selector が今どおり起こした) なら何も打たない
# - 改行・CR・ESC を含む行もそのまま入れる (fish の history は 1 項目のまま読み戻す)
# - 呼んだ行 (abbr を広げた agent-selector claude) も history に残る (fish に、打っている行を消す口が無い)
# - 非対話の fish (script・fish -c) と、history append の無い fish (4.0 より前) では、今どおり selector が起こす
#
# bash は agent-selector.sh、PowerShell は win/powershell/dotfiles.ps1 の function agent-selector (どれも同じ流れ。突き合わせは
# win/runner/tests/claude_parity.rs、振る舞いの試験は nix/tests/agent-selector-history.test.sh と win/powershell/dotfiles.Tests.ps1)。
function agent-selector --description 'claude・agy・codex を選び、組み立てた行を history に入れてから打つ'
    if not status is-interactive; or string match -qr '^[0-3]\.' -- $version
        command agent-selector $argv
        return
    end
    set -l dir /tmp
    if set -q TMPDIR[1]; and test -n "$TMPDIR"
        set dir $TMPDIR
    end
    set -l file (command mktemp $dir/agent-selector.XXXXXX)
    or return 1
    command agent-selector --emit-line $file $argv
    set -l code $status
    set -l line
    if test $code -eq 0
        set line (string collect <$file)
    end
    command rm -f -- $file
    if test $code -ne 0; or not set -q line[1]
        return $code
    end
    builtin history append -- $line
    eval $line
end
