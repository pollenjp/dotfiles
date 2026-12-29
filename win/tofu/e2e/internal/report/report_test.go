package report

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func TestBuildRenderAndWriteReport(t *testing.T) {
	start := time.Date(2026, 12, 29, 10, 0, 0, 0, time.UTC)
	end := start.Add(42500 * time.Millisecond)

	rep := Build(start, end, ConfigSummary{
		Cases:      []string{"T1", "T6", "T9"},
		PilotSteps: []string{},
		Suite:      "standard",
		WingetMode: "skip",
		Shell:      "pwsh",
	}, []CaseResult{
		{ID: "T1", Title: "基盤導入・冪等性", Status: StatusPass, DurationMS: 5000, LogFile: "logs/T1.log", Assertions: []string{"a", "b"}},
		{ID: "T6", Title: "winget 往復", Status: StatusSkip, DurationMS: 10, LogFile: "logs/T6.log", SkipReason: "winget-mode=skip"},
		{ID: "T9", Title: "lock 復旧", Status: StatusFail, DurationMS: 3000, LogFile: "logs/T9.log", Error: "checksum mismatch | retry failed"},
	})

	if rep.Summary.Total != 3 || rep.Summary.Passed != 1 || rep.Summary.Skipped != 1 || rep.Summary.Failed != 1 {
		t.Fatalf("unexpected summary counts: %+v", rep.Summary)
	}
	if !rep.HasFailures() {
		t.Fatal("expected HasFailures() == true")
	}

	outDir := t.TempDir()
	summaryFile := filepath.Join(outDir, "gh-summary.md")
	if err := WriteFiles(outDir, rep, summaryFile); err != nil {
		t.Fatalf("WriteFiles: %v", err)
	}

	rawJSON, err := os.ReadFile(filepath.Join(outDir, "e2e-report.json"))
	if err != nil {
		t.Fatalf("read e2e-report.json: %v", err)
	}
	var parsed Report
	if err := json.Unmarshal(rawJSON, &parsed); err != nil {
		t.Fatalf("unmarshal e2e-report.json: %v", err)
	}
	if parsed.Summary.Passed != 1 || len(parsed.Results) != 3 {
		t.Fatalf("round-trip JSON mismatch: %+v", parsed)
	}

	mdBytes, err := os.ReadFile(filepath.Join(outDir, "summary.md"))
	if err != nil {
		t.Fatalf("read summary.md: %v", err)
	}
	md := string(mdBytes)
	for _, needle := range []string{"✅ PASS", "⏭️ SKIP", "❌ FAIL", `checksum mismatch \| retry failed`, "winget-mode=skip"} {
		if !strings.Contains(md, needle) {
			t.Errorf("summary.md missing %q:\n%s", needle, md)
		}
	}

	ghBytes, err := os.ReadFile(summaryFile)
	if err != nil {
		t.Fatalf("read summaryFile: %v", err)
	}
	if !strings.Contains(string(ghBytes), "## Windows OpenTofu E2E Report") {
		t.Fatalf("summaryFile missing report header:\n%s", string(ghBytes))
	}
}
