package main

import (
	"encoding/binary"
	"errors"
	"slices"
)

// protobuf (proto2) のバイト列の読み書き。前から Windows にあるファイルと、runner (Rust) が組み立てるファイルと同じバイト列にするため、
// protobuf の C の実装 (upb) と同じ読み方・書き方にする:
//
//   - 読み: 同じ項目が 2 度来たら、数や文字列は後のもの、メッセージは混ぜる。repeated の数は packed でもそうでなくても読む。閉じた enum の
//     知らない値と、型の合わない wire type の項目は、知らない項目に入れる (packed の enum の知らない値は、1 つずつの項目に作り直す)。
//     string は UTF-8 を確かめない。入れ子 (メッセージと group) は 100 段まで
//   - 書き: 値のある項目を番号の順に書き、知らない項目を読んだ順のまま末尾に足す。負の int32 と enum は 10 バイトの varint にする

// value は 1 つの値。どれを使うかは項目の型で決まる: 数・bool・enum は num (varint に書く数)、string・bytes は bytes、メッセージは msg。
type value struct {
	num   uint64
	bytes []byte
	msg   *message
}

func number(n int32) value    { return value{num: uint64(int64(n))} }
func text(s string) value     { return value{bytes: []byte(s)} }
func nested(m *message) value { return value{msg: m} }
func (v value) int32() int32  { return int32(uint32(v.num)) }
func (v value) clone() value {
	if v.msg != nil {
		v.msg = v.msg.clone()
	}
	return v
}

// message は、型の表から引く動的なメッセージ。値があることと、既定の値であることを分けて持つ (proto2)。
type message struct {
	typ     *messageType
	fields  map[int][]value // 番号から値。repeated でない項目は 1 つ
	unknown []byte          // 型の表に無い項目 (読んだ順のバイト列)
}

func newMessage(typ *messageType) *message {
	return &message{typ: typ, fields: map[int][]value{}}
}

func (m *message) clone() *message {
	c := newMessage(m.typ)
	c.unknown = slices.Clone(m.unknown)
	for n, values := range m.fields {
		for _, v := range values {
			c.fields[n] = append(c.fields[n], v.clone())
		}
	}
	return c
}

// number は項目の番号。名前は、このプログラムが字で書いたもの。
func (m *message) number(name string) int {
	f := m.typ.byName(name)
	if f == nil {
		panic(m.typ.name + " に項目 " + name + " が無い")
	}
	return f.number
}

func (m *message) has(name string) bool     { return len(m.fields[m.number(name)]) > 0 }
func (m *message) all(name string) []value  { return m.fields[m.number(name)] }
func (m *message) clear(name string)        { delete(m.fields, m.number(name)) }
func (m *message) set(name string, v value) { m.fields[m.number(name)] = []value{v} }
func (m *message) add(name string, v value) {
	n := m.number(name)
	m.fields[n] = append(m.fields[n], v)
}

// bytes は string・bytes の項目の値 (無ければ空)。
func (m *message) bytes(name string) []byte {
	if values := m.all(name); len(values) > 0 {
		return values[0].bytes
	}
	return nil
}

// int32 は int32・enum の項目の値 (無ければ .proto の既定値)。
func (m *message) int32(name string) int32 {
	if values := m.all(name); len(values) > 0 {
		return values[0].int32()
	}
	return m.typ.byName(name).initial
}

// hasUnknown は、m か、その中のメッセージに、型の表に無い項目が残っているか。
func (m *message) hasUnknown() bool {
	if len(m.unknown) > 0 {
		return true
	}
	for _, values := range m.fields {
		if slices.ContainsFunc(values, func(v value) bool { return v.msg != nil && v.msg.hasUnknown() }) {
			return true
		}
	}
	return false
}

const (
	wireVarint     = 0
	wireFixed64    = 1
	wireBytes      = 2
	wireStartGroup = 3
	wireEndGroup   = 4
	wireFixed32    = 5

	maxNesting = 100
)

func appendTag(b []byte, number, wire int) []byte {
	return binary.AppendUvarint(b, uint64(number)<<3|uint64(wire))
}

func appendBytes(b []byte, number int, body []byte) []byte {
	b = binary.AppendUvarint(appendTag(b, number, wireBytes), uint64(len(body)))
	return append(b, body...)
}

// marshal はバイト列にする (同じ中身なら毎回同じ)。
func (m *message) marshal() []byte {
	var out []byte
	for _, f := range m.typ.fields {
		values := m.fields[f.number]
		if f.packed && len(values) > 0 {
			var body []byte
			for _, v := range values {
				body = binary.AppendUvarint(body, v.num)
			}
			out = appendBytes(out, f.number, body)
			continue
		}
		for _, v := range values {
			switch {
			case f.kind == kindMessage:
				out = appendBytes(out, f.number, v.msg.marshal())
			case f.kind.varint():
				out = binary.AppendUvarint(appendTag(out, f.number, wireVarint), v.num)
			default:
				out = appendBytes(out, f.number, v.bytes)
			}
		}
	}
	return append(out, m.unknown...)
}

var errBroken = errors.New("protobuf のバイト列ではない")

// wireReader はバイト列を前から読む。
type wireReader struct{ rest []byte }

// varint は 10 バイトまで読む。64 ビットを超える分は捨てる。
func (r *wireReader) varint() (uint64, error) { return r.base128(10) }

func (r *wireReader) base128(limit int) (uint64, error) {
	var n uint64
	for i := range min(limit, len(r.rest)) {
		b := r.rest[i]
		n |= uint64(b&0x7f) << (7 * i)
		if b < 0x80 {
			r.rest = r.rest[i+1:]
			return n, nil
		}
	}
	return 0, errBroken
}

// tag は項目の番号と wire type。5 バイトまでで、32 ビットに収まる。
func (r *wireReader) tag() (number, wire int, err error) {
	n, err := r.base128(5)
	if err != nil || n > 1<<32-1 || n>>3 == 0 {
		return 0, 0, errBroken
	}
	return int(n >> 3), int(n & 7), nil
}

func (r *wireReader) take(n uint64) ([]byte, error) {
	if n > uint64(len(r.rest)) {
		return nil, errBroken
	}
	body := r.rest[:n]
	r.rest = r.rest[n:]
	return body, nil
}

// delimited は長さの付いた中身。
func (r *wireReader) delimited() ([]byte, error) {
	n, err := r.varint()
	if err != nil {
		return nil, err
	}
	return r.take(n)
}

// skip は項目の中身を読み飛ばす (group は、同じ番号の終わりまで)。
func (r *wireReader) skip(number, wire, depth int) error {
	var err error
	switch wire {
	case wireVarint:
		_, err = r.varint()
	case wireFixed64:
		_, err = r.take(8)
	case wireBytes:
		_, err = r.delimited()
	case wireFixed32:
		_, err = r.take(4)
	case wireStartGroup:
		if depth == 0 {
			return errBroken
		}
		for {
			n, w, err := r.tag()
			if err != nil {
				return err
			}
			if w == wireEndGroup {
				if n != number {
					return errBroken
				}
				return nil
			}
			if err := r.skip(n, w, depth-1); err != nil {
				return err
			}
		}
	default: // 始まりの無い group の終わりと、知らない wire type
		return errBroken
	}
	return err
}

func unmarshal(typ *messageType, data []byte) (*message, error) {
	m := newMessage(typ)
	if err := m.merge(data, maxNesting); err != nil {
		return nil, err
	}
	return m, nil
}

// merge は data を m に混ぜて読む。depth は、あと何段入れ子にしてよいか。
func (m *message) merge(data []byte, depth int) error {
	r := &wireReader{rest: data}
	for len(r.rest) > 0 {
		start := r.rest
		number, wire, err := r.tag()
		if err != nil {
			return err
		}
		f := m.typ.byNumber(number)
		switch {
		case f != nil && f.kind.varint() && wire == wireVarint:
			n, err := r.varint()
			if err != nil {
				return err
			}
			if !m.store(f, n) {
				m.unknown = append(m.unknown, start[:len(start)-len(r.rest)]...)
			}
		case f != nil && f.kind.varint() && f.repeated && wire == wireBytes:
			body, err := r.delimited()
			if err != nil {
				return err
			}
			for packed := (&wireReader{rest: body}); len(packed.rest) > 0; {
				n, err := packed.varint()
				if err != nil {
					return err
				}
				if !m.store(f, n) {
					m.unknown = binary.AppendUvarint(appendTag(m.unknown, number, wireVarint), n)
				}
			}
		case f != nil && f.kind == kindMessage && wire == wireBytes:
			body, err := r.delimited()
			if err != nil {
				return err
			}
			if depth == 0 {
				return errBroken
			}
			values := m.fields[number]
			if f.repeated || len(values) == 0 {
				values = append(values, nested(newMessage(f.message)))
				m.fields[number] = values
			}
			if err := values[len(values)-1].msg.merge(body, depth-1); err != nil {
				return err
			}
		case f != nil && (f.kind == kindString || f.kind == kindBytes) && wire == wireBytes:
			body, err := r.delimited()
			if err != nil {
				return err
			}
			m.put(f, value{bytes: body})
		default: // 知らない項目と、型の合わない wire type の項目
			if err := r.skip(number, wire, depth); err != nil {
				return err
			}
			m.unknown = append(m.unknown, start[:len(start)-len(r.rest)]...)
		}
	}
	return nil
}

// store は、varint で読んだ n を f の値として入れる。閉じた enum の知らない値なら入れずに false。
func (m *message) store(f *field, n uint64) bool {
	switch f.kind {
	case kindUint32:
		n = uint64(uint32(n))
	case kindBool:
		n = min(n, 1)
	case kindInt32, kindEnum:
		v := int32(uint32(n))
		if f.kind == kindEnum {
			if _, ok := f.enum.nameOf(v); !ok {
				return false
			}
		}
		n = uint64(int64(v))
	}
	m.put(f, value{num: n})
	return true
}

func (m *message) put(f *field, v value) {
	if f.repeated {
		m.fields[f.number] = append(m.fields[f.number], v)
	} else {
		m.fields[f.number] = []value{v}
	}
}
