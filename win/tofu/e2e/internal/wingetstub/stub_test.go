package wingetstub

import (
	"bytes"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestWingetStubLifecycleAndTableFormat(t *testing.T) {
	statePath := filepath.Join(t.TempDir(), "winget-state.json")
	t.Setenv(EnvStateFile, statePath)

	// 1. Not installed -> ExitNoApplicationsFound (0x8A150014)
	var out, errBuf bytes.Buffer
	code := RunWinget([]string{"list", "--id", "junegunn.fzf", "--exact", "--source", "winget"}, &out, &errBuf)
	if uint32(code) != ExitNoApplicationsFound {
		t.Fatalf("list missing package exit = %#x, want %#x", uint32(code), uint32(ExitNoApplicationsFound))
	}

	// 2. Install pinned package
	out.Reset()
	errBuf.Reset()
	code = RunWinget([]string{"install", "--id", "junegunn.fzf", "--exact", "--silent", "--source", "winget", "--scope", "user", "--version", "0.75.0"}, &out, &errBuf)
	if code != 0 {
		t.Fatalf("install exit = %d, stderr=%s", code, errBuf.String())
	}

	// 3. List installed package -> table must have Name != Id so token parsing reads Version cleanly
	out.Reset()
	code = RunWinget([]string{"list", "--id", "junegunn.fzf", "--exact", "--source", "winget"}, &out, &errBuf)
	if code != 0 {
		t.Fatalf("list installed exit = %d, out=%s", code, out.String())
	}
	lines := strings.Split(strings.TrimSpace(out.String()), "\n")
	if len(lines) < 3 {
		t.Fatalf("expected 3 table lines, got:\n%s", out.String())
	}
	fields := strings.Fields(lines[2])
	if len(fields) != 4 || fields[0] == "junegunn.fzf" || fields[1] != "junegunn.fzf" || fields[2] != "0.75.0" || fields[3] != "winget" {
		t.Fatalf("unexpected winget list row fields: %q (full output:\n%s)", fields, out.String())
	}

	// 4. Source mismatch returns not found
	out.Reset()
	code = RunWinget([]string{"list", "--id", "junegunn.fzf", "--exact", "--source", "msstore"}, &out, &errBuf)
	if uint32(code) != ExitNoApplicationsFound {
		t.Fatalf("list wrong source exit = %#x, want %#x", uint32(code), uint32(ExitNoApplicationsFound))
	}

	// 5. Install unpinned packages get DefaultUnpinnedVersion and clean 4-column table output
	for _, id := range []string{"JAMSoftware.TreeSize.Free", "Microsoft.VisualStudioCode"} {
		out.Reset()
		code = RunWinget([]string{"install", "--id", id, "--exact", "--source", "winget"}, &out, &errBuf)
		if code != 0 {
			t.Fatalf("unpinned install %s exit = %d", id, code)
		}
		st, err := LoadState(statePath)
		if err != nil {
			t.Fatalf("LoadState: %v", err)
		}
		rec, ok := st.FindPackage(id, "winget")
		if !ok || rec.Version != DefaultUnpinnedVersion {
			t.Fatalf("expected unpinned version %q for %s, got ok=%v rec=%+v", DefaultUnpinnedVersion, id, ok, rec)
		}
		out.Reset()
		code = RunWinget([]string{"list", "--id", id, "--exact", "--source", "winget"}, &out, &errBuf)
		if code != 0 {
			t.Fatalf("list unpinned %s exit = %d, out=%s", id, code, out.String())
		}
		rowLines := strings.Split(strings.TrimSpace(out.String()), "\n")
		if len(rowLines) < 3 {
			t.Fatalf("expected 3 table lines for %s, got:\n%s", id, out.String())
		}
		rowFields := strings.Fields(rowLines[2])
		if len(rowFields) != 4 || rowFields[0] == id || rowFields[1] != id || rowFields[2] != DefaultUnpinnedVersion || rowFields[3] != "winget" {
			t.Fatalf("unexpected winget list row for %s: %q", id, rowFields)
		}
	}

	// 6. Uninstall removes package
	out.Reset()
	code = RunWinget([]string{"uninstall", "--id", "junegunn.fzf", "--exact"}, &out, &errBuf)
	if code != 0 {
		t.Fatalf("uninstall exit = %d", code)
	}
	out.Reset()
	code = RunWinget([]string{"list", "--id", "junegunn.fzf", "--exact"}, &out, &errBuf)
	if uint32(code) != ExitNoApplicationsFound {
		t.Fatalf("list after uninstall exit = %#x, want %#x", uint32(code), uint32(ExitNoApplicationsFound))
	}
}

func TestAgyStubVersionResolution(t *testing.T) {
	verFile := filepath.Join(t.TempDir(), "agy-ver.txt")
	if err := os.WriteFile(verFile, []byte("9.9.9\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	t.Setenv(EnvAgyVersionFile, verFile)
	var out, errBuf bytes.Buffer
	code := RunAgy([]string{"--version"}, &out, &errBuf)
	if code != 0 || strings.TrimSpace(out.String()) != "agy 9.9.9" {
		t.Fatalf("RunAgy(--version) = code %d, out=%q, err=%q", code, out.String(), errBuf.String())
	}
}
