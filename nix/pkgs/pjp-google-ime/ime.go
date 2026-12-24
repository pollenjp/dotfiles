package main

import (
	"bytes"
	"cmp"
	"crypto/sha256"
	"encoding/binary"
	"encoding/hex"
	"fmt"
	"maps"
	"slices"
	"strings"
	"unicode/utf8"
)

const (
	configDB     = "config1.db"
	dictionaryDB = "user_dictionary.db"
	txtpbFile    = "config.txtpb"
	keymapFile   = "keymap.tsv"
	romajiFile   = "romaji.tsv"

	keymapTable = "custom_keymap_table"
	romajiTable = "custom_roman_table"
)

// txtpbHeader は config.txtpb の頭。runner (Rust) も同じ字を書く (runner の試験が、1 行ずつ "…\n" の形でここと比べる)。
const txtpbHeader = "" +
	"# Google 日本語入力の設定 (config1.db) のうち、キー設定 (keymap.tsv)・ローマ字テーブル (romaji.tsv)・\n" +
	"# general_config を除いた全項目。protobuf のテキスト形式 (Mozc の mozc.config.Config)。\n" +
	"# 画面で変えたら Windows で dotfiles import google-ime を打って書き直す (ADR 015)。\n"

const keymapHeader = "status\tkey\tcommand"

// keymapStates は、Mozc の session/keymap.cc が受け付ける状態名 (Direct は DirectInput の別名)。コマンド名は版によって増減し、古い名前も
// 別名で通るので確かめない (ADR 015 §1 の 4)。
var keymapStates = []string{
	"Composition",
	"Conversion",
	"Direct",
	"DirectInput",
	"Precomposition",
	"Prediction",
	"Suggestion",
	"ZeroQuerySuggestion",
}

// posNames は辞書の品詞の名前。添え字が PosType の値で、並びは Mozc の data/rules/user_pos.def と同じ (テストが .proto のコメントと
// 突き合わせる)。
var posNames = []string{
	"品詞なし",
	"名詞",
	"短縮よみ",
	"サジェストのみ",
	"固有名詞",
	"人名",
	"姓",
	"名",
	"組織",
	"地名",
	"名詞サ変",
	"名詞形動",
	"数",
	"アルファベット",
	"記号",
	"顔文字",
	"副詞",
	"連体詞",
	"接続詞",
	"感動詞",
	"接頭語",
	"助数詞",
	"接尾一般",
	"接尾人名",
	"接尾地名",
	"動詞ワ行五段",
	"動詞カ行五段",
	"動詞サ行五段",
	"動詞タ行五段",
	"動詞ナ行五段",
	"動詞マ行五段",
	"動詞ラ行五段",
	"動詞ガ行五段",
	"動詞バ行五段",
	"動詞ハ行四段",
	"動詞一段",
	"動詞カ変",
	"動詞サ変",
	"動詞ザ変",
	"動詞ラ変",
	"形容詞",
	"終助詞",
	"句読点",
	"独立語",
	"抑制単語",
}

// Mozc の dictionary/user_dictionary_storage.cc の上限
const (
	maxDictionaries = 100
	maxEntries      = 1_000_000
)

// ---- 設定 (config1.db)

// splitLines は CRLF を LF にそろえ、末尾の改行を除いた行の並びにする。
func splitLines(text string) []string {
	text = strings.ReplaceAll(text, "\r\n", "\n")
	if text == "" {
		return nil
	}
	return strings.Split(strings.TrimSuffix(text, "\n"), "\n")
}

// checkKeymap は keymap.tsv を確かめ、config1.db に入れる形 (LF・末尾に改行) にする。
func checkKeymap(text string) (string, error) {
	lines := splitLines(text)
	if len(lines) == 0 || lines[0] != keymapHeader {
		return "", fmt.Errorf("%s:1: 1 行目は見出しの「status<TAB>key<TAB>command」にする", keymapFile)
	}
	if len(lines) == 1 {
		return "", fmt.Errorf("%s: キーの行が 1 つも無い (空のキー設定は配らない)", keymapFile)
	}
	for i, line := range lines[1:] {
		fields := strings.Split(line, "\t")
		if len(fields) != 3 || slices.Contains(fields, "") {
			return "", fmt.Errorf("%s:%d: 「状態<TAB>キー<TAB>コマンド」の 3 列になっていない: %s", keymapFile, i+2, quote(line))
		}
		if !slices.Contains(keymapStates, fields[0]) {
			return "", fmt.Errorf("%s:%d: 状態名 %s は Mozc に無い (%s のどれか)", keymapFile, i+2, quote(fields[0]), strings.Join(keymapStates, "・"))
		}
	}
	return strings.Join(lines, "\n") + "\n", nil
}

// checkRomaji は romaji.tsv を確かめ、config1.db に入れる形 (LF・末尾に改行) にする。
func checkRomaji(text string) (string, error) {
	lines := splitLines(text)
	if len(lines) == 0 {
		return "", fmt.Errorf("%s: 行が 1 つも無い (カスタムしないなら %s を置かない)", romajiFile, romajiFile)
	}
	for i, line := range lines {
		fields := strings.Split(line, "\t")
		if len(fields) < 2 || len(fields) > 3 || fields[0] == "" || strings.Join(fields[1:], "") == "" {
			return "", fmt.Errorf("%s:%d: 「入力<TAB>出力[<TAB>次の入力]」になっていない: %s", romajiFile, i+1, quote(line))
		}
	}
	return strings.Join(lines, "\n") + "\n", nil
}

// fillVerboseLevel は、verbose_level が無ければ既定の値を入れる。設定画面は保存のたびに入れる (Mozc の
// gui/config_dialog/config_dialog.cc の ConvertToProto) が、持たない config1.db もある。持たないものと 0 のものを、組み立てたもの・
// テキスト・比べる digest のどれでもそろえる。
func fillVerboseLevel(cfg *message) {
	if !cfg.has("verbose_level") {
		cfg.set("verbose_level", number(cfg.int32("verbose_level")))
	}
}

// configTexts は設定のテキスト。keymap と romaji は、表が無ければ nil。
type configTexts struct {
	txtpb          string
	keymap, romaji *string
}

// config はテキストから設定を組み立てる。
func (t configTexts) config() (*message, error) {
	cfg, err := parseText(configType(), t.txtpb)
	if err != nil {
		return nil, fmt.Errorf("%s:%w", txtpbFile, err)
	}
	for _, c := range []struct{ name, hint string }{
		{"general_config", "書かない (時刻・版・OS は Google 日本語入力が保存のたびに入れる)"},
		{keymapTable, "書かずに " + keymapFile + " に置く"},
		{romajiTable, "書かずに " + romajiFile + " に置く"},
	} {
		if cfg.has(c.name) {
			return nil, fmt.Errorf("%s: %s は%s", txtpbFile, c.name, c.hint)
		}
	}
	fillVerboseLevel(cfg)
	if t.keymap != nil {
		table, err := checkKeymap(*t.keymap)
		if err != nil {
			return nil, err
		}
		cfg.set(keymapTable, text(table))
	}
	if t.romaji != nil {
		table, err := checkRomaji(*t.romaji)
		if err != nil {
			return nil, err
		}
		cfg.set(romajiTable, text(table))
	}
	custom, _ := cfg.typ.byName("session_keymap").enum.valueOf("CUSTOM")
	if cfg.has("session_keymap") && cfg.int32("session_keymap") == custom && t.keymap == nil {
		return nil, fmt.Errorf("%s: session_keymap が CUSTOM なのに %s が無い", txtpbFile, keymapFile)
	}
	return cfg, nil
}

func unknownFields(db string) error {
	return fmt.Errorf("%s に今の .proto に無い項目がある (新しい版の Google 日本語入力が足した項目)。nix/pkgs/pjp-google-ime/proto/ の写しを新しくする", db)
}

// textsOf は設定をテキストにする。
func textsOf(cfg *message) (configTexts, error) {
	if cfg.hasUnknown() {
		return configTexts{}, unknownFields(configDB)
	}
	rest := cfg.clone()
	fillVerboseLevel(rest)
	table := func(name, file string) (*string, error) {
		b := rest.bytes(name)
		rest.clear(name)
		if len(b) == 0 {
			// 空の表は「無い」と同じに扱う。設定画面は、キー設定を一度もカスタムしていなくても空の表を入れる (Mozc の
			// gui/config_dialog/config_dialog.cc)
			return nil, nil
		}
		if !utf8.Valid(b) {
			return nil, fmt.Errorf("%s の %s が UTF-8 ではないので %s に書けない", configDB, name, file)
		}
		s := string(b)
		return &s, nil
	}
	keymap, err := table(keymapTable, keymapFile)
	if err != nil {
		return configTexts{}, err
	}
	romaji, err := table(romajiTable, romajiFile)
	if err != nil {
		return configTexts{}, err
	}
	rest.clear("general_config")
	return configTexts{txtpb: txtpbHeader + formatText(rest), keymap: keymap, romaji: romaji}, nil
}

func digestOf(m *message) string {
	sum := sha256.Sum256(m.marshal())
	return hex.EncodeToString(sum[:])
}

// configDigest は比べるための sha256。general_config (時刻・版・OS) は外し、空の表は「無い」に、無い verbose_level は既定の値にそろえる。
// 誤りは返さない (dictionaryDigest と同じ形にしている)。
func configDigest(cfg *message) (string, error) {
	c := cfg.clone()
	c.clear("general_config")
	for _, name := range []string{keymapTable, romajiTable} {
		if len(c.bytes(name)) == 0 {
			c.clear(name)
		}
	}
	fillVerboseLevel(c)
	return digestOf(c), nil
}

// ---- 辞書 (user_dictionary.db)

// dictionaryID は辞書の id。乱数ではなく名前から作る (0 は使わない)。
func dictionaryID(name string) uint64 {
	sum := sha256.Sum256([]byte(name))
	return cmp.Or(binary.BigEndian.Uint64(sum[:8]), 1)
}

func checkDictionaryName(name string) error {
	if name == "" || strings.HasPrefix(name, ".") || strings.ContainsAny(name, "/\\\t\n\r\x00") {
		return fmt.Errorf("辞書の名前 %s はファイル名にできない (画面で名前を変える)", quote(name))
	}
	return nil
}

// storageOf は {辞書の名前: TSV の中身} から辞書を組み立てる。
//
// 誤りにはセルの中身 (読み・単語・品詞・コメント) を出さない。出力はエージェントなどのログにも残るため。列がずれると品詞の列に語が入るので、
// 品詞の値も出さない。
func storageOf(files map[string]string) (*message, error) {
	if len(files) > maxDictionaries {
		return nil, fmt.Errorf("辞書が %d 個ある (Mozc の上限は %d 個)", len(files), maxDictionaries)
	}
	storage := newMessage(storageType())
	dictionary := storage.typ.byName("dictionaries").message
	entry := dictionary.byName("entries").message
	for _, name := range slices.Sorted(maps.Keys(files)) {
		if err := checkDictionaryName(name); err != nil {
			return nil, err
		}
		lines := splitLines(files[name])
		if len(lines) > maxEntries {
			return nil, fmt.Errorf("%s.tsv: 語が %d 個ある (Mozc の上限は %d 個)", name, len(lines), maxEntries)
		}
		d := newMessage(dictionary)
		d.set("id", value{num: dictionaryID(name)})
		d.set("name", text(name))
		for i, line := range lines {
			fields := strings.Split(line, "\t")
			if len(fields) != 3 && len(fields) != 4 {
				return nil, fmt.Errorf("%s.tsv:%d: 列が %d 個ある (「読み<TAB>単語<TAB>品詞<TAB>コメント」の 4 列。コメントが無ければ 3 列でもよい)", name, i+1, len(fields))
			}
			var empty []string
			for j, label := range []string{"1 列目の読み", "2 列目の単語"} {
				if fields[j] == "" {
					empty = append(empty, label)
				}
			}
			if len(empty) > 0 {
				return nil, fmt.Errorf("%s.tsv:%d: %sが空", name, i+1, strings.Join(empty, "と"))
			}
			pos := slices.Index(posNames, fields[2])
			if pos < 0 {
				return nil, fmt.Errorf("%s.tsv:%d: 3 列目の品詞が Mozc に無い (品詞の名前は Mozc の user_pos.def と同じ書き方。辞書ツールのエクスポートと同じ)", name, i+1)
			}
			e := newMessage(entry)
			e.set("key", text(fields[0]))
			e.set("value", text(fields[1]))
			// コメントが空の語は、Windows 側では、辞書ツールの表で編集した語なら comment が「ある」で、単語登録ダイアログ・インポートで
			// 入れた語なら「無い」で入っている。ここでは必ず入れ、比べる digest (dictionaryDigest) は両方を同じに扱う
			e.set("comment", text(strings.Join(fields[3:], "")))
			e.set("pos", number(int32(pos)))
			d.add("entries", nested(e))
		}
		storage.add("dictionaries", nested(d))
	}
	return storage, nil
}

// blank は、読みか単語が空の語か。Mozc は変換に使わない (dictionary/user_dictionary_util.cc の ValidateEntry が弾き、
// dictionary/user_dictionary.cc の TokensIndex::AddEntry が読み飛ばす)。辞書ツールで行を足して何も入れずに閉じると残る。TSV にも書けない
// (1 列目と 2 列目は空にできない) ので、「無い」と同じに扱う。
func blank(entry *message) bool {
	return len(entry.bytes("key")) == 0 || len(entry.bytes("value")) == 0
}

// filesOf は辞書を {辞書の名前: TSV の中身} にする。読みか単語が空の語は書かない。誤りには語を出さない (何番目の語かだけ)。
func filesOf(storage *message) (map[string]string, error) {
	if storage.hasUnknown() {
		return nil, unknownFields(dictionaryDB)
	}
	files := map[string]string{}
	for i, v := range storage.all("dictionaries") {
		d := v.msg
		name := string(d.bytes("name"))
		if !utf8.ValidString(name) {
			return nil, fmt.Errorf("%d 番目の辞書の名前が UTF-8 ではないので、ファイル名にできない (画面で名前を変える)", i+1)
		}
		if err := checkDictionaryName(name); err != nil {
			return nil, err
		}
		if _, twice := files[name]; twice {
			return nil, fmt.Errorf("辞書の名前 %s が 2 つある (画面で名前を変える)", quote(name))
		}
		var rows strings.Builder
		for j, v := range d.all("entries") {
			row, err := rowOf(v.msg)
			if err != nil {
				return nil, fmt.Errorf("辞書 %s の %d 番目の語に%w、TSV に書けない", quote(name), j+1, err)
			}
			rows.WriteString(row)
		}
		files[name] = rows.String()
	}
	return files, nil
}

// rowOf は語を TSV の 1 行にする (読みか単語が空なら空)。
func rowOf(entry *message) (string, error) {
	if blank(entry) {
		return "", nil
	}
	if len(entry.bytes("locale")) > 0 {
		return "", fmt.Errorf(" locale が付いていて")
	}
	key, word, comment := entry.bytes("key"), entry.bytes("value"), entry.bytes("comment")
	for _, cell := range [][]byte{key, word, comment} {
		if !utf8.Valid(cell) {
			return "", fmt.Errorf(" UTF-8 でない字があり")
		}
		if bytes.ContainsAny(cell, "\t\n\r") {
			return "", fmt.Errorf("タブか改行が入っていて")
		}
	}
	return fmt.Sprintf("%s\t%s\t%s\t%s\n", key, word, posNames[entry.int32("pos")], comment), nil
}

// dictionaryDigest は比べるための sha256。辞書の id と辞書の並びは外し (画面で作った辞書の id は乱数のため)、読みか単語が空の語は外し、
// 空のコメントは「無い」にそろえる。
func dictionaryDigest(storage *message) (string, error) {
	s := storage.clone()
	dictionaries := s.all("dictionaries")
	valid := 0
	for _, d := range dictionaries {
		if utf8.Valid(d.msg.bytes("name")) {
			valid++
		}
	}
	if valid != 0 && valid != len(dictionaries) {
		return "", fmt.Errorf("辞書の名前に UTF-8 のものとそうでないものが混ざっていて、比べられない")
	}
	slices.SortStableFunc(dictionaries, func(a, b value) int { return bytes.Compare(a.msg.bytes("name"), b.msg.bytes("name")) })
	for _, d := range dictionaries {
		d.msg.clear("id")
		entries := d.msg.all("entries")
		d.msg.clear("entries")
		for _, e := range entries {
			if blank(e.msg) {
				continue
			}
			if len(e.msg.bytes("comment")) == 0 {
				e.msg.clear("comment") // 単語登録ダイアログとインポートは空のコメントを入れない
			}
			d.msg.add("entries", e)
		}
	}
	return digestOf(s), nil
}
