package report

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"time"
)

const (
	StatusPass = "PASS"
	StatusFail = "FAIL"
	StatusSkip = "SKIP"
)

// ConfigSummary records the validated run parameters in reports.
type ConfigSummary struct {
	Cases      []string `json:"cases"`
	PilotSteps []string `json:"pilot_steps"`
	Suite      string   `json:"suite"`
	WingetMode string   `json:"winget_mode"`
	Shell      string   `json:"shell"`
}

// Counts aggregates pass/fail/skip totals.
type Counts struct {
	Total   int `json:"total"`
	Passed  int `json:"passed"`
	Failed  int `json:"failed"`
	Skipped int `json:"skipped"`
}

// CaseResult holds the outcome of a single E2E test case.
type CaseResult struct {
	ID         string   `json:"id"`
	Title      string   `json:"title"`
	Status     string   `json:"status"`
	DurationMS int64    `json:"duration_ms"`
	LogFile    string   `json:"log_file"`
	Assertions []string `json:"assertions,omitempty"`
	SkipReason string   `json:"skip_reason,omitempty"`
	Error      string   `json:"error,omitempty"`
}

// Report is the top-level structured JSON report written to e2e-report.json.
type Report struct {
	SchemaVersion int           `json:"schema_version"`
	StartedAt     string        `json:"started_at"`
	FinishedAt    string        `json:"finished_at"`
	DurationMS    int64         `json:"duration_ms"`
	OS            string        `json:"os"`
	Arch          string        `json:"arch"`
	Config        ConfigSummary `json:"config"`
	Summary       Counts        `json:"summary"`
	Results       []CaseResult  `json:"results"`
}

// Build constructs a Report from completed case results.
func Build(started, finished time.Time, cfg ConfigSummary, results []CaseResult) Report {
	var counts Counts
	counts.Total = len(results)
	for _, r := range results {
		switch r.Status {
		case StatusPass:
			counts.Passed++
		case StatusFail:
			counts.Failed++
		case StatusSkip:
			counts.Skipped++
		}
	}
	dur := finished.Sub(started).Milliseconds()
	if dur < 0 {
		dur = 0
	}
	pilotSteps := cfg.PilotSteps
	if pilotSteps == nil {
		pilotSteps = []string{}
	}
	cases := cfg.Cases
	if cases == nil {
		cases = []string{}
	}
	cfg.Cases = cases
	cfg.PilotSteps = pilotSteps
	if results == nil {
		results = []CaseResult{}
	}
	return Report{
		SchemaVersion: 1,
		StartedAt:     started.UTC().Format(time.RFC3339),
		FinishedAt:    finished.UTC().Format(time.RFC3339),
		DurationMS:    dur,
		OS:            runtime.GOOS,
		Arch:          runtime.GOARCH,
		Config:        cfg,
		Summary:       counts,
		Results:       results,
	}
}

// HasFailures reports whether any test case failed.
func (r Report) HasFailures() bool {
	return r.Summary.Failed > 0
}

// RenderMarkdown formats the report as a GitHub-flavored Markdown summary table.
func RenderMarkdown(r Report) string {
	var b strings.Builder
	b.WriteString("## Windows OpenTofu E2E Report\n\n")
	fmt.Fprintf(&b, "- **Result**: %d passed, %d failed, %d skipped (total %d, %.1fs)\n",
		r.Summary.Passed, r.Summary.Failed, r.Summary.Skipped, r.Summary.Total, float64(r.DurationMS)/1000.0)
	fmt.Fprintf(&b, "- **Config**: `cases=%s`, `winget_mode=%s`, `suite=%s`, `shell=%s`",
		strings.Join(r.Config.Cases, ","), r.Config.WingetMode, r.Config.Suite, r.Config.Shell)
	if len(r.Config.PilotSteps) > 0 {
		fmt.Fprintf(&b, ", `pilot_steps=%s`", strings.Join(r.Config.PilotSteps, ","))
	}
	b.WriteString("\n\n")

	b.WriteString("| Case | Title | Status | Duration | Details |\n")
	b.WriteString("| --- | --- | --- | ---: | --- |\n")
	for _, res := range r.Results {
		badge := statusBadge(res.Status)
		dur := fmt.Sprintf("%.1fs", float64(res.DurationMS)/1000.0)
		details := formatDetails(res)
		fmt.Fprintf(&b, "| `%s` | %s | %s | %s | %s |\n",
			escapeTableCell(res.ID),
			escapeTableCell(res.Title),
			badge,
			dur,
			escapeTableCell(details),
		)
	}
	return b.String()
}

func statusBadge(status string) string {
	switch status {
	case StatusPass:
		return "✅ PASS"
	case StatusFail:
		return "❌ FAIL"
	case StatusSkip:
		return "⏭️ SKIP"
	default:
		return status
	}
}

func formatDetails(res CaseResult) string {
	switch res.Status {
	case StatusFail:
		if res.Error != "" {
			return truncateOneLine(res.Error, 180)
		}
		return "failed"
	case StatusSkip:
		if res.SkipReason != "" {
			return res.SkipReason
		}
		return "skipped"
	default:
		if len(res.Assertions) > 0 {
			return fmt.Sprintf("%d assertions verified", len(res.Assertions))
		}
		return "ok"
	}
}

func truncateOneLine(s string, maxLen int) string {
	one := strings.Join(strings.Fields(s), " ")
	runes := []rune(one)
	if len(runes) <= maxLen {
		return one
	}
	return string(runes[:maxLen-1]) + "…"
}

func escapeTableCell(s string) string {
	return strings.ReplaceAll(s, "|", `\|`)
}

// WriteFiles writes e2e-report.json and summary.md into outDir and optionally appends summary.md to summaryFile.
func WriteFiles(outDir string, r Report, summaryFile string) error {
	if err := os.MkdirAll(outDir, 0o755); err != nil {
		return fmt.Errorf("create out dir %s: %w", outDir, err)
	}
	jsonBytes, err := json.MarshalIndent(r, "", "  ")
	if err != nil {
		return fmt.Errorf("marshal report JSON: %w", err)
	}
	jsonBytes = append(jsonBytes, '\n')
	if err := os.WriteFile(filepath.Join(outDir, "e2e-report.json"), jsonBytes, 0o644); err != nil {
		return fmt.Errorf("write e2e-report.json: %w", err)
	}

	md := RenderMarkdown(r)
	if err := os.WriteFile(filepath.Join(outDir, "summary.md"), []byte(md), 0o644); err != nil {
		return fmt.Errorf("write summary.md: %w", err)
	}

	if strings.TrimSpace(summaryFile) != "" {
		f, err := os.OpenFile(summaryFile, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0o644)
		if err != nil {
			return fmt.Errorf("open summary file %s: %w", summaryFile, err)
		}
		_, wErr := f.WriteString("\n" + md)
		cErr := f.Close()
		if wErr != nil {
			return fmt.Errorf("append summary file %s: %w", summaryFile, wErr)
		}
		if cErr != nil {
			return fmt.Errorf("close summary file %s: %w", summaryFile, cErr)
		}
	}
	return nil
}
