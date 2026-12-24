// check_ifchange を、一時的な git の repo で確かめる (雛形の置き場 agent-skills の pjp-ref-review-builder の試験の写し)。
//
// ## 確かめること
//
//   - 印の書き方: 言語ごとのコメントの組は通す。コメントの外・文の中の印、名前の無い塊・重なった名前・入れ子・閉じていない塊、無い相手・
//     指し返さない相手・自分を指す相手・repo の外を指すパスは、行を出して落とす。CRLF・BOM・色の設定・git が binary と見るファイルでも読む
//   - 数えないもの: ほかの頭の名前、頭の名前の一部に当たる字、<name> の置き字、.gitignore で外したファイル。追っていない新しいファイルは数える
//   - 片方だけの変更 (--base): 塊の中の字を変えたのに相手を変えていないものを落とす。印の行だけの変更・塊の移動・印を動かして広げる狭める・
//     塊の外の変更・ファイルの名前替えは通す。足した塊・消した塊も見る。比べる始まりは base との分かれ目
//   - commit の message の行の頭の NO_IFTTT=<わけ> で飛ばし、飛ばしたものを出す (行の途中のものは数えない)
//   - 使い方の誤り (repo の外・空の --base・無い --base・形の違う --name) は終了コード 2
package main

import (
	"bytes"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

type testRepo struct {
	t    *testing.T
	root string
}

func newTestRepo(t *testing.T) *testRepo {
	t.Helper()
	tmp, err := filepath.EvalSymlinks(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	for _, kv := range os.Environ() {
		if k, _, _ := strings.Cut(kv, "="); strings.HasPrefix(k, "GIT_") {
			t.Setenv(k, "")
			if err := os.Unsetenv(k); err != nil {
				t.Fatal(err)
			}
		}
	}
	// 流す人の設定 (署名・既定の branch・色) に左右されないようにする
	config := filepath.Join(tmp, "gitconfig")
	text := "[user]\n\tname = test\n\temail = test@example.com\n[init]\n\tdefaultBranch = main\n[commit]\n\tgpgsign = false\n"
	if err := os.WriteFile(config, []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
	t.Setenv("GIT_CONFIG_GLOBAL", config)
	t.Setenv("GIT_CONFIG_NOSYSTEM", "1")
	r := &testRepo{t: t, root: filepath.Join(tmp, "repo")}
	if err := os.Mkdir(r.root, 0o755); err != nil {
		t.Fatal(err)
	}
	r.git("init", "-q")
	return r
}

func (r *testRepo) git(args ...string) {
	r.t.Helper()
	cmd := exec.Command("git", args...)
	cmd.Dir = r.root
	if out, err := cmd.CombinedOutput(); err != nil {
		r.t.Fatalf("git %s: %v\n%s", strings.Join(args, " "), err, out)
	}
}

func (r *testRepo) write(rel, content string) {
	r.t.Helper()
	full := filepath.Join(r.root, filepath.FromSlash(rel))
	if err := os.MkdirAll(filepath.Dir(full), 0o755); err != nil {
		r.t.Fatal(err)
	}
	if err := os.WriteFile(full, []byte(content), 0o600); err != nil {
		r.t.Fatal(err)
	}
}

func (r *testRepo) edit(rel, before, after string) {
	r.t.Helper()
	raw, err := os.ReadFile(filepath.Join(r.root, filepath.FromSlash(rel)))
	if err != nil {
		r.t.Fatal(err)
	}
	if !strings.Contains(string(raw), before) {
		r.t.Fatalf("%s に %q が無い", rel, before)
	}
	r.write(rel, strings.ReplaceAll(string(raw), before, after))
}

func (r *testRepo) commit(message string) {
	r.t.Helper()
	r.git("add", "-A")
	r.git("commit", "-q", "-m", message)
}

// check は repo の中で流した終了コードと出力。
func (r *testRepo) check(args ...string) (int, string) {
	return checkIn(r.t, r.root, args...)
}

func checkIn(t *testing.T, dir string, args ...string) (int, string) {
	t.Helper()
	t.Setenv("REF_REVIEW_CWD", dir)
	var out bytes.Buffer
	code := runMain(args, &out, &out)
	return code, out.String()
}

func (r *testRepo) passes(args ...string) string {
	r.t.Helper()
	code, out := r.check(args...)
	if code != 0 || !strings.HasSuffix(out, "check_ifchange: 通る\n") {
		r.t.Fatalf("通らない (終了コード %d):\n%s", code, out)
	}
	return out
}

func (r *testRepo) fails(args []string, wants ...string) {
	r.t.Helper()
	code, out := r.check(args...)
	if code != 1 {
		r.t.Fatalf("終了コードが 1 でない (%d):\n%s", code, out)
	}
	for _, want := range wants {
		if !strings.Contains(out, want) {
			r.t.Errorf("%q が出ない:\n%s", want, out)
		}
	}
}

// ifChange・thenChange は印の 1 行。この試験のファイル自身に印の形の行を書かない (検査が印として読む)。
func ifChange(open, block, end string) string {
	return fmt.Sprintf("%s%s.LINT.IfChange(%s)%s\n", open, Name, block, end)
}

func thenChange(open, targets, end string) string {
	return fmt.Sprintf("%s%s.LINT.ThenChange(%s)%s\n", open, Name, targets, end)
}

func pair(open, block, targets, body, end string) string {
	return ifChange(open, block, end) + body + "\n" + thenChange(open, targets, end)
}

func TestPairsAcrossLanguagesPass(t *testing.T) {
	r := newTestRepo(t)
	r.write("src/kind.rs", "enum Kind {}\n"+pair("// ", "kind", "scripts/read.go:kind, docs/kinds.md:kind", "A,", ""))
	r.write("scripts/read.go", pair("// ", "kind", "src/kind.rs:kind", "x", ""))
	r.write("docs/kinds.md", "# Kinds\n\n"+pair("<!-- ", "kind", "src/kind.rs:kind", "| a |", " -->"))
	r.write("web/index.html", pair("<!--", "label", "web/app.css:label", "<p>a</p>", "-->"))
	r.write("web/app.css", pair("/* ", "label", "web/index.html:label", "p {}", " */"))
	r.write("db/schema.sql", pair("--", "cols", "conf/app.ini:cols", "CREATE TABLE t (a int);", ""))
	r.write("conf/app.ini", pair("; ", "cols", "db/schema.sql:cols", "a = 1", ""))
	r.commit("pairs")
	out := r.passes("--list")
	for _, want := range []string{
		"印のあるファイル 7・塊 7",
		"src/kind.rs:2: IfChange(kind) -> scripts/read.go:kind, docs/kinds.md:kind",
	} {
		if !strings.Contains(out, want) {
			t.Errorf("%q が出ない:\n%s", want, out)
		}
	}
}

func TestOtherNamesAndPlaceholdersAreIgnored(t *testing.T) {
	r := newTestRepo(t)
	r.write("docs/rules.md", "印は `<name>.LINT.IfChange(<塊の名前>)` と書く。\n\n// <name>.LINT.ThenChange(src/a.rs:kind)\n")
	r.write("vendor/lib.cc", "// LINT.IfChange\nint a;\n// LINT.ThenChange(//other/file.cc)\n")
	r.write("src/b.sh", "# other.LINT.IfChange(x)\n# x-"+Name+".LINT.IfChange(y)\nmsg='x"+Name+".LINT.ThenChange'\n")
	r.commit("ignored")
	if out := r.passes(); !strings.Contains(out, "印のあるファイル 0・塊 0") {
		t.Errorf("印を数えた:\n%s", out)
	}
}

func TestMarkerShapeProblems(t *testing.T) {
	r := newTestRepo(t)
	r.write("docs/rules.md", "印は `"+Name+".LINT.IfChange(kind)` と書く。\n")
	r.write("src/a.rs", "let a = 1; "+ifChange("// ", "a", ""))
	r.write("src/b.css", ifChange("/* ", "b", ""))
	r.commit("bad")
	r.fails(nil,
		"docs/rules.md:1: ",
		"src/a.rs:1: ",
		"<name> の置き字",
		"src/b.css:1: コメント /* … */ は印と同じ行で閉じます",
	)
}

func TestStructureProblems(t *testing.T) {
	r := newTestRepo(t)
	sh := func(block, targets string) string { return pair("# ", block, targets, "x", "") }
	r.write("a.sh", sh("", "b.sh:b"))
	r.write("b.sh", ifChange("# ", "b", "")+"x\n")
	r.write("c.sh", thenChange("# ", "a.sh:a", ""))
	r.write("d.sh", ifChange("# ", "d", "")+sh("e", "b.sh:b")+sh("f", "b.sh:b")+sh("f", "b.sh:b"))
	r.write("e.sh", sh("g", "missing.sh:g")+sh("h", "b.sh:nope")+sh("i", "e.sh:i, b.sh:b")+
		sh("j", `b.sh, /abs.sh:x, ../up.sh:x, sub\win.sh:x`)+sh("k", ""))
	r.commit("problems")
	r.fails(nil,
		"a.sh:1: IfChange(<塊の名前>) には名前を付けます",
		"b.sh:1: IfChange を ThenChange(…) で閉じていません",
		"c.sh:1: ThenChange の前に、対になる IfChange(<塊の名前>) がありません",
		"d.sh:2: 塊は入れ子にしません (1 行目の IfChange を ThenChange で閉じていない)",
		"d.sh:8: 塊の名前 f は、同じファイルの 5 行目でも使っています",
		"e.sh:3: ThenChange の相手 missing.sh がありません",
		"e.sh:6: ThenChange の相手 b.sh に IfChange(nope) がありません",
		"e.sh:9: ThenChange の相手に、自分の塊 (e.sh:i) を書きません",
		"ThenChange の相手 'b.sh' は <パス>:<塊の名前> の形で書きます",
		"ThenChange の相手のパス '/abs.sh' は、repo の root からの相対パス",
		"ThenChange の相手のパス '../up.sh'",
		`ThenChange の相手のパス 'sub\win.sh'`,
		"e.sh:15: ThenChange(<パス>:<塊の名前>, …) に相手を書きます",
	)
}

func TestPartnersMustPointBack(t *testing.T) {
	r := newTestRepo(t)
	r.write("a.sh", pair("# ", "a", "b.sh:b", "x", ""))
	r.write("b.sh", pair("# ", "b", "c.sh:c", "x", ""))
	r.write("c.sh", pair("# ", "c", "b.sh:b", "x", ""))
	r.fails(nil, "a.sh:3: 相手 b.sh:b の ThenChange に a.sh:a がありません (組の塊は互いを指す)")
}

func TestFilesAreReadWhateverTheSettings(t *testing.T) {
	r := newTestRepo(t)
	r.git("config", "color.ui", "always")
	r.git("config", "color.grep", "always")
	crlf := func(s string) string { return strings.ReplaceAll(s, "\n", "\r\n") }
	r.write("win/setup.ps1", "\uFEFF"+crlf(pair("# ", "port", "win/app.ini:port", "x", "")))
	r.write("win/app.ini", crlf(pair("; ", "port", "win/setup.ps1:port", "x", "")))
	r.write(".gitattributes", "*.lock -diff\n")
	r.write("deps.lock", pair("# ", "deps", "new/a.sh:deps", "x", ""))
	r.commit("files")
	// 追っていない新しいファイルも読む。.gitignore で外したものは読まない
	r.write("new/a.sh", pair("# ", "deps", "deps.lock:deps", "x", ""))
	r.write(".gitignore", "ignored/\n")
	r.write("ignored/c.sh", pair("# ", "c", "nowhere.sh:c", "x", ""))
	if out := r.passes(); !strings.Contains(out, "印のあるファイル 4・塊 4") {
		t.Errorf("数が違う:\n%s", out)
	}
}

func TestUsageErrors(t *testing.T) {
	r := newTestRepo(t)
	r.write("a.txt", "a\n")
	r.commit("a")
	for _, c := range []struct {
		dir  string
		args []string
		want string
	}{
		{filepath.Dir(r.root), nil, "git の repo の中で流してください"},
		{r.root, []string{"--base", " "}, "--base が空です"},
		{r.root, []string{"--base", "no-such-branch"}, "merge-base"},
		{r.root, []string{"--name", "bad name"}, "英数字"},
		{r.root, []string{"--nope"}, "知らない引数です: --nope"},
	} {
		if code, out := checkIn(t, c.dir, c.args...); code != 2 || !strings.Contains(out, c.want) {
			t.Errorf("%q: 終了コード %d\n%s", c.args, code, out)
		}
	}
	r.write("a.sh", "# short.LINT.IfChange(a)\nx\n# short.LINT.ThenChange(a.sh:b)\n")
	r.fails([]string{"--name", "short"}, "a.sh:3: ThenChange の相手 a.sh に IfChange(b) がありません")
}

// newDiffRepo は、src/kind.rs と scripts/read.sh の組を main に置き、topic に移った repo。
func newDiffRepo(t *testing.T) *testRepo {
	t.Helper()
	r := newTestRepo(t)
	r.write("src/kind.rs", "fn a() {}\n"+pair("// ", "kind", "scripts/read.sh:kind", "A,\nB,", "")+"fn z() {}\n")
	r.write("scripts/read.sh", "set -e\n"+pair("# ", "kind", "src/kind.rs:kind", "KINDS='A B'", ""))
	r.commit("base")
	r.git("switch", "-q", "-c", "topic")
	return r
}

func TestDiff(t *testing.T) {
	base := []string{"--base", "main"}
	oneSide := "src/kind.rs:2: IfChange(kind) の中を変えたのに、ThenChange の相手 scripts/read.sh の IfChange(kind) を変えていません"
	addC := func(r *testRepo) { r.edit("src/kind.rs", "B,", "B,\nC,") }

	for _, c := range []struct {
		name    string
		change  func(r *testRepo)
		message string
		fails   []string
	}{
		{"片方だけ", addC, "add C", []string{oneSide}},
		{"両方", func(r *testRepo) {
			addC(r)
			r.edit("scripts/read.sh", "'A B'", "'A B C'")
		}, "add C", nil},
		{"塊の外だけ", func(r *testRepo) {
			r.edit("src/kind.rs", "fn z() {}", "fn z() { 1 }")
			r.edit("scripts/read.sh", "set -e", "set -eu")
		}, "outside", nil},
		{"行の途中の NO_IFTTT", addC, "add C (逃がすなら NO_IFTTT=<わけ> と書く)", []string{oneSide}},
		{"印の行だけ", func(r *testRepo) {
			r.write("docs/kinds.md", pair("<!-- ", "kind", "src/kind.rs:kind", "| A | B |", " -->"))
			r.edit("src/kind.rs", "(scripts/read.sh:kind)", "(scripts/read.sh:kind, docs/kinds.md:kind)")
		}, "add docs to the pair", nil},
		{"足した塊", func(r *testRepo) {
			r.write("web/app.js", pair("// ", "kind", "src/kind.rs:kind", "const KINDS = ['A', 'B'];", ""))
		}, "new reader", []string{"web/app.js:1: IfChange(kind) の中を変えたのに、ThenChange の相手 src/kind.rs の IfChange(kind) を変えていません"}},
		{"塊と相手の印を消す", func(r *testRepo) {
			r.write("scripts/read.sh", "set -e\n")
			r.write("src/kind.rs", "fn a() {}\nA,\nB,\nfn z() {}\n")
		}, "drop the pair", nil},
		{"片方の塊だけを消す", func(r *testRepo) {
			r.write("scripts/read.sh", "set -e\n")
		}, "drop the reader", []string{
			"src/kind.rs:5: ThenChange の相手 scripts/read.sh に IfChange(kind) がありません",
			"scripts/read.sh:2 (消した塊): IfChange(kind) の中を変えたのに、ThenChange の相手 src/kind.rs の IfChange(kind)",
		}},
		{"塊をファイルの中で動かす", func(r *testRepo) {
			r.write("src/kind.rs", "fn a() {}\nfn z() {}\n"+pair("// ", "kind", "scripts/read.sh:kind", "A,\nB,", ""))
		}, "move the block down", nil},
		{"塊を広げる", func(r *testRepo) {
			r.write("src/kind.rs", "fn a() {}\n"+pair("// ", "kind", "scripts/read.sh:kind", "A,\nB,\nfn z() {}", ""))
		}, "widen", nil},
		{"塊を狭める", func(r *testRepo) {
			r.write("src/kind.rs", "fn a() {}\nA,\n"+pair("// ", "kind", "scripts/read.sh:kind", "B,", "")+"fn z() {}\n")
		}, "narrow", nil},
		{"ファイルを動かして相手を直す", func(r *testRepo) {
			r.write("tools/keep", "")
			r.git("mv", "scripts/read.sh", "tools/read.sh")
			r.edit("src/kind.rs", "(scripts/read.sh:kind)", "(tools/read.sh:kind)")
		}, "move", nil},
		{"改ページの行があっても行の番号がずれない", func(r *testRepo) {
			r.write("scripts/read.sh", "set -e\n\f\n"+pair("# ", "kind", "src/kind.rs:kind", "KINDS='A B C'", ""))
		}, "form feed", []string{"scripts/read.sh:3: IfChange(kind) の中を変えたのに"}},
	} {
		t.Run(c.name, func(t *testing.T) {
			r := newDiffRepo(t)
			// 差分の見せ方の設定に左右されない
			r.git("config", "diff.interHunkContext", "10")
			r.git("config", "diff.noprefix", "true")
			c.change(r)
			r.commit(c.message)
			if c.fails == nil {
				r.passes(base...)
			} else {
				r.fails(base, c.fails...)
			}
		})
	}

	t.Run("行の頭の NO_IFTTT", func(t *testing.T) {
		r := newDiffRepo(t)
		addC(r)
		r.commit("add C\n\nNO_IFTTT=read.sh は C を読まなくてよい")
		out := r.passes(base...)
		for _, want := range []string{
			"NO_IFTTT で片方だけの変更の検査を飛ばす: read.sh は C を読まなくてよい",
			"(飛ばした) src/kind.rs:2",
		} {
			if !strings.Contains(out, want) {
				t.Errorf("%q が出ない:\n%s", want, out)
			}
		}
	})

	t.Run("base が先へ進んでも分かれ目から比べる", func(t *testing.T) {
		r := newDiffRepo(t)
		addC(r)
		r.edit("scripts/read.sh", "'A B'", "'A B C'")
		r.commit("add C on topic")
		r.git("switch", "-q", "main")
		r.edit("src/kind.rs", "A,", "A0,")
		r.commit("main moves on\n\nNO_IFTTT=main の変更")
		r.git("switch", "-q", "topic")
		if out := r.passes(base...); strings.Contains(out, "NO_IFTTT") || !strings.Contains(out, "中を変えた塊 2\n") {
			t.Errorf("main の変更を数えた:\n%s", out)
		}
	})
}
