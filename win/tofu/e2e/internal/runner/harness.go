package runner

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"time"

	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/config"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/report"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/tfgen"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/winos"
)

// ErrSkip signals that a test case was intentionally skipped.
type ErrSkip struct {
	Reason string
}

func (e ErrSkip) Error() string {
	return e.Reason
}

// CmdResult captures stdout, stderr, combined output, and exit code of a subprocess.
type CmdResult struct {
	ExitCode int
	Stdout   string
	Stderr   string
	Combined string
	Duration time.Duration
}

// Suite orchestrates execution of selected E2E cases and report generation.
type Suite struct {
	Opts          config.Options
	RunnerBin     string
	ProviderBin   string
	SelfBin       string
	ShellExe      string
	WorkRoot      string
	OutDir        string
	SharedTofuDir string
	Stdout        io.Writer
}

// NewSuite prepares paths and resolves required binaries for running E2E cases on Windows.
func NewSuite(opts config.Options, stdout io.Writer) (*Suite, error) {
	if stdout == nil {
		stdout = io.Discard
	}
	if runtime.GOOS != "windows" {
		return nil, fmt.Errorf("win-tofu-e2e execution requires Windows (current OS: %s); run `go test ./...` on Linux for unit tests", runtime.GOOS)
	}

	runnerBin, err := resolveRequiredBin(opts.RunnerBin, []string{
		filepath.Join(opts.RepoRoot, "win", "runner", "target", "debug", "dotfiles-win.exe"),
		filepath.Join(opts.RepoRoot, "win", "runner", "target", "release", "dotfiles-win.exe"),
	}, "-runner-bin")
	if err != nil {
		return nil, err
	}

	providerBin, err := resolveRequiredBin(opts.ProviderBin, []string{
		filepath.Join(opts.RepoRoot, "dist", "terraform-provider-windotfiles.exe"),
	}, "-provider-bin")
	if err != nil {
		return nil, err
	}

	selfBin, err := os.Executable()
	if err != nil {
		return nil, fmt.Errorf("resolve current executable: %w", err)
	}

	shellExe, err := resolveShellExecutable(opts.Shell)
	if err != nil {
		return nil, err
	}

	workRoot := strings.TrimSpace(opts.WorkDir)
	if workRoot == "" {
		base := ""
		if rt := strings.TrimSpace(os.Getenv("RUNNER_TEMP")); rt != "" {
			if sameVolume(rt, opts.RepoRoot) {
				base = rt
			}
		}
		tmp, err := os.MkdirTemp(base, "win-tofu-e2e-*")
		if err != nil {
			return nil, fmt.Errorf("create work dir: %w", err)
		}
		workRoot = tmp
	} else {
		workRoot, err = filepath.Abs(workRoot)
		if err != nil {
			return nil, fmt.Errorf("abs -work-dir: %w", err)
		}
		if err := os.MkdirAll(workRoot, 0o755); err != nil {
			return nil, fmt.Errorf("create -work-dir %s: %w", workRoot, err)
		}
	}

	outDir := strings.TrimSpace(opts.OutDir)
	if outDir == "" {
		outDir = filepath.Join(workRoot, "out")
	} else {
		outDir, err = filepath.Abs(outDir)
		if err != nil {
			return nil, fmt.Errorf("abs -out-dir: %w", err)
		}
	}
	if err := os.MkdirAll(filepath.Join(outDir, "logs"), 0o755); err != nil {
		return nil, fmt.Errorf("create logs dir: %w", err)
	}

	sharedTofuDir := filepath.Join(workRoot, "_shared-opentofu")
	if err := os.MkdirAll(sharedTofuDir, 0o755); err != nil {
		return nil, fmt.Errorf("create shared opentofu cache dir: %w", err)
	}
	if strings.TrimSpace(opts.TofuBin) != "" {
		src, err := filepath.Abs(opts.TofuBin)
		if err != nil {
			return nil, fmt.Errorf("abs -tofu-bin: %w", err)
		}
		if err := copyFile(src, filepath.Join(sharedTofuDir, "tofu.exe"), 0o755); err != nil {
			return nil, fmt.Errorf("seed shared tofu.exe from -tofu-bin: %w", err)
		}
	}

	return &Suite{
		Opts:          opts,
		RunnerBin:     runnerBin,
		ProviderBin:   providerBin,
		SelfBin:       selfBin,
		ShellExe:      shellExe,
		WorkRoot:      workRoot,
		OutDir:        outDir,
		SharedTofuDir: sharedTofuDir,
		Stdout:        stdout,
	}, nil
}

func resolveRequiredBin(explicit string, fallbacks []string, flagName string) (string, error) {
	if strings.TrimSpace(explicit) != "" {
		abs, err := filepath.Abs(explicit)
		if err != nil {
			return "", fmt.Errorf("abs %s %q: %w", flagName, explicit, err)
		}
		info, err := os.Stat(abs)
		if err != nil || info.IsDir() {
			return "", fmt.Errorf("%s %q does not exist as a file", flagName, abs)
		}
		return abs, nil
	}
	for _, cand := range fallbacks {
		if info, err := os.Stat(cand); err == nil && !info.IsDir() {
			abs, err := filepath.Abs(cand)
			if err == nil {
				return abs, nil
			}
			return cand, nil
		}
	}
	return "", fmt.Errorf("%s is required (none of default locations existed)", flagName)
}

func resolveShellExecutable(shell string) (string, error) {
	var candidates []string
	if shell == config.ShellPowerShell {
		candidates = []string{"powershell.exe", "powershell"}
	} else {
		candidates = []string{"pwsh.exe", "pwsh"}
	}
	for _, name := range candidates {
		if p, err := exec.LookPath(name); err == nil {
			return p, nil
		}
	}
	return "", fmt.Errorf("requested -shell=%s executable not found in PATH", shell)
}

func sameVolume(a, b string) bool {
	va := strings.ToUpper(filepath.VolumeName(a))
	vb := strings.ToUpper(filepath.VolumeName(b))
	return va != "" && va == vb
}

type caseDef struct {
	ID    string
	Title string
	Fn    func(ctx context.Context, c *CaseContext) error
}

func (s *Suite) registry() map[string]caseDef {
	return map[string]caseDef{
		"T1":              {ID: "T1", Title: "基盤導入・冪等性", Fn: runT1},
		"T2":              {ID: "T2", Title: "Tier 1 軽量設定の完全ライフサイクル", Fn: runT2},
		"T3":              {ID: "T3", Title: "json_merge & 3-way 衝突 3 択ガード", Fn: runT3},
		"T4":              {ID: "T4", Title: "Release バイナリ + Scheduled Task", Fn: runT4},
		"T5":              {ID: "T5", Title: "per-user MSI 3 種", Fn: runT5},
		"T6":              {ID: "T6", Title: "winget_package 往復", Fn: runT6},
		"T7":              {ID: "T7", Title: "origin=adopted 保護 & state CLI", Fn: runT7},
		"T8":              {ID: "T8", Title: "[段 2: 画面] 撤去前提ガード", Fn: runT8},
		"T9":              {ID: "T9", Title: "二重管理防止スキップ & Provider lock 復旧", Fn: runT9},
		config.CaseCustom: {ID: config.CaseCustom, Title: "カスタム pilot_steps 往復", Fn: runCustom},
	}
}

// Run executes all selected cases sequentially, writes reports/logs, and returns the Report.
func (s *Suite) Run(ctx context.Context) (report.Report, error) {
	started := time.Now()
	defs := s.registry()
	results := make([]report.CaseResult, 0, len(s.Opts.Cases))

	for _, id := range s.Opts.Cases {
		def, ok := defs[id]
		if !ok {
			return report.Report{}, fmt.Errorf("internal error: unregistered case %q", id)
		}
		res := s.runOne(ctx, def)
		results = append(results, res)
		_, _ = fmt.Fprintf(s.Stdout, "[%s] %s (%s) %.1fs\n", res.Status, res.ID, res.Title, float64(res.DurationMS)/1000.0)
		if res.Error != "" {
			_, _ = fmt.Fprintf(s.Stdout, "    error: %s\n", res.Error)
		}
		if res.SkipReason != "" {
			_, _ = fmt.Fprintf(s.Stdout, "    skip: %s\n", res.SkipReason)
		}
	}

	if !s.Opts.KeepWork && strings.TrimSpace(s.Opts.WorkDir) == "" {
		_ = os.RemoveAll(s.WorkRoot)
	}

	finished := time.Now()
	rep := report.Build(started, finished, report.ConfigSummary{
		Cases:      s.Opts.Cases,
		PilotSteps: s.Opts.PilotSteps,
		Suite:      s.Opts.Suite,
		WingetMode: s.Opts.WingetMode,
		Shell:      s.Opts.Shell,
	}, results)

	if err := report.WriteFiles(s.OutDir, rep, s.Opts.SummaryFile); err != nil {
		return rep, err
	}
	return rep, nil
}

func (s *Suite) runOne(ctx context.Context, def caseDef) report.CaseResult {
	start := time.Now()
	logRel := filepath.ToSlash(filepath.Join("logs", def.ID+".log"))
	logPath := filepath.Join(s.OutDir, "logs", def.ID+".log")

	caseDir := filepath.Join(s.WorkRoot, def.ID)
	_ = os.RemoveAll(caseDir)
	homeDir := filepath.Join(caseDir, "home")
	localAppData := filepath.Join(homeDir, "AppData", "Local")
	appData := filepath.Join(homeDir, "AppData", "Roaming")
	tofuDir := filepath.Join(caseDir, "tofu")
	stubBinDir := filepath.Join(caseDir, "stub-bin")
	hostFile := filepath.Join(caseDir, "host.toml")

	cc := &CaseContext{
		Suite:        s,
		CaseID:       def.ID,
		CaseDir:      caseDir,
		HomeDir:      homeDir,
		LocalAppData: localAppData,
		AppData:      appData,
		TofuDir:      tofuDir,
		StubBinDir:   stubBinDir,
		HostFile:     hostFile,
		ExtraEnv:     map[string]string{},
	}

	cc.Logf("=== Case %s: %s ===", def.ID, def.Title)
	cc.Logf("workDir=%s shell=%s wingetMode=%s suite=%s", caseDir, s.Opts.Shell, s.Opts.WingetMode, s.Opts.Suite)

	var runErr error
	for _, d := range []string{homeDir, localAppData, appData, tofuDir, stubBinDir} {
		if err := os.MkdirAll(d, 0o755); err != nil {
			runErr = fmt.Errorf("create sandbox dir %s: %w", d, err)
			break
		}
	}
	if runErr == nil {
		runErr = def.Fn(ctx, cc)
	}

	// Best-effort cleanup of processes and sandbox directory.
	if !s.Opts.KeepWork {
		_ = winos.StopProcessesUnderDir(context.Background(), s.ShellExe, caseDir)
		if rmErr := os.RemoveAll(caseDir); rmErr != nil {
			cc.Logf("cleanup warning: remove %s: %v", caseDir, rmErr)
		}
	}

	_ = os.WriteFile(logPath, cc.logBuf.Bytes(), 0o644)

	res := report.CaseResult{
		ID:         def.ID,
		Title:      def.Title,
		DurationMS: time.Since(start).Milliseconds(),
		LogFile:    logRel,
		Assertions: cc.Assertions,
	}
	if runErr != nil {
		var skipErr ErrSkip
		if errors.As(runErr, &skipErr) {
			res.Status = report.StatusSkip
			res.SkipReason = skipErr.Reason
		} else {
			res.Status = report.StatusFail
			res.Error = runErr.Error()
		}
	} else {
		res.Status = report.StatusPass
	}
	return res
}

// CaseContext provides sandboxed execution, logging, assertions, and state inspection for a test case.
type CaseContext struct {
	Suite           *Suite
	CaseID          string
	CaseDir         string
	HomeDir         string
	LocalAppData    string
	AppData         string
	TofuDir         string
	StubBinDir      string
	HostFile        string
	PrependPathDirs []string
	ExtraEnv        map[string]string
	Assertions      []string

	logBuf bytes.Buffer
}

// Logf writes a timestamped line to the case log buffer.
func (c *CaseContext) Logf(format string, args ...any) {
	ts := time.Now().UTC().Format("15:04:05.000")
	_, _ = fmt.Fprintf(&c.logBuf, "[%s] "+format+"\n", append([]any{ts}, args...)...)
}

// AssertOK records a passed assertion in the case log and report.
func (c *CaseContext) AssertOK(msg string) {
	c.Assertions = append(c.Assertions, msg)
	c.Logf("ASSERT OK: %s", msg)
}

// BaseModuleDir returns the path to win/tofu/modules/base in the repo.
func (c *CaseContext) BaseModuleDir() string {
	return filepath.Join(c.Suite.Opts.RepoRoot, "win", "tofu", "modules", "base")
}

// StateFilePath returns the isolated terraform.tfstate path for this sandbox.
func (c *CaseContext) StateFilePath() string {
	return filepath.Join(c.LocalAppData, "dotfiles", "tofu", "terraform.tfstate")
}

// LockSyncPath returns the isolated lock-sync.json path for this sandbox.
func (c *CaseContext) LockSyncPath() string {
	return filepath.Join(c.LocalAppData, "dotfiles", "tofu", "lock-sync.json")
}

// ProviderMirrorBinPath returns the expected provider exe path inside this sandbox's mirror.
func (c *CaseContext) ProviderMirrorBinPath() string {
	ver := c.Suite.Opts.ProviderVersion
	return filepath.Join(
		c.LocalAppData, "dotfiles", "tofu", "mirror",
		"registry.opentofu.org", "pollenjp", "windotfiles",
		ver, "windows_amd64",
		fmt.Sprintf("terraform-provider-windotfiles_v%s.exe", ver),
	)
}

// WriteHostTOML writes host.toml for this case.
func (c *CaseContext) WriteHostTOML(group string, tools map[string]bool) error {
	content := tfgen.RenderHostTOML(group, tools)
	c.Logf("write host.toml (%s):\n%s", c.HostFile, content)
	return os.WriteFile(c.HostFile, []byte(content), 0o644)
}

// WriteMainTF renders and writes main.tf into dir (defaults to c.TofuDir if dir == "").
func (c *CaseContext) WriteMainTF(dir string, spec tfgen.MainTFSpec) error {
	if dir == "" {
		dir = c.TofuDir
	}
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	spec.ProviderVersion = c.Suite.Opts.ProviderVersion
	spec.ModuleSource = tfgen.ComputeModuleSource(dir, c.BaseModuleDir())
	spec.RepoRoot = c.Suite.Opts.RepoRoot
	spec.UserProfile = c.HomeDir
	spec.LocalAppData = c.LocalAppData
	if spec.Group == "" {
		spec.Group = "minimum"
	}
	rendered := tfgen.RenderMainTF(spec)
	target := filepath.Join(dir, "main.tf")
	c.Logf("write main.tf (%s):\n%s", target, rendered)
	return os.WriteFile(target, []byte(rendered), 0o644)
}

// InstallStubBinary copies win-tofu-e2e.exe to StubBinDir/<exeName> for multi-call stubbing.
func (c *CaseContext) InstallStubBinary(exeName string) (string, error) {
	dst := filepath.Join(c.StubBinDir, exeName)
	if err := copyFile(c.Suite.SelfBin, dst, 0o755); err != nil {
		return "", fmt.Errorf("install stub %s: %w", exeName, err)
	}
	return dst, nil
}

// EnsureTofuAndProvider seeds tofu.exe (from the shared SHA-256-verified cache, downloading
// once via Install-OpenTofu.ps1 if not yet cached) and runs `dotfiles apply --steps tofu-provider`
// so this case's isolated LOCALAPPDATA has both tofu.exe and the locally built Go Provider.
func (c *CaseContext) EnsureTofuAndProvider(ctx context.Context) error {
	sharedExe := filepath.Join(c.Suite.SharedTofuDir, "tofu.exe")
	if _, err := os.Stat(sharedExe); err != nil {
		c.Logf("shared tofu.exe not yet cached; installing via Install-OpenTofu.ps1 -InstallDir %s", c.Suite.SharedTofuDir)
		scriptPath := filepath.Join(c.Suite.Opts.RepoRoot, "win", "opentofu", "Install-OpenTofu.ps1")
		res, runErr := c.RunCmd(ctx, 5*time.Minute, nil, c.Suite.ShellExe,
			"-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
			"-File", scriptPath, "-InstallDir", c.Suite.SharedTofuDir)
		if runErr != nil || res.ExitCode != 0 {
			return cmdErr("bootstrap shared tofu.exe", res, runErr)
		}
	}

	destDir := filepath.Join(c.LocalAppData, "Programs", "opentofu")
	if err := os.MkdirAll(destDir, 0o755); err != nil {
		return err
	}
	if err := copyFile(sharedExe, filepath.Join(destDir, "tofu.exe"), 0o755); err != nil {
		return fmt.Errorf("copy tofu.exe into sandbox: %w", err)
	}
	sharedMeta := filepath.Join(c.Suite.SharedTofuDir, ".dotfiles-version.json")
	if _, err := os.Stat(sharedMeta); err == nil {
		_ = copyFile(sharedMeta, filepath.Join(destDir, ".dotfiles-version.json"), 0o644)
	}

	res, err := c.RunDotfiles(ctx, 3*time.Minute, nil,
		"apply", "--steps", "tofu-provider", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil {
		return fmt.Errorf("seed tofu-provider failed: %w", err)
	}
	if res.ExitCode != 0 {
		return fmt.Errorf("seed tofu-provider exited %d:\n%s", res.ExitCode, res.Combined)
	}
	return nil
}

// RunDotfiles executes dotfiles-win.exe in this case's isolated sandbox environment.
func (c *CaseContext) RunDotfiles(ctx context.Context, timeout time.Duration, envOverrides map[string]string, args ...string) (CmdResult, error) {
	return c.RunCmd(ctx, timeout, envOverrides, c.Suite.RunnerBin, args...)
}

// RunCmd executes program with isolated sandbox environment and logs full output.
func (c *CaseContext) RunCmd(ctx context.Context, timeout time.Duration, envOverrides map[string]string, program string, args ...string) (CmdResult, error) {
	if timeout <= 0 {
		timeout = 5 * time.Minute
	}
	runCtx, cancel := context.WithTimeout(ctx, timeout)
	defer cancel()

	mergedOverrides := map[string]string{
		"USERPROFILE":                c.HomeDir,
		"HOME":                       c.HomeDir,
		"LOCALAPPDATA":               c.LocalAppData,
		"APPDATA":                    c.AppData,
		"USERNAME":                   "e2euser",
		"COMPUTERNAME":               "e2esandbox",
		"NO_COLOR":                   "1",
		"DOTFILES_TOFU_PROVIDER_BIN": c.Suite.ProviderBin,
	}
	for k, v := range c.ExtraEnv {
		mergedOverrides[k] = v
	}
	for k, v := range envOverrides {
		mergedOverrides[k] = v
	}

	env := BuildIsolatedEnv(os.Environ(), mergedOverrides, c.PrependPathDirs, c.Suite.Opts.Shell)

	c.Logf("$ %s %s", program, strings.Join(args, " "))
	start := time.Now()
	cmd := exec.CommandContext(runCtx, program, args...)
	cmd.Env = env
	var stdoutBuf, stderrBuf bytes.Buffer
	cmd.Stdout = &stdoutBuf
	cmd.Stderr = &stderrBuf

	err := cmd.Run()
	dur := time.Since(start)
	exitCode := 0
	if err != nil {
		var exitErr *exec.ExitError
		if errors.As(err, &exitErr) {
			exitCode = exitErr.ExitCode()
			err = nil
		}
	}

	combined := stdoutBuf.String()
	if stderrBuf.Len() > 0 {
		if combined != "" && !strings.HasSuffix(combined, "\n") {
			combined += "\n"
		}
		combined += stderrBuf.String()
	}

	c.Logf("-> exit=%d duration=%.2fs", exitCode, dur.Seconds())
	if strings.TrimSpace(combined) != "" {
		for _, line := range strings.Split(strings.TrimRight(strings.ReplaceAll(combined, "\r\n", "\n"), "\n"), "\n") {
			c.Logf("   | %s", line)
		}
	}
	if err != nil {
		c.Logf("   ! exec error: %v", err)
	}

	return CmdResult{
		ExitCode: exitCode,
		Stdout:   stdoutBuf.String(),
		Stderr:   stderrBuf.String(),
		Combined: combined,
		Duration: dur,
	}, err
}

// BuildIsolatedEnv returns a copy of baseEnv with case overrides applied,
// DOTFILES_FORCE cleared unless explicitly overridden, PATH filtered for -shell=powershell,
// and prependPathDirs placed at the front of PATH.
func BuildIsolatedEnv(baseEnv []string, overrides map[string]string, prependPathDirs []string, shell string) []string {
	removeKeys := map[string]bool{
		"DOTFILES_FORCE":                     true,
		"DOTFILES_TOFU_PROVIDER_LOCAL_BUILD": true,
	}
	overrideUpper := make(map[string]string, len(overrides))
	for k := range overrides {
		overrideUpper[strings.ToUpper(k)] = k
	}

	var currentPath string
	env := make([]string, 0, len(baseEnv)+len(overrides)+2)
	for _, entry := range baseEnv {
		k, v, ok := strings.Cut(entry, "=")
		if !ok {
			continue
		}
		upper := strings.ToUpper(k)
		if upper == "PATH" {
			currentPath = v
			continue
		}
		if _, isOverride := overrideUpper[upper]; isOverride {
			continue
		}
		if removeKeys[upper] {
			continue
		}
		env = append(env, entry)
	}

	for k, v := range overrides {
		if strings.EqualFold(k, "PATH") {
			currentPath = v
			continue
		}
		env = append(env, k+"="+v)
	}

	if shell == config.ShellPowerShell {
		currentPath = FilterOutPwshFromPath(currentPath, fileExists)
	}

	sep := string(os.PathListSeparator)
	if len(prependPathDirs) > 0 {
		prefix := strings.Join(prependPathDirs, sep)
		if currentPath != "" {
			currentPath = prefix + sep + currentPath
		} else {
			currentPath = prefix
		}
	}
	env = append(env, "PATH="+currentPath)
	return env
}

// FilterOutPwshFromPath removes directories containing pwsh.exe (unless they also contain
// core Windows executables like powershell.exe or cmd.exe) so dotfiles-win falls back to PS 5.1.
func FilterOutPwshFromPath(pathVal string, existsFn func(string) bool) string {
	sep := ";"
	if !strings.Contains(pathVal, ";") && strings.Contains(pathVal, ":") {
		sep = ":"
	}
	parts := strings.Split(pathVal, sep)
	kept := make([]string, 0, len(parts))
	for _, dir := range parts {
		trimmed := strings.TrimSpace(dir)
		if trimmed == "" {
			continue
		}
		hasPwsh := existsFn(filepath.Join(trimmed, "pwsh.exe")) || existsFn(filepath.Join(trimmed, "pwsh"))
		if hasPwsh {
			hasCore := existsFn(filepath.Join(trimmed, "powershell.exe")) ||
				existsFn(filepath.Join(trimmed, "cmd.exe")) ||
				existsFn(filepath.Join(trimmed, "msiexec.exe"))
			if !hasCore {
				continue
			}
		}
		kept = append(kept, dir)
	}
	return strings.Join(kept, sep)
}

func fileExists(p string) bool {
	info, err := os.Stat(p)
	return err == nil && !info.IsDir()
}

// StateInstance represents one managed resource instance read from terraform.tfstate.
type StateInstance struct {
	Address    string
	Type       string
	Name       string
	Origin     string
	Attributes map[string]any
}

// ParseTFState reads managed resource instances from a terraform.tfstate JSON payload.
func ParseTFState(data []byte) ([]StateInstance, error) {
	var raw struct {
		Resources []struct {
			Mode      string `json:"mode"`
			Module    string `json:"module"`
			Type      string `json:"type"`
			Name      string `json:"name"`
			Instances []struct {
				IndexKey   any            `json:"index_key"`
				Attributes map[string]any `json:"attributes"`
			} `json:"instances"`
		} `json:"resources"`
	}
	if err := json.Unmarshal(data, &raw); err != nil {
		return nil, fmt.Errorf("parse terraform.tfstate: %w", err)
	}
	var out []StateInstance
	for _, r := range raw.Resources {
		if r.Mode == "data" {
			continue
		}
		for _, inst := range r.Instances {
			suffix := ""
			switch k := inst.IndexKey.(type) {
			case string:
				suffix = fmt.Sprintf("[%q]", k)
			case float64:
				suffix = fmt.Sprintf("[%d]", int(k))
			}
			short := fmt.Sprintf("%s.%s%s", r.Type, r.Name, suffix)
			addr := short
			if r.Module != "" {
				addr = r.Module + "." + short
			}
			origin := ""
			if v, ok := inst.Attributes["origin"].(string); ok {
				origin = v
			}
			out = append(out, StateInstance{
				Address:    addr,
				Type:       r.Type,
				Name:       r.Name,
				Origin:     origin,
				Attributes: inst.Attributes,
			})
		}
	}
	return out, nil
}

// ReadStateInstances loads all managed resource instances from this case's terraform.tfstate.
func (c *CaseContext) ReadStateInstances() ([]StateInstance, error) {
	b, err := os.ReadFile(c.StateFilePath())
	if err != nil {
		return nil, fmt.Errorf("read state %s: %w", c.StateFilePath(), err)
	}
	return ParseTFState(b)
}

func copyFile(src, dst string, perm os.FileMode) error {
	data, err := os.ReadFile(src)
	if err != nil {
		return err
	}
	if err := os.MkdirAll(filepath.Dir(dst), 0o755); err != nil {
		return err
	}
	return os.WriteFile(dst, data, perm)
}

// CopyWithOverlayTrailer copies src to dst and appends a harmless trailing byte overlay
// (valid in PE binaries) so the resulting binary has a different SHA-256 digest while
// remaining executable.
func CopyWithOverlayTrailer(src, dst string, trailer []byte) (string, error) {
	data, err := os.ReadFile(src)
	if err != nil {
		return "", err
	}
	out := make([]byte, 0, len(data)+len(trailer))
	out = append(out, data...)
	out = append(out, trailer...)
	if err := os.MkdirAll(filepath.Dir(dst), 0o755); err != nil {
		return "", err
	}
	if err := os.WriteFile(dst, out, 0o755); err != nil {
		return "", err
	}
	sum := sha256.Sum256(out)
	return hex.EncodeToString(sum[:]), nil
}

func sha256File(path string) (string, error) {
	data, err := os.ReadFile(path)
	if err != nil {
		return "", err
	}
	sum := sha256.Sum256(data)
	return hex.EncodeToString(sum[:]), nil
}

func cmdErr(label string, res CmdResult, err error) error {
	if err != nil {
		return fmt.Errorf("%s failed (exec error): %w\n%s", label, err, res.Combined)
	}
	return fmt.Errorf("%s failed (exit %d):\n%s", label, res.ExitCode, res.Combined)
}

func detailErr(msg string, err error) error {
	if err != nil {
		return fmt.Errorf("%s: %w", msg, err)
	}
	return errors.New(msg)
}
