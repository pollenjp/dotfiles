// サブコマンドのテスト (一時ディレクトリのファイルで流す)。flake の checks (pjp-google-ime-unittest) と CI の go が流す。Windows には触らない。
//
// ## 確かめること
//
//   - build は 2 つのファイルを毎回同じバイト列で書く。辞書のディレクトリを渡さなければ (空でも) 辞書は書かない。誤りがあれば何も書かない
//   - check の出力と、誤りのファイルと行 (辞書の語は出さない)、digest、decode が書くファイル
//   - import: Windows 側を写す (無くなった表と辞書のファイルは消す)・2 回目は「同じです」・断るときは何も書かない・単語登録の形の辞書・
//     空の語・空の表・Windows 側に辞書が無ければ TSV を残す
//   - 読むファイル: 改行は CRLF も単独の CR も LF と同じ、UTF-8 でなければ止まる、*.tsv は . で始まる名前も拾いディレクトリは拾わない、
//     無い辞書のディレクトリは空と同じ、読めない所は止まる
//   - 引数: 使い方の誤りは終了コード 2 とその文、--name=値・縮めた名前・--、-h
package main

import (
	"bytes"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
)

// ws は、テストごとの作業場所。テキストは conf と dicts、Windows 側は win に置く。
type ws struct {
	t                     *testing.T
	root                  string
	conf, dicts, win, out string
}

func newWS(t *testing.T) *ws {
	root := t.TempDir()
	w := &ws{t: t, root: root}
	for name, p := range map[string]*string{"conf": &w.conf, "dicts": &w.dicts, "win": &w.win, "out": &w.out} {
		*p = filepath.Join(root, name)
	}
	w.write("conf/config.txtpb", sampleConfig)
	w.write("conf/keymap.tsv", sampleKeymap)
	w.write("dicts/ユーザー辞書 1.tsv", sampleDict)
	return w
}

func (w *ws) write(name, text string) {
	w.t.Helper()
	if err := writeFile(filepath.Join(w.root, name), []byte(text)); err != nil {
		w.t.Fatal(err)
	}
}

func (w *ws) read(name string) string {
	w.t.Helper()
	b, err := os.ReadFile(filepath.Join(w.root, name))
	if err != nil {
		w.t.Fatal(err)
	}
	return string(b)
}

func (w *ws) exists(name string) bool {
	_, err := os.Stat(filepath.Join(w.root, name))
	return err == nil
}

// files は作業場所の下のファイルと中身。
func (w *ws) files() map[string]string {
	w.t.Helper()
	files := map[string]string{}
	if err := filepath.WalkDir(w.root, func(path string, d os.DirEntry, err error) error {
		if err == nil && !d.IsDir() {
			name, _ := filepath.Rel(w.root, path)
			files[name] = w.read(name)
		}
		return err
	}); err != nil {
		w.t.Fatal(err)
	}
	return files
}

type result struct {
	code        int
	out, stderr string
}

func runCLI(args ...string) result {
	var out, stderr bytes.Buffer
	code := exitCode(run(args, &out, &stderr), &stderr)
	return result{code, out.String(), stderr.String()}
}

// ok は流して、終了コード 0 を確かめる。
func (w *ws) ok(args ...string) result {
	w.t.Helper()
	r := runCLI(args...)
	if r.code != 0 {
		w.t.Fatalf("%q: 終了コード %d\n%s", args, r.code, r.stderr)
	}
	return r
}

// refused は流して、終了コード 1 と want を含む誤りを確かめる。ファイルは 1 つも変わらない。
func (w *ws) refused(want string, args ...string) result {
	w.t.Helper()
	before := w.files()
	r := runCLI(args...)
	if r.code != 1 || !strings.HasPrefix(r.stderr, "pjp-google-ime: ") || !strings.Contains(r.stderr, want) {
		w.t.Errorf("%q: %+v, want 終了コード 1 と %q", args, r, want)
	}
	after := w.files()
	for name, text := range before {
		if after[name] != text {
			w.t.Errorf("%q: 断ったのに %s が変わった", args, name)
		}
	}
	if len(after) != len(before) {
		w.t.Errorf("%q: 断ったのにファイルの数が変わった (%d → %d)", args, len(before), len(after))
	}
	return r
}

func (w *ws) build() result {
	return runCLI("build", "--config-dir", w.conf, "--dictionary-dir", w.dicts, "--out", w.out)
}

func (w *ws) importArgs() []string {
	return []string{"import", "--windows-dir", w.win, "--config-dir", w.conf, "--dictionary-dir", w.dicts}
}

func TestBuildIsDeterministic(t *testing.T) {
	w := newWS(t)
	for _, out := range []string{"o1", "a/b/o2"} {
		w.ok("build", "--config-dir", w.conf, "--dictionary-dir", w.dicts, "--out", filepath.Join(w.root, out))
	}
	for _, name := range []string{configDB, dictionaryDB} {
		if w.read("o1/"+name) != w.read("a/b/o2/"+name) {
			t.Errorf("%s が毎回同じでない", name)
		}
	}
}

func TestBuildWithoutDictionaries(t *testing.T) {
	for _, args := range [][]string{nil, {"--dictionary-dir", ""}} {
		w := newWS(t)
		w.ok(append([]string{"build", "--config-dir", w.conf, "--out", w.out}, args...)...)
		if !w.exists("out/config1.db") || w.exists("out/user_dictionary.db") {
			t.Errorf("%q: config1.db だけを書いていない", args)
		}
	}
	// 無い辞書のディレクトリは、空と同じ
	w := newWS(t)
	w.ok("build", "--config-dir", w.conf, "--dictionary-dir", filepath.Join(w.root, "nosuch"), "--out", w.out)
	if w.read("out/user_dictionary.db") != "" {
		t.Error("無いディレクトリから、空でない辞書を組み立てた")
	}
}

func TestBuildRefusesWithoutWriting(t *testing.T) {
	w := newWS(t)
	w.write("dicts/x.tsv", secretKey+"\t"+secretWord+"\t名刺\t\n")
	w.refused("x.tsv:1: ", "build", "--config-dir", w.conf, "--dictionary-dir", w.dicts, "--out", w.out)
}

func TestCheck(t *testing.T) {
	w := newWS(t)
	if got, want := w.ok("check", "--config-dir", w.conf).out, "OK: "+w.conf+"\n"; got != want {
		t.Errorf("got %q, want %q", got, want)
	}
	if got, want := w.ok("check", "--config-dir", w.conf, "--dictionary-dir", w.dicts).out, "OK: "+w.conf+" と辞書 1 個 ("+w.dicts+")\n"; got != want {
		t.Errorf("got %q, want %q", got, want)
	}
	w.write("conf/keymap.tsv", sampleKeymap+"Precomposition\tF14\n")
	w.refused("keymap.tsv:5: ", "check", "--config-dir", w.conf)
	w.write("conf/keymap.tsv", sampleKeymap)
	w.write("dicts/x.tsv", secretKey+"\t"+secretWord+"\t名刺\t\n")
	r := w.refused("x.tsv:1: ", "check", "--config-dir", w.conf, "--dictionary-dir", w.dicts)
	for _, word := range []string{secretKey, secretWord, "名刺"} {
		if strings.Contains(r.out+r.stderr, word) {
			t.Errorf("出力に語が出た: %+v", r)
		}
	}
}

func TestReadsTexts(t *testing.T) {
	w := newWS(t)
	w.build()
	want := w.read("out/config1.db") + w.read("out/user_dictionary.db")
	for _, newline := range []string{"\r\n", "\r"} {
		w.write("conf/config.txtpb", strings.ReplaceAll(sampleConfig, "\n", newline))
		w.write("conf/keymap.tsv", strings.ReplaceAll(sampleKeymap, "\n", newline))
		w.write("dicts/ユーザー辞書 1.tsv", strings.ReplaceAll(sampleDict, "\n", newline))
		w.build()
		if w.read("out/config1.db")+w.read("out/user_dictionary.db") != want {
			t.Errorf("改行が %q だと中身が変わる", newline)
		}
	}

	w.write("dicts/dir.tsv/memo.txt", "")
	w.write("dicts/memo.txt", "")
	w.ok("check", "--config-dir", w.conf, "--dictionary-dir", w.dicts)
	w.write("dicts/.hidden.tsv", "")
	w.refused("辞書の名前 '.hidden' はファイル名にできない", "check", "--config-dir", w.conf, "--dictionary-dir", w.dicts)

	w.refused("conf/config.txtpb を読めない (not a directory)", "check", "--config-dir", w.conf, "--dictionary-dir", w.conf+"/config.txtpb")
	w.write("conf/romaji.tsv", "a\t\xff\n")
	w.refused(w.conf+"/romaji.tsv が UTF-8 ではない", "check", "--config-dir", w.conf)
	w.refused("nosuch/config.txtpb が無い", "check", "--config-dir", w.root+"/./nosuch/")
}

func TestDigest(t *testing.T) {
	w := newWS(t)
	w.build()
	want, err := configDigest(mustConfig(t, texts(sampleConfig, sampleKeymap, "")))
	if err != nil {
		t.Fatal(err)
	}
	if got := w.ok("digest", "--kind", "config", w.out+"/config1.db").out; got != want+"\n" {
		t.Errorf("got %q, want %q", got, want)
	}
	w.ok("digest", "--kind", "dictionary", w.out+"/user_dictionary.db")
	w.write("broken.db", "\xff\xff\xff")
	w.refused("broken.db を読めない (壊れているか、", "digest", "--kind", "config", w.root+"/broken.db")
	w.refused("nosuch.db を読めない (no such file or directory)", "digest", "--kind", "config", w.root+"/nosuch.db")
}

func TestDecode(t *testing.T) {
	w := newWS(t)
	w.build()
	decoded := filepath.Join(w.root, "decoded")
	w.ok("decode", "--kind", "config", w.out+"/config1.db", "--out", decoded)
	w.ok("decode", "--kind", "dictionary", w.out+"/user_dictionary.db", "--out", decoded)
	if w.read("decoded/keymap.tsv") != sampleKeymap || w.exists("decoded/romaji.tsv") || w.read("decoded/dictionaries/ユーザー辞書 1.tsv") != sampleDict {
		t.Error("戻したテキストが元と違う")
	}
}

func TestImportMirrorsWindows(t *testing.T) {
	w := newWS(t)
	// Windows 側: 画面で保存した (general_config あり)・romaji は無い・辞書は 1 つ
	w.write("win/config1.db", string(saved(mustConfig(t, texts(sampleConfig, sampleKeymap, "")), 1782652220).marshal()))
	w.write("win/user_dictionary.db", string(mustStorage(t, map[string]string{"新しい辞書": sampleDict}).marshal()))
	// repo 側: romaji.tsv と、Windows 側に無い辞書がある
	w.write("conf/romaji.tsv", sampleRomaji)
	want := "書いた: " + w.conf + "/config.txtpb\n消した: " + w.conf + "/romaji.tsv\n書いた: " + w.dicts + "/新しい辞書.tsv\n消した: " + w.dicts + "/ユーザー辞書 1.tsv\n"
	if got := w.ok(w.importArgs()...).out; got != want {
		t.Errorf("got\n%s\nwant\n%s", got, want)
	}
	if w.exists("conf/romaji.tsv") || w.exists("dicts/ユーザー辞書 1.tsv") || w.read("dicts/新しい辞書.tsv") != sampleDict {
		t.Error("Windows 側を写していない")
	}
	// 取り込んだテキストから組み立てると、Windows 側と同じ digest になる
	w.build()
	for kind, name := range map[string]string{"config": configDB, "dictionary": dictionaryDB} {
		if w.ok("digest", "--kind", kind, w.out+"/"+name).out != w.ok("digest", "--kind", kind, w.win+"/"+name).out {
			t.Errorf("%s の digest が Windows 側と違う", name)
		}
	}
	if got := w.ok(w.importArgs()...).out; got != "テキストは今のままで同じです。\n" {
		t.Errorf("2 回目の出力 = %q", got)
	}
}

func TestImportRefusesWithoutWriting(t *testing.T) {
	w := newWS(t)
	w.refused(w.win+"/config1.db が無い", w.importArgs()...)

	cfg := mustConfig(t, texts(sampleConfig+"suggestions_size: 9\n", sampleKeymap, ""))
	w.write("win/config1.db", string(cfg.marshal())+futureField)
	w.refused(".proto に無い項目", w.importArgs()...)

	// session_keymap が CUSTOM なのに表が空なら、組み立てられない
	w.write("win/config1.db", string(withEmptyTables(cfg).marshal()))
	w.refused("CUSTOM なのに keymap.tsv が無い", w.importArgs()...)

	w.write("win/config1.db", string(cfg.marshal()))
	w.write("win/user_dictionary.db", string(changed(mustStorage(t, map[string]string{"ok": sampleDict}), func(c *message) {
		firstDictionary(c).set("name", text("a/b"))
	}).marshal()))
	w.refused("ファイル名にできない", w.importArgs()...)

	w.write("win/user_dictionary.db", "")
	w.write("conf/keymap.tsv", "\xff")
	w.refused("keymap.tsv が UTF-8 ではない", w.importArgs()...)
}

func TestImportWordsFromTheScreens(t *testing.T) {
	// 単語登録ダイアログで足した語 (comment を持たない) は、4 列目が空になる。辞書ツールで行を足して何も入れなかった語は書かない
	w := newWS(t)
	w.write("win/config1.db", string(mustConfig(t, texts(sampleConfig, sampleKeymap, "")).marshal()))
	s := withWord(withWord(mustStorage(t, map[string]string{"ユーザー辞書 1": sampleDict}), "", ""), secretKey, secretWord)
	w.write("win/user_dictionary.db", string(s.marshal()))
	w.ok(w.importArgs()...)
	if got, want := w.read("dicts/ユーザー辞書 1.tsv"), sampleDict+secretKey+"\t"+secretWord+"\t名詞\t\n"; got != want {
		t.Errorf("got %q, want %q", got, want)
	}
}

func TestImportEmptyTables(t *testing.T) {
	// 設定画面が保存した config1.db (カスタムしていないキー設定が空の表で入っている)
	w := newWS(t)
	w.write("win/config1.db", string(saved(withEmptyTables(mustConfig(t, texts(msimeConfig, "", ""))), 1782652220).marshal()))
	w.ok("import", "--windows-dir", w.win, "--config-dir", w.conf)
	if w.exists("conf/keymap.tsv") || w.exists("conf/romaji.tsv") || !strings.Contains(w.read("conf/config.txtpb"), "session_keymap: MSIME") {
		t.Error("空の表を「無い」と同じに扱っていない")
	}
}

func TestImportWithoutWindowsDictionary(t *testing.T) {
	w := newWS(t)
	w.write("win/config1.db", string(mustConfig(t, texts(sampleConfig+"suggestions_size: 7\n", sampleKeymap, "")).marshal()))
	r := w.ok(w.importArgs()...)
	if want := "pjp-google-ime: " + w.win + "/user_dictionary.db が無いので、辞書は取り込みません (TSV はそのまま)\n"; r.stderr != want {
		t.Errorf("stderr = %q, want %q", r.stderr, want)
	}
	if w.read("dicts/ユーザー辞書 1.tsv") != sampleDict || !strings.Contains(w.read("conf/config.txtpb"), "suggestions_size: 7") {
		t.Error("TSV を残して設定だけを取り込んでいない")
	}
	// 渡していなければ、知らせも出さない
	if r := w.ok("import", "--windows-dir", w.win, "--config-dir", w.conf); r.stderr != "" {
		t.Errorf("stderr = %q", r.stderr)
	}
}

func TestArguments(t *testing.T) {
	for _, c := range []struct{ args, want string }{
		{"", "error: the following arguments are required: cmd"},
		{"nope", "error: argument cmd: invalid choice: 'nope' (choose from 'build', 'check', 'decode', 'digest', 'import')"},
		{"build", "build: error: the following arguments are required: --config-dir, --out"},
		{"digest", "digest: error: the following arguments are required: --kind, file"},
		{"digest --kind x f", "digest: error: argument --kind: invalid choice: 'x' (choose from 'config', 'dictionary')"},
		{"check --config-dir", "check: error: argument --config-dir: expected one argument"},
		{"check --config-dir --dictionary-dir d", "check: error: argument --config-dir: expected one argument"},
		{"check --config-dir=x extra --bogus", "error: unrecognized arguments: extra --bogus"},
		{"--bogus check --config-dir=x", "error: unrecognized arguments: --bogus"},
	} {
		r := runCLI(strings.Fields(c.args)...)
		if r.code != 2 || r.out != "" || !strings.HasPrefix(r.stderr, "usage: pjp-google-ime ") || !strings.HasSuffix(r.stderr, "pjp-google-ime "+c.want+"\n") && !strings.HasSuffix(r.stderr, "pjp-google-ime: "+c.want+"\n") {
			t.Errorf("%q: %+v, want 終了コード 2 と %q", c.args, r, c.want)
		}
	}
	w := newWS(t)
	for _, args := range [][]string{
		{"check", "--config-dir=" + w.conf},
		{"check", "--conf", w.conf},
		{"check", "--conf=" + w.conf, "--"},
	} {
		w.ok(args...)
	}
	t.Chdir(w.root)
	w.write("-x.db", "")
	w.ok("digest", "--kind", "config", "--", "-x.db")
}

func TestHelp(t *testing.T) {
	for _, flag := range []string{"-h", "--help"} {
		if r := runCLI(flag); r.code != 0 || r.out != help {
			t.Errorf("%s: %+v", flag, r)
		}
	}
	for name, c := range commands {
		r := runCLI(name, "-h")
		if r.code != 0 || !strings.HasPrefix(r.out, "usage: "+c.usage+"\n") {
			t.Errorf("%s -h: %+v", name, r)
		}
		for _, o := range c.options {
			if strings.Count(r.out, o.name) < 2 { // 使い方の行と、引数の説明
				t.Errorf("%s -h に %s の説明が無い", name, o.name)
			}
		}
		if !slices.ContainsFunc(strings.Split(help, "\n"), func(line string) bool { return strings.HasPrefix(line, "    "+name+" ") }) {
			t.Errorf("--help に %s が無い", name)
		}
	}
}
