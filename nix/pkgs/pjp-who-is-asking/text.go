package main

import (
	"fmt"
	"regexp"
	"strings"
	"unicode"
	"unicode/utf8"
)

// isSpace は空白か。Unicode の White_Space に、情報区切り (U+001C〜U+001F) を足したもの。
func isSpace(r rune) bool {
	return unicode.IsSpace(r) || (r >= 0x1c && r <= 0x1f)
}

// safe は、制御文字を \xNN (U+2028・U+2029 は \uNNNN) にする。
//
// 木に出すラベル (argv・コマンドライン) は要求元が決められる。改行や ESC をそのまま出すと、偽の行を差し込んだり端末を操作したりできる。
// C1 (U+0080〜U+009F。U+0085 は改行、U+009B は CSI として効く端末がある) と、Unicode の行・段落の区切りも同じ扱いにする。
func safe(s string) string {
	var b strings.Builder
	for _, r := range s {
		switch {
		case r < 0x20 || (r >= 0x7f && r <= 0x9f):
			fmt.Fprintf(&b, `\x%02x`, r)
		case r == 0x2028 || r == 0x2029:
			fmt.Fprintf(&b, `\u%04x`, r)
		default:
			b.WriteRune(r)
		}
	}
	return b.String()
}

var shellSafe = regexp.MustCompile(`^[A-Za-z0-9_@%+=:,./-]+$`)

// joinArgv は表示用に argv をつなぐ。1 つの引数に空白があっても区切りが分かるよう、シェルの引用を使う。
func joinArgv(argv []string) string {
	quoted := make([]string, len(argv))
	for i, a := range argv {
		if shellSafe.MatchString(a) {
			quoted[i] = a
		} else {
			quoted[i] = "'" + strings.ReplaceAll(a, "'", `'"'"'`) + "'"
		}
	}
	return strings.Join(quoted, " ")
}

// baseName は最後の / の後ろ。
func baseName(path string) string {
	return path[strings.LastIndex(path, "/")+1:]
}

// decode は b を UTF-8 として読み、壊れた所を U+FFFD にする (途中で切れた 1 文字は 1 つ、ほかは 1 バイトに 1 つ)。
func decode(b []byte) string {
	var out strings.Builder
	for len(b) > 0 {
		r, size := utf8.DecodeRune(b)
		if r == utf8.RuneError && size == 1 {
			size = brokenLen(b)
		}
		out.WriteRune(r)
		b = b[size:]
	}
	return out.String()
}

// brokenLen は、壊れた所の頭から、1 文字の途中までとして読めるバイト数 (1 以上)。
func brokenLen(b []byte) int {
	lead, low, high, want := b[0], byte(0x80), byte(0xbf), 0
	switch {
	case lead >= 0xc2 && lead <= 0xdf:
		want = 1
	case lead >= 0xe0 && lead <= 0xef:
		want = 2
	case lead >= 0xf0 && lead <= 0xf4:
		want = 3
	}
	switch lead { // 2 バイト目の範囲が狭いもの (短く書ける字・サロゲート・U+10FFFF より先)
	case 0xe0:
		low = 0xa0
	case 0xed:
		high = 0x9f
	case 0xf0:
		low = 0x90
	case 0xf4:
		high = 0x8f
	}
	n := 1
	for n <= want && n < len(b) && b[n] >= low && b[n] <= high {
		low, high = 0x80, 0xbf
		n++
	}
	return n
}
