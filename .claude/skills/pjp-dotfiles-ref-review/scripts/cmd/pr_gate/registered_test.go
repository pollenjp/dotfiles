// 3 つのエージェントの設定に登録した hook の command を、登録した形のまま、この repo の HEAD に流す。
//
// ## 確かめること
//
//   - 打ち方を変えた gh pr create・new・ready (代入・-R・重ねた空白・タブ・行の続き・パスつき・bash -c・PowerShell の書き方) を止める。
//     登録の頭は字だけを見て go を起こすかを決めるので、そこで見落とすと、門が黙って開く
//   - REF_REVIEW_SKIP のある gh pr create と、ほかのコマンドは、エージェントごとの答えの形で黙って通す (Claude Code・Codex は何も出さず、
//     agy は allow だけを出す)
//   - go を起こすのは gh pr create のときだけ。入力の cwd に入る ghq・github や、new の字だけでは起こさない。go が動かない PC では、
//     gh pr create も黙って通す
package main

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

type registration struct {
	agent   string
	project string
	command string
}

func registrations(t *testing.T) []registration {
	t.Helper()
	scripts := locateScriptsDir()
	skill, err := skillNameOf(scripts)
	if err != nil {
		t.Fatal(err)
	}
	top, err := toplevelOf(scripts)
	if err != nil {
		t.Fatal(err)
	}
	var out []registration
	for _, r := range []struct{ agent, settings, project string }{
		{"claude", ".claude/settings.json", top},
		{"agy", ".agents/hooks.json", filepath.Join(top, ".agents")},
		{"codex", ".codex/hooks.json", top},
	} {
		data, err := loadSettings(filepath.Join(top, filepath.FromSlash(r.settings)))
		if err != nil {
			t.Fatal(err)
		}
		hooks := findRegistered(data, skill, r.agent)
		if len(hooks) != 1 {
			t.Fatalf("%s の %s の hook が 1 つでない: %d", r.settings, skill, len(hooks))
		}
		out = append(out, registration{agent: r.agent, project: r.project, command: hooks[0].command})
	}
	return out
}

// env は登録の command を流す環境 (印のある HEAD でも止める側を確かめる)。
func (r registration) env(extra map[string]string) []string {
	base := withEnvOverride(os.Environ(), map[string]string{"CLAUDE_PROJECT_DIR": r.project, ignoreMarksVar: "1"})
	return withEnvOverride(base, extra)
}

func TestRegisteredHooks(t *testing.T) {
	deny := []string{
		"gh pr create",
		"gh pr new --title x",
		"gh pr ready",
		"GH_DEBUG=1 gh  -R o/r  pr  create",
		"git status && gh pr create",
		"git status; '/usr/bin/gh' pr ready",
		"gh \\\n  pr create",
		"echo x\n\tgh\tpr\tcreate",
		"bash -c 'gh pr create'",
		"$env:GH_DEBUG='1'; Gh.exe pr create",
	}
	allow := []string{
		skipVar + "='確かめ' gh pr create",
		"gh pr view 1",
		"ls",
	}
	for _, r := range registrations(t) {
		t.Run(r.agent, func(t *testing.T) {
			t.Parallel()
			for _, line := range deny {
				code, out, errOut := runRegisteredCommand(r.command, r.project, r.env(nil), samplePayload(r.agent, line, r.project))
				if code != 0 || !strings.Contains(out, `"deny"`) {
					t.Errorf("%q を止めない: 終了コード %d・出力 %q・エラー %q", line, code, out, errOut)
				}
			}
			for _, line := range allow {
				code, out, errOut := runRegisteredCommand(r.command, r.project, r.env(nil), samplePayload(r.agent, line, r.project))
				if !isSilentAllow(r.agent, code, out, errOut) {
					t.Errorf("%q を黙って通さない: 終了コード %d・出力 %q・エラー %q", line, code, out, errOut)
				}
			}
		})
	}
}

func TestGoIsStartedOnlyForPRCommands(t *testing.T) {
	for _, r := range registrations(t) {
		t.Run(r.agent, func(t *testing.T) {
			t.Parallel()
			// 呼ばれたら印のファイルを作り、0 でない値で終わる go (Go の動かない PC の形)
			dir := t.TempDir()
			called := filepath.Join(dir, "called")
			stub := fmt.Sprintf("#!/bin/sh\n: >%s\necho 'go stub' >&2\nexit 49\n", shellQuote(called))
			if err := os.WriteFile(filepath.Join(dir, "go"), []byte(stub), 0o755); err != nil {
				t.Fatal(err)
			}
			env := r.env(map[string]string{"PATH": dir + string(os.PathListSeparator) + os.Getenv("PATH")})
			for _, line := range []string{"ls", "cat ~/ghq/github.com/o/new.md", "gh pr view 1", "gh pr create"} {
				payload := samplePayload(r.agent, line, r.project)
				payload["cwd"] = "/home/u/ghq/github.com/o/r"
				code, out, errOut := runRegisteredCommand(r.command, r.project, env, payload)
				if !isSilentAllow(r.agent, code, out, errOut) {
					t.Errorf("%q を黙って通さない: 終了コード %d・出力 %q・エラー %q", line, code, out, errOut)
				}
				_, err := os.Stat(called)
				if started := err == nil; started != (line == "gh pr create") {
					t.Errorf("%q で go を起こした: %t", line, started)
				}
				if err := os.RemoveAll(called); err != nil {
					t.Fatal(err)
				}
			}
		})
	}
}
