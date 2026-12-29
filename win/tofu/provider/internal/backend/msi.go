package backend

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"os/exec"
	"sort"
	"strings"
	"sync"
)

// MsiProduct represents an installed MSI package discovered in HKCU/HKLM Uninstall
// or Installer UserData registry keys.
type MsiProduct struct {
	ProductCode string
	DisplayName string
	Version     string
}

// MsiQuery specifies criteria to locate an installed MSI package.
type MsiQuery struct {
	ProductCode       string
	DisplayNamePrefix string
	PreferredVersion  string
}

// MsiClient abstracts per-user MSI detection, installation, and uninstallation.
type MsiClient interface {
	FindInstalled(ctx context.Context, query MsiQuery) (MsiProduct, bool, error)
	Install(ctx context.Context, msiPath string, extraArgs []string) error
	Uninstall(ctx context.Context, productCode string) error
}

// MsiRunner executes msiexec with explicit argument slices and returns combined output and exit code.
type MsiRunner func(ctx context.Context, args ...string) (output string, exitCode int, err error)

// MsiLookupFunc lists installed MSI products (injected by platform implementation or tests).
type MsiLookupFunc func(ctx context.Context) ([]MsiProduct, error)

// NormalizeProductCode normalizes an MSI ProductCode GUID to uppercase "{...}" format.
func NormalizeProductCode(code string) string {
	c := strings.TrimSpace(code)
	if c == "" {
		return ""
	}
	c = strings.ToUpper(c)
	if !strings.HasPrefix(c, "{") {
		c = "{" + c
	}
	if !strings.HasSuffix(c, "}") {
		c += "}"
	}
	return c
}

// MatchMsiProduct reports whether prod satisfies query.
func MatchMsiProduct(prod MsiProduct, query MsiQuery) bool {
	wantCode := NormalizeProductCode(query.ProductCode)
	wantPrefix := strings.ToLower(strings.TrimSpace(query.DisplayNamePrefix))
	if wantCode == "" && wantPrefix == "" {
		return false
	}
	if wantCode != "" && NormalizeProductCode(prod.ProductCode) != wantCode {
		return false
	}
	if wantPrefix != "" && !strings.HasPrefix(strings.ToLower(strings.TrimSpace(prod.DisplayName)), wantPrefix) {
		return false
	}
	return true
}

const (
	// Serialize msiexec.exe invocations within the provider process to avoid
	// Windows Installer ERROR_INSTALL_ALREADY_RUNNING (1618) when OpenTofu applies
	// or destroys multiple MSI resources concurrently.
	msiMaxConcurrency = 1
)

// ExecMsiClient invokes msiexec.exe via argument arrays (never through a shell) and queries
// installed per-user MSI packages via lookup.
//
// Concurrency: Install and Uninstall acquire sem (capacity 1, context-cancelable) before
// invoking runner. sem is a leaf semaphore and is never held while calling FindInstalled.
type ExecMsiClient struct {
	runner MsiRunner
	lookup MsiLookupFunc
	sem    chan struct{}
}

// NewExecMsiClient constructs an ExecMsiClient with optional runner/lookup overrides.
func NewExecMsiClient(runner MsiRunner, lookup MsiLookupFunc) *ExecMsiClient {
	if runner == nil {
		runner = defaultMsiRunner
	}
	if lookup == nil {
		lookup = defaultMsiLookup
	}
	return &ExecMsiClient{
		runner: runner,
		lookup: lookup,
		sem:    make(chan struct{}, msiMaxConcurrency),
	}
}

func (c *ExecMsiClient) acquireSem(ctx context.Context) error {
	if c.sem == nil {
		return nil
	}
	select {
	case c.sem <- struct{}{}:
		return nil
	case <-ctx.Done():
		return ctx.Err()
	}
}

func (c *ExecMsiClient) releaseSem() {
	if c.sem == nil {
		return
	}
	<-c.sem
}

func defaultMsiRunner(ctx context.Context, args ...string) (string, int, error) {
	cmd := exec.CommandContext(ctx, "msiexec.exe", args...)
	var buf bytes.Buffer
	cmd.Stdout = &buf
	cmd.Stderr = &buf
	err := cmd.Run()
	if err == nil {
		return buf.String(), 0, nil
	}
	var exitErr *exec.ExitError
	if errors.As(err, &exitErr) {
		return buf.String(), exitErr.ExitCode(), err
	}
	return buf.String(), -1, err
}

func selectBestMsiMatch(products []MsiProduct, query MsiQuery) (MsiProduct, bool) {
	var matches []MsiProduct
	for _, p := range products {
		if MatchMsiProduct(p, query) {
			matches = append(matches, p)
		}
	}
	if len(matches) == 0 {
		return MsiProduct{}, false
	}
	sort.Slice(matches, func(i, j int) bool {
		if matches[i].ProductCode != matches[j].ProductCode {
			return matches[i].ProductCode < matches[j].ProductCode
		}
		return matches[i].DisplayName < matches[j].DisplayName
	})
	if wantVer := strings.TrimSpace(query.PreferredVersion); wantVer != "" {
		for _, m := range matches {
			if strings.EqualFold(strings.TrimSpace(m.Version), wantVer) {
				return m, true
			}
		}
	}
	return matches[0], true
}

func (c *ExecMsiClient) FindInstalled(ctx context.Context, query MsiQuery) (MsiProduct, bool, error) {
	products, err := c.lookup(ctx)
	if err != nil {
		return MsiProduct{}, false, err
	}
	prod, ok := selectBestMsiMatch(products, query)
	return prod, ok, nil
}

// Install runs `msiexec /i <msiPath> /qn /norestart [extraArgs...]`.
// Exit codes 0 (ERROR_SUCCESS) and 3010 (ERROR_SUCCESS_REBOOT_REQUIRED) are treated as success.
func (c *ExecMsiClient) Install(ctx context.Context, msiPath string, extraArgs []string) error {
	if err := c.acquireSem(ctx); err != nil {
		return fmt.Errorf("msiexec install %s canceled while waiting for lock: %w", msiPath, err)
	}
	defer c.releaseSem()

	args := make([]string, 0, 4+len(extraArgs))
	args = append(args, "/i", msiPath, "/qn", "/norestart")
	args = append(args, extraArgs...)
	out, code, err := c.runner(ctx, args...)
	if err == nil || code == 0 || code == 3010 {
		return nil
	}
	return fmt.Errorf("msiexec install %s failed (exit %d): %w\n%s", msiPath, code, err, strings.TrimSpace(out))
}

// Uninstall runs `msiexec /x <productCode> /qn /norestart`.
// Exit codes 0, 3010 (reboot required), and 1605 (ERROR_UNKNOWN_PRODUCT: already absent) succeed.
func (c *ExecMsiClient) Uninstall(ctx context.Context, productCode string) error {
	norm := NormalizeProductCode(productCode)
	if norm == "" {
		return errors.New("product_code is required for msiexec uninstall")
	}
	if err := c.acquireSem(ctx); err != nil {
		return fmt.Errorf("msiexec uninstall %s canceled while waiting for lock: %w", norm, err)
	}
	defer c.releaseSem()

	out, code, err := c.runner(ctx, "/x", norm, "/qn", "/norestart")
	if err == nil || code == 0 || code == 3010 || code == 1605 {
		return nil
	}
	return fmt.Errorf("msiexec uninstall %s failed (exit %d): %w\n%s", norm, code, err, strings.TrimSpace(out))
}

// MemoryMsiClient is a thread-safe in-memory MsiClient for tests and non-Windows builds.
type MemoryMsiClient struct {
	mu             sync.Mutex
	products       map[string]MsiProduct
	InstallCalls   [][]string
	UninstallCalls []string
	OnInstall      func(msiPath string, extraArgs []string) (MsiProduct, error)
}

// NewMemoryMsiClient constructs a MemoryMsiClient with optional pre-installed products.
func NewMemoryMsiClient(initial []MsiProduct) *MemoryMsiClient {
	m := make(map[string]MsiProduct, len(initial))
	for _, p := range initial {
		norm := NormalizeProductCode(p.ProductCode)
		p.ProductCode = norm
		m[norm] = p
	}
	return &MemoryMsiClient{products: m}
}

func (c *MemoryMsiClient) FindInstalled(_ context.Context, query MsiQuery) (MsiProduct, bool, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	products := make([]MsiProduct, 0, len(c.products))
	for _, p := range c.products {
		products = append(products, p)
	}
	prod, ok := selectBestMsiMatch(products, query)
	return prod, ok, nil
}

func (c *MemoryMsiClient) Install(_ context.Context, msiPath string, extraArgs []string) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	call := make([]string, 0, 1+len(extraArgs))
	call = append(call, msiPath)
	call = append(call, extraArgs...)
	c.InstallCalls = append(c.InstallCalls, call)
	if c.OnInstall != nil {
		prod, err := c.OnInstall(msiPath, extraArgs)
		if err != nil {
			return err
		}
		prod.ProductCode = NormalizeProductCode(prod.ProductCode)
		c.products[prod.ProductCode] = prod
	}
	return nil
}

func (c *MemoryMsiClient) Uninstall(_ context.Context, productCode string) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	norm := NormalizeProductCode(productCode)
	c.UninstallCalls = append(c.UninstallCalls, norm)
	delete(c.products, norm)
	return nil
}

// RemoveDirect removes a product directly (simulating out-of-band manual uninstall in tests).
func (c *MemoryMsiClient) RemoveDirect(productCode string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	delete(c.products, NormalizeProductCode(productCode))
}
