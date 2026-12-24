// protobuf のバイト列の読み書きのテスト。flake の checks (pjp-google-ime-unittest) と CI の go が流す。
//
// 期待する値は、protobuf 36.2 の C の実装 (upb) を使う Python の protobuf 7.36.2 で確かめたもの。
//
// ## 確かめること
//
//   - 読んで書き直したバイト列: 2 度来た項目 (数は後のもの・メッセージは混ぜる・repeated は並べる)、packed とそうでない repeated、
//     閉じた enum の知らない値・型の合わない wire type・知らない項目 (group も) が末尾に残ること、数の丸め (int32・uint32・bool)
//   - 読めないもの: 途中で切れた値・長すぎる varint・番号 0・知らない wire type・閉じない group・番号の合わない group の終わり・
//     100 段を超える入れ子
//   - 知らない項目があるかは、中のメッセージまで見る
package main

import (
	"encoding/hex"
	"strings"
	"testing"
)

func fromHex(t *testing.T, s string) []byte {
	t.Helper()
	b, err := hex.DecodeString(s)
	if err != nil {
		t.Fatal(err)
	}
	return b
}

func TestUnmarshalAndMarshal(t *testing.T) {
	for _, c := range []struct {
		name, data, want string
		unknown          bool
	}{
		{"数は後のもの", "50015002", "5002", false},
		{"repeated のメッセージは並べる", "b203030a0178b203030a0179", "b203030a0178b203030a0179", false},
		{"1 つだけのメッセージは混ぜる (2 つ目は知らない項目)", "d205020800d205021001", "d2050408001001", true},
		{"packed でない repeated の数", "a00400a00401", "a204020001", false},
		{"packed とそうでないものが混ざる", "a204020001a00402", "a20403000102", false},
		{"閉じた enum の知らない値", "c80201c80263", "c80201c80263", true},
		{"packed の中の知らない値は 1 つずつの項目になる", "a20403000163", "a204020001a00463", true},
		{"型の合わない wire type (長さ付き)", "520161", "520161", true},
		{"型の合わない wire type (32 ビット)", "5500000000", "5500000000", true},
		{"型の合わない wire type (64 ビット)", "510000000000000000", "510000000000000000", true},
		{"知らない項目", "b83e01", "b83e01", true},
		{"知らない group", "9b0650019c06", "9b0650019c06", true},
		{"int32 は下の 32 ビットを符号つきで読む", "50ffffffff0f", "50ffffffffffffffffff01", false},
		{"10 バイトの varint", "50ffffffffffffffffff7f", "50ffffffffffffffffff01", false},
		{"uint32 は下の 32 ビット", "f006ffffffffffffffffff01", "f006ffffffff0f", false},
		{"bool は 0 かそれ以外か", "a0018080808010", "a00101", false},
		{"UTF-8 でない string もそのまま", "b203040a02e381", "b203040a02e381", false},
		{"いちばん大きな番号", "f8ffffff0f01", "f8ffffff0f01", true},
	} {
		m, err := unmarshal(configType(), fromHex(t, c.data))
		if err != nil {
			t.Errorf("%s: %v", c.name, err)
			continue
		}
		if got := hex.EncodeToString(m.marshal()); got != c.want || m.hasUnknown() != c.unknown {
			t.Errorf("%s: %s (知らない項目 %v), want %s (%v)", c.name, got, m.hasUnknown(), c.want, c.unknown)
		}
	}
}

func TestUnmarshalRefusesBrokenBytes(t *testing.T) {
	for name, data := range map[string]string{
		"値が無い":               "50",
		"varint が 11 バイト":    "50ffffffffffffffffffff01",
		"番号 0":               "0001",
		"番号が 32 ビットを超える":     "f8ffffff1f01",
		"タグが 6 バイト以上":        "80808080800001",
		"長さが足りない":            "b203ffffffff0f",
		"知らない wire type":     "5700",
		"閉じない group":         "9b06",
		"番号の合わない group の終わり": "9b06a406",
		"始まりの無い group の終わり":  "9c06",
		"中のメッセージが壊れている":      "b2030150",
	} {
		if m, err := unmarshal(configType(), fromHex(t, data)); err == nil {
			t.Errorf("%s: 読めてしまった (%x)", name, m.marshal())
		}
	}
	for depth, ok := range map[int]bool{maxNesting: true, maxNesting + 1: false} {
		data := strings.Repeat("9b06", depth) + strings.Repeat("9c06", depth)
		if _, err := unmarshal(configType(), fromHex(t, data)); (err == nil) != ok {
			t.Errorf("%d 段の group: err = %v", depth, err)
		}
	}
}

func TestHasUnknownLooksInside(t *testing.T) {
	m, err := unmarshal(configType(), fromHex(t, "b203050a017878"+"01"))
	if err != nil {
		t.Fatal(err)
	}
	if len(m.unknown) != 0 || !m.hasUnknown() {
		t.Errorf("中のメッセージの知らない項目を見ていない (外側の知らない項目 %x)", m.unknown)
	}
}

func TestCloneDoesNotShare(t *testing.T) {
	m, err := unmarshal(configType(), fromHex(t, "5001b203030a0178"))
	if err != nil {
		t.Fatal(err)
	}
	before := hex.EncodeToString(m.marshal())
	c := m.clone()
	c.set("verbose_level", number(2))
	c.all("character_form_rules")[0].msg.set("group", text("y"))
	if after := hex.EncodeToString(m.marshal()); after != before {
		t.Errorf("写しを変えると元も変わる: %s → %s", before, after)
	}
}
