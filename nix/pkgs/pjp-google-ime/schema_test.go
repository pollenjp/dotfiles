// Mozc の .proto の写し (proto/) の読み方のテスト。flake の checks (pjp-google-ime-unittest) と CI の go が流す。
//
// ## 確かめること
//
//   - .proto から作った型の表: 項目の番号・名前・型・repeated・packed・既定値、入れ子の型の名前、enum の名前と負の値
//   - 辞書の品詞の名前 (posNames) が、.proto の PosType のコメントと同じ並びで、数も enum と同じ
//   - 読み方を知らない書き方 (oneof・group・import など) と、無い型の名前は、行か項目の名前を出して止める (写しを新しくしたときに、
//     項目が黙って抜けない)
package main

import (
	"cmp"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"testing"
)

func TestSchemaOfMozc(t *testing.T) {
	config := configType()
	for _, want := range []field{
		{number: 10, name: "verbose_level", kind: kindInt32},
		{number: 20, name: "incognito_mode", kind: kindBool},
		{number: 41, name: "session_keymap", kind: kindEnum, initial: -1},
		{number: 42, name: "custom_keymap_table", kind: kindBytes},
		{number: 54, name: "character_form_rules", kind: kindMessage, repeated: true},
		{number: 68, name: "overlay_keymaps", kind: kindEnum, repeated: true, packed: true},
		{number: 110, name: "suggestions_size", kind: kindUint32, initial: 0},
	} {
		got := config.byNumber(want.number)
		if got == nil || got != config.byName(want.name) {
			t.Errorf("%d と %s が同じ項目を指さない", want.number, want.name)
			continue
		}
		if got.kind != want.kind || got.repeated != want.repeated || got.packed != want.packed || got.initial != want.initial {
			t.Errorf("%s = %+v, want %+v", want.name, *got, want)
		}
	}
	keymap := config.byName("session_keymap").enum
	if keymap.name != "mozc.config.Config.SessionKeymap" {
		t.Errorf("enum の名前 = %s", keymap.name)
	}
	if n, ok := keymap.valueOf("NONE"); n != -1 || !ok {
		t.Errorf("NONE = %d", n)
	}
	if name, _ := keymap.nameOf(0); name != "CUSTOM" {
		t.Errorf("0 = %s", name)
	}
	entry := storageType().byName("dictionaries").message.byName("entries").message
	if entry.name != "mozc.user_dictionary.UserDictionary.Entry" || entry.byName("pos").kind != kindEnum {
		t.Errorf("辞書の語の型 = %+v", entry)
	}
	if config.byNumber(9999) != nil || config.byName("no_such_field") != nil {
		t.Error("無い項目が引けた")
	}
}

func TestPosNamesMatchProtoComments(t *testing.T) {
	proto, err := protoFiles.ReadFile("proto/user_dictionary_storage.proto")
	if err != nil {
		t.Fatal(err)
	}
	found := regexp.MustCompile(`(?m)^\s*[A-Z0-9_]+ = (\d+);\s*// "(.+?)"`).FindAllStringSubmatch(string(proto), -1)
	slices.SortFunc(found, func(a, b []string) int {
		x, _ := strconv.Atoi(a[1])
		y, _ := strconv.Atoi(b[1])
		return cmp.Compare(x, y)
	})
	var names []string
	for _, m := range found {
		names = append(names, m[2])
	}
	if !slices.Equal(names, posNames) {
		t.Errorf("posNames が .proto のコメントと違う\n got %q\nwant %q", posNames, names)
	}
	pos := loadSchema().enums["mozc.user_dictionary.UserDictionary.PosType"]
	if len(pos.values) != len(posNames) {
		t.Errorf("PosType は %d 個、posNames は %d 個", len(pos.values), len(posNames))
	}
}

func readProto(text string) (*schema, error) {
	s := &schema{messages: map[string]*messageType{}, enums: map[string]*enumType{}}
	return s, s.read(text)
}

func TestReadProto(t *testing.T) {
	s, err := readProto(`syntax = "proto2"; // 行の終わりのコメント
package a.b;
option go_package = "x;y";
message M {
  reserved 1, 5 to 7;
  message Inner { optional Kind kind = 1 [default = TWO, deprecated = true]; }
  enum Kind { ONE = 1; TWO = -2; }
  repeated Inner inner = 3;
  optional Outer outer = 2;
}
enum Outer { ZERO = 0; }
`)
	if err != nil {
		t.Fatal(err)
	}
	m := s.messages["a.b.M"]
	if len(m.fields) != 2 || m.fields[0].name != "outer" || m.fields[1].name != "inner" {
		t.Fatalf("項目が番号の順でない: %+v", m.fields)
	}
	if m.fields[0].enum.name != "a.b.Outer" {
		t.Errorf("外側の型を見つけていない: %+v", m.fields[0])
	}
	kind := m.fields[1].message.byName("kind")
	if kind.enum.name != "a.b.M.Kind" || kind.initial != -2 {
		t.Errorf("kind = %+v", kind)
	}
}

func TestReadProtoRefusesWhatItDoesNotKnow(t *testing.T) {
	for _, c := range []struct{ text, want string }{
		{"syntax = \"proto2\";\nimport \"x.proto\";", "2 行目"},
		{"package p;\nmessage M {\n  oneof x { optional int32 a = 1; }\n}", "3 行目"},
		{"package p;\nmessage M {\n  optional group G = 1 { }\n}", "3 行目"},
		{"package p;\nmessage M {\n  required int32 a = 1;\n}", "3 行目"},
		{"package p;\nmessage M { optional int32 a = x; }", "2 行目"},
		{"package p;\noptional int32 a = 1;", "2 行目"},
		{"package p;\nmessage M { optional double a = 1; }", "double"},
		{"package p;\nmessage M { optional E a = 1 [default = B]; enum E { A = 0; } }", "B"},
		{"package p;\nmessage M { optional int32 a = 1 [default = x]; }", "既定値"},
		{"package p;\nmessage M {", "2 行目"},
		{"package p;\nenum E {\n  A = 1;", "3 行目"},
		{"\noption x = 1", "2 行目"},
		{"package p;\n'", "2 行目"},
	} {
		if _, err := readProto(c.text); err == nil || !strings.Contains(err.Error(), c.want) {
			t.Errorf("%q: err = %v, want %q を含む", c.text, err, c.want)
		}
	}
}
