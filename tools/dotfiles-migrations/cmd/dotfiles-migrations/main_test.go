package main

import (
	"bytes"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"dotfiles-migrations/internal/migrations"
)

func TestCLISubcommands(t *testing.T) {
	repo := t.TempDir()
	if err := os.WriteFile(filepath.Join(repo, "VERSION"), []byte("1.26.0\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.MkdirAll(filepath.Join(repo, "migrations"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(repo, "migrations", "README.md"), []byte("# README\n"), 0o644); err != nil {
		t.Fatal(err)
	}

	var out, errBuf bytes.Buffer
	if code := run([]string{"lint", "--repo", repo}, nil, &out, &errBuf); code != 0 {
		t.Fatalf("lint 0 items failed: code=%d err=%s", code, errBuf.String())
	}

	// mark via stdin -> stdout
	out.Reset()
	errBuf.Reset()
	in := bytes.NewBufferString(`{"schema_version":1,"version":"1.26.0","commit":"","updated_at":"2026-12-26T00:00:00Z","applied_migrations":{}}`)
	code := run([]string{"mark", "--state", "-", "--id", "20261226-demo", "--status", "manual-notified", "--note", "informed", "--at", "2026-12-26T01:00:00Z"}, in, &out, &errBuf)
	if code != 0 {
		t.Fatalf("mark stdin failed: code=%d err=%s", code, errBuf.String())
	}
	var st migrations.AppliedState
	if err := json.Unmarshal(out.Bytes(), &st); err != nil {
		t.Fatalf("invalid json from mark: %v\n%s", err, out.String())
	}
	if st.AppliedMigrations["20261226-demo"].Status != "manual-notified" {
		t.Fatalf("unexpected status: %+v", st.AppliedMigrations)
	}

	// mark --in-place
	stateFile := filepath.Join(t.TempDir(), "applied.json")
	out.Reset()
	errBuf.Reset()
	code = run([]string{"mark", "--state", stateFile, "--id", "20261226-demo", "--status", "applied", "--at", "2026-12-26T01:00:00Z", "--in-place"}, nil, &out, &errBuf)
	if code != 0 {
		t.Fatalf("mark --in-place failed: code=%d err=%s", code, errBuf.String())
	}

	// plan --format text
	out.Reset()
	errBuf.Reset()
	code = run([]string{"plan", "--repo", repo, "--os", "linux", "--state", stateFile, "--format", "text"}, nil, &out, &errBuf)
	if code != 0 || !strings.Contains(out.String(), "os: linux") {
		t.Fatalf("plan text failed: code=%d out=%s err=%s", code, out.String(), errBuf.String())
	}

	// bad args -> exit 2
	out.Reset()
	errBuf.Reset()
	if code := run([]string{"unknown"}, nil, &out, &errBuf); code != 2 {
		t.Fatalf("want exit 2, got %d", code)
	}
	if code := run([]string{"mark", "--state", "-", "--id", "20261226-demo", "--status", "applied", "--in-place"}, nil, &out, &errBuf); code != 2 {
		t.Fatalf("want exit 2 for --in-place with stdin, got %d", code)
	}
}
