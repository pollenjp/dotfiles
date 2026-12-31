package config

import (
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strings"
)

// dotfiles-ref.LINT.IfChange(win-tofu-e2e-inputs)
const (
	SuiteStandard = "standard"
	SuiteFull     = "full"

	WingetModeStub = "stub"
	WingetModeSkip = "skip"
	WingetModeReal = "real"

	ShellPwsh       = "pwsh"
	ShellPowerShell = "powershell"

	CaseCustom = "CUSTOM"
)

// AllStandardCases is the canonical ordered list of built-in E2E test cases.
var AllStandardCases = []string{"T1", "T2", "T3", "T4", "T5", "T6", "T7", "T8", "T9"}

// dotfiles-ref.LINT.ThenChange(.github/workflows/win-tofu-e2e.yml:win-tofu-e2e-inputs)

// Options holds validated CLI configuration for the E2E suite.
type Options struct {
	CasesRaw      string
	PilotStepsRaw string
	Cases         []string
	PilotSteps    []string
	Suite         string
	WingetMode    string
	Shell         string
	RepoRoot      string
	RunnerBin     string
	ProviderBin   string
	TofuBin       string
	OutDir        string
	WorkDir       string
	SummaryFile   string
	KeepWork      bool

	SupportedPilotSteps []string
	ProviderVersion     string
	Pins                PinsDoc
	Groups              GroupsDoc
}

// PinsDoc mirrors the subset of win/pins.json needed by E2E assertions and stub fixtures.
type PinsDoc struct {
	SchemaVersion int                    `json:"schema_version"`
	Tools         map[string]PinToolSpec `json:"tools"`
}

// PinToolSpec represents one tool entry in win/pins.json.
type PinToolSpec struct {
	Kind      string                    `json:"kind"`
	PackageID string                    `json:"package_id"`
	Version   string                    `json:"version"`
	Releases  map[string]map[string]any `json:"releases"`
}

// GroupsDoc mirrors the subset of win/runner/groups.json needed for Gate dependency resolution.
type GroupsDoc struct {
	Default     string                    `json:"default"`
	Groups      map[string]GroupToolsSpec `json:"groups"`
	Requires    map[string][]string       `json:"requires"`
	RequiresAny map[string][]RequireAny   `json:"requiresAny"`
}

// GroupToolsSpec holds default tool booleans for a host group.
type GroupToolsSpec struct {
	Tools map[string]bool `json:"tools"`
}

// RequireAny represents an "any of" dependency rule in groups.json.
type RequireAny struct {
	Tools []string `json:"tools"`
	Why   string   `json:"why"`
}

// ParseArgs parses CLI arguments and validates all options against repository SSOT files.
func ParseArgs(args []string, stderr io.Writer) (Options, error) {
	var opts Options
	fs := flag.NewFlagSet("win-tofu-e2e", flag.ContinueOnError)
	if stderr != nil {
		fs.SetOutput(stderr)
	} else {
		fs.SetOutput(io.Discard)
	}

	fs.StringVar(&opts.CasesRaw, "cases", "", "cases to run: all, custom, or comma-separated T1..T9,CUSTOM (empty: all when -pilot-steps is empty, CUSTOM when -pilot-steps is set)")
	fs.StringVar(&opts.PilotStepsRaw, "pilot-steps", "", "comma-separated subset of supported_pilot_steps to run as a CUSTOM round-trip case")
	fs.StringVar(&opts.Suite, "suite", SuiteStandard, "winget real-mode suite: standard or full")
	fs.StringVar(&opts.WingetMode, "winget-mode", WingetModeStub, "winget execution mode for T6/CUSTOM: stub, skip, or real")
	fs.StringVar(&opts.Shell, "shell", ShellPwsh, "PowerShell host to exercise: pwsh or powershell")
	fs.StringVar(&opts.RepoRoot, "repo", "", "dotfiles repository root (auto-detected from cwd if omitted)")
	fs.StringVar(&opts.RunnerBin, "runner-bin", "", "path to dotfiles-win.exe")
	fs.StringVar(&opts.ProviderBin, "provider-bin", "", "path to terraform-provider-windotfiles.exe")
	fs.StringVar(&opts.TofuBin, "tofu-bin", "", "optional path to pre-downloaded tofu.exe (T1 still runs real Install-OpenTofu.ps1)")
	fs.StringVar(&opts.OutDir, "out-dir", "", "directory for e2e-report.json, summary.md, and per-case logs")
	fs.StringVar(&opts.WorkDir, "work-dir", "", "temporary sandbox root directory (cleaned up unless -keep-work)")
	fs.StringVar(&opts.SummaryFile, "summary-file", "", "optional path to append Markdown summary (e.g. GITHUB_STEP_SUMMARY)")
	fs.BoolVar(&opts.KeepWork, "keep-work", false, "preserve temporary sandbox directories after completion")

	if err := fs.Parse(args); err != nil {
		return Options{}, err
	}
	if fs.NArg() > 0 {
		return Options{}, fmt.Errorf("unexpected positional arguments: %s", strings.Join(fs.Args(), " "))
	}

	if err := opts.Validate(); err != nil {
		return Options{}, err
	}
	return opts, nil
}

// Validate normalizes and strictly validates opts against repo files.
func (o *Options) Validate() error {
	repo, err := ResolveRepoRoot(o.RepoRoot)
	if err != nil {
		return err
	}
	o.RepoRoot = repo

	supported, err := LoadSupportedPilotSteps(repo)
	if err != nil {
		return err
	}
	o.SupportedPilotSteps = supported

	provVer, err := LoadProviderVersion(repo)
	if err != nil {
		return err
	}
	o.ProviderVersion = provVer

	pins, err := LoadPins(repo)
	if err != nil {
		return err
	}
	o.Pins = pins

	groups, err := LoadGroups(repo)
	if err != nil {
		return err
	}
	o.Groups = groups

	o.Suite = strings.ToLower(strings.TrimSpace(o.Suite))
	switch o.Suite {
	case SuiteStandard, SuiteFull:
	default:
		return fmt.Errorf("invalid -suite %q: must be one of %q, %q", o.Suite, SuiteStandard, SuiteFull)
	}

	o.WingetMode = strings.ToLower(strings.TrimSpace(o.WingetMode))
	switch o.WingetMode {
	case WingetModeStub, WingetModeSkip, WingetModeReal:
	default:
		return fmt.Errorf("invalid -winget-mode %q: must be one of %q, %q, %q", o.WingetMode, WingetModeStub, WingetModeSkip, WingetModeReal)
	}

	o.Shell = strings.ToLower(strings.TrimSpace(o.Shell))
	switch o.Shell {
	case ShellPwsh, ShellPowerShell:
	default:
		return fmt.Errorf("invalid -shell %q: must be one of %q, %q", o.Shell, ShellPwsh, ShellPowerShell)
	}

	pilotSteps, err := ParsePilotSteps(o.PilotStepsRaw, supported)
	if err != nil {
		return err
	}
	o.PilotSteps = pilotSteps

	cases, err := ParseCases(o.CasesRaw, len(pilotSteps) > 0)
	if err != nil {
		return err
	}
	o.Cases = cases

	if o.WingetMode == WingetModeSkip && len(o.PilotSteps) > 0 {
		var wingetRequested []string
		for _, s := range o.PilotSteps {
			if IsWingetPilotStep(s) {
				wingetRequested = append(wingetRequested, s)
			}
		}
		if len(wingetRequested) > 0 {
			return fmt.Errorf("-pilot-steps includes winget step(s) [%s] while -winget-mode=skip; use -winget-mode=stub or -winget-mode=real", strings.Join(wingetRequested, ", "))
		}
	}

	return nil
}

// ResolveRepoRoot locates the dotfiles repository root containing win/tofu/modules/base/locals.tf.
func ResolveRepoRoot(explicit string) (string, error) {
	if strings.TrimSpace(explicit) != "" {
		abs, err := filepath.Abs(explicit)
		if err != nil {
			return "", fmt.Errorf("resolve -repo %q: %w", explicit, err)
		}
		if !hasRepoMarker(abs) {
			return "", fmt.Errorf("-repo %q does not contain win/tofu/modules/base/locals.tf", abs)
		}
		return abs, nil
	}
	cwd, err := os.Getwd()
	if err != nil {
		return "", fmt.Errorf("getwd: %w", err)
	}
	cur := cwd
	for {
		if hasRepoMarker(cur) {
			return cur, nil
		}
		parent := filepath.Dir(cur)
		if parent == cur {
			break
		}
		cur = parent
	}
	return "", fmt.Errorf("could not locate dotfiles repository root from %q (pass -repo)", cwd)
}

func hasRepoMarker(dir string) bool {
	p := filepath.Join(dir, "win", "tofu", "modules", "base", "locals.tf")
	info, err := os.Stat(p)
	return err == nil && !info.IsDir()
}

// ParseCases validates and expands a -cases flag string.
func ParseCases(raw string, hasPilotSteps bool) ([]string, error) {
	trimmed := strings.TrimSpace(raw)
	if trimmed == "" {
		if hasPilotSteps {
			return []string{CaseCustom}, nil
		}
		out := make([]string, len(AllStandardCases))
		copy(out, AllStandardCases)
		return out, nil
	}

	validSet := make(map[string]bool, len(AllStandardCases)+1)
	for _, c := range AllStandardCases {
		validSet[c] = true
	}
	validSet[CaseCustom] = true

	var out []string
	seen := make(map[string]bool)
	addCase := func(id string) {
		if !seen[id] {
			seen[id] = true
			out = append(out, id)
		}
	}

	parts := strings.Split(trimmed, ",")
	sawAll := false
	for _, part := range parts {
		tok := strings.TrimSpace(part)
		if tok == "" {
			return nil, fmt.Errorf("invalid -cases %q: empty entry", raw)
		}
		upper := strings.ToUpper(tok)
		if upper == "ALL" {
			sawAll = true
			for _, c := range AllStandardCases {
				addCase(c)
			}
			continue
		}
		if !validSet[upper] {
			return nil, fmt.Errorf("invalid case ID %q in -cases: allowed values are all, %s, %s", tok, strings.Join(AllStandardCases, ", "), CaseCustom)
		}
		if upper == CaseCustom && !hasPilotSteps {
			return nil, errors.New("case CUSTOM requires non-empty -pilot-steps")
		}
		addCase(upper)
	}

	if sawAll && hasPilotSteps {
		addCase(CaseCustom)
	}
	if len(out) == 0 {
		return nil, fmt.Errorf("invalid -cases %q: no cases selected", raw)
	}
	return out, nil
}

// ParsePilotSteps validates a comma-separated -pilot-steps value against supported_pilot_steps.
func ParsePilotSteps(raw string, supported []string) ([]string, error) {
	trimmed := strings.TrimSpace(raw)
	if trimmed == "" {
		return nil, nil
	}
	supportedSet := make(map[string]bool, len(supported))
	for _, s := range supported {
		supportedSet[s] = true
	}

	var out []string
	seen := make(map[string]bool)
	var unknown []string
	for _, part := range strings.Split(trimmed, ",") {
		id := strings.TrimSpace(part)
		if id == "" {
			return nil, fmt.Errorf("invalid -pilot-steps %q: empty entry", raw)
		}
		if !supportedSet[id] {
			unknown = append(unknown, id)
			continue
		}
		if !seen[id] {
			seen[id] = true
			out = append(out, id)
		}
	}
	if len(unknown) > 0 {
		return nil, fmt.Errorf("unknown pilot step(s) [%s] (supported: %s)", strings.Join(unknown, ", "), strings.Join(supported, ", "))
	}
	return out, nil
}

var (
	supportedBlockRe  = regexp.MustCompile(`(?s)supported_pilot_steps\s*=\s*\[(.*?)\]`)
	quotedStringRe    = regexp.MustCompile(`"([^"]+)"`)
	providerVersionRe = regexp.MustCompile(`(?s)windotfiles\s*=\s*\{[^}]*version\s*=\s*"([^"]+)"`)
)

// LoadSupportedPilotSteps parses local.supported_pilot_steps from win/tofu/modules/base/locals.tf.
func LoadSupportedPilotSteps(repoRoot string) ([]string, error) {
	p := filepath.Join(repoRoot, "win", "tofu", "modules", "base", "locals.tf")
	b, err := os.ReadFile(p)
	if err != nil {
		return nil, fmt.Errorf("read %s: %w", p, err)
	}
	return ParseSupportedPilotStepsFromHCL(string(b))
}

// ParseSupportedPilotStepsFromHCL extracts supported_pilot_steps entries from locals.tf text.
func ParseSupportedPilotStepsFromHCL(hclText string) ([]string, error) {
	m := supportedBlockRe.FindStringSubmatch(hclText)
	if len(m) < 2 {
		return nil, errors.New("could not find supported_pilot_steps = [...] in locals.tf")
	}
	body := stripHCLComments(m[1])
	matches := quotedStringRe.FindAllStringSubmatch(body, -1)
	if len(matches) == 0 {
		return nil, errors.New("supported_pilot_steps list in locals.tf is empty")
	}
	seen := make(map[string]bool, len(matches))
	steps := make([]string, 0, len(matches))
	for _, sm := range matches {
		id := strings.TrimSpace(sm[1])
		if id != "" && !seen[id] {
			seen[id] = true
			steps = append(steps, id)
		}
	}
	sort.Strings(steps)
	return steps, nil
}

func stripHCLComments(s string) string {
	lines := strings.Split(strings.ReplaceAll(s, "\r\n", "\n"), "\n")
	out := make([]string, 0, len(lines))
	for _, line := range lines {
		trimmed := strings.TrimSpace(line)
		if strings.HasPrefix(trimmed, "#") || strings.HasPrefix(trimmed, "//") {
			continue
		}
		out = append(out, line)
	}
	return strings.Join(out, "\n")
}

// LoadProviderVersion parses the pinned windotfiles provider version from win/tofu/modules/base/versions.tf.
func LoadProviderVersion(repoRoot string) (string, error) {
	p := filepath.Join(repoRoot, "win", "tofu", "modules", "base", "versions.tf")
	b, err := os.ReadFile(p)
	if err != nil {
		return "", fmt.Errorf("read %s: %w", p, err)
	}
	m := providerVersionRe.FindStringSubmatch(string(b))
	if len(m) < 2 || strings.TrimSpace(m[1]) == "" {
		return "", fmt.Errorf("could not parse windotfiles provider version from %s", p)
	}
	return strings.TrimSpace(m[1]), nil
}

// LoadPins reads win/pins.json.
func LoadPins(repoRoot string) (PinsDoc, error) {
	p := filepath.Join(repoRoot, "win", "pins.json")
	b, err := os.ReadFile(p)
	if err != nil {
		return PinsDoc{}, fmt.Errorf("read %s: %w", p, err)
	}
	var doc PinsDoc
	if err := json.Unmarshal(b, &doc); err != nil {
		return PinsDoc{}, fmt.Errorf("parse %s: %w", p, err)
	}
	if len(doc.Tools) == 0 {
		return PinsDoc{}, fmt.Errorf("%s contains no tools", p)
	}
	return doc, nil
}

// LoadGroups reads win/runner/groups.json.
func LoadGroups(repoRoot string) (GroupsDoc, error) {
	p := filepath.Join(repoRoot, "win", "runner", "groups.json")
	b, err := os.ReadFile(p)
	if err != nil {
		return GroupsDoc{}, fmt.Errorf("read %s: %w", p, err)
	}
	var doc GroupsDoc
	if err := json.Unmarshal(b, &doc); err != nil {
		return GroupsDoc{}, fmt.Errorf("parse %s: %w", p, err)
	}
	return doc, nil
}

// dotfiles-ref.LINT.IfChange(supported-pilot-steps)
// StepGateTools maps each supported pilot step to the minimal tool switch(es) required
// to activate its Gate in win/tofu/modules/base/locals.tf.
var StepGateTools = map[string][]string{
	"agy":                   {"windowsAgy"},
	"agy-keybindings":       {"windowsAgy"},
	"agy-op-reason-skill":   {"onePassword", "windowsAgy"},
	"alt-tab":               nil,
	"ask-reason":            {"windowsAskReason"},
	"aws-cli":               {"windowsAwsCli"},
	"cc-pages":              {"windowsCcPages"},
	"claude-env":            {"windowsClaudeCode"},
	"claude-footer-links":   {"windowsClaudeCode"},
	"claude-model-settings": {"windowsClaudeCode"},
	"claude-statusline":     {"windowsClaudeCode"},
	"claude-t3":             {"windowsClaudeCode"},
	"claude-tokens":         {"windowsClaudeAccounts", "windowsClaudeCode"},
	"codex-op-reason-skill": {"onePassword", "windowsCodex"},
	"cua-driver":            {"windowsCuaDriver"},
	"discord":               {"windowsDiscord"},
	"fzf":                   nil,
	"gcloud":                {"windowsGcloud"},
	"gemini-desktop":        {"windowsGeminiDesktop"},
	"ghq":                   nil,
	"github-tokens":         nil,
	"glab":                  {"windowsGlab"},
	"hc-core-at-logon":      nil,
	"herdr-app-keys":        {"windowsHerdr"},
	"herdr-app-mods":        {"windowsHerdr"},
	"international":         nil,
	"line":                  {"windowsLine"},
	"link-picker":           {"windowsLinkPicker"},
	"mise":                  nil,
	"mise-shims-path":       nil,
	"mupdf":                 {"windowsMupdf"},
	"notion":                {"windowsClaudeCode"},
	"notion-app":            {"windowsNotionApp"},
	"ntn":                   {"windowsNtn"},
	"op-cli":                {"onePassword"},
	"op-reason-skill":       {"onePassword", "windowsClaudeCode"},
	"orca":                  {"windowsOrca"},
	"orca-cli-path":         {"windowsOrca"},
	"orca-settings":         {"windowsOrca"},
	"pjpd":                  {"windowsPjpd"},
	"pr-assignee":           {"windowsClaudeCode"},
	"privacy-user":          {"windowsPrivacy"},
	"slack":                 {"windowsSlack"},
	"starship":              nil,
	"t3-code":               {"windowsT3Code"},
	"t3-code-settings":      {"windowsT3Code"},
	"terminal":              nil,
	"thorium":               {"windowsThorium"},
	"treesize":              {"windowsTreeSize"},
}

var wingetPilotSteps = map[string]bool{
	"ntn":            true,
	"ghq":            true,
	"fzf":            true,
	"starship":       true,
	"mise":           true,
	"glab":           true,
	"aws-cli":        true,
	"agy":            true,
	"t3-code":        true,
	"thorium":        true,
	"orca":           true,
	"notion-app":     true,
	"discord":        true,
	"slack":          true,
	"gemini-desktop": true,
	"treesize":       true,
	"line":           true,
	"op-cli":         true,
}

// dotfiles-ref.LINT.ThenChange(win/tofu/modules/base/locals.tf:supported-pilot-steps, win/runner/src/steps/tofu.rs:supported-pilot-steps)

// IsWingetPilotStep reports whether stepID manages a windotfiles_winget_package resource.
func IsWingetPilotStep(stepID string) bool {
	return wingetPilotSteps[stepID]
}

// RequiredToolsForSteps computes the minimal map of tool switches (including transitive
// requires / requiresAny dependencies from groups.json) needed to activate all given steps
// under the "minimum" group.
func RequiredToolsForSteps(steps []string, groups GroupsDoc) map[string]bool {
	tools := make(map[string]bool)
	for _, s := range steps {
		for _, t := range StepGateTools[s] {
			tools[t] = true
		}
	}
	// Expand transitive requires and requiresAny dependencies until fixed point.
	changed := true
	for changed {
		changed = false
		for tool, enabled := range tools {
			if !enabled {
				continue
			}
			for _, dep := range groups.Requires[tool] {
				if !tools[dep] {
					tools[dep] = true
					changed = true
				}
			}
			for _, anyRule := range groups.RequiresAny[tool] {
				satisfied := false
				for _, cand := range anyRule.Tools {
					if tools[cand] {
						satisfied = true
						break
					}
				}
				if !satisfied && len(anyRule.Tools) > 0 {
					tools[anyRule.Tools[0]] = true
					changed = true
				}
			}
		}
	}
	return tools
}
