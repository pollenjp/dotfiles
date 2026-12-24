// <name>.LINT.IfChange / <name>.LINT.ThenChange の印を確かめる。純 Go (標準ライブラリのみ) と git だけで動く。
//
//	go -C <skills>/<skill>/scripts tool check_ifchange [--name <name>] [--list]
//	    印の書き方を確かめる。見るのは作業ツリーの、git が追うファイルと、追っていない新しいファイル (.gitignore で外したものは
//	    除く)。--list は印の塊を並べる
//	go -C <skills>/<skill>/scripts tool check_ifchange --base <rev> [--name <name>]
//	    それに加えて、<rev> と HEAD の分かれ目 (merge-base) と HEAD を比べ、印の塊の中を変えたのに ThenChange の相手の塊を
//	    変えていないものを探す。CI が PR で流す (<rev> は PR の base。例: origin/main)
//
// repo の中のどこで流してもよい (repo の root から見る)。印の形 (行の頭のコメントに印だけを書く。md・html は <!-- … -->):
//
//		// <name>.LINT.IfChange(<塊の名前>)
//		… ほかの所と揃えて変える行 …
//		// <name>.LINT.ThenChange(<repo の root からのパス>:<塊の名前>, …)
//
//	  - <name> は下の Name で決める (空なら、この script を置いた skill のディレクトリの名前)。検査は <name> の付いた印だけを数え、
//	    ほかの名前の印・頭の名前の無い LINT.IfChange は見ない。決まりを説明する文書や例では <name> を置き字のまま書く (本当の名前を
//	    書くと印として数え、印の形でなければ落とす)
//	  - 塊には必ず名前を付け、1 つのファイルの中で重ねない。塊は入れ子にしない。組の塊は互いを ThenChange で指し、自分は指さない
//	  - 塊の中 (IfChange と ThenChange の間の行) を変えたら、ThenChange の相手の塊 (印の行も含む) も同じ PR で変える。片方だけで
//	    よいわけがあれば、commit の message の行の頭に NO_IFTTT=<わけ> を書く (片方だけの変更の検査を飛ばし、飛ばしたものとわけを出す)
//	  - 比べるのは塊の中身の字。印の行だけの変更 (印を足す・相手を足す・名前を直す・印の行を動かして塊を広げる狭める)・塊をファイルの
//	    中で動かしただけ、は中を変えたと数えない。相手の塊を消したなら、相手は変えたものと数える
//
// 終了コード: 0 = 通る、1 = 直すところがある、2 = 使い方の誤り・git やファイルを読めない
package main

import (
	"bytes"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	pathpkg "path"
	"path/filepath"
	"regexp"
	"runtime"
	"slices"
	"sort"
	"strings"
)

// Name は印の頭の名前。空なら、この script を置いた skill のディレクトリ (<skills>/<skill>/scripts/ の <skill>) の名前を使う。
// repo の中で 1 か所だけ、ここで決める。
const Name = "dotfiles-ref"

// CommentStyles は印を書いてよい行の頭のコメント (始まり, 終わり)。その repo の言語に合わせて足し引きする。
// 終わりのあるものは同じ行で閉じる。
var CommentStyles = [][2]string{
	{"<!--", "-->"},
	{"/*", "*/"},
	{"//", ""},
	{"--", ""},
	{"#", ""},
	{";", ""},
}

var (
	nameRe    = regexp.MustCompile(`^[A-Za-z0-9_][A-Za-z0-9_.-]*$`)
	blockRe   = regexp.MustCompile(`^[^\s(),:]+$`)
	noIftttRe = regexp.MustCompile(`(?m)^NO_IFTTT=(\S.*)$`)
)

// gitRepoEnv は repo を決める git の環境変数 (-C より先に効くので、外から渡ってきても使わない)。
var gitRepoEnv = map[string]bool{
	"GIT_DIR":                          true,
	"GIT_WORK_TREE":                    true,
	"GIT_INDEX_FILE":                   true,
	"GIT_COMMON_DIR":                   true,
	"GIT_OBJECT_DIRECTORY":             true,
	"GIT_ALTERNATE_OBJECT_DIRECTORIES": true,
	"GIT_NAMESPACE":                    true,
	"GIT_PREFIX":                       true,
}

type usageError struct {
	msg string
}

func (e *usageError) Error() string { return e.msg }

type markerError struct {
	msg string
}

func (e *markerError) Error() string { return e.msg }

type targetRef struct {
	path  string
	block string
}

type markerBlock struct {
	path    string
	name    string
	start   int // IfChange の行 (1 から)
	end     int // ThenChange の行
	targets []targetRef
	lines   []string
}

func (b *markerBlock) body() []string {
	return b.lines[b.start : b.end-1]
}

func (b *markerBlock) whole() []string {
	return b.lines[b.start-1 : b.end]
}

func cleanGitEnv() []string {
	var env []string
	for _, kv := range os.Environ() {
		k, _, ok := strings.Cut(kv, "=")
		if ok && gitRepoEnv[k] {
			continue
		}
		env = append(env, kv)
	}
	env = append(env, "GIT_OPTIONAL_LOCKS=0", "GIT_LITERAL_PATHSPECS=1")
	return env
}

func runGit(root string, args []string, okCodes []int) ([]byte, bool, error) {
	if _, err := exec.LookPath("git"); err != nil {
		return nil, false, &usageError{msg: "git が見つかりません"}
	}
	fullArgs := append([]string{"-c", "color.ui=never", "-c", "core.quotePath=false", "-C", root}, args...)
	cmd := exec.Command("git", fullArgs...)
	cmd.Env = cleanGitEnv()
	var stdout, stderr bytes.Buffer
	cmd.Stdout = &stdout
	cmd.Stderr = &stderr
	err := cmd.Run()
	code := 0
	if err != nil {
		var ee *exec.ExitError
		if errors.As(err, &ee) {
			code = ee.ExitCode()
		} else {
			return nil, false, &usageError{msg: fmt.Sprintf("git を起こせません: %v", err)}
		}
	}
	if !slices.Contains(okCodes, code) {
		return nil, false, nil
	}
	return stdout.Bytes(), true, nil
}

func gitString(root string, args ...string) (string, error) {
	out, ok, err := runGit(root, args, []int{0})
	if err != nil {
		return "", err
	}
	if !ok {
		return "", &usageError{msg: fmt.Sprintf("git %s が落ちました", strings.Join(args, " "))}
	}
	return strings.TrimSpace(strings.ToValidUTF8(string(out), "\uFFFD")), nil
}

func gitPaths(root string, okCodes []int, args ...string) ([]string, error) {
	out, ok, err := runGit(root, args, okCodes)
	if err != nil {
		return nil, err
	}
	if !ok {
		return nil, &usageError{msg: fmt.Sprintf("git %s が落ちました", strings.Join(args, " "))}
	}
	parts := bytes.Split(out, []byte{0})
	var paths []string
	for _, p := range parts {
		if len(p) > 0 {
			paths = append(paths, string(p))
		}
	}
	return paths, nil
}

func markedPaths(root, needle, rev string) ([]string, error) {
	args := []string{"grep", "-l", "-z", "-F", "--no-color", "-e", needle}
	if rev == "" {
		args = append(args, "--untracked")
		return gitPaths(root, []int{0, 1}, args...)
	}
	args = append(args, rev)
	raw, err := gitPaths(root, []int{0, 1}, args...)
	if err != nil {
		return nil, err
	}
	prefix := rev + ":"
	var paths []string
	for _, p := range raw {
		if strings.HasPrefix(p, prefix) {
			paths = append(paths, strings.TrimPrefix(p, prefix))
		}
	}
	return paths, nil
}

func decodeLines(data []byte) ([]string, bool) {
	checkLen := len(data)
	if checkLen > 8000 {
		checkLen = 8000
	}
	if bytes.IndexByte(data[:checkLen], 0) >= 0 {
		return nil, false
	}
	text := strings.ToValidUTF8(string(data), "\uFFFD")
	text = strings.TrimPrefix(text, "\uFEFF") // BOM 付きのファイルの 1 行目も印として読む
	lines := strings.Split(text, "\n")
	for i, line := range lines {
		lines[i] = strings.TrimSuffix(line, "\r")
	}
	return lines, true
}

func stylesText() string {
	parts := make([]string, len(CommentStyles))
	for i, style := range CommentStyles {
		if style[1] != "" {
			parts[i] = style[0] + " … " + style[1]
		} else {
			parts[i] = style[0]
		}
	}
	return strings.Join(parts, "・")
}

func isIdentByte(c byte) bool {
	return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '_'
}

// hasMarkerNeedle は印の頭の名前に .LINT. が続く所を探す。
// ほかの名前の一部 (err.LINT.・x-name.LINT.・x.name.LINT.) は数えず、コメントの開きに続くもの (<!--name.LINT.・--name.LINT.) は数える。
func hasMarkerNeedle(line, name string) bool {
	target := name + ".LINT."
	offset := 0
	for {
		idx := strings.Index(line[offset:], target)
		if idx < 0 {
			return false
		}
		pos := offset + idx
		offset = pos + 1
		if pos >= 1 && isIdentByte(line[pos-1]) {
			continue
		}
		if pos >= 2 && (line[pos-1] == '.' || line[pos-1] == '-') && isIdentByte(line[pos-2]) {
			continue
		}
		return true
	}
}

func parseLine(line, name string) (string, string, bool, error) {
	if !hasMarkerNeedle(line, name) {
		return "", "", false, nil
	}
	text := strings.TrimSpace(line)
	markerRe := regexp.MustCompile(`^` + regexp.QuoteMeta(name) + `\.LINT\.(IfChange|ThenChange)\((.*)\)$`)
	for _, style := range CommentStyles {
		start, end := style[0], style[1]
		if !strings.HasPrefix(text, start) {
			continue
		}
		body := text[len(start):]
		if end != "" {
			body = strings.TrimRight(body, " \t\r\n")
			if !strings.HasSuffix(body, end) {
				return "", "", false, &markerError{msg: fmt.Sprintf("コメント %s … %s は印と同じ行で閉じます", start, end)}
			}
			body = body[:len(body)-len(end)]
		}
		m := markerRe.FindStringSubmatch(strings.TrimSpace(body))
		if m != nil {
			return m[1], m[2], true, nil
		}
		break
	}
	return "", "", false, &markerError{
		msg: fmt.Sprintf(
			"%s.LINT. は、行の頭のコメント (%s) に印だけを書きます (IfChange(<塊の名前>) か ThenChange(<パス>:<塊の名前>, …)。決まりを説明する文や例では、頭の名前を <name> の置き字で書く)",
			name, stylesText(),
		),
	}
}

func normalizeRelPath(p string) (string, bool) {
	if p == "" || strings.Contains(p, "\\") || strings.HasPrefix(p, "/") {
		return "", false
	}
	norm := pathpkg.Clean(p)
	if norm == "." || norm == ".." || strings.HasPrefix(norm, "../") {
		return "", false
	}
	return norm, true
}

func parseTargets(args string) ([]targetRef, []string) {
	rawItems := strings.Split(args, ",")
	items := make([]string, len(rawItems))
	anyNonEmpty := false
	for i, raw := range rawItems {
		items[i] = strings.TrimSpace(raw)
		if items[i] != "" {
			anyNonEmpty = true
		}
	}
	if !anyNonEmpty {
		return nil, []string{"ThenChange(<パス>:<塊の名前>, …) に相手を書きます"}
	}
	var targets []targetRef
	var errs []string
	for _, item := range items {
		idx := strings.LastIndex(item, ":")
		if idx <= 0 {
			errs = append(errs, fmt.Sprintf("ThenChange の相手 '%s' は <パス>:<塊の名前> の形で書きます (塊の名前は必ず付ける)", item))
			continue
		}
		p, blk := item[:idx], item[idx+1:]
		if !blockRe.MatchString(blk) {
			errs = append(errs, fmt.Sprintf("ThenChange の相手 '%s' は <パス>:<塊の名前> の形で書きます (塊の名前は必ず付ける)", item))
			continue
		}
		norm, ok := normalizeRelPath(p)
		if !ok {
			errs = append(errs, fmt.Sprintf("ThenChange の相手のパス '%s' は、repo の root からの相対パスを / で区切って書きます", p))
			continue
		}
		targets = append(targets, targetRef{path: norm, block: blk})
	}
	return targets, errs
}

func parseBlocks(path string, lines []string, name string) ([]*markerBlock, []string) {
	var blocks []*markerBlock
	var problems []string
	openName := ""
	hasOpenName := false
	openLine := 0
	isOpen := false
	seen := make(map[string]int)

	for idx, line := range lines {
		lineno := idx + 1
		kind, args, matched, err := parseLine(line, name)
		if err != nil {
			problems = append(problems, fmt.Sprintf("%s:%d: %v", path, lineno, err))
			continue
		}
		if !matched {
			continue
		}
		if kind == "IfChange" {
			if isOpen {
				problems = append(problems, fmt.Sprintf("%s:%d: 塊は入れ子にしません (%d 行目の IfChange を ThenChange で閉じていない)", path, lineno, openLine))
			}
			blk := strings.TrimSpace(args)
			isOpen = true
			openLine = lineno
			openName = ""
			hasOpenName = false
			if !blockRe.MatchString(blk) {
				problems = append(problems, fmt.Sprintf("%s:%d: IfChange(<塊の名前>) には名前を付けます (空白・括弧・, ・: を含まない)", path, lineno))
			} else if prev, dup := seen[blk]; dup {
				problems = append(problems, fmt.Sprintf("%s:%d: 塊の名前 %s は、同じファイルの %d 行目でも使っています", path, lineno, blk, prev))
			} else {
				seen[blk] = lineno
				openName = blk
				hasOpenName = true
			}
			continue
		}
		if !isOpen {
			problems = append(problems, fmt.Sprintf("%s:%d: ThenChange の前に、対になる IfChange(<塊の名前>) がありません", path, lineno))
			continue
		}
		isOpen = false
		targets, errs := parseTargets(args)
		for _, e := range errs {
			problems = append(problems, fmt.Sprintf("%s:%d: %s", path, lineno, e))
		}
		if !hasOpenName {
			continue
		}
		self := targetRef{path: path, block: openName}
		if slices.Contains(targets, self) {
			problems = append(problems, fmt.Sprintf("%s:%d: ThenChange の相手に、自分の塊 (%s:%s) を書きません", path, lineno, path, openName))
			var filtered []targetRef
			for _, t := range targets {
				if t != self {
					filtered = append(filtered, t)
				}
			}
			targets = filtered
		}
		blocks = append(blocks, &markerBlock{
			path:    path,
			name:    openName,
			start:   openLine,
			end:     lineno,
			targets: targets,
			lines:   lines,
		})
	}
	if isOpen {
		problems = append(problems, fmt.Sprintf("%s:%d: IfChange を ThenChange(…) で閉じていません", path, openLine))
	}
	return blocks, problems
}

func lintTree(root, name string) (map[string][]*markerBlock, []string, error) {
	trackedList, err := gitPaths(root, []int{0}, "ls-files", "-z", "--cached", "--others", "--exclude-standard")
	if err != nil {
		return nil, nil, err
	}
	files := make(map[string]bool, len(trackedList))
	for _, f := range trackedList {
		files[f] = true
	}

	candidates, err := markedPaths(root, name+".LINT.", "")
	if err != nil {
		return nil, nil, err
	}
	sort.Strings(candidates)

	blocksByPath := make(map[string][]*markerBlock)
	var problems []string
	for _, p := range candidates {
		full := filepath.Join(root, filepath.FromSlash(p))
		info, statErr := os.Stat(full)
		if statErr != nil || info.IsDir() {
			continue
		}
		raw, readErr := os.ReadFile(full)
		if readErr != nil {
			return nil, nil, &usageError{msg: fmt.Sprintf("%s を読めません: %v", p, readErr)}
		}
		lines, ok := decodeLines(raw)
		if !ok {
			continue
		}
		blocks, found := parseBlocks(p, lines, name)
		if len(blocks) > 0 || len(found) > 0 {
			blocksByPath[p] = blocks
		}
		problems = append(problems, found...)
	}

	var sortedPaths []string
	for p := range blocksByPath {
		sortedPaths = append(sortedPaths, p)
	}
	sort.Strings(sortedPaths)

	for _, p := range sortedPaths {
		for _, blk := range blocksByPath[p] {
			for _, tr := range blk.targets {
				var target *markerBlock
				for _, cand := range blocksByPath[tr.path] {
					if cand.name == tr.block {
						target = cand
						break
					}
				}
				fullTarget := filepath.Join(root, filepath.FromSlash(tr.path))
				info, statErr := os.Stat(fullTarget)
				if !files[tr.path] || statErr != nil || info.IsDir() {
					problems = append(problems, fmt.Sprintf("%s:%d: ThenChange の相手 %s がありません", p, blk.end, tr.path))
				} else if target == nil {
					problems = append(problems, fmt.Sprintf("%s:%d: ThenChange の相手 %s に IfChange(%s) がありません", p, blk.end, tr.path, tr.block))
				} else if !slices.Contains(target.targets, targetRef{path: p, block: blk.name}) {
					problems = append(problems, fmt.Sprintf("%s:%d: 相手 %s:%s の ThenChange に %s:%s がありません (組の塊は互いを指す)", p, blk.end, tr.path, tr.block, p, blk.name))
				}
			}
		}
	}
	return blocksByPath, problems, nil
}

type revSnapshot struct {
	root     string
	rev      string
	name     string
	marked   map[string]bool
	texts    map[string][]string
	hasText  map[string]bool
	blockMap map[string]map[string]*markerBlock
}

func newRevSnapshot(root, rev, name string) (*revSnapshot, error) {
	paths, err := markedPaths(root, name+".LINT.", rev)
	if err != nil {
		return nil, err
	}
	marked := make(map[string]bool, len(paths))
	for _, p := range paths {
		marked[p] = true
	}
	return &revSnapshot{
		root:     root,
		rev:      rev,
		name:     name,
		marked:   marked,
		texts:    make(map[string][]string),
		hasText:  make(map[string]bool),
		blockMap: make(map[string]map[string]*markerBlock),
	}, nil
}

func (r *revSnapshot) lines(path string) ([]string, bool, error) {
	if seen := r.hasText[path]; seen {
		lines := r.texts[path]
		return lines, lines != nil, nil
	}
	r.hasText[path] = true
	out, ok, err := runGit(r.root, []string{"cat-file", "blob", r.rev + ":" + path}, []int{0})
	if err != nil {
		return nil, false, err
	}
	if !ok {
		return nil, false, nil
	}
	lines, decOK := decodeLines(out)
	if !decOK {
		return nil, false, nil
	}
	r.texts[path] = lines
	return lines, true, nil
}

func (r *revSnapshot) blocks(path string) (map[string]*markerBlock, error) {
	if cached, ok := r.blockMap[path]; ok {
		return cached, nil
	}
	res := make(map[string]*markerBlock)
	if r.marked[path] {
		lines, ok, err := r.lines(path)
		if err != nil {
			return nil, err
		}
		if ok {
			found, _ := parseBlocks(path, lines, r.name)
			for _, b := range found {
				res[b.name] = b
			}
		}
	}
	r.blockMap[path] = res
	return res, nil
}

func containsLines(lines []string, hasLines bool, part []string, name string) bool {
	if !hasLines {
		return false
	}
	var rest []string
	for _, line := range lines {
		if !hasMarkerNeedle(line, name) {
			rest = append(rest, line)
		}
	}
	return strings.Contains("\n"+strings.Join(rest, "\n")+"\n", "\n"+strings.Join(part, "\n")+"\n")
}

type triggerEntry struct {
	key     targetRef
	line    string
	targets []targetRef
}

func diffCheck(root, name, baseRef string) ([]string, []string, string, int, error) {
	baseOut, ok, err := runGit(root, []string{"merge-base", baseRef, "HEAD"}, []int{0})
	if err != nil {
		return nil, nil, "", 0, err
	}
	if !ok {
		return nil, nil, "", 0, &usageError{msg: fmt.Sprintf("%s と HEAD の分かれ目 (merge-base) が見つかりません (CI なら fetch-depth: 0 で取る)", baseRef)}
	}
	base := strings.TrimSpace(string(baseOut))
	headSHA, err := gitString(root, "rev-parse", "HEAD")
	if err != nil {
		return nil, nil, "", 0, err
	}
	logText, err := gitString(root, "log", "--format=%B", base+".."+headSHA)
	if err != nil {
		return nil, nil, "", 0, err
	}
	var reasons []string
	for _, m := range noIftttRe.FindAllStringSubmatch(logText, -1) {
		reasons = append(reasons, m[1])
	}

	changedList, err := gitPaths(root, []int{0}, "diff", "--name-only", "-z", "--no-renames", base, headSHA)
	if err != nil {
		return nil, nil, "", 0, err
	}
	changedSet := make(map[string]bool, len(changedList))
	for _, p := range changedList {
		changedSet[p] = true
	}
	sort.Strings(changedList)

	head, err := newRevSnapshot(root, headSHA, name)
	if err != nil {
		return nil, nil, "", 0, err
	}
	old, err := newRevSnapshot(root, base, name)
	if err != nil {
		return nil, nil, "", 0, err
	}

	var triggers []triggerEntry
	for _, p := range changedList {
		now, err := head.blocks(p)
		if err != nil {
			return nil, nil, "", 0, err
		}
		before, err := old.blocks(p)
		if err != nil {
			return nil, nil, "", 0, err
		}
		nameSet := make(map[string]bool)
		for bn := range now {
			nameSet[bn] = true
		}
		for bn := range before {
			nameSet[bn] = true
		}
		var blockNames []string
		for bn := range nameSet {
			blockNames = append(blockNames, bn)
		}
		sort.Strings(blockNames)

		for _, bn := range blockNames {
			h := now[bn]
			b := before[bn]
			changedBody := false
			switch {
			case h != nil && b != nil:
				if !slices.Equal(h.body(), b.body()) {
					oldLines, oldOK, err := old.lines(p)
					if err != nil {
						return nil, nil, "", 0, err
					}
					headLines, headOK, err := head.lines(p)
					if err != nil {
						return nil, nil, "", 0, err
					}
					if !containsLines(oldLines, oldOK, h.body(), name) || !containsLines(headLines, headOK, b.body(), name) {
						changedBody = true
					}
				}
			case h != nil:
				if len(h.body()) > 0 {
					oldLines, oldOK, err := old.lines(p)
					if err != nil {
						return nil, nil, "", 0, err
					}
					changedBody = !containsLines(oldLines, oldOK, h.body(), name)
				}
			case b != nil:
				if len(b.body()) > 0 {
					headLines, headOK, err := head.lines(p)
					if err != nil {
						return nil, nil, "", 0, err
					}
					changedBody = !containsLines(headLines, headOK, b.body(), name)
				}
			}
			if !changedBody {
				continue
			}
			var lineLabel string
			targetMap := make(map[targetRef]bool)
			if h != nil {
				lineLabel = fmt.Sprintf("%d", h.start)
				for _, t := range h.targets {
					targetMap[t] = true
				}
			} else {
				lineLabel = fmt.Sprintf("%d (消した塊)", b.start)
			}
			if b != nil {
				for _, t := range b.targets {
					targetMap[t] = true
				}
			}
			var targetList []targetRef
			for t := range targetMap {
				targetList = append(targetList, t)
			}
			sort.Slice(targetList, func(i, j int) bool {
				if targetList[i].path != targetList[j].path {
					return targetList[i].path < targetList[j].path
				}
				return targetList[i].block < targetList[j].block
			})
			triggers = append(triggers, triggerEntry{
				key:     targetRef{path: p, block: bn},
				line:    lineLabel,
				targets: targetList,
			})
		}
	}

	sort.Slice(triggers, func(i, j int) bool {
		if triggers[i].key.path != triggers[j].key.path {
			return triggers[i].key.path < triggers[j].key.path
		}
		return triggers[i].key.block < triggers[j].key.block
	})

	touched := func(p, bn string) (bool, error) {
		nowBlocks, err := head.blocks(p)
		if err != nil {
			return false, err
		}
		now := nowBlocks[bn]
		if now == nil {
			return true, nil // 相手の塊が HEAD に無い (消した・名前を変えた)。指したままの印は lint が見る
		}
		if !changedSet[p] {
			return false, nil
		}
		beforeBlocks, err := old.blocks(p)
		if err != nil {
			return false, err
		}
		before := beforeBlocks[bn]
		return before == nil || !slices.Equal(now.whole(), before.whole()), nil
	}

	var problems []string
	for _, tr := range triggers {
		for _, target := range tr.targets {
			if target == tr.key {
				continue
			}
			isTouched, err := touched(target.path, target.block)
			if err != nil {
				return nil, nil, "", 0, err
			}
			if isTouched {
				continue
			}
			problems = append(problems, fmt.Sprintf(
				"%s:%s: IfChange(%s) の中を変えたのに、ThenChange の相手 %s の IfChange(%s) を変えていません (同じ PR で揃えるか、わけがあれば commit の message の行の頭に NO_IFTTT=<わけ>)",
				tr.key.path, tr.line, tr.key.block, target.path, target.block,
			))
		}
	}
	return problems, reasons, base, len(triggers), nil
}

func locateScriptsDir() string {
	if wd, err := os.Getwd(); err == nil {
		if _, err := os.Stat(filepath.Join(wd, "go.mod")); err == nil {
			if _, err := os.Stat(filepath.Join(wd, "cmd", "check_ifchange", "main.go")); err == nil {
				if realWd, err := filepath.EvalSymlinks(wd); err == nil {
					return realWd
				}
				return wd
			}
		}
	}
	if _, file, _, ok := runtime.Caller(0); ok && filepath.IsAbs(file) {
		dir := filepath.Dir(filepath.Dir(filepath.Dir(file)))
		if _, err := os.Stat(dir); err == nil {
			if realDir, err := filepath.EvalSymlinks(dir); err == nil {
				return realDir
			}
			return dir
		}
	}
	if exe, err := os.Executable(); err == nil {
		dir := filepath.Dir(exe)
		if realDir, err := filepath.EvalSymlinks(dir); err == nil {
			return realDir
		}
		return dir
	}
	return "."
}

func resolveCallerCwd(scriptsDir string) string {
	if explicit := os.Getenv("REF_REVIEW_CWD"); explicit != "" {
		return explicit
	}
	wd, err := os.Getwd()
	if err != nil {
		return scriptsDir
	}
	realWd := wd
	if r, err := filepath.EvalSymlinks(wd); err == nil {
		realWd = r
	}
	if realWd != scriptsDir {
		return wd
	}
	if pwd := os.Getenv("PWD"); pwd != "" && filepath.IsAbs(pwd) {
		if info, err := os.Stat(pwd); err == nil && info.IsDir() {
			return pwd
		}
	}
	return wd
}

func defaultName(scriptsDir string) string {
	skillDir := filepath.Dir(scriptsDir)
	info, err := os.Stat(filepath.Join(skillDir, "SKILL.md"))
	if err == nil && !info.IsDir() {
		return filepath.Base(skillDir)
	}
	return ""
}

type cliOptions struct {
	base    string
	hasBase bool
	name    string
	list    bool
	help    bool
}

func parseCLI(argv []string) (cliOptions, error) {
	var opts cliOptions
	for i := 0; i < len(argv); i++ {
		arg := argv[i]
		switch {
		case arg == "-h" || arg == "--help":
			opts.help = true
			return opts, nil
		case arg == "--list":
			opts.list = true
		case arg == "--base":
			if i+1 >= len(argv) {
				return opts, &usageError{msg: "--base に値がありません"}
			}
			i++
			opts.base = argv[i]
			opts.hasBase = true
		case strings.HasPrefix(arg, "--base="):
			opts.base = strings.TrimPrefix(arg, "--base=")
			opts.hasBase = true
		case arg == "--name":
			if i+1 >= len(argv) {
				return opts, &usageError{msg: "--name に値がありません"}
			}
			i++
			opts.name = argv[i]
		case strings.HasPrefix(arg, "--name="):
			opts.name = strings.TrimPrefix(arg, "--name=")
		default:
			return opts, &usageError{msg: fmt.Sprintf("知らない引数です: %s", arg)}
		}
	}
	return opts, nil
}

func printHelp(w io.Writer) {
	_, _ = fmt.Fprintln(w, "usage: check_ifchange [--base <rev>] [--name <name>] [--list]")
}

func runMain(argv []string, stdout, stderr io.Writer) int {
	opts, err := parseCLI(argv)
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "check_ifchange: %v\n", err)
		return 2
	}
	if opts.help {
		printHelp(stdout)
		return 0
	}

	scriptsDir := locateScriptsDir()
	cwd := resolveCallerCwd(scriptsDir)

	if opts.hasBase && strings.TrimSpace(opts.base) == "" {
		_, _ = fmt.Fprintln(stderr, "check_ifchange: --base が空です (シェルの変数が空のまま渡っていないか。例: --base origin/main)")
		return 2
	}

	name := opts.name
	if name == "" {
		name = Name
	}
	if name == "" {
		name = defaultName(scriptsDir)
	}
	if name == "" {
		_, _ = fmt.Fprintln(stderr, "check_ifchange: 印の頭の名前が決まりません。この script の Name に書くか、<skills>/<skill>/scripts/ に置きます")
		return 2
	}
	if !nameRe.MatchString(name) {
		_, _ = fmt.Fprintf(stderr, "check_ifchange: 印の頭の名前 '%s' は英数字・_・.・- で書きます\n", name)
		return 2
	}

	topOut, ok, err := runGit(cwd, []string{"rev-parse", "--show-toplevel"}, []int{0})
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "check_ifchange: %v\n", err)
		return 2
	}
	if !ok {
		_, _ = fmt.Fprintln(stderr, "check_ifchange: git の repo の中で流してください")
		return 2
	}
	root := strings.TrimSpace(strings.ToValidUTF8(string(topOut), "\uFFFD"))

	blocksByPath, problems, err := lintTree(root, name)
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "check_ifchange: %v\n", err)
		return 2
	}

	count := 0
	var sortedPaths []string
	for p, bs := range blocksByPath {
		count += len(bs)
		sortedPaths = append(sortedPaths, p)
	}
	sort.Strings(sortedPaths)

	_, _ = fmt.Fprintf(stdout, "check_ifchange: 頭の名前 %s・印のあるファイル %d・塊 %d\n", name, len(blocksByPath), count)
	if opts.list {
		for _, p := range sortedPaths {
			for _, blk := range blocksByPath[p] {
				tStrs := make([]string, len(blk.targets))
				for i, tr := range blk.targets {
					tStrs[i] = tr.path + ":" + tr.block
				}
				_, _ = fmt.Fprintf(stdout, "  %s:%d: IfChange(%s) -> %s\n", p, blk.start, blk.name, strings.Join(tStrs, ", "))
			}
		}
	}

	if opts.hasBase {
		diffProblems, reasons, base, changed, err := diffCheck(root, name, strings.TrimSpace(opts.base))
		if err != nil {
			_, _ = fmt.Fprintf(stderr, "check_ifchange: %v\n", err)
			return 2
		}
		shortBase := base
		if len(shortBase) > 12 {
			shortBase = shortBase[:12]
		}
		_, _ = fmt.Fprintf(stdout, "check_ifchange: %s..HEAD で中を変えた塊 %d\n", shortBase, changed)
		if len(diffProblems) > 0 && len(reasons) > 0 {
			for _, r := range reasons {
				_, _ = fmt.Fprintf(stdout, "check_ifchange: NO_IFTTT で片方だけの変更の検査を飛ばす: %s\n", r)
			}
			for _, prob := range diffProblems {
				_, _ = fmt.Fprintf(stdout, "  (飛ばした) %s\n", prob)
			}
		} else {
			problems = append(problems, diffProblems...)
		}
	}

	if len(problems) > 0 {
		for _, prob := range problems {
			_, _ = fmt.Fprintf(stderr, "!! %s\n", prob)
		}
		_, _ = fmt.Fprintf(stderr, "check_ifchange: 直すところが %d 件あります\n", len(problems))
		return 1
	}
	_, _ = fmt.Fprintln(stdout, "check_ifchange: 通る")
	return 0
}

func main() {
	os.Exit(runMain(os.Args[1:], os.Stdout, os.Stderr))
}
