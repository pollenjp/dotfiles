package backend

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"runtime"
	"sort"
	"strings"
	"sync"
	"time"
)

const (
	// MaxVSCodeUninstallPasses bounds multi-pass dependency-aware extension uninstalls.
	MaxVSCodeUninstallPasses = 4

	defaultVSCodeListTimeout      = 60 * time.Second
	defaultVSCodeInstallTimeout   = 5 * time.Minute
	defaultVSCodeUninstallTimeout = 2 * time.Minute
)

// ErrVSCodeNotFound indicates that the VS Code CLI executable could not be located.
var ErrVSCodeNotFound = errors.New("VS Code CLI (code) not found")

var (
	vscodeExtensionIDPattern      = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9_-]*\.[A-Za-z0-9][A-Za-z0-9_.-]*$`)
	vscodeExtensionVersionPattern = regexp.MustCompile(`^[0-9A-Za-z._+-]+$`)
)

// VSCodeClient abstracts VS Code CLI (`code`) extension queries and install/uninstall actions.
type VSCodeClient interface {
	ListInstalled(ctx context.Context, codeCommand string) (map[string]string, error)
	Install(ctx context.Context, codeCommand, extensionID, version string) error
	Uninstall(ctx context.Context, codeCommand, extensionID string) error
}

// VSCodeRunner executes a resolved VS Code CLI executable directly without a shell
// and returns separate stdout, stderr, and any execution error.
type VSCodeRunner func(ctx context.Context, exe string, args ...string) (stdout string, stderr string, err error)

type vsCodeLookupEnv struct {
	lookPath func(string) (string, error)
	isFile   func(string) bool
	getenv   func(string) string
	goos     string
}

func defaultVSCodeLookupEnv() vsCodeLookupEnv {
	return vsCodeLookupEnv{
		lookPath: exec.LookPath,
		isFile: func(p string) bool {
			info, err := os.Stat(p)
			return err == nil && !info.IsDir()
		},
		getenv: os.Getenv,
		goos:   runtime.GOOS,
	}
}

// NormalizeVSCodeExtensionID normalizes an extension ID to lowercase with surrounding whitespace removed.
func NormalizeVSCodeExtensionID(id string) string {
	return strings.ToLower(strings.TrimSpace(id))
}

// ValidateVSCodeExtensionID verifies that id has the strict <publisher>.<name> format
// without whitespace or shell metacharacters.
func ValidateVSCodeExtensionID(id string) error {
	trimmed := strings.TrimSpace(id)
	if trimmed == "" {
		return errors.New("extension ID must not be empty")
	}
	if !vscodeExtensionIDPattern.MatchString(trimmed) {
		return fmt.Errorf("invalid VS Code extension ID %q: expected <publisher>.<name>", id)
	}
	return nil
}

// ValidateVSCodeExtensionVersion verifies that version is non-empty and contains only safe version characters.
func ValidateVSCodeExtensionVersion(version string) error {
	trimmed := strings.TrimSpace(version)
	if trimmed == "" {
		return errors.New("extension version must not be empty")
	}
	if !vscodeExtensionVersionPattern.MatchString(trimmed) {
		return fmt.Errorf("invalid VS Code extension version %q", version)
	}
	return nil
}

// FormatVSCodeExtensionList formats an extension map as a sorted list of "<id>@<version>" strings.
func FormatVSCodeExtensionList(exts map[string]string) []string {
	if len(exts) == 0 {
		return nil
	}
	ids := make([]string, 0, len(exts))
	for id := range exts {
		ids = append(ids, id)
	}
	sort.Strings(ids)
	out := make([]string, 0, len(ids))
	for _, id := range ids {
		out = append(out, fmt.Sprintf("%s@%s", id, exts[id]))
	}
	return out
}

// ParseVSCodeExtensionsOutput parses the stdout of `code --list-extensions --show-versions`
// into a map keyed by lowercase extension ID.
func ParseVSCodeExtensionsOutput(raw string) map[string]string {
	cleaned := strings.TrimPrefix(raw, "\uFEFF")
	cleaned = strings.ReplaceAll(cleaned, "\r\n", "\n")
	cleaned = strings.ReplaceAll(cleaned, "\r", "\n")

	result := make(map[string]string)
	for _, line := range strings.Split(cleaned, "\n") {
		trimmed := strings.TrimSpace(line)
		if trimmed == "" {
			continue
		}
		id, ver, ok := strings.Cut(trimmed, "@")
		if !ok {
			continue
		}
		id = strings.TrimSpace(id)
		ver = strings.TrimSpace(ver)
		if ValidateVSCodeExtensionID(id) != nil || ValidateVSCodeExtensionVersion(ver) != nil {
			continue
		}
		result[strings.ToLower(id)] = ver
	}
	return result
}

func resolveVSCodeCommandWithEnv(explicit string, env vsCodeLookupEnv) (string, error) {
	trimmed := strings.TrimSpace(explicit)
	if trimmed != "" {
		if strings.ContainsAny(trimmed, `/\`) {
			if env.isFile(trimmed) {
				return trimmed, nil
			}
			return "", fmt.Errorf("%w: explicit code_command %q does not exist", ErrVSCodeNotFound, trimmed)
		}
		if env.goos == "windows" && filepath.Ext(trimmed) == "" {
			if p, err := env.lookPath(trimmed + ".cmd"); err == nil && p != "" {
				return p, nil
			}
		}
		if p, err := env.lookPath(trimmed); err == nil && p != "" {
			return p, nil
		}
		return "", fmt.Errorf("%w: explicit code_command %q not found in PATH", ErrVSCodeNotFound, trimmed)
	}

	// Prefer code.cmd before code so Windows resolves the batch wrapper instead of the POSIX sh script.
	for _, name := range []string{"code.cmd", "code"} {
		if p, err := env.lookPath(name); err == nil && p != "" {
			return p, nil
		}
	}

	if localAppData := strings.TrimSpace(env.getenv("LOCALAPPDATA")); localAppData != "" {
		cand := filepath.Join(localAppData, "Programs", "Microsoft VS Code", "bin", "code.cmd")
		if env.isFile(cand) {
			return cand, nil
		}
	}

	programFiles := strings.TrimSpace(env.getenv("ProgramFiles"))
	if programFiles == "" {
		programFiles = strings.TrimSpace(env.getenv("PROGRAMFILES"))
	}
	if programFiles != "" {
		cand := filepath.Join(programFiles, "Microsoft VS Code", "bin", "code.cmd")
		if env.isFile(cand) {
			return cand, nil
		}
	}

	return "", fmt.Errorf(
		"%w: searched PATH (code.cmd, code), %%LOCALAPPDATA%%\\Programs\\Microsoft VS Code\\bin\\code.cmd, and %%ProgramFiles%%\\Microsoft VS Code\\bin\\code.cmd; set code_command if VS Code is installed elsewhere",
		ErrVSCodeNotFound,
	)
}

// ResolveVSCodeCommand locates the VS Code CLI executable using explicit override or default discovery order.
func ResolveVSCodeCommand(explicit string) (string, error) {
	return resolveVSCodeCommandWithEnv(explicit, defaultVSCodeLookupEnv())
}

// ExecVSCodeClient invokes the VS Code CLI directly (serialized to avoid extensions.json races).
type ExecVSCodeClient struct {
	runner VSCodeRunner
	env    vsCodeLookupEnv
	sem    chan struct{}
}

// NewExecVSCodeClient constructs a VSCodeClient backed by the real `code` CLI (or custom runner in tests).
func NewExecVSCodeClient(runner VSCodeRunner) *ExecVSCodeClient {
	if runner == nil {
		runner = defaultVSCodeRunner
	}
	return &ExecVSCodeClient{
		runner: runner,
		env:    defaultVSCodeLookupEnv(),
		sem:    make(chan struct{}, 1),
	}
}

func defaultVSCodeRunner(ctx context.Context, exe string, args ...string) (string, string, error) {
	cmd := exec.CommandContext(ctx, exe, args...)
	var stdout, stderr bytes.Buffer
	cmd.Stdout = &stdout
	cmd.Stderr = &stderr
	err := cmd.Run()
	return stdout.String(), stderr.String(), err
}

func (c *ExecVSCodeClient) acquireSem(ctx context.Context) error {
	select {
	case c.sem <- struct{}{}:
		return nil
	case <-ctx.Done():
		return ctx.Err()
	}
}

func (c *ExecVSCodeClient) releaseSem() {
	<-c.sem
}

func (c *ExecVSCodeClient) run(ctx context.Context, timeout time.Duration, codeCommand string, args ...string) (string, string, error) {
	exe, err := resolveVSCodeCommandWithEnv(codeCommand, c.env)
	if err != nil {
		return "", "", err
	}
	if err := c.acquireSem(ctx); err != nil {
		return "", "", err
	}
	defer c.releaseSem()

	callCtx, cancel := context.WithTimeout(ctx, timeout)
	defer cancel()
	return c.runner(callCtx, exe, args...)
}

func formatVSCodeError(action, target, stdout, stderr string, err error) error {
	var parts []string
	if s := strings.TrimSpace(stderr); s != "" {
		parts = append(parts, s)
	}
	if s := strings.TrimSpace(stdout); s != "" {
		parts = append(parts, s)
	}
	subject := action
	if target != "" {
		subject = action + " " + target
	}
	if len(parts) > 0 {
		return fmt.Errorf("code %s failed: %w\n%s", subject, err, strings.Join(parts, "\n"))
	}
	return fmt.Errorf("code %s failed: %w", subject, err)
}

// ListInstalled returns all currently installed VS Code extensions keyed by lowercase ID.
func (c *ExecVSCodeClient) ListInstalled(ctx context.Context, codeCommand string) (map[string]string, error) {
	stdout, stderr, err := c.run(ctx, defaultVSCodeListTimeout, codeCommand, "--list-extensions", "--show-versions")
	if err != nil {
		if errors.Is(err, ErrVSCodeNotFound) {
			return nil, err
		}
		return nil, formatVSCodeError("--list-extensions --show-versions", "", stdout, stderr, err)
	}
	return ParseVSCodeExtensionsOutput(stdout), nil
}

// Install installs an exact VS Code extension version with `--force`.
func (c *ExecVSCodeClient) Install(ctx context.Context, codeCommand, extensionID, version string) error {
	if err := ValidateVSCodeExtensionID(extensionID); err != nil {
		return err
	}
	if err := ValidateVSCodeExtensionVersion(version); err != nil {
		return err
	}
	spec := NormalizeVSCodeExtensionID(extensionID) + "@" + strings.TrimSpace(version)
	stdout, stderr, err := c.run(ctx, defaultVSCodeInstallTimeout, codeCommand, "--install-extension", spec, "--force")
	if err != nil {
		if errors.Is(err, ErrVSCodeNotFound) {
			return err
		}
		return formatVSCodeError("--install-extension", spec, stdout, stderr, err)
	}
	return nil
}

// Uninstall removes an installed VS Code extension by ID.
func (c *ExecVSCodeClient) Uninstall(ctx context.Context, codeCommand, extensionID string) error {
	if err := ValidateVSCodeExtensionID(extensionID); err != nil {
		return err
	}
	normID := NormalizeVSCodeExtensionID(extensionID)
	stdout, stderr, err := c.run(ctx, defaultVSCodeUninstallTimeout, codeCommand, "--uninstall-extension", normID)
	if err != nil {
		if errors.Is(err, ErrVSCodeNotFound) {
			return err
		}
		return formatVSCodeError("--uninstall-extension", normID, stdout, stderr, err)
	}
	return nil
}

// MemoryVSCodeClient is a thread-safe in-memory VSCodeClient for unit and acceptance tests.
// Dependencies maps an extension ID to the extension IDs it depends on (so uninstalling a
// target fails while any installed extension depends on it).
type MemoryVSCodeClient struct {
	mu             sync.Mutex
	installed      map[string]string
	Dependencies   map[string][]string
	NotFound       bool
	ListCalls      int
	InstallCalls   []string
	UninstallCalls []string
}

// NewMemoryVSCodeClient constructs a MemoryVSCodeClient with optional initial extensions.
func NewMemoryVSCodeClient(initial map[string]string) *MemoryVSCodeClient {
	m := make(map[string]string, len(initial))
	for id, ver := range initial {
		m[NormalizeVSCodeExtensionID(id)] = ver
	}
	return &MemoryVSCodeClient{
		installed:    m,
		Dependencies: make(map[string][]string),
	}
}

// SetDirect directly overwrites or adds an installed extension (simulating out-of-band VS Code changes).
func (m *MemoryVSCodeClient) SetDirect(extensionID, version string) {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.installed[NormalizeVSCodeExtensionID(extensionID)] = version
}

// RemoveDirect directly removes an installed extension (simulating out-of-band VS Code changes).
func (m *MemoryVSCodeClient) RemoveDirect(extensionID string) {
	m.mu.Lock()
	defer m.mu.Unlock()
	delete(m.installed, NormalizeVSCodeExtensionID(extensionID))
}

// Snapshot returns a copy of currently installed extensions.
func (m *MemoryVSCodeClient) Snapshot() map[string]string {
	m.mu.Lock()
	defer m.mu.Unlock()
	out := make(map[string]string, len(m.installed))
	for k, v := range m.installed {
		out[k] = v
	}
	return out
}

func (m *MemoryVSCodeClient) ListInstalled(_ context.Context, _ string) (map[string]string, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.ListCalls++
	if m.NotFound {
		return nil, ErrVSCodeNotFound
	}
	out := make(map[string]string, len(m.installed))
	for k, v := range m.installed {
		out[k] = v
	}
	return out, nil
}

func (m *MemoryVSCodeClient) Install(_ context.Context, _, extensionID, version string) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.NotFound {
		return ErrVSCodeNotFound
	}
	normID := NormalizeVSCodeExtensionID(extensionID)
	m.InstallCalls = append(m.InstallCalls, normID+"@"+version)
	m.installed[normID] = version
	return nil
}

func (m *MemoryVSCodeClient) Uninstall(_ context.Context, _, extensionID string) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.NotFound {
		return ErrVSCodeNotFound
	}
	normID := NormalizeVSCodeExtensionID(extensionID)
	m.UninstallCalls = append(m.UninstallCalls, normID)
	var dependents []string
	for ext, deps := range m.Dependencies {
		extNorm := NormalizeVSCodeExtensionID(ext)
		if _, ok := m.installed[extNorm]; !ok {
			continue
		}
		for _, dep := range deps {
			if NormalizeVSCodeExtensionID(dep) == normID {
				dependents = append(dependents, extNorm)
				break
			}
		}
	}
	if len(dependents) > 0 {
		sort.Strings(dependents)
		return fmt.Errorf("Cannot uninstall '%s'. '%s' depends on this.", normID, strings.Join(dependents, "', '"))
	}
	delete(m.installed, normID)
	return nil
}
