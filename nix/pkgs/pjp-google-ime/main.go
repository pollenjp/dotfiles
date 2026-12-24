// pjp-google-ime は、Google 日本語入力の設定 (config1.db) とユーザー辞書 (user_dictionary.db) を、repo のテキストと行き来させる
// (dotfiles-private の docs/adr/015_win_google_ime_powertoys_20261011T234247JST/README.md)。
//
// Windows には触らない。読み書きするのは渡されたパスのファイルだけで、Windows 側へ置くのと変換サーバーを落とすのは Windows の runner の手順
// google-ime がやる。
//
// テキストの形:
//
//	<config-dir>/config.txtpb    config1.db のうち、general_config・custom_keymap_table・custom_roman_table を除いた全項目 (protobuf の
//	                             テキスト形式)
//	<config-dir>/keymap.tsv      custom_keymap_table の文字列そのもの (キー設定の画面のエクスポートと同じ。表が空なら置かない)
//	<config-dir>/romaji.tsv      custom_roman_table の文字列そのもの (カスタムしたときだけ置く)
//	<dictionary-dir>/<名前>.tsv  辞書 1 つ。「読み<TAB>単語<TAB>品詞<TAB>コメント」(辞書ツールのエクスポートと同じ。読みか単語が空の語は、
//	                             Mozc が使わないので書かない)
//
// 同じテキストからは毎回同じバイト列を組み立てる。時刻も乱数も入れない (general_config は書かず、辞書の id は名前の sha256 から作る)。
package main

import (
	"bytes"
	"errors"
	"fmt"
	"io"
	"os"
	"slices"
	"strings"
)

const (
	program = "pjp-google-ime"
	usage   = "usage: pjp-google-ime [-h] {build,check,decode,digest,import} ...\n"
	help    = usage + `
Google 日本語入力の設定とユーザー辞書を、repo のテキストと行き来させる (ADR 015)

positional arguments:
  {build,check,decode,digest,import}
    build               テキストから config1.db (と user_dictionary.db) を組み立てる
    check               テキストを確かめるだけ (何も書かない)
    decode              バイナリをテキストに戻す (--out の下に書く)
    digest              比べるための sha256 を出す (時刻・辞書の id と並びは外す)
    import              Windows 側のファイルを読み、テキストを書き直す

options:
  -h, --help            show this help message and exit
`
)

// arguments はサブコマンドの引数。名前は「--config-dir」か、位置で渡す「file」。
type arguments map[string]string

type command struct {
	usage   string // 「usage: 」より後ろ (2 行目からは字下げして続ける)
	options []option
	run     func(a arguments, stdout, stderr io.Writer) error
}

type option struct {
	name     string
	required bool
	choices  []string
}

var kinds = []string{"config", "dictionary"}

var commands = map[string]command{
	"build": {
		usage: `pjp-google-ime build [-h] --config-dir CONFIG_DIR
                            [--dictionary-dir DICTIONARY_DIR] --out OUT`,
		options: []option{{name: "--config-dir", required: true}, {name: "--dictionary-dir"}, {name: "--out", required: true}},
		run:     build,
	},
	"check": {
		usage: `pjp-google-ime check [-h] --config-dir CONFIG_DIR
                            [--dictionary-dir DICTIONARY_DIR]`,
		options: []option{{name: "--config-dir", required: true}, {name: "--dictionary-dir"}},
		run:     check,
	},
	"decode": {
		usage:   `pjp-google-ime decode [-h] --kind {config,dictionary} --out OUT file`,
		options: []option{{name: "--kind", required: true, choices: kinds}, {name: "file", required: true}, {name: "--out", required: true}},
		run:     decode,
	},
	"digest": {
		usage:   `pjp-google-ime digest [-h] --kind {config,dictionary} file`,
		options: []option{{name: "--kind", required: true, choices: kinds}, {name: "file", required: true}},
		run:     digest,
	},
	"import": {
		usage: `pjp-google-ime import [-h] --windows-dir WINDOWS_DIR
                             --config-dir CONFIG_DIR
                             [--dictionary-dir DICTIONARY_DIR]`,
		options: []option{{name: "--windows-dir", required: true}, {name: "--config-dir", required: true}, {name: "--dictionary-dir"}},
		run:     importWindows,
	},
}

// ---- サブコマンド

// buildConfig は、dir のテキストから設定を組み立て、読み直しても同じ中身に戻ることを確かめる。
func buildConfig(dir string) ([]byte, error) {
	texts, err := readConfigDir(dir)
	if err != nil {
		return nil, err
	}
	cfg, err := texts.config()
	if err != nil {
		return nil, err
	}
	data := cfg.marshal()
	again, err := decodeDB(configType(), data, txtpbFile)
	if err != nil {
		return nil, err
	}
	if texts, err = textsOf(again); err != nil {
		return nil, err
	}
	if again, err = texts.config(); err != nil {
		return nil, err
	}
	return data, sameBytes(dir, data, again)
}

// buildDictionaries は、dir の TSV から辞書を組み立て、読み直しても同じ中身に戻ることを確かめる。辞書の数も返す。
func buildDictionaries(dir string) ([]byte, int, error) {
	files, err := readDictionaryDir(dir)
	if err != nil {
		return nil, 0, err
	}
	storage, err := storageOf(files)
	if err != nil {
		return nil, 0, err
	}
	data := storage.marshal()
	again, err := decodeDB(storageType(), data, dictionaryDB)
	if err != nil {
		return nil, 0, err
	}
	back, err := filesOf(again)
	if err != nil {
		return nil, 0, err
	}
	if again, err = storageOf(back); err != nil {
		return nil, 0, err
	}
	return data, len(files), sameBytes(dir, data, again)
}

func sameBytes(dir string, data []byte, again *message) error {
	if !bytes.Equal(data, again.marshal()) {
		return fmt.Errorf("%s: 組み立てたものを読み直すと中身が変わる", dir)
	}
	return nil
}

func build(a arguments, _, _ io.Writer) error {
	config, err := buildConfig(a["--config-dir"])
	if err != nil {
		return err
	}
	var dictionaries []byte
	if dir := a["--dictionary-dir"]; dir != "" {
		if dictionaries, _, err = buildDictionaries(dir); err != nil {
			return err
		}
	}
	if err := writeFile(joinPath(a["--out"], configDB), config); err != nil {
		return err
	}
	if a["--dictionary-dir"] == "" {
		return nil
	}
	return writeFile(joinPath(a["--out"], dictionaryDB), dictionaries)
}

func check(a arguments, stdout, _ io.Writer) error {
	if _, err := buildConfig(a["--config-dir"]); err != nil {
		return err
	}
	dictionaries := ""
	if dir := a["--dictionary-dir"]; dir != "" {
		_, n, err := buildDictionaries(dir)
		if err != nil {
			return err
		}
		dictionaries = fmt.Sprintf(" と辞書 %d 個 (%s)", n, dir)
	}
	_, err := fmt.Fprintf(stdout, "OK: %s%s\n", a["--config-dir"], dictionaries)
	return err
}

func decode(a arguments, _, _ io.Writer) error {
	var c changes
	if a["--kind"] == "config" {
		cfg, err := readDB(configType(), a["file"])
		if err != nil {
			return err
		}
		texts, err := textsOf(cfg)
		if err != nil {
			return err
		}
		if err := c.putConfig(a["--out"], texts); err != nil {
			return err
		}
	} else {
		storage, err := readDB(storageType(), a["file"])
		if err != nil {
			return err
		}
		files, err := filesOf(storage)
		if err != nil {
			return err
		}
		if err := c.putDictionaries(joinPath(a["--out"], "dictionaries"), files); err != nil {
			return err
		}
	}
	_, err := c.write()
	return err
}

func digest(a arguments, stdout, _ io.Writer) error {
	typ, sum := configType(), configDigest
	if a["--kind"] == "dictionary" {
		typ, sum = storageType(), dictionaryDigest
	}
	m, err := readDB(typ, a["file"])
	if err != nil {
		return err
	}
	hash, err := sum(m)
	if err != nil {
		return err
	}
	_, err = fmt.Fprintln(stdout, hash)
	return err
}

func importWindows(a arguments, stdout, stderr io.Writer) error {
	path := joinPath(a["--windows-dir"], configDB)
	if !isFile(path) {
		return fmt.Errorf("%s が無い", path)
	}
	cfg, err := readDB(configType(), path)
	if err != nil {
		return err
	}
	texts, err := textsOf(cfg)
	if err != nil {
		return err
	}
	back, err := texts.config()
	if err != nil {
		return err
	}
	if err := sameDigest(configDigest, cfg, back, configDB+" をテキストに戻すと中身が変わる (テキストで表せない項目がある)"); err != nil {
		return err
	}
	var dictionaries map[string]string // nil なら TSV に触らない
	if a["--dictionary-dir"] != "" {
		if path := joinPath(a["--windows-dir"], dictionaryDB); isFile(path) {
			if dictionaries, err = importedDictionaries(path); err != nil {
				return err
			}
		} else {
			// ファイルが無いのは、まだ辞書を作っていないか置き場所が違うかで、辞書を全部消したのとは違う。TSV は消さずに残す (消えた辞書の
			// TSV を消すのは、ファイルがあって辞書が無いとき)
			_, _ = fmt.Fprintf(stderr, "%s: %s が無いので、辞書は取り込みません (TSV はそのまま)\n", program, path)
		}
	}
	// ここまで通ってから書く (途中で止まっても、テキストを半端に書き換えない)
	var c changes
	if err := c.putConfig(a["--config-dir"], texts); err != nil {
		return err
	}
	if dictionaries != nil {
		if err := c.putDictionaries(a["--dictionary-dir"], dictionaries); err != nil {
			return err
		}
	}
	lines, err := c.write()
	if len(c) == 0 {
		lines = []string{"テキストは今のままで同じです。"}
	}
	for _, line := range lines {
		_, _ = fmt.Fprintln(stdout, line)
	}
	return err
}

// importedDictionaries は path の辞書を TSV にし、組み立て直しても同じ中身になることを確かめる。
func importedDictionaries(path string) (map[string]string, error) {
	storage, err := readDB(storageType(), path)
	if err != nil {
		return nil, err
	}
	files, err := filesOf(storage)
	if err != nil {
		return nil, err
	}
	back, err := storageOf(files)
	if err != nil {
		return nil, err
	}
	return files, sameDigest(dictionaryDigest, storage, back, dictionaryDB+" をテキストに戻すと中身が変わる (TSV で表せない項目がある)")
}

func sameDigest(sum func(*message) (string, error), m, back *message, differs string) error {
	a, err := sum(m)
	if err != nil {
		return err
	}
	b, err := sum(back)
	if err != nil {
		return err
	}
	if a != b {
		return fmt.Errorf("%s", differs)
	}
	return nil
}

// ---- 引数

// usageError は使い方の誤り (終了コード 2)。command はサブコマンドの名前 (外側なら空)。
type usageError struct{ command, message string }

// help は、サブコマンドの使い方の文。
func (c command) help() string {
	var positional, options strings.Builder
	for _, o := range c.options {
		name, isOption := strings.CutPrefix(o.name, "--")
		switch {
		case !isOption:
			fmt.Fprintf(&positional, "\npositional arguments:\n  %s\n", name)
		case o.choices != nil:
			fmt.Fprintf(&options, "  %s {%s}\n", o.name, strings.Join(o.choices, ","))
		default:
			fmt.Fprintf(&options, "  %s %s\n", o.name, strings.ToUpper(strings.ReplaceAll(name, "-", "_")))
		}
	}
	return fmt.Sprintf("usage: %s\n%s\noptions:\n  -h, --help            show this help message and exit\n%s", c.usage, &positional, &options)
}

func (e usageError) Error() string {
	if e.command == "" {
		return fmt.Sprintf("%s%s: error: %s", usage, program, e.message)
	}
	return fmt.Sprintf("usage: %s\n%s %s: error: %s", commands[e.command].usage, program, e.command, e.message)
}

// isOption は、値や位置の引数でなく、名前の書き方か (- だけは値)。
func isOption(arg string) bool { return len(arg) > 1 && arg[0] == '-' }

// parseArgs は name のサブコマンドの引数を読む。長い名前は、ほかと紛れない所まで縮めてよい。-- の後ろは全部、位置の引数にする。help なら
// -h が付いていた。
func parseArgs(name string, args []string) (a arguments, unknown []string, help bool, err error) {
	c := commands[name]
	a = arguments{}
	fail := func(format string, args ...any) (arguments, []string, bool, error) {
		return nil, nil, false, usageError{name, fmt.Sprintf(format, args...)}
	}
	optionsEnded := false
	for i := 0; i < len(args); i++ {
		if args[i] == "--" && !optionsEnded {
			optionsEnded = true
			continue
		}
		arg, value, hasValue := strings.Cut(args[i], "=")
		if optionsEnded || !isOption(args[i]) {
			arg, value, hasValue = "file", args[i], true
		}
		if arg == "-h" || len(arg) > 2 && strings.HasPrefix("--help", arg) {
			return nil, nil, true, nil
		}
		k := slices.IndexFunc(c.options, func(o option) bool {
			return o.name == arg || len(arg) > 2 && arg != "file" && strings.HasPrefix(o.name, arg)
		})
		if k < 0 || arg == "file" && a["file"] != "" {
			unknown = append(unknown, args[i])
			continue
		}
		o := c.options[k]
		if !hasValue {
			if i++; i == len(args) || isOption(args[i]) {
				return fail("argument %s: expected one argument", o.name)
			}
			value = args[i]
		}
		if o.choices != nil && !slices.Contains(o.choices, value) {
			return fail("argument %s: invalid choice: %s (choose from '%s')", o.name, quote(value), strings.Join(o.choices, "', '"))
		}
		a[o.name] = value
	}
	var missing []string
	for _, o := range c.options {
		if _, ok := a[o.name]; o.required && !ok {
			missing = append(missing, o.name)
		}
	}
	if len(missing) > 0 {
		return fail("the following arguments are required: %s", strings.Join(missing, ", "))
	}
	return a, unknown, false, nil
}

func run(args []string, stdout, stderr io.Writer) error {
	var unknown []string
	for len(args) > 0 && strings.HasPrefix(args[0], "-") {
		if args[0] == "-h" || args[0] == "--help" {
			_, err := io.WriteString(stdout, help)
			return err
		}
		unknown = append(unknown, args[0])
		args = args[1:]
	}
	if len(args) == 0 {
		return usageError{message: "the following arguments are required: cmd"}
	}
	c, ok := commands[args[0]]
	if !ok {
		return usageError{message: fmt.Sprintf("argument cmd: invalid choice: %s (choose from 'build', 'check', 'decode', 'digest', 'import')", quote(args[0]))}
	}
	a, more, wantsHelp, err := parseArgs(args[0], args[1:])
	if err != nil {
		return err
	}
	if wantsHelp {
		_, err := io.WriteString(stdout, c.help())
		return err
	}
	if unknown = append(unknown, more...); len(unknown) > 0 {
		return usageError{message: "unrecognized arguments: " + strings.Join(unknown, " ")}
	}
	return c.run(a, stdout, stderr)
}

func main() {
	os.Exit(exitCode(run(os.Args[1:], os.Stdout, os.Stderr), os.Stderr))
}

// exitCode は、誤りを stderr に出して終了コードにする。
func exitCode(err error, stderr io.Writer) int {
	var wrongUse usageError
	switch {
	case err == nil:
		return 0
	case errors.As(err, &wrongUse):
		_, _ = fmt.Fprintln(stderr, err)
		return 2
	default:
		_, _ = fmt.Fprintf(stderr, "%s: %v\n", program, err)
		return 1
	}
}
