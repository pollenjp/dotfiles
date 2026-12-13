# herdr-app の同梱の mod の写し

`spaces/` は、herdr-app 0.1.18 に同梱の spaces mod (herdr-app の `mods/spaces/`) を元のまま写したもの (0.1.19・0.1.20 の同梱も同じ中身。
Windows の herdr-app は改行を CRLF で書くが、ここは LF)。herdr-app は Apache License 2.0 で配られている (license の写しは隣の [`LICENSE`](LICENSE))。

- [`../mods/pjp-spaces/`](../mods/pjp-spaces/) は、これを元に替えた mod (替えた所には「pjp-spaces:」の注を付けてある)
- herdr-app を上げて元が変わったら、ここを新しい元に替え、元との差を pjp-spaces に取り込む (手順は skill pjp-hc-hub の
  `references/spaces.md`。ここは 3-way の元で、runner の手順 herdr-app-pjp-spaces は置かない。runner の試験が、ここに元があることを確かめる)
- herdr-app 0.1.19 から、同梱の layout main は Spaces を mod `sheet-side` で描き、この元を使わない。元は自分の layout から使える mod として
  同梱に残っている (0.1.20 の同梱の `AGENTS.md`)
