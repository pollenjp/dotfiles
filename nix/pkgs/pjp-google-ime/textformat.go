package main

import (
	"errors"
	"fmt"
	"math"
	"math/big"
	"slices"
	"strconv"
	"strings"
	"unicode"
	"unicode/utf8"
)

// protobuf のテキスト形式 (config.txtpb) の読み書き。repo に置いたテキストと、runner (Rust) が書くテキストと同じ字にするため、Python の
// protobuf の text_format (MessageToString(as_utf8=True) と Parse) と同じ形で書き、同じものを読む:
//
//   - 書き: 値のある項目を番号の順に「名前: 値」(メッセージは「名前 {」と 2 字下げ) で書く。string は UTF-8 のまま、制御文字と引用符と \ だけを
//     エスケープし、UTF-8 でないバイトは \ooo にする。bytes は表示できる ASCII のほかを全部エスケープする
//   - 読み: 項目の区切りの , と ;、メッセージの < > と 名前: {、短い repeated (名前: [a, b])、隣り合う引用、8 進と 16 進の整数も読む。
//     repeated でない項目が 2 度出たら誤りにする

// formatText は m をテキスト形式にする。
func formatText(m *message) string {
	var b strings.Builder
	writeFields(&b, m, "")
	return b.String()
}

func writeFields(b *strings.Builder, m *message, indent string) {
	for _, f := range m.typ.fields {
		for _, v := range m.fields[f.number] {
			b.WriteString(indent + f.name)
			if f.kind == kindMessage {
				b.WriteString(" {\n")
				writeFields(b, v.msg, indent+"  ")
				b.WriteString(indent + "}\n")
			} else {
				b.WriteString(": " + formatValue(f, v) + "\n")
			}
		}
	}
}

func formatValue(f *field, v value) string {
	switch f.kind {
	case kindInt32:
		return strconv.Itoa(int(v.int32()))
	case kindBool:
		return strconv.FormatBool(v.num != 0)
	case kindEnum:
		name, _ := f.enum.nameOf(v.int32())
		return name
	case kindString:
		return `"` + escape(v.bytes, true) + `"`
	case kindBytes:
		return `"` + escape(v.bytes, false) + `"`
	default:
		return strconv.FormatUint(v.num, 10)
	}
}

// escape は引用符の中に書く形にする。utf8Text なら、UTF-8 として読める字はそのまま残す。
func escape(b []byte, utf8Text bool) string {
	var out strings.Builder
	for len(b) > 0 {
		r, size := rune(b[0]), 1
		if r >= utf8.RuneSelf && utf8Text {
			if r, size = utf8.DecodeRune(b); size > 1 {
				out.WriteRune(r)
				b = b[size:]
				continue
			}
			r = rune(b[0])
		}
		switch {
		case r == '\t':
			out.WriteString(`\t`)
		case r == '\n':
			out.WriteString(`\n`)
		case r == '\r':
			out.WriteString(`\r`)
		case r == '"' || r == '\'' || r == '\\':
			out.WriteString(`\` + string(r))
		case r < 0x20 || r >= 0x7f:
			fmt.Fprintf(&out, `\%03o`, r)
		default:
			out.WriteRune(r)
		}
		b = b[size:]
	}
	return out.String()
}

// parseText はテキスト形式を typ のメッセージとして読む。誤りは「行:桁 : わけ」(桁は字で数える)。
func parseText(typ *messageType, text string) (*message, error) {
	t := newTokenizer(text)
	m := newMessage(typ)
	for len(t.token) > 0 {
		if err := parseField(t, m); err != nil {
			return nil, err
		}
	}
	return m, nil
}

func parseField(t *tokenizer, m *message) error {
	if t.accept("[") { // 拡張の名前
		if err := t.identifier(); err != nil {
			return err
		}
		for t.accept(".") {
			if err := t.identifier(); err != nil {
				return err
			}
		}
		return t.errorBefore(`Message type "%s" does not have extensions.`, m.typ.name)
	}
	name := string(t.token)
	if first, _ := utf8.DecodeRuneInString(name); first != '_' && !unicode.IsLetter(first) && !unicode.IsNumber(first) {
		return t.error("Expected identifier or number, got %s.", name)
	}
	t.next()
	f := m.typ.byName(name)
	if f == nil {
		return t.errorBefore(`Message type "%s" has no field named "%s".`, m.typ.name, name)
	}
	if colon := t.accept(":"); !colon && f.kind != kindMessage {
		return t.expected(":")
	}
	list := f.repeated && t.accept("[")
	for more := !list || !t.accept("]"); more; {
		if err := parseValue(t, m, f); err != nil {
			return err
		}
		more = list && !t.accept("]")
		if more && !t.accept(",") {
			return t.expected(",")
		}
	}
	if !t.accept(",") {
		t.accept(";")
	}
	return nil
}

func parseValue(t *tokenizer, m *message, f *field) error {
	twice := func() error {
		if !f.repeated && m.has(f.name) {
			return t.errorBefore(`Message type "%s" should not have multiple "%s" fields.`, m.typ.name, f.name)
		}
		return nil
	}
	if f.kind != kindMessage {
		v, err := parseScalar(t, f)
		if err != nil {
			return err
		}
		if err := twice(); err != nil {
			return err
		}
		m.put(f, v)
		return nil
	}
	end := ">"
	if !t.accept("<") {
		if !t.accept("{") {
			return t.expected("{")
		}
		end = "}"
	}
	if err := twice(); err != nil {
		return err
	}
	sub := newMessage(f.message)
	m.put(f, nested(sub))
	for !t.accept(end) {
		if len(t.token) == 0 {
			return t.errorBefore(`Expected "%s".`, end)
		}
		if err := parseField(t, sub); err != nil {
			return err
		}
	}
	return nil
}

func parseScalar(t *tokenizer, f *field) (value, error) {
	token := string(t.token)
	switch f.kind {
	case kindString, kindBytes:
		b, err := t.quoted()
		if err == nil && f.kind == kindString && !utf8.Valid(b) {
			err = t.error("Couldn't parse string: UTF-8 ではない")
		}
		return value{bytes: b}, err
	case kindBool:
		v := slices.Index([]string{"false", "f", "0", "False", "true", "t", "1", "True"}, token)
		if v < 0 {
			return value{}, t.error(`Expected "true" or "false".`)
		}
		t.next()
		return value{num: uint64(v / 4)}, nil
	case kindEnum:
		n, ok := parseInteger(token)
		if !ok {
			v, ok := f.enum.valueOf(token)
			if !ok {
				return value{}, t.error(`Enum type "%s" has no value named %s.`, f.enum.name, token)
			}
			t.next()
			return number(v), nil
		}
		if n.IsInt64() && n.Int64() == int64(int32(n.Int64())) {
			if _, ok := f.enum.nameOf(int32(n.Int64())); ok {
				t.next()
				return number(int32(n.Int64())), nil
			}
		}
		return value{}, t.error(`Enum type "%s" has no value with number %d.`, f.enum.name, n)
	default:
		n, ok := parseInteger(octal(token))
		if !ok {
			return value{}, t.error("Couldn't parse integer: %s", token)
		}
		low, high := new(big.Int), new(big.Int)
		switch f.kind {
		case kindInt32:
			low.SetInt64(math.MinInt32)
			high.SetInt64(math.MaxInt32)
		case kindUint32:
			high.SetUint64(math.MaxUint32)
		case kindUint64:
			high.SetUint64(math.MaxUint64)
		}
		if n.Cmp(low) < 0 || n.Cmp(high) > 0 {
			return value{}, t.error("Value out of range: %d", n)
		}
		t.next()
		if n.Sign() < 0 {
			return value{num: uint64(n.Int64())}, nil
		}
		return value{num: n.Uint64()}, nil
	}
}

// octal は、0 で始まる 10 進の形 (010) を 8 進の形 (0o10) にする。
func octal(s string) string {
	sign, digits := "", s
	if d, ok := strings.CutPrefix(s, "-"); ok {
		sign, digits = "-", d
	}
	if len(digits) > 1 && digits[0] == '0' && strings.Trim(digits, "0123456789") == "" {
		return sign + "0o" + digits[1:]
	}
	return s
}

// parseInteger は、符号・0x・0o・0b・数字の間の _ のある整数を読む。10 進の頭の 0 は、0 だけのときのほかは読まない。
func parseInteger(s string) (*big.Int, bool) {
	digits := strings.TrimPrefix(s, "+")
	if len(digits) == len(s) {
		digits = strings.TrimPrefix(s, "-")
	}
	radix := 10
	if len(digits) > 2 && digits[0] == '0' {
		if i := strings.IndexByte("xXoObB", digits[1]); i >= 0 {
			radix = []int{16, 8, 2}[i/2]
			digits = strings.TrimPrefix(digits[2:], "_") // 印のすぐ後ろには _ を 1 つ置ける
		}
	}
	if digits == "" || digits[0] == '_' || digits[len(digits)-1] == '_' || strings.Contains(digits, "__") || strings.ContainsAny(digits, "+-") {
		return nil, false
	}
	digits = strings.ReplaceAll(digits, "_", "")
	if radix == 10 && digits[0] == '0' && strings.Trim(digits, "0") != "" {
		return nil, false
	}
	n, ok := new(big.Int).SetString(digits, radix)
	if ok && s[0] == '-' {
		n.Neg(n)
	}
	return n, ok
}

// tokenizer はテキスト形式を字句に分ける。
type tokenizer struct {
	lines  [][]rune // まだ読んでいない行
	line   []rune
	number int // line の番号 (0 から)
	column int
	token  []rune // 今の字句 (空なら終わり)

	// 1 つ前の字句の場所
	lastNumber, lastColumn int
}

func newTokenizer(text string) *tokenizer {
	t := &tokenizer{number: -1}
	for line := range strings.SplitSeq(text, "\n") {
		t.lines = append(t.lines, []rune(line))
	}
	t.next()
	return t
}

// isSpace は空白か。Unicode の White_Space に、情報区切り (U+001C〜U+001F) を足したもの。
func isSpace(r rune) bool {
	return unicode.IsSpace(r) || (r >= 0x1c && r <= 0x1f)
}

// next は次の字句へ進む。
func (t *tokenizer) next() {
	t.lastNumber, t.lastColumn = t.number, t.column
	t.column += len(t.token)
	t.token = nil
	for {
		for t.column >= len(t.line) {
			if len(t.lines) == 0 {
				t.line = nil
				return
			}
			t.line, t.lines = t.lines[0], t.lines[1:]
			t.number++
			t.column = 0
		}
		if t.line[t.column] == '#' { // 行の終わりまでのコメント
			t.column = len(t.line)
		} else if isSpace(t.line[t.column]) {
			t.column++
		} else {
			t.token = t.line[t.column : t.column+tokenLen(t.line[t.column:])]
			return
		}
	}
}

// tokenLen は s の頭の字句の長さ: 名前・数・引用符で囲んだ字 (閉じていなければ行の終わりまで)・ほかは 1 字。
func tokenLen(s []rune) int {
	word := func(i int, more string) int {
		for i < len(s) && (isASCIIAlnum(s[i]) || strings.ContainsRune(more, s[i])) {
			i++
		}
		return i
	}
	digit := func(i int) bool { return i < len(s) && s[i] >= '0' && s[i] <= '9' }
	switch c := s[0]; {
	case digit(0) || c == '+' || c == '-':
		return word(1, "_.+-")
	case c == '.' && digit(1):
		return word(2, "_.+-")
	case isASCIIAlnum(c) || c == '_':
		return word(1, "_+-")
	case c == '"' || c == '\'':
		for i := 1; i < len(s); i++ {
			switch s[i] {
			case '\\':
				i++
			case c:
				return i + 1
			}
		}
		return len(s)
	}
	return 1
}

func isASCIIAlnum(r rune) bool {
	return r >= '0' && r <= '9' || r >= 'A' && r <= 'Z' || r >= 'a' && r <= 'z'
}

// accept は、今の字句が s なら読み進める。
func (t *tokenizer) accept(s string) bool {
	if string(t.token) != s {
		return false
	}
	t.next()
	return true
}

func (t *tokenizer) identifier() error {
	if len(t.token) == 0 || t.token[0] != '_' && !unicode.IsLetter(t.token[0]) {
		return t.error("Expected identifier.")
	}
	t.next()
	return nil
}

// error は今の字句の誤り (行の字を添える)。
func (t *tokenizer) error(format string, args ...any) error {
	return fmt.Errorf("%d:%d : '%s': %s", t.number+1, t.column+1, string(t.line), fmt.Sprintf(format, args...))
}

func (t *tokenizer) expected(s string) error { return t.error(`Expected "%s".`, s) }

// errorBefore は 1 つ前の字句の誤り。
func (t *tokenizer) errorBefore(format string, args ...any) error {
	return fmt.Errorf("%d:%d : %s", t.lastNumber+1, t.lastColumn+1, fmt.Sprintf(format, args...))
}

// quoted は、隣り合う引用をつないで読む。
func (t *tokenizer) quoted() ([]byte, error) {
	var out []byte
	for first := true; first || len(t.token) > 0 && (t.token[0] == '"' || t.token[0] == '\''); first = false {
		s := t.token
		if len(s) == 0 || s[0] != '"' && s[0] != '\'' {
			return nil, t.error("Expected string but found: %s", quote(string(s)))
		}
		if len(s) < 2 || s[len(s)-1] != s[0] {
			return nil, t.error("String missing ending quote: %s", quote(string(s)))
		}
		b, err := unescape(s[1 : len(s)-1])
		if err != nil {
			return nil, t.error("文字列のエスケープを読めない (%v)", err)
		}
		out = append(out, b...)
		t.next()
	}
	return out, nil
}

// quote は Python の repr と同じ引用にする (誤りの文に、値の終わりと見えない字が分かるように出す)。
func quote(s string) string {
	q := '\''
	if strings.Contains(s, "'") && !strings.Contains(s, `"`) {
		q = '"'
	}
	var b strings.Builder
	b.WriteRune(q)
	for _, r := range s {
		switch {
		case r == q || r == '\\':
			b.WriteString(`\` + string(r))
		case r == '\t':
			b.WriteString(`\t`)
		case r == '\n':
			b.WriteString(`\n`)
		case r == '\r':
			b.WriteString(`\r`)
		case unicode.IsPrint(r):
			b.WriteRune(r)
		case r < 0x100:
			fmt.Fprintf(&b, `\x%02x`, r)
		case r < 0x10000:
			fmt.Fprintf(&b, `\u%04x`, r)
		default:
			fmt.Fprintf(&b, `\U%08x`, r)
		}
	}
	b.WriteRune(q)
	return b.String()
}

// unescape は引用の中身をバイト列にする。
//
// Python の protobuf と同じく 2 回に分けて読む: まず unescapeUnicode で \u と \U を字に直し、UTF-8 にしてから、\n・\101・\x41 などを読む。
// そのため \u005cn (\ の字と n) は改行になる。1 つのエスケープは 1 バイトに収まる数だけを書ける。
func unescape(s []rune) ([]byte, error) {
	plain, err := unescapeUnicode(s)
	if err != nil {
		return nil, err
	}
	src := []byte(string(plain))
	var out []byte
	for i := 0; i < len(src); {
		c := src[i]
		i++
		if c != '\\' {
			out = append(out, c)
			continue
		}
		if i == len(src) {
			return nil, errors.New("終わりが \\ だけ")
		}
		c = src[i]
		i++
		var n uint64
		switch {
		case c == '\n':
			continue
		case strings.IndexByte(`\'"abfnrtv`, c) >= 0:
			out = append(out, "\\'\"\a\b\f\n\r\t\v"[strings.IndexByte(`\'"abfnrtv`, c)])
			continue
		case c >= '0' && c <= '7':
			n = uint64(c - '0')
			for end := i + 2; i < end && i < len(src) && src[i] >= '0' && src[i] <= '7'; i++ {
				n = n<<3 + uint64(src[i]-'0')
			}
		case escapeDigits[rune(c)] > 0:
			end := i + escapeDigits[rune(c)]
			if n, err = hexNumber(string(src[i:min(end, len(src))]), end-i); err != nil {
				return nil, fmt.Errorf("\\%c の %w", c, err)
			}
			i = end
		case c == 'N':
			return nil, errors.New("\\N{…} (名前で引く字) は使えない")
		default: // 知らないものは \ ごと残す
			out = append(out, '\\', c)
			continue
		}
		if n > 0xff {
			return nil, fmt.Errorf("U+%04X は 1 バイトに収まらない", n)
		}
		out = append(out, byte(n))
	}
	return out, nil
}

// escapeDigits は、\x・\u・\U の後ろの 16 進の桁数。
var escapeDigits = map[rune]int{'x': 2, 'u': 4, 'U': 8}

func hexNumber(s string, digits int) (uint64, error) {
	if len(s) < digits || strings.Trim(s, "0123456789abcdefABCDEF") != "" {
		return 0, errors.New("16 進が足りない")
	}
	return strconv.ParseUint(s, 16, 64)
}

// unescapeUnicode は \uXXXX と \UXXXXXXXX を字に直す。\ と次の 1 字は組で読むので、\\u0041 は直さない。1 桁の \x はここで 2 桁にする。
func unescapeUnicode(s []rune) ([]rune, error) {
	var out []rune
	for i := 0; i < len(s); i++ {
		if s[i] != '\\' || i+1 == len(s) {
			out = append(out, s[i])
			continue
		}
		i++
		hex := func(k int) bool { return k < len(s) && s[k] < 0x80 && isHex(byte(s[k])) }
		switch c := s[i]; {
		case c == 'u' || c == 'U':
			digits := escapeDigits[c]
			n, err := hexNumber(string(s[i+1:min(i+1+digits, len(s))]), digits)
			if err != nil {
				return nil, fmt.Errorf("\\%c の %w", c, err)
			}
			if n > unicode.MaxRune || !utf8.ValidRune(rune(n)) {
				return nil, fmt.Errorf("U+%04X は字ではない", n)
			}
			out = append(out, rune(n))
			i += digits
		case c == 'x' && hex(i+1) && !hex(i+2):
			out = append(out, '\\', 'x', '0')
		case c >= 0x100: // Python はこの字を \uXXXX と書いてから読むので、前の \ と組になって、書いた形のまま残る
			format := `\\u%04x`
			if c >= 0x10000 {
				format = `\\U%08x`
			}
			out = append(out, []rune(fmt.Sprintf(format, c))...)
		default:
			out = append(out, '\\', c)
		}
	}
	return out, nil
}

func isHex(c byte) bool {
	return c >= '0' && c <= '9' || c >= 'a' && c <= 'f' || c >= 'A' && c <= 'F'
}
