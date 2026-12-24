package main

import (
	"cmp"
	"embed"
	"fmt"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"sync"
)

// Mozc の .proto の写し。型の表はここから作るので、写しを新しくすれば表も新しくなる (proto/README.md)。
//
//go:embed proto/config.proto proto/user_dictionary_storage.proto
var protoFiles embed.FS

// kind は項目の型 (Mozc の .proto に出てくるものだけ)。
type kind int

const (
	kindInt32 kind = iota
	kindUint32
	kindUint64
	kindBool
	kindString
	kindBytes
	kindEnum
	kindMessage
)

var scalarKinds = map[string]kind{
	"int32":  kindInt32,
	"uint32": kindUint32,
	"uint64": kindUint64,
	"bool":   kindBool,
	"string": kindString,
	"bytes":  kindBytes,
}

// varint は、varint で書く型か (packed にできる型)。
func (k kind) varint() bool { return k != kindString && k != kindBytes && k != kindMessage }

// enumType は proto2 の (閉じた) enum。
type enumType struct {
	name   string // package から始まる名前
	names  []string
	values []int32
}

// nameOf は番号の名前 (同じ番号が 2 つあれば先のもの)。
func (e *enumType) nameOf(n int32) (string, bool) {
	i := slices.Index(e.values, n)
	if i < 0 {
		return "", false
	}
	return e.names[i], true
}

func (e *enumType) valueOf(name string) (int32, bool) {
	i := slices.Index(e.names, name)
	if i < 0 {
		return 0, false
	}
	return e.values[i], true
}

type field struct {
	number   int
	name     string
	kind     kind
	enum     *enumType    // kindEnum だけ
	message  *messageType // kindMessage だけ
	repeated bool
	packed   bool
	initial  int32 // 値が無いときに読む数 (int32 と enum だけ)
}

type messageType struct {
	name   string   // package から始まる名前
	fields []*field // 番号の順
}

func (m *messageType) byName(name string) *field {
	i := slices.IndexFunc(m.fields, func(f *field) bool { return f.name == name })
	if i < 0 {
		return nil
	}
	return m.fields[i]
}

func (m *messageType) byNumber(number int) *field {
	i, ok := slices.BinarySearchFunc(m.fields, number, func(f *field, n int) int { return cmp.Compare(f.number, n) })
	if !ok {
		return nil
	}
	return m.fields[i]
}

// schema は、写しの .proto の全部の型 (package から始まる名前で引く)。
type schema struct {
	messages map[string]*messageType
	enums    map[string]*enumType
}

// loadSchema は埋め込んだ .proto を読む。読めないのは、写しに新しい書き方が増えたとき (ここを直す) だけなので panic にする。
var loadSchema = sync.OnceValue(func() *schema {
	s := &schema{messages: map[string]*messageType{}, enums: map[string]*enumType{}}
	for _, name := range []string{"proto/config.proto", "proto/user_dictionary_storage.proto"} {
		text, err := protoFiles.ReadFile(name)
		if err == nil {
			err = s.read(string(text))
		}
		if err != nil {
			panic(fmt.Sprintf("%s を読めない: %v", name, err))
		}
	}
	return s
})

// configType は config1.db、storageType は user_dictionary.db の中身。
func configType() *messageType { return loadSchema().messages["mozc.config.Config"] }
func storageType() *messageType {
	return loadSchema().messages["mozc.user_dictionary.UserDictionaryStorage"]
}

// protoToken は .proto の字句 (空白とコメントを除く): 文字列・名前と数・記号 1 つ。
var protoToken = regexp.MustCompile(`(?:\s+|//[^\n]*)|("[^"]*"|[-\w.]+|[{}\[\]=;,])|(.)`)

// protoReader は proto2 の .proto を読む。読むのは、写しに出てくる文 (message・enum・optional と repeated の項目・reserved・option) だけ。
type protoReader struct {
	schema *schema
	rest   []protoLexeme // まだ読んでいない字句。最後は空の字句 (終わりの印)
	pkg    string
	fields []protoField
}

type protoLexeme struct {
	text string
	line int // 1 から
}

// protoField は、型の名前をまだつないでいない項目。
type protoField struct {
	*field
	scope    string // 項目を書いたメッセージ
	typeName string
	initial  string // [default = …] に書いた字
}

func (s *schema) read(text string) error {
	r := &protoReader{schema: s}
	line := 1
	for _, m := range protoToken.FindAllStringSubmatch(text, -1) {
		if m[2] != "" {
			return fmt.Errorf("%d 行目: 読めない字 %q", line, m[2])
		}
		if m[1] != "" {
			r.rest = append(r.rest, protoLexeme{m[1], line})
		}
		line += strings.Count(m[0], "\n")
	}
	r.rest = append(r.rest, protoLexeme{"", line})
	for r.peek() != "" {
		if err := r.statement(""); err != nil {
			return err
		}
	}
	return r.resolve()
}

func (r *protoReader) peek() string { return r.rest[0].text }
func (r *protoReader) line() int    { return r.rest[0].line }

// next は次の字句。終わりなら空。
func (r *protoReader) next() string {
	text := r.peek()
	if text != "" {
		r.rest = r.rest[1:]
	}
	return text
}

func (r *protoReader) expect(want string) error {
	line := r.line()
	if got := r.next(); got != want {
		return fmt.Errorf("%d 行目: %q が要る (%q がある)", line, want, got)
	}
	return nil
}

// skip は文の終わりの ; まで読み飛ばす。
func (r *protoReader) skip() error {
	for r.peek() != ";" && r.peek() != "" {
		r.next()
	}
	return r.expect(";")
}

// statement は 1 つの文を読む。scope は、その文を書いたメッセージの名前 (外側なら空)。
func (r *protoReader) statement(scope string) error {
	line := r.line()
	switch word := r.next(); word {
	case "syntax", "option", "reserved":
		return r.skip()
	case "package":
		r.pkg = r.next()
		return r.expect(";")
	case "message":
		return r.message(cmp.Or(scope, r.pkg) + "." + r.next())
	case "enum":
		return r.enum(cmp.Or(scope, r.pkg) + "." + r.next())
	case "optional", "repeated":
		if m := r.schema.messages[scope]; m != nil {
			return r.field(m, word == "repeated")
		}
		return fmt.Errorf("%d 行目: メッセージの外に項目がある", line)
	default:
		return fmt.Errorf("%d 行目: 読み方を知らない文 (%s)", line, word)
	}
}

func (r *protoReader) message(name string) error {
	m := &messageType{name: name}
	r.schema.messages[name] = m
	if err := r.expect("{"); err != nil {
		return err
	}
	for r.peek() != "}" {
		if err := r.statement(name); err != nil {
			return err
		}
	}
	slices.SortFunc(m.fields, func(a, b *field) int { return cmp.Compare(a.number, b.number) })
	return r.expect("}")
}

func (r *protoReader) enum(name string) error {
	e := &enumType{name: name}
	r.schema.enums[name] = e
	if err := r.expect("{"); err != nil {
		return err
	}
	for r.peek() != "}" {
		value := r.next()
		n, _, err := r.number()
		if err != nil {
			return err
		}
		e.names = append(e.names, value)
		e.values = append(e.values, int32(n))
	}
	return r.expect("}")
}

func (r *protoReader) field(m *messageType, repeated bool) error {
	typeName, name := r.next(), r.next()
	number, options, err := r.number()
	if err != nil {
		return err
	}
	f := &field{number: number, name: name, repeated: repeated, packed: options["packed"] == "true"}
	m.fields = append(m.fields, f)
	r.fields = append(r.fields, protoField{field: f, scope: m.name, typeName: typeName, initial: options["default"]})
	return nil
}

// number は「= <番号> [<名前> = <値>, …];」を読む。
func (r *protoReader) number() (int, map[string]string, error) {
	line := r.line()
	if err := r.expect("="); err != nil {
		return 0, nil, err
	}
	n, err := strconv.ParseInt(r.next(), 10, 32)
	if err != nil {
		return 0, nil, fmt.Errorf("%d 行目: 番号を読めない: %w", line, err)
	}
	options := map[string]string{}
	if r.peek() == "[" {
		for r.next(); ; r.next() { // [ か , を読む
			name := r.next()
			if err := r.expect("="); err != nil {
				return 0, nil, err
			}
			options[name] = r.next()
			if r.peek() != "," {
				break
			}
		}
		if err := r.expect("]"); err != nil {
			return 0, nil, err
		}
	}
	return int(n), options, r.expect(";")
}

// resolve は、項目の型の名前を型につなぐ。enum とメッセージの名前は、項目を書いたメッセージから外へ向かって探す。
func (r *protoReader) resolve() error {
	for _, f := range r.fields {
		k, scalar := scalarKinds[f.typeName]
		for scope := f.scope; !scalar && f.enum == nil && f.message == nil; scope = scope[:max(strings.LastIndex(scope, "."), 0)] {
			if scope == "" {
				return fmt.Errorf("%s の %s の型 %s を読めない", f.scope, f.name, f.typeName)
			}
			f.enum = r.schema.enums[scope+"."+f.typeName]
			f.message = r.schema.messages[scope+"."+f.typeName]
		}
		switch {
		case f.enum != nil:
			k = kindEnum
		case f.message != nil:
			k = kindMessage
		}
		f.kind = k
		if f.initial == "" {
			continue
		}
		switch k {
		case kindInt32:
			n, err := strconv.ParseInt(f.initial, 10, 32)
			if err != nil {
				return fmt.Errorf("%s の %s の既定値を読めない: %w", f.scope, f.name, err)
			}
			f.field.initial = int32(n)
		case kindEnum:
			n, ok := f.enum.valueOf(f.initial)
			if !ok {
				return fmt.Errorf("%s の %s の既定値 %s が %s に無い", f.scope, f.name, f.initial, f.enum.name)
			}
			f.field.initial = n
		}
	}
	return nil
}
