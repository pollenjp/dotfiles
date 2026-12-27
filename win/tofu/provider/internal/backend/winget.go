package backend

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"strings"
	"sync"
)

// dotfiles-ref.LINT.IfChange(windotfiles-winget-cache)
const (
	// WingetCacheFileEnv points to the temporary JSON snapshot produced by win/runner
	// during non-writing checks (list.<source>.tokens / list.<source>.truncated).
	WingetCacheFileEnv   = "DOTFILES_WINGET_CACHE_FILE"
	wingetNoAppFoundCode = -1978335212 // 0x8A150014 = APPINSTALLER_CLI_ERROR_NO_APPLICATIONS_FOUND
)

type wingetExternalCache struct {
	Version int                                 `json:"version"`
	List    map[string]wingetExternalCacheEntry `json:"list"`
}

type wingetExternalCacheEntry struct {
	Tokens    []string `json:"tokens"`
	Truncated bool     `json:"truncated"`
}

// dotfiles-ref.LINT.ThenChange(win/runner/src/cache.rs:windotfiles-winget-cache)

const wingetMaxConcurrency = 3

// WingetRunner executes winget CLI commands and returns combined stdout/stderr output.
type WingetRunner func(ctx context.Context, args ...string) (string, error)

type wingetLookupSlot struct {
	once  sync.Once
	entry WingetEntry
	found bool
	err   error
}

// ExecWingetClient queries winget using targeted per-package exact lookups (`--id <id> --exact --source <src>`)
// with per-package sync.Once deduplication, bounded concurrency, per-package invalidation on mutation,
// and optional fast negative-hit lookups against DOTFILES_WINGET_CACHE_FILE.
type ExecWingetClient struct {
	runner WingetRunner
	sem    chan struct{}

	extCacheOnce sync.Once
	extCache     *wingetExternalCache

	mu               sync.Mutex
	slots            map[string]*wingetLookupSlot
	mutated          map[string]bool
	extCacheDisabled bool
}

// NewExecWingetClient constructs a WingetClient backed by the real winget CLI (or custom runner in tests).
func NewExecWingetClient(runner WingetRunner) *ExecWingetClient {
	if runner == nil {
		runner = defaultWingetRunner
	}
	return &ExecWingetClient{
		runner:  runner,
		sem:     make(chan struct{}, wingetMaxConcurrency),
		slots:   make(map[string]*wingetLookupSlot),
		mutated: make(map[string]bool),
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

func (c *ExecWingetClient) acquireSem(ctx context.Context) error {
	select {
	case c.sem <- struct{}{}:
		return nil
	case <-ctx.Done():
		return ctx.Err()
	}
}

func (c *ExecWingetClient) releaseSem() {
	<-c.sem
}

func (c *ExecWingetClient) loadExternalCache() *wingetExternalCache {
	c.extCacheOnce.Do(func() {
		cachePath := strings.TrimSpace(os.Getenv(WingetCacheFileEnv))
		if cachePath == "" {
			return
		}
		raw, err := os.ReadFile(cachePath)
		if err != nil {
			return
		}
		var parsed wingetExternalCache
		if err := json.Unmarshal(raw, &parsed); err != nil {
			return
		}
		if len(parsed.List) == 0 {
			return
		}
		c.extCache = &parsed
	})
	return c.extCache
}

// externalCacheDefinitivelyAbsent returns true only when DOTFILES_WINGET_CACHE_FILE has a non-truncated
// list snapshot for source and packageID is not present in its tokens.
func (c *ExecWingetClient) externalCacheDefinitivelyAbsent(packageID, source string) bool {
	if source == "" {
		return false
	}
	cache := c.loadExternalCache()
	if cache == nil {
		return false
	}
	var entry wingetExternalCacheEntry
	foundSource := false
	for k, v := range cache.List {
		if strings.EqualFold(k, source) {
			entry = v
			foundSource = true
			break
		}
	}
	if !foundSource || entry.Truncated {
		return false
	}
	for _, tok := range entry.Tokens {
		if strings.EqualFold(tok, packageID) {
			return false
		}
	}
	return true
}

func wingetSlotKey(packageID, source string) string {
	return strings.ToLower(strings.TrimSpace(source)) + "|" + strings.ToLower(strings.TrimSpace(packageID))
}

func isWingetNoAppFound(err error) bool {
	var exitErr *exec.ExitError
	if !errors.As(err, &exitErr) {
		return false
	}
	code := exitErr.ExitCode()
	return code == wingetNoAppFoundCode || uint32(code) == uint32(0x8A150014)
}

// FindInstalled looks up packageID (scoped to source when non-empty) using a per-package cache
// and targeted `winget list --id <packageID> --exact [--source <source>]` queries so unrelated
// sources (such as msstore) and full-system app correlation are avoided.
func (c *ExecWingetClient) FindInstalled(ctx context.Context, packageID, source string) (WingetEntry, bool, error) {
	pkgID := strings.TrimSpace(packageID)
	src := strings.TrimSpace(source)
	if pkgID == "" {
		return WingetEntry{}, false, nil
	}

	key := wingetSlotKey(pkgID, src)
	pkgLower := strings.ToLower(pkgID)

	c.mu.Lock()
	slot, ok := c.slots[key]
	if !ok {
		slot = &wingetLookupSlot{}
		c.slots[key] = slot
	}
	allowExtCache := !c.extCacheDisabled && !c.mutated[pkgLower]
	c.mu.Unlock()

	slot.once.Do(func() {
		if allowExtCache && c.externalCacheDefinitivelyAbsent(pkgID, src) {
			slot.entry = WingetEntry{}
			slot.found = false
			slot.err = nil
			return
		}

		if err := c.acquireSem(ctx); err != nil {
			slot.err = err
			return
		}
		args := []string{
			"list",
			"--id", pkgID,
			"--exact",
			"--accept-source-agreements",
			"--disable-interactivity",
		}
		if src != "" {
			args = append(args, "--source", src)
		}
		out, err := c.runner(ctx, args...)
		c.releaseSem()

		if err != nil {
			if isWingetNoAppFound(err) {
				slot.entry = WingetEntry{}
				slot.found = false
				slot.err = nil
				return
			}
			if strings.TrimSpace(out) == "" {
				slot.err = fmt.Errorf("winget list %s failed: %w", pkgID, err)
				return
			}
		}

		entry, found := ParseWingetListForPackage(out, pkgID)
		if found && entry.Source == "" && src != "" {
			entry.Source = src
		}
		slot.entry = entry
		slot.found = found
		slot.err = nil
	})

	if slot.err != nil {
		// Do not permanently poison the cache on transient errors or context cancellation.
		c.mu.Lock()
		if c.slots[key] == slot {
			delete(c.slots, key)
		}
		c.mu.Unlock()
		return WingetEntry{}, false, slot.err
	}
	return slot.entry, slot.found, nil
}

// Install installs a winget package and invalidates the cache entry for packageID.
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
	if err := c.acquireSem(ctx); err != nil {
		return err
	}
	out, err := c.runner(ctx, args...)
	c.releaseSem()
	c.invalidatePackage(packageID)
	if err != nil {
		return fmt.Errorf("winget install %s failed: %w\n%s", packageID, err, strings.TrimSpace(out))
	}
	return nil
}

// Uninstall removes a winget package and invalidates the cache entry for packageID.
func (c *ExecWingetClient) Uninstall(ctx context.Context, packageID string) error {
	args := []string{
		"uninstall",
		"--id", packageID,
		"--exact",
		"--silent",
		"--accept-source-agreements",
		"--disable-interactivity",
	}
	if err := c.acquireSem(ctx); err != nil {
		return err
	}
	out, err := c.runner(ctx, args...)
	c.releaseSem()
	c.invalidatePackage(packageID)
	if err != nil {
		return fmt.Errorf("winget uninstall %s failed: %w\n%s", packageID, err, strings.TrimSpace(out))
	}
	return nil
}

func (c *ExecWingetClient) invalidatePackage(packageID string) {
	pkgLower := strings.ToLower(strings.TrimSpace(packageID))
	suffix := "|" + pkgLower
	c.mu.Lock()
	defer c.mu.Unlock()
	c.mutated[pkgLower] = true
	for k := range c.slots {
		if strings.HasSuffix(k, suffix) {
			delete(c.slots, k)
		}
	}
}

// Invalidate drops all cached winget lookup snapshots and disables external cache reuse.
func (c *ExecWingetClient) Invalidate() {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.slots = make(map[string]*wingetLookupSlot)
	c.extCacheDisabled = true
}

// ParseWingetListForPackage extracts the exact packageID entry from `winget list` output.
// Matching the known packageID token directly handles single-space separated columns and
// localized headers reliably.
func ParseWingetListForPackage(raw, packageID string) (WingetEntry, bool) {
	want := strings.TrimSpace(packageID)
	if want == "" {
		return WingetEntry{}, false
	}
	rows := wingetTableRows(raw)
	for _, line := range rows {
		tokens := strings.Fields(line)
		for i, tok := range tokens {
			if !strings.EqualFold(tok, want) {
				continue
			}
			verIdx := i + 1
			if verIdx < len(tokens) && (tokens[verIdx] == ">" || tokens[verIdx] == "<") {
				verIdx++
			}
			if verIdx >= len(tokens) {
				continue
			}
			version := tokens[verIdx]
			source := ""
			if len(tokens) > verIdx+1 {
				last := tokens[len(tokens)-1]
				if last == "winget" || last == "msstore" {
					source = last
				}
			}
			return WingetEntry{
				ID:      tok,
				Version: version,
				Source:  source,
			}, true
		}
	}
	entries := ParseWingetListOutput(raw)
	entry, ok := entries[strings.ToLower(want)]
	return entry, ok
}

func wingetTableRows(raw string) []string {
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
		return nil
	}

	var rows []string
	for _, line := range lines[headerIdx+2:] {
		trimmed := strings.TrimSpace(line)
		if trimmed == "" || strings.HasPrefix(trimmed, "-") {
			continue
		}
		rows = append(rows, trimmed)
	}
	return rows
}

// ParseWingetListOutput parses the tabular output of `winget list` (English or Japanese headers)
// into a map keyed by lowercase package ID.
func ParseWingetListOutput(raw string) map[string]WingetEntry {
	result := make(map[string]WingetEntry)
	for _, trimmed := range wingetTableRows(raw) {
		fields := splitWingetColumns(trimmed)
		if len(fields) < 3 {
			continue
		}
		// Columns are typically: Name, Id, Version, [Available], [Source]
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
	// winget aligns columns with 2+ spaces, though when an ID fills its column width only
	// 1 space separates Id from Version (e.g. `fzf  junegunn.fzf 0.75.0     0.76.0`).
	// Split on runs of 2+ spaces first to preserve spaces inside Name, then split non-Name
	// columns on whitespace so Id and Version never stay glued together.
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
	if len(cols) >= 2 {
		expanded := make([]string, 0, len(cols)+2)
		expanded = append(expanded, cols[0])
		for _, col := range cols[1:] {
			expanded = append(expanded, strings.Fields(col)...)
		}
		if len(expanded) >= 3 {
			return expanded
		}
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
	verIdx := idIdx + 1
	if verIdx < len(fields) && (fields[verIdx] == ">" || fields[verIdx] == "<") {
		verIdx++
	}
	if verIdx >= len(fields) {
		return "", "", ""
	}
	id = fields[idIdx]
	version = fields[verIdx]
	if len(fields) > verIdx+1 {
		last := fields[len(fields)-1]
		if last == "winget" || last == "msstore" {
			source = last
		}
	}
	return id, version, source
}
