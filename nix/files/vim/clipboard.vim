""""""""""
" OSC 52 "
""""""""""

" OSC 52 で手元の端末の clipboard へ書く (Vim 9.2 同梱の osc52 package)
if has('clipboard_provider')
  " OSC 52 の読み出しに答えない端末 (旧 herdr など) があるので、"+p で待たない。packadd より前に置く
  let g:osc52_disable_paste = 1
  packadd osc52
  set clipmethod+=osc52
  " register を付けない yank (yy・y{motion}・visual の y) だけ clipboard へ送る。dd・x・"ay は送らない
  augroup osc52_yank
    autocmd!
    autocmd TextYankPost * if v:event.operator ==# 'y' && v:event.regname ==# '' && v:clipmethod !=# 'none'
          \ | call setreg('+', v:event.regcontents, v:event.regtype) | endif
  augroup END
endif
