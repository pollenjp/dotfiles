// PR を出す前に、repo の review の skill が今の HEAD を確かめ終えたかを見る門。
//
// 純 Go (標準ライブラリのみ) と git だけで動く。repo の skill のディレクトリ (<skills>/<skill>/scripts/) に置く。
// skill の名前は置き場所から決まる (scripts/ の 1 つ上のディレクトリの名前。そこに SKILL.md が要る)。
//
//	go -C <skills>/<skill>/scripts tool pr_gate hook [--agent claude|codex|agy]
//	    PreToolUse の hook。stdin の JSON からコマンドを読み、gh pr create・gh pr new・gh pr ready を、印の無い commit では
//	    止める。agent ごとの入力と出力の形は --agent で選ぶ (既定は claude)
//	go -C <skills>/<skill>/scripts tool pr_gate hook-config --agent claude|codex|agy [--write <設定のファイル>]
//	    hook の登録の JSON を出す。--write を付けると、そのファイルにまとめて書く (ほかの設定は残す。パスはそのファイルの
//	    置き場所から数える)
//	go -C <skills>/<skill>/scripts tool pr_gate check-hook --agent claude|codex|agy --settings <設定のファイル>
//	    登録の matcher がコマンドを流すツールに当たるかを見て、登録した command をそのまま流し、止めるべきコマンドを
//	    止め、通すべきコマンドを通すかを確かめる
//	go -C <skills>/<skill>/scripts tool pr_gate mark [--note <文>]
//	    今の HEAD に「確かめ終えた」印を付ける。review の skill の最後に流す。commit していない変更があれば付けない
//	go -C <skills>/<skill>/scripts tool pr_gate status
//	    今の HEAD に印があるかを出す (あれば 0、無ければ 1)
//
// 印は git の中 (git rev-parse --git-common-dir の下の ref-review/<skill>/<commit の SHA>.json) に書く。repo には入らず、同じ
// repo の worktree どうしで共有する。90 日より古い印は、印を付けるときに消す。
package main

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"runtime"
	"slices"
	"strconv"
	"strings"
	"time"
	"unicode"
)

const (
	// MarkDir は git-common-dir の下で印を置くディレクトリ名。
	MarkDir = "ref-review"

	skipVar        = "REF_REVIEW_SKIP"
	ignoreMarksVar = "REF_REVIEW_IGNORE_MARKS"
	keepDays       = 90
	maxDepth       = 4
	bodyStartRune  = '\ue000'
	bodyEndRune    = '\ue001'

	// goProbe は登録の command が、go が動くホストかを確かめる呼び出し。
	// stdin は hook の入力なので、確かめの呼び出しには読ませない。
	goProbe = "go version </dev/null >/dev/null 2>&1"
)

var (
	agents = []string{"claude", "codex", "agy"}

	// shellTools は agent がコマンドを流すツールの名前。hook の matcher にはこれを | でつないで並べ、
	// hook の入力はこの名前のツールのものだけを読む。
	shellTools = map[string][]string{
		"claude": {"Bash", "PowerShell"},
		"codex":  {"Bash", "shell", "exec_command", "shell_command"},
		"agy":    {"run_command"},
	}

	// matchedTools は登録の matcher が当たらなければならない名前。
	matchedTools = map[string][]string{
		"claude": {"Bash", "PowerShell"},
		"codex":  {"Bash"},
		"agy":    {"run_command"},
	}

	gatedSubcommands = []string{"create", "new", "ready"}

	// NotGatedFlags は付けていれば止めない gh pr のフラグ。
	NotGatedFlags = []string{"--help", "-h", "--dry-run"}

	shells      = []string{"sh", "bash", "zsh", "dash", "ksh", "mksh", "ash", "fish"}
	powershells = []string{"pwsh", "powershell"}
	keywords    = []string{"!", "{", "if", "then", "else", "elif", "do", "while", "until"}

	// WrapperOptions は後ろのコマンドを起こすだけのコマンドと、値を取るオプション。
	WrapperOptions = map[string][]string{
		"env":        {"-u", "-C", "-S", "--unset", "--chdir", "--split-string"},
		"sudo":       {"-u", "-g", "-h", "-p", "-C", "-D", "-T", "-r", "-t", "-U", "--user", "--group", "--host", "--prompt", "--chdir"},
		"doas":       {"-u", "-C"},
		"timeout":    {"-s", "-k", "--signal", "--kill-after"},
		"nice":       {"-n", "--adjustment"},
		"ionice":     {"-c", "-n", "-p", "-P", "-u", "--class", "--classdata"},
		"stdbuf":     {"-i", "-o", "-e", "--input", "--output", "--error"},
		"xargs":      {"-n", "-I", "-L", "-P", "-s", "-d", "-E", "-a", "--max-args", "--replace", "--max-lines", "--max-procs"},
		"time":       {"-f", "-o", "--format", "--output"},
		"exec":       {"-a"},
		"caffeinate": {"-w", "-t"},
		"command":    {},
		"builtin":    {},
		"nohup":      {},
	}

	assignmentRe    = regexp.MustCompile(`^[A-Za-z_][A-Za-z0-9_]*=`)
	plainMatcherRe  = regexp.MustCompile(`^[A-Za-z0-9_ ,|-]+$`)
	nonJSRegexRe    = regexp.MustCompile(`\(\?P|\(\?[aiLmsux]+\)|\\[AZ]`)
	safeShellWordRe = regexp.MustCompile(`^[A-Za-z0-9_@%+=:,./-]+$`)

	gitRepoEnv = map[string]bool{
		"GIT_DIR":                          true,
		"GIT_WORK_TREE":                    true,
		"GIT_INDEX_FILE":                   true,
		"GIT_COMMON_DIR":                   true,
		"GIT_OBJECT_DIRECTORY":             true,
		"GIT_ALTERNATE_OBJECT_DIRECTORIES": true,
		"GIT_NAMESPACE":                    true,
		"GIT_PREFIX":                       true,
	}
)

type gateError struct {
	msg string
}

func (e *gateError) Error() string { return e.msg }

func locateScriptsDir() string {
	if wd, err := os.Getwd(); err == nil {
		if _, err := os.Stat(filepath.Join(wd, "go.mod")); err == nil {
			if _, err := os.Stat(filepath.Join(wd, "cmd", "pr_gate", "main.go")); err == nil {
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
	if top, ok, _ := gitOut(scriptsDir, "rev-parse", "--show-toplevel"); ok && top != "" {
		return top
	}
	return wd
}

func resolvePathFromCaller(scriptsDir, p string) string {
	if filepath.IsAbs(p) {
		return p
	}
	return filepath.Join(resolveCallerCwd(scriptsDir), p)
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
	env = append(env, "GIT_OPTIONAL_LOCKS=0")
	return env
}

func gitRaw(cwd string, args ...string) (string, bool, error) {
	if _, err := exec.LookPath("git"); err != nil {
		return "", false, &gateError{msg: "git が見つかりません"}
	}
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	fullArgs := append([]string{"-c", "color.ui=never", "-C", cwd}, args...)
	cmd := exec.CommandContext(ctx, "git", fullArgs...)
	cmd.Env = cleanGitEnv()
	var stdout, stderr bytes.Buffer
	cmd.Stdout = &stdout
	cmd.Stderr = &stderr
	if err := cmd.Run(); err != nil {
		var ee *exec.ExitError
		if errors.As(err, &ee) {
			return "", false, nil
		}
		return "", false, &gateError{msg: fmt.Sprintf("git を起こせません: %v", err)}
	}
	return strings.ToValidUTF8(stdout.String(), "\uFFFD"), true, nil
}

func gitOut(cwd string, args ...string) (string, bool, error) {
	raw, ok, err := gitRaw(cwd, args...)
	if err != nil || !ok {
		return "", ok, err
	}
	return strings.TrimSpace(raw), true, nil
}

func isDir(p string) bool {
	info, err := os.Stat(p)
	return err == nil && info.IsDir()
}

func commonDir(cwd string) (string, bool, error) {
	if !isDir(cwd) {
		return "", false, nil
	}
	out, ok, err := gitOut(cwd, "rev-parse", "--git-common-dir")
	if err != nil {
		return "", false, err
	}
	if !ok || out == "" {
		return "", false, nil
	}
	p := out
	if !filepath.IsAbs(p) {
		p = filepath.Join(cwd, p)
	}
	abs, absErr := filepath.Abs(p)
	if absErr != nil {
		return "", false, absErr
	}
	if realPath, evalErr := filepath.EvalSymlinks(abs); evalErr == nil {
		return realPath, true, nil
	}
	return abs, true, nil
}

func commitSHA(cwd, rev string) (string, error) {
	if strings.HasPrefix(rev, "-") {
		return "", nil
	}
	out, ok, err := gitOut(cwd, "rev-parse", "--verify", "--quiet", rev+"^{commit}")
	if err != nil || !ok {
		return "", err
	}
	return out, nil
}

func skillDirOf(scriptsDir string) string {
	return filepath.Dir(scriptsDir)
}

func skillNameOf(scriptsDir string) (string, error) {
	sDir := skillDirOf(scriptsDir)
	info, err := os.Stat(filepath.Join(sDir, "SKILL.md"))
	if err != nil || info.IsDir() {
		return "", &gateError{msg: fmt.Sprintf("%s に SKILL.md がありません (この script は <skills>/<skill>/scripts/ に置く)", sDir)}
	}
	return filepath.Base(sDir), nil
}

func toplevelOf(scriptsDir string) (string, error) {
	sDir := skillDirOf(scriptsDir)
	top, ok, err := gitOut(sDir, "rev-parse", "--show-toplevel")
	if err != nil {
		return "", err
	}
	if !ok || top == "" {
		return "", &gateError{msg: fmt.Sprintf("%s が git の repo の中にありません", sDir)}
	}
	if realTop, err := filepath.EvalSymlinks(top); err == nil {
		return realTop, nil
	}
	return top, nil
}

func relativeSlash(target, base string) (string, error) {
	absTarget, err := filepath.Abs(target)
	if err != nil {
		return "", &gateError{msg: fmt.Sprintf("%s を %s からの相対パスにできません: %v", target, base, err)}
	}
	absBase, err := filepath.Abs(base)
	if err != nil {
		return "", &gateError{msg: fmt.Sprintf("%s を %s からの相対パスにできません: %v", target, base, err)}
	}
	if r, err := filepath.EvalSymlinks(absTarget); err == nil {
		absTarget = r
	}
	if r, err := filepath.EvalSymlinks(absBase); err == nil {
		absBase = r
	}
	rel, err := filepath.Rel(absBase, absTarget)
	if err != nil {
		return "", &gateError{msg: fmt.Sprintf("%s を %s からの相対パスにできません: %v", target, base, err)}
	}
	return filepath.ToSlash(rel), nil
}

func markPath(common, skill, sha string) string {
	return filepath.Join(common, MarkDir, skill, sha+".json")
}

func shellQuote(s string) string {
	if s == "" {
		return "''"
	}
	if safeShellWordRe.MatchString(s) {
		return s
	}
	return "'" + strings.ReplaceAll(s, "'", `'"'"'`) + "'"
}

// --- コマンドの中の gh pr を見つける ---

type gatedCandidate struct {
	cwd    string
	hasCwd bool
	rev    string
	hasRev bool
}

type scanResult struct {
	gated []gatedCandidate
	skip  bool
}

type lexItem struct {
	paren string // "(" or ")" or ""
	words []string
	subs  []string
}

func progBasename(word string) string {
	normalized := strings.ReplaceAll(word, "\\", "/")
	idx := strings.LastIndex(normalized, "/")
	base := normalized
	if idx >= 0 {
		base = normalized[idx+1:]
	}
	if strings.HasSuffix(strings.ToLower(base), ".exe") {
		base = base[:len(base)-4]
	}
	return base
}

func runeIndex(rs []rune, target rune, from int) int {
	for i := from; i < len(rs); i++ {
		if rs[i] == target {
			return i
		}
	}
	return -1
}

func hasRunePrefix(rs []rune, prefix string, at int) bool {
	pr := []rune(prefix)
	if at+len(pr) > len(rs) {
		return false
	}
	for k, ch := range pr {
		if rs[at+k] != ch {
			return false
		}
	}
	return true
}

func heredocWord(rs []rune, j int) (string, int, bool) {
	var word []rune
	quoted := false
	n := len(rs)
	for j < n {
		c := rs[j]
		if c == '\'' || c == '"' {
			end := runeIndex(rs, c, j+1)
			if end < 0 {
				return "", j, true
			}
			word = append(word, rs[j+1:end]...)
			quoted = true
			j = end + 1
			continue
		}
		if c == '\\' && j+1 < n {
			word = append(word, rs[j+1])
			quoted = true
			j += 2
			continue
		}
		if unicode.IsSpace(c) || strings.ContainsRune(";&|<>()", c) {
			break
		}
		word = append(word, c)
		j++
	}
	return string(word), j, quoted
}

type heredocOpInfo struct {
	stripTabs bool
	word      string
	next      int
	quoted    bool
}

func parseHeredocOp(rs []rune, i int) (heredocOpInfo, bool) {
	if hasRunePrefix(rs, "<<<", i) || !hasRunePrefix(rs, "<<", i) {
		return heredocOpInfo{}, false
	}
	j := i + 2
	stripTabs := j < len(rs) && rs[j] == '-'
	if stripTabs {
		j++
	}
	for j < len(rs) && (rs[j] == ' ' || rs[j] == '\t') {
		j++
	}
	word, next, quoted := heredocWord(rs, j)
	if word == "" {
		return heredocOpInfo{}, false
	}
	return heredocOpInfo{stripTabs: stripTabs, word: word, next: next, quoted: quoted}, true
}

func skipHeredocBody(rs []rune, i int, stripTabs bool, word string) (int, string) {
	var body []string
	n := len(rs)
	for i < n {
		end := runeIndex(rs, '\n', i)
		var lineRunes []rune
		if end < 0 {
			lineRunes = rs[i:]
			i = n
		} else {
			lineRunes = rs[i:end]
			i = end + 1
		}
		line := strings.TrimRight(string(lineRunes), "\r")
		checkLine := line
		if stripTabs {
			checkLine = strings.TrimLeft(line, "\t")
		}
		if checkLine == word {
			break
		}
		body = append(body, line)
	}
	return i, strings.Join(body, "\n")
}

func arithEnd(rs []rune, start int) int {
	depth := 2
	for i := start; i < len(rs); i++ {
		switch rs[i] {
		case '(':
			depth++
		case ')':
			depth--
			if depth == 0 {
				return i + 1
			}
		}
	}
	return len(rs)
}

func backtickEnd(rs []rune, start int) int {
	i := start
	for i < len(rs) && rs[i] != '`' {
		if rs[i] == '\\' {
			i += 2
		} else {
			i++
		}
	}
	if i > len(rs) {
		return len(rs)
	}
	return i
}

func closingParen(rs []rune, start int) int {
	depth := 1
	var quote rune
	type pendingHeredoc struct {
		stripTabs bool
		word      string
	}
	var pending []pendingHeredoc
	i := start
	n := len(rs)
	for i < n {
		c := rs[i]
		if quote == '\'' {
			if c == '\'' {
				quote = 0
			}
			i++
			continue
		}
		if c == '\\' {
			i += 2
			continue
		}
		if quote == '"' {
			if c == '"' {
				quote = 0
			}
			i++
			continue
		}
		if c == '\n' && len(pending) > 0 {
			i++
			for _, ph := range pending {
				i, _ = skipHeredocBody(rs, i, ph.stripTabs, ph.word)
			}
			pending = nil
			continue
		}
		switch {
		case c == '\'' || c == '"':
			quote = c
		case hasRunePrefix(rs, "$((", i):
			i = arithEnd(rs, i+3)
			continue
		case hasRunePrefix(rs, "<<", i):
			if op, ok := parseHeredocOp(rs, i); ok {
				pending = append(pending, pendingHeredoc{stripTabs: op.stripTabs, word: op.word})
				i = op.next
				continue
			}
			if hasRunePrefix(rs, "<<<", i) {
				i += 3
			} else {
				i += 2
			}
			continue
		case c == '(':
			depth++
		case c == ')':
			depth--
			if depth == 0 {
				return i
			}
		}
		i++
	}
	return n
}

func cleanShellText(text string) (string, []string) {
	rs := []rune(text)
	var out []rune
	var bodies []string
	var quote rune
	prev := '\n'
	arith := 0
	type pendingBody struct {
		stripTabs bool
		word      string
		index     int // -1 if quoted (no expansion)
	}
	var pending []pendingBody
	i := 0
	n := len(rs)
	for i < n {
		c := rs[i]
		if quote != 0 {
			out = append(out, c)
			if c == '\\' && quote == '"' && i+1 < n {
				out = append(out, rs[i+1])
				prev = rs[i+1]
				i += 2
				continue
			}
			if c == quote {
				quote = 0
			}
			prev = c
			i++
			continue
		}
		if c == '\n' {
			out = append(out, c)
			prev = c
			i++
			for _, pb := range pending {
				var body string
				i, body = skipHeredocBody(rs, i, pb.stripTabs, pb.word)
				if pb.index >= 0 {
					bodies[pb.index] = body
				}
			}
			pending = nil
			continue
		}
		if c == '\\' && i+1 < n {
			if rs[i+1] == '\n' {
				i += 2
				continue
			}
			out = append(out, c, rs[i+1])
			prev = rs[i+1]
			i += 2
			continue
		}
		if c == '\'' || c == '"' {
			quote = c
			out = append(out, c)
			prev = c
			i++
			continue
		}
		if hasRunePrefix(rs, "$((", i) {
			arith++
			out = append(out, '$', '(', '(')
			prev = '('
			i += 3
			continue
		}
		if arith > 0 && hasRunePrefix(rs, "))", i) {
			arith--
			out = append(out, ')', ')')
			prev = ')'
			i += 2
			continue
		}
		if c == '#' && (unicode.IsSpace(prev) || strings.ContainsRune(";&|()<>`", prev)) {
			end := runeIndex(rs, '\n', i)
			if end < 0 {
				break
			}
			i = end
			continue
		}
		if hasRunePrefix(rs, "<<<", i) {
			out = append(out, '<', '<', '<')
			prev = '<'
			i += 3
			continue
		}
		if arith == 0 {
			if op, ok := parseHeredocOp(rs, i); ok {
				out = append(out, rs[i:op.next]...)
				if op.quoted {
					pending = append(pending, pendingBody{stripTabs: op.stripTabs, word: op.word, index: -1})
				} else {
					idx := len(bodies)
					pending = append(pending, pendingBody{stripTabs: op.stripTabs, word: op.word, index: idx})
					marker := fmt.Sprintf("%c%d%c", bodyStartRune, idx, bodyEndRune)
					out = append(out, []rune(marker)...)
					bodies = append(bodies, "")
				}
				prev = 'x'
				i = op.next
				continue
			}
		}
		out = append(out, c)
		prev = c
		i++
	}
	return string(out), bodies
}

func extractSubstitutions(text string, quotes bool) []string {
	rs := []rune(text)
	var found []string
	var quote rune
	i := 0
	n := len(rs)
	for i < n {
		c := rs[i]
		if quote == '\'' {
			if c == '\'' {
				quote = 0
			}
			i++
			continue
		}
		if c == '\\' {
			i += 2
			continue
		}
		switch {
		case quotes && quote == '"' && c == '"':
			quote = 0
		case quotes && quote == 0 && (c == '\'' || c == '"'):
			quote = c
		case hasRunePrefix(rs, "$((", i):
			i = arithEnd(rs, i+3)
			continue
		case hasRunePrefix(rs, "$(", i):
			end := closingParen(rs, i+2)
			found = append(found, string(rs[i+2:end]))
			i = end + 1
			continue
		case c == '`':
			end := backtickEnd(rs, i+1)
			found = append(found, string(rs[i+1:end]))
			i = end + 1
			continue
		}
		i++
	}
	return found
}

func readDoubleQuoted(rs []rune, i int) (int, string, []string) {
	var out []rune
	var subs []string
	n := len(rs)
	for i < n && rs[i] != '"' {
		c := rs[i]
		if c == '\\' && i+1 < n && strings.ContainsRune("\"\\$`\n", rs[i+1]) {
			if rs[i+1] != '\n' {
				out = append(out, rs[i+1])
			}
			i += 2
			continue
		}
		if hasRunePrefix(rs, "$((", i) {
			end := arithEnd(rs, i+3)
			out = append(out, rs[i:end]...)
			i = end
			continue
		}
		if hasRunePrefix(rs, "$(", i) {
			end := closingParen(rs, i+2)
			subs = append(subs, string(rs[i+2:end]))
			endInc := end + 1
			if endInc > n {
				endInc = n
			}
			out = append(out, rs[i:endInc]...)
			i = end + 1
			continue
		}
		if c == '`' {
			end := backtickEnd(rs, i+1)
			subs = append(subs, string(rs[i+1:end]))
			endInc := end + 1
			if endInc > n {
				endInc = n
			}
			out = append(out, rs[i:endInc]...)
			i = end + 1
			continue
		}
		out = append(out, c)
		i++
	}
	return i + 1, string(out), subs
}

func lexShell(cleaned string, bodies []string) []lexItem {
	rs := []rune(cleaned)
	var items []lexItem
	var cur lexItem
	var word []rune
	inWord := false

	endWord := func() {
		if inWord {
			cur.words = append(cur.words, string(word))
		}
		word = nil
		inWord = false
	}
	endCommand := func() {
		endWord()
		if len(cur.words) > 0 || len(cur.subs) > 0 {
			items = append(items, cur)
		}
		cur = lexItem{}
	}

	i := 0
	n := len(rs)
	for i < n {
		c := rs[i]
		switch {
		case c == bodyStartRune:
			end := runeIndex(rs, bodyEndRune, i)
			if end < 0 {
				i = n
				continue
			}
			if idx, err := strconv.Atoi(string(rs[i+1 : end])); err == nil && idx >= 0 && idx < len(bodies) {
				cur.subs = append(cur.subs, extractSubstitutions(bodies[idx], false)...)
			}
			i = end + 1
		case c == ' ' || c == '\t' || c == '\r':
			endWord()
			i++
		case c == '\n' || c == ';' || c == '|':
			endCommand()
			i++
		case c == '&':
			if hasRunePrefix(rs, "&>", i) {
				endWord()
				j := i + 2
				for j < n && rs[j] == '>' {
					j++
				}
				cur.words = append(cur.words, string(rs[i:j]))
				i = j
			} else {
				endCommand()
				i++
			}
		case c == '(' || c == ')':
			endCommand()
			items = append(items, lexItem{paren: string(c)})
			i++
		case c == '<' || c == '>':
			endWord()
			j := i + 1
			for j < n && (rs[j] == '<' || rs[j] == '>' || rs[j] == '&') {
				j++
			}
			cur.words = append(cur.words, string(rs[i:j]))
			i = j
		case c == '\\':
			if i+1 < n {
				word = append(word, rs[i+1])
				inWord = true
			}
			i += 2
		case c == '\'':
			end := runeIndex(rs, '\'', i+1)
			if end < 0 {
				end = n
			}
			word = append(word, rs[i+1:end]...)
			inWord = true
			i = end + 1
		case c == '"':
			next, inner, subs := readDoubleQuoted(rs, i+1)
			word = append(word, []rune(inner)...)
			cur.subs = append(cur.subs, subs...)
			inWord = true
			i = next
		case hasRunePrefix(rs, "$((", i):
			end := arithEnd(rs, i+3)
			word = append(word, rs[i:end]...)
			inWord = true
			i = end
		case hasRunePrefix(rs, "$(", i):
			end := closingParen(rs, i+2)
			cur.subs = append(cur.subs, string(rs[i+2:end]))
			endInc := end + 1
			if endInc > n {
				endInc = n
			}
			word = append(word, rs[i:endInc]...)
			inWord = true
			i = end + 1
		case c == '`':
			end := backtickEnd(rs, i+1)
			cur.subs = append(cur.subs, string(rs[i+1:end]))
			endInc := end + 1
			if endInc > n {
				endInc = n
			}
			word = append(word, rs[i:endInc]...)
			inWord = true
			i = end + 1
		default:
			word = append(word, c)
			inWord = true
			i++
		}
	}
	endCommand()
	return items
}

func shellScriptArg(args []string) (string, bool) {
	sawC := false
	skipNext := false
	for _, arg := range args {
		if skipNext {
			skipNext = false
			continue
		}
		if arg == "-o" || arg == "+o" || arg == "-O" || arg == "+O" {
			skipNext = true
			continue
		}
		if strings.HasPrefix(arg, "-") || strings.HasPrefix(arg, "+") {
			if !strings.HasPrefix(arg, "--") && strings.Contains(arg[1:], "c") {
				sawC = true
			}
			continue
		}
		if sawC {
			return arg, true
		}
		return "", false
	}
	return "", false
}

func afterFlags(args []string, flags ...string) ([]string, bool) {
	for i, arg := range args {
		if slices.Contains(flags, strings.ToLower(arg)) {
			return args[i+1:], true
		}
	}
	return nil, false
}

func unwrapCommand(program string, args []string) []string {
	valOpts := WrapperOptions[program]
	i := 0
	for i < len(args) {
		arg := args[i]
		if arg == "--" {
			i++
			break
		}
		if program == "env" && assignmentRe.MatchString(arg) {
			i++
		} else if strings.HasPrefix(arg, "-") && arg != "-" {
			if slices.Contains(valOpts, arg) {
				i += 2
			} else {
				i++
			}
		} else {
			break
		}
	}
	if i >= len(args) {
		return nil
	}
	rest := args[i:]
	if program == "timeout" {
		if len(rest) <= 1 {
			return nil
		}
		return rest[1:]
	}
	return rest
}

func expandUserHome(p string) string {
	if p == "~" || strings.HasPrefix(p, "~/") || strings.HasPrefix(p, `~\`) {
		home := os.Getenv("HOME")
		if home == "" {
			home, _ = os.UserHomeDir()
		}
		if home != "" {
			if p == "~" {
				return home
			}
			return filepath.Join(home, p[2:])
		}
	}
	return p
}

func resolveCd(cwd string, hasCwd bool, args []string) (string, bool) {
	if !hasCwd {
		return "", false
	}
	k := 0
	for k < len(args) && strings.HasPrefix(args[k], "-") && args[k] != "-" {
		k++
		if args[k-1] == "--" {
			break
		}
	}
	var target string
	if k >= len(args) {
		target = expandUserHome("~")
	} else {
		word := args[k]
		if word == "-" || strings.Contains(word, "$") || strings.Contains(word, "`") {
			return "", false
		}
		target = expandUserHome(word)
	}
	if !filepath.IsAbs(target) {
		target = filepath.Join(cwd, target)
	}
	return filepath.Clean(target), true
}

func dropRepoFlags(args []string) []string {
	var rest []string
	skipNext := false
	for _, arg := range args {
		if skipNext {
			skipNext = false
			continue
		}
		if arg == "-R" || arg == "--repo" {
			skipNext = true
			continue
		}
		if strings.HasPrefix(arg, "--repo=") || (strings.HasPrefix(arg, "-R") && len(arg) > 2) {
			continue
		}
		rest = append(rest, arg)
	}
	return rest
}

func findFlagValue(args []string, shortFlag, longFlag string) (string, bool) {
	for i, arg := range args {
		if (arg == shortFlag || arg == longFlag) && i+1 < len(args) {
			return args[i+1], true
		}
		if strings.HasPrefix(arg, longFlag+"=") {
			return arg[len(longFlag)+1:], true
		}
		if strings.HasPrefix(arg, shortFlag) && len(arg) > len(shortFlag) && !strings.HasPrefix(arg, "--") {
			return arg[len(shortFlag):], true
		}
	}
	return "", false
}

func isAllDigits(s string) bool {
	if s == "" {
		return false
	}
	for i := 0; i < len(s); i++ {
		if s[i] < '0' || s[i] > '9' {
			return false
		}
	}
	return true
}

func scanGh(args []string, scan *scanResult, cwd string, hasCwd bool) {
	rest := dropRepoFlags(args)
	if len(rest) < 2 || rest[0] != "pr" || !slices.Contains(gatedSubcommands, rest[1]) {
		return
	}
	flags := rest[2:]
	for _, f := range flags {
		if slices.Contains(NotGatedFlags, f) {
			return
		}
	}
	if rest[1] == "ready" {
		if slices.Contains(flags, "--undo") {
			return
		}
		target := ""
		hasTarget := false
		for _, f := range flags {
			if !strings.HasPrefix(f, "-") {
				target = f
				hasTarget = true
				break
			}
		}
		if !hasTarget {
			scan.gated = append(scan.gated, gatedCandidate{cwd: cwd, hasCwd: hasCwd, rev: "HEAD", hasRev: true})
		} else if isAllDigits(target) || strings.HasPrefix(target, "#") || strings.Contains(target, "://") {
			scan.gated = append(scan.gated, gatedCandidate{cwd: cwd, hasCwd: hasCwd, hasRev: false})
		} else {
			scan.gated = append(scan.gated, gatedCandidate{cwd: cwd, hasCwd: hasCwd, rev: target, hasRev: true})
		}
		return
	}
	if head, ok := findFlagValue(flags, "-H", "--head"); ok {
		branch := head
		if _, after, hasColon := strings.Cut(head, ":"); hasColon {
			branch = after
		}
		scan.gated = append(scan.gated, gatedCandidate{cwd: cwd, hasCwd: hasCwd, rev: branch, hasRev: true})
		return
	}
	scan.gated = append(scan.gated, gatedCandidate{cwd: cwd, hasCwd: hasCwd, rev: "HEAD", hasRev: true})
}

func extractSkipReason(word string) (string, bool) {
	prefix := skipVar + "="
	if strings.HasPrefix(word, prefix) {
		return word[len(prefix):], true
	}
	psPrefix := "$env:" + skipVar + "="
	if len(word) >= len(psPrefix) && strings.EqualFold(word[:len(psPrefix)], psPrefix) {
		return word[len(psPrefix):], true
	}
	return "", false
}

func scanSkipWords(words []string, scan *scanResult) {
	for _, w := range words {
		if reason, ok := extractSkipReason(w); ok && strings.TrimSpace(reason) != "" {
			scan.skip = true
		}
	}
}

func scanArgv(argv []string, scan *scanResult, depth int, cwd string, hasCwd bool) (string, bool) {
	i := 0
	for i < len(argv) && (assignmentRe.MatchString(argv[i]) || slices.Contains(keywords, argv[i])) {
		i++
	}
	if i >= len(argv) {
		return cwd, hasCwd
	}
	program := progBasename(argv[i])
	args := argv[i+1:]
	if program == "cd" || program == "pushd" {
		return resolveCd(cwd, hasCwd, args)
	}
	if program == "popd" {
		return "", false
	}

	var inner []string
	var script string
	hasScript := false

	if strings.EqualFold(program, "gh") {
		scanGh(args, scan, cwd, hasCwd)
	} else if _, isWrapper := WrapperOptions[program]; isWrapper {
		inner = unwrapCommand(program, args)
	} else if program == "op" || program == "mise" {
		if rest, ok := afterFlags(args, "--"); ok {
			inner = rest
		}
	} else if program == "nix" {
		if rest, ok := afterFlags(args, "-c", "--command"); ok {
			inner = rest
		}
	} else if program == "nix-shell" {
		if rest, ok := afterFlags(args, "--run", "--command"); ok && len(rest) > 0 {
			script = rest[0]
			hasScript = true
		}
	} else if program == "direnv" && len(args) >= 1 && args[0] == "exec" {
		if len(args) >= 2 {
			inner = args[2:]
		}
	} else if slices.Contains(shells, program) {
		script, hasScript = shellScriptArg(args)
	} else if slices.Contains(powershells, program) {
		if rest, ok := afterFlags(args, "-command", "-c"); ok {
			script = strings.Join(rest, " ")
			hasScript = true
		}
	} else if program == "cmd" {
		if rest, ok := afterFlags(args, "/c", "/k"); ok {
			script = strings.Join(rest, " ")
			hasScript = true
		}
	} else if program == "eval" {
		script = strings.Join(args, " ")
		hasScript = true
	}

	if len(inner) > 0 {
		scanArgv(inner, scan, depth, cwd, hasCwd)
	}
	if hasScript {
		scanText(script, scan, depth+1, cwd, hasCwd)
	}
	return cwd, hasCwd
}

type cwdState struct {
	cwd    string
	hasCwd bool
}

func scanText(text string, scan *scanResult, depth int, cwd string, hasCwd bool) {
	if depth > maxDepth {
		return
	}
	cleaned, bodies := cleanShellText(text)
	var saved []cwdState
	for _, item := range lexShell(cleaned, bodies) {
		switch item.paren {
		case "(":
			saved = append(saved, cwdState{cwd: cwd, hasCwd: hasCwd})
		case ")":
			if len(saved) > 0 {
				top := saved[len(saved)-1]
				saved = saved[:len(saved)-1]
				cwd, hasCwd = top.cwd, top.hasCwd
			}
		default:
			for _, sub := range item.subs {
				scanText(sub, scan, depth+1, cwd, hasCwd)
			}
			scanSkipWords(item.words, scan)
			cwd, hasCwd = scanArgv(item.words, scan, depth, cwd, hasCwd)
		}
	}
}

type commandInput struct {
	isList bool
	text   string
	argv   []string
}

func scanCommands(commands []commandInput, cwd string, hasCwd bool) scanResult {
	var scan scanResult
	for _, c := range commands {
		if c.isList {
			scanSkipWords(c.argv, &scan)
			scanArgv(c.argv, &scan, 0, cwd, hasCwd)
		} else {
			scanText(c.text, &scan, 0, cwd, hasCwd)
		}
	}
	return scan
}

// --- hook の入出力 ---

func parseCommandField(v any) ([]commandInput, bool) {
	switch val := v.(type) {
	case string:
		return []commandInput{{isList: false, text: val}}, true
	case []any:
		argv := make([]string, len(val))
		for i, elem := range val {
			s, ok := elem.(string)
			if !ok {
				return nil, false
			}
			argv[i] = s
		}
		return []commandInput{{isList: true, argv: argv}}, true
	default:
		return nil, false
	}
}

func commandsFromPayload(payload any, agent string) ([]commandInput, string) {
	m, ok := payload.(map[string]any)
	if !ok || m == nil {
		return nil, ""
	}
	cwd, _ := m["cwd"].(string)
	var cmdRaw any
	if agent == "agy" {
		call, ok := m["toolCall"].(map[string]any)
		if !ok {
			return nil, cwd
		}
		name, _ := call["name"].(string)
		if !slices.Contains(shellTools["agy"], name) {
			return nil, cwd
		}
		args, _ := call["args"].(map[string]any)
		if args != nil {
			if argCwd, ok := args["Cwd"].(string); ok && argCwd != "" {
				cwd = argCwd
			}
			cmdRaw = args["CommandLine"]
		}
	} else {
		toolInput, ok := m["tool_input"].(map[string]any)
		if !ok {
			return nil, cwd
		}
		if agent == "codex" {
			toolName, _ := m["tool_name"].(string)
			if !slices.Contains(shellTools["codex"], toolName) {
				return nil, cwd
			}
			if workdir, ok := toolInput["workdir"].(string); ok && workdir != "" {
				if cwd != "" && !filepath.IsAbs(workdir) {
					cwd = filepath.Join(cwd, workdir)
				} else {
					cwd = workdir
				}
			}
			var exists bool
			cmdRaw, exists = toolInput["command"]
			if !exists {
				cmdRaw = toolInput["cmd"]
			}
		} else {
			cmdRaw = toolInput["command"]
		}
	}
	cmds, ok := parseCommandField(cmdRaw)
	if !ok {
		return nil, cwd
	}
	return cmds, cwd
}

func decideHook(scriptsDir string, payload any, agent string) (string, error) {
	commands, cwd := commandsFromPayload(payload, agent)
	if len(commands) == 0 {
		return "", nil
	}
	if cwd == "" {
		cwd = resolveCallerCwd(scriptsDir)
	}
	scan := scanCommands(commands, cwd, true)
	if len(scan.gated) == 0 || scan.skip {
		return "", nil
	}
	skill, err := skillNameOf(scriptsDir)
	if err != nil {
		return "", err
	}
	own, ownOK, err := commonDir(skillDirOf(scriptsDir))
	if err != nil {
		return "", err
	}
	ignoreMarks := os.Getenv(ignoreMarksVar) != ""
	for _, g := range scan.gated {
		if !g.hasCwd || !g.hasRev {
			continue
		}
		common, ok, err := commonDir(g.cwd)
		if err != nil {
			return "", err
		}
		if !ok || !ownOK || common != own {
			continue
		}
		sha, err := commitSHA(g.cwd, g.rev)
		if err != nil {
			return "", err
		}
		if sha == "" {
			continue
		}
		if !ignoreMarks {
			if info, err := os.Stat(markPath(common, skill, sha)); err == nil && !info.IsDir() {
				continue
			}
		}
		top, err := toplevelOf(scriptsDir)
		if err != nil {
			return "", err
		}
		shortSHA := sha
		if len(shortSHA) > 12 {
			shortSHA = shortSHA[:12]
		}
		what := fmt.Sprintf("%s (%s)", g.rev, shortSHA)
		if g.rev == "HEAD" {
			what = fmt.Sprintf("今の HEAD (%s)", shortSHA)
		}
		skillMd, err := relativeSlash(filepath.Join(skillDirOf(scriptsDir), "SKILL.md"), top)
		if err != nil {
			return "", err
		}
		scriptsRel, err := relativeSlash(scriptsDir, top)
		if err != nil {
			return "", err
		}
		return fmt.Sprintf(
			"%s: %s は、まだ review の skill %s で確かめていません (変えた名前の参照元と、文字で結ばれた所)。%s の手順を流し、最後に印 (go -C %s tool pr_gate mark) を付けてから打ち直してください。確かめの要らない PR (文書だけなど) なら、コマンドの頭に %s='<わけ>' を付けて打ってください (PowerShell では $env:%s='<わけ>'; を前に置く)。",
			skill, what, skill, skillMd, scriptsRel, skipVar, skipVar,
		), nil
	}
	return "", nil
}

func emitHookDecision(stdout io.Writer, agent, reason string) {
	var out any
	if agent == "agy" {
		if reason != "" {
			out = map[string]string{"decision": "deny", "reason": reason}
		} else {
			out = map[string]string{"decision": "allow"}
		}
	} else if reason != "" {
		out = map[string]any{
			"hookSpecificOutput": map[string]string{
				"hookEventName":            "PreToolUse",
				"permissionDecision":       "deny",
				"permissionDecisionReason": reason,
			},
		}
	} else {
		return
	}
	var buf bytes.Buffer
	enc := json.NewEncoder(&buf)
	enc.SetEscapeHTML(false)
	_ = enc.Encode(out)
	_, _ = stdout.Write(buf.Bytes())
}

func failOpen(stdout, stderr io.Writer, agent, message string) int {
	_, _ = fmt.Fprintf(stderr, "pr_gate: %s (止めずに通します)\n", message)
	if agent == "agy" {
		emitHookDecision(stdout, agent, "")
	}
	if agent == "claude" {
		return 1
	}
	return 0
}

func runHook(scriptsDir, agent string, stdin io.Reader, stdout, stderr io.Writer) int {
	rawBytes, err := io.ReadAll(stdin)
	if err != nil {
		return failOpen(stdout, stderr, agent, fmt.Sprintf("確かめられませんでした: %v", err))
	}
	raw := strings.ToValidUTF8(string(rawBytes), "\uFFFD")
	var payload any = map[string]any{}
	if strings.TrimSpace(raw) != "" {
		if err := json.Unmarshal([]byte(raw), &payload); err != nil {
			return failOpen(stdout, stderr, agent, fmt.Sprintf("確かめられませんでした: %v", err))
		}
	}
	reason, err := decideHook(scriptsDir, payload, agent)
	if err != nil {
		return failOpen(stdout, stderr, agent, fmt.Sprintf("確かめられませんでした: %v", err))
	}
	emitHookDecision(stdout, agent, reason)
	return 0
}

func hookMain(scriptsDir string, args []string, stdin io.Reader, stdout, stderr io.Writer) int {
	agent := "claude"
	valid := true
	i := 0
	for i < len(args) {
		switch {
		case args[i] == "--agent" && i+1 < len(args):
			agent = args[i+1]
			i += 2
		case strings.HasPrefix(args[i], "--agent="):
			agent = strings.TrimPrefix(args[i], "--agent=")
			i++
		default:
			valid = false
			i = len(args)
		}
	}
	if !valid || !slices.Contains(agents, agent) {
		guess := "claude"
		if slices.Contains(args, "agy") {
			guess = "agy"
		} else if slices.Contains(args, "codex") {
			guess = "codex"
		}
		return failOpen(stdout, stderr, guess, fmt.Sprintf("hook の引数を読めません: %s", strings.Join(args, " ")))
	}
	return runHook(scriptsDir, agent, stdin, stdout, stderr)
}

// --- hook の登録 ---

// earlyExit は登録の command の頭。hook の入力を i に読み、字だけで gh pr create・new・ready でありえないコマンドは、go を
// 起こさずに pass で通す。hook はコマンドを流すたびに起きるので、ふつうのコマンドに go version と go tool の起動を払わせない。
// 止めるかは pr_gate が決めるので、ここは広めに拾う (gh の後ろが英数字でない所と、サブコマンドの字があれば pr_gate へ渡す)。
// 入力の cwd に入る ghq・github は、gh の後ろが英数字なので当たらない。* を 3 つ以上書いた型は長い入力で遅くなるので、1 つずつ見る。
// 大文字の GH・Gh.exe も拾う (Windows は実行ファイルの名前の大文字と小文字を分けない)。
func earlyExit(pass string) string {
	words := make([]string, len(gatedSubcommands))
	for i, sub := range gatedSubcommands {
		words[i] = "*" + sub + "*"
	}
	return fmt.Sprintf(
		`i=$(cat 2>/dev/null); case $i in *[gG][hH][!a-zA-Z0-9_]*) ;; *) %s ;; esac; case $i in %s) ;; *) %s ;; esac; `,
		pass, strings.Join(words, "|"), pass,
	)
}

func buildHookConfig(scriptsDir, agent, settingsPath string) (map[string]any, error) {
	skill, err := skillNameOf(scriptsDir)
	if err != nil {
		return nil, err
	}
	allow := shellQuote(`{"decision":"allow"}`)
	head := earlyExit("exit 0")
	if agent == "agy" {
		head = earlyExit("echo " + allow + "; exit 0")
	}
	var command string
	switch agent {
	case "claude":
		var base string
		if settingsPath != "" {
			abs, absErr := filepath.Abs(settingsPath)
			if absErr != nil {
				return nil, &gateError{msg: absErr.Error()}
			}
			base = filepath.Dir(filepath.Dir(abs))
		} else {
			base, err = toplevelOf(scriptsDir)
			if err != nil {
				return nil, err
			}
		}
		rel, relErr := relativeSlash(scriptsDir, base)
		if relErr != nil {
			return nil, relErr
		}
		command = fmt.Sprintf(
			`%sd="$CLAUDE_PROJECT_DIR"/%s; [ -f "$d/cmd/pr_gate/main.go" ] || exit 0; %s || exit 0; printf '%%s' "$i" | go -C "$d" tool pr_gate hook --agent claude || exit 1`,
			head, shellQuote(rel), goProbe,
		)
	case "codex":
		top, topErr := toplevelOf(scriptsDir)
		if topErr != nil {
			return nil, topErr
		}
		rel, relErr := relativeSlash(scriptsDir, top)
		if relErr != nil {
			return nil, relErr
		}
		command = fmt.Sprintf(
			`%sd="$(git rev-parse --show-toplevel 2>/dev/null)"/%s; [ -f "$d/cmd/pr_gate/main.go" ] || exit 0; %s || exit 0; printf '%%s' "$i" | go -C "$d" tool pr_gate hook --agent codex || exit 0`,
			head, shellQuote(rel), goProbe,
		)
	default: // agy
		var base string
		if settingsPath != "" {
			abs, absErr := filepath.Abs(settingsPath)
			if absErr != nil {
				return nil, &gateError{msg: absErr.Error()}
			}
			base = filepath.Dir(abs)
		} else {
			top, topErr := toplevelOf(scriptsDir)
			if topErr != nil {
				return nil, topErr
			}
			base = filepath.Join(top, ".agents")
		}
		rel, relErr := relativeSlash(scriptsDir, base)
		if relErr != nil {
			return nil, relErr
		}
		command = fmt.Sprintf(
			`%sd=%s; [ -f "$d/cmd/pr_gate/main.go" ] || { echo %s; exit 0; }; %s || { echo %s; exit 0; }; printf '%%s' "$i" | go -C "$d" tool pr_gate hook --agent agy || echo %s`,
			head, shellQuote(rel), allow, goProbe, allow, allow,
		)
	}

	entry := map[string]any{
		"matcher": strings.Join(shellTools[agent], "|"),
		"hooks": []any{
			map[string]any{
				"type":    "command",
				"command": command,
				"timeout": 30,
			},
		},
	}
	if agent == "agy" {
		return map[string]any{skill: map[string]any{"PreToolUse": []any{entry}}}, nil
	}
	return map[string]any{"hooks": map[string]any{"PreToolUse": []any{entry}}}, nil
}

// isOurs はこの skill の pr_gate (新 Go 版または旧 Python 版) を同じ agent で起こす hook か判定する。
func isOurs(hook any, skill, agent string) bool {
	m, ok := hook.(map[string]any)
	if !ok {
		return false
	}
	command, _ := m["command"].(string)
	if !strings.Contains(command, "hook --agent "+agent) {
		return false
	}
	goPathRe := regexp.MustCompile(`(?:^|[/\"'\s=])` + regexp.QuoteMeta(skill) + `/scripts(?:[/\"'\s;]|$)`)
	pyPathRe := regexp.MustCompile(`(?:^|[/\"'\s=])` + regexp.QuoteMeta(skill) + `/scripts/pr_gate\.py`)
	return (goPathRe.MatchString(command) && strings.Contains(command, "pr_gate")) || pyPathRe.MatchString(command)
}

func loadSettings(path string) (map[string]any, error) {
	raw, err := os.ReadFile(path)
	if err != nil {
		if errors.Is(err, os.ErrNotExist) {
			return map[string]any{}, nil
		}
		return nil, &gateError{msg: fmt.Sprintf("%s を JSON として読めません: %v", path, err)}
	}
	trimmed := strings.TrimSpace(string(raw))
	if trimmed == "" {
		return map[string]any{}, nil
	}
	var parsed any
	if err := json.Unmarshal(raw, &parsed); err != nil {
		return nil, &gateError{msg: fmt.Sprintf("%s を JSON として読めません: %v", path, err)}
	}
	obj, ok := parsed.(map[string]any)
	if !ok || obj == nil {
		return nil, &gateError{msg: fmt.Sprintf("%s の中身が JSON の object ではありません", path)}
	}
	return obj, nil
}

type registeredHook struct {
	matcher string
	command string
}

func findRegistered(data map[string]any, skill, agent string) []registeredHook {
	var entries []any
	if agent == "agy" {
		if events, ok := data[skill].(map[string]any); ok {
			entries, _ = events["PreToolUse"].([]any)
		}
	} else {
		if hooks, ok := data["hooks"].(map[string]any); ok {
			entries, _ = hooks["PreToolUse"].([]any)
		}
	}
	var found []registeredHook
	for _, e := range entries {
		entry, ok := e.(map[string]any)
		if !ok {
			continue
		}
		matcherStr := ""
		if mv, hasMatcher := entry["matcher"]; hasMatcher && mv != nil {
			matcherStr = fmt.Sprint(mv)
		}
		hookList, _ := entry["hooks"].([]any)
		for _, h := range hookList {
			hm, ok := h.(map[string]any)
			if !ok {
				continue
			}
			if agent == "agy" || isOurs(hm, skill, agent) {
				cmdStr, _ := hm["command"].(string)
				found = append(found, registeredHook{matcher: matcherStr, command: cmdStr})
			}
		}
	}
	return found
}

func encodePrettyJSON(v any) ([]byte, error) {
	var buf bytes.Buffer
	enc := json.NewEncoder(&buf)
	enc.SetEscapeHTML(false)
	enc.SetIndent("", "  ")
	if err := enc.Encode(v); err != nil {
		return nil, err
	}
	return buf.Bytes(), nil
}

func writeAtomicFile(path string, data []byte) error {
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return err
	}
	tmp := fmt.Sprintf("%s.%d.tmp", path, os.Getpid())
	if err := os.WriteFile(tmp, data, 0o644); err != nil {
		return err
	}
	return os.Rename(tmp, path)
}

func writeHookConfig(scriptsDir, agent, resolvedPath, displayPath string) error {
	skill, err := skillNameOf(scriptsDir)
	if err != nil {
		return err
	}
	config, err := buildHookConfig(scriptsDir, agent, resolvedPath)
	if err != nil {
		return err
	}
	data, err := loadSettings(resolvedPath)
	if err != nil {
		return &gateError{msg: strings.Replace(err.Error(), resolvedPath, displayPath, 1)}
	}
	if agent == "agy" {
		data[skill] = config[skill]
	} else {
		hooksRaw, exists := data["hooks"]
		if !exists || hooksRaw == nil {
			hooksRaw = map[string]any{}
			data["hooks"] = hooksRaw
		}
		hooksObj, ok := hooksRaw.(map[string]any)
		if !ok {
			return &gateError{msg: fmt.Sprintf("%s の hooks が JSON の object ではありません", displayPath)}
		}
		entriesRaw, exists := hooksObj["PreToolUse"]
		if !exists || entriesRaw == nil {
			entriesRaw = []any{}
		}
		entries, ok := entriesRaw.([]any)
		if !ok {
			return &gateError{msg: fmt.Sprintf("%s の hooks.PreToolUse が配列ではありません", displayPath)}
		}
		var kept []any
		for _, e := range entries {
			if entryMap, ok := e.(map[string]any); ok {
				if hookList, ok := entryMap["hooks"].([]any); ok && len(hookList) > 0 {
					var remaining []any
					for _, h := range hookList {
						if !isOurs(h, skill, agent) {
							remaining = append(remaining, h)
						}
					}
					if len(remaining) == 0 {
						continue
					}
					copied := make(map[string]any, len(entryMap))
					for k, v := range entryMap {
						copied[k] = v
					}
					copied["hooks"] = remaining
					kept = append(kept, copied)
					continue
				}
			}
			kept = append(kept, e)
		}
		newPre := config["hooks"].(map[string]any)["PreToolUse"].([]any)
		hooksObj["PreToolUse"] = append(kept, newPre...)
	}

	encoded, err := encodePrettyJSON(data)
	if err != nil {
		return &gateError{msg: fmt.Sprintf("%s に書けません: %v", displayPath, err)}
	}
	if err := writeAtomicFile(resolvedPath, encoded); err != nil {
		return &gateError{msg: fmt.Sprintf("%s に書けません: %v", displayPath, err)}
	}
	return nil
}

func matcherMatches(matcher, tool string) bool {
	if matcher == "" || matcher == "*" {
		return true
	}
	if plainMatcherRe.MatchString(matcher) {
		for _, part := range strings.FieldsFunc(matcher, func(r rune) bool { return r == '|' || r == ',' }) {
			if strings.TrimSpace(part) == tool {
				return true
			}
		}
		return false
	}
	if nonJSRegexRe.MatchString(matcher) {
		return false
	}
	re, err := regexp.Compile(matcher)
	if err != nil {
		return false
	}
	return re.MatchString(tool)
}

func samplePayload(agent, line, project string) map[string]any {
	if agent == "agy" {
		return map[string]any{
			"toolCall": map[string]any{
				"name": "run_command",
				"args": map[string]any{"CommandLine": line},
			},
			"cwd": project,
		}
	}
	return map[string]any{
		"tool_name":  "Bash",
		"tool_input": map[string]any{"command": line},
		"cwd":        project,
	}
}

func runRegisteredCommand(command, project string, env []string, payload map[string]any) (int, string, string) {
	raw, _ := json.Marshal(payload)
	cmd := exec.Command("sh", "-c", command)
	cmd.Dir = project
	cmd.Env = env
	cmd.Stdin = bytes.NewReader(raw)
	var outBuf, errBuf bytes.Buffer
	cmd.Stdout = &outBuf
	cmd.Stderr = &errBuf
	err := cmd.Run()
	code := 0
	if err != nil {
		var ee *exec.ExitError
		if errors.As(err, &ee) {
			code = ee.ExitCode()
		} else {
			code = 127
			errBuf.WriteString(err.Error())
		}
	}
	return code, strings.TrimSpace(outBuf.String()), strings.TrimSpace(errBuf.String())
}

func withEnvOverride(base []string, overrides map[string]string) []string {
	m := make(map[string]string, len(base)+len(overrides))
	for _, kv := range base {
		if k, v, ok := strings.Cut(kv, "="); ok {
			m[k] = v
		}
	}
	for k, v := range overrides {
		m[k] = v
	}
	out := make([]string, 0, len(m))
	for k, v := range m {
		out = append(out, k+"="+v)
	}
	return out
}

// isSilentAllow は、登録の command が黙って通したかを見る (終了コード 0・エラーの出力なし・agy だけは allow の答えを出す)。
func isSilentAllow(agent string, code int, out, errOut string) bool {
	want := ""
	if agent == "agy" {
		want = `{"decision":"allow"}`
	}
	return code == 0 && out == want && errOut == ""
}

func checkWithoutGo(stdout io.Writer, agent, command, project string, env []string, payload map[string]any) bool {
	tmp, err := os.MkdirTemp("", "pr-gate-no-go-*")
	if err != nil {
		return false
	}
	defer func() { _ = os.RemoveAll(tmp) }()

	for _, name := range []string{"go", "python3"} {
		stub := filepath.Join(tmp, name)
		body := fmt.Sprintf("#!/bin/sh\necho '%s stub' >&2\nexit 49\n", name)
		if err := os.WriteFile(stub, []byte(body), 0o755); err != nil {
			return false
		}
	}

	curPath := os.Getenv("PATH")
	newEnv := withEnvOverride(env, map[string]string{
		"PATH": tmp + string(os.PathListSeparator) + curPath,
	})
	code, out, errOut := runRegisteredCommand(command, project, newEnv, payload)
	ok := isSilentAllow(agent, code, out, errOut)
	got := "黙って通す"
	if !ok {
		got = fmt.Sprintf("終了コード %d・出力 %q・エラー %q", code, out, errOut)
	}
	status := "ok"
	suffix := ""
	if !ok {
		status = "NG"
		suffix = " (ほしいのは、go を起こさずに黙って通すこと)"
	}
	_, _ = fmt.Fprintf(stdout, "%s  go が動かないホストで gh pr create -> %s%s\n", status, got, suffix)
	return ok
}

// checkEarlyExit は、gh の字の無いコマンド (ls) を、go を起こさずに黙って通すかを見る。前の版の登録は、コマンドを流すたびに go を起こしていた。
// 頭で落ちた登録も go を起こさないので、終了コードと出力も見る。
func checkEarlyExit(stdout io.Writer, agent, command, project string, env []string) bool {
	tmp, err := os.MkdirTemp("", "pr-gate-early-exit-*")
	if err != nil {
		return false
	}
	defer func() { _ = os.RemoveAll(tmp) }()

	called := filepath.Join(tmp, "called")
	for _, name := range []string{"go", "python3"} {
		body := fmt.Sprintf("#!/bin/sh\n: >%s\nexit 49\n", shellQuote(called))
		if err := os.WriteFile(filepath.Join(tmp, name), []byte(body), 0o755); err != nil {
			return false
		}
	}
	newEnv := withEnvOverride(env, map[string]string{"PATH": tmp + string(os.PathListSeparator) + os.Getenv("PATH")})
	code, out, errOut := runRegisteredCommand(command, project, newEnv, samplePayload(agent, "ls", project))
	if _, err := os.Stat(called); err == nil {
		_, _ = fmt.Fprintln(stdout, "NG  ls で go を起こす (前の版の登録。コマンドを流すたびに待たせるので、hook-config --write で書き直す)")
		return false
	}
	if !isSilentAllow(agent, code, out, errOut) {
		_, _ = fmt.Fprintf(stdout, "NG  ls を黙って通さない -> 終了コード %d・出力 %q・エラー %q (登録の command が頭で落ちているか、別の agent の形)\n", code, out, errOut)
		return false
	}
	_, _ = fmt.Fprintln(stdout, "ok  ls では go を起こさない")
	return true
}

func checkHook(stdout io.Writer, scriptsDir, agent, resolvedSettings, displaySettings string) (int, error) {
	skill, err := skillNameOf(scriptsDir)
	if err != nil {
		return 2, err
	}
	data, err := loadSettings(resolvedSettings)
	if err != nil {
		return 2, &gateError{msg: strings.Replace(err.Error(), resolvedSettings, displaySettings, 1)}
	}
	commands := findRegistered(data, skill, agent)
	if len(commands) == 0 {
		_, _ = fmt.Fprintf(stdout, "%s に、%s の %s の hook が見つかりません (hook-config --write で足す)\n", displaySettings, skill, agent)
		return 1, nil
	}
	absSettings, err := filepath.Abs(resolvedSettings)
	if err != nil {
		return 2, &gateError{msg: err.Error()}
	}
	if r, err := filepath.EvalSymlinks(filepath.Dir(absSettings)); err == nil {
		absSettings = filepath.Join(r, filepath.Base(absSettings))
	}
	project := filepath.Dir(filepath.Dir(absSettings))
	if agent == "agy" {
		project = filepath.Dir(absSettings)
	}
	env := withEnvOverride(os.Environ(), map[string]string{
		"CLAUDE_PROJECT_DIR": project,
		ignoreMarksVar:       "1",
	})
	cases := [][2]string{
		{"gh pr create", "deny"},
		{skipVar + "='確かめ' gh pr create", "allow"},
		{"ls", "allow"},
	}
	failed := 0
	for _, reg := range commands {
		var missed []string
		for _, tool := range matchedTools[agent] {
			if !matcherMatches(reg.matcher, tool) {
				missed = append(missed, tool)
			}
		}
		if len(missed) > 0 {
			failed++
			_, _ = fmt.Fprintf(
				stdout,
				"NG  matcher '%s' が %s に当たりません (hook が起きない。hook-config の出す matcher は '%s')\n",
				reg.matcher, strings.Join(missed, ", "), strings.Join(shellTools[agent], "|"),
			)
		} else {
			_, _ = fmt.Fprintf(stdout, "ok  matcher '%s' が %s に当たる\n", reg.matcher, strings.Join(matchedTools[agent], ", "))
		}
		for _, c := range cases {
			line, want := c[0], c[1]
			code, out, errOut := runRegisteredCommand(reg.command, project, env, samplePayload(agent, line, project))
			var got string
			switch {
			case strings.Contains(out, `"deny"`):
				got = "deny"
			case code == 0 && (out == "" || strings.Contains(out, `"allow"`)):
				got = "allow"
			default:
				got = fmt.Sprintf("落ちた (終了コード %d: %s)", code, errOut)
			}
			ok := got == want
			if !ok {
				failed++
			}
			status := "ok"
			suffix := ""
			if !ok {
				status = "NG"
				suffix = fmt.Sprintf(" (ほしいのは %s)", want)
			}
			_, _ = fmt.Fprintf(stdout, "%s  %s -> %s%s\n", status, line, got, suffix)
		}
		if !checkWithoutGo(stdout, agent, reg.command, project, env, samplePayload(agent, "gh pr create", project)) {
			failed++
		}
		if !checkEarlyExit(stdout, agent, reg.command, project, env) {
			failed++
		}
	}
	if failed > 0 {
		_, _ = fmt.Fprintf(stdout, "%s: hook が狙いどおりに動きません。登録のパス・go を確かめ、hook-config --write で書き直す\n", skill)
		return 1, nil
	}
	_, _ = fmt.Fprintf(stdout, "%s: %s の hook は狙いどおりに動きます\n", skill, displaySettings)
	return 0, nil
}

// --- 印の口 ---

func resolveHere(scriptsDir string) (string, string, string, string, error) {
	skill, err := skillNameOf(scriptsDir)
	if err != nil {
		return "", "", "", "", err
	}
	cwd := resolveCallerCwd(scriptsDir)
	common, ok, err := commonDir(cwd)
	if err != nil {
		return "", "", "", "", err
	}
	if !ok || common == "" {
		return "", "", "", "", &gateError{msg: "git の repo の中で流してください"}
	}
	ownCommon, ownOK, err := commonDir(skillDirOf(scriptsDir))
	if err != nil {
		return "", "", "", "", err
	}
	if !ownOK || common != ownCommon {
		return "", "", "", "", &gateError{msg: fmt.Sprintf("この skill の repo (%s) の中で流してください", skillDirOf(scriptsDir))}
	}
	head, err := commitSHA(cwd, "HEAD")
	if err != nil {
		return "", "", "", "", err
	}
	if head == "" {
		return "", "", "", "", &gateError{msg: "HEAD に commit がありません"}
	}
	return skill, common, head, cwd, nil
}

func pruneOldMarks(dir string) {
	cutoff := time.Now().Add(-time.Duration(keepDays) * 24 * time.Hour)
	entries, err := os.ReadDir(dir)
	if err != nil {
		return
	}
	for _, entry := range entries {
		if entry.IsDir() || !strings.HasSuffix(entry.Name(), ".json") {
			continue
		}
		info, err := entry.Info()
		if err != nil {
			continue
		}
		if info.ModTime().Before(cutoff) {
			_ = os.Remove(filepath.Join(dir, entry.Name()))
		}
	}
}

func runMark(scriptsDir, note string, stdout, stderr io.Writer) (int, error) {
	skill, common, head, cwd, err := resolveHere(scriptsDir)
	if err != nil {
		return 2, err
	}
	statusRaw, ok, err := gitRaw(cwd, "status", "--porcelain", "--untracked-files=normal")
	if err != nil {
		return 2, err
	}
	if !ok {
		return 2, &gateError{msg: "git status を読めません"}
	}
	statusTrimmed := strings.TrimRight(statusRaw, "\r\n")
	var tracked, untracked []string
	if statusTrimmed != "" {
		for _, line := range strings.Split(statusTrimmed, "\n") {
			line = strings.TrimRight(line, "\r")
			if line == "" {
				continue
			}
			if strings.HasPrefix(line, "??") {
				if len(line) > 3 {
					untracked = append(untracked, line[3:])
				}
			} else {
				tracked = append(tracked, line)
			}
		}
	}
	if len(tracked) > 0 {
		_, _ = fmt.Fprintf(
			stderr,
			"%s: commit していない変更があります。commit してから印を付けてください (印は commit に付く):\n%s\n",
			skill, strings.Join(tracked, "\n"),
		)
		return 1, nil
	}
	if len(untracked) > 0 {
		_, _ = fmt.Fprintf(
			stderr,
			"%s: 注意: git が追っていない新しいファイルは、印の commit に入っていません: %s\n",
			skill, strings.Join(untracked, ", "),
		)
	}
	mp := markPath(common, skill, head)
	type markRecord struct {
		Head       string `json:"head"`
		Note       string `json:"note"`
		ReviewedAt string `json:"reviewed_at"`
		Skill      string `json:"skill"`
	}
	rec := markRecord{
		Head:       head,
		Skill:      skill,
		ReviewedAt: time.Now().Format(time.RFC3339),
		Note:       note,
	}
	encoded, err := encodePrettyJSON(rec)
	if err != nil {
		return 2, &gateError{msg: fmt.Sprintf("印を書けません: %v", err)}
	}
	if err := writeAtomicFile(mp, encoded); err != nil {
		return 2, &gateError{msg: fmt.Sprintf("印を書けません: %v", err)}
	}
	pruneOldMarks(filepath.Dir(mp))
	shortHead := head
	if len(shortHead) > 12 {
		shortHead = shortHead[:12]
	}
	_, _ = fmt.Fprintf(stdout, "%s: 印を付けました (%s): %s\n", skill, shortHead, mp)
	return 0, nil
}

func runStatus(scriptsDir string, stdout io.Writer) (int, error) {
	skill, common, head, _, err := resolveHere(scriptsDir)
	if err != nil {
		return 2, err
	}
	mp := markPath(common, skill, head)
	shortHead := head
	if len(shortHead) > 12 {
		shortHead = shortHead[:12]
	}
	if info, err := os.Stat(mp); err == nil && !info.IsDir() {
		_, _ = fmt.Fprintf(stdout, "%s: 印があります (%s): %s\n", skill, shortHead, mp)
		return 0, nil
	}
	_, _ = fmt.Fprintf(stdout, "%s: 印がありません (%s)\n", skill, shortHead)
	return 1, nil
}

func printUsage(w io.Writer) {
	_, _ = fmt.Fprintln(w, "usage: pr_gate <hook|hook-config|check-hook|mark|status> [options]")
}

func runMain(argv []string, stdin io.Reader, stdout, stderr io.Writer) int {
	scriptsDir := locateScriptsDir()
	if len(argv) > 0 && argv[0] == "hook" {
		return hookMain(scriptsDir, argv[1:], stdin, stdout, stderr)
	}
	if len(argv) == 0 {
		printUsage(stderr)
		return 2
	}
	if argv[0] == "-h" || argv[0] == "--help" {
		printUsage(stdout)
		return 0
	}

	subcmd := argv[0]
	rest := argv[1:]

	switch subcmd {
	case "hook-config":
		var agent, writePath string
		for i := 0; i < len(rest); i++ {
			switch {
			case rest[i] == "-h" || rest[i] == "--help":
				printUsage(stdout)
				return 0
			case rest[i] == "--agent" && i+1 < len(rest):
				i++
				agent = rest[i]
			case strings.HasPrefix(rest[i], "--agent="):
				agent = strings.TrimPrefix(rest[i], "--agent=")
			case rest[i] == "--write" && i+1 < len(rest):
				i++
				writePath = rest[i]
			case strings.HasPrefix(rest[i], "--write="):
				writePath = strings.TrimPrefix(rest[i], "--write=")
			default:
				_, _ = fmt.Fprintf(stderr, "pr_gate: 知らない引数です: %s\n", rest[i])
				return 2
			}
		}
		if !slices.Contains(agents, agent) {
			_, _ = fmt.Fprintln(stderr, "pr_gate: --agent には claude・codex・agy のどれかを渡してください")
			return 2
		}
		if writePath != "" {
			resolved := resolvePathFromCaller(scriptsDir, writePath)
			if err := writeHookConfig(scriptsDir, agent, resolved, writePath); err != nil {
				_, _ = fmt.Fprintf(stderr, "pr_gate: %v\n", err)
				return 2
			}
			_, _ = fmt.Fprintf(stdout, "%s に %s の hook を書きました\n", writePath, agent)
			return 0
		}
		cfg, err := buildHookConfig(scriptsDir, agent, "")
		if err != nil {
			_, _ = fmt.Fprintf(stderr, "pr_gate: %v\n", err)
			return 2
		}
		encoded, err := encodePrettyJSON(cfg)
		if err != nil {
			_, _ = fmt.Fprintf(stderr, "pr_gate: %v\n", err)
			return 2
		}
		_, _ = stdout.Write(encoded)
		return 0

	case "check-hook":
		var agent, settingsPath string
		for i := 0; i < len(rest); i++ {
			switch {
			case rest[i] == "-h" || rest[i] == "--help":
				printUsage(stdout)
				return 0
			case rest[i] == "--agent" && i+1 < len(rest):
				i++
				agent = rest[i]
			case strings.HasPrefix(rest[i], "--agent="):
				agent = strings.TrimPrefix(rest[i], "--agent=")
			case rest[i] == "--settings" && i+1 < len(rest):
				i++
				settingsPath = rest[i]
			case strings.HasPrefix(rest[i], "--settings="):
				settingsPath = strings.TrimPrefix(rest[i], "--settings=")
			default:
				_, _ = fmt.Fprintf(stderr, "pr_gate: 知らない引数です: %s\n", rest[i])
				return 2
			}
		}
		if !slices.Contains(agents, agent) || settingsPath == "" {
			_, _ = fmt.Fprintln(stderr, "pr_gate: check-hook には --agent claude|codex|agy と --settings <ファイル> が要ります")
			return 2
		}
		resolved := resolvePathFromCaller(scriptsDir, settingsPath)
		code, err := checkHook(stdout, scriptsDir, agent, resolved, settingsPath)
		if err != nil {
			_, _ = fmt.Fprintf(stderr, "pr_gate: %v\n", err)
			return 2
		}
		return code

	case "mark":
		var note string
		for i := 0; i < len(rest); i++ {
			switch {
			case rest[i] == "-h" || rest[i] == "--help":
				printUsage(stdout)
				return 0
			case rest[i] == "--note" && i+1 < len(rest):
				i++
				note = rest[i]
			case strings.HasPrefix(rest[i], "--note="):
				note = strings.TrimPrefix(rest[i], "--note=")
			default:
				_, _ = fmt.Fprintf(stderr, "pr_gate: 知らない引数です: %s\n", rest[i])
				return 2
			}
		}
		code, err := runMark(scriptsDir, note, stdout, stderr)
		if err != nil {
			_, _ = fmt.Fprintf(stderr, "pr_gate: %v\n", err)
			return 2
		}
		return code

	case "status":
		if len(rest) > 0 {
			if rest[0] == "-h" || rest[0] == "--help" {
				printUsage(stdout)
				return 0
			}
			_, _ = fmt.Fprintf(stderr, "pr_gate: 知らない引数です: %s\n", rest[0])
			return 2
		}
		code, err := runStatus(scriptsDir, stdout)
		if err != nil {
			_, _ = fmt.Fprintf(stderr, "pr_gate: %v\n", err)
			return 2
		}
		return code

	default:
		printUsage(stderr)
		return 2
	}
}

func main() {
	os.Exit(runMain(os.Args[1:], os.Stdin, os.Stdout, os.Stderr))
}
