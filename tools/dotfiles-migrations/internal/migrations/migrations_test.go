package migrations

import (
	"bytes"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

func runGit(t *testing.T, dir string, args ...string) string {
	t.Helper()
	cmd := exec.Command("git", append([]string{"-C", dir}, args...)...)
	cmd.Env = append(os.Environ(),
		"GIT_CONFIG_NOSYSTEM=1",
		"GIT_CONFIG_GLOBAL=/dev/null",
		"GIT_AUTHOR_NAME=tester",
		"GIT_AUTHOR_EMAIL=tester@example.test",
		"GIT_COMMITTER_NAME=tester",
		"GIT_COMMITTER_EMAIL=tester@example.test",
	)
	out, err := cmd.CombinedOutput()
	if err != nil {
		t.Fatalf("git %v failed: %v\n%s", args, err, string(out))
	}
	return strings.TrimSpace(string(out))
}

func writeFile(t *testing.T, path, content string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(content), 0o644); err != nil {
		t.Fatal(err)
	}
}

func TestParseMigrationFileValidAndInvalid(t *testing.T) {
	validInline := `---
id: 20261226-hub-reinit
title: ハブ設定を更新する
os: [linux, wsl, macos]
phase: post-apply
mode: auto
introduced_in: 1.27.0
condition: "~/h/.git が存在する"
---

## 手順

` + "```sh\npjp hub init\n```" + "\n"

	m, err := ParseMigrationFile("migrations/20261226-hub-reinit.md", []byte(validInline))
	if err != nil {
		t.Fatalf("unexpected error: %v", err)
	}
	if m.ID != "20261226-hub-reinit" || m.Phase != "post-apply" || m.Mode != "auto" || m.IntroducedIn != "1.27.0" {
		t.Fatalf("unexpected parsed migration: %+v", m)
	}
	if len(m.OS) != 3 || m.OS[0] != "linux" || m.OS[2] != "macos" {
		t.Fatalf("unexpected OS slice: %v", m.OS)
	}

	validBlock := "---\nid: 20261226-stop-app\ntitle: 'アプリ停止: 事前確認'\nos:\n  - windows\nphase: pre-apply\nmode: manual\nblocking: true\n---\n\n手動で停止してください。\n"
	m2, err := ParseMigrationFile("migrations/20261226-stop-app.md", []byte(validBlock))
	if err != nil {
		t.Fatalf("unexpected error for block YAML: %v", err)
	}
	if !m2.Blocking || m2.Title != "アプリ停止: 事前確認" || len(m2.OS) != 1 || m2.OS[0] != "windows" {
		t.Fatalf("unexpected block parsed migration: %+v", m2)
	}

	cases := []struct {
		name    string
		path    string
		content string
		wantErr string
	}{
		{
			name:    "bad filename date",
			path:    "migrations/20260230-bad-date.md",
			content: "---\nid: 20260230-bad-date\ntitle: x\nos: [linux]\nphase: post-apply\nmode: auto\n---\nbody\n",
			wantErr: "暦日として不正",
		},
		{
			name:    "bad filename uppercase",
			path:    "migrations/20261226-BadSlug.md",
			content: "---\nid: 20261226-BadSlug\ntitle: x\nos: [linux]\nphase: post-apply\nmode: auto\n---\nbody\n",
			wantErr: "ファイル名が不正",
		},
		{
			name:    "id mismatch",
			path:    "migrations/20261226-alpha.md",
			content: "---\nid: 20261226-beta\ntitle: x\nos: [linux]\nphase: post-apply\nmode: auto\n---\nbody\n",
			wantErr: "一致しません",
		},
		{
			name:    "unknown key",
			path:    "migrations/20261226-alpha.md",
			content: "---\nid: 20261226-alpha\ntitle: x\nos: [linux]\nphase: post-apply\nmode: auto\nunknown_field: yes\n---\nbody\n",
			wantErr: "未知の frontmatter キー",
		},
		{
			name:    "blocking on post-apply",
			path:    "migrations/20261226-alpha.md",
			content: "---\nid: 20261226-alpha\ntitle: x\nos: [linux]\nphase: post-apply\nmode: manual\nblocking: true\n---\nbody\n",
			wantErr: "blocking: true",
		},
		{
			name:    "blocking on auto",
			path:    "migrations/20261226-alpha.md",
			content: "---\nid: 20261226-alpha\ntitle: x\nos: [linux]\nphase: pre-apply\nmode: auto\nblocking: true\n---\nbody\n",
			wantErr: "blocking: true",
		},
		{
			name:    "invalid semver introduced_in",
			path:    "migrations/20261226-alpha.md",
			content: "---\nid: 20261226-alpha\ntitle: x\nos: [linux]\nphase: post-apply\nmode: auto\nintroduced_in: v1.2.3\n---\nbody\n",
			wantErr: "SemVer",
		},
		{
			name:    "invalid os",
			path:    "migrations/20261226-alpha.md",
			content: "---\nid: 20261226-alpha\ntitle: x\nos: [freebsd]\nphase: post-apply\nmode: auto\n---\nbody\n",
			wantErr: "os に不正な値",
		},
		{
			name:    "duplicate os",
			path:    "migrations/20261226-alpha.md",
			content: "---\nid: 20261226-alpha\ntitle: x\nos: [linux, linux]\nphase: post-apply\nmode: auto\n---\nbody\n",
			wantErr: "重複",
		},
		{
			name:    "empty body",
			path:    "migrations/20261226-alpha.md",
			content: "---\nid: 20261226-alpha\ntitle: x\nos: [linux]\nphase: post-apply\nmode: auto\n---\n   \n",
			wantErr: "本文が空",
		},
	}

	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			_, err := ParseMigrationFile(tc.path, []byte(tc.content))
			if err == nil {
				t.Fatalf("expected error containing %q, got nil", tc.wantErr)
			}
			if !strings.Contains(err.Error(), tc.wantErr) {
				t.Fatalf("expected error containing %q, got: %v", tc.wantErr, err)
			}
		})
	}
}

func TestLoadAllZeroMigrationsSucceeds(t *testing.T) {
	dir := t.TempDir()
	// migrations/ が無くても 0 件成功
	migs, errs := LoadAll(dir)
	if len(errs) != 0 || len(migs) != 0 {
		t.Fatalf("expected empty success, got migs=%v errs=%v", migs, errs)
	}
	// README.md のみでも 0 件成功
	writeFile(t, filepath.Join(dir, "migrations", "README.md"), "# migrations\n")
	migs, errs = LoadAll(dir)
	if len(errs) != 0 || len(migs) != 0 {
		t.Fatalf("expected README-only success, got migs=%v errs=%v", migs, errs)
	}
}

func TestPlanBaselinesAndChangelogAndReleaseCheck(t *testing.T) {
	repo := t.TempDir()
	runGit(t, repo, "init", "--initial-branch=main")

	writeFile(t, filepath.Join(repo, "VERSION"), "1.25.0\n")
	writeFile(t, filepath.Join(repo, "CHANGELOG.md"), `# Changelog

## Unreleased

## 1.25.0 — 2026-12-25

**反映のときにすること**

- 1.25.0 の反映メモ

**変わったこと**

- 変更 1
`)
	writeFile(t, filepath.Join(repo, "migrations", "README.md"), "# README\n")
	writeFile(t, filepath.Join(repo, "migrations", "20261225-old-task.md"), `---
id: 20261225-old-task
title: 旧バージョンの移行
os: [linux, wsl]
phase: post-apply
mode: auto
introduced_in: 1.25.0
---

旧手順。
`)
	runGit(t, repo, "add", ".")
	runGit(t, repo, "commit", "-m", "v1.25.0")
	runGit(t, repo, "tag", "v1.25.0")
	sha1 := runGit(t, repo, "rev-parse", "HEAD")

	// v1.26.0 で新規 migration を 3 つ追加 (linux pre-apply auto, linux post-apply confirm, windows pre-apply manual blocking)
	writeFile(t, filepath.Join(repo, "VERSION"), "1.26.0\n")
	writeFile(t, filepath.Join(repo, "CHANGELOG.md"), `# Changelog

## Unreleased

## 1.26.0 — 2026-12-26

**反映のときにすること**

- 新規移行: 20261226-pre-auto / 20261226-post-confirm / 20261226-win-block

**変わったこと**

- 変更 2

## 1.25.0 — 2026-12-25

**反映のときにすること**

- 1.25.0 の反映メモ

**変わったこと**

- 変更 1
`)
	writeFile(t, filepath.Join(repo, "migrations", "20261226-pre-auto.md"), `---
id: 20261226-pre-auto
title: 事前クリーンアップ
os: [linux, wsl]
phase: pre-apply
mode: auto
---

安全に実行できます。
`)
	writeFile(t, filepath.Join(repo, "migrations", "20261226-post-confirm.md"), `---
id: 20261226-post-confirm
title: 設定ファイル更新
os: [linux]
phase: post-apply
mode: confirm
introduced_in: 1.26.0
---

差分確認後に実行。
`)
	writeFile(t, filepath.Join(repo, "migrations", "20261226-win-block.md"), `---
id: 20261226-win-block
title: アプリ停止が必要
os: [windows]
phase: pre-apply
mode: manual
blocking: true
---

手動停止してください。
`)
	runGit(t, repo, "add", ".")
	runGit(t, repo, "commit", "-m", "v1.26.0")

	// 1. --check-release-since v1.25.0 が通る
	if errs := CheckReleaseSince(repo, "v1.25.0"); len(errs) != 0 {
		t.Fatalf("expected CheckReleaseSince pass, got: %v", errs)
	}

	// 2. 初回ベースライン保護 (applied.json 未作成、before-commit=sha1, before-version=1.25.0)
	//    → 20261225-old-task は除外され、新規 2 件のみが抽出される
	missingState := filepath.Join(t.TempDir(), "applied.json")
	plan, err := BuildPlan(PlanOptions{
		RepoDir:       repo,
		OS:            "linux",
		StatePath:     missingState,
		BeforeVersion: "1.25.0",
		BeforeCommit:  sha1,
	}, nil)
	if err != nil {
		t.Fatalf("BuildPlan failed: %v", err)
	}
	if plan.Baseline != "before" {
		t.Fatalf("want baseline=before, got %q", plan.Baseline)
	}
	if len(plan.PreApply) != 1 || plan.PreApply[0].ID != "20261226-pre-auto" || plan.PreApply[0].EffectiveMode != "auto" {
		t.Fatalf("unexpected pre_apply: %+v", plan.PreApply)
	}
	if len(plan.PostApply) != 1 || plan.PostApply[0].ID != "20261226-post-confirm" || plan.PostApply[0].EffectiveMode != "confirm" {
		t.Fatalf("unexpected post_apply: %+v", plan.PostApply)
	}
	if len(plan.ChangelogNotes) != 1 || plan.ChangelogNotes[0].Version != "1.26.0" {
		t.Fatalf("unexpected changelog_notes: %+v", plan.ChangelogNotes)
	}

	// 3. 基準不明 (applied.json なし、before-commit/before-version なし)
	//    → baseline=unknown かつ auto が実効 confirm に格上げされる
	planUnknown, err := BuildPlan(PlanOptions{
		RepoDir:   repo,
		OS:        "linux",
		StatePath: missingState,
	}, nil)
	if err != nil {
		t.Fatalf("BuildPlan unknown failed: %v", err)
	}
	if planUnknown.Baseline != "unknown" {
		t.Fatalf("want baseline=unknown, got %q", planUnknown.Baseline)
	}
	if planUnknown.Summary.Auto != 0 || planUnknown.Summary.Confirm != 3 {
		t.Fatalf("expected all auto escalated to confirm, got summary=%+v", planUnknown.Summary)
	}
	if !planUnknown.PreApply[0].Escalated || planUnknown.PreApply[0].EffectiveMode != "confirm" {
		t.Fatalf("expected pre-auto escalated: %+v", planUnknown.PreApply[0])
	}

	// 4. state 経由 + 実施済み除外 (mark 後に plan で消える)
	stateJSON := `{"schema_version":1,"version":"1.25.0","commit":"` + sha1 + `","updated_at":"2026-12-25T00:00:00Z","applied_migrations":{"20261226-pre-auto":{"status":"applied","at":"2026-12-26T00:00:00Z"}}}`
	planFromStdin, err := BuildPlan(PlanOptions{
		RepoDir:   repo,
		OS:        "linux",
		StatePath: "-",
	}, bytes.NewBufferString(stateJSON))
	if err != nil {
		t.Fatalf("BuildPlan stdin failed: %v", err)
	}
	if planFromStdin.Baseline != "state" || len(planFromStdin.PreApply) != 0 || len(planFromStdin.PostApply) != 1 {
		t.Fatalf("unexpected stdin plan: %+v", planFromStdin)
	}

	// 5. Windows フィルタと blocking 件数
	planWin, err := BuildPlan(PlanOptions{
		RepoDir:       repo,
		OS:            "windows",
		StatePath:     missingState,
		BeforeVersion: "1.25.0",
		BeforeCommit:  sha1,
	}, nil)
	if err != nil {
		t.Fatalf("BuildPlan windows failed: %v", err)
	}
	if planWin.Summary.Blocking != 1 || len(planWin.PreApply) != 1 || planWin.PreApply[0].ID != "20261226-win-block" {
		t.Fatalf("unexpected windows plan: %+v", planWin)
	}

	// 6. CHANGELOG.md 参照漏れを --check-release-since が検知する
	writeFile(t, filepath.Join(repo, "CHANGELOG.md"), `# Changelog

## Unreleased

## 1.26.0 — 2026-12-26

**反映のときにすること**

- 20261226-pre-auto のみ記載

**変わったこと**

- 変更 2
`)
	errs := CheckReleaseSince(repo, "v1.25.0")
	if len(errs) != 2 {
		t.Fatalf("expected 2 missing changelog ref errors, got %v", errs)
	}
}

func TestMarkAndWriteAtomic(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "state", "applied.json")
	st, exists, err := LoadState(path, nil)
	if err != nil || exists {
		t.Fatalf("expected non-existent state, exists=%v err=%v", exists, err)
	}
	st.Version = "1.26.0"
	st.Commit = "0123456789abcdef0123456789abcdef01234567"
	if err := MarkState(st, "20261226-example", "applied", "done", "2026-12-26T02:00:00Z", "", ""); err != nil {
		t.Fatalf("MarkState failed: %v", err)
	}
	b, err := FormatStateJSON(st)
	if err != nil {
		t.Fatal(err)
	}
	if err := WriteAtomic(path, b); err != nil {
		t.Fatal(err)
	}
	st2, exists2, err := LoadState(path, nil)
	if err != nil || !exists2 {
		t.Fatalf("LoadState reload failed: exists=%v err=%v", exists2, err)
	}
	if st2.Version != "1.26.0" || st2.AppliedMigrations["20261226-example"].Status != "applied" {
		t.Fatalf("unexpected reloaded state: %+v", st2)
	}
}
