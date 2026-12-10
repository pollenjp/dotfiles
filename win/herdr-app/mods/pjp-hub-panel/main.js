// pjp-hub-panel: ハブの Claude がユーザーに見せる panel。質問 (選んで送る) と、チケット・進み具合・PR の木 (work。チケットの下に
// 進み具合の段と PR を 1 段下げて並べる。answer のある段は押してハブへ送れる)・ユーザーの問いへの答え (qa。問いごとに開け閉めする)・
// 今の状況の説明 (markdown)・進み具合 (flow)・チケットと PR の一覧 (tickets・prs)・図 (SVG などの画像に、点滅や動く点を重ねる) を、端末の横の
// ペインに出す。図はペインの幅に合わせて縮め・大きくし、クリックすると大きく見る小窓で開く (下の「図の大きさと、大きく見る小窓」)。
// props: { file: "<panel.json の絶対パス>", terminal: "<答えを送る端末。例 t1m>", role: "summary" | "questions" (省いてよい) }
//   role で、1 つの panel.json を「まとめ」と「問い」の 2 つのペインに分けて出せる (ハブはまとめのペインをハブの端末の左に開いて
//   おき、問いを出すときだけ、ハブの端末を右に分けて問いのペインを開く。並べ方は win/README.md の「herdr-app の mod」)。
//   - 無い: 問いと状況の節を 1 つのペインに出す (role を足す前の形)
//   - "summary" (まとめ): title・updated・sections だけを出す。questions は出さない (問いの送信の UI も、Enter で送ることもしない。
//     チケットの木の段の answer は、下の「段の answer」の確かめの「送る」で送る)
//   - "questions" (問い): questions だけを出す (見出し「問い (件数)」・問いと選択肢・送信。Enter でも送る)。title・updated・
//     sections は出さない。questions が空なら「問いはありません」と出す (問いのペインを閉じるのはハブ)
//   - ほかの値: わけを出し、無いときと同じに出す
//   答えの欄: 問いがあるとき (role が questions か、無い) は、答えの欄を上の帯 (題と更新の時刻の欄 | 文字の大きさの組) のすぐ下に置く。
//   欄の 1 行目はわけの字 | ボタンの組 (「入力欄に入れる」「送信」。右寄せで、欄の右上)、その下に答えの文。その下の一覧だけがスクロールし、
//   答えの欄は隠れない。ペインの下端に置かないのは、herdr-app の通知 (toast) が窓の右下に出て、問いのペイン (端末の右に開く) の下端の
//   「送信」と重なるため。
//   わけの行: 送った・止まったわけや開かなかったリンクのわけ・写せなかった ID のわけ (status) は、問いがあれば答えの欄のわけの字に、無ければ
//   ペインの一番下の行に出す。
//   どの role のペインも、開いたときに自分からキーボードを取らない (handle に focus するのは、pane.go で来た "focus" (nextCommand) と、
//   ユーザーが選択肢をクリックしたときだけ。図を大きく見る小窓は別で、開いたときに focus する)。
//   問いのペインは、「送信」(このペインで Enter も) で送れたら自分を閉じる。mod は自分のペインの ID を
//   知る手段が無い (props にも、panes() の mod のペインの行にも無い) ので、送信の頭で、この panel の handle がキーボードを持つ
//   (is_focused) ときだけ focused() の pane (キーボードのあるペイン) を控え、その panes() の行が端末を持たず (terminal が null)、
//   mod がこの mod (pjp-hub-panel か、写しの pjp-hub-panel-<何か>) のときだけ、送れた後にその ID で pane.close を打つ
//   (同じ mod のまとめのペインがキーボードを持つときに、まとめを閉じない)。確かめられなければ閉じず「送った (閉じるのはハブ)」と
//   出す。pane.close を pane なしで打たない (キーボードのあるペインを閉じる。それが端末なら、その端末が終わる)。「入力欄に入れる」
//   では閉じない (端末で直に答えたときと同じく、閉じるのはハブ)。閉じたら、ユーザーがその時にハブの端末のある tab を見ているとき
//   (閉じる前の focused() の tab に、props.terminal を出すペインがある) だけ、キーボードを terminal へ戻す (pane.focus)。見ていない・
//   分からないときは戻さない (pane.focus は、その端末のある space・tab へ画面を移すので、送る間に別の space へ移ったユーザーを引き戻す)。
// 問いを開くボタン: まとめのペイン (role summary) は、panel.json の questions が 1 つ以上あり、同じ tab に問いのペインが無いときだけ、
//   上の帯のすぐ下に「問い N 件」と「開く」のボタンを出す (ハブが問いを書いたのに問いのペインを開き忘れた・割るのに失敗した・ユーザーが
//   閉じたときに、ユーザーが自分で開けるように)。自動では開かない (ユーザーが閉じた問いのペインを勝手に開き直さない)。
//   - 問いのペインがあるかは、ハブの端末 (props.terminal) のペインと同じ tab にある、この mod (名前が同じもの。写しは数えない) のペインの
//     数で見る。panes() は mod のペインの props も role も返さないので、まとめのペイン 1 つに加えて 2 つ目があれば、問いのペインがあるとみる
//     (まとめがハブの端末と同じ tab にある、ハブの並びを当てにする)。計算は隣の questions-pane.js
//   - 押すと、ハブの「端末を割って開く」と同じく、ハブの端末のペインを right に割り、この mod を props { file, terminal, role: "questions" }
//     (file と terminal はこのペインの props のまま) で開く ([まとめ | 端末 | 問い])。割る前と後の panes() を比べて新しいペインの ID を
//     引き (0.1 秒ごとに 3 秒まで)、わけの行に「問いのペインを開いた (<ID>)」と出す。引けなければ、確かめられないとわけを出す
//   - 割ると、ユーザーが見ている tab ではキーボードが新しいペインへ動く。割る前のキーボードの先 (focused() の pane。ふつうはボタンを押した
//     このまとめのペイン) があり、割った後のキーボードの先が新しいペインなら、pane.focus で前のペインへ戻す (どの role のペインも、開いたときに
//     自分からキーボードを取らない決まりと同じ)
//   - 開いたペインの ID はファイルに書かない。herdr-app は mod のペインも props ごと hc の core の doc herdr-app に書くので、ハブは
//     pjp hub panel questions で doc から問いのペインを引き、控え (panes.json) を合わせる (pjp-hc-hub の references/panel.md の「問いを出す」)
//   - ハブの端末のペインが panes() に無い (端末をしまった・別の窓) ときは、ボタンの代わりに「問い N 件 (開けない: <わけ>)」と薄く出す
// props.image (ハブは渡さない): 図の節 (panel.json の sections の type "image" の 1 つ) がオブジェクトで来たら、その図だけを出す
//   小窓になる (panel の図のクリックで、この mod が自分を開くときに渡す。下の「図の大きさと、大きく見る小窓」)。
//
// 題の貼り付け: 開いたトグル (節のカード・Q&A の項目・木の畳める行・flow と一覧の畳める行) の題は、中身が一覧に残る間、一覧の上端に貼り付く
//   (入れ子は親の題の下に段で並び、中身が流れ切ると次の題に押し上げられる)。貼り付いた題も押して畳め (畳むと、その題が貼り付いていた所まで送り戻す)、
//   × と ID を写すボタンと開け閉めのボタン (下の「開け閉めの覚え」) も効く。スクロールの位置は mod が持ち (on_scroll_wheel とつまみ)、題の位置は
//   on_size_change で測った高さの和で決める。
//
// リンク: markdown の文 (markdown の節の text と、問いの body) の [字](URL)・<URL>・素の URL は、TextView がリンクにする (色・下線・
//   ポインタの形は TextView が theme から決める)。押すと http と https の URL (host のあるもの。user@host の形は除く) だけを既定のブラウザで
//   開き (cx.open_url)、ほかの scheme (file:・mailto: など) やパスは開かずに、わけの行にわけを出す (開けたら、そのわけは消す)。TextView の既定の
//   開き方は scheme を確かめないので、on_link_click で替える。図の説明 (caption) の TextView はこの扱いの外 (既定の開き方のまま)。
//
// ミニ絵: markdown の節の text に、絵だけの行 ![<説明>](<図のパス>) を 1 行書くと、その行で text を切り、前の文・小さな絵 (ミニ絵)・後ろの文の
//   順に縦に並べる (文はそれぞれ TextView で出し、リンクの扱いは上の「リンク」のまま)。絵だけの行は、前の空白はいくつでもよく、後ろに字を
//   続けない (後ろの空白はよい。``` や ~~~ で囲んだコードの中の行は絵にしない)。図のパスは image の節の src と同じ決まり (下の「図の置き場所」の
//   pjp-hub-panel-media/ からのパス。"mods/" で始まれば home から)。ハブは、絵を付ける項目の詳細の最後の行のすぐ後ろ (次の見出しの項目の前) に置く。
//   - 大きさ: 置き場の幅 (ペインの幅から一覧と節のカードの余白・節の中の箱の余白 (Q&A の項目のカードと答えの字下げ)・左の空き (下の「横の位置」)
//     を引いた幅) いっぱいの 16:9 の枠に、縦横の比 (幅 200・高さ 80 の 5:2) を保って収まるいっぱい (contain) で出す。5:2 は 16:9 より横長
//     なので、右の端が置き場の右の縁に届く (縦長の比なら、枠の高さ = 幅 × 9/16 で止まる)。ペインの境を動かしたとき・panel の文字の % を
//     変えたとき (左の空きと箱の余白が変わる) に追う。幅を知るまで (最初の描画) は、幅 200・高さ 80 を panel の文字の % で変えた大きさ (100% で
//     240×96)。0.1 倍より小さくはしない。動き (marks) は付けない。図は SVG の根の width・height の 2 倍で 1 回だけ絵になる (下の「図の大きさと、
//     大きく見る小窓」) ので、ハブは根を viewBox (0 0 200 80) より大きくして描く。
//   - 横の位置は、すぐ上の行 (空の行は飛ばす) の字の頭にそろえる。絵の行の前の空白の数は見ない。箇条書きなら記号の後ろの字の頭で、
//     herdr-app の TextView (gpui-base 0.7.3〜0.10.0) は入れ子の箇条書きを 1 段ごとに 1 段の幅 (字の大きさの 1.4 倍) ずつ下げ、項目の記号
//     (1 段目から "•"・"◦"・"▪"・"‣"・"⁃"。番号は 1 段目が "1."、2 段目が "A."、3 段目からは "a." で、並びの最初の番号から数える) を記号の欄
//     (幅は 1 段の幅より狭くならず、記号の右に 1 段の幅の 0.3 倍の空き) に置いて、欄の後ろに字を置くので、1 段の幅 × (段 - 1) + 記号の欄の幅に
//     する。記号の欄の幅は、節の中の見えない物差し (記号の欄と同じ作りの要素) の on_size_change で測る (測る前の最初の 1 回は 1 段の幅)。
//     段は、切った文の塊ごとに頭から字下げで数える。すぐ上も絵なら、その絵と同じ位置。
//   - 押すと、image の節の図と同じ小窓で大きく見る (題は節の題、説明は小窓の図の説明。小窓では幅 200・高さ 80 の 8 倍まで大きくする。広い
//     ペインのミニ絵は 4 倍を超えるので、image の節の図の 4 倍までより大きく)。ポインタを載せると、説明と図と同じヒント
//     「クリックで大きく見る (Esc で閉じる)」を出す。説明はミニ絵の下には出さない。
//   - 出せないとき (パスが空・絶対パス・.. を含む・URL・図が無い・SVG を読めない) は、その場所に薄い字 (dim) で 1 行「ミニ絵を出せない: <わけ>」と
//     出す。図があるかは、panel.json を読み直すたびに readTextFile で確かめる (SVG は中身に <svg があるかも見る。SVG でない図は、有るかだけ)。
//   - 絵の行で切った後ろの文は、別の TextView で出す。後ろの文が箇条書きの項目の行で始まるときは、絵の行の前で開いていた項目のうち、その項目を
//     入れる項目と同じ並びの 1 つ前の項目を、中身の無い項目の行 (元の字下げと記号。番号はその項目の番号) にして頭に足し、元の段・記号・番号の
//     まま出す (TextView は、中身の無い項目と、入れ子の並びから始まる項目に、記号も行も出さない)。後ろの文が項目でない行 (続きの文) で始まると、
//     左の端からの別の文として出る (4 つ以上の空白で始まるとコード)。mod では直さない (置く場所の決まりで避ける)。問いの body と図の説明
//     (caption) では、絵だけの行も今までどおり TextView に渡す (ミニ絵にしない)。
//
// チケットと PR の一覧 (type "tickets"・"prs"): ハブが panel.json に書いた行を、そのまま 1 行ずつ出す (mod から gh や Notion を引かない)。
//   行の形: tickets は { id: "TKT-n", title, url: "https://app.notion.com/p/…", status: "In Progress", note }、
//   prs は { id: "dotfiles#251", title, url: "https://github.com/pollenjp/dotfiles/pull/251", state: "open", ci: "pass", note }。
//   上の段に ID・状態の札・題を並べ (入らなければ札や題が次の段へ回り、長い ID と題は縮んで折り返す)、note (一言。空白だけを除く) はその下に小さく出す。
//   ID (accent の色) と題は下線つきで、押すと url を開く (リンクと同じく http と https だけ。ダブルクリックの 2 回目は数えない。url が無い・
//   ほかの scheme なら下線の無い押せない字で出す)。tickets の行は、ID の右に ID を写すボタンを出す (下の「ID を写すボタン」)。
//   note (空白だけを除く) がある行は、頭に開け閉めの印 (▸・▾) を出し、押すと note を開け閉めできる (節内に畳める行が 1 つでもあれば、畳めない行も
//   印の欄の幅だけ左を空けて頭をそろえる)。初めて出る行は、tickets が Done・Canceled (Cancelled も)、prs が merged・closed の済んだ行を畳み、
//   ほかは開く (済んだ行は小さな字と薄い色で出し、畳んだ間は 1 行に収める。下の「済んだもの」と「開け閉めの覚え」)。
//   status の札: Todo は muted・In Progress は working・In Review は accent・Done は ok (緑)・Canceled は dim・Blocked は blocked (赤)。
//   state の札: open は ok (緑)・draft は muted・merged は ansi5 (紫)・closed は blocked (赤)。ci の札: pass は「CI ✓」(緑)・fail は
//   「CI ✗」(赤)・pending は「CI …」(working)。どれも大文字小文字を問わず、知らない値は muted の札に字のまま (ci は「CI <値>」) 出し、
//   無い・空なら札を出さない。rows が空なら「(行はありません)」と出す。
//
// 進み具合 (type "flow"): 行の形は { id (省いてよい), label, sub, steps: [{ label, state: "done"|"active"|"todo"|"blocked" }] }。
//   steps が 1 つ以上ある行は、頭に開け閉めの印 (▸・▾) を出し、頭の行を押すと steps を開け閉めできる (節内に畳める行が 1 つでもあれば、畳めない行も
//   印の欄の幅だけ左を空けて頭をそろえる)。初めて出る行は、steps が 1 つ以上あって全部 done の済んだ行を畳み、ほかは開く (済んだ行は小さな字と薄い色で
//   出し、畳んだ間は 1 行に収める。下の「済んだもの」と「開け閉めの覚え」)。
//
// チケット・進み具合・PR の木 (type "work"): チケットの下に、そのチケットの進み具合 (段) と PR・子のチケットを 1 段下げて並べる木。
//   ハブはまとめのペインの一番上に置く (mod は節を並べ替えず、panel.json の順のまま出す)。行はハブが panel.json に書いたものを、そのまま
//   出す (mod から gh や Notion を引かない)。行の形:
//     { kind, id, title, url, status, state, ci, who, note, steps: [{ label, state, answer }], children: [<行>…], related }
//   - kind: "ticket" | "pr" | "item"。無い・空なら "ticket"。大文字小文字を問わず、知らない値は "item" と同じに出す。id は ticket が
//     "TKT-n"・"WRK-TKT-n"、pr が "<repo>#<番号>" で、item は無くてよい。id は開け閉めを覚える鍵にもなる。
//   - 上の段に、開け閉めの印の欄 (▸・▾)・ID (ticket の行は、その右に ID を写すボタン。下の「ID を写すボタン」)・状態の札・題・who の札
//     (誰が・どこで。例 "子 C · example-wsl/t6v"。ハブの行は "ハブ") を並べ、
//     入らなければ札や題が次の段へ回る (長い ID・題・who は縮んで折り返す)。その下に steps の段 (flow の段と同じ札と ›。active は点滅。
//     answer のある段は押せる札で、押すと answer をハブへ送れる。下の「段の answer」)、その下に note (一言。小さく。空白だけを除く)、その下に
//     children を 1 段下げて出す。ID と題は url を開く (一覧の行と同じく http と https だけ。
//     ダブルクリックの 2 回目は数えない)。ID の無い行 (item など) は題を太字にする。
//   - 札: ticket は status (色は tickets の行と同じ)、pr は state と ci (prs の行と同じ)。item には状態の札を出さない。who は枠だけの muted
//     の札。id・url・status・state・ci・who が無い・空なら、そのリンク・札を出さない (子がチケットを切る前の行など)。
//   - 字下げ: 根の行から 1 段ずつ下げ、3 段まで (4 段目からは 3 段目と同じ字下げで、線も引かない)。字下げには、親の印の欄のまん中に
//     縦の線を引き、子の行の印の欄へ短い横の線を出す (最後の子で縦の線を止める。色は theme の border)。
//   - 開け閉め: steps・children・note (空白だけを除く) のどれかを持つ行 (ticket・pr・item・知らない kind すべて) の印の欄に ▸ (畳んである)・
//     ▾ (開いている) を出し、押すと開け閉めする (ダブルクリックの 2 回目は数えない)。下に中身が無い 1 行だけの行には印を出さない。初めて出る行は、
//     済んだ行 (下 (自分の steps と、深さを問わず children) に動いているもの (state が active か blocked の段・state が open か draft の PR) が無く、
//     ticket は status が Done か Canceled (大文字小文字を問わない。Cancelled も)、pr は state が merged か closed、item は steps が 1 つ以上あって
//     全部 done の行) を畳み、ほかは開く (畳んだ済んだ行は、小さな字で 1 行に出す。下の「済んだもの」)。
//     段の state は段の札と同じく字のまま比べる ("Active" は動いているとみない)。畳んだ行は上の段だけを出し、その後ろに、下 (深さを
//     問わず) の PR の数を state ごとに足す (例「PR 3 本 merged」「PR 2 本 merged・1 本 closed」。open・draft・merged・closed の順で、
//     知らない state は出てきた順に字のまま、state の無い PR は数だけ。大文字小文字の違う同じ state は 1 つに数え、初めに出てきた字で
//     出す。PR が無ければ足さない)。開け閉めは節と同じく下の「開け閉めの覚え」で覚える (閉じた行は、動き出しても閉じたまま。同じ id の
//     行が木に 2 つあれば一緒に開け閉めする)。
//   - related が true の根の行は関連の行 (束ねていないチケット・親の無い PR)。ほかの根の行 (ふつうは 1 つ目がハブのチケットで、子の
//     チケットはその children) を上から順に出した下に点線を引き、その下に「関連」の字と並べて出す (ほかの根の行が無ければ点線は
//     引かない)。根でない行の related は見ない (その場に出す)。
//   - rows が空・配列でないなら「(行はありません)」と出す。行・段・子が形の違うもの (null など) でも落ちず、中身の無い行として出す。
//
// ID を写すボタン: チケットの行 (tickets の一覧の行と、木の kind が ticket の行) の ID の右に、小さなコピーのボタン (mod のフォルダの copy.svg を
//   字の色で塗ったアイコン) を出す。押すと ID の字 (前後の空白を除いたもの) だけを、herdr-app のクリックの cx の write_to_clipboard で
//   クリップボードに入れる (押した中ですぐ入れる。端末には貼らず、Enter も押さない)。ID を押すと url を開くのは
//   今までどおり。ID の無い・空白だけの行と、PR・item の行 (prs の一覧の行も) には出さない。ID とボタンは 1 つの組で、狭いときもボタンだけが
//   次の段へ回らない (ID は縮んで折り返す)。
//   - 入れたら 1.5 秒 (COPY_MARK_MS) ✓ (ok の色) にする。write_to_clipboard は入ったかを返さない (GPUI 本家は、Windows でクリップボードを
//     開けなかったときもログに出すだけ) ので、✓ は入れるよう頼めたことを示す (ほかのアプリがクリップボードを開いていた瞬間などに入らなくても
//     分からない)。写さなかったら (下の送っている間・write_to_clipboard が投げたとき) 1.5 秒 ✗ (blocked の色) にし、わけ (「<ID> を写せない:
//     <わけ>」) をわけの行に出す (次に写せたら、そのわけは消す。ほかのわけは残す)。✓・✗ は最後に押したボタンにだけ出す。ダブルクリックの
//     2 回目は数えない。ボタンの大きさは panel の文字の % に従う。
//   - panel のペインが答えを送っている間 (下の「答えの送り方」の送っている印がある間) は写さない。「入力欄に入れる」の途中 (答えをクリップボードに
//     入れてから端末に貼るまで) にクリップボードを ID に替えると、答えの代わりに ID が入力欄に貼られるため。「送信」(hc send) はクリップボードを
//     使わないが、印を分けずに同じく写さない (送信はふつう 1 秒ほどで済む)。この panel が送っている間は、どの
//     写すボタンも押せない (薄く出す)。ほかの写しのペインが送っている間に押すと、写さずに ✗ とわけを出す。写す側は印を置かない (写すのは
//     押した中で済み、送信を待たせない)。送る途中で herdr-app がペインを閉じて印が残ると、印が切れるまで (35 秒) 写せない (送信と同じ)。
//   - アイコンのパスは MOD から作る (MOD を書き換えた写しは、写しのフォルダの copy.svg を読む)。
//
// Q&A (type "qa"): ユーザーの問いと、ハブの答えを 1 つの項目にして、問いごとに開け閉めする (アコーディオン)。答えがほかの子の返答に
//   紛れないように、ハブはユーザーに問われたら答えをこの節の項目に書く。節の形は { type: "qa", id, title, items: [<項目>…], collapsed }、
//   項目の形は { id, q, at, a, open }:
//   - id: 項目の名前 (空でない文字列)。開け閉めを覚える鍵と、消す印の鍵 (下の「節を消す印」)。ハブは、panel の節の id ともほかの項目の id
//     とも重ならない値を付ける (例 "qa-1123-1412")。
//   - q: ユーザーの問い (素の字。長ければ折り返す)。頭に「Q.」を付け、太字で出す。
//   - at: 時刻の字 (例 "11/23 14:12")。項目の頭の行の右に、小さく薄く出す。無い・空なら出さない。
//   - a: 答え (markdown)。markdown の節の text と同じに出す (上の「リンク」と「ミニ絵」・入れ子の箇条書き。ミニ絵を大きく見る小窓の題は
//     「Q. <問い>」)。無い・空 (空白だけも) なら、薄い字で「(まだ答えていない)」と出す。
//   - open: 初めて出たときに開くか。boolean でなければ、items の 1 つ目だけを開き、ほかは畳む (ハブは新しい問いを items の頭に足す)。
//     閉じている項目は、後から open を true にしても閉じたまま (下の「開け閉めの覚え」)。
//   ほかの節と同じカード (節の頭の ▸・▾ と節の ×) の中に、items を panel.json の順に縦に並べ、節の題の後ろに、出している項目の数を
//   「(N)」で足す (消す印で隠した項目は数えない)。項目は枠のついた小さなカードで、頭の行に開け閉めの印 (▸・▾)・「Q. <q>」・時刻・
//   項目の × を並べる。頭の行を押すと開け閉めする (ダブルクリックの 2 回目は数えない。× と「戻す」を押しても開け閉めしない)。開いた
//   項目は、頭の行の下に答えを 1 段 (印の欄と間の幅) 下げて出す。開け閉めは work の行と同じく下の「開け閉めの覚え」で覚える。items が空・
//   配列でないなら「(項目はありません)」と出す。形の違う項目 (null・数など) でも落ちず、中身の無い項目として出す。
//
// 節を消す印: まとめのペイン (role が summary か無い) の、id (空でない文字列) のある節の右上に「×」を出す。押すと印が付き (枠が warn の
//   点線になり、題に取り消し線が引かれ、中身が薄くなって「次の更新で消える」と出る)、「戻す」を押すと外れる (ダブルクリックの 2 回目は
//   数えない)。問いのペインには出さない。Q&A の節の項目 (id のあるもの) にも、項目の頭の行の右に同じ「×」を 1 つずつ出す。押すと項目の
//   枠が warn の点線になり、問いに取り消し線が引かれ、答えが薄くなって「次の更新で消える」と出る (「戻す」で外れる)。
//   印は mod が panel.json の隣のファイルに書く。名前は panel.json の名前の .json を .dismiss.json に替えたもの (panel.json → panel.dismiss.json):
//     { "file": "panel.json", "dismissed": [{ "id": "<節の id>", "title": "<印を付けたときの題>", "at": "<印を付けた時刻 (ISO 8601 の UTC)>",
//       "base": "<印を付けたときの panel.json の指紋>" }] }
//   項目の印も同じ dismissed に、項目の id で書く。形は節の印に、どの節の項目かの section (節の id。節に id が無ければ空の字) を足したもの:
//     { "id": "<項目の id>", "title": "<印を付けたときの q>", "at": "…", "base": "…", "section": "<節の id>" }
//   panel.json はハブだけが書き、印のファイルは mod だけが書く (ハブは読むだけ)。写しのペインどうしの書き違いは writeTextFile の expected
//   (読んだときの中身と今の中身が合うときだけ書く) で防ぎ、合わずに断られたら読み直してやり直す。
//   印を付けた後に panel.json の中身が変わったら、その節 (項目の印なら、その項目) を出さない。変わったかは、キーの順と空白によらない指紋
//   (base) で比べる (印のファイルの書き込みや、同じ中身での書き直しは変わったと数えない。ConvertTo-Json の @{} はキーの順が書くたびに
//   替わりうる)。ハブが外さずに同じ id で書き続けても、印がある間は出さない。panel.json の節の id にも Q&A の節の項目の id にも無くなった
//   id の印は、mod が panel.json を読めた読み直しのたびに印のファイルから外す (panel.json が無い・読めない間は外さない)。印はファイルに
//   残るので、まとめのペインを開き直しても (herdr-app を上げ直しても) 同じに出す (印の後に panel.json が変わっていれば出さず、変わって
//   いなければ印つきで出す)。印は id だけで引く (節の印と項目の印を分けない) ので、節と項目の id を重ねない。
//   ハブがすること: panel.json を書く前に印のファイルを読み (無ければ印は無い)、dismissed の id を、節の id と Q&A の節の項目の id の両方に
//   当てて外して書く。同じ話を続けて出すなら別の id (next-2 など) にする (印の付いた id を使う間は出ない)。印のファイルは書き換えない
//   (要らなくなった印は、節や項目を外せば mod が消す)。
//
// 段の answer: チケット・進み具合・PR の木 (type "work") の行の段に answer があれば、その段を押せる札にし、押すとハブの端末へ answer を
//   送れる (ユーザーの番の段。解説動画の「見る」・ユーザーが手で確かめる段など。ユーザーが panel から「見た」「済んだ」をハブへ伝える)。段の形は
//   { label, state, answer } で、answer はそれだけで読める 1 行の字 (問いの answer と同じ。例 "TKT-n 解説動画 (短尺 2:41) -> 見た")。空白だけで
//   なく、改行と制御文字を含まない字のときだけ押せる札にし、ほかの値 (無い・空・字でない・改行を含む) の段は今までどおり押せない。flow の節の
//   段の answer は見ない。問いのペインは木を出さないので、押せる札も、押した印のファイルの読み書きも無い。
//   - 札: 押せる段に、ポインタの形・hover (地を raised に)・ヒントを付ける。色・印 (✓・●・■)・点滅は今までの札のまま。
//   - 押す (①): 押した印 (下) を書き、その行の段の並びのすぐ下に、枠のついた小さな確かめ「「<answer>」を送る?」と「送る」「やめる」を出す (②)。
//     押した段が 2 つあれば、段の順に 1 つずつ出す。もう一度その段を押すと「やめる」と同じ。ダブルクリックの 2 回目は数えない。
//   - 「送る」: 問いの「送信」と同じ手 (下の「答えの送り方」。hc send で props.terminal の端末へ送る。hc が貼って Enter を 1 回押す) で answer を
//     送る。送れたら印の sent を true にし、確かめの代わりに「「<answer>」を送った」と出して、段を押せない札に戻す
//     (印が外れるまで。下)。送れなかったら (props.terminal が無い・端末が無い・端末が確かめの画面で止まっている・hc send が断った・hc が止まった)、
//     確かめの中にわけを出し、印は sent が false のまま残す (もう一度「送る」か「やめる」)。送るのが長くかかると、確かめの中に打ちかけの文の
//     わけと手を出す (下の「答えの送り方」)。送っている間は、同じペインのどの段の
//     「送る」も問いの「送信」も押せず、送っている段は押しても閉じない。ほかの写しのペイン (問いのペインなど) が送っている間に押すと、送らずに
//     わけを出す (1 つずつ送る。下の「答えの送り方」)。
//   - 「やめる」: 何も送らず、印を外して確かめを閉じる。
//   押した印は mod が panel.json の隣のファイルに書く。名前は panel.json の名前の .json を .steps.json に替えたもの (panel.json →
//   panel.steps.json)。押したときに書くので、確かめの「送る」を押さずに置いた印もハブが読める:
//     { "file": "panel.json", "pressed": [{ "section": "<work の節の id>", "row": "<行の名前>", "label": "<段の label>",
//       "answer": "<押したときの answer>", "at": "<押した時刻 (ISO 8601 の UTC)>", "sent": false }] }
//   - section は work の節の id (id の無い節は空の字)。row は行の id (数なら字にしたもの)。id の無い・空の行は、木の中の位置を "@" の後ろに
//     書いた字 (rows の何番目から children の何番目へ、0 から数えて . でつなぐ。例 rows[0].children[2] は "@0.2")。label は段の label (無い段は
//     空の字)。印は section・row・label・answer の組で引く (同じ組の段が 2 つあれば、一緒に押される)。
//   - 書き方は消す印と同じ: 印のファイルは mod だけが書き、ハブは読むだけ。写しのペインどうしの書き違いは writeTextFile の expected で防ぎ、
//     断られたら読み直してやり直す。押した見た目はすぐ変え、書けなければファイルの中身に戻してわけを出す。印はファイルに残るので、まとめの
//     ペインを開き直しても、写しのペインでも同じに出る。
//   - panel.json の work の節に、同じ section・row・label で answer の同じ段が無くなった印は、mod が panel.json を読めた読み直しのたびに外す
//     (段や行が消えた・answer が外れた・替わった・id の無い行の位置が動いた。sent が true の印も同じ。panel.json が無い・読めない間は外さない)。
//   ハブがすること: panel.json を書く前に (消す印を読むのと同じ時に) 押した印のファイルを読み (無ければ印は無い)、sent が false の印を
//   「ユーザーがその answer を送った」とみなして、端末で answer が届いたときと同じに扱う。sent が true の印は端末に届いているので数えない (届いた
//   発言の方で扱う)。数えるのは、今の panel.json の、印の section と同じ id の work の節の木 (深さを問わず) に、label と answer の同じ段がある
//   印だけ (row は見なくてよい。無い印は、もう扱って answer を外した段のもので、まとめのペインが閉じている間は mod が外せずに残る)。扱ったら、
//   その段の answer を外し、state を done にして書く (mod がその印を外す)。印のファイルは書き換えない。この「段の answer:」の字の無い mod は
//   answer を読まず、段を押せないだけ (answer を書いても害は無い)。
//
// 済んだもの: ハブが panel.json に残す済んだもの (work・flow・tickets・prs の済んだ行と done の段・ハブが done を書いた節) は、消さずに、字を
//   小さく・色を薄く・間を詰めて出し、畳める行と節は初めから畳む。出す・出さないは変えず、見た目だけを変える。
//   - 済んだ行:
//     - type "work" の木の行: 下 (自分の steps と、深さを問わず children) に動いているもの (上の「チケット・進み具合・PR の木」の
//       開け閉めと同じ。active か blocked の段・open か draft の PR) が無く、ticket は status が Done・Canceled・Cancelled、pr は state が merged か
//       closed、item (知らない kind も) は steps が 1 つ以上あって全部 done の行 (status と PR の state は大文字小文字を問わず、段の state は
//       段の札と同じく字のまま比べる)。済んだ行の下の行 (開いたときの段・note・children) も、済んでいなくても同じく小さく薄く出す (済んだ行の
//       下は済んだものでできている)。動いている行の下の済んだ行 (merged の PR・Done の子) は、その行 (と、その下) だけを小さく出す。
//     - type "flow" の行: steps が 1 つ以上あって全部 done の行 (段の state は字のまま比べる)。
//     - type "tickets"・"prs" の行: tickets は status が Done・Canceled・Cancelled、prs は state が merged か closed (大文字小文字を問わない)。
//   - 済んだ行の出し方: 上の段の字を一回り小さくし (下の「小さく出す」)、ID・題・label を muted の色で出す (押すと url を開くのは今までどおり)。
//     状態の札・who の札・ID を写すボタン・畳んだ行の PR の数も小さい。小さく出す行どうしが続く間は、行の間を 3 px (DONE.gap) に詰め
//     (ほかの行との間は今までの 8 px。flow は 10 px)、段と note の上の空きも半分にする。畳める済んだ行 (work の steps・children・note のどれかを持つ
//     ticket・pr・item、flow の steps を持つ行、tickets・prs の note を持つ行) は、初めから畳む (▸。押すと開き、開いた下も小さいまま)。
//     畳んだ済んだ行は 1 行に収める: 題 (flow は label。空なら sub) と PR の数 (work だけ) を ID と札の後ろの残りの幅 (伸びる箱) に入れ、題は入るだけ
//     出して後ろを … で省き、PR の数は省かずに右に寄せ、who の札・flow の sub を出さない (開くと、折り返して全部出し、who・sub も出す)。押すと url を
//     開くのは題の字の幅だけで、箱の空いた所は押せない。ID と札も入らないほど狭いときだけ、札が次の段へ回る。畳めない済んだ行 (下に段も子も一言も
//     無い行) は、題を折り返して全部出す。
//   - done の段 (work の木と flow の steps の、state が done の段): 札の字と余白を小さくする (label の字は残す)。両隣が done の段の間の › も
//     小さい。active・todo・blocked の段は今までどおり (済んだ行の下の段と、done の節の中の段は、どれも小さい)。押せる段 (answer のある段) の
//     振る舞いは変えない。
//   - done の節 (どの type の節も。欄 done が true): 見出しを小さく muted の色で出し、カードの上下の余白を 6 px (DONE.pad) に詰め (左右は
//     今までの 12 px)、初めは畳む。開いた中身の字・札と、× と ID を写すボタンも小さく出す (図とミニ絵の大きさは今までのまま)。済んでいない
//     行は、done の節の中でも薄くしない (薄くするのは済んだ行とその下)。
//   - 節の初めの開け閉め: 初めて出る節 (初めて出す id) は、done が true か collapsed が真なら畳み、ほかは開く。version を替えずに後から
//     done か collapsed を書いた節も、手で開けていなければ畳む (この「済んだもの:」の前の mod は、version が替わったとき (初めて読んだときも)
//     だけ collapsed を読んだ)。後から done や collapsed を外しても、閉じた節は閉じたまま。手で開け閉めした形が初めの形より先に効き、
//     version が替わっても残る (下の「開け閉めの覚え」。木の行と Q&A の項目も同じ)。
//   - 小さく出す: 字の大きさの値を 0.8 倍 (DONE.text) にして整数に丸め、9 (DONE.min) より小さくしない (ID と題・節の見出しの 13 と markdown の
//     本文の 12 は 10、note・段の札・PR の数の 11 と札の 10 は 9)。字を囲む札・段の札と、× と ID を写すボタンの高さ・余白・角は 0.7 倍
//     (DONE.box。押した段の確かめの「送る」「やめる」は、押しやすいように今の大きさ)。どちらも panel の文字の % (下の「文字の大きさ」) に従う。
//     問いと、上の帯・答えの欄は小さくしない。
//   - ハブがすること: 済んだものも消さずに残す (要らない節は、ユーザーが節の × で消す)。済んだ話の節には done: true を書く。この「済んだもの:」
//     の字の無い古い mod は done を読まないので、collapsed: true も一緒に書くと、古い mod でも version が替わったときには畳む。
//
// 開け閉めの覚え: まとめのペイン (role が summary か無い) は、トグル (節 (どの type も)・木の畳める行 (steps・children・note のどれかを持つ行)・
//   flow の畳める行 (steps を持つ行)・tickets と prs の畳める行 (note を持つ行)・Q&A の項目) の開け閉めをトグルごとに覚え、panel.json の隣のファイルに
//   控える。閉じて見えているトグルは、panel.json がどう書き換わっても (version が替わっても・ハブが collapsed や done を外しても・行が動き出しても・
//   Q&A の項目の open が true になっても) 閉じたままにし、開くのはユーザーの手 (▸ を押す・下の開け閉めのボタン) だけ。閉じたまま中身が変わったトグル
//   には、頭の行に 🔔 を出す。ペインを同じ panel.json で開き直しても (herdr-app を上げ直しても) 開け閉めと 🔔 は残る。
//   - 初めて出るトグルは初めの形: 節は done が true か collapsed が真なら畳み (上の「済んだもの」)、work・flow・tickets・prs の畳める行は済んだ行を
//     畳み (上の「済んだもの」)、Q&A の項目は open が boolean ならそれ、ほかは items の 1 つ目だけを開く (上の「Q&A」)。
//   - 開いているトグルのうち、ユーザーが手で開けていないもの (初めの形で開いたもの) は、ハブが閉じる向きに書くと閉じる (collapsed や done を
//     付けた・行が済んだ・Q&A の項目の open を false にした・頭に項目を足して 1 つ目でなくなった。今までの初めの形の決まりと同じ)。ユーザーが
//     手で開けたものは、閉じる向きに書かれても開いたまま。閉じたトグルは、手で閉じたものも初めの形で閉じたものも閉じたまま。
//   - version が替わったときに捨てるのは、選んだ答えとわけの字だけ (下の「ファイルのフォルダを見張り」)。開け閉めの覚えは残す。
//   - 覚える鍵: 節は id (空でない字)。id の無い節は type と title と、前の id の無い節に同じ type と title が何回出たか (前に節を足しても、題が
//     同じでなければずれない)。行は節の鍵と行の id (数なら字にしたもの。同じ id の行が同じ節に 2 つあれば一緒に開け閉めする)。id の無い行は、
//     work が親の行の名前と title と同じ親の下で前に同じ title が何回出たか、flow が label と前に同じ label が何回出たか、tickets・prs が title と
//     前に同じ title が何回出たか。Q&A の項目は節の鍵と項目の id。id の無い項目は q と、前に同じ q が何回出たか。id の無いトグルの鍵が替わったら
//     (id が付いた・題が変わった)、前の鍵の覚えを引き継ぐ: 読み直しで初めて出た鍵に、今の木から消えた id の無いトグル (同じ種類・同じ節) のうち、
//     題が同じもの (同じ題が 2 つなら位置も同じもの)、無ければ位置 (節は sections の、項目は items の、一覧と flow の行は rows の何番目か。木の行は
//     木の中の位置) が同じものが 1 つに決まれば、その覚えを移す。題と位置が一度に変わったとき・id のあるトグルどうし (ハブが別の id にした) は
//     引き継がず、初めて出たトグルとみる。
//   - 控えのファイル: 名前は panel.json の名前の .json を .view.json に替えたもの (panel.json → panel.view.json)。消す印・押した印のファイルと
//     同じく mod だけが書き、ハブは読みも書きもしない (無くてよい。消すと、次の読み直しで初めの形から覚え直す)。1 つのトグルを 1 行に書く:
//       { "file": "panel.json", "toggles": [{ "section": "<節の鍵>", "row": "<行の鍵>" か "item": "<項目の鍵>", "open": false,
//         "by": "user" | "auto", "seen": "<見た中身の指紋>", "at": "<位置>", "t": "<題の指紋>", "gone": true }] }
//     row も item も無い行は節。by は user (ユーザーの手で開け閉めした) か auto (初めの形・ハブが閉じる向きに書いた)。seen は、開いて見えて
//     いない (閉じた・閉じたトグルの中にある) トグルにだけ書く。at・t は id の無いトグルにだけ書き (鍵が替わったときの引き継ぎ)、gone はその
//     トグルが panel.json から消えたら書く (消えた読み直しの次からは引き継ぎの相手にしない)。panel.json を読めた読み直しのたびに読んで今の木に
//     揃え、変わったときだけ書く (開いて見えている節の中身が変わっただけでは書かず、自分の書き込みで起きた読み直しでは揃えても変わらないので、
//     見張りが回り続けない。panel.json が読めない間は読むだけ)。写しのペインどうしは同じファイルを読み (開け閉めがそろう)、書き違いは
//     writeTextFile の expected で防ぐ。panel.json に無いトグルの行も残し (ハブが節を外して戻しても閉じたまま)、500 行を超えたら、panel.json に
//     無いものを控えに入った順に外す。読み書きできなければ、わけを出し、押した開け閉めはペインの中に残して、次に書くときに書く (戻さない)。
//     問いのペインは読みも書きもしない。
//   - 🔔 (更新の印): 閉じたトグルの頭の行の、開け閉めの印 (▸) のすぐ後ろ (行は ID や label の前) に出す。字の大きさは panel の文字の % に従い、
//     小さく出す節・行でも小さくしない。ポインタを載せると「閉じている間に中身が変わった (開くと消える)」。ユーザーが最後に見た中身と今の中身を、
//     キーの順と空白によらない指紋で比べて、違えば出す。見た中身は、開いて見えている間 (自分と上のトグルが全部開いている。同じ id の行が 2 つ
//     あれば、どちらかが) は持たず、見えなくなった時 (閉じた・上のトグルが閉じた) の中身にする。初めて出たときに閉じていたトグルは、初めて出た
//     ときの中身。ハブが閉じる向きに書いて閉じたトグルは、その書き込みの後の中身 (済んだ行・節に、閉じるたびに 🔔 が付かないように)。比べる
//     のは、節は節の欄 (title・中身。collapsed と done と、Q&A の節の項目の open は除く)、行は行の欄 (work は steps・children を深さを問わず、
//     flow は label・sub・steps、tickets・prs は行の欄全部)、Q&A の項目は q・a・at。開くと消える (開いた時点の中身を見たことにする)。閉じた節の中の
//     閉じた行が変わると節にも出て、節を開くと行にも出ている。字は定数 NEW_MARK (豆腐になる版に当たったら ● などに替える)。
//   - 開け閉めのボタン: 子のトグルを持つトグル (畳める行を下に持つ work・flow・tickets・prs の節か Q&A の項目を下に持つ節、畳める行を下に持つ木の行)
//     の頭の行と、上の帯 (題と更新の時刻の行の下の 1 行に右寄せ) に、開け閉めのボタンをいつも出す (押す 1 手で効く)。字は
//     英語で、トグルと上の帯で同じ形に、ペインの幅によらず動詞ごとに束ねて「Expand [all] [1 level]」「Collapse [all] [1 level]」と出す (動詞は字
//     だけで、押せるのは all・1 level の 4 つ)。ヒントにボタンの全部の字 (「Expand all」「Collapse all」「Expand 1 level」「Collapse 1 level」) と、
//     何を開け閉めするかを出す。子のトグルの無いトグル (markdown・図などの節・畳める行の無い節・Q&A の項目・畳める行を下に持たない行) には出さない。
//     - all: そのトグルと、その下 (深さを問わず) の全部のトグルを開く・閉じる。上の帯は、全部の節と、その中の行・項目
//     - 1 level: Expand は、そのトグルと、直下の子のトグル (間に開け閉めの無い行を挟むときは、その下の一番近いトグル) を開き、
//       Collapse は直下の子のトグルを閉じる (そのトグルは今のまま)。孫より下は今のまま。上の帯は、全部の節を開く・閉じる (中の行と項目は今のまま)
//     - 置き場所: 節は題の後ろ (× の左)、木の行は ID・札・題・who・畳んだ行の PR の数の後ろに、右寄せで並べる。入らなければ次の行へ右寄せで回る
//       (題は縮んで折り返し、× は右上に留まる。畳んだ済んだ行 (1 行に収める行) は、題の箱に最低の幅 (fs(80)) を残して、入らなければボタンを次の
//       行へ回す)。組が 1 行に入らなければ、動詞の組ごとに次の行へ回る。
//     - 大きさ: トグルの行のボタンは panel の文字の % に従い、小さく出す節・行でも小さくしない (押せる大きさ。FOLD)。上の帯のボタンは「− % +」の
//       組と同じく % に従わない。
//     - 押しても、ボタンのあるトグルそのものは開け閉めしない (節の題を押したことにしない)。開け閉めしたものはユーザーの手の開け閉めとして覚え、
//       開いたトグルの 🔔 は消える。貼り付けた題の写しにも同じボタンを出し、写しのボタンを押すと、そのトグルの上の端が写しを貼っていた所に
//       来るまで送り戻す (上の「題の貼り付け」)。同じ id の行が木に 2 つあれば、どちらのボタンも同じトグル (同じ鍵) を開け閉めする。
//
// 文字の大きさ: どの role のペインも、上の行 (題・更新の時刻の行) の「− <今の %> +」で、panel (この mod) の文字だけを上げ下げする。
//   1 回で 10% ずつ、70%〜200%。% を押すと既定 (100%) に戻す (既定のときは押せない)。100% は、ここに書いた字の大きさの値
//   (本文 13・題 15・問いの題 14・節の題 13・markdown の本文 12・段の札 11・札 10・ボタン 12 など。この mod を書いたときの px) の
//   1.2 倍。字 (図の説明 caption も) と、字を囲む札・段の札・ボタンの高さ・余白・角が同じ倍率で変わる (済んだものは、そこから一回り
//   小さく出す。上の「済んだもの」の「小さく出す」)。変えないもの: カードと一覧の
//   余白・間、図そのもの (image の節の絵と marks。ペインの幅に合わせ、marks の label の字も図の倍率のまま)、「− % +」の
//   組 (いつも 100% の大きさ。押しても組の幅が変わらず、ボタンがポインタの下から動かないように)。markdown の中の見出し (#) の大きさは
//   TextView が決める (倍率に従うかは試していない。本文と箇条書きは親の字の大きさに従う)。
//   値は shared の "pjp-hub-panel.textPercent" (整数の %。名前は MOD から作るので、MOD を書き換えずに写した写しは本物と同じ値を、
//   MOD を写しの名前に書き換えた pjp-hub-panel-try などは写しの値を使う) に置く。どの space の panel も、後から開いた問いのペインも同じ
//   大きさで出て、herdr-app を上げ直しても残る (localStorage はペインの写しごとで、問いのペインは開くたびに新しい写しになるので
//   使わない)。数でない値は既定、範囲の外は端に寄せ、整数に丸めて出す。
//   アプリの zoom (settings.json の zoom・app.zoom_in) は端末もほかの mod も大きくするので使わない (panel の px もアプリの zoom には従う)。
//   キーでは変えない (Ctrl+= などはアプリの zoom のキー)。上の行の組は折り返さずに右上に留まり、ペインが狭いときは、左の欄の中で
//   更新の時刻が次の行へ回り、題は縮んで折り返す。上の帯のすぐ下の答えの欄の「入力欄に入れる」「送信」は、わけの字の横に入らなければ
//   次の行へ回り、2 つが並ばない幅では「送信」がさらに次の行へ回る (どちらも右寄せで、ボタンは縮めない)。
//
// 図の大きさと、大きく見る小窓:
//   panel のペインの図は、ペインの幅から一覧と節のカードの余白 (50 px) を引いた幅に合わせて縮め・大きくする (0.1〜2 倍。width と height の
//   比は保ち、marks も同じ倍率で置く)。ペインの境を動かすと追う。root の on_size_change の幅は、アプリの zoom (settings.json の zoom) を
//   掛けた後の logical px で、w()・h() に渡す px は zoom を掛ける前の px (描くと zoom 倍になる) なので、幅を settings().zoom で割って
//   から合わせる (herdr-app の release notes の図も width / settings().zoom。割らないと、zoom 1.4 で図が 1.4 倍に描かれ、ペインの端で
//   切れる)。図は panel の文字の % に従わない。2 倍で止めるのは、広いペイン (pane.zoom など) で図が縦に長くなり、ほかの節を押し出さないため。
//   図には pointer の形・hover・tooltip と、下の「クリックで拡大」の字を付ける。flow の marks の輪 (ring.svg) は、倍率を 2 の 1/4 乗の
//   刻みに丸めた大きさで描く (svg() は描く大きさごとに絵を作って持つので、ペインの境を動かしても作る絵の数を抑える。輪は矢印の中点を
//   通るように置くので、丸めても点は矢印に沿う)。
//   図をクリックすると、この mod を dialog の小窓 (窓の幅の 92%・高さの 90%) で開き、props.image に図の節を渡す。小窓は panel.json を
//   読まず見張らず、図の題・図 (marks も)・図の説明だけを出し、図を小窓の図の欄に縦横とも収める (0.1〜4 倍。欄の大きさも zoom で割る)。
//   地は theme の popover (herdr-app の dialog の mod と同じ)。閉じるのは Esc・「閉じる」・図の欄のクリック (ダブルクリックの 2 回目は
//   数えない。図をダブルクリックしても、開いた小窓がすぐ閉じない。外のクリックと Esc では herdr-app も閉じる)。開いたときに小窓の
//   handle に focus する (Esc を受けるため)。小窓に渡す図の節に bigMax (数) があれば、4 倍の代わりにその倍率まで大きくする (この mod が
//   ミニ絵を開くときに足す。panel.json の image の節には書かない)。開く mod の名前は MOD から取るので、写しを試すときは MOD を写しの名前に書き換える (書き
//   換えないと写しの図から本物の pjp-hub-panel の小窓が開く。shared の名前と ring.svg・copy.svg のパスも写しのものになる)。SVG の図を大きく
//   したときの細かさは herdr-app の画像の読み込み次第 (GPUI 本家の img() は、SVG を SVG の width・height の 2 倍で 1 回だけ絵にして、
//   引き伸ばして描く。それより大きく描くとにじむ)。
//
// panel.json の形:
//   { version, title, updated,
//     questions: [{ id, short, title, body (markdown), options: [{ label, desc, recommended, answer }] }],
//     sections: [
//       { type: "work", id, title, rows: [...], collapsed, done },   (チケット・進み具合・PR の木。行の形は上の「チケット・進み具合・PR の
//                                                                    木」、段の answer は上の「段の answer」)
//       { type: "qa", id, title, items: [{ id, q, at, a (markdown), open }], collapsed, done },   (ユーザーの問いと答え。上の「Q&A」)
//       { type: "markdown", id, title, text (リンクは上の「リンク」、絵だけの行は上の「ミニ絵」), collapsed, done },
//       { type: "flow", id, title, rows: [{ label, sub, steps: [{ label, state: "done"|"active"|"todo"|"blocked" }] }] },
//       { type: "tickets", id, title, rows: [{ id, title, url, status, note }] },   (チケットの一覧。上の「チケットと PR の一覧」)
//       { type: "prs", id, title, rows: [{ id, title, url, state, ci, note }] },    (PR の一覧)
//       { type: "image", id, title, src (下の「図の置き場所」の下のパス。例 "TKT-n/x.svg"), width, height, caption,
//         marks: [{ kind: "flow", x1, y1, x2, y2, speed, color }      (x1,y1 から x2,y2 へ一方向に流れる点。speed は px/s で、既定 40)
//                 | { kind: "pulse", x, y, w, h, radius, period, color } (点滅する枠。period は 1 往復のミリ秒で、既定 1600)
//                 | { kind: "dot", x1, y1, x2, y2, period, size, color }  (行って戻る点。period は 1 往復のミリ秒で、既定 2200)
//                 | { kind: "label", x, y, text, size, color }] } ] }   (period と speed の読み方は下の「marks の period」)
//   collapsed と done は、どの type の節にも書ける。collapsed が真なら初めに畳み、done が true なら済んだ節 (小さく出して初めに畳む)。
//   どちらも、初めの開け閉めの決まりは上の「済んだもの」の「節の初めの開け閉め」、その後の開け閉めは上の「開け閉めの覚え」。
//   marks の座標は画像の px (width・height と同じ空間) で、図と同じ倍率で置く。color は "#rrggbb" か
//   theme の名前 (accent・ok・warn・blocked・muted など)。width・height が数でない・0 以下なら 520×300 とみる。
//   図の置き場所: herdr-app の home の pjp-hub-panel-media/ (Windows は %USERPROFILE%\.config\herdr-app\pjp-hub-panel-media)。ミニ絵の図も同じ。
//   会話ごとにフォルダを切る (例 TKT-n/)。image() は home の外 (scratchpad など) を読めない。mod のフォルダには置かない
//   (dotfiles が配るフォルダで、書き換えると mod も読み直す)。src が "mods/" で始まれば home からのパスとして読む。
//   同じ名前で書き換えた図は描き直らない (herdr-app がパスで覚えている)。図を変えるときは名前を変える (例 x-2.svg)。
//   SVG の font-family は名前を引用符で囲む ('Yu Gothic UI', 'Meiryo UI', Meiryo, sans-serif)。囲まないと日本語を
//   混ぜた行が BIZ UDGothic などに落ち、~ が ‾ に、\ が ¥ に化ける。色は暗い theme 向きに描く (SVG は theme に従わない)。
//
// marks の period: pulse・dot の period は 1 往復のミリ秒 (秒で書かない。1.6 は 1.6 ms)。herdr-app の loop() (pulse・dot) と spin() (flow の
//   輪) は、数でない・有限でない・100 ms より短い・86400000 ms (24 時間) より長い period で投げ、panel の描き直し全体が落ちる (「This view could
//   not be re-rendered; showing the last version that worked」と出て、前に描けた版のまま。2026-12-10 に pulse の period 1.6 で起きた)。
//   bg・border_color・text_color も #rgb・#rrggbb・#rrggbbaa でない色で、child() も要素・字・数・真偽でない値で投げる。1 つの mark の誤りで
//   panel を描けなくしないよう、mark() は次のように読む:
//   - period: 数か数の字で 0 より大きければ 100〜86400000 に収める (1.6 は 100 ms の速い点滅になる。秒とみて 1000 倍にはしない)。無い・
//     数でない・有限でない・0 以下なら既定 (pulse 1600・dot 2200)
//   - flow の speed (px/s): 無い・数でない・有限でない・0 以下なら既定の 40。輪が 1 回りする ms を 100〜86400000 に収める
//   - color: 字でない色・# の後が 3・6・8 桁の 16 進でない色 (打ち間違えた #e5c07 など)・theme の名前で引いて色の字にならない名前は既定の色。
//     #rgba は #rrggbbaa に広げる
//   - label の text: 字・数・真偽は字にし、ほか (オブジェクトなど) は空の字
//   - オブジェクトでない mark・配列でない marks は描かない
//   - 字でない src は空の字 (図は出ない)
//   座標と大きさの数でない値は直さない (herdr-app は長さの NaN では投げず、mark がずれて出るだけ)。period の読み方 (既定・数の字・
//   100〜86400000) と speed の読み方 (既定・数の字) は pjp hub bake (dotfiles の nix/pkgs/pjp-tools/crates/pjp-hc-hub/src/bake.rs) と同じ
//   (輪の ms を収めるのは mod だけ。bake の flow は CSS の動きで、投げない)。bake は、100・86400000 にした period と、数でない・0 以下の
//   period・speed を既定にしたことを !! の行で知らせる (panel は知らせずに描く)。
//
// 答えの送り方: 問いの答えは問いの順に 1 つ 1 行にし、改行 (LF) でつないで 1 つの文にする。panel の答えの欄 (上の帯のすぐ下) にも、答えを
// 1 行ずつ出す。
//   - 「送信」(このペインで Enter も) と、段の answer (上の「段の answer」) の「送る」は、文を hc send で props.terminal の端末へ送る (hc() で
//     hc send -- <端末> <文> を 1 回打つ。-- は、- で始まる文を option に読ませないため)。hc が文を 1 回で貼り、少し間を置いて Enter を押す。
//     クリップボードは使わず、ペインのフォーカスも動かさない (ユーザーが別の space・tab にいても、画面を引き戻さない。問いのペインが送ったあとに
//     閉じたときの、キーボードの戻し方は頭の props の項)。改行を含む文が Claude Code の
//     入力欄に 1 つの入力として入るのは、hc が bracketed paste で貼ることを当てにしている (hc は、program が bracketed paste を求めていればそうする。
//     Claude Code は求める。渡らなければ、Claude Code は 1 行目で送ってしまう)。
//   - 「送信」を terminal.paste で貼ってから hc keys で Enter を押す形にしない: herdr-app の terminal.paste は端末に人が打った入力として渡り、
//     hc keys は人の入力から 3 秒の静けさを待つので、Enter が 3 秒ほど遅れる。貼る前の pane.focus も、別の space にいるユーザーを引き戻す。
//   - 送った文には <hc from=…> の札が付かず、ユーザーの発言と同じに届く。hc は送り手を、打った hc の環境の HC_TERMINAL_ID で見分け、送り手が
//     status を報せるエージェントの端末のときだけ札を付ける。mod の hc() は herdr-app (端末の外) の環境のまま hc を起こすので、送り手が無い
//     (herdr-app を hc の端末の中から起こしていれば別)。
//   - hc send は、端末のエージェントが人を待っている (status が blocked。許可・問いの画面) なら打たずに断る (終了コード 9。貼った字は画面に無視
//     されるか選択肢を選び、Enter は選ばれている選択肢を確定しうる)。確かめは打つ直前に hc の core の中でするので、mod は前に hc get を打たない。
//     blocked で断られたらそのわけを、ほかのわけで断られたら hc が stderr に出す error の message を出す。
//   - hc send は、人がその端末に打ちかけの文 (下書き) を残していれば、送られるか消されるまで待つ (人の最後のキーから最長 60 秒。下書きが無くても、
//     人が 3 秒以内にキーを押していれば 3 秒の間を置く)。hc は、最後の Enter (か Ctrl+C・Ctrl+U) の後に押された字を、画面によらず打ちかけと
//     数える (Backspace で減る)。確かめの画面にキーで答えた後・打った字を Esc で消した後なども、入力欄が空に見えて打ちかけになる。送るのが
//     4 秒 (SEND_SLOW_MS) を超えたら、わけと手 (入力欄の文を送るか消す。空なら、その端末で Enter を 1 回押す。どちらでも hc は待つのをやめて
//     送る) をわけの字に出す。herdr-app の hc() は 30 秒で hc を止めて投げるので、それより長く待つと止まる。止めたのが打つ前なら hc は打たないが、
//     打った後 (Enter の後にエージェントが動き出すのを待つ間) なら届いているので、「届いたか分からない」とわけを出す (hc を起こせずにすぐ
//     投げたときは「送れなかった」)。
//   - 「入力欄に入れる」(Enter は押さない) は、文を herdr-app の write_to_clipboard でクリップボードに入れ、props.terminal の端末にフォーカスを
//     移して 1 回で貼る (terminal.paste。キーボードのある端末に貼る)。貼る前に hc get --json で端末を見て、blocked ならクリップボードにも入れずに
//     止めてわけを出す (hc get を読めなければ止めない)。write_to_clipboard は、クリップボードを開けなくても投げずに herdr-app のログへ出すだけなので、
//     入れた後に read_from_clipboard で読み返し、同じ文 (CRLF は LF、NUL は空白とみる) でなければ、50 ms 待って 3 回まで入れ直す (クリップボードの
//     履歴などほかのアプリが、書き換えの直後に一瞬開いていることがある)。それでも違えば貼らずに止める (前からクリップボードにある字を貼らない)。
//   - 写しのペイン (まとめと問いのペインなど) が同時に送ると、送る文が重なる。送っている間 (「送信」も「入力欄に入れる」も) は shared の
//     "pjp-hub-panel.sendingUntil" (名前は MOD から作る) にこの時刻 (Date.now() の ms) までは送らないという値を置き、ほかの写しはその時刻まで
//     送らずにわけを出す。送り終えたら 0 に戻す (herdr-app が送る途中で落ちても、35 秒で送れるようになる。hc() が hc を止める 30 秒より長くし、
//     送る仕事の間に印が切れないようにする)。ID を写すボタン (上の「ID を写すボタン」) は、印のある間は写さない (写す側は印を置かない)。
// ファイルのフォルダを見張り、書き換わったら読み直す (version が変わったら、選んだものと段の確かめのわけの字を消す。押した印は段が同じなら残す。
// 開け閉めの覚えは残す)。

import { View, div, image, svg } from "gpui-kit";
import { writeTextFile } from "herdr"; // 節を消す印・段の押した印のファイル (panel.json の隣) を書く
import { v_flex, h_flex, TextView } from "gpui-base";
import { questionCount, openButtonPlan, ownPanesIn, newPaneAfter, splitArgs, shouldRefocus } from "./questions-pane.js"; // 問いを開くボタン
import { hc, run, props, theme, readTextFile, watchFolder, nextCommand, focused, panes, shared, setShared, settings, openOverlay, closeOverlay, appHome } from "herdr";

const MOD = "mods/pjp-hub-panel";
const NAME = MOD.slice(MOD.lastIndexOf("/") + 1); // この mod の名前
// この mod のペインか。写し (試しに置く pjp-hub-panel-try・mod.clone の pjp-hub-panel-copy など) は名前の後ろに -<何か> が付く
const isOwnMod = (name) => typeof name === "string" && (name === NAME || name.startsWith(`${NAME}-`));
const ROLES = ["summary", "questions"];
const MEDIA = "pjp-hub-panel-media"; // 図の置き場所。herdr-app の home の下で、mod のフォルダの外
const dirOf = (p) => p.replace(/[\\/][^\\/]*$/, "");
// #rrggbb に不透明度 (16 進の 2 桁) を足す。ほかの形 (#rgb・#rrggbbaa) は足すと色にならないので null (塗らない)
const withAlpha = (color, aa) => (/^#[0-9a-fA-F]{6}$/.test(color ?? "") ? `${color}${aa}` : null);
// panel の文字の大きさ (上の行の -・%・+)。shared に整数の % で置き、どの写しも同じ大きさで出す
const ZOOM_KEY = `${NAME}.textPercent`;
const ZOOM = { def: 100, min: 70, max: 200, step: 10 };
const TEXT_BASE = 1.2; // 100% の倍率。字の大きさの値 (本文 13 など。この mod を書いたときの px) の 1.2 倍で出す
// shared の値を % にする。数でない (無い・文字・NaN・Infinity) は既定、範囲の外は端へ寄せ、整数に丸める
const zoomOf = (v) => (typeof v === "number" && Number.isFinite(v) ? Math.min(ZOOM.max, Math.max(ZOOM.min, Math.round(v))) : ZOOM.def);
// 1 刻み上げた (dir が 1)・下げた (-1) %。刻みの途中の値 (105 など) からは次の刻み (110・100) へ
const zoomStep = (z, dir) =>
  dir > 0 ? Math.min(ZOOM.max, (Math.floor(z / ZOOM.step) + 1) * ZOOM.step) : Math.max(ZOOM.min, (Math.ceil(z / ZOOM.step) - 1) * ZOOM.step);
// 既定の倍率だけを掛けた大きさ (panel の % に従わない)。「− % +」の組に使い、押しても組の幅と高さが変わらず、ボタンがポインタの下から動かない
const atBase = (n) => Math.round(n * TEXT_BASE * 10) / 10;
const BAR_H = atBase(22) + 4; // 「− % +」の組の高さ (区切りの高さに、内の余白と枠の上下 1 px ずつを足したもの)
// 図の倍率。panel のペインの図は、ペインの幅から pad (一覧の p(12) の左右と、節のカードの p(12) の左右・枠 1 px の左右) を引いた幅に
// 合わせる。大きくするのは max 倍まで (広いペインで図が縦に長くなり、ほかの節を押し出さないように。もっと大きく見るのは小窓)。
// min は、とても狭いペインでも 0 や負の大きさを渡さないための下限
const PIC = { min: 0.1, max: 2, pad: 24 + 26 };
// 図を大きく見る小窓。窓に対する割合の dialog で開き、図は小窓の図の欄に縦横とも収める (max 倍まで)
const BIG = { kind: "dialog", width: 0.92, height: 0.9, max: 4 };
const BIG_FAIL = "図を大きく見られない"; // 小窓を開けなかったときのわけの頭
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
// 図の幅・高さ。数でない・0 以下は既定 (520×300)
const sizeOr = (v, d) => (typeof v === "number" && Number.isFinite(v) && v > 0 ? v : d);
// dotfiles-ref.LINT.IfChange(marks-period)
// 図の marks の数の欄 (speed・period)。数か数の字 (pjp hub bake と同じく、数の字も数とみる) で、有限で 0 より大きければその数、ほか
// (無い・数でない・有限でない・0 以下) は既定 d
const positiveOr = (v, d) => {
  const n = typeof v === "string" && v.trim() !== "" ? Number(v) : v;
  return typeof n === "number" && Number.isFinite(n) && n > 0 ? n : d;
};
// herdr-app の loop()・spin() に渡す period (ms)。どちらも数でない・有限でない・100 ms より短い・86400000 ms (24 時間) より長い period で投げ、
// panel の描き直し全体が落ちるので、positiveOr で読み、100〜86400000 に収める (頭のコメントの「marks の period」)
const PERIOD = { min: 100, max: 86400000 };
const periodOr = (v, d) => clamp(positiveOr(v, d), PERIOD.min, PERIOD.max);
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-hc-hub/src/bake.rs:marks-period, nix/files/claude/skills/pjp-hc-hub/references/panel-figures.md:marks-period)
// dotfiles-ref.LINT.IfChange(marks-color)
// herdr-app の bg・border_color・text_color が受ける色 (#rgb・#rrggbb・#rrggbbaa)。#rgba は #rrggbbaa に広げ、ほかの形 (桁の違う #… など。
// herdr-app は投げる) は null
const hexColor = (s) => {
  if (/^#(?:[0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(s)) return s;
  const m = /^#([0-9a-f])([0-9a-f])([0-9a-f])([0-9a-f])$/i.exec(s);
  return m ? `#${m[1]}${m[1]}${m[2]}${m[2]}${m[3]}${m[3]}${m[4]}${m[4]}` : null;
};
// dotfiles-ref.LINT.ThenChange(nix/pkgs/pjp-tools/crates/pjp-hc-hub/src/bake.rs:marks-color, nix/files/claude/skills/pjp-hc-hub/references/panel-figures.md:marks-color)
// アプリの zoom (settings.json の zoom)。読めない・数でない・0 以下は 1。on_size_change の大きさは zoom を掛けた後の logical px で、
// w()・h() に渡す px は zoom を掛ける前の px (描くと zoom 倍になる) なので、大きさを zoom で割ってから図の倍率を決める
const appZoom = () => {
  let z;
  try {
    z = settings()?.zoom;
  } catch {
    z = undefined;
  }
  return typeof z === "number" && Number.isFinite(z) && z > 0 ? z : 1;
};
// 大きく見る小窓に渡された図 (props.image)。オブジェクトでなければ null (ふつうの panel)
const bigOf = (p) => (p?.image && typeof p.image === "object" && !Array.isArray(p.image) ? p.image : null);

// ---- 節を消す印・リンク・チケットと PR の一覧 (頭のコメントの「節を消す印」「リンク」「チケットと PR の一覧」) ----
// 印のファイル: panel.json の隣に、名前の末尾の .json を .dismiss.json に替えて置く (.json で終わらなければ足す)
const dismissPathOf = (file) => file.replace(/(\.json)?$/i, ".dismiss.json");
const baseName = (p) => p.replace(/^.*[\\/]/, "");
// 消す印を付けられる節の名前。id が空でない文字列の節だけ (印のファイルの dismissed の行も同じ形で読む)
const markKey = (s) => (typeof s?.id === "string" && s.id !== "" ? s.id : null);
// 値を字にする (無い・null は空の字)
const str = (v) => (v == null ? "" : typeof v === "string" ? v : String(v));
// キーを並べ替えた JSON の字。キーの順と空白によらず panel.json の中身を比べるため (ConvertTo-Json の @{} はキーの順が書くたびに替わりうる)
const canon = (v) =>
  Array.isArray(v)
    ? `[${v.map(canon).join(",")}]`
    : v !== null && typeof v === "object"
      ? `{${Object.keys(v)
          .sort()
          .map((k) => `${JSON.stringify(k)}:${canon(v[k])}`)
          .join(",")}}`
      : (JSON.stringify(v) ?? "null");
// panel.json の中身の指紋 (canon の字の cyrb53。53 bit を 16 進で)。印を付けたときと今とで、中身が変わったかを比べるだけに使う
const fingerprint = (data) => {
  const s = canon(data);
  let h1 = 0xdeadbeef;
  let h2 = 0x41c6ce57;
  for (let i = 0; i < s.length; i++) {
    const ch = s.charCodeAt(i);
    h1 = Math.imul(h1 ^ ch, 2654435761);
    h2 = Math.imul(h2 ^ ch, 1597334677);
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507);
  h1 ^= Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507);
  h2 ^= Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return (4294967296 * (2097151 & h2) + (h1 >>> 0)).toString(16);
};
// 印のファイルの中身 (id → 印)。無い・読めない・形の違うものは印の無いものとみる (次に書くときに正しい形で書き直る)
const parseMarks = (text) => {
  const marks = new Map();
  let o = null;
  try {
    o = text == null ? null : JSON.parse(text);
  } catch {
    o = null;
  }
  for (const e of Array.isArray(o?.dismissed) ? o.dismissed : []) {
    const id = markKey(e);
    if (id == null || marks.has(id)) continue;
    // 項目の印 (Q&A の節の項目) は、どの節の項目かの section を持つ。節の印は持たない (持たないまま書き戻す)
    const m = { id, title: str(e.title), at: str(e.at), base: str(e.base) };
    if (typeof e.section === "string") m.section = e.section;
    marks.set(id, m);
  }
  return marks;
};
const marksJson = (file, marks) => `${JSON.stringify({ file: baseName(file), dismissed: [...marks.values()] }, null, 2)}\n`;
// http・https の URL (host のあるもの) ならその字 (前後の空白を除く)、ほかは null。user@host の形・空白や制御文字を含むものも null。
// リンクと一覧の行の url は、これを通ったものだけを開く
const webUrl = (v) => {
  if (typeof v !== "string") return null;
  const u = v.trim();
  return /^https?:\/\/[^\s/?#@\\]+(?:[/?#]\S*)?$/i.test(u) && !/[\u0000-\u001f\u007f]/.test(u) ? u : null;
};
// 状態の札の色 (colors() か theme() の名前)。知らない値は muted
const TICKET_COLOR = { todo: "muted", "in progress": "working", "in review": "accent", done: "ok", canceled: "dim", cancelled: "dim", blocked: "blocked" };
const PR_COLOR = { open: "ok", draft: "muted", merged: "ansi5", closed: "blocked" };
const CI_CHIP = { pass: ["ok", "CI ✓"], fail: ["blocked", "CI ✗"], pending: ["working", "CI …"] };

// ---- チケット・進み具合・PR の木 (頭のコメントの「チケット・進み具合・PR の木」) ----
// indent: 線を引いて字下げする段の数 (それより深い行は、その段と同じ字下げ)。gap: 兄弟の行の間 (px。一覧の行の間と同じく % に従わない)
const TREE = { indent: 3, gap: 8 };
const CLOSED_STATUS = new Set(["done", "canceled", "cancelled"]); // 初めに畳んでよい status (小文字にして比べる)
const PR_ORDER = ["open", "draft", "merged", "closed"]; // 畳んだ行に足す PR の数の並び (知らない state はこの後ろ)
const DONE_PR = new Set(["merged", "closed"]); // 済んだ PR の state (小文字にして比べる。頭のコメントの「済んだもの」)
// 済んだもの (頭のコメントの「済んだもの」) を小さく出す寸法。text は字の大きさの値に掛ける倍率 (整数に丸め、min より小さくしない)、box は
// 字を囲む札・段の札と、× と ID を写すボタンの高さ・余白・角に掛ける倍率、gap は小さく出す行どうしの間 (px。行の間と同じく % に従わない)、
// pad は done の節のカードの上下の余白 (px。カードの余白と同じく % に従わない。左右は図の幅の計算 (PIC.pad) と合わせて変えない)
const DONE = { text: 0.8, min: 9, box: 0.7, gap: 3, pad: 6 };
// 題の貼り付け (頭のコメントの「題の貼り付け」)。px は w()・h() と同じ (zoom を掛ける前)。list: 一覧の内の余白と節の間 (一覧の p と gap)、
// card: 節のカードの左右の余白 (px)、sec・secDone・qa・row: 写しの題の上下の余白 (節・済んだ節・Q&A の項目・木の行)、
// bar: スクロールのつまみの幅・右の空き・いちばん短い長さ
const PIN = { list: 12, gap: 10, card: 12, sec: 6, secDone: 3, qa: 5, row: 3, bar: { w: 6, right: 3, min: 24 } };
// 形の違う行・段 (null・数・文字・配列) は中身の無いものとみる
const objOr = (v) => (v !== null && typeof v === "object" && !Array.isArray(v) ? v : {});
const listOf = (v) => (Array.isArray(v) ? v : []);
// 段の answer (頭のコメントの「段の answer」)。空白だけでない 1 行の字 (改行・制御文字を含まない) ならその字のまま、ほかは null (押せない段)
const answerOf = (v) => (typeof v === "string" && v.trim() !== "" && !/[\u0000-\u001f\u007f\u0085\u2028\u2029]/.test(v) ? v : null);
// 段の札 (step) に渡す形。label は字にする (形の違う段でも落ちない)。answer は押せる字か null
const stepOf = (v) => {
  const o = objOr(v);
  return { label: o.label == null ? "" : str(o.label), state: o.state, answer: answerOf(o.answer) };
};
// 木の行の名前 (開け閉めを覚える鍵と、押した印の row)。行の id (数なら字にしたもの)。id の無い・空の行は木の中の位置 (path。rows の何番目から
// children の何番目へ、0 から数えて . でつないだ字) の頭に "@" を付けたもの
const rowName = (r, path) => {
  const rid = str(r.id);
  return rid !== "" ? rid : `@${path}`;
};
// 行の種類。無い・空は ticket、知らない値は item (大文字小文字を問わない)
const kindOf = (r) => {
  const k = str(r.kind).trim().toLowerCase();
  return k === "" ? "ticket" : k === "ticket" || k === "pr" ? k : "item";
};
const prStateOf = (r) => str(r.state).trim();
// 下 (自分の steps と、深さを問わず children) に動いているもの (active か blocked の段・open か draft の PR) があるか。
// 段の state は段の札 (step) と同じく字のまま比べ、PR の state は札の色と同じく大文字小文字を問わない
const isMoving = (r) =>
  listOf(r.steps).some((st) => {
    const s = objOr(st).state;
    return s === "active" || s === "blocked";
  }) ||
  listOf(r.children).some((ch) => {
    const o = objOr(ch);
    return (kindOf(o) === "pr" && ["open", "draft"].includes(prStateOf(o).toLowerCase())) || isMoving(o);
  });
// 済んだ行 (頭のコメントの「済んだもの」): ticket は status が Done か Canceled (CLOSED_STATUS)、pr は state が merged か closed、item (知らない
// kind も) は段が 1 つ以上あって全部 done (段の札と同じく字のまま比べる) で、どれも下に動いているもの (isMoving) が無い。isMoving は下を深さを
// 問わずたどるので、済んだ字の行だけで引く
const isDoneRow = (r) => {
  const kind = kindOf(r);
  let done;
  if (kind === "ticket") done = CLOSED_STATUS.has(str(r.status).trim().toLowerCase());
  else if (kind === "pr") done = DONE_PR.has(prStateOf(r).toLowerCase());
  else {
    const steps = listOf(r.steps);
    done = steps.length > 0 && steps.every((st) => objOr(st).state === "done");
  }
  return done && !isMoving(r);
};
// 下 (深さを問わず) の PR を state ごとに数える。鍵は小文字にした state で、字は初めに出てきたもの。出てきた順に並ぶ
const tallyPrs = (r, out = new Map()) => {
  for (const ch of listOf(r.children)) {
    const o = objOr(ch);
    if (kindOf(o) === "pr") {
      const st = prStateOf(o);
      const k = st.toLowerCase();
      const e = out.get(k);
      if (e) e.n++;
      else out.set(k, { label: st, n: 1 });
    }
    tallyPrs(o, out);
  }
  return out;
};
// 畳んだ行に足す字 (「PR 2 本 merged・1 本 closed」)。PR が無ければ空の字
const prSummary = (r) => {
  const t = tallyPrs(r);
  if (t.size === 0) return "";
  const keys = [...PR_ORDER.filter((k) => t.has(k)), ...[...t.keys()].filter((k) => k !== "" && !PR_ORDER.includes(k)), ...(t.has("") ? [""] : [])];
  return `PR ${keys.map((k) => (k === "" ? `${t.get(k).n} 本` : `${t.get(k).n} 本 ${t.get(k).label}`)).join("・")}`;
};

// ---- 段の押した印 (頭のコメントの「段の answer」) ----
// 押した印のファイル: panel.json の隣に、名前の末尾の .json を .steps.json に替えて置く (.json で終わらなければ足す)
const stepsPathOf = (file) => file.replace(/(\.json)?$/i, ".steps.json");
// 押した印の鍵 (work の節の id・行の名前・段の label・answer の組)
const pressKey = (section, row, label, answer) => [section, row, label, answer].join("\u0000");
// 押した印のファイルの中身 (鍵 → 印)。無い・読めない・形の違うもの (section・row・label が字でない・answer が押せる字でない) は印の無いものと
// みる (次に書くときに正しい形で書き直る)。sent は true のときだけ true。同じ鍵の印が 2 つあれば前のもの
const parsePresses = (text) => {
  const marks = new Map();
  let o = null;
  try {
    o = text == null ? null : JSON.parse(text);
  } catch {
    o = null;
  }
  for (const v of Array.isArray(o?.pressed) ? o.pressed : []) {
    const e = objOr(v);
    const { section, row, label, answer } = e;
    if (typeof section !== "string" || typeof row !== "string" || typeof label !== "string" || answerOf(answer) == null) continue;
    const k = pressKey(section, row, label, answer);
    if (!marks.has(k)) marks.set(k, { section, row, label, answer, at: str(e.at), sent: e.sent === true });
  }
  return marks;
};
const pressJson = (file, marks) => `${JSON.stringify({ file: baseName(file), pressed: [...marks.values()] }, null, 2)}\n`;
// 押した印を外すかを決めるときの、panel.json にある押せる段の鍵 (work の節の木を深さを問わずたどる。行の名前は木を描くときと同じ)
const liveSteps = (secs) => {
  const keys = new Set();
  const walk = (sec, rows, path) =>
    listOf(rows).forEach((v, i) => {
      const r = objOr(v);
      const p = path === "" ? String(i) : `${path}.${i}`;
      const row = rowName(r, p);
      for (const st of listOf(r.steps)) {
        const { label, answer } = stepOf(st);
        if (answer != null) keys.add(pressKey(sec, row, label, answer));
      }
      walk(sec, r.children, p);
    });
  for (const s of secs) if (s?.type === "work") walk(markKey(s) ?? "", s.rows, "");
  return keys;
};

// 印のファイルの種類 (節を消す印と、段の押した印)。what はわけの頭に出す名前、pathOf は panel.json のパスから印のファイルのパス、parse は中身の
// 字 (無ければ null) から印 (鍵 → 印)、json は印から書く字
const DISMISS = { what: "消す印", pathOf: dismissPathOf, parse: parseMarks, json: marksJson };
const PRESS = { what: "押した印", pathOf: stepsPathOf, parse: parsePresses, json: pressJson };

// ---- 答えの送り方 (頭のコメントの「答えの送り方」) ----
// 送っている印: shared に、この時刻 (Date.now() の ms) まで、ほかの写しのペインは送らない、という値を置く (送り終えたら 0)。写しのペイン (まとめと
// 問いのペインなど) が同時に送ると、送る文が重なる (「入力欄に入れる」はクリップボードも取り合う)。herdr-app が送る途中で落ちても、時刻を過ぎれば
// 送れる。長さは、herdr-app の hc() が hc を止めるまでの 30 秒より長くする (送る仕事の間に印が切れない)。ID を写すボタン (copyId) は、この印の
// ある間は写さない (写す側は印を置かない)
const SEND_KEY = `${NAME}.sendingUntil`;
const SEND_LOCK_MS = 35000;
// 端末のエージェントが人を待っている (blocked) ので送らなかったときのわけ
const blockedMsg = (term) => `端末 ${term} が確かめの画面で止まっている (blocked)。端末で答えてから送る`;
// 断った hc の結果 (exec と同じ形) から、わけを読む。hc は失敗を {error: {kind, message, hint}} の JSON で stderr に出す (hint は CLI 向けの
// 手 (hc read …) なので使わない)。JSON でなければ stderr の字、空なら終了コード
const hcFailure = (r) => {
  const text = String(r?.stderr ?? "").trim();
  try {
    const e = JSON.parse(text)?.error;
    if (e && typeof e === "object") {
      const message = typeof e.message === "string" ? e.message.trim() : "";
      return { kind: typeof e.kind === "string" ? e.kind : null, why: message || text };
    }
  } catch {
    // JSON でない
  }
  return { kind: null, why: text || `終了コード ${r?.code}` };
};
// クリップボードの字を比べる形にする。GPUI の write_to_clipboard は NUL を空白にして入れ、版によっては改行を CRLF に替えて入れる
const clipForm = (s) => String(s).replace(/\0/g, " ").replace(/\r\n/g, "\n");
// 「入力欄に入れる」で、入れた字を読み返して違ったときに入れ直す回数と間 (ms)。クリップボードの履歴などほかのアプリが、書き換えの直後に
// クリップボードを一瞬開いていることがある
const CLIP_TRIES = 3;
const CLIP_RETRY_MS = 50;
// 送信 (hc send) がこれより長くかかったら (ms)、hc が端末の打ちかけの文を待っているかもしれないので、わけと手を出す (ふつうは 1 秒ほどで済み、
// 人がキーを押した後に hc が置く間は 3 秒)。hc() がこれより後に投げたら、herdr-app の 30 秒の打ち切りとみる (hc を起こせないときは、すぐ投げる)
const SEND_SLOW_MS = 4000;
// hc が端末の打ちかけの文を待っているときの、わけと手 (頭のコメントの「答えの送り方」)
const draftHint = (term) =>
  `端末 ${term} に打ちかけの文があると、hc はそれが送られるか消されるまで待つ (確かめの画面にキーで答えた後などは、入力欄が空でも打ちかけとみる)。` +
  "入力欄の文を送るか消す。空なら、その端末で Enter を 1 回押す";
// hc get --json の出力から、端末のエージェントが人を待っている (status が blocked。許可・問いの画面) かを読む。status は平らな字でも
// { state, … } の形でも読む (pjp-spaces と同じ)。読めなければ false
const blockedOf = (out) => {
  try {
    const j = JSON.parse(out);
    return (typeof j?.status === "string" ? j.status : j?.status?.state) === "blocked";
  } catch {
    return false;
  }
};

// ---- 問いを開くボタン (頭のコメントの「問いを開くボタン」) ----
// 割った後に新しいペインを panes() で探す間 (ms) と回数 (0.1 秒ごとに 3 秒まで)
const OPEN_POLL_MS = 100;
const OPEN_TRIES = 30;

// ---- ID を写すボタン (頭のコメントの「ID を写すボタン」) ----
// 写せた ✓・写さなかった ✗ を出しておく長さ (ms)
const COPY_MARK_MS = 1500;
// ボタンのアイコン (この mod のフォルダの SVG。字の色で塗る)。MOD から作るので、MOD を書き換えた写しは写しのフォルダのものを読む
const COPY_ICON = `${MOD}/copy.svg`;

// ---- Q&A (頭のコメントの「Q&A」) ----
// Q&A の節の項目。形の違う項目 (null・数など) は中身の無い項目とみる。i は items の中の位置 (id の無い項目の鍵と、初めの開け閉めに使う)
const qaItemsOf = (s) => listOf(s?.type === "qa" ? s.items : null).map((v, i) => ({ it: objOr(v), i }));
// 印を外すかを決めるときの、panel.json にある id (節の id と、Q&A の節の項目の id)
const liveIds = (secs) => {
  const ids = new Set();
  for (const s of secs) {
    const k = markKey(s);
    if (k != null) ids.add(k);
    for (const { it } of qaItemsOf(s)) {
      const ik = markKey(it);
      if (ik != null) ids.add(ik);
    }
  }
  return ids;
};
// markdown として出す文 (markdown の節の text と、Q&A の節の項目の a)。ミニ絵の図を確かめるのに使う
const markdownTexts = (secs) => {
  const out = [];
  for (const s of secs) {
    if (s?.type === "markdown" && typeof s.text === "string") out.push(s.text);
    for (const { it } of qaItemsOf(s)) if (typeof it.a === "string") out.push(it.a);
  }
  return out;
};

// ---- 開け閉めの覚え (頭のコメントの「開け閉めの覚え」) ----
// 控えのファイル: panel.json の隣に、名前の末尾の .json を .view.json に替えて置く (.json で終わらなければ足す)
const viewPathOf = (file) => file.replace(/(\.json)?$/i, ".view.json");
// 控えに残す行の上限。超えたら、panel.json に無いトグルの行を、控えに入った順に外す
const VIEW_CAP = 500;
// 閉じたまま中身が変わったトグルの印。Windows の herdr-app は、mod の字体に無い絵文字を OS の絵文字の字体 (Segoe UI Emoji) で引き当てて出す
// (pjp-spaces の 🌱・🗑️・🎬 と同じ)。豆腐になる版に当たったら、この字を ● などに替える (ほかに直す所は無い)
const NEW_MARK = "🔔";
// 印の字の大きさ (fs に渡す値)。小さく出す節・行でも小さくしない (読めるように)
const NEW_SIZE = 12;
// 開け閉めのボタン (頭のコメントの「開け閉めの覚え」の「開け閉めのボタン」)。h・px・text・r: ボタンの高さ・左右の余白・字・角 (トグルの行は fs、
// 上の帯は atBase に渡す値。小さく出す節・行でも小さくしない)
const FOLD = { h: 17, px: 5, text: 10, r: 4 };
// トグルの鍵: 種類 (s: 節・r: 木の行・q: Q&A の項目)・節の名前・行か項目の名前 (節は空の字) の組
const toggleKey = (kind, sec, sub = "") => `${kind}\u0000${sec}\u0000${sub}`;
// id の無いものの名前に足す数: 同じ字が、その並びの前に何回出たか (並びごとに作る)
const counter = () => {
  const seen = new Map();
  return (s) => {
    const n = seen.get(s) ?? 0;
    seen.set(s, n + 1);
    return n;
  };
};
// 節の名前 (sections の位置ごと)。id (空でない字) か、id の無い節は "@<type>:<title>#<前の id の無い節に同じ type と title が出た回数>"
// (前に節を足しても、題が同じでなければずれない)
const sectionNames = (secs) => {
  const k = counter();
  return secs.map((s) => {
    const id = markKey(s);
    if (id != null) return id;
    const t = `${str(s?.type)}:${str(s?.title)}`;
    return `@${t}#${k(t)}`;
  });
};
// 木の行の名前 (行の位置 path → 名前)。id (数なら字にしたもの) か、id の無い行は "@<親の行の名前>/<title>#<同じ親の下で前に同じ title が
// 出た回数>" (根の行の親の名前は空の字)。段の押した印の row (rowName) とは別 (印の row は位置のまま)
const rowToggleNames = (rows) => {
  const out = new Map();
  const walk = (list, path, parent) => {
    const k = counter();
    listOf(list).forEach((v, i) => {
      const r = objOr(v);
      const p = path === "" ? String(i) : `${path}.${i}`;
      const rid = str(r.id);
      const name = rid !== "" ? rid : `@${parent}/${str(r.title)}#${k(str(r.title))}`;
      out.set(p, name);
      walk(r.children, p, name);
    });
  };
  walk(rows, "", "");
  return out;
};
// 平らな並び (flow・tickets・prs) の行の名前 (位置 "0"・"1"… → 名前)。id (数なら字にしたもの) か、id の無い行は "@<題>#<前に同じ題が出た回数>"
const flatRowToggleNames = (rows, titleOf) => {
  const out = new Map();
  const k = counter();
  listOf(rows).forEach((v, i) => {
    const r = objOr(v);
    const rid = str(r.id);
    const t = titleOf(r);
    out.set(String(i), rid !== "" ? rid : `@${t}#${k(t)}`);
  });
  return out;
};
// Q&A の項目の名前 (items の位置ごと)。id (空でない字) か、id の無い項目は "@<q>#<前に同じ q が出た回数>"
const qaToggleNames = (items) => {
  const k = counter();
  return items.map(({ it }) => markKey(it) ?? `@${str(it.q)}#${k(str(it.q))}`);
};
// 開け閉めの印を出す木の行か (steps・children・note (空白だけを除く) のどれかを持つ行。kind は問わない)
const foldableRow = (r) => listOf(r.steps).length > 0 || listOf(r.children).length > 0 || str(r.note).trim() !== "";
// 開け閉めの印を出す flow の行か (steps を 1 つ以上持つ行)・済んだ flow の行か (steps が 1 つ以上あって全部 done)
const foldableFlowRow = (r) => listOf(r.steps).length > 0;
const isDoneFlowRow = (r) => {
  const steps = listOf(r.steps);
  return steps.length > 0 && steps.every((st) => objOr(st).state === "done");
};
// 開け閉めの印を出す一覧 (tickets・prs) の行か (空白だけでない note を持つ行)・済んだ一覧の行か
const foldableListRow = (r) => str(r.note).trim() !== "";
const isDoneListRow = (type, r) =>
  type === "tickets" ? CLOSED_STATUS.has(str(r.status).trim().toLowerCase()) : DONE_PR.has(prStateOf(r).toLowerCase());
// 初めて出るトグルの開け閉め (初めの形)。節: done が true か collapsed が真なら畳む。行: 済んだ行を畳む。Q&A の項目: open が
// boolean ならそれ、ほかは items の 1 つ目 (i が 0) だけを開く
const sectionOpenByDefault = (s) => !(s.done === true || !!s.collapsed);
const rowOpenByDefault = (r) => !isDoneRow(r);
const flowOpenByDefault = (r) => !isDoneFlowRow(r);
const listRowOpenByDefault = (type, r) => !isDoneListRow(type, r);
const qaOpenByDefault = (it, i) => (typeof it.open === "boolean" ? it.open : i === 0);
// 🔔 で比べる節の中身: 開け閉めの欄 (collapsed・done と、Q&A の節の項目の open) を除いたもの
const sectionContent = (s) => {
  const { collapsed: _c, done: _d, ...rest } = s;
  if (rest.type === "qa" && Array.isArray(rest.items)) {
    rest.items = rest.items.map((v) => {
      if (v === null || typeof v !== "object" || Array.isArray(v)) return v;
      const { open: _o, ...o } = v;
      return o;
    });
  }
  return rest;
};
// panel.json (data) のトグルの木。roots は節の鍵の並び、nodes は鍵 → { kind, sec, sub, def: 初めの形で開くか, fp: 🔔 で比べる中身の指紋,
// kids: 直下の子の鍵, anon: id の無いトグルか, slot: 位置 (節は sections の、項目は items の、flow・一覧の行は rows の何番目か。木の行は行の位置 path),
// tf: 題の指紋 (節は type と title、木の行と一覧の行は title、flow の行は label、項目は q) }。anon・slot・tf は、id の無いトグルの鍵が替わったとき
// (id が付いた・題が変わった) に、前の鍵の覚えを引き継ぐのに使う (settleView)。子は、節には畳める行 (work・flow・tickets・prs。work で開け閉めの印の
// 無い行の下は、その下の一番近い畳める行) か Q&A の項目、木の行には同じく一番近い畳める子孫の行。同じ鍵が 2 つあれば (同じ id の行) 1 つにまとめ、
// 中身を並べて指紋にし、子も合わせる。secNames は sections の位置ごとの節の名前、rowNames は節の名前 → 行の名前 (work は rowToggleNames、
// flow・tickets・prs は flatRowToggleNames)、qaNames は節の名前 → 項目の名前の並び (items の位置ごと)
const toggleTree = (data) => {
  const secs = Array.isArray(data?.sections) ? data.sections : [];
  const nodes = new Map();
  const parts = new Map();
  const roots = [];
  const add = (kind, sec, sub, def, content, parent, anon, slot, title) => {
    const key = toggleKey(kind, sec, sub);
    if (!nodes.has(key)) {
      nodes.set(key, { kind, sec, sub, def, fp: "", kids: [], anon, slot, tf: fingerprint(title) });
      parts.set(key, []);
      if (parent == null) roots.push(key);
    }
    parts.get(key).push(content);
    if (parent != null && parent !== key) {
      const kids = nodes.get(parent).kids;
      if (!kids.includes(key)) kids.push(key);
    }
    return key;
  };
  const secNames = sectionNames(secs);
  const rowNames = new Map();
  const qaNames = new Map();
  secs.forEach((v, i) => {
    const s = objOr(v);
    const sn = secNames[i];
    const skey = add("s", sn, "", sectionOpenByDefault(s), sectionContent(s), null, markKey(s) == null, String(i), [str(s.type), str(s.title)]);
    if (s.type === "work") {
      const names = rowToggleNames(s.rows);
      rowNames.set(sn, names);
      const walk = (list, path, parent) =>
        listOf(list).forEach((rv, ri) => {
          const r = objOr(rv);
          const p = path === "" ? String(ri) : `${path}.${ri}`;
          if (foldableRow(r)) walk(r.children, p, add("r", sn, names.get(p), rowOpenByDefault(r), r, parent, str(r.id) === "", p, str(r.title)));
          else walk(r.children, p, parent);
        });
      walk(s.rows, "", skey);
    } else if (s.type === "flow") {
      const names = flatRowToggleNames(s.rows, (r) => str(r.label));
      rowNames.set(sn, names);
      listOf(s.rows).forEach((rv, ri) => {
        const r = objOr(rv);
        if (!foldableFlowRow(r)) return;
        const p = String(ri);
        add("r", sn, names.get(p), flowOpenByDefault(r), r, skey, str(r.id) === "", p, str(r.label));
      });
    } else if (s.type === "tickets" || s.type === "prs") {
      const names = flatRowToggleNames(s.rows, (r) => str(r.title));
      rowNames.set(sn, names);
      listOf(s.rows).forEach((rv, ri) => {
        const r = objOr(rv);
        if (!foldableListRow(r)) return;
        const p = String(ri);
        add("r", sn, names.get(p), listRowOpenByDefault(s.type, r), r, skey, str(r.id) === "", p, str(r.title));
      });
    } else if (s.type === "qa") {
      const items = qaItemsOf(s);
      const names = qaToggleNames(items);
      qaNames.set(sn, names);
      items.forEach(({ it, i: at }, j) =>
        add("q", sn, names[j], qaOpenByDefault(it, at), { q: it.q, a: it.a, at: it.at }, skey, markKey(it) == null, String(at), str(it.q)),
      );
    }
  });
  for (const [key, n] of nodes) {
    const ps = parts.get(key);
    n.fp = fingerprint(ps.length === 1 ? ps[0] : ps);
  }
  return { data, roots, nodes, secNames, rowNames, qaNames };
};
// 控えのファイルの中身 (鍵 → { kind, sec, sub, open, user, seen, at, t, gone })。user はユーザーの手 (▸ の押下・開け閉めのボタン) で開け閉め
// したか、seen は開いて見えていないトグルの見た中身の指紋 (開いて見えているトグルは null)。at・t は id の無いトグルだけが持つ位置と題の指紋
// (toggleTree の slot・tf)、gone は id の無いトグルが panel.json から消えた印 (settleView)。無い・読めない・形の違う行は無いものとみる (次に書く
// ときに正しい形で書き直る)。同じ鍵の行が 2 つあれば前のもの
const parseView = (text) => {
  const out = new Map();
  let o = null;
  try {
    o = text == null ? null : JSON.parse(text);
  } catch {
    o = null;
  }
  for (const v of Array.isArray(o?.toggles) ? o.toggles : []) {
    const e = objOr(v);
    if (typeof e.section !== "string" || typeof e.open !== "boolean") continue;
    const row = typeof e.row === "string" ? e.row : null;
    const item = typeof e.item === "string" ? e.item : null;
    if (row != null && item != null) continue;
    const kind = row != null ? "r" : item != null ? "q" : "s";
    const sub = row ?? item ?? "";
    const key = toggleKey(kind, e.section, sub);
    if (out.has(key)) continue;
    const m = { kind, sec: e.section, sub, open: e.open, user: e.by === "user", seen: typeof e.seen === "string" ? e.seen : null };
    if (typeof e.at === "string" && typeof e.t === "string") {
      m.at = e.at;
      m.t = e.t;
      if (e.gone === true) m.gone = true;
    }
    out.set(key, m);
  }
  return out;
};
// 控えのファイルに書く字 (1 つのトグルを 1 行に)
const viewJson = (file, m) => {
  const rows = [...m.values()].map((e) =>
    JSON.stringify({
      section: e.sec,
      ...(e.kind === "r" ? { row: e.sub } : e.kind === "q" ? { item: e.sub } : {}),
      open: e.open,
      by: e.user ? "user" : "auto",
      ...(e.seen != null ? { seen: e.seen } : {}),
      ...(e.at != null ? { at: e.at, t: e.t } : {}),
      ...(e.gone ? { gone: true } : {}),
    }),
  );
  const list = rows.length === 0 ? "[]" : `[\n    ${rows.join(",\n    ")}\n  ]`;
  return `{\n  "file": ${JSON.stringify(baseName(file))},\n  "toggles": ${list}\n}\n`;
};
// 2 つの控えが同じか (行の並びは見ない)
const sameView = (a, b) => {
  if (a.size !== b.size) return false;
  for (const [k, e] of b) {
    const o = a.get(k);
    if (!o || o.open !== e.open || o.user !== e.user || o.seen !== e.seen || o.at !== e.at || o.t !== e.t || !!o.gone !== !!e.gone) return false;
  }
  return true;
};
// 初めて出る鍵 (fresh) のうち id の無いトグルに替わったもの・id の無いトグルから替わったものに、前の鍵の覚えを引き継ぐ (next を書き換える)。
// 相手は、前の木にあって今の木に無い id の無いトグルの行 (at があり gone が無い) で、同じ種類・同じ節 (節どうしは問わない) のもの。題の指紋が同じ
// ものを先に (id が付いた。同じ題が 2 つあれば位置も同じもの)、次に位置が同じもの (題が変わった) を、1 つに決まるときだけ引き継ぐ。引き継いだ
// 前の鍵の行は外す。id のあるトグルどうし (ハブが別の id にした) は引き継がない
const adoptRenamed = (next, tree, fresh) => {
  const pool = [...next].filter(([k, e]) => !tree.nodes.has(k) && e.at != null && !e.gone);
  if (pool.length === 0) return;
  const used = new Set();
  for (const pass of ["t", "at"]) {
    for (const key of fresh) {
      if (next.has(key)) continue;
      const n = tree.nodes.get(key);
      const cands = pool.filter(([k, e]) => !used.has(k) && e.kind === n.kind && (n.kind === "s" || e.sec === n.sec));
      let hit = pass === "t" ? cands.filter(([, e]) => e.t === n.tf) : cands.filter(([, e]) => e.at === n.slot);
      if (pass === "t" && hit.length > 1) hit = hit.filter(([, e]) => e.at === n.slot);
      if (hit.length !== 1) continue;
      const [ok, oe] = hit[0];
      used.add(ok);
      next.delete(ok);
      next.set(key, { ...oe, kind: n.kind, sec: n.sec, sub: n.sub });
    }
  }
};
// 控え (m) を panel.json の木 (tree) に揃えた新しい控え (m は変えない。頭のコメントの「開け閉めの覚え」):
// 1. id の無いトグルの鍵が替わったら、前の鍵の覚えを引き継ぐ (adoptRenamed)
// 2. 初めて出るトグルに初めの形を入れ、ユーザーが手で開けていない開いたトグルは、初めの形が閉じる向きになっていたら閉じる (閉じたトグルは閉じた
//    まま。手で開けたトグルは開いたまま)。id の無いトグルには位置と題の指紋を持たせ、panel.json から消えたら gone の印を付ける
// 3. 開いて見えている (自分と上のトグルが全部開いている。同じ鍵が 2 つあればどちらかが) トグルは見た中身を持たず、見えなくなったら、その時の
//    中身を見た中身にする
// panel.json に無いトグルの行は残し、VIEW_CAP を超えたら、無いものを控えに入った順に外す
const settleView = (m, tree) => {
  const next = new Map(m);
  const fresh = [...tree.nodes.keys()].filter((k) => !next.has(k));
  if (fresh.length > 0) adoptRenamed(next, tree, fresh);
  for (const [key, n] of tree.nodes) {
    const old = next.get(key);
    const e = old ? { ...old } : { kind: n.kind, sec: n.sec, sub: n.sub, open: n.def, user: false, seen: null };
    if (old && e.open && !e.user && !n.def) e.open = false;
    delete e.gone;
    if (n.anon) {
      e.at = n.slot;
      e.t = n.tf;
    } else {
      delete e.at;
      delete e.t;
    }
    next.set(key, e);
  }
  for (const [k, e] of next) if (!tree.nodes.has(k) && e.at != null && !e.gone) next.set(k, { ...e, gone: true });
  const shown = new Set();
  const walk = (keys) => {
    for (const k of keys) {
      if (shown.has(k) || !next.get(k).open) continue;
      shown.add(k);
      walk(tree.nodes.get(k).kids);
    }
  };
  walk(tree.roots);
  for (const [key, n] of tree.nodes) {
    const e = next.get(key);
    if (shown.has(key)) e.seen = null;
    else if (e.seen == null) e.seen = n.fp;
  }
  if (next.size > VIEW_CAP) {
    for (const k of [...next.keys()]) {
      if (next.size <= VIEW_CAP) break;
      if (!tree.nodes.has(k)) next.delete(k);
    }
  }
  return next;
};
// 鍵の並び (keys) のトグルを、ユーザーの手で開けた (open が true)・閉じた控え (木 tree に揃え直したもの)。変わらなければ null
const foldWith = (m, tree, keys, open) => {
  const next = new Map(m);
  for (const key of keys) {
    const n = tree.nodes.get(key);
    if (!n) continue;
    const old = next.get(key) ?? { kind: n.kind, sec: n.sec, sub: n.sub, open: n.def, user: false, seen: null };
    next.set(key, { ...old, open, user: true });
  }
  const settled = settleView(next, tree);
  return sameView(m, settled) ? null : settled;
};
// 鍵の下 (深さを問わず) のトグルの鍵の全部
const descendants = (tree, key, out = []) => {
  for (const k of tree.nodes.get(key)?.kids ?? []) {
    if (out.includes(k)) continue;
    out.push(k);
    descendants(tree, k, out);
  }
  return out;
};
// 控えのファイルの種類 (消す印・押した印と同じ読み書きの手で扱う)
const VIEW = { what: "開け閉めの覚え", pathOf: viewPathOf, parse: parseView, json: viewJson };

// ---- ミニ絵 (頭のコメントの「ミニ絵」) ----
// 縦横の比を決める大きさ (この mod を書いたときの px。幅を知るまでは fs() で panel の % に従うこの大きさで出す)、文とミニ絵の間 (px。% に
// 従わない)、置き場の幅に対する枠の縦横の比 (16:9。この枠に収まるいっぱいで出す)、小窓で大きくする上限 (w・h の何倍か)
const MINI = { w: 200, h: 80, gap: 4, frame: 16 / 9, bigMax: 8 };
// 絵だけの行: 前の空白はいくつでもよく、後ろは空白だけ。説明に ] と改行を、パスに空白と括弧を含めない
const MINI_LINE = /^[ \t]*!\[([^\]\r\n]*)\]\(([^()\s]*)\)[ \t]*$/;
// コードの囲みの行 (``` か ~~~。前の空白は 3 つまで)。囲みの中の行は絵にしない
const FENCE = /^ {0,3}(`{3,}|~{3,})/;
// herdr-app の TextView (gpui-base 0.7.3〜0.10.0 の text/node.rs の render_list_item) の箇条書きの寸法: 1 段の幅は字の大きさの indent 倍で、
// 入れ子の並びを 1 段の幅ずつ下げる。項目の記号は、幅が 1 段の幅より狭くならない記号の欄に右寄せで置き (記号の右に 1 段の幅の gap 倍の空き)、
// 欄の後ろに字を置く
const LIST = { indent: 1.4, gap: 0.3 };
// 箇条書きの項目の行 (記号か番号の後ろに空白か行の終わり。番号は 9 桁まで)
const LIST_ITEM = /^( *)([-*+]|(\d{1,9})([.)]))( +|$)/;
// herdr-app の TextView (gpui-base 0.7.3〜0.10.0 の text/utils.rs の list_item_prefix) が箇条書きの記号の欄に置く記号。段 (1 から) で選び、
// 5 段目からは最後のもの
const BULLETS = ["•", "◦", "▪", "‣", "⁃"];
// 項目の記号の欄の字 (TextView と同じもの。後ろの空白は付けない)。番号は、並びの最初の番号 (start) から数えた番号 (start + 何番目) を、
// 1 段目は数、2 段目は A.、3 段目からは a. にする (Z. の次は AA.)。0 から始まる並びは、どの段も数
const prefixOf = (depth, item) => {
  if (item.kind === "." || item.kind === ")") {
    const n = item.start + item.ix;
    if (depth === 1 || item.start === 0) return `${n}.`;
    let label = "";
    for (let r = n; r > 0; r = Math.floor((r - 1) / 26)) label = String.fromCharCode((depth === 2 ? 65 : 97) + ((r - 1) % 26)) + label;
    return `${label}.`;
  }
  return BULLETS[Math.min(depth, BULLETS.length) - 1];
};
// 文の塊 (TextView に渡す行の並び) を、TextView と同じく頭から読んだ形: 最後の行 (空の行は飛ばす) の字の頭 (align: 箇条書きの段 (0 は
// 箇条書きの外) と、その項目の記号の欄の字) と、最後に開いている項目の並び (open)。字下げで入れ子と項目の終わりを決め、怠けた続きの行
// (字下げの無い続き) は見ない
const shapeOf = (lines) => {
  // 開いている項目: { ci: 字の頭の位置, mi: 記号の位置, kind: 記号か番号の区切り, num: 書いた番号の字, start: 並びの最初の番号,
  // ix: その並びの何番目 (0 から) }
  const stack = [];
  let fence = null;
  let res = { depth: 0, prefix: "" };
  for (const raw of lines) {
    const line = raw.replace(/\t/g, "    ");
    if (line.trim() === "") continue;
    const f = FENCE.exec(line);
    if (fence) {
      if (f && f[1][0] === fence[0] && f[1].length >= fence.length) fence = null;
    } else {
      const m = f ? null : LIST_ITEM.exec(line);
      if (m) {
        const mi = m[1].length;
        let prev = null;
        while (stack.length > 0 && mi < stack[stack.length - 1].ci) prev = stack.pop();
        const kind = m[3] ? m[4] : m[2];
        const same = prev && prev.kind === kind;
        const ci = m[5] === "" ? m[0].length + 1 : m[0].length;
        stack.push({ ci, mi, kind, num: m[3] ?? "", start: same ? prev.start : m[3] ? Number(m[3]) : 1, ix: same ? prev.ix + 1 : 0 });
      } else {
        const ind = line.length - line.trimStart().length;
        while (stack.length > 0 && ind < stack[stack.length - 1].ci) stack.pop();
        if (f) fence = f[1];
      }
    }
    const top = stack[stack.length - 1];
    res = { depth: stack.length, prefix: top ? prefixOf(stack.length, top) : "" };
  }
  return { align: res, open: stack };
};
// 中身の無い項目の行 (contextOf)。元の記号の位置と記号で書き、番号は、その項目の番号 (start + 何番目) を書いた番号の桁にそろえる (0 で
// 埋める)。桁が増えるなら書いた番号のまま (中身の無い項目は、記号の後ろ 1 つの位置が字の頭になり、桁が変わると中に入る字下げが変わる)
const emptyItem = (it) => {
  if (it.kind !== "." && it.kind !== ")") return `${" ".repeat(it.mi)}${it.kind}`;
  const n = String(it.start + it.ix);
  return `${" ".repeat(it.mi)}${n.length <= it.num.length ? n.padStart(it.num.length, "0") : it.num}${it.kind}`;
};
// 絵の行の後ろの文の頭に足す行 (頭のコメントの「ミニ絵」)。後ろの文の最初の行 (first) が項目の行なら、前の文の終わりで開いていた項目
// (open) のうち、その項目を入れる項目 (字の頭の位置がその項目の記号の位置より深くないもの) と、同じ並びの 1 つ前の項目 (記号か区切りが
// 同じとき) を、中身の無い項目の行にする。TextView は、中身の無い項目と、入れ子の並びから始まる項目に、記号も行も出さない
const contextOf = (open, first) => {
  const m = LIST_ITEM.exec(first.replace(/\t/g, "    "));
  if (!m) return [];
  const kind = m[3] ? m[4] : m[2];
  const keep = open.filter((it) => it.ci <= m[1].length);
  const next = open[keep.length];
  return [...keep, ...(next && next.kind === kind ? [next] : [])].map(emptyItem);
};
// ミニ絵の図のパスが決まりの外なら、そのわけ (中なら null)。決まりは image の節の src と同じ (pjp-hub-panel-media/ からのパス。"mods/" は home から)
const miniPathWhy = (p) => {
  if (p === "") return "図のパスが空";
  if (/^[a-zA-Z]:/.test(p) || /^[\\/]/.test(p)) return `絶対パスは使えない (pjp-hub-panel-media からのパスにする): ${p}`;
  if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(p)) return `URL は使えない (pjp-hub-panel-media に置いた図のパスにする): ${p}`;
  if (p.split(/[\\/]/).includes("..")) return `パスに .. は使えない: ${p}`;
  return null;
};
// markdown の節の text を、絵だけの行で切る。返すのは、文 { kind: "text", text, align } とミニ絵 { kind: "mini", alt, path, why, align } の
// 並び (中身が空白だけの文は除く)。文の text は TextView に渡す字で、頭の空の行を除き、絵の行の後ろなら contextOf の行を頭に足す。
// ミニ絵の align は、すぐ上の文の最後の行の字の頭 (すぐ上が絵なら、その絵と同じ。上に何も無ければ 0 段)
const splitMinis = (text) => {
  const parts = [];
  let buf = [];
  let fence = null;
  let shape = { align: { depth: 0, prefix: "" }, open: [] }; // すぐ上の文の形 (shapeOf)
  const flush = () => {
    const at = buf.findIndex((l) => l.trim() !== "");
    if (at >= 0) {
      const lines = [...contextOf(shape.open, buf[at]), ...buf.slice(at)];
      shape = shapeOf(lines);
      parts.push({ kind: "text", text: lines.join("\n"), align: shape.align });
    }
    buf = [];
  };
  for (const line of text.split(/\r?\n/)) {
    const f = FENCE.exec(line);
    const m = fence || f ? null : MINI_LINE.exec(line);
    if (fence) {
      if (f && f[1][0] === fence[0] && f[1].length >= fence.length) fence = null;
    } else if (f) {
      fence = f[1];
    }
    if (!m) {
      buf.push(line);
      continue;
    }
    flush();
    parts.push({ kind: "mini", alt: m[1], path: m[2], why: miniPathWhy(m[2]), align: shape.align });
  }
  flush();
  return parts;
};

export default class HubPanel extends View {
  init(_props, cx) {
    this.data = null;
    this.error = null;
    this.picked = {};
    // 開け閉めの覚え (頭のコメントの「開け閉めの覚え」): 控えのファイル (panel.view.json) の控え (cur はトグルの鍵 → 開け閉め。消す印・押した印と
    // 同じ形の本) と、panel.json のトグルの木 (treeOf が作って持つ)
    this.vw = { kind: VIEW, cur: new Map(), pending: [], error: null };
    this.treeCache = null;
    this.miniCheck = new Map(); // ミニ絵の図を確かめた結果 (図のパス → { why } か { ok })。panel.json を読み直すたびに作り直す
    this.probe = {}; // ミニ絵の物差しで測った記号の欄の幅 (rulerKey の "c:<1 段の幅>:<記号の欄の字>" → zoom を掛けた後の logical px)
    this.status = "";
    this.busy = false;
    this.width = null;
    // 題の貼り付け (頭のコメントの「題の貼り付け」): 一覧のスクロールの位置 (px。中身の上の端から欄の上の端まで)、欄と中身の高さ、
    // 測った高さ (鍵 → px)・幅 (鍵 → px)、スクロールのつまみを引いている間の控え ({ y: 押した所, s: 押したときの位置 } か null)
    this.scrollY = 0;
    this.viewH = 0;
    this.contentH = 0;
    this.hs = {};
    this.ws = {};
    this.drag = null;
    this.k = TEXT_BASE; // 字の倍率。render の頭で shared の % から決め直す
    this.tiny = false; // 小さく出す間か (済んだ行とその下・done の節を作る間だけ true。withTiny)
    // 印のファイルの控え: 節を消す印 (dm) と段の押した印 (sp)。cur は印 (鍵 → 印。印のファイルの中身に、まだ書いていない押下を当てたもの)、
    // pending はまだ書いていない押下 (op の並び)、error は読み書きできなかったわけ。markTail は 2 つのファイルの読み書きを 1 つずつ流す鎖、
    // hash は今の panel.json の指紋。linkMsg はリンクを開かなかったわけ (わけの行に出したもの)
    this.dm = { kind: DISMISS, cur: new Map(), pending: [], error: null };
    this.sp = { kind: PRESS, cur: new Map(), pending: [], error: null };
    this.markTail = Promise.resolve();
    this.hash = null;
    this.linkMsg = null;
    // 段の answer: 押した段の確かめに出すわけ (押した印の鍵 → 字。「送っています…」と送れなかったわけ) と、送っている段の印の鍵
    this.stepMsg = {};
    this.sending = null;
    // ID を写すボタン: 最後に押したボタン ({ eid, text, state: "ok" | "fail", why }。✓・✗ を出し終えたら null) と、写さなかったわけ
    // (わけの行に出したもの。次に写せたら消す)。closed は、herdr-app がこの写しを閉じたか (閉じた後は描き直さない)
    this.copied = null;
    this.copyMsg = null;
    this.closed = false;
    this.opening = false; // 問いを開くボタンで割ってから、新しいペインを確かめ終えるまで true (続けて押しても割らない)
    this.handle = cx.focus_handle();
    // 図を大きく見る小窓 (panel の図のクリックで、この mod が自分を開いたもの)。panel.json は読まず見張らず、渡された図だけを出す
    this.big = bigOf(props());
    if (this.big) {
      this.bigBox = null; // 図の欄の大きさ (on_size_change の logical px)
      this.bigClosed = false;
      // キーボードを取り、Esc を on_key_down でも受ける (dialog は herdr-app も Esc で閉じる)。開いた直後に focus が元のペインへ戻る
      // ことがあるので、少し後にもう一度取る (pjp-prefix の小窓・herdr-app の picker と同じ。端末に残ると Esc がその端末へ行く)
      this.handle.focus();
      cx.timer.after(50, () => {
        if (!this.bigClosed) this.handle.focus();
      });
      return;
    }
    const file = props()?.file;
    cx.spawn(async (cx) => {
      await this.reload(cx);
      if (!file) return;
      for (;;) {
        try {
          await watchFolder(dirOf(file));
        } catch (e) {
          this.error = `見張れない: ${e}`;
          cx.notify();
          return;
        }
        await this.reload(cx);
      }
    });
    cx.spawn(async () => {
      for (;;) {
        const cmd = await nextCommand();
        if (cmd === "focus") this.handle.focus();
      }
    });
  }

  async reload(cx) {
    const file = props()?.file;
    if (!file) {
      this.error = "props.file がありません";
      cx.notify();
      return;
    }
    // panel.json と印のファイルを読み終えてから、まとめて入れる (読む間に描き直されても、印で隠す節が一瞬出たり、印の見た目が
    // 戻ったりしない)。fresh はこの読み直しで読めた panel.json (無い・読めなければ null。印を外すのは読めたときだけ)
    let next = { data: this.data, hash: this.hash, error: null };
    let fresh = null;
    try {
      const text = await readTextFile(file);
      if (text == null) {
        next = { data: null, hash: null, error: `ファイルが無い: ${file}` };
      } else {
        fresh = JSON.parse(text);
        next = { data: fresh, hash: fingerprint(fresh), error: null };
      }
    } catch (e) {
      next.error = `読めない: ${e}`;
    }
    // ミニ絵の図を確かめる (読めた panel.json の markdown の節と Q&A の節の答えの分。問いのペインは節を出さないので見ない)
    const minis = fresh && this.role() !== "questions" ? await this.checkMinis(fresh) : null;
    // 印のファイル (消す印・押した印) も読み直し、panel.json から消えた節・項目・段の印を外して、panel.json の中身とまとめて入れる (印のファイル
    // の書き込みでも、ここへ来る)。読んでから入れるまでを、印のファイルの読み書きの鎖 (serial) の中でする。鎖の外で入れると、読んだ後に押下の
    // 書き込みが済んで、まだ書いていない押下から外れた印を古い中身で上書きし、押した見た目が戻る
    await this.serial(async () => {
      const marks = await this.syncMarks(this.dm, fresh, liveIds);
      const presses = await this.syncMarks(this.sp, fresh, liveSteps);
      // 開け閉めの覚えも読み直し、読めた panel.json の木に揃える (変わったときだけ書く。自分の書き込みで起きた読み直しでは書かない)
      const views = await this.syncView(fresh);
      if (fresh && this.data?.version !== fresh.version) {
        this.picked = {};
        this.status = "";
        // 確かめのわけの字は消す (送っている段の「送っています…」は残す)
        const keep = this.sending != null && this.sending in this.stepMsg ? { [this.sending]: this.stepMsg[this.sending] } : {};
        this.stepMsg = keep;
        // 開け閉めの覚えは捨てない (頭のコメントの「開け閉めの覚え」。閉じたトグルは version が替わっても閉じたまま)
      }
      this.data = next.data;
      this.hash = next.hash;
      this.error = next.error;
      // 控えのまだ書けていない押下は、新しい panel.json の木で当て直す (this.data を入れた後に入れる)
      if (views) this.takeView(views);
      if (marks) this.takeMarks(this.dm, marks);
      if (presses) {
        this.takeMarks(this.sp, presses);
        // 外れた印の確かめのわけは消す (送っている段のものは残す)
        for (const k of Object.keys(this.stepMsg)) if (!this.sp.cur.has(k) && k !== this.sending) delete this.stepMsg[k];
      }
      if (minis) this.miniCheck = minis;
    });
    cx.notify();
  }

  // ミニ絵の図が有り、読めるかを確かめる (パスが決まりの外の絵は読まない)。SVG は readTextFile で読み、中身に <svg があるかも見る。
  // SVG でない図 (PNG など) は UTF-8 で読めないことがあるので、無い (null) ときだけ出せないとする
  async checkMinis(data) {
    const out = new Map();
    let base = null;
    try {
      base = appHome();
    } catch {
      base = null;
    }
    if (typeof base !== "string" || base === "") return out;
    for (const text of markdownTexts(Array.isArray(data?.sections) ? data.sections : [])) {
      for (const p of splitMinis(text)) {
        if (p.kind !== "mini" || p.why || out.has(p.path)) continue;
        const rel = this.imagePath(p.path);
        const svg = /\.svg$/i.test(p.path);
        let res;
        try {
          const t = await readTextFile(`${base.replace(/[\\/]+$/, "")}/${rel}`);
          if (t == null) res = { why: `図が無い: ${rel}` };
          else if (svg && !/<svg[\s>]/i.test(t)) res = { why: `SVG として読めない: ${rel}` };
          else res = { ok: true };
        } catch (e) {
          res = svg ? { why: `図を読めない: ${rel} (${e})` } : { ok: true };
        }
        out.set(p.path, res);
      }
    }
    return out;
  }

  // props.role。無い・空は null (1 つのペインに両方を出す)。知らない値はそのまま返す (render がわけを出す)
  role() {
    const r = props()?.role;
    return r == null || r === "" ? null : r;
  }

  // panel の文字の大きさ (%)。render のたびに shared から読む (どの写しが書いても、herdr-app がすべての mod を描き直す)
  zoom() {
    return zoomOf(shared(ZOOM_KEY));
  }

  // 字の大きさと、字を囲む札・ボタンの高さ・余白・角を、panel の倍率で引く。n はこの mod を書いたときの px (100% の 1/1.2)
  fs(n) {
    return Math.round(n * this.k * 10) / 10;
  }

  // 小さく出す間 (on。既定は this.tiny) の字の大きさ: 字の大きさの値 n を DONE.text 倍にして整数に丸め、DONE.min より小さくしない (13 と 12 は
  // 10、11 と 10 は 9)。小さく出さない間は fs(n) と同じ (頭のコメントの「済んだもの」)
  ts(n, on = this.tiny) {
    return this.fs(on ? Math.max(DONE.min, Math.round(n * DONE.text)) : n);
  }

  // 小さく出す間の、字を囲む札・段の札と、× と ID を写すボタンの高さ・余白・角: n を DONE.box 倍にする。小さく出さない間は fs(n) と同じ
  bs(n, on = this.tiny) {
    return this.fs(on ? n * DONE.box : n);
  }

  // fn の作る要素を、on なら小さく出す (ts・bs が小さい寸法を返す間に作る)。入れ子では外の小ささを保ち、作り終えたら元に戻す。要素は fn の中で
  // 作り終える (押したときの仕事 (on_click など) は後で走るが、寸法を引かない)
  withTiny(on, fn) {
    const prev = this.tiny;
    this.tiny = prev || !!on;
    try {
      return fn();
    } finally {
      this.tiny = prev;
    }
  }

  setZoom(z, cx) {
    setShared(ZOOM_KEY, z);
    cx.notify();
  }

  // この panel (root に track_focus した handle) が今キーボードを持つか。確かめられなければ false (送信は止めない)
  holdsKeyboard() {
    try {
      return this.handle.is_focused() === true;
    } catch {
      return false;
    }
  }

  // id のペインが、端末を持たない (terminal が null) この mod のペインなら、その id。確かめられなければ null
  ownPane(id) {
    if (!id) return null;
    const p = panes().find((x) => x.pane === id);
    return p && p.terminal == null && isOwnMod(p.mod) ? id : null;
  }

  // 選んだ答え。問いの順に 1 つ 1 行で、改行でつなぐ (貼ると、Claude Code の入力欄に複数行の 1 つの入力として入る)
  answerText() {
    const parts = [];
    for (const [qi, q] of (this.data?.questions ?? []).entries()) {
      const oi = this.picked[q.id];
      if (oi === undefined) continue;
      const o = (q.options ?? [])[oi];
      if (!o) continue;
      // short・title・label が無くても undefined を字にしない。問いはカードの札 (Q1…)、選択肢は何番目かで呼ぶ
      const name = q.short ?? q.title ?? `Q${qi + 1}`;
      const label = o.label ?? `${oi + 1} 番目`;
      parts.push(o.answer ?? `${name} -> ${label}`);
    }
    return parts.join("\n");
  }

  // 改行で区切った字を、1 行ずつの要素にする (答えは 1 つ 1 行。送った後のわけの字も。stderr の CRLF も 1 つの改行とみる)
  lines(text) {
    return v_flex()
      .min_w(0)
      .children(String(text).split(/\r?\n/).map((t) => div().min_w(0).child(t)));
  }

  // 送っている印 (SEND_KEY) を置いて fn を待ち、済んだら外す (頭のコメントの「答えの送り方」)。ほかの写しのペインが送っている間は、fn を
  // 走らせずに断る (送るのは 1 つずつ)。返すのは fn の返す { ok, term, msg }
  async withSendLock(fn) {
    const until = shared(SEND_KEY);
    if (typeof until === "number" && until > Date.now()) return { ok: false, msg: "ほかの panel のペインが送っている。少し待ってから送る" };
    const lock = Date.now() + SEND_LOCK_MS;
    setShared(SEND_KEY, lock);
    try {
      return await fn();
    } finally {
      // 送っている印を戻す (ほかの写しが後から置いた印は消さない)
      if (shared(SEND_KEY) === lock) setShared(SEND_KEY, 0);
    }
  }

  // 「送信」と段の answer の「送る」: 字を hc send で props.terminal の端末へ送る (頭のコメントの「答えの送り方」。hc が 1 回で貼って Enter を
  // 1 回押す。クリップボードは使わず、ペインのフォーカスも動かさない)。返すのは { ok: 送れたか, term: 端末, msg: 送れなかったわけ }。cx は
  // 呼ぶ側の cx.spawn の cx (await をまたぐので、呼ぶ側が cx.spawn の中で待つ)。送るのが SEND_SLOW_MS より長くかかったら、onSlow (わけの字を
  // 受ける) を 1 回呼んで描き直す (送り終えた後は呼ばない)
  async sendToTerminal(text, cx, onSlow) {
    return this.withSendLock(async () => {
      const term = props()?.terminal;
      if (!term) return { ok: false, msg: "送れない: props.terminal が無い" };
      const t0 = Date.now();
      let done = false;
      cx.spawn(async (cx) => {
        try {
          await cx.sleep(SEND_SLOW_MS);
        } catch {
          return; // 閉じた写しの cx
        }
        if (done || this.closed) return;
        onSlow(`送っています…\n${draftHint(term)}`);
        cx.notify();
      });
      let r;
      try {
        // 文が - で始まっても option に読まれないよう、-- の後ろに置く
        r = await hc(["send", "--", term, text]);
      } catch (e) {
        // herdr-app の hc() は 30 秒で hc を止めて投げる。止めたのが打つ前 (打ちかけの文を待つ間) なら hc は打たないが、打った後 (Enter の後に
        // エージェントが動き出すのを待つ間) なら届いている。すぐ投げたら、hc を起こせていない
        if (Date.now() - t0 >= SEND_SLOW_MS) {
          return { ok: false, term, msg: `端末 ${term} に届いたか分からない: ${e}\n端末を見て、届いていなければ送り直す。${draftHint(term)}` };
        }
        return { ok: false, term, msg: `端末 ${term} に送れなかった: ${e}` };
      } finally {
        done = true;
      }
      if (r.code === 0) return { ok: true, term };
      const f = hcFailure(r);
      // エージェントが人を待っている (blocked) と、hc send は打たずに断る (終了コード 9)
      if (r.code === 9 || f.kind === "blocked") return { ok: false, term, msg: blockedMsg(term) };
      return { ok: false, term, msg: `端末 ${term} に送れなかった: ${f.why}` };
    });
  }

  // 「入力欄に入れる」: 字を cx (cx.spawn の cx) の write_to_clipboard でクリップボードに入れ、props.terminal の端末にフォーカスを移して 1 回で
  // 貼る (terminal.paste。Enter は押さない。頭のコメントの「答えの送り方」)。返すのは { ok: 貼れたか, term: 端末, msg: 止まったわけ }。hc が
  // 投げたら、呼ぶ側が受ける
  async pasteToInput(text, cx) {
    return this.withSendLock(async () => {
      const term = props()?.terminal;
      // 端末のエージェントが人を待っている (許可・問いの画面。hc の status が blocked) 間は、クリップボードにも入れずに止める。貼った字は画面に
      // 無視されるか選択肢を選びうる。確かめられなければ止めない
      if (term) {
        const g = await hc(["get", term, "--json"]);
        if (g.code === 0 && blockedOf(g.stdout)) return { ok: false, term, msg: blockedMsg(term) };
      }
      // write_to_clipboard は、クリップボードを開けなくても投げずにログへ出すだけなので、読み返して確かめる。違えば CLIP_RETRY_MS 待って
      // CLIP_TRIES 回まで入れ直し、それでも違えば、前からある字を貼らないよう止める (読み返した字はわけに出さない)。cx は await の後に使える
      // cx.spawn の cx。入れ直しを待つ間も送っている印は置いたまま
      let same = false;
      try {
        for (let i = 0; i < CLIP_TRIES && !same; i++) {
          if (i > 0) await cx.sleep(CLIP_RETRY_MS);
          cx.write_to_clipboard(text);
          const back = cx.read_from_clipboard();
          same = typeof back === "string" && clipForm(back) === clipForm(text);
        }
      } catch (e) {
        return { ok: false, term, msg: `クリップボードに入れられない: ${e}` };
      }
      if (!same) {
        return { ok: false, term, msg: "クリップボードに入れられない: 入れた字を読み返せない (ほかのアプリがクリップボードを使っているかもしれない)。もう一度押す" };
      }
      if (!term) return { ok: false, msg: "クリップボードに入れた (props.terminal が無い)" };
      // terminal.paste はキーボードのある端末に貼るので、先にキーボードを移す (ユーザーが押して入れるのを選んだので、画面が動いてよい)
      run("pane.focus", { terminal: term });
      run("terminal.paste");
      return { ok: true, term };
    });
  }

  // ユーザーがいま term の端末のある tab を見ているか (focused() の tab に、term を出すペインがある)。分からなければ false
  seesTerminal(term) {
    try {
      const tab = focused()?.tab;
      return typeof tab === "string" && panes().some((p) => p?.terminal === term && p?.tab === tab);
    } catch {
      return false;
    }
  }

  deliver(cx, submit) {
    const text = this.answerText();
    if (!text || this.busy) return;
    // 問いのペインは、送ったら自分を閉じる。閉じるのは、送信の頭でこの panel の handle がキーボードを持つときの、キーボードのある
    // ペイン (送る間にユーザーがキーボードを動かしても替わらないよう、頭で控える)。この panel のペインかは、送れた後に ownPane で確かめる
    const closing = submit && this.role() === "questions";
    const self = closing && this.holdsKeyboard() ? (focused()?.pane ?? null) : null;
    this.busy = true;
    this.status = submit ? "送っています…" : "入れています…";
    // await をまたぐ仕事は cx.spawn の cx でする (クリックやキーの cx は、await の後には使えない)
    cx.spawn(async (cx) => {
      let closed = false;
      try {
        const res = submit
          ? await this.sendToTerminal(text, cx, (msg) => {
              this.status = msg;
            })
          : await this.pasteToInput(text, cx);
        if (!res.ok) {
          this.status = res.msg;
          return;
        }
        const term = res.term;
        if (!submit) {
          this.status = `${term} の入力欄に入れた。Enter で送る`;
          return;
        }
        this.status = `${term} に送った:\n${text}`;
        this.picked = {};
        if (closing) {
          const pane = this.ownPane(self);
          if (!pane) {
            this.status = `${term} に送った (閉じるのはハブ):\n${text}`;
            return;
          }
          // キーボードを端末へ戻すのは、ユーザーがいまハブの端末のある tab を見ているときだけ (pane.focus は端末のある space・tab へ画面を
          // 移すので、別の space・tab にいるユーザーを引き戻さない)。閉じる前に見る (閉じると、キーボードは同じ tab のほかのペインへ移る)
          const back = this.seesTerminal(term);
          run("pane.close", { pane });
          closed = true;
          if (back) run("pane.focus", { terminal: term });
        }
      } catch (e) {
        this.status = `止まった: ${e}`;
      } finally {
        this.busy = false;
        // 自分のペインを閉じた後は cx を使わない (このコピーはもう無い)
        if (!closed) cx.notify();
      }
    });
    cx.notify();
  }

  // 問いを開くボタン (頭のコメントの「問いを開くボタン」)。まとめのペインの帯に出すものを決める
  openPlan() {
    try {
      return openButtonPlan(panes(), props()?.terminal, NAME, questionCount(this.data));
    } catch (e) {
      return { kind: "blocked", count: questionCount(this.data), why: `panes() を読めない: ${e}` };
    }
  }

  // 「開く」を押した: ハブの端末のペインを right に割り、問いのペインを開く。キーボードが新しいペインへ動いたら前のペインへ戻す
  openQuestions(cx, plan) {
    if (this.opening) return;
    const p = props() ?? {};
    let before;
    let prev = null;
    try {
      before = ownPanesIn(panes(), plan.tab, NAME);
      prev = focused()?.pane ?? null;
    } catch (e) {
      this.status = `問いのペインを開けない: ${e}`;
      cx.notify();
      return;
    }
    try {
      run("pane.split", splitArgs(plan.terminalPane, NAME, p.file, p.terminal));
    } catch (e) {
      this.status = `問いのペインを開けない: ${e}`;
      cx.notify();
      return;
    }
    this.opening = true;
    this.status = "問いのペインを開いています…";
    cx.spawn(async (cx) => {
      try {
        let created = null;
        for (let i = 0; i < OPEN_TRIES && !created; i++) {
          if (i > 0) await cx.sleep(OPEN_POLL_MS);
          created = newPaneAfter(before, panes(), plan.tab, NAME);
        }
        if (!created) {
          this.status = `問いのペインが開いたか確かめられない (${(OPEN_TRIES * OPEN_POLL_MS) / 1000} 秒のうちに、端末の tab にこの mod のペインが 1 つだけ増えなかった)`;
          return;
        }
        let now = null;
        try {
          now = focused()?.pane ?? null;
        } catch {
          now = null;
        }
        if (shouldRefocus(prev, now, created)) run("pane.focus", { pane: prev });
        this.status = `問いのペインを開いた (${created})`;
      } catch (e) {
        this.status = `問いのペインを確かめられない: ${e}`;
      } finally {
        this.opening = false;
        if (!this.closed) cx.notify();
      }
    });
    cx.notify();
  }

  // まとめのペインの、上の帯のすぐ下の「問い N 件 · 開く」の帯 (出さないときは null)
  openBar(c) {
    const plan = this.openPlan();
    if (plan.kind === "none") return null;
    const label = div().flex_auto().min_w(0).text_size(this.fs(12)).font_semibold().text_color(c.accent).child(`問い ${plan.count} 件`);
    const bar = h_flex().flex_none().flex_wrap().px(14).py(8).gap(8).items_center().border_b_1().border_color(c.border);
    if (plan.kind === "blocked") {
      return bar.child(label).child(div().min_w(0).text_size(this.fs(11)).text_color(c.dim).child(`開けない: ${plan.why}`));
    }
    return bar
      .child(label)
      .child(div().ml_auto().child(this.button("hp-open-questions", this.opening ? "開いています…" : "開く", true, !this.opening && !this.error, c, (_, cx) => this.openQuestions(cx, plan))));
  }

  colors() {
    const t = theme();
    const col = (k, d) => t[k] ?? d;
    // いまの段 (active) の色。herdr-app の Agents 欄が動いているエージェントの印に使う色。無い theme では ansi3 (黄)
    const working = col("working", col("ansi3", "#e5c07b"));
    return {
      t,
      fg: col("foreground", "#dddddd"),
      muted: col("muted", "#aaaaaa"),
      dim: col("dim", "#888888"),
      border: col("border", "#444444"),
      accent: col("accent", "#6aa0ff"),
      surface: col("surface", col("background", "#1e1e1e")),
      raised: col("raised", "#2a2a2a"),
      solid: col("solid", col("accent", "#6aa0ff")),
      solidFg: col("solid_foreground", "#ffffff"),
      blocked: col("blocked", col("ansi1", "#e06c75")),
      working,
      workingBg: withAlpha(working, "26"), // working を薄く (Agents 欄の「Needs you」の札と同じ 0x26)。#rrggbb でなければ null
      ok: col("ansi2", "#98c379"),
      warn: col("ansi3", "#e5c07b"),
    };
  }

  paint(c, name, fallback) {
    if (typeof name !== "string" || !name) return fallback; // 字でない色 (marks の color に書いた数など) は既定の色
    if (name.startsWith("#")) return hexColor(name) ?? fallback; // 打ち間違えた #… (#e5c07 など) は herdr-app が投げるので既定の色
    // theme の名前で引いた色。色の字にならないもの (theme そのものの t・Object の名前の constructor など) も herdr-app が投げるので既定の色
    const v = c[name] ?? c.t[name];
    return typeof v === "string" ? (hexColor(v) ?? fallback) : fallback;
  }

  // ---- 質問 ----
  questionCard(q, qi, c) {
    const picked = this.picked[q.id];
    const opts = (q.options ?? []).map((o, oi) => {
      const on = picked === oi;
      return v_flex()
        .id(`hp-${q.id}-${oi}`)
        .p(10)
        .gap(4)
        .rounded(8)
        .border_1()
        .border_color(on ? c.accent : c.border)
        .bg(on ? c.raised : c.surface)
        .cursor_pointer()
        .hover((s) => s.opacity(0.88))
        .on_click((_, cx) => {
          this.picked[q.id] = on ? undefined : oi;
          this.status = "";
          this.handle.focus();
          cx.notify();
        })
        .child(
          h_flex()
            .gap(6)
            .items_center()
            .child(div().flex_none().text_color(on ? c.accent : c.dim).child(on ? "●" : "○"))
            // min_w(0): 長い選択肢は縮んで折り返す (付けないと字が 1 行ぶんの幅より縮まず、カードからはみ出す)
            .child(div().min_w(0).font_semibold().text_color(c.fg).child(o.label ?? ""))
            .when(!!o.recommended, (el) => el.child(this.badge("推奨", c.solid, c.solidFg))),
        )
        .when(!!o.desc, (el) => el.child(div().text_size(this.fs(12)).text_color(c.muted).child(o.desc)));
    });
    return v_flex()
      .id(`hp-q-${q.id}`)
      .p(12)
      .gap(10)
      .rounded(10)
      .border_1()
      .border_color(c.accent)
      .child(
        h_flex()
          .gap(8)
          .items_center()
          .child(this.badge(`Q${qi + 1}`, c.solid, c.solidFg))
          .child(div().flex_1().min_w(0).text_size(this.fs(14)).font_semibold().text_color(c.fg).child(q.title ?? "")),
      )
      .when(!!q.body, (el) => el.child(div().text_color(c.fg).child(this.md(`hp-qb-${q.id}`, q.body))))
      .children(opts);
  }

  badge(text, bg, fg) {
    return div()
      .flex_none()
      .px(this.fs(6))
      .py(this.fs(1))
      .rounded(this.fs(4))
      .bg(bg)
      .text_color(fg)
      .text_size(this.fs(10))
      .font_semibold()
      .child(text);
  }

  // ---- 状況の節 ----
  section(s, i, c, pin = null) {
    const id = s.id ?? `s${i}`;
    // 済んだ節 (done が true) は、見出しを小さく薄く、中身の字も小さく出す (頭のコメントの「済んだもの」)
    const done = s.done === true;
    // 開け閉めを覚える節の名前 (頭のコメントの「開け閉めの覚え」の鍵。id か、id の無い節は type と title から)
    const sn = this.treeOf(this.data).secNames[i] ?? str(id);
    return this.withTiny(done, () => this.sectionCard(s, id, sn, done, c, pin));
  }

  // 節のカード (section が小さく出す間を決めてから呼ぶ)。開け閉めは開け閉めの覚え (頭のコメントの「開け閉めの覚え」) の控えから引き、控えに
  // まだ無ければ初めの形 (done か collapsed の節を畳む)。sn は覚える節の名前。pin は題の貼り付けの控え ({ y: カードの上の端 (中身の中の px),
  // list: 貼り付ける題を足す並び }。頭のコメントの「題の貼り付け」)。null なら控えない
  sectionCard(s, id, sn, done, c, pin = null) {
    const skey = toggleKey("s", sn);
    const closed = !this.isOpen(skey, sectionOpenByDefault(s));
    // 消す印 (頭のコメントの「節を消す印」)。ボタンを出すのは、まとめのペインの id のある節だけ
    const key = this.marksOn() ? markKey(s) : null;
    const marked = this.markState(s) === "marked";
    const py = done ? DONE.pad : 12;
    const gap = done ? 4 : 8;
    const hk = `hp-shr-${id}`; // 題の行の高さを測る鍵
    const nk = `hp-snt-${id}`; // 「次の更新で消える」の行の高さを測る鍵
    // 開いた節は、題を貼り付ける控えを作り、中の Q&A の項目・木の行の控えをその kids に足す。中身の上の端は、カードの枠 (1)・上の余白・
    // 題の行・間 (印があれば「次の更新で消える」の行と間も) の後ろ
    let node = null;
    let inner = null;
    if (pin && !closed) {
      node = { y: pin.y, end: pin.y + this.hOf(`hp-s-${id}`), h: 0, kids: [], clone: null };
      inner = { y: pin.y + 1 + py + this.hOf(hk) + gap + (marked ? this.hOf(nk) + gap : 0), x: 0, list: node.kids };
    }
    let body = null;
    if (!closed) {
      if (s.type === "markdown") body = this.markdownBody(s, id, c);
      else if (s.type === "qa") body = this.qaBody(s, id, c, inner, sn);
      else if (s.type === "flow") body = this.flow(s, id, c, inner, sn);
      else if (s.type === "image") body = this.picture(s, id, c);
      else if (s.type === "tickets") body = this.ticketList(s, id, c, inner, sn);
      else if (s.type === "prs") body = this.prList(s, id, c, inner, sn);
      else if (s.type === "work") body = this.workTree(s, id, c, inner, sn);
      else body = div().text_color(c.dim).child(`知らない節: ${s.type ?? "(type が無い)"}`);
    }
    if (node && body) {
      // 写しの題: 題の行の上下に余白 (済んだ節は詰める) と、下の区切りの線 (1) を足した高さ。字の大きさを継ぐ字 (印の ▸・▾) はカードと
      // 同じ大きさにする (pinStrip が ts(13) を当てる)
      const pad = done ? PIN.secDone : PIN.sec;
      node.h = this.hOf(hk) + pad * 2 + 1;
      node.clone = (top, at) =>
        this.withTiny(done, () =>
          this.pinStrip(top, node.h, c, this.sectionHeadRow(s, id, done, c, closed, marked, key, skey, { y: node.y, at }).px(PIN.card)),
        );
      pin.list.push(node);
    }
    return this.measure(
      v_flex()
        .id(`hp-s-${id}`)
        .px(PIN.card)
        .py(py)
        .gap(gap)
        .rounded(10)
        .border_1()
        .when(marked, (el) => el.border_dashed())
        .border_color(marked ? c.warn : c.border)
        .bg(c.surface)
        // 済んだ節は、字の大きさを継ぐ字 (印の ▸・木の行の ID と題・知らない節のわけなど) も小さくする
        .when(done, (el) => el.text_size(this.ts(13))),
      `hp-s-${id}`,
    )
      // 題の行と、その右の開け閉めのボタン・印のボタン (押しても節そのものは開け閉めしない)
      .child(this.measure(this.sectionHeadRow(s, id, done, c, closed, marked, key, skey, null).id(hk), hk))
      .when(marked, (el) =>
        el.child(this.measure(div().id(nk).text_size(this.ts(11)).text_color(c.warn).child("次の更新で消える (「戻す」で残す)"), nk)),
      )
      .when(!!body, (el) => el.child(marked ? div().opacity(0.45).child(body) : body));
  }

  // 節の題の行: [開け閉めの印・🔔・題 (押すと開け閉めする) | 開け閉めのボタン (子のトグルを持つ節)] | 消す印のボタン。開け閉めのボタンは題の
  // 後ろに並べ、入らなければ次の行へ右寄せで回る (題は縮んで折り返す。消す印のボタンは右上に留まる。頭のコメントの「開け閉めの覚え」)。skey は
  // 節のトグルの鍵。pin ({ y: カードの上の端, at: 写しを貼った所 }) なら貼り付けた写しの題で、要素の id を替え、押すと畳んでから、カードの上の端が
  // 写しを貼った所に来るまで送り戻す (畳んだ題が欄の中に見える。頭のコメントの「題の貼り付け」。開け閉めのボタンも同じ)
  sectionHeadRow(s, id, done, c, closed, marked, key, skey, pin) {
    const sfx = pin ? "-pin" : "";
    const nm = closed ? this.newMark(skey, `hp-sn-${id}${sfx}`, c) : null;
    const fold = this.hasKids(skey);
    // 題の欄は、中身の幅を元の幅にして伸び (flex_auto)、開け閉めのボタンと同じ行に入らなければ 1 行を取って縮む (min_w(0) で題が折り返す)
    const head = h_flex()
      .id(`hp-sh-${id}${sfx}`)
      .flex_auto()
      .min_w(0)
      .gap(6)
      .items_center()
      .cursor_pointer()
      .on_click((_, cx) => this.setFold([skey], closed, cx, pin))
      .child(div().flex_none().w(this.fs(12)).text_color(c.dim).child(closed ? "▸" : "▾"))
      .when(!!nm, (el) => el.child(nm))
      .child(
        div()
          .flex_1()
          .min_w(0)
          .text_size(this.ts(13))
          .font_semibold()
          .text_color(marked || done ? c.muted : c.fg)
          .when(marked, (el) => el.line_through())
          .child(s.type === "qa" ? this.qaTitle(s) : (s.title ?? "")),
      );
    // 欄は消す印のボタンの高さを最低にし、1 行に収まる間は題とボタンを消す印のボタンと上下の中ほどにそろえる (折り返して高くなれば、消す印の
    // ボタンは右上に留まる)
    return h_flex()
      .gap(6)
      .items_start()
      .child(
        h_flex()
          .flex_1()
          .min_w(0)
          .min_h(this.bs(20))
          .flex_wrap()
          .content_center()
          .gap_x(6)
          .gap_y(4)
          .items_center()
          .child(head)
          .when(fold, (el) => el.child(this.foldButtons(`hp-sf-${id}${sfx}`, this.foldActions(skey), c, pin).ml_auto())),
      )
      .when(key != null, (el) =>
        el.child(
          this.markButton(`hp-dm-${key}${sfx}`, marked, c, ["印を外す (この節を残す)", "次の更新でこの節を消す (もう一度押すと戻せる)"], (cx) =>
            this.toggleMark(key, { title: str(s.title) }, cx),
          ),
        ),
      );
  }

  // ---- 節を消す印 (頭のコメントの「節を消す印」) と、印のファイルの読み書き (段の押した印も同じ手。頭のコメントの「段の answer」) ----

  // 印を扱うペインか。問いのペインは節を出さないので、印のファイル (消す印・押した印) を読みも書きもしない
  marksOn() {
    return this.role() !== "questions" && !!props()?.file;
  }

  // 節の印の状態。null: 印なし (印を付けられない節も)。"marked": 印あり・panel.json は印を付けたときの中身のまま (印つきで出す)。
  // "hidden": 印あり・印の後に panel.json の中身が変わった (出さない)
  markState(s) {
    const key = markKey(s);
    const m = key != null && this.marksOn() ? this.dm.cur.get(key) : undefined;
    if (!m) return null;
    return m.base === this.hash ? "marked" : "hidden";
  }

  // 出す節 (印で隠す節を除く)。i は panel.json の sections の何番目か (id の無い節の名前に使う)
  shownSections(secs) {
    return (Array.isArray(secs) ? secs : []).map((s, i) => ({ s, i })).filter(({ s }) => this.markState(s) !== "hidden");
  }

  // 印のファイルの読み書きを、この写しの中で 1 つずつ流す (2 つの印のファイルとも同じ鎖。前の書き換えが済んでから次を読む。続けて押したら、
  // 後に押した方が残る)
  async serial(fn) {
    const prev = this.markTail;
    let release;
    this.markTail = new Promise((r) => {
      release = r;
    });
    try {
      await prev;
      return await fn();
    } finally {
      release();
    }
  }

  // 印のファイル (kind は DISMISS か PRESS) を読み、op (今の印 → 新しい印。変えないなら null) で書き換える。読んでから書くまでにほかの写しが
  // 書いていたら (writeTextFile の expected が合わずに断られたら) 読み直してやり直す。返すのは { marks: 書いた (か読んだ) 印 } か、読み書き
  // できなければ { error: わけ }。this には入れない (入れるのは takeMarks。reload は panel.json とまとめて入れる)
  async editMarks(op, kind) {
    const file = props().file;
    const path = kind.pathOf(file);
    let err = null;
    for (let i = 0; i < 4; i++) {
      let text;
      try {
        text = await readTextFile(path);
      } catch (e) {
        err = e;
        break;
      }
      const cur = kind.parse(text);
      const next = op(cur);
      if (next == null) return { marks: cur };
      try {
        await writeTextFile(path, kind.json(file, next), text ?? null);
        return { marks: next };
      } catch (e) {
        err = e;
      }
    }
    return { error: `${kind.what}のファイル (${baseName(path)}) を読み書きできない: ${err}` };
  }

  // editMarks の結果を book (印のファイルの控え。this.dm か this.sp) に入れる。まだ書いていない押下 (pending) を当て直すので、ほかの読み書きが
  // 先に済んでも、押した見た目が戻らない (op は「付ける」「外す」「送った」の形なので、2 度当てても同じ)
  takeMarks(book, res) {
    if (res.marks) {
      book.cur = book.pending.reduce((m, op) => op(m) ?? m, res.marks);
      book.error = null;
    } else {
      book.error = res.error;
    }
  }

  // 読み直したとき: book の印のファイルを読み、この読み直しで読めた panel.json (fresh) にもう無い鍵の印を外す (liveOf は sections から、
  // 印を残す鍵の Set を作る。消す印は節と Q&A の項目の id、押した印は押せる段の鍵)。fresh が無い (panel.json が無い・読めない) ときは外さない
  // (前の中身から外すと、ほかの写しが新しい中身に付けた印を消しうる)。問いのペインは null。reload が serial の中で呼ぶ (ここでは鎖に並ばない)
  syncMarks(book, fresh, liveOf) {
    if (!this.marksOn()) return Promise.resolve(null);
    const keys = fresh ? liveOf(Array.isArray(fresh.sections) ? fresh.sections : []) : null;
    return this.editMarks((m) => {
      if (!keys) return null;
      const next = new Map([...m].filter(([k]) => keys.has(k)));
      return next.size === m.size ? null : next;
    }, book.kind);
  }

  // 開け閉めの覚えのファイルを読み、まだ書けていない押下 (this.vw.pending) を当ててから panel.json (data) のトグルの木に揃え (settleView)、変わった
  // ときだけ書く (自分の書き込みで起きた読み直しでは、揃えても変わらないので書かない)。書けたら (変わらなかったときも)、当てた押下を pending から
  // 外す。書けなければ pending に残し、次に書くときに書く。data が無い (panel.json が無い・読めない) ときは読むだけ (前に読めた中身で揃えて書くと、
  // 中身の違う写しのペインと書き合う)。返すのは editMarks の結果 (控えか、わけ)。serial の中で呼ぶ
  async writeView(data) {
    const ops = [...this.vw.pending];
    const res = await this.editMarks((m) => {
      if (!data) return null;
      const next = settleView(
        ops.reduce((a, op) => op(a) ?? a, m),
        this.treeOf(data),
      );
      return sameView(m, next) ? null : next;
    }, VIEW);
    if (res.marks && data) this.vw.pending = this.vw.pending.filter((o) => !ops.includes(o));
    return res;
  }

  // 読み直したとき: 開け閉めの覚えのファイルを読み、この読み直しで読めた panel.json (fresh) に揃えて書く (writeView)。問いのペインは null。reload が
  // serial の中で呼ぶ
  syncView(fresh) {
    return this.marksOn() ? this.writeView(fresh) : Promise.resolve(null);
  }

  // writeView の結果を控えに入れる (this.data を入れた後に呼ぶ)。読めたら、ファイルの中身にまだ書けていない押下を当て直して今の木に揃える (写しの
  // ペインが書いた開け閉めもここで入る)。読み書きできなければ、わけを残し、ペインの中の控えを今の木に揃える (押した形は戻さない。閉じたトグルは
  // 閉じたまま)
  takeView(res) {
    if (res.marks) {
      this.vw.error = null;
      const m = this.vw.pending.reduce((a, op) => op(a) ?? a, res.marks);
      this.vw.cur = this.data ? settleView(m, this.treeOf(this.data)) : m;
    } else {
      this.vw.error = res.error;
      if (this.data) this.vw.cur = settleView(this.vw.cur, this.treeOf(this.data));
    }
  }

  // ---- 開け閉めの覚え (頭のコメントの「開け閉めの覚え」) ----

  // panel.json (data) のトグルの木 (toggleTree)。同じ data なら作り直さない
  treeOf(data) {
    if (this.treeCache?.data !== data) this.treeCache = toggleTree(data);
    return this.treeCache;
  }

  // トグルが開いているか。控えに無ければ (読み直しで揃える前) 初めの形 (def)
  isOpen(key, def) {
    const e = this.vw.cur.get(key);
    return e ? e.open : def;
  }

  // 閉じたまま中身が変わったか (🔔 を出すか): 閉じていて、見た中身の指紋が今の中身の指紋と違う
  isNew(key) {
    const e = this.vw.cur.get(key);
    if (!e || e.open || e.seen == null) return false;
    const n = this.treeOf(this.data).nodes.get(key);
    return !!n && n.fp !== e.seen;
  }

  // keys のトグルをユーザーの手で開ける (open が true)・閉じる (▸ の押下と開け閉めのボタン)。見た目はすぐ変え、控えのファイルへは後で書く
  // (writeView。書けなければ、わけを出し、押した形はペインの中に残して次に書く)。pin ({ y: トグルの上の端, at: 写しを貼った所 }) は貼り付けた
  // 写しから押したときで、トグルの上の端が写しを貼っていた所に来るまで送り戻す (頭のコメントの「題の貼り付け」)
  setFold(keys, open, cx, pin = null) {
    if (pin) this.scrollY = Math.max(0, pin.y - pin.at);
    const op = (m) => foldWith(m, this.treeOf(this.data), keys, open);
    this.vw.cur = op(this.vw.cur) ?? this.vw.cur;
    cx.notify();
    if (!this.marksOn()) return;
    this.vw.pending.push(op);
    // await をまたぐ仕事は cx.spawn の cx でする (クリックの cx は、await の後には使えない)
    cx.spawn(async (cx) => {
      const res = await this.serial(() => this.writeView(this.data));
      this.takeView(res);
      cx.notify();
    });
  }

  // 🔔 (閉じたまま中身が変わったトグルの印)。出さないなら null。字は小さく出す間も小さくしない (NEW_SIZE)。eid は要素の id (ヒントに要る)
  newMark(key, eid, c) {
    if (!this.isNew(key)) return null;
    return div()
      .id(eid)
      .flex_none()
      .text_size(this.fs(NEW_SIZE))
      .text_color(c.accent) // 絵文字で出ずに字で出たときの色
      .tooltip("閉じている間に中身が変わった (開くと消える)")
      .child(NEW_MARK);
  }

  // 子のトグルを持つトグルか (開け閉めのボタンを出すか)
  hasKids(key) {
    return (this.treeOf(this.data).nodes.get(key)?.kids.length ?? 0) > 0;
  }

  // 開け閉めのボタンの組 (頭のコメントの「開け閉めの覚え」の「開け閉めのボタン」)。acts は foldActions・panelActions の 4 つ ({ verb, scope, tip,
  // keys, open })。ペインの幅によらず、動詞ごとに束ねて「Expand [all] [1 level]」「Collapse [all] [1 level]」(動詞は字だけで、押せるのは
  // all・1 level。ヒントは a.tip の全部の字) と出す。入らなければ動詞の組ごと次の行へ回る。押すと
  // keys のトグルをユーザーの手で開け閉めする (トグルそのものの開け閉めはしない。題の欄の on_click へは渡さない)。pin は貼り付けた写しのときの
  // { y, at } (setFold)。base は上の帯 (panel の文字の % に従わない)。トグルの行のボタンは、小さく出す節・行でも小さくしない (押せる大きさ)
  foldButtons(eid, acts, c, pin = null, base = false) {
    const B = (n) => (base ? atBase(n) : this.bs(n, false));
    const T = (n) => (base ? atBase(n) : this.ts(n, false));
    const btn = (a, i, text) =>
      h_flex()
        .id(`${eid}-${i}`)
        .flex_none()
        .h(B(FOLD.h))
        .px(B(FOLD.px))
        .items_center()
        .rounded(B(FOLD.r))
        .border_1()
        .border_color(c.border)
        .text_size(T(FOLD.text))
        .text_color(c.dim)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover((st) => st.bg(c.raised))
        .tooltip(a.tip)
        .on_click((e, cx) => {
          cx.stop_propagation();
          // ダブルクリックの 2 回目は数えない
          if ((e?.click_count ?? 1) > 1) return;
          this.setFold(a.keys, a.open, cx, pin);
        })
        .child(text);
    // 組の幅は動詞の組の並びの幅だが、1 行より広ければ縮んで、中で折り返す。動詞ごとに、動詞の字と、その動詞のボタン (all・1 level) を 1 つの組にする
    return h_flex().min_w(0).flex_wrap().justify_end().gap_x(B(8)).gap_y(B(3)).items_center().children(
      ["Expand", "Collapse"].map((v) =>
        h_flex()
          .flex_none()
          .gap(B(3))
          .items_center()
          .child(div().text_size(T(FOLD.text)).text_color(c.muted).child(v))
          .children(acts.flatMap((a, i) => (a.verb === v ? [btn(a, i, a.scope)] : []))),
      ),
    );
  }

  // トグル (key) の開け閉めのボタンの 4 つ: all (そのトグルと、その下の全部) と、1 level (Expand はそのトグルと直下の子のトグル、Collapse は直下の
  // 子のトグル。孫より下は今のまま)
  foldActions(key) {
    const t = this.treeOf(this.data);
    const kids = t.nodes.get(key)?.kids ?? [];
    const all = [key, ...descendants(t, key)];
    return [
      { verb: "Expand", scope: "all", tip: "Expand all: このトグルと、その下のトグルを全部開く", keys: all, open: true },
      { verb: "Collapse", scope: "all", tip: "Collapse all: このトグルと、その下のトグルを全部閉じる", keys: all, open: false },
      { verb: "Expand", scope: "1 level", tip: "Expand 1 level: このトグルと、直下のトグルを開く (その下は今のまま)", keys: [key, ...kids], open: true },
      { verb: "Collapse", scope: "1 level", tip: "Collapse 1 level: 直下のトグルを閉じる (このトグルと、その下は今のまま)", keys: kids, open: false },
    ];
  }

  // 上の帯 (panel 全体) の開け閉めのボタンの 4 つ: all (全部の節と、その中の行・項目) と、1 level (節だけ。中の行と項目は今のまま)
  panelActions() {
    const t = this.treeOf(this.data);
    const all = [...t.nodes.keys()];
    return [
      { verb: "Expand", scope: "all", tip: "Expand all: 全部の節と、その中の行・項目を開く", keys: all, open: true },
      { verb: "Collapse", scope: "all", tip: "Collapse all: 全部の節と、その中の行・項目を閉じる", keys: all, open: false },
      { verb: "Expand", scope: "1 level", tip: "Expand 1 level: 全部の節を開く (中の行・項目は今のまま)", keys: t.roots, open: true },
      { verb: "Collapse", scope: "1 level", tip: "Collapse 1 level: 全部の節を閉じる (中の行・項目は今のまま)", keys: t.roots, open: false },
    ];
  }

  // 押下の op を book の見た目にすぐ当て、まだ書いていない押下に積む (印のファイルへ書くのは writeMarks)
  stageMarks(book, op) {
    book.pending.push(op);
    book.cur = op(book.cur) ?? book.cur;
  }

  // stageMarks で積んだ op を印のファイルへ書く (cx.spawn の中で待つ)。書けなければわけを残し、見た目をファイルの中身 (に、ほかのまだ書いて
  // いない押下を当てたもの) へ戻す。書けたら true
  async writeMarks(book, op) {
    const res = await this.serial(() => this.editMarks(op, book.kind));
    book.pending = book.pending.filter((o) => o !== op);
    if (res.marks) {
      this.takeMarks(book, res);
      return true;
    }
    book.error = res.error;
    const back = await this.serial(() => this.editMarks(() => null, book.kind));
    if (back.marks) book.cur = book.pending.reduce((m, o) => o(m) ?? m, back.marks);
    return false;
  }

  // 押下 (クリック) の op を印のファイルに当てる。見た目はすぐに変え、ファイルへは後で書く (書けなければファイルの中身に戻し、わけを出す)
  commitMarks(book, op, cx) {
    this.stageMarks(book, op);
    cx.notify();
    cx.spawn(async (cx) => {
      await this.writeMarks(book, op);
      cx.notify();
    });
  }

  // 節 (か Q&A の項目) の印を付け外しする。印は今の panel.json の指紋 (base) と組で残し、panel.json の中身がこれと違えば出さない。info は
  // 印に書く title と、項目なら section (節の id)
  toggleMark(key, info, cx) {
    const on = !this.dm.cur.has(key);
    const entry = { id: key, title: info.title, at: new Date().toISOString(), base: this.hash ?? "" };
    if (info.section != null) entry.section = info.section;
    this.commitMarks(
      this.dm,
      (m) => {
        if (on === m.has(key)) return null;
        const next = new Map(m);
        if (on) next.set(key, entry);
        else next.delete(key);
        return next;
      },
      cx,
    );
  }

  // 印のボタン (節の右上と、Q&A の項目の頭の行の右)。「×」で次の更新で消す印を付け、「戻す」で外す。tips は [印があるとき, 無いとき] の
  // ヒント、onToggle は押したときにすること (cx を受ける)
  markButton(eid, marked, c, tips, onToggle) {
    return h_flex()
      .id(eid)
      .flex_none()
      .h(this.bs(20))
      .min_w(this.bs(20))
      .px(this.bs(6))
      .justify_center()
      .items_center()
      .rounded(this.bs(5))
      .border_1()
      .border_color(marked ? c.warn : c.border)
      .text_size(this.ts(11))
      .text_color(marked ? c.warn : c.dim)
      .cursor_pointer()
      .hover((st) => st.bg(c.raised))
      .tooltip(marked ? tips[0] : tips[1])
      .on_click((e, cx) => {
        cx.stop_propagation();
        // ダブルクリックの 2 回目は数えない (付けてすぐ外さない)
        if ((e?.click_count ?? 1) > 1) return;
        onToggle(cx);
      })
      .child(marked ? "戻す" : "×");
  }

  // ---- リンク (頭のコメントの「リンク」) ----

  // markdown の文 (TextView)。リンクを押すと openLink で開く (TextView の既定の開き方は scheme を確かめないので使わない)
  md(id, text) {
    return TextView.markdown(id, str(text))
      .selectable(true)
      .on_link_click((url, cx) => this.openLink(url, cx));
  }

  // url を既定のブラウザで開く。http と https (webUrl) だけで、ほかは開かずにわけの行にわけを出す。開けたら、前に出した開かなかった
  // わけを消す (ほかのわけは残す)
  openLink(url, cx) {
    const u = webUrl(url);
    if (!u) {
      this.linkNote(`開かない (http と https の URL だけを開く): ${str(url)}`, cx);
      return;
    }
    try {
      cx.open_url(u);
    } catch (e) {
      this.linkNote(`開けない: ${u} (${e})`, cx);
      return;
    }
    if (this.status !== "" && this.status === this.linkMsg) {
      this.status = "";
      cx.notify();
    }
  }

  linkNote(msg, cx) {
    this.status = msg;
    this.linkMsg = msg;
    cx.notify();
  }

  // ---- ミニ絵 (頭のコメントの「ミニ絵」) ----

  // markdown の節の中身。絵だけの行があれば、文・ミニ絵・文の順に縦に並べる (文はそれぞれ md() の TextView)。無ければ今までどおり 1 つの TextView
  markdownBody(s, id, c) {
    const parts = typeof s.text === "string" ? splitMinis(s.text) : [];
    if (!parts.some((p) => p.kind === "mini")) return div().text_size(this.ts(12)).text_color(c.fg).child(this.md(`hp-md-${id}`, s.text));
    // 物差しで測る記号の欄の字 (箇条書きの中のミニ絵の分だけ)
    const prefixes = [...new Set(parts.filter((p) => p.kind === "mini" && p.align.depth > 0).map((p) => p.align.prefix))];
    return v_flex()
      .relative()
      .gap(MINI.gap)
      .text_size(this.ts(12))
      .text_color(c.fg)
      .children(parts.map((p, k) => (p.kind === "text" ? this.md(k === 0 ? `hp-md-${id}` : `hp-md-${id}-${k}`, p.text) : this.mini(p, s, id, k, c))))
      .when(prefixes.length > 0, (el) => el.child(this.miniRulers(id, prefixes)));
  }

  // ミニ絵 (か、出せないわけの 1 行)。左は、すぐ上の行の字の頭 (miniX) まで空ける。大きさは、置き場の幅いっぱいの 16:9 の枠 (MINI.frame) に
  // MINI.w:MINI.h の比で収まるいっぱい (PIC.min 倍より小さくしない)。押すと image の節の図と同じ小窓で大きく見る
  mini(p, s, id, k, c) {
    const x = this.miniX(p.align);
    const why = p.why ?? this.miniCheck.get(p.path)?.why ?? null;
    if (why) return div().pl(x).text_size(this.ts(11)).text_color(c.dim).child(`ミニ絵を出せない: ${why}`);
    // ペインの幅 (zoom で割った px) から一覧と節のカードの余白 (PIC.pad)・節の中の箱の余白 (s.inset。Q&A の項目のカードと答えの字下げ)・
    // 左の空きを引いた幅 (置き場の幅)。その幅の 16:9 の枠に収まるいっぱいにする。done の節の中でも小さくしない (頭のコメントの「済んだもの」)。
    // 幅を知るまで (最初の描画) は fs の大きさ
    const avail = this.width == null ? null : this.width / appZoom() - PIC.pad - (s.inset ?? 0) - x;
    const W = avail == null ? this.fs(MINI.w) : MINI.w;
    const H = avail == null ? this.fs(MINI.h) : MINI.h;
    const r = avail == null ? 1 : Math.max(PIC.min, Math.min(avail / MINI.w, avail / MINI.frame / MINI.h));
    const fig = { title: s.title, src: p.path, width: MINI.w, height: MINI.h, caption: p.alt, bigMax: MINI.bigMax };
    const hint = "クリックで大きく見る (Esc で閉じる)";
    return div()
      .pl(x)
      .child(
        div()
          .id(`hp-mini-${id}-${k}`)
          .flex_none()
          .w(W * r)
          .h(H * r)
          .cursor_pointer()
          .hover((st) => st.opacity(0.9))
          .tooltip(p.alt === "" ? hint : `${p.alt} (${hint})`)
          .on_click((_, cx) => this.openBig(fig, cx))
          .child(image(this.imagePath(p.path)).w(W * r).h(H * r)),
      );
  }

  // TextView の箇条書きの 1 段の幅 (zoom を掛ける前の px)。TextView の字の大きさは、節の中身の字 (ts(12)。done の節では小さい) を継ぐ
  listIndent() {
    return this.ts(12) * LIST.indent;
  }

  // ミニ絵の左の空き (zoom を掛ける前の px)。TextView (LIST) は入れ子の箇条書きを 1 段の幅ずつ下げ、記号の欄の後ろに字を置くので、
  // 1 段の幅 × (段 - 1) + 記号の欄の幅。記号の欄の幅は物差し (miniRulers) で測った幅を zoom で割って使い、測る前は 1 段の幅とみる
  // (記号 1 つや短い番号は、1 段の幅の欄に収まる)
  miniX(a) {
    if (!a || a.depth === 0) return 0;
    const ind = this.listIndent();
    const w = this.probe[this.rulerKey(ind, a.prefix)];
    return ind * (a.depth - 1) + (w != null ? w / appZoom() : ind);
  }

  // 物差しで測った幅の鍵。1 段の幅 (ind。本文の字の大きさで決まる) と記号の欄の字の組。done の節は本文の字が小さく、同じ記号でも幅が違うので、
  // ふつうの節と鍵を分ける (分けないと、後から測った節の幅でもう一方の節のミニ絵がずれる)
  rulerKey(ind, prefix) {
    return `c:${ind}:${prefix}`;
  }

  // 物差し: 見えない要素で記号の欄の幅を測る。TextView の記号の欄と同じ作り (幅は 1 段の幅より狭くならず、記号の右に 1 段の幅の
  // LIST.gap 倍の空き) にし、字は TextView と同じく節の中身の字を継ぐ (on_size_change は zoom を掛けた後の logical px)。流れの外
  // (absolute) に置き、並びを変えない。id は記号の欄の字で決める (節の中の記号の並びが替わっても、同じ字の物差しは同じ id)。
  // 測った幅が変わったら (panel の % や zoom を替えた) 描き直す
  miniRulers(id, prefixes) {
    const ind = this.listIndent();
    return div()
      .absolute()
      .left(0)
      .top(0)
      .opacity(0)
      .children(
        prefixes.map((pf) =>
          div()
            .id(`hp-mp-${id}-${[...pf].map((ch) => ch.codePointAt(0).toString(16)).join("-")}`)
            .absolute()
            .min_w(ind)
            .pr(ind * LIST.gap)
            .whitespace_nowrap()
            .on_size_change((size, cx) => this.takeRuler(this.rulerKey(ind, pf), size.width, cx))
            .child(pf),
        ),
      );
  }

  takeRuler(key, w, cx) {
    if (typeof w !== "number" || !Number.isFinite(w)) return;
    if (this.probe[key] != null && Math.abs(this.probe[key] - w) < 0.25) return;
    this.probe[key] = w;
    cx.notify();
  }

  // ---- Q&A (頭のコメントの「Q&A」) ----

  // 出す項目 (消す印を付けた後に panel.json が変わった項目を除く)
  qaShown(s) {
    return qaItemsOf(s).filter(({ it }) => this.markState(it) !== "hidden");
  }

  // Q&A の節の題。後ろに、出している項目の数を「(N)」で足す
  qaTitle(s) {
    const t = str(s.title);
    const n = `(${this.qaShown(s).length})`;
    return t === "" ? n : `${t} ${n}`;
  }

  // Q&A の節の中身。項目を panel.json の順に縦に並べる。pin は題の貼り付けの控え ({ y: 中身の上の端, x, list }。sectionCard)。null なら控えない。
  // sn は開け閉めを覚える節の名前
  qaBody(s, id, c, pin = null, sn = str(id)) {
    const shown = this.qaShown(s);
    if (shown.length === 0) return div().text_color(c.muted).child("(項目はありません)");
    const QA_GAP = 8;
    let y = pin ? pin.y : 0;
    const items = shown.map(({ it, i }) => {
      const el = this.qaItem(s, it, i, id, c, pin ? { y, x: pin.x, list: pin.list } : null, sn);
      y += this.hOf(`hp-qa-${id}-${i}`) + QA_GAP;
      return el;
    });
    return v_flex().gap(QA_GAP).children(items);
  }

  // 項目: 枠のついた小さなカード。頭の行 (印・🔔・「Q. <q>」・時刻・×) と、開いていれば、その下に 1 段下げた答え。開け閉めは開け閉めの覚え
  // (頭のコメントの「開け閉めの覚え」。鍵は節の名前 sn と項目の名前) から引く。pin ({ y: 項目の上の端, x, list }) があり、開いて答えを出すなら、
  // 頭の行を貼り付ける控えを list に足す (頭のコメントの「題の貼り付け」)
  qaItem(s, it, i, id, c, pin = null, sn = str(id)) {
    const key = toggleKey("q", sn, this.treeOf(this.data).qaNames.get(sn)?.[i] ?? markKey(it) ?? `@${i}`);
    const open = this.isOpen(key, qaOpenByDefault(it, i));
    const mkey = this.marksOn() ? markKey(it) : null; // × を出すのは、まとめのペインの id のある項目だけ
    const marked = this.markState(it) === "marked";
    const q = str(it.q);
    const S = this.fs(12); // 開け閉めの印の欄の幅 (節の題の行の ▸ の欄と同じ)
    const gap = 6;
    const ik = `hp-qa-${id}-${i}`; // 項目の高さを測る鍵
    const hk = `hp-qhr-${id}-${i}`; // 頭の行の高さを測る鍵
    let answer = null;
    if (open) {
      const a = str(it.a);
      answer =
        a.trim() === ""
          ? div().text_size(this.ts(12)).text_color(c.dim).child("(まだ答えていない)")
          : // inset: 項目のカードの左右の余白と枠 (px(10)・border_1) と答えの字下げ。ミニ絵がカードからはみ出さない幅を決める
            this.markdownBody({ title: `Q. ${q}`, text: a, inset: 22 + S + gap }, `${id}-qa-${i}`, c);
    }
    if (pin && answer) {
      // 写しの頭の行: 項目の枠の左右の線を通した箱に、頭の行の上下の余白と下の区切りの線 (1) を足した高さ。tiny は済んだ節の中か
      const tiny = this.tiny;
      const node = { y: pin.y, end: pin.y + this.hOf(ik), h: this.hOf(hk) + PIN.qa * 2 + 1, kids: [], clone: null };
      node.clone = (top, at) =>
        this.withTiny(tiny, () =>
          this.pinStrip(
            top,
            node.h,
            c,
            h_flex()
              .flex_1()
              .px(PIN.card)
              .child(
                v_flex()
                  .flex_1()
                  .min_w(0)
                  .justify_center()
                  .px(10)
                  .border_l_1()
                  .border_r_1()
                  .border_color(marked ? c.warn : c.border)
                  .text_size(this.ts(12))
                  .child(this.qaHeadRow(s, it, i, id, c, { open, key, mkey, marked, q, S, gap }, { y: node.y, at })),
              ),
          ),
        );
      pin.list.push(node);
    }
    return this.measure(
      v_flex()
        .id(ik)
        .px(10)
        .py(8)
        .gap(6)
        .rounded(8)
        .border_1()
        .when(marked, (el) => el.border_dashed())
        .border_color(marked ? c.warn : c.border)
        .text_size(this.ts(12)),
      ik,
    )
      .child(this.measure(this.qaHeadRow(s, it, i, id, c, { open, key, mkey, marked, q, S, gap }, null).id(hk), hk))
      .when(marked, (el) => el.child(div().pl(S + gap).text_size(this.ts(11)).text_color(c.warn).child("次の更新で消える (「戻す」で残す)")))
      .when(!!answer, (el) => el.child(div().pl(S + gap).min_w(0).when(marked, (e) => e.opacity(0.45)).child(answer)));
  }

  // 項目の頭の行: 開け閉めの印・「Q. <q>」・時刻 (押すと開け閉めする) | 項目の ×。o は qaItem が決めた形 ({ open, key, mkey, marked, q, S, gap })。
  // pin ({ y: 項目の上の端, at: 写しを貼った所 }) なら貼り付けた写しの頭の行で、要素の id を替え、押すと畳んでから、項目の上の端が写しを
  // 貼った所に来るまで送り戻す (頭のコメントの「題の貼り付け」)
  qaHeadRow(s, it, i, id, c, o, pin) {
    const sfx = pin ? "-pin" : "";
    const at = str(it.at).trim();
    const nm = o.open ? null : this.newMark(o.key, `hp-qn-${id}-${i}${sfx}`, c);
    const head = h_flex()
      .id(`hp-qh-${id}-${i}${sfx}`)
      .flex_1()
      .min_w(0)
      .gap(o.gap)
      .items_start()
      .cursor_pointer()
      .tooltip(o.open ? "畳む" : "開く")
      .on_click((e, cx) => {
        // ダブルクリックの 2 回目は数えない (開いてすぐ畳まない)
        if ((e?.click_count ?? 1) > 1) return;
        this.setFold([o.key], !o.open, cx, pin);
      })
      .child(div().flex_none().w(o.S).text_color(c.dim).child(o.open ? "▾" : "▸"))
      .when(!!nm, (el) => el.child(nm))
      .child(
        div()
          .flex_1()
          .min_w(0)
          .font_semibold()
          .text_color(o.marked ? c.muted : c.fg)
          .when(o.marked, (el) => el.line_through())
          .child(`Q. ${o.q}`),
      )
      .when(at !== "", (el) => el.child(div().flex_none().text_size(this.ts(10)).text_color(c.dim).child(at)));
    return h_flex()
      .gap(6)
      .items_start()
      .child(head)
      .when(o.mkey != null, (el) =>
        el.child(
          this.markButton(`hp-qm-${id}-${i}${sfx}`, o.marked, c, ["印を外す (この項目を残す)", "次の更新でこの項目を消す (もう一度押すと戻せる)"], (cx) =>
            this.toggleMark(o.mkey, { title: o.q, section: markKey(s) ?? "" }, cx),
          ),
        ),
      );
  }

  // ---- チケットと PR の一覧 (頭のコメントの「チケットと PR の一覧」) ----

  // チケットの一覧の節 (type "tickets")。行: { id, title, url, status, note }。ID の右に ID を写すボタンを付ける
  ticketList(s, id, c, pin = null, sn = str(id)) {
    return this.rowList(s, id, c, (r) => this.ticketChips(r, c), true, pin, sn);
  }

  // PR の一覧の節 (type "prs")。行: { id, title, url, state, ci, note }
  prList(s, id, c, pin = null, sn = str(id)) {
    return this.rowList(s, id, c, (r) => this.prChips(r, c), false, pin, sn);
  }

  // チケットの行の札 (status)。一覧の tickets と木の ticket の行で使う
  ticketChips(r, c) {
    const st = str(r.status).trim();
    return st === "" ? [] : [this.chip(st, this.paint(c, TICKET_COLOR[st.toLowerCase()] ?? "muted", c.muted))];
  }

  // PR の行の札 (state と ci)。一覧の prs と木の pr の行で使う
  prChips(r, c) {
    const chips = [];
    const st = str(r.state).trim();
    if (st !== "") chips.push(this.chip(st, this.paint(c, PR_COLOR[st.toLowerCase()] ?? "muted", c.muted)));
    const ci = str(r.ci).trim();
    if (ci !== "") {
      const [color, label] = CI_CHIP[ci.toLowerCase()] ?? ["muted", `CI ${ci}`];
      chips.push(this.chip(label, this.paint(c, color, c.muted)));
    }
    return chips;
  }

  // 一覧の行を並べる。上の段に (畳める行が 1 つでもあれば印の欄・) 🔔・ID・状態の札 (chipsOf)・題、下に note (空白だけを除く)。
  // note がある行はトグルで開閉でき、済んだ行 (tickets は Done・Canceled、prs は merged・closed) は小さく薄く出し、畳める行は既定で 1 行に畳む。
  // copy なら ID の右に ID を写すボタン (idCell)。pin は題の貼り付けの控え ({ y, list })
  rowList(s, id, c, chipsOf, copy = false, pin = null, sn = str(id)) {
    const raw = listOf(s.rows);
    if (raw.length === 0) return div().text_color(c.muted).child("(行はありません)");
    const rows = raw.map(objOr);
    const anyFold = rows.some(foldableListRow);
    const g = { ...this.treeGeom(), sn, rn: this.treeOf(this.data).rowNames.get(sn) ?? flatRowToggleNames(rows, (r) => str(r.title)) };
    const items = [];
    let prev = null;
    let y = pin ? pin.y : 0;
    rows.forEach((row, ri) => {
      const done = isDoneListRow(s.type, row);
      const small = this.tiny || done;
      if (prev != null) {
        const h = prev && small ? DONE.gap : 8;
        items.push(div().h(h));
        y += h;
      }
      prev = small;
      const rk = `hp-row-${id}-${ri}`;
      items.push(this.listRow(s.type, row, ri, id, g, c, chipsOf, copy, anyFold, done, pin ? { y, list: pin.list } : null));
      y += this.hOf(rk);
    });
    return v_flex().min_w(0).children(items);
  }

  // 一覧の 1 行 (tickets・prs)。faint (済んだ行) なら小さく薄く出す。開いた畳める行は上の段を貼り付ける控えを pin.list に足す
  listRow(type, row, ri, id, g, c, chipsOf, copy, anyFold, faint, pin) {
    return this.withTiny(faint, () => {
      const small = this.tiny;
      const foldable = foldableListRow(row);
      const rn = g.rn.get(String(ri)) ?? (str(row.id) !== "" ? str(row.id) : `@${str(row.title)}#0`);
      const key = toggleKey("r", g.sn, rn);
      const open = !foldable || this.isOpen(key, listRowOpenByDefault(type, row));
      const note = str(row.note);
      const rk = `hp-row-${id}-${ri}`;
      const hk = `hp-rhr-${id}-${ri}`;
      const o = { foldable, open, key, anyFold, faint, small, copy };
      if (pin && foldable && open) {
        const node = { y: pin.y, end: pin.y + this.hOf(rk), h: this.hOf(hk) + PIN.row * 2 + 1, kids: [], clone: null };
        node.clone = (top, at) =>
          this.withTiny(small, () =>
            this.pinStrip(top, node.h, c, this.listHeadRow(row, ri, id, g, c, chipsOf, { ...o, pin: { y: node.y, at } }).px(PIN.card)),
          );
        pin.list.push(node);
      }
      return this.measure(
        v_flex()
          .id(rk)
          .min_w(0)
          .child(this.measure(this.listHeadRow(row, ri, id, g, c, chipsOf, o).id(hk), hk))
          .when(open && foldable, (el) =>
            el.child(
              div()
                .min_w(0)
                .when(anyFold, (e) => e.pl(g.I))
                .pt(small ? 1 : 2)
                .text_size(this.ts(11))
                .text_color(c.muted)
                .child(note),
            ),
          ),
        rk,
      );
    });
  }

  // 一覧の行の上の段: [印の欄 (anyFold のとき)] | 🔔・ID・札・題。畳んだ済んだ行 (brief) は題を 1 行に収めて後ろを … で省く
  listHeadRow(row, ri, id, g, c, chipsOf, o) {
    const sfx = o.pin ? "-pin" : "";
    const rk = `${id}-${ri}${sfx}`;
    const url = webUrl(row.url);
    const rid = str(row.id);
    const title = str(row.title);
    const brief = o.faint && o.foldable && !o.open;
    const ink = o.faint ? c.muted : c.fg;
    const nm = o.foldable && !o.open ? this.newMark(o.key, `hp-rn-${rk}`, c) : null;
    const t = title === "" ? null : this.linkText(`hp-rt-${rk}`, title, url, ink, c, ink).min_w(0);
    const head = h_flex()
      .flex_1()
      .min_w(0)
      .flex_wrap()
      .gap_x(o.small ? 4 : 6)
      .gap_y(2)
      .items_center()
      .when(!!nm, (el) => el.child(nm))
      .when(rid !== "", (el) => el.child(this.idCell(`hp-rid-${rk}`, `hp-rcp-${rk}`, rid, url, c, o.copy, o.faint)))
      .children(chipsOf(row));
    const right = brief
      ? head.when(!!t, (el) => el.child(h_flex().flex_1().min_w(0).overflow_hidden().items_center().child(t.truncate())))
      : head.when(!!t, (el) => el.child(t));
    if (!o.anyFold) return right.when(o.small, (el) => el.text_size(this.ts(13)));
    let mark = h_flex().flex_none().w(g.S).justify_center();
    if (o.foldable) {
      mark = mark
        .id(`hp-rtg-${rk}`)
        .cursor_pointer()
        .tooltip(o.open ? "畳む" : "開く")
        .on_click((e, cx) => {
          if ((e?.click_count ?? 1) > 1) return;
          this.setFold([o.key], !o.open, cx, o.pin ?? null);
        })
        .child(div().text_color(c.dim).child(o.open ? "▾" : "▸"));
    } else {
      mark = mark.child(" ");
    }
    return h_flex()
      .items_start()
      .gap(g.gap)
      .when(o.small, (el) => el.text_size(this.ts(13)))
      .child(mark)
      .child(right);
  }

  // 押すと url を開く字。下線と指の形のポインタで押せると分かるようにし、上に来ると url を出す。url が無ければ押せない字 (plain の色。既定は
  // fg。下線なし)
  linkText(eid, text, url, color, c, plain = c.fg) {
    const el = div().id(eid);
    if (!url) return el.text_color(plain).child(text);
    return el
      .text_color(color)
      .underline()
      .cursor_pointer()
      .hover((st) => st.opacity(0.8))
      .tooltip(url)
      .on_click((e, cx) => {
        // ダブルクリックの 2 回目は数えない (ブラウザのタブを 2 つ開かない)
        if ((e?.click_count ?? 1) > 1) return;
        this.openLink(url, cx);
      })
      .child(text);
  }

  // ---- ID を写すボタン (頭のコメントの「ID を写すボタン」) ----

  // 行の ID: 押すと url を開く字 (linkText)。copy (チケットの行) なら、その右に ID を写すボタンを付け、2 つを 1 つの組にする (狭いときも
  // ボタンだけが次の段へ回らない。ID は縮んで折り返す)。写すのは ID の前後の空白を除いた字で、それが空ならボタンを付けない。faint (木の
  // 済んだ行。頭のコメントの「済んだもの」) なら、ID を accent でなく muted の色で出す
  idCell(linkEid, copyEid, rid, url, c, copy, faint = false) {
    const link = this.linkText(linkEid, rid, url, faint ? c.muted : c.accent, c, faint ? c.muted : c.fg).min_w(0).font_semibold();
    const text = rid.trim();
    if (!copy || text === "") return link;
    return h_flex().min_w(0).gap(4).items_center().child(link).child(this.copyButton(copyEid, text, c));
  }

  // ID を写すボタン。アイコン (COPY_ICON) を字の色で塗り、入れたら ✓ (ok の色)・写さなかったら ✗ (blocked の色) を COPY_MARK_MS の間出す
  // (最後に押したボタンだけ)。この panel が送っている間 (busy) は押せず、印の無いボタンは薄く出す
  copyButton(eid, text, c) {
    const m = this.copied?.eid === eid && this.copied.text === text ? this.copied : null;
    const state = m?.state ?? null;
    const color = state === "ok" ? c.ok : state === "fail" ? c.blocked : c.dim;
    let tip = `${text} をクリップボードに写す`;
    if (state === "ok") tip = `${text} をクリップボードに写した`;
    else if (state === "fail") tip = `${text} を写せない: ${m.why}`;
    else if (this.busy) tip = "送っている間は押せない";
    // 大きさは bs・ts (済んだ行では、ボタンも字に合わせて小さい。頭のコメントの「済んだもの」)
    let body = svg(COPY_ICON).flex_none().size(this.bs(12)).text_color(color);
    if (state === "ok") body = "✓";
    else if (state === "fail") body = "✗";
    return h_flex()
      .id(eid)
      .flex_none()
      .h(this.bs(16))
      .min_w(this.bs(16))
      .px(this.bs(2))
      .justify_center()
      .items_center()
      .rounded(this.bs(4))
      .text_size(this.ts(11))
      .text_color(color)
      .tooltip(tip)
      // 押せない間は薄く出す (button() の押せないボタンと同じく、押せないと分かるように)
      .when(this.busy && !m, (el) => el.opacity(0.4))
      .when(!this.busy, (el) =>
        el
          .cursor_pointer()
          .hover((st) => st.bg(c.raised))
          .on_click((e, cx) => {
            cx.stop_propagation();
            // ダブルクリックの 2 回目は数えない (2 度写さない)
            if ((e?.click_count ?? 1) > 1) return;
            this.copyId(eid, text, cx);
          }),
      )
      .child(body);
  }

  // ID を写すボタンを押した: text (ID の字) だけを、クリックの cx の write_to_clipboard でクリップボードに入れる (押した中ですぐ入れる。端末には
  // 貼らない)。panel のペインが送っている間 (この panel の busy か、shared の送っている印がある間) は入れない (「入力欄に入れる」の途中で
  // クリップボードを ID に替えると、答えの代わりに ID が入力欄に貼られる。「送信」の hc send はクリップボードを使わないが、印を分けない)。印は
  // 置かない。入れたら ✓ (入ったかは write_to_clipboard が返さない)、写さなかったら
  // ✗ を COPY_MARK_MS の間出し、写さなかったわけはわけの行に出す (次に写せたら消す。ほかのわけは残す)
  copyId(eid, text, cx) {
    const until = shared(SEND_KEY);
    let why = null;
    if (this.busy || (typeof until === "number" && until > Date.now())) {
      why = "panel のペインが送っている。送り終えてから押す";
    } else {
      try {
        cx.write_to_clipboard(text);
      } catch (e) {
        why = `止まった: ${e}`;
      }
    }
    const done = { eid, text, state: why ? "fail" : "ok", why };
    this.copied = done;
    if (why) {
      this.status = `${text} を写せない: ${why}`;
      this.copyMsg = this.status;
    } else if (this.status !== "" && this.status === this.copyMsg) {
      this.status = "";
    }
    cx.notify();
    // ✓・✗ を出し終えたらアイコンに戻す。待つのは cx.spawn の cx でする (クリックの cx は、await の後には使えない)
    cx.spawn(async (cx) => {
      await cx.sleep(COPY_MARK_MS);
      // 待つ間に閉じた・ほかのボタンを押したなら、そのまま
      if (this.closed || this.copied !== done) return;
      this.copied = null;
      cx.notify();
    });
  }

  // 状態の札。枠と字を color で、地を同じ色の薄い色で塗る (地は color が #rrggbb のときだけ)。小さく出す間は字も余白も小さい (ts・bs)
  chip(text, color) {
    const bg = withAlpha(color, "26");
    return div()
      .flex_none()
      .px(this.bs(6))
      .py(this.bs(1))
      .rounded(this.bs(8))
      .border_1()
      .border_color(color)
      .when(!!bg, (el) => el.bg(bg))
      .text_color(color)
      .text_size(this.ts(10))
      .font_semibold()
      .child(text);
  }

  // 枠だけの札 (木の行の who)。地を塗らず、字は細いまま。入らなければ縮んで、札の中で折り返す。小さく出す間は字も余白も小さい
  outlineChip(text, color) {
    return div()
      .min_w(0)
      .px(this.bs(6))
      .py(this.bs(1))
      .rounded(this.bs(8))
      .border_1()
      .border_color(color)
      .text_color(color)
      .text_size(this.ts(10))
      .child(text);
  }

  // ---- チケット・進み具合・PR の木 (頭のコメントの「チケット・進み具合・PR の木」) ----

  // 木の寸法。S は開け閉めの印の欄の幅 (節の題の行の ▸ の欄と同じ fs(12) を整数に丸めたもの。1 段の字下げが整数になり、縦の線が段に
  // よって半端な px に来ない)、gap は欄と ID の間、I は 1 段の字下げ (欄 + 間。子の印の欄は親の ID の頭にそろう)、x0 は縦の線を引く所 (欄のまん中)
  treeGeom() {
    const S = Math.round(this.fs(12));
    const gap = 6;
    return { S, gap, I: S + gap, x0: Math.floor(S / 2) };
  }

  // 木の節 (type "work")。根の行 (related でないもの) を上から順に出し、related が true の根の行は、その下の点線の下に「関連」の字と
  // 並べて出す (ほかの根の行が無ければ点線は引かない)。pin は題の貼り付けの控え ({ y: 中身の上の端, x, list }。sectionCard)。null なら控えない。
  // sn は開け閉めを覚える節の名前 (頭のコメントの「開け閉めの覚え」)
  workTree(s, id, c, pin = null, sn = str(id)) {
    const roots = listOf(s.rows).map((r, i) => ({ r: objOr(r), path: String(i) }));
    if (roots.length === 0) return div().text_color(c.muted).child("(行はありません)");
    // 木の寸法に、行の開け閉めを覚える鍵を作る節の名前 (sn) と行の名前 (rn。行の位置 → 名前) を添えて、木の行へ渡す
    const g = { ...this.treeGeom(), sn, rn: this.treeOf(this.data).rowNames.get(sn) ?? rowToggleNames(s.rows) };
    const sec = markKey(s) ?? ""; // 押した印の section (頭のコメントの「段の answer」。id の無い節は空の字)
    // 根の行を上から並べる。行の間は TREE.gap で、小さく出す行 (済んだ行・done の節の中) が続く間は DONE.gap に詰める。y0 と x は並びの
    // 上の端と左の字下げ (題の貼り付けの控え。pin が無ければ使わない)。並びの高さ (h) も返す
    const stack = (list, y0, x) => {
      const items = [];
      let prev = null; // 前の行を小さく出したか (1 つ目の前は null)
      let y = y0;
      for (const { r, path } of list) {
        const small = this.tiny || isDoneRow(r);
        if (prev != null) {
          const h = prev && small ? DONE.gap : TREE.gap;
          items.push(div().h(h));
          y += h;
        }
        prev = small;
        const { top, rest, h } = this.workRow(r, path, 0, id, g, c, null, sec, false, pin ? { y, x, list: pin.list } : null);
        items.push(v_flex().min_w(0).child(top).when(!!rest, (el) => el.child(rest)));
        y += h;
      }
      return { el: v_flex().min_w(0).children(items), h: y - y0 };
    };
    const main = roots.filter(({ r }) => r.related !== true);
    const related = roots.filter(({ r }) => r.related === true);
    const y0 = pin ? pin.y : 0;
    const x0 = pin ? pin.x : 0;
    const mainStack = main.length > 0 ? stack(main, y0, x0) : null;
    // 関連の行は、点線 (1) と間の後ろに、「関連」の字の幅と間 (8) だけ右へずらして並ぶ
    const lk = `hp-wrl-${id}`; // 「関連」の字の幅を測る鍵
    const relY = mainStack ? y0 + mainStack.h + TREE.gap + 1 + TREE.gap : y0;
    const relStack = related.length > 0 ? stack(related, relY, x0 + this.wOf(lk) + 8) : null;
    // 「関連」の字は 1 つ目の関連の行と同じ大きさ (済んだ行なら小さい)
    const relSize = related.length > 0 ? this.ts(13, this.tiny || isDoneRow(related[0].r)) : null;
    return v_flex()
      .gap(TREE.gap)
      .when(!!mainStack, (el) => el.child(mainStack.el))
      .when(!!relStack, (el) =>
        el
          .when(!!mainStack, (e) => e.child(div().border_t_1().border_dashed().border_color(c.border)))
          // 「関連」の字は行と同じ大きさにし、1 つ目の行の 1 行目とそろえる
          .child(
            h_flex()
              .items_start()
              .gap(8)
              .child(this.measureW(div().id(lk).flex_none().text_size(relSize).text_color(c.muted).child("関連"), lk))
              .child(relStack.el.flex_1()),
          ),
      );
  }

  // 木の行。上の段 (top) と、その下 (rest: 段・一言・子。無ければ null) と、行の高さ (h。測った高さの和で、題の貼り付けに使う) を分けて返す。
  // 親は子の top と rest の左に、それぞれ溝 (親の縦の線) を付ける。tick は親から来る横の線: null (根・線を引かない深さ)・"tee" (下に兄弟が
  // 続く)・"corner" (最後の子。親の縦の線をここで止める)。sec は押した印の section (節の id か空の字)。under は、上の行のどれかが済んだ行か。
  // pin は題の貼り付けの控え ({ y: 行の上の端, x: 行の字下げ, list })。null なら控えない
  workRow(r, path, depth, id, g, c, tick, sec, under = false, pin = null) {
    // 済んだ行 (isDoneRow) と、その下の行は、上の段もその下 (段・一言・子) も小さく出し、ID と題を薄く出す (頭のコメントの「済んだもの」)
    const faint = under || isDoneRow(r);
    return this.withTiny(faint, () => this.workRowIn(r, path, depth, id, g, c, tick, sec, faint, pin));
  }

  // workRow の中身 (小さく出す間を決めてから呼ぶ)。small は小さく出すか (済んだ行とその下・done の節の中)。行の間と段・一言の上を詰める
  workRowIn(r, path, depth, id, g, c, tick, sec, faint, pin) {
    const small = this.tiny;
    const kind = kindOf(r);
    const steps = listOf(r.steps);
    const kids = listOf(r.children).map((k, i) => ({ r: objOr(k), path: `${path}.${i}` }));
    const foldable = foldableRow(r);
    // 開け閉めは開け閉めの覚え (頭のコメントの「開け閉めの覚え」) から引く。鍵は節の名前と行の名前 (id か、id の無い行は親の名前と題から)
    const key = toggleKey("r", g.sn, g.rn.get(path) ?? rowName(r, path));
    const open = !foldable || this.isOpen(key, rowOpenByDefault(r));
    // 子を出すか・子へ線を引いて字下げするか (TREE.indent 段まで。それより深い子は字下げも線もなしで、すぐ下に並べる)
    const showKids = open && kids.length > 0;
    const lined = showKids && depth < TREE.indent;
    const note = str(r.note);
    const hasNote = note.trim() !== "";
    const tk = `hp-wtr-${id}-${path}`; // 上の段の高さを測る鍵
    const o = { foldable, open, key, tick, tail: lined, summary: open ? "" : prSummary(r), faint, small };
    // 題の貼り付け: 開いた畳める行は、上の段を貼り付ける控えを作り、子の控えをその kids に足す。畳めない行の子は親の並びに足す
    const node =
      pin && foldable && open
        ? {
            y: pin.y,
            end: pin.y,
            h: this.hOf(tk) + PIN.row * 2 + 1,
            kids: [],
            clone: null,
          }
        : null;
    const kidList = node ? node.kids : pin?.list;
    let h = this.hOf(tk);
    const rest = [];
    const piece = (el, k) => {
      rest.push(this.measure(el.id(k), k));
      h += this.hOf(k);
    };
    if (open && steps.length > 0) {
      const at = { section: sec, row: rowName(r, path) }; // 押した印の section と row (頭のコメントの「段の answer」)
      piece(this.treePiece(g, lined, small ? 2 : 4, this.workSteps(steps.map(stepOf), `w-${id}-${path}`, at, c), c), `hp-wsp-${id}-${path}`);
    }
    if (open && hasNote)
      piece(this.treePiece(g, lined, small ? 1 : 2, div().min_w(0).text_size(this.ts(11)).text_color(c.muted).child(note), c), `hp-wnp-${id}-${path}`);
    if (showKids) {
      // 子の上の間は TREE.gap で、小さく出すものが続く (この行か前の子と、その子) 間は DONE.gap に詰める
      let prev = small;
      kids.forEach(({ r: k, path: kp }, i) => {
        const last = i === kids.length - 1;
        const ks = small || isDoneRow(k);
        const gap = prev && ks ? DONE.gap : TREE.gap;
        prev = ks;
        h += gap;
        const kpin = pin ? { y: pin.y + h, x: pin.x + (lined ? g.I : 0), list: kidList } : null;
        const part = this.workRow(k, kp, depth + 1, id, g, c, lined ? (last ? "corner" : "tee") : null, sec, faint, kpin);
        h += part.h;
        if (lined) {
          rest.push(this.treeSpacer(g, c, gap));
          rest.push(this.treeWrap(g, !last, part.top, c));
          if (part.rest) rest.push(this.treeWrap(g, !last, part.rest, c));
        } else {
          rest.push(div().h(gap));
          rest.push(part.top);
          if (part.rest) rest.push(part.rest);
        }
      });
    }
    if (node && rest.length > 0) {
      // 写しの上の段: 線 (tick・tail) を引かず、行の字下げの所に置く。押すと畳み、行の上の端を写しを貼った所まで送り戻す
      node.end = pin.y + h;
      node.clone = (top, at) =>
        this.withTiny(small, () =>
          this.pinStrip(
            top,
            node.h,
            c,
            h_flex()
              .px(PIN.card)
              .child(div().flex_none().w(pin.x))
              .child(
                this.workTop(r, kind, path, `${id}-pin`, g, c, { ...o, tick: null, tail: false, pin: { y: node.y, at } })
                  .flex_1()
                  .min_w(0),
              ),
          ),
        );
      pin.list.push(node);
    }
    return {
      top: this.measure(this.workTop(r, kind, path, id, g, c, o).id(tk), tk),
      rest: rest.length > 0 ? v_flex().min_w(0).children(rest) : null,
      h,
    };
  }

  // 行の上の段: 印の欄 | 🔔・ID・札・題・who (・畳んだ行の PR の数)。入らなければ右の欄の中で折り返す (一覧の行と同じ)。o.small なら字・札・
  // ボタンを小さく、o.faint (済んだ行とその下) なら ID と題を muted の色で出す。畳んだ済んだ行 (brief) は 1 行に収める: 題と PR の数を、ID と札の
  // 後ろの伸びる箱に入れ、題は入るだけ出して後ろを … で省き (開くと全部出る)、PR の数は省かずに右に寄せ、who の札を出さない (頭のコメントの
  // 「済んだもの」)。🔔 は閉じたまま中身が変わった行 (頭のコメントの「開け閉めの覚え」) の頭に出す。子のトグル (畳める子孫の行) を持つ行は、並びの
  // 最後に開け閉めのボタンを置く (入らなければ次の行へ右寄せで回る。畳んだ済んだ行は、題の箱に最低の幅を持たせ、狭ければボタンを次の行へ回す)
  workTop(r, kind, path, id, g, c, o) {
    const url = webUrl(r.url);
    const rid = str(r.id);
    const title = str(r.title);
    const who = str(r.who).trim();
    const brief = o.faint && o.foldable && !o.open;
    const ink = o.faint ? c.muted : c.fg; // 題の色
    const chips = kind === "ticket" ? this.ticketChips(r, c) : kind === "pr" ? this.prChips(r, c) : [];
    // ID の無い行 (item など) は、題を太字にして行の名前にする
    const t =
      title === ""
        ? null
        : this.linkText(`hp-wtt-${id}-${path}`, title, url, ink, c, ink)
            .min_w(0)
            .when(rid === "", (e) => e.font_semibold());
    const sum = o.summary === "" ? null : div().text_size(this.ts(11)).text_color(c.muted).child(o.summary);
    const nm = o.foldable && !o.open ? this.newMark(o.key, `hp-wn-${id}-${path}`, c) : null;
    const fold = o.foldable && this.hasKids(o.key) ? this.foldButtons(`hp-wf-${id}-${path}`, this.foldActions(o.key), c, o.pin ?? null).ml_auto() : null;
    const head = h_flex()
      .flex_1()
      .min_w(0)
      .flex_wrap()
      .gap_x(o.small ? 4 : 6)
      .gap_y(2)
      .items_center()
      .when(!!nm, (el) => el.child(nm))
      // ticket の行は、ID の右に ID を写すボタン (idCell)
      .when(rid !== "", (el) => el.child(this.idCell(`hp-wid-${id}-${path}`, `hp-wcp-${id}-${path}`, rid, url, c, kind === "ticket", o.faint)))
      .children(chips);
    if (brief) {
      // 伸びる箱は flex_1 (伸びる元の幅が 0) なので、折り返す段の中でも ID と札と同じ段に入る。箱の中は折り返さず、題が縮んで … になり、PR の数は
      // 縮めない (箱より広ければ箱で切る)。押せる (url を開く) のは題の字の幅だけで、箱の空いた所は押せない
      return this.workTopRow(
        head
          .child(
            h_flex()
              .flex_1()
              .min_w(fold ? this.fs(80) : 0)
              .overflow_hidden()
              .gap_x(4)
              .items_center()
              .when(!!t, (el) => el.child(t.truncate()))
              .when(!!sum, (el) => el.child(sum.flex_none().ml_auto())),
          )
          .when(!!fold, (el) => el.child(fold)),
        path,
        id,
        g,
        c,
        o,
      );
    }
    return this.workTopRow(
      head
        .when(!!t, (el) => el.child(t))
        .when(who !== "", (el) => el.child(this.outlineChip(who, c.muted)))
        // 畳んだ行の PR の数と開け閉めのボタンは右に寄せ (1 つの組にして、間の空きを分けない)、PR の数は狭ければ縮んで折り返す (カードの外へ
        // はみ出さない)
        .when(!!sum || !!fold, (el) =>
          el.child(
            h_flex()
              .min_w(0)
              .ml_auto()
              .flex_wrap()
              .justify_end()
              .gap_x(6)
              .gap_y(2)
              .items_center()
              .when(!!sum, (e) => e.child(sum.min_w(0)))
              .when(!!fold, (e) => e.child(fold)),
          ),
        ),
      path,
      id,
      g,
      c,
      o,
    );
  }

  // 行の上の段の外枠: 印の欄 | head (workTop が作った ID・札・題・開け閉めのボタンなどの並び)
  workTopRow(head, path, id, g, c, o) {
    return h_flex()
      .items_start()
      .gap(g.gap)
      // 小さく出す行は、大きさを継ぐ字 (印の ▸・▾ と ID・題) も小さくする (札・PR の数は自分で ts を引く)
      .when(o.small, (el) => el.text_size(this.ts(13)))
      .child(this.treeSlot(path, id, g, c, o))
      .child(head);
  }

  // 印の欄: 上に印 (▸・▾。畳めない行は空き) を 1 行の高さで置き、その下は上の段の高さまで伸ばす。tail なら印の下に縦の線 (この行から
  // 子へ下りる線。上の段が折り返して高くなっても切れない)。親から来る横の線 (tick) は印の左に描く
  treeSlot(path, id, g, c, o) {
    const line = () => div().absolute().bg(c.border);
    const left = g.x0 - g.I; // 親の縦の線の所 (印の欄の左の端から見て)
    let mark = h_flex().relative().justify_center();
    if (o.foldable) {
      mark = mark
        .id(`hp-wt-${id}-${path}`)
        .cursor_pointer()
        .tooltip(o.open ? "畳む" : "開く")
        .on_click((e, cx) => {
          // ダブルクリックの 2 回目は数えない (開いてすぐ畳まない)
          if ((e?.click_count ?? 1) > 1) return;
          // 貼り付けた写しの印なら、畳んでから行の上の端を写しを貼った所まで送り戻す (頭のコメントの「題の貼り付け」。setFold の pin)
          this.setFold([o.key], !o.open, cx, o.pin ?? null);
        })
        .child(div().text_color(c.dim).child(o.open ? "▾" : "▸"));
    } else {
      mark = mark.child(" "); // 空きでも 1 行の高さを取る (横の線を上の段の 1 行目のまん中に引くため)
    }
    if (o.tick) {
      // 親の縦の線から印の欄の左の端まで (畳めない行は、空いた欄も通って ID の手前まで)。最後の子は、縦の線を欄の上からここまで引く
      mark = mark.child(line().left(left).top("50%").w(-left + (o.foldable ? 0 : g.S - 1)).h(1));
      if (o.tick === "corner") mark = mark.child(line().left(left).top(0).h("50%").w(1));
    }
    return v_flex()
      .flex_none()
      .w(g.S)
      .self_stretch()
      .child(mark)
      .child(div().flex_1().relative().when(o.tail, (el) => el.child(this.vline(g.x0, c))));
  }

  // 行の下の段 (steps・note) を、印の欄と間 (I) だけ下げて置く。pass なら左の溝に、この行から子へ下りる縦の線を通す
  treePiece(g, pass, padTop, content, c) {
    return h_flex()
      .items_start()
      .child(this.treeGutter(g, pass, c))
      .child(div().flex_1().min_w(0).pt(padTop).child(content));
  }

  // 子の行の段 (top か rest) の左に、親の溝を付ける。pass なら親の縦の線を通す (下に兄弟が続くとき)
  treeWrap(g, pass, piece, c) {
    return h_flex().items_start().child(this.treeGutter(g, pass, c)).child(piece.flex_1().min_w(0));
  }

  // 溝: 字下げの幅 (I) の空き。高さは並べた段に合わせ (self_stretch)、pass なら x0 に縦の線を上から下まで引く
  treeGutter(g, pass, c) {
    return div()
      .flex_none()
      .w(g.I)
      .self_stretch()
      .relative()
      .when(pass, (el) => el.child(this.vline(g.x0, c)));
  }

  // 兄弟の行の間 (と、親の上の段・段・一言と 1 つ目の子の間)。高さは h (px。小さく出す行が続く間は DONE.gap)。親の縦の線を通す
  treeSpacer(g, c, h = TREE.gap) {
    return h_flex().child(div().flex_none().w(g.I).h(h).relative().child(this.vline(g.x0, c)));
  }

  // 縦の線 (置いた箱の上から下まで)
  vline(x, c) {
    return div().absolute().left(x).top(0).bottom(0).w(1).bg(c.border);
  }

  // 進み具合の節 (type "flow")。steps を持つ行はトグルで開閉でき、全部 done の済んだ行は小さく薄く出して既定で 1 行に畳む。
  // 節内に畳める行が 1 つでもあれば、畳めない行も印の欄の幅だけ左を空けて頭をそろえる。pin は題の貼り付けの控え ({ y, list })
  flow(s, id, c, pin = null, sn = str(id)) {
    const raw = listOf(s.rows);
    if (raw.length === 0) return v_flex();
    const rows = raw.map(objOr);
    const anyFold = rows.some(foldableFlowRow);
    const g = { ...this.treeGeom(), sn, rn: this.treeOf(this.data).rowNames.get(sn) ?? flatRowToggleNames(rows, (r) => str(r.label)) };
    const items = [];
    let prev = null;
    let y = pin ? pin.y : 0;
    rows.forEach((r, ri) => {
      const done = isDoneFlowRow(r);
      const small = this.tiny || done;
      if (prev != null) {
        const h = prev && small ? DONE.gap : 10;
        items.push(div().h(h));
        y += h;
      }
      prev = small;
      const rk = `hp-fr-${id}-${ri}`;
      items.push(this.flowRow(r, ri, id, g, c, anyFold, done, pin ? { y, list: pin.list } : null));
      y += this.hOf(rk);
    });
    return v_flex().min_w(0).children(items);
  }

  // flow の 1 行。faint (全部 done の済んだ行) なら小さく薄く出す。開いた畳める行は頭の行を貼り付ける控えを pin.list に足す
  flowRow(r, ri, id, g, c, anyFold, faint, pin) {
    return this.withTiny(faint, () => {
      const small = this.tiny;
      const steps = listOf(r.steps);
      const foldable = foldableFlowRow(r);
      const rn = g.rn.get(String(ri)) ?? (str(r.id) !== "" ? str(r.id) : `@${str(r.label)}#0`);
      const key = toggleKey("r", g.sn, rn);
      const open = !foldable || this.isOpen(key, flowOpenByDefault(r));
      const rk = `hp-fr-${id}-${ri}`;
      const hk = `hp-fhr-${id}-${ri}`;
      const o = { foldable, open, key, anyFold, faint, small };
      if (pin && foldable && open) {
        const node = { y: pin.y, end: pin.y + this.hOf(rk), h: this.hOf(hk) + PIN.row * 2 + 1, kids: [], clone: null };
        node.clone = (top, at) =>
          this.withTiny(small, () =>
            this.pinStrip(top, node.h, c, this.flowHeadRow(r, ri, id, g, c, { ...o, pin: { y: node.y, at } }).px(PIN.card)),
          );
        pin.list.push(node);
      }
      return this.measure(
        v_flex()
          .id(rk)
          .min_w(0)
          .child(this.measure(this.flowHeadRow(r, ri, id, g, c, o).id(hk), hk))
          .when(open && steps.length > 0, (el) =>
            el.child(
              div()
                .min_w(0)
                .when(anyFold, (e) => e.pl(g.I))
                .pt(small ? 2 : 4)
                .child(this.stepRow(steps.map(stepOf), `${id}-${ri}`, c)),
            ),
          ),
        rk,
      );
    });
  }

  // flow の行の頭の行: [印の欄 (anyFold のとき)] | 🔔・label・sub。畳める行は頭の行を押すと開け閉めする。畳んだ済んだ行 (brief) は 1 行に収める
  flowHeadRow(r, ri, id, g, c, o) {
    const sfx = o.pin ? "-pin" : "";
    const fk = `${id}-${ri}${sfx}`;
    const label = str(r.label);
    const sub = str(r.sub);
    const brief = o.faint && o.foldable && !o.open;
    const nm = o.foldable && !o.open ? this.newMark(o.key, `hp-fn-${fk}`, c) : null;
    const ink = o.faint ? c.muted : c.fg;
    const briefText = label !== "" ? label : sub;
    const body = brief
      ? h_flex()
          .flex_1()
          .min_w(0)
          .overflow_hidden()
          .gap_x(4)
          .items_center()
          .when(!!nm, (el) => el.child(nm))
          .when(briefText !== "", (el) =>
            el.child(div().min_w(0).truncate().font_semibold().text_size(this.ts(12)).text_color(ink).child(briefText)),
          )
      : h_flex()
          .flex_1()
          .min_w(0)
          .flex_wrap()
          .gap_x(o.small ? 4 : 6)
          .gap_y(2)
          .items_center()
          .when(!!nm, (el) => el.child(nm))
          .child(div().min_w(0).font_semibold().text_size(this.ts(12)).text_color(ink).child(label))
          .when(sub !== "", (el) => el.child(div().min_w(0).text_size(this.ts(11)).text_color(c.muted).child(sub)));
    let inner = h_flex()
      .flex_1()
      .min_w(0)
      .items_start()
      .gap(g.gap)
      .when(o.small, (el) => el.text_size(this.ts(13)));
    if (o.anyFold) {
      inner = inner.child(
        h_flex()
          .flex_none()
          .w(g.S)
          .justify_center()
          .child(o.foldable ? div().text_color(c.dim).child(o.open ? "▾" : "▸") : " "),
      );
    }
    inner = inner.child(body);
    if (o.foldable) {
      inner = inner
        .id(`hp-ft-${fk}`)
        .cursor_pointer()
        .tooltip(o.open ? "畳む" : "開く")
        .on_click((e, cx) => {
          if ((e?.click_count ?? 1) > 1) return;
          this.setFold([o.key], !o.open, cx, o.pin ?? null);
        });
    }
    return h_flex().min_w(0).child(inner);
  }

  // 段の並び (flow の行と木の行)。段の札を › でつなぎ、入らなければ折り返す。key は段の札の id の頭 (hp-st-<key>-<何番目>)。at は木の行の
  // 押した印の { section, row } (flow の行は null。answer を見ない)。› は、両隣が done の段か小さく出す間は小さい (頭のコメントの「済んだもの」)
  stepRow(steps, key, c, at = null) {
    const items = [];
    const doneAt = (si) => objOr(steps[si]).state === "done";
    steps.forEach((st, si) => {
      if (si > 0) items.push(div().text_color(c.dim).text_size(this.ts(11, this.tiny || (doneAt(si - 1) && doneAt(si)))).child("›"));
      items.push(this.step(st, `${key}-${si}`, c, at));
    });
    return h_flex().flex_wrap().gap(this.tiny ? 3 : 4).items_center().children(items);
  }

  // 段の札。done の段と、小さく出す間 (済んだ行とその下・done の節) の段は、字と余白を小さくする (label の字は残す。頭のコメントの「済んだもの」)
  step(st, key, c, at = null) {
    const state = st.state ?? "todo";
    const label = st.label ?? ""; // label の無い段は印だけにする (undefined・null を字にしない)
    const tail = label === "" ? "" : ` ${label}`; // 印の後ろに付ける字
    const tiny = this.tiny || state === "done";
    let base = h_flex()
      .id(`hp-st-${key}`)
      .px(this.bs(7, tiny))
      .py(this.bs(2, tiny))
      .rounded(this.bs(6, tiny))
      .border_1()
      .text_size(this.ts(11, tiny))
      .gap(this.bs(4, tiny))
      .items_center();
    // answer のある木の段は押せる札にする (頭のコメントの「段の answer」。色・印・点滅は下のまま)
    if (at && st.answer != null && this.marksOn()) base = this.pressable(base, st, at, c);
    if (state === "done") return base.border_color(c.ok).text_color(c.ok).child(`✓${tail}`);
    // いまの段: working の枠と字に、同じ色を薄く敷いて点滅させる
    if (state === "active")
      return base
        .border_color(c.working)
        .when(!!c.workingBg, (el) => el.bg(c.workingBg))
        .text_color(c.working)
        .loop("opacity", { from: 0.55, to: 1, period: 1400 })
        .child(`●${tail}`);
    if (state === "blocked") return base.border_color(c.blocked).text_color(c.blocked).child(`■${tail}`);
    return base.border_color(c.border).text_color(c.dim).child(label);
  }

  // ---- 段の answer (頭のコメントの「段の answer」) ----

  // 押した段の印 (無ければ undefined)。問いのペインは印を扱わない
  pressOf(pk) {
    return this.marksOn() ? this.sp.cur.get(pk) : undefined;
  }

  // 木の行の段の並びと、そのすぐ下に、押した段の確かめか「送った」の行 (段の順に、印ごとに 1 つ)。at は行の { section, row }
  workSteps(steps, key, at, c) {
    const line = this.stepRow(steps, key, c, at);
    const boxes = [];
    const seen = new Set(); // 同じ鍵の段 (label と answer の同じ段) が 2 つあっても、確かめは 1 つ
    steps.forEach((st, si) => {
      if (st.answer == null) return;
      const pk = pressKey(at.section, at.row, st.label, st.answer);
      const m = this.pressOf(pk);
      if (!m || seen.has(pk)) return;
      seen.add(pk);
      boxes.push(this.pressBox(pk, m, `${key}-${si}`, c));
    });
    return boxes.length === 0 ? line : v_flex().min_w(0).gap(4).child(line).children(boxes);
  }

  // 押せる段の札: ポインタの形・hover・ヒントと、押したときの振る舞い (押すと確かめを出し、もう一度押すと「やめる」と同じ)。送った段と
  // 送っている段は押せない (ヒントだけ)。el は段の札 (id を付けたもの)
  pressable(el, st, at, c) {
    const info = { section: at.section, row: at.row, label: st.label, answer: st.answer };
    const pk = pressKey(info.section, info.row, info.label, info.answer);
    const m = this.pressOf(pk);
    if (m?.sent) return el.tooltip("送った (ハブが段を進めるまで、下に「送った」と出す)");
    if (this.sending === pk) return el.tooltip("送っています…");
    return el
      .cursor_pointer()
      .hover((s) => s.bg(c.raised))
      .tooltip(m ? "もう一度押すと、送らずに閉じる" : `押すと「${info.answer}」をハブに送る (送る前に確かめる)`)
      .on_click((e, cx) => {
        // ダブルクリックの 2 回目は数えない (開いてすぐ閉じない)
        if ((e?.click_count ?? 1) > 1) return;
        this.pressStep(info, cx);
      });
  }

  // 押した段の確かめ (印の sent が false): 枠のついた小さな箱に「「<answer>」を送る?」と「送る」「やめる」、その下に送れなかったわけ。送った
  // (sent が true) なら「「<answer>」を送った」の 1 行。key は段の札の id の後ろ (確かめは hp-sp-<key>、ボタンは hp-sps-<key>・hp-spc-<key>)
  pressBox(pk, m, key, c) {
    if (m.sent) return div().min_w(0).text_size(this.ts(11)).text_color(c.ok).child(`✓ 「${m.answer}」を送った`);
    const sending = this.sending === pk;
    const msg = str(this.stepMsg[pk]);
    // ダブルクリックの 2 回目は数えない (2 度送らない)
    const once = (fn) => (e, cx) => {
      if ((e?.click_count ?? 1) > 1) return;
      fn(cx);
    };
    return v_flex()
      .id(`hp-sp-${key}`)
      .min_w(0)
      .gap(this.bs(4))
      .px(this.bs(8))
      .py(this.bs(5))
      .rounded(this.bs(6))
      .border_1()
      .border_color(c.accent)
      .text_size(this.ts(11))
      .child(
        // 狭いときはボタンの組が字の次の行へ回る (右寄せ。ボタンは縮めない。字は縮んで折り返す)
        h_flex()
          .flex_wrap()
          .gap_x(8)
          .gap_y(4)
          .items_center()
          .child(div().flex_auto().min_w(0).text_color(c.fg).child(`「${m.answer}」を送る?`))
          .child(
            h_flex()
              .flex_none()
              .ml_auto()
              .gap(6)
              .items_center()
              .child(this.button(`hp-sps-${key}`, "送る", true, !this.busy, c, once((cx) => this.sendStep(pk, cx)), true))
              .child(this.button(`hp-spc-${key}`, "やめる", false, !sending, c, once((cx) => this.cancelStep(pk, cx)), true)),
          ),
      )
      .when(msg !== "", (el) => el.child(div().min_w(0).text_color(sending ? c.dim : c.warn).child(this.lines(msg))));
  }

  // 段を押した (①): 押した印を書いて確かめを出す。もう一度押すと「やめる」と同じ。送った段・送っている段は何もしない
  pressStep(info, cx) {
    const pk = pressKey(info.section, info.row, info.label, info.answer);
    if (this.sending === pk) return;
    const cur = this.sp.cur.get(pk);
    if (cur?.sent) return;
    if (cur) {
      this.cancelStep(pk, cx);
      return;
    }
    const entry = { section: info.section, row: info.row, label: info.label, answer: info.answer, at: new Date().toISOString(), sent: false };
    this.commitMarks(this.sp, (m) => (m.has(pk) ? null : new Map(m).set(pk, entry)), cx);
  }

  // 「やめる」: 何も送らず、押した印を外して確かめを閉じる (送った印は外さない。送っている段は何もしない)
  cancelStep(pk, cx) {
    if (this.sending === pk) return;
    delete this.stepMsg[pk];
    this.commitMarks(
      this.sp,
      (m) => {
        const e = m.get(pk);
        if (!e || e.sent) return null;
        const next = new Map(m);
        next.delete(pk);
        return next;
      },
      cx,
    );
  }

  // 「送る」: 押した段の answer を、問いの「送信」と同じ手 (sendToTerminal。hc send) で送り、送れたら印の sent を true にする。送れなければ
  // 確かめの中にわけを出し、印は sent が false のまま残す。送るのは 1 つずつ (問いの送信とも。busy)
  sendStep(pk, cx) {
    const m = this.sp.cur.get(pk);
    if (!m || m.sent || this.busy) return;
    this.busy = true;
    this.sending = pk;
    this.stepMsg[pk] = "送っています…";
    // await をまたぐ仕事は cx.spawn の cx でする (クリックの cx は、await の後には使えない)
    cx.spawn(async (cx) => {
      try {
        const res = await this.sendToTerminal(m.answer, cx, (msg) => {
          this.stepMsg[pk] = msg;
        });
        if (!res.ok) {
          this.stepMsg[pk] = res.msg;
          return;
        }
        delete this.stepMsg[pk];
        const op = (cur) => {
          const e = cur.get(pk);
          return !e || e.sent ? null : new Map(cur).set(pk, { ...e, sent: true });
        };
        this.stageMarks(this.sp, op);
        cx.notify();
        // 送ったことを書けなければ、印は sent が false に戻る (ハブは押した印からも数える)。わけは上の行 (印のファイルのわけ) にも出る
        if (!(await this.writeMarks(this.sp, op))) this.stepMsg[pk] = `${res.term} に送ったが、押した印に送ったことを書けない`;
      } catch (e) {
        this.stepMsg[pk] = `止まった: ${e}`;
      } finally {
        this.busy = false;
        this.sending = null;
        cx.notify();
      }
    });
    cx.notify();
  }

  // 図の場所: "mods/" で始まるものはそのまま (herdr-app の home から)、ほかは MEDIA の下から。
  // image() は herdr-app の home の外 (scratchpad など) を読めない (絶対パスを渡すと何も出ない)
  imagePath(src) {
    return src.startsWith("mods/") ? src : `${MEDIA}/${src}`;
  }

  // 図 (絵と、その上に重ねる marks) を k 倍で描く。panel のペインと大きく見る小窓で同じものを使う。decorate は、子を足す前の箱に
  // id やクリックを付ける関数。縮めない (flex_none。小窓の図の欄で縦に縮められると、marks が絵からずれる)
  figure(s, id, W, H, k, c, decorate = (el) => el) {
    const src = this.imagePath(typeof s.src === "string" ? s.src : ""); // 字でない src は空の字 (図は出ない。imagePath で投げない)
    // 配列でない marks は描かない (pjp hub bake も焼かない)
    const marks = (Array.isArray(s.marks) ? s.marks : []).map((m, mi) => this.mark(m, `${id}-${mi}`, k, c)).filter(Boolean);
    return decorate(div())
      .relative()
      .flex_none()
      .w(W * k)
      .h(H * k)
      .child(image(src).w(W * k).h(H * k))
      .children(marks);
  }

  // panel のペインの図。ペインの幅に合わせて縮め・大きくし (PIC)、クリックで大きく見る小窓を開く
  picture(s, id, c) {
    const W = sizeOr(s.width, 520);
    const H = sizeOr(s.height, 300);
    // on_size_change の幅はアプリの zoom を掛けた後の logical px、w()・h() の px は zoom を掛ける前の px なので、zoom で割ってから
    // 比べる (herdr-app の release notes の図も width / settings().zoom)。幅を知るまで (最初の描画) は等倍
    const avail = this.width == null ? null : this.width / appZoom() - PIC.pad;
    const k = avail == null ? 1 : clamp(avail / W, PIC.min, PIC.max);
    return v_flex()
      .gap(6)
      .child(
        this.figure(s, id, W, H, k, c, (el) =>
          el
            .id(`hp-pic-${id}`)
            .cursor_pointer()
            .hover((st) => st.opacity(0.9))
            .tooltip("クリックで大きく見る (Esc で閉じる)")
            .on_click((_, cx) => this.openBig(s, cx)),
        ),
      )
      .child(
        // 図の説明と、押すと大きく見られるというヒント。狭いときは説明が縮んで折り返し、ヒントは右に残る
        h_flex()
          .gap(8)
          .items_start()
          .when(!!s.caption, (el) =>
            el.child(div().flex_1().min_w(0).text_size(this.ts(11)).text_color(c.muted).child(TextView.markdown(`hp-cap-${id}`, s.caption))),
          )
          .child(div().flex_none().ml_auto().text_size(this.ts(10)).text_color(c.dim).child("クリックで拡大")),
      );
  }

  // 図を大きく見る小窓を開く。開くのはこの mod (MOD の名前) で、props.image に図の節を渡す。写しを試すときは MOD を写しの名前に
  // 書き換える (書き換えないと、写しの図から本物の pjp-hub-panel の小窓が開く)
  openBig(s, cx) {
    try {
      openOverlay({ mod: NAME, kind: BIG.kind, width: BIG.width, height: BIG.height, props: { image: s } });
      // 前に開けなかったわけが残っていれば消す (ほかのわけは残す)
      if (this.status.startsWith(BIG_FAIL)) {
        this.status = "";
        cx.notify();
      }
    } catch (e) {
      this.status = `${BIG_FAIL}: ${e}`;
      cx.notify();
    }
  }

  // 大きく見る小窓を閉じる (1 回だけ)。herdr-app が閉じた後 (close が呼ばれた後) は何もしない
  closeBig() {
    if (this.bigClosed) return;
    this.bigClosed = true;
    const id = props()?.overlay;
    if (id != null) closeOverlay(id);
  }

  // herdr-app がこの写しを閉じるとき (ペインや小窓が閉じた。Esc や外のクリックで閉じた小窓も) に 1 回呼ばれる
  async close() {
    this.bigClosed = true;
    this.closed = true;
  }

  // 大きく見る小窓。上の行に図の題・閉じ方・「閉じる」、まん中の欄に図 (欄に縦横とも収める)、下に図の説明
  renderBig(c) {
    const s = this.big;
    const W = sizeOr(s.width, 520);
    const H = sizeOr(s.height, 300);
    const z = appZoom();
    const box = this.bigBox;
    // 図の欄の大きさ (zoom で割った px) に縦横とも収める。欄の大きさを知るまで (最初の描画) は等倍
    // 上限は BIG.max 倍 (ミニ絵は、開くときに足した bigMax 倍)
    const max = typeof s.bigMax === "number" && Number.isFinite(s.bigMax) && s.bigMax > 0 ? s.bigMax : BIG.max;
    const k = box ? clamp(Math.min(box.width / z / W, box.height / z / H), PIC.min, max) : 1;
    return v_flex()
      .id("hp-big")
      .track_focus(this.handle)
      .on_key_down((e, cx) => {
        if (e.key !== "escape") return;
        this.closeBig();
        cx.stop_propagation();
      })
      .size_full()
      .min_h(0)
      .p(12)
      .gap(8)
      .bg(c.t.popover ?? c.surface) // herdr-app の dialog の mod (confirm・worktree) と同じく、地を塗る
      .text_size(this.fs(13))
      .text_color(c.fg)
      .child(
        h_flex()
          .gap(8)
          .items_center()
          .child(div().flex_1().min_w(0).text_size(this.fs(15)).font_semibold().child(s.title ?? ""))
          .child(div().flex_none().text_size(this.fs(11)).text_color(c.dim).child("Esc・図のクリックで閉じる"))
          .child(this.button("hp-big-close", "閉じる", false, true, c, () => this.closeBig())),
      )
      .child(
        // 図の欄: 残りの高さを取り (flex_1・min_h(0))、図に押し広げられない (overflow_hidden)。図はまん中に置く
        v_flex()
          .id("hp-big-body")
          .flex_1()
          .min_h(0)
          .min_w(0)
          .overflow_hidden()
          .items_center()
          .justify_center()
          .cursor_pointer()
          // ダブルクリックの 2 回目は数えない (panel の図をダブルクリックすると、2 回目が開いたばかりの小窓に落ちる)
          .on_click((e) => {
            if ((e?.click_count ?? 1) > 1) return;
            this.closeBig();
          })
          .on_size_change((size, cx) => {
            const b = this.bigBox;
            if (!b || Math.abs(b.width - size.width) > 1 || Math.abs(b.height - size.height) > 1) {
              this.bigBox = { width: size.width, height: size.height };
              cx.notify();
            }
          })
          .child(this.figure(s, s.id ?? "big", W, H, k, c)),
      )
      .when(!!s.caption, (el) =>
        el.child(div().text_size(this.fs(12)).text_color(c.muted).child(TextView.markdown("hp-big-cap", s.caption).selectable(true))),
      );
  }

  // 図に重ねる mark 1 つ。1 つの mark の誤りで panel 全体を描けなくしない: オブジェクトでない mark は描かず (null)、period・speed・color・
  // label の text は herdr-app が投げない値にして渡す (頭のコメントの「marks の period」)
  mark(m, key, k, c) {
    if (m === null || typeof m !== "object") return null;
    const color = this.paint(c, m.color, c.accent);
    if (m.kind === "flow") {
      // 一方向に流れる点。loop は行って戻るので向きを出せない。点を並べた輪 (ring.svg) を spin で回し、矢印の外接矩形で
      // 切り抜く。輪の点の通り道が矢印の中点で矢印に接し、時計回りの向きが矢印の向きになるように輪の中心を置く。
      // 輪の倍率は 2 の 1/4 乗の刻みに丸める (svg() は描く大きさごとに絵を作って持つ。ペインの境を動かしても作る絵の数を抑える)
      const s = Math.max(2 ** (Math.round(Math.log2(Math.max(k, 0.6)) * 4) / 4), 0.6);
      const D = 600 * s; // ring.svg の大きさ
      const R0 = 292 * s; // 点の通り道の半径
      const pad = 4 * s + 1; // 点の半径 + 1
      const x1 = m.x1 * k, y1 = m.y1 * k, x2 = m.x2 * k, y2 = m.y2 * k;
      const len = Math.hypot(x2 - x1, y2 - y1) || 1;
      const ux = (x2 - x1) / len, uy = (y2 - y1) / len;
      const phi = Math.atan2(-ux, uy); // 時計回りの接線が (ux, uy) になる輪の上の角
      const cx = (x1 + x2) / 2 - R0 * Math.cos(phi);
      const cy = (y1 + y2) / 2 - R0 * Math.sin(phi);
      // 切り抜きは矢印の向きと直角の側にだけ広げる (縦の矢印なら左右だけ)。点は矢印の端で切れ、箱から出て箱へ入って見える
      const padX = pad * Math.abs(uy);
      const padY = pad * Math.abs(ux);
      const left = Math.min(x1, x2) - padX;
      const top = Math.min(y1, y2) - padY;
      // 輪が 1 回りする ms。speed (px/s) は無い・数でない・0 以下なら 40。とても遅い speed で有限でなくなったら、既定の速さの ms
      const turn = (speed) => ((2 * Math.PI * R0) / speed) * 1000;
      const period = Math.round(periodOr(turn(positiveOr(m.speed, 40)), turn(40)));
      return div()
        .id(`hp-mk-${key}`)
        .absolute()
        .left(left)
        .top(top)
        .w(Math.abs(x2 - x1) + 2 * padX)
        .h(Math.abs(y2 - y1) + 2 * padY)
        .overflow_hidden()
        .child(svg(`${MOD}/ring.svg`).absolute().left(cx - D / 2 - left).top(cy - D / 2 - top).size(D).text_color(color).spin(period));
    }
    if (m.kind === "pulse") {
      return div()
        .id(`hp-mk-${key}`)
        .absolute()
        .left(m.x * k)
        .top(m.y * k)
        .w(m.w * k)
        .h(m.h * k)
        .rounded((m.radius ?? 8) * k)
        .border_2()
        .border_color(color)
        .loop("opacity", { from: 0.15, to: 1, period: periodOr(m.period, 1600) });
    }
    if (m.kind === "dot") {
      const size = (m.size ?? 9) * Math.max(k, 0.6);
      const half = size / 2;
      let el = div()
        .id(`hp-mk-${key}`)
        .absolute()
        .left(m.x1 * k - half)
        .top(m.y1 * k - half)
        .w(size)
        .h(size)
        .rounded(size)
        .bg(color);
      const period = periodOr(m.period, 2200);
      if (m.x1 !== m.x2) el = el.loop("left", { from: m.x1 * k - half, to: m.x2 * k - half, period, easing: "linear" });
      if (m.y1 !== m.y2) el = el.loop("top", { from: m.y1 * k - half, to: m.y2 * k - half, period, easing: "linear" });
      return el;
    }
    if (m.kind === "label") {
      // 字・数・真偽は字にする。ほか (オブジェクトなど) は herdr-app の child() が投げるので空の字 (pjp hub bake は焼かない)
      const text = ["string", "number", "boolean"].includes(typeof m.text) ? String(m.text) : "";
      return div()
        .absolute()
        .left(m.x * k)
        .top(m.y * k)
        .text_size(Math.max(9, (m.size ?? 12) * k))
        .text_color(this.paint(c, m.color, c.fg))
        .child(text);
    }
    return null;
  }

  // ボタン。small は段の確かめの小さなボタン (高さ・余白・角・字を小さく)
  button(id, label, primary, enabled, c, onClick, small = false) {
    return h_flex()
      .id(id)
      .flex_none()
      .h(this.fs(small ? 22 : 30))
      .px(this.fs(small ? 8 : 12))
      .items_center()
      .rounded(this.fs(small ? 6 : 8))
      .border_1()
      .border_color(primary && enabled ? c.solid : c.border)
      .bg(primary && enabled ? c.solid : c.raised)
      .text_color(enabled ? (primary ? c.solidFg : c.fg) : c.dim)
      .text_size(this.fs(small ? 11 : 12))
      .when(enabled, (el) => el.cursor_pointer().hover((s) => s.opacity(0.88)).on_click(onClick))
      .child(label);
  }

  // 上の行の「− <今の %> +」。押すと panel の文字だけを 1 刻みずつ上げ下げし、% で既定に戻す (アプリの zoom は替えない)。
  // 組の大きさは panel の % に従わない (atBase)。% の札は「200%」が入る幅を初めから取る。どちらも、押しても組の幅が変わらず、
  // 右に寄せた組の「−」と「%」がポインタの下から動かないため
  zoomControls(z, c) {
    const seg = (id, label, tip, enabled, onClick, color, offColor = c.dim) =>
      h_flex()
        .id(id)
        .flex_none()
        .h(atBase(22))
        .min_w(atBase(22))
        .px(atBase(5))
        .justify_center()
        .items_center()
        .rounded(atBase(5))
        .text_size(atBase(12))
        .text_color(enabled ? color : offColor)
        .tooltip(tip)
        .when(enabled, (el) => el.cursor_pointer().hover((s) => s.bg(c.raised)).on_click(onClick))
        .child(label);
    const changed = z !== ZOOM.def;
    // 押したときの % は、描いたときの z でなく shared から読み直す (描き直す前に 2 回押しても 2 刻み進む)
    const step = (dir) => (_, cx) => this.setZoom(zoomStep(this.zoom(), dir), cx);
    return h_flex()
      .id("hp-zoom")
      .flex_none()
      .gap(atBase(2))
      .p(1)
      .items_center()
      .rounded(atBase(6))
      .border_1()
      .border_color(c.border)
      .child(seg("hp-zoom-out", "−", `panel の文字を小さく (${ZOOM.min}% まで)`, z > ZOOM.min, step(-1), c.fg))
      .child(
        seg(
          "hp-zoom-reset",
          `${z}%`,
          changed ? `既定 (${ZOOM.def}%) に戻す` : `panel の文字の大きさ (既定 ${ZOOM.def}%)`,
          changed,
          (_, cx) => this.setZoom(ZOOM.def, cx),
          c.accent, // 既定から変えているときは accent で出し、押すと戻せると分かるようにする
          c.muted,
        ).min_w(atBase(46)),
      )
      .child(seg("hp-zoom-in", "+", `panel の文字を大きく (${ZOOM.max}% まで)`, z < ZOOM.max, step(1), c.fg));
  }

  // ---- 題の貼り付け (頭のコメントの「題の貼り付け」) ----

  // 測った高さ・幅 (on_size_change の大きさを zoom で割った、w()・h() と同じ px)。まだ測っていなければ 0
  hOf(key) {
    return this.hs[key] ?? 0;
  }

  wOf(key) {
    return this.ws[key] ?? 0;
  }

  // el (id を付けた div・h_flex・v_flex) の高さを key で測る。変わったら描き直す (位置は前の描画で測った高さから出すので、変わった次の描画で合う)
  measure(el, key) {
    return el.on_size_change((size, cx) => this.takeSize(this.hs, key, size.height, cx));
  }

  measureW(el, key) {
    return el.on_size_change((size, cx) => this.takeSize(this.ws, key, size.width, cx));
  }

  takeSize(book, key, v, cx) {
    const n = v / appZoom();
    if (Math.abs((book[key] ?? -1) - n) <= 0.5) return;
    book[key] = n;
    cx.notify();
  }

  // スクロールの位置の上限 (中身が欄より低ければ 0)
  scrollMax() {
    return Math.max(0, this.contentH - this.viewH);
  }

  // スクロールの位置を v にする (0 から上限まで)。変わったら描き直す
  scrollTo(v, cx) {
    const next = clamp(v, 0, this.scrollMax());
    if (Math.abs(next - this.scrollY) < 0.01) return;
    this.scrollY = next;
    cx.notify();
  }

  // 貼り付ける題を決める (ふつうの sticky header と同じ動き)。nodes は同じ並びの控え ({ y: 上の端, end: 下の端 (中身の中の px), h: 写しの
  // 高さ, kids, clone })、s はスクロールの位置、O はこの深さの題を貼る所 (欄の上の端から。親の写しの下の端)。上の端が O より上へ流れ、下の端が
  // まだ O より下にある控え (並びの中に 1 つしかない) の写しを、O か、控えの下の端に押し上げられた所に貼り、その kids を写しの下の端で続けて見る。
  // out に { n, top, at } を親から順に足す
  pinLayout(nodes, s, O, out) {
    for (const n of nodes) {
      if (!n.clone || !(n.y < s + O && n.end > s + O)) continue;
      const top = Math.min(O, n.end - s - n.h);
      out.push({ n, top, at: O });
      this.pinLayout(n.kids, s, top + n.h, out);
      return;
    }
  }

  // 写しの題の帯: 節のカードの幅 (一覧の左右の余白の内) に、カードの地の色を塗り、カードの左右の枠と下の区切りの線を引く。inner (題の行。
  // 左右の余白は inner が持つ) を上下のまん中に置く。字の大きさを継ぐ字はカードと同じ大きさ (済んだ節の中なら小さい)
  pinStrip(top, h, c, inner) {
    return v_flex()
      .absolute()
      .left(PIN.list)
      .right(PIN.list)
      .top(top)
      .h(h)
      .overflow_hidden()
      .justify_center()
      .bg(c.surface)
      .border_l_1()
      .border_r_1()
      .border_b_1()
      .border_color(c.border)
      .text_size(this.ts(13))
      .child(inner);
  }

  // 一覧の欄: スクロールの位置を mod が持ち (on_scroll_wheel で動かし、中身を absolute の top で送る)、貼り付けた題の写しと、スクロールの
  // つまみを重ねる。body は一覧の要素、pins は題の貼り付けの控え (render が作る)。herdr-app の mod の API はスクロールの欄の位置を読む手を
  // 持たない (ScrollHandle は scroll_to_item だけ) ので、overflow_y_scrollbar を使わない (頭のコメントの「題の貼り付け」)
  listView(body, pins, c) {
    this.scrollY = clamp(this.scrollY, 0, this.scrollMax());
    const s = this.scrollY;
    const placed = [];
    this.pinLayout(pins, s, 0, placed);
    // 深い写しを先に描き、親の写しを上に重ねる (押し上げられた子の写しは親の写しの下へ隠れる)
    const clones = placed.reverse().map(({ n, top, at }) => n.clone(top, at));
    const max = this.scrollMax();
    const vh = this.viewH;
    let bar = null;
    if (max > 0.5 && vh > 0) {
      const th = Math.max(PIN.bar.min, (vh * vh) / this.contentH);
      const span = Math.max(1, vh - th);
      bar = div()
        .id("hp-thumb")
        .absolute()
        .right(PIN.bar.right)
        .top((span * s) / max)
        .w(PIN.bar.w)
        .h(th)
        .rounded(PIN.bar.w / 2)
        .bg(c.muted)
        .opacity(this.drag ? 0.7 : 0.35)
        .hover((st) => st.opacity(0.7))
        .on_mouse_down("left", (e, cx) => {
          cx.stop_propagation();
          this.drag = { y: e.position.y / appZoom(), s: this.scrollY, k: max / span };
          cx.notify();
        });
    }
    const endDrag = (cx) => {
      if (!this.drag) return;
      this.drag = null;
      cx.notify();
    };
    return div()
      .id("hp-list")
      .flex_1()
      .min_h(0)
      .relative()
      .overflow_hidden()
      .on_size_change((size, cx) => {
        const h = size.height / appZoom();
        if (Math.abs(this.viewH - h) <= 0.5) return;
        this.viewH = h;
        cx.notify();
      })
      .on_scroll_wheel((e, cx) => this.scrollTo(this.scrollY - (e?.delta?.y ?? 0) / appZoom(), cx))
      // つまみを引く: 押した所から動いた分を、つまみの動ける幅と中身の送れる幅の比で位置に直す。離す・欄の外へ出ると止める (mod の API の
      // on_mouse_move はボタンを押しているかを渡さない)
      .on_mouse_move((e, cx) => {
        if (this.drag) this.scrollTo(this.drag.s + (e.position.y / appZoom() - this.drag.y) * this.drag.k, cx);
      })
      .on_mouse_up("left", (_, cx) => endDrag(cx))
      .on_hover((on, cx) => {
        if (!on) endDrag(cx);
      })
      .child(
        v_flex()
          .id("hp-content")
          .absolute()
          .left(0)
          .right(0)
          .top(-s)
          .p(PIN.list)
          .gap(PIN.gap)
          .on_size_change((size, cx) => {
            const h = size.height / appZoom();
            if (Math.abs(this.contentH - h) <= 0.5) return;
            this.contentH = h;
            cx.notify();
          })
          .children(body.map((el, i) => this.measure(v_flex().id(`hp-b-${i}`).min_w(0).child(el), `hp-b-${i}`))),
      )
      .children(clones)
      .when(!!bar, (el) => el.child(bar));
  }

  render(cx) {
    const c = this.colors();
    const z = this.zoom();
    this.k = (TEXT_BASE * z) / 100; // この描画の fs() の倍率
    this.tiny = false; // 小さく出す間は、節と木の行を作る間だけ (withTiny)
    if (this.big) return this.renderBig(c);
    const d = this.data;
    const role = this.role();
    const known = role === null || ROLES.includes(role);
    const r = known ? role : null; // 知らない値は、無いときと同じに出す
    const qs = r === "summary" ? [] : (d?.questions ?? []);
    const secs = r === "questions" ? [] : (d?.sections ?? []);
    const text = r === "summary" ? "" : this.answerText();
    const ready = !!text && !this.busy;

    const body = [];
    const pins = []; // 題の貼り付けの控え (節のカード。中の Q&A の項目・木の行はその kids)
    if (!known) body.push(div().text_color(c.blocked).child(`props.role が分からない: ${JSON.stringify(role)} (summary か questions。無ければ両方を出す)`));
    if (this.error) body.push(div().text_color(c.blocked).child(this.error));
    // 印のファイル (消す印・押した印) を読み書きできなかったわけ
    // (開け閉めの覚えのファイルも。頭のコメントの「開け閉めの覚え」)
    if (this.marksOn()) for (const b of [this.dm, this.sp, this.vw]) if (b.error) body.push(div().text_color(c.blocked).child(b.error));
    if (r === "questions") {
      qs.forEach((q, qi) => body.push(this.questionCard(q, qi, c)));
      if (!this.error && d && qs.length === 0) body.push(div().text_color(c.muted).child("問いはありません"));
    } else {
      if (qs.length > 0) {
        body.push(div().text_size(this.fs(12)).font_semibold().text_color(c.accent).child(`質問 (${qs.length})`));
        qs.forEach((q, qi) => body.push(this.questionCard(q, qi, c)));
      }
      // 消す印を付けた後に panel.json が変わった節は出さない (頭のコメントの「節を消す印」)
      const shown = this.shownSections(secs);
      if (shown.length > 0) {
        if (qs.length > 0) body.push(div().h(4), div().text_size(this.fs(12)).font_semibold().text_color(c.muted).child("いまの状況"));
        // 節の上の端は、一覧の上の余白と、前の要素の高さと間の和 (前の描画で測った高さ。題の貼り付けの控え)
        const yAt = (k) => {
          let y = PIN.list;
          for (let j = 0; j < k; j++) y += this.hOf(`hp-b-${j}`) + PIN.gap;
          return y;
        };
        shown.forEach(({ s, i }) => body.push(this.section(s, i, c, { y: yAt(body.length), list: pins })));
      }
      if (!this.error && d && qs.length === 0 && shown.length === 0) body.push(div().text_color(c.muted).child("出すものはありません"));
    }
    // 上の帯の題。問いのペインは見出しと件数 (updated も出さない)、ほかは panel.json の title
    const heading = r === "questions" ? (qs.length > 0 ? `問い (${qs.length})` : "問い") : (d?.title ?? "ハブ");
    // 上の帯の開け閉めのボタン (panel 全体)。節を出し、開け閉めを覚えるペインで、節が 1 つでもあるときだけ (頭のコメントの「開け閉めの覚え」。
    // 題の行の下の 1 行に右寄せで並べる)
    const foldAll = r !== "questions" && this.marksOn() && this.treeOf(d).roots.length > 0;
    // 問いを開くボタンの帯 (まとめのペインだけ。頭のコメントの「問いを開くボタン」)
    const openBar = r === "summary" && d ? this.openBar(c) : null;

    const hint = this.status || (text ? "Enter (このペインで) か「送信」で送る" : "");
    // 答えの欄: 上の帯のすぐ下に置き、下の区切りで一覧と分ける (頭のコメントの role の「答えの欄」。下端は herdr-app の通知と重なる)
    const answerBar =
      qs.length === 0
        ? null
        : v_flex()
            .flex_none()
            .px(14)
            .py(10)
            .gap(8)
            .border_b_1()
            .border_color(c.border)
            .child(
              // 1 行目: わけの字 | ボタンの組 (右寄せで、欄の右上)。狭いときはボタンの組がわけの字の次の行へ回り、組も入らなければ
              // 「送信」が次の行へ回る (どちらも右寄せ。ボタンは縮めない。わけの字は縮んで折り返す)
              h_flex()
                .flex_wrap()
                .gap(8)
                .items_center()
                .when(hint !== "", (el) => el.child(div().flex_auto().min_w(0).text_size(this.fs(11)).text_color(c.dim).child(this.lines(hint))))
                .child(
                  h_flex()
                    .min_w(0)
                    .ml_auto()
                    .flex_wrap()
                    .justify_end()
                    .gap(8)
                    .items_center()
                    .child(this.button("hp-paste", "入力欄に入れる", false, ready, c, (_, cx) => this.deliver(cx, false)))
                    .child(this.button("hp-send", "送信", true, ready, c, (_, cx) => this.deliver(cx, true))),
                ),
            )
            // その下に答えの文。答えは問いごとに 1 行 (貼る文と同じく改行で区切る)
            .child(div().text_size(this.fs(12)).text_color(text ? c.fg : c.dim).child(text ? this.lines(text) : "選択肢を選ぶと、ここに答えの文が出ます"));

    return v_flex()
      .id("hp")
      .track_focus(this.handle)
      .on_key_down((e, cx) => {
        // まとめのペインは送らない (Enter も素通し)
        if (e.key !== "enter" || r === "summary") return;
        if (ready) this.deliver(cx, true);
        cx.stop_propagation();
      })
      .on_size_change((size, cx) => {
        if (this.width === null || Math.abs(this.width - size.width) > 1) {
          this.width = size.width;
          cx.notify();
        }
      })
      .size_full()
      .min_h(0)
      .text_size(this.fs(13))
      .text_color(c.fg)
      .child(
        // 上の行: 題と更新の時刻の欄 | 文字の大きさの組。組は折り返さずに右上に留め (items_start)、押しても動かない。狭いときは欄の中で、
        // 更新の時刻が次の行へ回り、題は縮んで折り返す。節を出すペインは、その下に開け閉めのボタンを右寄せで置く (頭のコメントの「開け閉めの覚え」)
        v_flex()
          .px(14)
          .py(10)
          .gap(6)
          .border_b_1()
          .border_color(c.border)
          .child(
            h_flex()
              .gap(8)
              .items_start()
              .child(
                h_flex()
                  .flex_1()
                  .min_w(0)
                  .min_h(BAR_H) // 1 行の題を組と上下の中ほどにそろえる (題が組より高くなれば欄が伸び、組は上に留まる)
                  .flex_wrap()
                  .content_center()
                  .gap_x(8)
                  .gap_y(2)
                  .items_center()
                  .child(div().flex_auto().min_w(0).text_size(this.fs(15)).font_semibold().child(heading))
                  .when(r !== "questions" && !!d?.updated, (el) =>
                    el.child(div().flex_none().ml_auto().text_size(this.fs(11)).text_color(c.dim).child(d.updated)),
                  ),
              )
              .child(this.zoomControls(z, c)),
          )
          .when(foldAll, (el) => el.child(this.foldButtons("hp-fold-all", this.panelActions(), c, null, true))),
      )
      .when(!!answerBar, (el) => el.child(answerBar))
      .when(!!openBar, (el) => el.child(openBar))
      .child(this.listView(body, pins, c))
      // 答えの欄が無いとき (問いが無い・まとめのペイン) のわけの行は、今までどおり一番下に出す
      .when(!answerBar && !!this.status, (el) =>
        el.child(div().px(14).py(6).border_t_1().border_color(c.border).text_size(this.fs(11)).text_color(c.dim).child(this.lines(this.status))),
      );
  }
}
