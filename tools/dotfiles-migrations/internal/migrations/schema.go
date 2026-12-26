package migrations

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"sort"
	"strconv"
	"strings"
	"time"
)

// SupportedOS は migrations frontmatter の os フィールドで許可する値の一覧。
var SupportedOS = []string{"linux", "wsl", "macos", "windows"}

// SupportedPhases は phase フィールドで許可する値の一覧。
var SupportedPhases = []string{"pre-apply", "post-apply"}

// SupportedModes は mode フィールドで許可する値の一覧。
var SupportedModes = []string{"auto", "confirm", "manual"}

var (
	idPattern     = regexp.MustCompile(`^([0-9]{8})-([a-z0-9]+(?:-[a-z0-9]+)*)$`)
	semverPattern = regexp.MustCompile(`^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$`)
)

// SemVer は MAJOR.MINOR.PATCH の 3 要素を表す。
type SemVer struct {
	Major int
	Minor int
	Patch int
}

// ParseSemVer は厳密な SemVer 文字列 (先頭ゼロ不可・v 接頭辞不可) を解析する。
func ParseSemVer(s string) (SemVer, error) {
	m := semverPattern.FindStringSubmatch(s)
	if m == nil {
		return SemVer{}, fmt.Errorf("SemVer (MAJOR.MINOR.PATCH) ではありません: %q", s)
	}
	maj, err := strconv.Atoi(m[1])
	if err != nil {
		return SemVer{}, fmt.Errorf("major が不正です: %w", err)
	}
	min, err := strconv.Atoi(m[2])
	if err != nil {
		return SemVer{}, fmt.Errorf("minor が不正です: %w", err)
	}
	pat, err := strconv.Atoi(m[3])
	if err != nil {
		return SemVer{}, fmt.Errorf("patch が不正です: %w", err)
	}
	return SemVer{Major: maj, Minor: min, Patch: pat}, nil
}

// CompareSemVer は a と b を比較し、a < b なら -1、a == b なら 0、a > b なら 1 を返す。
func CompareSemVer(a, b SemVer) int {
	if a.Major != b.Major {
		if a.Major < b.Major {
			return -1
		}
		return 1
	}
	if a.Minor != b.Minor {
		if a.Minor < b.Minor {
			return -1
		}
		return 1
	}
	if a.Patch != b.Patch {
		if a.Patch < b.Patch {
			return -1
		}
		return 1
	}
	return 0
}

// ValidID は migration ID (<YYYYMMDD>-<slug>) の形式と暦日の妥当性を検証する。
func ValidID(id string) error {
	m := idPattern.FindStringSubmatch(id)
	if m == nil {
		return fmt.Errorf("ID は <YYYYMMDD>-<slug> (小文字英数字とハイフン) の形式にしてください: %q", id)
	}
	if _, err := time.Parse("20060102", m[1]); err != nil {
		return fmt.Errorf("ID の日付部分が暦日として不正です: %q", m[1])
	}
	return nil
}

// dotfiles-ref.LINT.IfChange(migration-frontmatter)
// Migration は migrations/<YYYYMMDD>-<slug>.md の 1 件を表す。
type Migration struct {
	ID           string   `json:"id"`
	Path         string   `json:"path"`
	Title        string   `json:"title"`
	OS           []string `json:"os"`
	Phase        string   `json:"phase"`
	Mode         string   `json:"mode"`
	Blocking     bool     `json:"blocking"`
	IntroducedIn string   `json:"introduced_in,omitempty"`
	Condition    string   `json:"condition,omitempty"`
	Body         string   `json:"body"`
}

// dotfiles-ref.LINT.ThenChange(migrations/README.md:migration-frontmatter)

// ParseMigrationFile は 1 ファイルの migration Markdown を厳格検証して構造体へ変換する。
func ParseMigrationFile(relPath string, data []byte) (*Migration, error) {
	base := filepath.Base(relPath)
	if !strings.HasSuffix(base, ".md") {
		return nil, fmt.Errorf("%s: .md ファイルではありません", relPath)
	}
	stem := strings.TrimSuffix(base, ".md")
	if err := ValidID(stem); err != nil {
		return nil, fmt.Errorf("%s: ファイル名が不正です: %w", relPath, err)
	}

	normalized := strings.ReplaceAll(string(data), "\r\n", "\n")
	lines := strings.Split(normalized, "\n")
	if len(lines) == 0 || lines[0] != "---" {
		return nil, fmt.Errorf("%s: 先頭行に YAML frontmatter の開始行 '---' がありません", relPath)
	}

	closeIdx := -1
	for i := 1; i < len(lines); i++ {
		if lines[i] == "---" {
			closeIdx = i
			break
		}
	}
	if closeIdx == -1 {
		return nil, fmt.Errorf("%s: YAML frontmatter の終了行 '---' がありません", relPath)
	}

	fmLines := lines[1:closeIdx]
	body := strings.TrimSpace(strings.Join(lines[closeIdx+1:], "\n"))
	if body == "" {
		return nil, fmt.Errorf("%s: Markdown 本文が空です", relPath)
	}

	fields, err := parseFrontmatter(fmLines)
	if err != nil {
		return nil, fmt.Errorf("%s: %w", relPath, err)
	}

	mig := &Migration{
		Path: filepath.ToSlash(relPath),
		Body: body,
	}

	var (
		hasID    bool
		hasTitle bool
		hasOS    bool
		hasPhase bool
		hasMode  bool
	)

	for k, v := range fields {
		switch k {
		case "id":
			s, err := v.asString()
			if err != nil {
				return nil, fmt.Errorf("%s: id: %w", relPath, err)
			}
			mig.ID = s
			hasID = true
		case "title":
			s, err := v.asString()
			if err != nil {
				return nil, fmt.Errorf("%s: title: %w", relPath, err)
			}
			mig.Title = s
			hasTitle = true
		case "os":
			arr, err := v.asStringSlice()
			if err != nil {
				return nil, fmt.Errorf("%s: os: %w", relPath, err)
			}
			mig.OS = arr
			hasOS = true
		case "phase":
			s, err := v.asString()
			if err != nil {
				return nil, fmt.Errorf("%s: phase: %w", relPath, err)
			}
			mig.Phase = s
			hasPhase = true
		case "mode":
			s, err := v.asString()
			if err != nil {
				return nil, fmt.Errorf("%s: mode: %w", relPath, err)
			}
			mig.Mode = s
			hasMode = true
		case "blocking":
			b, err := v.asBool()
			if err != nil {
				return nil, fmt.Errorf("%s: blocking: %w", relPath, err)
			}
			mig.Blocking = b
		case "introduced_in":
			s, err := v.asString()
			if err != nil {
				return nil, fmt.Errorf("%s: introduced_in: %w", relPath, err)
			}
			mig.IntroducedIn = s
		case "condition":
			s, err := v.asString()
			if err != nil {
				return nil, fmt.Errorf("%s: condition: %w", relPath, err)
			}
			mig.Condition = s
		default:
			return nil, fmt.Errorf("%s: 未知の frontmatter キーです: %q", relPath, k)
		}
	}

	if !hasID || mig.ID == "" {
		return nil, fmt.Errorf("%s: 必須項目 id がありません", relPath)
	}
	if mig.ID != stem {
		return nil, fmt.Errorf("%s: id (%q) がファイル名 stem (%q) と一致しません", relPath, mig.ID, stem)
	}
	if !hasTitle || strings.TrimSpace(mig.Title) == "" {
		return nil, fmt.Errorf("%s: 必須項目 title がありません", relPath)
	}
	if strings.Contains(mig.Title, "\n") {
		return nil, fmt.Errorf("%s: title は 1 行で書いてください", relPath)
	}
	if !hasOS || len(mig.OS) == 0 {
		return nil, fmt.Errorf("%s: 必須項目 os は 1 件以上の配列にしてください", relPath)
	}
	seenOS := make(map[string]bool, len(mig.OS))
	for _, o := range mig.OS {
		if !slices.Contains(SupportedOS, o) {
			return nil, fmt.Errorf("%s: os に不正な値があります: %q (許可: %s)", relPath, o, strings.Join(SupportedOS, ", "))
		}
		if seenOS[o] {
			return nil, fmt.Errorf("%s: os に重複があります: %q", relPath, o)
		}
		seenOS[o] = true
	}
	if !hasPhase || !slices.Contains(SupportedPhases, mig.Phase) {
		return nil, fmt.Errorf("%s: phase が不正です: %q (許可: %s)", relPath, mig.Phase, strings.Join(SupportedPhases, ", "))
	}
	if !hasMode || !slices.Contains(SupportedModes, mig.Mode) {
		return nil, fmt.Errorf("%s: mode が不正です: %q (許可: %s)", relPath, mig.Mode, strings.Join(SupportedModes, ", "))
	}
	if mig.Blocking && (mig.Phase != "pre-apply" || mig.Mode != "manual") {
		return nil, fmt.Errorf("%s: blocking: true は phase: pre-apply かつ mode: manual のときだけ設定できます", relPath)
	}
	if mig.IntroducedIn != "" {
		if _, err := ParseSemVer(mig.IntroducedIn); err != nil {
			return nil, fmt.Errorf("%s: introduced_in: %w", relPath, err)
		}
	}

	return mig, nil
}

// LoadAll は <repo>/migrations/ 配下の全 migration を読み込み検証する。
// migrations/ が存在しない・0 件の場合もエラーなしで空スライスを返す。
func LoadAll(repoDir string) ([]Migration, []error) {
	dir := filepath.Join(repoDir, "migrations")
	entries, err := os.ReadDir(dir)
	if err != nil {
		if errors.Is(err, os.ErrNotExist) {
			return nil, nil
		}
		return nil, []error{fmt.Errorf("migrations/ を読めません: %w", err)}
	}

	var (
		out  []Migration
		errs []error
		seen = make(map[string]string)
	)
	for _, ent := range entries {
		name := ent.Name()
		rel := filepath.ToSlash(filepath.Join("migrations", name))
		if ent.IsDir() {
			errs = append(errs, fmt.Errorf("%s: migrations/ 直下にサブディレクトリは置けません", rel))
			continue
		}
		if name == "README.md" {
			continue
		}
		data, err := os.ReadFile(filepath.Join(dir, name))
		if err != nil {
			errs = append(errs, fmt.Errorf("%s: 読めません: %w", rel, err))
			continue
		}
		mig, err := ParseMigrationFile(rel, data)
		if err != nil {
			errs = append(errs, err)
			continue
		}
		if prev, ok := seen[mig.ID]; ok {
			errs = append(errs, fmt.Errorf("%s: id %q が %s と重複しています", rel, mig.ID, prev))
			continue
		}
		seen[mig.ID] = rel
		out = append(out, *mig)
	}

	sort.Slice(out, func(i, j int) bool {
		return out[i].ID < out[j].ID
	})
	return out, errs
}

// fmValue は制限付き YAML frontmatter の値 (スカラーまたは文字列配列) を保持する。
type fmValue struct {
	isList bool
	scalar string
	quoted bool
	list   []string
}

func (v fmValue) asString() (string, error) {
	if v.isList {
		return "", errors.New("配列ではなく文字列で書いてください")
	}
	return v.scalar, nil
}

func (v fmValue) asBool() (bool, error) {
	if v.isList || v.quoted {
		return false, errors.New("真偽値 (true / false) で書いてください")
	}
	switch v.scalar {
	case "true":
		return true, nil
	case "false":
		return false, nil
	default:
		return false, fmt.Errorf("真偽値 (true / false) ではありません: %q", v.scalar)
	}
}

func (v fmValue) asStringSlice() ([]string, error) {
	if !v.isList {
		return nil, errors.New("配列 ([linux, wsl] またはブロック記法) で書いてください")
	}
	return v.list, nil
}

func parseFrontmatter(lines []string) (map[string]fmValue, error) {
	out := make(map[string]fmValue)
	for i := 0; i < len(lines); i++ {
		line := lines[i]
		trimmed := strings.TrimSpace(line)
		if trimmed == "" || strings.HasPrefix(trimmed, "#") {
			continue
		}
		if strings.HasPrefix(line, " ") || strings.HasPrefix(line, "\t") {
			return nil, fmt.Errorf("frontmatter 行 %d: 予期しないインデントです: %q", i+2, line)
		}
		colon := strings.IndexByte(line, ':')
		if colon <= 0 {
			return nil, fmt.Errorf("frontmatter 行 %d: key: value 形式ではありません: %q", i+2, line)
		}
		key := strings.TrimSpace(line[:colon])
		if key == "" {
			return nil, fmt.Errorf("frontmatter 行 %d: キーが空です", i+2)
		}
		if _, exists := out[key]; exists {
			return nil, fmt.Errorf("frontmatter 行 %d: キー %q が重複しています", i+2, key)
		}
		rest := strings.TrimSpace(line[colon+1:])

		if rest == "" {
			// ブロック配列を期待する
			var items []string
			j := i + 1
			for j < len(lines) {
				sub := lines[j]
				subTrim := strings.TrimSpace(sub)
				if subTrim == "" || strings.HasPrefix(subTrim, "#") {
					j++
					continue
				}
				if !strings.HasPrefix(sub, " ") && !strings.HasPrefix(sub, "\t") {
					break
				}
				if !strings.HasPrefix(subTrim, "- ") && subTrim != "-" {
					return nil, fmt.Errorf("frontmatter 行 %d: 配列要素 '- <値>' が必要です: %q", j+2, sub)
				}
				rawItem := strings.TrimSpace(strings.TrimPrefix(subTrim, "-"))
				item, _, err := parseYAMLScalar(rawItem)
				if err != nil {
					return nil, fmt.Errorf("frontmatter 行 %d: %w", j+2, err)
				}
				items = append(items, item)
				j++
			}
			if len(items) == 0 {
				return nil, fmt.Errorf("frontmatter 行 %d: キー %q の値が空です", i+2, key)
			}
			out[key] = fmValue{isList: true, list: items}
			i = j - 1
			continue
		}

		if strings.HasPrefix(rest, "[") {
			items, err := parseInlineList(rest)
			if err != nil {
				return nil, fmt.Errorf("frontmatter 行 %d: %w", i+2, err)
			}
			out[key] = fmValue{isList: true, list: items}
			continue
		}

		val, quoted, err := parseYAMLScalar(rest)
		if err != nil {
			return nil, fmt.Errorf("frontmatter 行 %d: %w", i+2, err)
		}
		out[key] = fmValue{scalar: val, quoted: quoted}
	}
	return out, nil
}

func parseInlineList(raw string) ([]string, error) {
	cleaned := stripUnquotedComment(raw)
	cleaned = strings.TrimSpace(cleaned)
	if !strings.HasPrefix(cleaned, "[") || !strings.HasSuffix(cleaned, "]") {
		return nil, fmt.Errorf("インライン配列が閉じていません: %q", raw)
	}
	inner := strings.TrimSpace(cleaned[1 : len(cleaned)-1])
	if inner == "" {
		return []string{}, nil
	}
	parts, err := splitCSVRespectingQuotes(inner)
	if err != nil {
		return nil, err
	}
	out := make([]string, 0, len(parts))
	for _, p := range parts {
		s, _, err := parseYAMLScalar(strings.TrimSpace(p))
		if err != nil {
			return nil, err
		}
		out = append(out, s)
	}
	return out, nil
}

func splitCSVRespectingQuotes(s string) ([]string, error) {
	var (
		parts []string
		cur   strings.Builder
		quote byte
		esc   bool
	)
	for i := 0; i < len(s); i++ {
		c := s[i]
		if quote != 0 {
			cur.WriteByte(c)
			if quote == '"' {
				if esc {
					esc = false
				} else if c == '\\' {
					esc = true
				} else if c == '"' {
					quote = 0
				}
			} else if c == '\'' {
				quote = 0
			}
			continue
		}
		switch c {
		case '"', '\'':
			quote = c
			cur.WriteByte(c)
		case ',':
			parts = append(parts, cur.String())
			cur.Reset()
		default:
			cur.WriteByte(c)
		}
	}
	if quote != 0 {
		return nil, errors.New("配列内の引用符が閉じていません")
	}
	parts = append(parts, cur.String())
	return parts, nil
}

func parseYAMLScalar(raw string) (string, bool, error) {
	s := strings.TrimSpace(raw)
	if s == "" {
		return "", false, errors.New("値が空です")
	}
	if strings.HasPrefix(s, `"`) {
		end := findClosingDoubleQuote(s)
		if end < 0 {
			return "", true, fmt.Errorf("二重引用符が閉じていません: %q", raw)
		}
		tail := strings.TrimSpace(s[end+1:])
		if tail != "" && !strings.HasPrefix(tail, "#") {
			return "", true, fmt.Errorf("閉じ引用符の後ろに不正な文字があります: %q", tail)
		}
		unquoted, err := strconv.Unquote(s[:end+1])
		if err != nil {
			return "", true, fmt.Errorf("二重引用符の文字列が不正です: %w", err)
		}
		return unquoted, true, nil
	}
	if strings.HasPrefix(s, `'`) {
		var b strings.Builder
		closed := false
		tailIdx := -1
		for i := 1; i < len(s); i++ {
			if s[i] == '\'' {
				if i+1 < len(s) && s[i+1] == '\'' {
					b.WriteByte('\'')
					i++
					continue
				}
				closed = true
				tailIdx = i + 1
				break
			}
			b.WriteByte(s[i])
		}
		if !closed {
			return "", true, fmt.Errorf("単一引用符が閉じていません: %q", raw)
		}
		tail := strings.TrimSpace(s[tailIdx:])
		if tail != "" && !strings.HasPrefix(tail, "#") {
			return "", true, fmt.Errorf("閉じ引用符の後ろに不正な文字があります: %q", tail)
		}
		return b.String(), true, nil
	}
	if s == "|" || s == ">" || s == "|-" || s == ">-" {
		return "", false, fmt.Errorf("複数行ブロックスカラーは非対応です: %q", s)
	}
	return strings.TrimSpace(stripUnquotedComment(s)), false, nil
}

func findClosingDoubleQuote(s string) int {
	esc := false
	for i := 1; i < len(s); i++ {
		if esc {
			esc = false
			continue
		}
		if s[i] == '\\' {
			esc = true
			continue
		}
		if s[i] == '"' {
			return i
		}
	}
	return -1
}

func stripUnquotedComment(s string) string {
	var (
		quote byte
		esc   bool
	)
	for i := 0; i < len(s); i++ {
		c := s[i]
		if quote != 0 {
			if quote == '"' {
				if esc {
					esc = false
				} else if c == '\\' {
					esc = true
				} else if c == '"' {
					quote = 0
				}
			} else if c == '\'' {
				quote = 0
			}
			continue
		}
		if c == '"' || c == '\'' {
			quote = c
			continue
		}
		if c == '#' && (i == 0 || s[i-1] == ' ' || s[i-1] == '\t') {
			return strings.TrimRight(s[:i], " \t")
		}
	}
	return s
}
