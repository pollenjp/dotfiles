// protobuf のテキスト形式の読み書きのテスト。flake の checks (pjp-google-ime-unittest) と CI の go が流す。
//
// 期待する値と誤りの文は、Python の protobuf 7.36.2 の text_format で確かめたもの。
//
// ## 確かめること
//
//   - 書き: 番号の順・入れ子と空のメッセージ・enum の名前 (負の値も)・string は UTF-8 のままで制御文字と引用符と \ だけをエスケープ・
//     UTF-8 でないバイトと bytes の表示できない字は 8 進
//   - 読み: 整数の書き方 (8 進・16 進・2 進・_・符号・範囲)・bool・enum の名前と番号・メッセージの < > と 名前: {・短い repeated・区切りの , と ;・
//     コメント・隣り合う引用・エスケープ・全角の空白と CRLF
//   - 読めないもの: 誤りの「行:桁」と文 (2 度出た項目・知らない項目・範囲の外・閉じない引用と括弧など)
package main

import (
	"encoding/hex"
	"testing"
)

func TestFormatText(t *testing.T) {
	rule := newMessage(configType().byName("character_form_rules").message)
	rule.set("group", text("a\x01\x7f\t\"'\\é\u0085"))
	c := newMessage(configType())
	c.set("custom_keymap_table", text("a\té"))
	c.add("overlay_keymaps", number(100))
	c.add("overlay_keymaps", number(1))
	c.set("information_list_config", nested(newMessage(configType().byName("information_list_config").message)))
	c.set("session_keymap", number(-1))
	c.add("character_form_rules", nested(rule))
	c.set("incognito_mode", value{num: 1})
	c.set("verbose_level", number(-5))
	c.set("suggestions_size", value{num: 1<<32 - 1})
	want := "verbose_level: -5\n" +
		"incognito_mode: true\n" +
		"session_keymap: NONE\n" +
		"custom_keymap_table: \"a\\t\\303\\251\"\n" +
		"character_form_rules {\n  group: \"a\\001\\177\\t\\\"\\'\\\\é\u0085\"\n}\n" +
		"overlay_keymaps: OVERLAY_HENKAN_MUHENKAN_TO_IME_ON_OFF\n" +
		"overlay_keymaps: ATOK\n" +
		"information_list_config {\n}\n" +
		"suggestions_size: 4294967295\n"
	if got := formatText(c); got != want {
		t.Errorf("got\n%s\nwant\n%s", got, want)
	}

	m, err := unmarshal(configType(), fromHex(t, "b203040a02e381"))
	if err != nil {
		t.Fatal(err)
	}
	if got, want := formatText(m), "character_form_rules {\n  group: \"\\343\\201\"\n}\n"; got != want {
		t.Errorf("UTF-8 でない string: got %q, want %q", got, want)
	}
}

func TestParseText(t *testing.T) {
	for text, want := range map[string]string{
		"":                                          "",
		"session_keymap: -1":                        "c802ffffffffffffffffff01",
		"session_keymap: NONE":                      "c802ffffffffffffffffff01",
		"session_keymap: 0x1":                       "c80201",
		"session_keymap: 00":                        "c80200",
		"verbose_level: 010":                        "5008",
		"verbose_level: 0x10":                       "5010",
		"verbose_level: -0X10":                      "50f0ffffffffffffffff01",
		"verbose_level: -010":                       "50f8ffffffffffffffff01",
		"verbose_level: -2147483648":                "5080808080f8ffffffff01",
		"verbose_level: +1":                         "5001",
		"verbose_level: 1_0":                        "500a",
		"suggestions_size: 4294967295":              "f006ffffffff0f",
		"auto_conversion_key: 0b1":                  "f00301",
		"auto_conversion_key: 0o7":                  "f00307",
		"auto_conversion_key: 0x_f":                 "f0030f",
		"incognito_mode: t":                         "a00101",
		"incognito_mode: 1":                         "a00101",
		"incognito_mode: True":                      "a00101",
		"incognito_mode: f":                         "a00100",
		"overlay_keymaps: [CUSTOM, 1]":              "a204020001",
		"overlay_keymaps: []":                       "",
		"custom_keymap_table: \"\\377\"":            "d20201ff",
		"character_form_rules { group: \"a\" 'b' }": "b203040a026162",
		"character_form_rules < group: 'x' >":       "b203030a0178",
		"character_form_rules: { group: \"\\x41\\101\\u3042\" }":         "b203070a054141e38182",
		"character_form_rules [{ group: \"a\" }, < group: \"b\" >]":      "b203030a0161b203030a0162",
		"character_form_rules {group:\"\\U0001F600\"}":                   "b203060a04f09f9880",
		"character_form_rules {group:\"\\u00e9\\303\\251\"}":             "b203060a04c3a9c3a9",
		"general_config { last_modified_time: 18446744073709551615 }":    "0a0b18ffffffffffffffffff01",
		"verbose_level: 1, incognito_mode: true;":                        "5001a00101",
		"verbose_level:1#c\nincognito_mode:true":                         "5001a00101",
		"verbose_level: 1\r\nincognito_mode: true\r\n":                   "5001a00101",
		"verbose_level:\u30001":                                          "5001",
		"information_list_config: { use_local_usage_dictionary: false }": "d205020800",
	} {
		m, err := parseText(configType(), text)
		if err != nil {
			t.Errorf("%q: %v", text, err)
		} else if got := hex.EncodeToString(m.marshal()); got != want {
			t.Errorf("%q: got %s, want %s", text, got, want)
		}
	}
}

func TestParseTextErrors(t *testing.T) {
	const config = `Message type "mozc.config.Config"`
	const keymap = `Enum type "mozc.config.Config.SessionKeymap"`
	for text, want := range map[string]string{
		"verbose_level: 0\nsession_keymap: 6\n": `2:17 : 'session_keymap: 6': ` + keymap + ` has no value with number 6.`,
		"session_keymap: BOGUS":                 `1:17 : 'session_keymap: BOGUS': ` + keymap + ` has no value named BOGUS.`,
		"session_keymap: 010":                   `1:17 : 'session_keymap: 010': ` + keymap + ` has no value named 010.`,
		"session_keymap: 4294967296":            `1:17 : 'session_keymap: 4294967296': ` + keymap + ` has no value with number 4294967296.`,
		"verbose_level: 0\nnosuch: 1\n":         `2:1 : ` + config + ` has no field named "nosuch".`,
		"あ: 1":                                  `1:1 : ` + config + ` has no field named "あ".`,
		"10: 1":                                 `1:1 : ` + config + ` has no field named "10".`,
		"[a.b]: 1":                              `1:4 : ` + config + ` does not have extensions.`,
		"verbose_level: 1 verbose_level: 2":     `1:33 : ` + config + ` should not have multiple "verbose_level" fields.`,
		"information_list_config {} information_list_config {}": `1:52 : ` + config + ` should not have multiple "information_list_config" fields.`,
		"verbose_level 1":                                `1:15 : 'verbose_level 1': Expected ":".`,
		"character_form_rules {":                         `1:22 : Expected "}".`,
		"character_form_rules: 1":                        `1:23 : 'character_form_rules: 1': Expected "{".`,
		"verbose_level: 1 }":                             `1:18 : 'verbose_level: 1 }': Expected identifier or number, got }.`,
		"verbose_level: 1;;":                             `1:18 : 'verbose_level: 1;;': Expected identifier or number, got ;.`,
		"\ufeffverbose_level: 1":                         "1:1 : '\ufeffverbose_level: 1': Expected identifier or number, got \ufeff.",
		"verbose_level:":                                 `1:15 : '': Couldn't parse integer: `,
		"verbose_level: 08":                              `1:16 : 'verbose_level: 08': Couldn't parse integer: 08`,
		"verbose_level: 1.0":                             `1:16 : 'verbose_level: 1.0': Couldn't parse integer: 1.0`,
		"verbose_level: 1__0":                            `1:16 : 'verbose_level: 1__0': Couldn't parse integer: 1__0`,
		"verbose_level: 2147483648":                      `1:16 : 'verbose_level: 2147483648': Value out of range: 2147483648`,
		"suggestions_size: -1":                           `1:19 : 'suggestions_size: -1': Value out of range: -1`,
		"incognito_mode: TRUE":                           `1:17 : 'incognito_mode: TRUE': Expected "true" or "false".`,
		"overlay_keymaps: [CUSTOM, ]":                    `1:27 : 'overlay_keymaps: [CUSTOM, ]': ` + keymap + ` has no value named ].`,
		"overlay_keymaps: [CUSTOM 1]":                    `1:26 : 'overlay_keymaps: [CUSTOM 1]': Expected ",".`,
		"character_form_rules { group: 1 }":              `1:31 : 'character_form_rules { group: 1 }': Expected string but found: '1'`,
		"character_form_rules { group: \"ab":             `1:31 : 'character_form_rules { group: "ab': String missing ending quote: '"ab'`,
		"character_form_rules { group: \"\\xe3\\x81\" }": `1:42 : 'character_form_rules { group: "\xe3\x81" }': Couldn't parse string: UTF-8 ではない`,
	} {
		if m, err := parseText(configType(), text); err == nil {
			t.Errorf("%q: 読めてしまった (%x)", text, m.marshal())
		} else if err.Error() != want {
			t.Errorf("%q:\n got %s\nwant %s", text, err, want)
		}
	}
}

func TestUnescape(t *testing.T) {
	for text, want := range map[string]string{
		`a\n\r\t\"\'\\`: "a\n\r\t\"'\\",
		`\a\b\f\v`:      "\a\b\f\v",
		`\x41\101\7`:    "AA\a",
		`\x4`:           "\x04",
		`\x4g`:          "\x04g",
		`\\x4`:          `\x4`,
		`\1234`:         "S4",
		`\u3042`:        "あ",
		`\U0001f642`:    "🙂",
		`\\u0041`:       `\u0041`,
		`\\\u0041`:      `\A`,
		`\u005cn`:       "\n", // \u が先に字になり、その \ と n が組になる
		`\あ`:            `\u3042`,
		`\q\?`:          `\q\?`,
		`é\x41`:         "éA",
	} {
		if got, err := unescape([]rune(text)); err != nil || string(got) != want {
			t.Errorf("%s: got %q (%v), want %q", text, got, err, want)
		}
	}
	for _, text := range []string{`a\`, `\xg`, `\x`, `\777`, `\400`, `\u12`, `\u123あ`, `\ud800`, `\U00110000`, `\N{DIGIT ONE}`} {
		if got, err := unescape([]rune(text)); err == nil {
			t.Errorf("%s: 読めてしまった (%q)", text, got)
		}
	}
}

func TestQuote(t *testing.T) {
	for s, want := range map[string]string{
		"あ🙂":                   "'あ🙂'",
		"a'b":                  `"a'b"`,
		"a'b\"c\\":             `'a\'b"c\\'`,
		"\t\n\r\x00\x7f\u0085": `'\t\n\r\x00\x7f\x85'`,
		"\u3000\u200b\ufeff":   `'\u3000\u200b\ufeff'`,
		"\U000e0001":           `'\U000e0001'`,
	} {
		if got := quote(s); got != want {
			t.Errorf("%q: got %s, want %s", s, got, want)
		}
	}
}
