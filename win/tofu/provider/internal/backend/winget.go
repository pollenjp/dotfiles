package backend

import (
	"bytes"
	"context"
	"fmt"
	"os/exec"
	"strings"
	"sync"
)

// WingetRunner executes winget CLI commands and returns combined stdout/stderr output.
type WingetRunner func(ctx context.Context, args ...string) (string, error)

// ExecWingetClient caches `winget list` results per provider process using sync.Once
// semantics (with invalidation after install/uninstall mutations) to avoid spawning winget
// repeatedly during parallel Read phases.
type ExecWingetClient struct {
	runner WingetRunner

	mu    sync.Mutex
	once  *sync.Once
	cache map[string]WingetEntry
	err   error
}

// NewExecWingetClient constructs a WingetClient backed by the real winget CLI (or custom runner in tests).
func NewExecWingetClient(runner WingetRunner) *ExecWingetClient {
	if runner == nil {
		runner = defaultWingetRunner
	}
	return &ExecWingetClient{
		runner: runner,
		once:   new(sync.Once),
	}
}

func defaultWingetRunner(ctx context.Context, args ...string) (string, error) {
	cmd := exec.CommandContext(ctx, "winget", args...)
	var buf bytes.Buffer
	cmd.Stdout = &buf
	cmd.Stderr = &buf
	err := cmd.Run()
	return buf.String(), err
}

func (c *ExecWingetClient) loadCache(ctx context.Context) (map[string]WingetEntry, error) {
	c.mu.Lock()
	once := c.once
	c.mu.Unlock()

	once.Do(func() {
		out, err := c.runner(ctx, "list", "--accept-source-agreements", "--disable-interactivity")
		c.mu.Lock()
		defer c.mu.Unlock()
		if err != nil && strings.TrimSpace(out) == "" {
			c.err = fmt.Errorf("winget list failed: %w", err)
			return
		}
		c.cache = ParseWingetListOutput(out)
		c.err = nil
	})

	c.mu.Lock()
	defer c.mu.Unlock()
	if c.err != nil {
		return nil, c.err
	}
	return c.cache, nil
}

// FindInstalled looks up packageID in the shared winget list cache.
func (c *ExecWingetClient) FindInstalled(ctx context.Context, packageID string) (WingetEntry, bool, error) {
	entries, err := c.loadCache(ctx)
	if err != nil {
		return WingetEntry{}, false, err
	}
	entry, ok := entries[strings.ToLower(strings.TrimSpace(packageID))]
	return entry, ok, nil
}

// Install installs a winget package and invalidates the shared cache.
func (c *ExecWingetClient) Install(ctx context.Context, packageID, version, source, scope string) error {
	args := []string{
		"install",
		"--id", packageID,
		"--exact",
		"--silent",
		"--accept-package-agreements",
		"--accept-source-agreements",
		"--disable-interactivity",
	}
	if source != "" {
		args = append(args, "--source", source)
	}
	if scope != "" {
		args = append(args, "--scope", scope)
	}
	if version != "" {
		args = append(args, "--version", version)
	}
	out, err := c.runner(ctx, args...)
	c.Invalidate()
	if err != nil {
		return fmt.Errorf("winget install %s failed: %w\n%s", packageID, err, strings.TrimSpace(out))
	}
	return nil
}

// Uninstall removes a winget package and invalidates the shared cache.
func (c *ExecWingetClient) Uninstall(ctx context.Context, packageID string) error {
	args := []string{
		"uninstall",
		"--id", packageID,
		"--exact",
		"--silent",
		"--accept-source-agreements",
		"--disable-interactivity",
	}
	out, err := c.runner(ctx, args...)
	c.Invalidate()
	if err != nil {
		return fmt.Errorf("winget uninstall %s failed: %w\n%s", packageID, err, strings.TrimSpace(out))
	}
	return nil
}

// Invalidate drops the cached winget list snapshot so the next Read re-queries winget.
func (c *ExecWingetClient) Invalidate() {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.once = new(sync.Once)
	c.cache = nil
	c.err = nil
}

// ParseWingetListOutput parses the tabular output of `winget list` (English or Japanese headers)
// into a map keyed by lowercase package ID.
func ParseWingetListOutput(raw string) map[string]WingetEntry {
	result := make(map[string]WingetEntry)
	cleaned := strings.ReplaceAll(raw, "\r\n", "\n")
	cleaned = strings.ReplaceAll(cleaned, "\r", "\n")
	lines := strings.Split(cleaned, "\n")

	headerIdx := -1
	for i, line := range lines {
		trimmed := strings.TrimSpace(line)
		if len(trimmed) >= 10 && strings.Trim(trimmed, "-") == "" {
			if i > 0 {
				headerIdx = i - 1
			}
			break
		}
	}
	if headerIdx < 0 {
		return result
	}

	for _, line := range lines[headerIdx+2:] {
		trimmed := strings.TrimSpace(line)
		if trimmed == "" || strings.HasPrefix(trimmed, "-") {
			continue
		}
		fields := splitWingetColumns(trimmed)
		if len(fields) < 3 {
			continue
		}
		// Columns are typically: Name, Id, Version, [Available], [Source]
		// Scan from the right or identify the package ID (contains '.' or '\' or has no spaces).
		id, ver, src := extractWingetFields(fields)
		if id == "" {
			continue
		}
		result[strings.ToLower(id)] = WingetEntry{
			ID:      id,
			Version: ver,
			Source:  src,
		}
	}
	return result
}

func splitWingetColumns(line string) []string {
	// winget aligns columns with 2+ spaces, though occasionally 1 space separates long names.
	// Split on runs of 2+ spaces first; if fewer than 3 tokens result, fall back to whitespace.
	var cols []string
	start := 0
	spaces := 0
	for i := 0; i < len(line); i++ {
		if line[i] == ' ' {
			spaces++
			continue
		}
		if spaces >= 2 {
			part := strings.TrimSpace(line[start : i-spaces])
			if part != "" {
				cols = append(cols, part)
			}
			start = i
		}
		spaces = 0
	}
	if tail := strings.TrimSpace(line[start:]); tail != "" {
		cols = append(cols, tail)
	}
	if len(cols) >= 3 {
		return cols
	}
	return strings.Fields(line)
}

func extractWingetFields(fields []string) (id, version, source string) {
	// Typical layouts:
	// [Name, Id, Version, Source]
	// [Name, Id, Version, Available, Source]
	// [Name, Id, Version]
	if len(fields) < 3 {
		return "", "", ""
	}
	// Find the first column after Name (index >= 1) that looks like a winget ID (no spaces).
	idIdx := 1
	for i := 1; i < len(fields)-1; i++ {
		if !strings.Contains(fields[i], " ") && (strings.Contains(fields[i], ".") || strings.Contains(fields[i], "\\") || len(fields[i]) >= 4) {
			idIdx = i
			break
		}
	}
	if idIdx+1 >= len(fields) {
		return "", "", ""
	}
	id = fields[idIdx]
	version = fields[idIdx+1]
	if len(fields) >= idIdx+3 {
		last := fields[len(fields)-1]
		if last == "winget" || last == "msstore" {
			source = last
		}
	}
	return id, version, source
}
