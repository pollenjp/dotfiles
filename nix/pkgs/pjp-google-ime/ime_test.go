// 設定と辞書の組み立て・取り込み・比べ方のテスト。flake の checks (pjp-google-ime-unittest) と CI の go が流す。Windows には触らない。
//
// ## 確かめること
//
//   - テキストとバイナリの行き来: config.txtpb・keymap.tsv・romaji.tsv と config1.db、辞書の TSV と user_dictionary.db。組み立ては決まった
//     バイト列になり、keymap.tsv の CRLF や末尾の改行の有無でも変わらない
//   - 検証: config.txtpb に置けないもの (general_config・キー設定の表)、keymap.tsv・romaji.tsv・辞書の TSV の形 (見出し・列の数・状態名・
//     品詞・辞書の名前)。誤りにはファイルと行を出す
//   - digest (比べるための sha256) は、general_config・辞書の id と並び・空のコメント・空の表・無い verbose_level・読みか単語が空の語の
//     違いを見ず、設定・語・コメントの違いは見る。UTF-8 の名前とそうでない名前の辞書が混ざれば止まる
//   - .proto に無い項目を持つ設定と辞書は断る。UTF-8 でない表・名前・語は、テキストに書かずに止まる
//   - 辞書の誤りに語 (読み・単語・品詞・コメント) を出さない
package main

import (
	"bytes"
	"maps"
	"strings"
	"testing"
)

const (
	sampleConfig = "session_keymap: CUSTOM\npunctuation_method: TOUTEN_KUTEN\ncharacter_form_rules {\n  group: \"ア\"\n  preedit_character_form: FULL_WIDTH\n}\n"
	sampleKeymap = "status\tkey\tcommand\nDirectInput\tF13\tIMEOn\nPrecomposition\tF13\tIMEOff\nComposition\tF13\tIMEOff\n"
	sampleRomaji = "a\tあ\nkk\tっ\tk\n"
	sampleDict   = "てすと\tテスト\t名詞\t\nぐーぐる\tGoogle\t固有名詞\t会社\n"
	// キー設定をカスタムしていない設定 (keymap.tsv を持たない)
	msimeConfig = "session_keymap: MSIME\npunctuation_method: TOUTEN_KUTEN\n"
	// 誤りや出力に出てはいけない語 (架空の語)
	secretKey  = "かくうのよみ"
	secretWord = "架空の単語"

	futureField = "\xb8\x3e\x01" // 番号 999 の varint (新しい版が足した項目に見立てる)
)

// texts は設定のテキスト。空の表は「無い」。
func texts(txtpb, keymap, romaji string) configTexts {
	c := configTexts{txtpb: txtpb}
	if keymap != "" {
		c.keymap = &keymap
	}
	if romaji != "" {
		c.romaji = &romaji
	}
	return c
}

func mustConfig(t *testing.T, c configTexts) *message {
	t.Helper()
	cfg, err := c.config()
	if err != nil {
		t.Fatal(err)
	}
	return cfg
}

func mustStorage(t *testing.T, files map[string]string) *message {
	t.Helper()
	s, err := storageOf(files)
	if err != nil {
		t.Fatal(err)
	}
	return s
}

// changed は m の写しを f で変えたもの。
func changed(m *message, f func(*message)) *message {
	c := m.clone()
	f(c)
	return c
}

// saved は、画面で保存したときのように general_config (時刻・版・OS) を入れたもの。
func saved(m *message, at uint64) *message {
	return changed(m, func(c *message) {
		g := newMessage(c.typ.byName("general_config").message)
		g.set("config_version", value{num: 1})
		g.set("last_modified_time", value{num: at})
		g.set("platform", text("Windows.10.0.0.0"))
		c.set("general_config", nested(g))
	})
}

// withEmptyTables は、設定画面が保存したときのように、空のキー設定とローマ字テーブルを入れたもの (キー設定を一度もカスタムして
// いなくても入る。Mozc の gui/config_dialog/config_dialog.cc)。
func withEmptyTables(m *message) *message {
	return changed(m, func(c *message) {
		c.set(keymapTable, text(""))
		c.set(romajiTable, text(""))
	})
}

// firstDictionary は 1 つ目の辞書。
func firstDictionary(s *message) *message { return s.all("dictionaries")[0].msg }

// withWord は、1 つ目の辞書の末尾に、comment を持たない語 (単語登録ダイアログで入れた形) を足したもの。
func withWord(s *message, key, word string) *message {
	return changed(s, func(c *message) {
		d := firstDictionary(c)
		e := newMessage(d.typ.byName("entries").message)
		e.set("key", text(key))
		e.set("value", text(word))
		e.set("pos", number(1))
		d.add("entries", nested(e))
	})
}

func assertDigest(t *testing.T, name string, sum func(*message) (string, error), a, b *message, same bool) {
	t.Helper()
	x, err := sum(a)
	if err != nil {
		t.Fatal(err)
	}
	y, err := sum(b)
	if err != nil {
		t.Fatal(err)
	}
	if (x == y) != same {
		t.Errorf("%s: digest が同じ = %v, want %v", name, x == y, same)
	}
	if bytes.Equal(a.marshal(), b.marshal()) {
		t.Errorf("%s: 比べる 2 つが同じバイト列で、digest がそろえたことを確かめていない", name)
	}
}

func assertError(t *testing.T, name string, err error, want string, hidden ...string) {
	t.Helper()
	if err == nil || !strings.Contains(err.Error(), want) {
		t.Errorf("%s: err = %v, want %q を含む", name, err, want)
		return
	}
	for _, word := range hidden {
		if strings.Contains(err.Error(), word) {
			t.Errorf("%s: 誤りに語が出た: %v", name, err)
		}
	}
}

func TestConfigRoundTrip(t *testing.T) {
	cfg := mustConfig(t, texts(sampleConfig, sampleKeymap, sampleRomaji))
	back, err := textsOf(cfg)
	if err != nil {
		t.Fatal(err)
	}
	want := txtpbHeader + "verbose_level: 0\nsession_keymap: CUSTOM\npunctuation_method: TOUTEN_KUTEN\n" +
		"character_form_rules {\n  group: \"ア\"\n  preedit_character_form: FULL_WIDTH\n}\n"
	if back.txtpb != want {
		t.Errorf("config.txtpb =\n%s\nwant\n%s", back.txtpb, want)
	}
	if back.keymap == nil || *back.keymap != sampleKeymap || back.romaji == nil || *back.romaji != sampleRomaji {
		t.Errorf("表が元と違う: %v %v", back.keymap, back.romaji)
	}
	if !bytes.Equal(mustConfig(t, back).marshal(), cfg.marshal()) {
		t.Error("戻したテキストから組み立てると中身が変わる")
	}
	if cfg.has("general_config") {
		t.Error("組み立てたものに general_config (時刻) がある")
	}
}

func TestConfigBytesDoNotDependOnNewlines(t *testing.T) {
	want := mustConfig(t, texts(sampleConfig, sampleKeymap, sampleRomaji)).marshal()
	for name, c := range map[string]configTexts{
		"同じテキスト":   texts(sampleConfig, sampleKeymap, sampleRomaji),
		"CRLF":     texts(sampleConfig, strings.ReplaceAll(sampleKeymap, "\n", "\r\n"), strings.ReplaceAll(sampleRomaji, "\n", "\r\n")),
		"末尾の改行が無い": texts(sampleConfig, strings.TrimSuffix(sampleKeymap, "\n"), strings.TrimSuffix(sampleRomaji, "\n")),
	} {
		if got := mustConfig(t, c).marshal(); !bytes.Equal(got, want) {
			t.Errorf("%s: バイト列が違う", name)
		}
	}
}

func TestConfigErrors(t *testing.T) {
	keymap := func(row string) configTexts {
		return texts(sampleConfig, keymapHeader+"\nDirectInput\tF13\tIMEOn\n"+row, "")
	}
	for name, c := range map[string]struct {
		texts configTexts
		want  string
	}{
		"general_config は置けない": {texts(sampleConfig+"general_config { config_version: 1 }\n", sampleKeymap, ""), "config.txtpb: general_config は書かない"},
		"キー設定の表は置けない":          {texts(sampleConfig+"custom_keymap_table: \"a\"\n", sampleKeymap, ""), "keymap.tsv に置く"},
		"ローマ字テーブルは置けない":        {texts(sampleConfig+"custom_roman_table: \"a\"\n", sampleKeymap, ""), "romaji.tsv に置く"},
		"読めないテキスト":             {texts("no_such_field: 1\n", "", ""), "config.txtpb:1:1 : "},
		"CUSTOM には表が要る":        {texts(sampleConfig, "", ""), "CUSTOM なのに keymap.tsv が無い"},
		"keymap の見出し":          {texts(sampleConfig, "DirectInput\tF13\tIMEOn\n", ""), "keymap.tsv:1: "},
		"keymap が見出しだけ":        {texts(sampleConfig, keymapHeader+"\n", ""), "1 つも無い"},
		"keymap の列が足りない":       {keymap("Precomposition\tF13\n"), "keymap.tsv:3: 「状態"},
		"keymap の空の列":          {keymap("Precomposition\t\tIMEOff\n"), "keymap.tsv:3: 「状態"},
		"keymap の空行":           {keymap("\nPrecomposition\tF13\tIMEOff\n"), "keymap.tsv:3: "},
		"知らない状態名":              {keymap("Directinput\tF13\tIMEOn\n"), "keymap.tsv:3: 状態名 'Directinput' は Mozc に無い (Composition・"},
		"romaji の列が足りない":       {texts(msimeConfig, "", "a\n"), "romaji.tsv:1: "},
		"romaji の列が多い":         {texts(msimeConfig, "", "a\tあ\nb\tc\td\te\n"), "romaji.tsv:2: "},
		"romaji の出力も次の入力も空":    {texts(msimeConfig, "", "n\t\t\n"), "romaji.tsv:1: "},
		"romaji の行が無い":         {texts(msimeConfig, "", "\r\n"), "romaji.tsv:1: "},
	} {
		_, err := c.texts.config()
		assertError(t, name, err, c.want)
	}
	empty := ""
	_, err := configTexts{txtpb: msimeConfig, romaji: &empty}.config()
	assertError(t, "空の romaji.tsv", err, "romaji.tsv: 行が 1 つも無い")
}

func TestConfigAllowsWhatMozcAllows(t *testing.T) {
	// コマンド名は版で増減するので確かめない。出力が空で、次の入力だけの行も書ける
	mustConfig(t, texts(sampleConfig, keymapHeader+"\nDirectInput\tF13\tSomeFutureCommand\n", "n\t\tん\n"))
}

func TestEmptyTablesAreAbsent(t *testing.T) {
	cfg := mustConfig(t, texts(msimeConfig, "", ""))
	back, err := textsOf(withEmptyTables(cfg))
	if err != nil {
		t.Fatal(err)
	}
	if back.keymap != nil || back.romaji != nil || strings.Contains(back.txtpb, "table") {
		t.Errorf("空の表がテキストに出た: %+v", back)
	}
	assertDigest(t, "空の表", configDigest, withEmptyTables(cfg), cfg, true)
}

func TestVerboseLevelIsFilled(t *testing.T) {
	// 設定画面は保存のたびに verbose_level を入れるが、持たない config1.db もある。持たないものは既定の 0 と同じに扱う
	cfg := mustConfig(t, texts(sampleConfig, sampleKeymap, ""))
	if !cfg.has("verbose_level") || cfg.int32("verbose_level") != 0 {
		t.Error("組み立てたものに verbose_level: 0 が無い")
	}
	without := changed(cfg, func(c *message) { c.clear("verbose_level") })
	back, err := textsOf(without)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(back.txtpb, "\nverbose_level: 0\n") {
		t.Errorf("テキストに verbose_level が無い:\n%s", back.txtpb)
	}
	assertDigest(t, "無い verbose_level", configDigest, without, cfg, true)
	assertDigest(t, "verbose_level が 1", configDigest, without, changed(cfg, func(c *message) { c.set("verbose_level", number(1)) }), false)
}

func TestConfigDigest(t *testing.T) {
	cfg := mustConfig(t, texts(sampleConfig, sampleKeymap, ""))
	assertDigest(t, "general_config の有る無し", configDigest, saved(cfg, 1), cfg, true)
	assertDigest(t, "general_config の時刻", configDigest, saved(cfg, 1), saved(cfg, 2), true)
	assertDigest(t, "設定", configDigest, cfg, mustConfig(t, texts(sampleConfig+"suggestions_size: 5\n", sampleKeymap, "")), false)
	assertDigest(t, "キー設定", configDigest, cfg, mustConfig(t, texts(sampleConfig, sampleKeymap+"Prediction\tTab\tX\n", "")), false)
}

func TestDictionariesRoundTrip(t *testing.T) {
	files := map[string]string{"ユーザー辞書 1": sampleDict, "空の辞書": ""}
	s := mustStorage(t, files)
	back, err := filesOf(s)
	if err != nil {
		t.Fatal(err)
	}
	if !maps.Equal(back, files) {
		t.Errorf("got %q, want %q", back, files)
	}
	if !firstDictionary(s).all("entries")[0].msg.has("comment") {
		t.Error("コメントが空の語に comment を入れていない")
	}
	if !bytes.Equal(mustStorage(t, map[string]string{"x": "てすと\tテスト\t名詞\n"}).marshal(), mustStorage(t, map[string]string{"x": "てすと\tテスト\t名詞\t\n"}).marshal()) {
		t.Error("3 列の行が、空のコメントの 4 列の行と違う")
	}
}

func TestDictionariesAreSortedAndIDsComeFromNames(t *testing.T) {
	s := mustStorage(t, map[string]string{"b": sampleDict, "a": sampleDict})
	var names []string
	for _, d := range s.all("dictionaries") {
		names = append(names, string(d.msg.bytes("name")))
	}
	if strings.Join(names, "") != "ab" {
		t.Errorf("辞書の並び = %q", names)
	}
	// sha256("a") の頭の 8 バイト
	if got := firstDictionary(s).all("id")[0].num; got != 0xca978112ca1bbdca {
		t.Errorf("a の id = %#x", got)
	}
}

func TestDictionaryErrorsHideWords(t *testing.T) {
	tsv := func(rows string) error {
		_, err := storageOf(map[string]string{"x": rows})
		return err
	}
	assertError(t, "列が足りない", tsv(secretKey+"\t"+secretWord+"\n"), "x.tsv:1: 列が 2 個", secretKey, secretWord)
	assertError(t, "列が多い", tsv("あ\t亜\t名詞\t\n"+secretKey+"\t"+secretWord+"\t名詞\tメモ\tひみつ\n"), "x.tsv:2: 列が 5 個", secretKey, secretWord, "ひみつ")
	assertError(t, "空の読み", tsv("\t"+secretWord+"\t名詞\t\n"), "x.tsv:1: 1 列目の読みが空", secretWord)
	assertError(t, "空の単語", tsv(secretKey+"\t\t名詞\t\n"), "x.tsv:1: 2 列目の単語が空", secretKey)
	assertError(t, "どちらも空", tsv("\t\t名詞\t\n"), "x.tsv:1: 1 列目の読みと2 列目の単語が空")
	// 列がずれると品詞の列に語が入るので、品詞の値も出さない
	assertError(t, "知らない品詞", tsv(secretKey+"\t名詞\t"+secretWord+"\t\n"), "x.tsv:1: 3 列目の品詞が Mozc に無い", secretKey, secretWord)

	s := withWord(mustStorage(t, map[string]string{"x": sampleDict}), secretKey, secretWord)
	for name, c := range map[string]struct{ field, value, want string }{
		"locale":    {"locale", "ja", "辞書 'x' の 3 番目の語に locale が付いていて"},
		"読みに改行":     {"key", secretKey + "\n", "辞書 'x' の 3 番目の語にタブか改行"},
		"単語にタブ":     {"value", secretWord + "\t", "辞書 'x' の 3 番目の語にタブか改行"},
		"コメントに CR":  {"comment", "ひみつ\rのメモ", "辞書 'x' の 3 番目の語にタブか改行"},
		"UTF-8 でない": {"value", secretWord + "\xff", "辞書 'x' の 3 番目の語に UTF-8 でない字"},
	} {
		_, err := filesOf(changed(s, func(c2 *message) {
			firstDictionary(c2).all("entries")[2].msg.set(c.field, text(c.value))
		}))
		assertError(t, name, err, c.want, secretKey, secretWord, "ひみつ")
	}
}

func TestDictionaryNames(t *testing.T) {
	for _, name := range []string{"", ".hidden", "a/b", `a\b`, "a\tb", "a\nb", "a\x00"} {
		_, err := storageOf(map[string]string{name: sampleDict})
		assertError(t, "組み立て "+quote(name), err, "はファイル名にできない")
		_, err = filesOf(changed(mustStorage(t, map[string]string{"x": ""}), func(c *message) { firstDictionary(c).set("name", text(name)) }))
		assertError(t, "取り込み "+quote(name), err, "はファイル名にできない")
	}
	rename := func(first, second string) *message {
		return changed(mustStorage(t, map[string]string{"a": "", "b": sampleDict}), func(c *message) {
			c.all("dictionaries")[0].msg.set("name", text(first))
			c.all("dictionaries")[1].msg.set("name", text(second))
		})
	}
	_, err := filesOf(rename("x", "x"))
	assertError(t, "同じ名前", err, "辞書の名前 'x' が 2 つある")
	_, err = filesOf(rename("x", "\xff"))
	assertError(t, "UTF-8 でない名前", err, "2 番目の辞書の名前が UTF-8 ではない")
	_, err = dictionaryDigest(rename("x", "\xff"))
	assertError(t, "UTF-8 でない名前が混ざる", err, "比べられない")
	assertDigest(t, "UTF-8 でない名前だけ", dictionaryDigest, rename("\xfe", "\xff"), rename("\xff", "\xfe"), false)
}

func TestTooManyDictionaries(t *testing.T) {
	files := map[string]string{}
	for i := range maxDictionaries + 1 {
		files["辞書"+strings.Repeat("x", i)] = ""
	}
	_, err := storageOf(files)
	assertError(t, "101 個", err, "辞書が 101 個ある (Mozc の上限は 100 個)")
}

func TestBlankEntriesAreIgnored(t *testing.T) {
	s := mustStorage(t, map[string]string{"x": sampleDict})
	for _, w := range [][2]string{{"", ""}, {"よみ", ""}, {"", "単語"}} {
		blank := withWord(s, w[0], w[1])
		files, err := filesOf(blank)
		if err != nil || files["x"] != sampleDict {
			t.Errorf("%q: %q (%v)", w, files, err)
		}
		assertDigest(t, "空の語", dictionaryDigest, blank, s, true)
	}
	empty := mustStorage(t, map[string]string{"x": ""})
	if files, err := filesOf(withWord(empty, "", "")); err != nil || files["x"] != "" || len(files) != 1 {
		t.Errorf("空の語だけの辞書: %q (%v)", files, err)
	}
}

func TestDictionaryDigest(t *testing.T) {
	s := mustStorage(t, map[string]string{"a": sampleDict, "b": "あ\t亜\t名詞\t\n"})
	comment := func(set func(*message)) *message {
		return changed(s, func(c *message) { set(firstDictionary(c).all("entries")[0].msg) })
	}
	assertDigest(t, "id と並び", dictionaryDigest, s, changed(s, func(c *message) {
		d := c.all("dictionaries")
		d[0], d[1] = d[1], d[0]
		d[0].msg.set("id", value{num: 11262860659733797146}) // 画面が作るような値
	}), true)
	// 単語登録ダイアログと辞書ツールのインポートは、コメントが空なら comment を入れない。表で編集した語と TSV から組み立てた語は、空でも入れる
	assertDigest(t, "無いコメントと空のコメント", dictionaryDigest, s, comment(func(e *message) { e.clear("comment") }), true)
	assertDigest(t, "コメント", dictionaryDigest, s, comment(func(e *message) { e.set("comment", text("メモ")) }), false)
	assertDigest(t, "語", dictionaryDigest, s, withWord(s, "い", "伊"), false)
	assertDigest(t, "辞書の名前", dictionaryDigest, s, mustStorage(t, map[string]string{"a": sampleDict, "c": "あ\t亜\t名詞\t\n"}), false)
}

func TestUnknownFieldsAreRefused(t *testing.T) {
	cfg, err := unmarshal(configType(), append(mustConfig(t, texts(sampleConfig, sampleKeymap, "")).marshal(), futureField...))
	if err != nil {
		t.Fatal(err)
	}
	_, err = textsOf(cfg)
	assertError(t, "設定", err, "config1.db に今の .proto に無い項目がある")
	s, err := unmarshal(storageType(), append(mustStorage(t, map[string]string{"x": sampleDict}).marshal(), futureField...))
	if err != nil {
		t.Fatal(err)
	}
	_, err = filesOf(s)
	assertError(t, "辞書", err, "user_dictionary.db に今の .proto に無い項目がある")
}

func TestTableThatIsNotUTF8(t *testing.T) {
	cfg := mustConfig(t, texts(msimeConfig, "", ""))
	_, err := textsOf(changed(cfg, func(c *message) { c.set(keymapTable, text("a\xff")) }))
	assertError(t, "キー設定", err, "config1.db の custom_keymap_table が UTF-8 ではないので keymap.tsv に書けない")
	_, err = textsOf(changed(cfg, func(c *message) { c.set(romajiTable, text("a\xff")) }))
	assertError(t, "ローマ字テーブル", err, "custom_roman_table が UTF-8 ではないので romaji.tsv に書けない")
}
