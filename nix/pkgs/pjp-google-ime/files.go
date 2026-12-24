package main

import (
	"errors"
	"fmt"
	"io/fs"
	"maps"
	"os"
	"slices"
	"strings"
	"unicode/utf8"
)

// joinPath は dir の下の name。. と重なった / は詰め、.. は残す (symlink の先で行き先が変わるため)。
func joinPath(dir, name string) string {
	var parts []string
	for part := range strings.SplitSeq(dir, "/") {
		if part != "" && part != "." {
			parts = append(parts, part)
		}
	}
	joined := strings.Join(append(parts, name), "/")
	if strings.HasPrefix(dir, "/") {
		return "/" + joined
	}
	return joined
}

func isFile(path string) bool {
	info, err := os.Stat(path)
	return err == nil && info.Mode().IsRegular()
}

// cannotRead は、OS の誤りから、パスを除いたわけだけを取り出す。
func cannotRead(path string, err error) error {
	var pathErr *fs.PathError
	if errors.As(err, &pathErr) {
		err = pathErr.Err
	}
	return fmt.Errorf("%s を読めない (%w)", path, err)
}

// readText は UTF-8 で読み、改行を LF にそろえる (単独の CR も)。
func readText(path string) (string, error) {
	raw, err := os.ReadFile(path)
	if err != nil {
		return "", cannotRead(path, err)
	}
	if !utf8.Valid(raw) {
		return "", fmt.Errorf("%s が UTF-8 ではない", path)
	}
	return strings.NewReplacer("\r\n", "\n", "\r", "\n").Replace(string(raw)), nil
}

// readDB は typ のバイナリを読む。name は誤りの文に出す名前。
func readDB(typ *messageType, path string) (*message, error) {
	raw, err := os.ReadFile(path)
	if err != nil {
		return nil, cannotRead(path, err)
	}
	return decodeDB(typ, raw, path)
}

func decodeDB(typ *messageType, raw []byte, name string) (*message, error) {
	m, err := unmarshal(typ, raw)
	if err != nil {
		return nil, fmt.Errorf("%s を読めない (壊れているか、Google 日本語入力のファイルではない)", name)
	}
	return m, nil
}

// readConfigDir は設定のテキストを読む。
func readConfigDir(dir string) (configTexts, error) {
	path := joinPath(dir, txtpbFile)
	if !isFile(path) {
		return configTexts{}, fmt.Errorf("%s が無い", path)
	}
	var t configTexts
	for _, table := range []struct {
		file string
		text **string
	}{{keymapFile, &t.keymap}, {romajiFile, &t.romaji}} {
		if p := joinPath(dir, table.file); isFile(p) {
			s, err := readText(p)
			if err != nil {
				return configTexts{}, err
			}
			*table.text = &s
		}
	}
	var err error
	t.txtpb, err = readText(path)
	return t, err
}

// tsvNames は dir の *.tsv の名前 (.tsv を除く) を、名前の順に並べる。dir が無ければ空。
func tsvNames(dir string) ([]string, error) {
	entries, err := os.ReadDir(dir)
	if errors.Is(err, fs.ErrNotExist) {
		return nil, nil
	}
	if err != nil {
		return nil, cannotRead(dir, err)
	}
	var names []string
	for _, e := range entries {
		name, ok := strings.CutSuffix(e.Name(), ".tsv")
		if !ok || !isFile(joinPath(dir, e.Name())) {
			continue
		}
		if !utf8.ValidString(name) {
			return nil, fmt.Errorf("%s に、名前が UTF-8 でないファイルがある", dir)
		}
		names = append(names, name)
	}
	return names, nil
}

// readDictionaryDir は、dir の *.tsv を {辞書の名前: 中身} にする。
func readDictionaryDir(dir string) (map[string]string, error) {
	names, err := tsvNames(dir)
	if err != nil {
		return nil, err
	}
	files := map[string]string{}
	for _, name := range names {
		if files[name], err = readText(joinPath(dir, name+".tsv")); err != nil {
			return nil, err
		}
	}
	return files, nil
}

// change はテキストのファイル 1 つの書き換え。text が nil なら消す。
type change struct {
	path string
	text *string
}

// changes は、書き換えるものだけを集める。今の中身を全部読んでから書くので、途中の誤りで半端に書き換えない。
type changes []change

func (c *changes) put(path string, text *string) error {
	if isFile(path) {
		if text != nil {
			now, err := readText(path)
			if err != nil || now == *text {
				return err
			}
		}
	} else if text == nil {
		return nil
	}
	*c = append(*c, change{path, text})
	return nil
}

// putConfig は設定のテキストを書き換える。無い表のファイルは消す。
func (c *changes) putConfig(dir string, t configTexts) error {
	if err := c.put(joinPath(dir, txtpbFile), &t.txtpb); err != nil {
		return err
	}
	if err := c.put(joinPath(dir, keymapFile), t.keymap); err != nil {
		return err
	}
	return c.put(joinPath(dir, romajiFile), t.romaji)
}

// putDictionaries は辞書の TSV を書き換える。無くなった辞書の TSV は消す。
func (c *changes) putDictionaries(dir string, files map[string]string) error {
	for _, name := range slices.Sorted(maps.Keys(files)) {
		text := files[name]
		if err := c.put(joinPath(dir, name+".tsv"), &text); err != nil {
			return err
		}
	}
	names, err := tsvNames(dir)
	if err != nil {
		return err
	}
	for _, name := range names {
		if _, kept := files[name]; !kept {
			if err := c.put(joinPath(dir, name+".tsv"), nil); err != nil {
				return err
			}
		}
	}
	return nil
}

// write は書き換えて、書いた・消したファイルの行を返す。
func (c *changes) write() ([]string, error) {
	var lines []string
	for _, ch := range *c {
		if ch.text == nil {
			if err := os.Remove(ch.path); err != nil {
				return lines, err
			}
			lines = append(lines, "消した: "+ch.path)
			continue
		}
		if err := writeFile(ch.path, []byte(*ch.text)); err != nil {
			return lines, err
		}
		lines = append(lines, "書いた: "+ch.path)
	}
	return lines, nil
}

// writeFile は、置き場のディレクトリを作ってから書く。
func writeFile(path string, data []byte) error {
	if i := strings.LastIndex(path, "/"); i > 0 {
		if err := os.MkdirAll(path[:i], 0o777); err != nil {
			return err
		}
	}
	return os.WriteFile(path, data, 0o666)
}
