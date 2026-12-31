package config

import (
	"os"
	"path/filepath"
	"regexp"
	"runtime"
	"slices"
	"strings"
	"testing"
)

func repoRootForTest(t *testing.T) string {
	t.Helper()
	_, file, _, ok := runtime.Caller(0)
	if !ok {
		t.Fatal("runtime.Caller failed")
	}
	// .../win/tofu/e2e/internal/config/config_test.go -> repo root is 6 levels up.
	root := filepath.Clean(filepath.Join(filepath.Dir(file), "..", "..", "..", "..", ".."))
	if !hasRepoMarker(root) {
		t.Fatalf("expected dotfiles repo root at %s", root)
	}
	return root
}

func extractWingetStepsFromLocalsTF(t *testing.T, repoRoot string) []string {
	t.Helper()
	p := filepath.Join(repoRoot, "win", "tofu", "modules", "base", "locals.tf")
	b, err := os.ReadFile(p)
	if err != nil {
		t.Fatalf("read %s: %v", p, err)
	}
	hcl := stripHCLComments(string(b))

	seen := map[string]bool{}
	add := func(id string) {
		id = strings.TrimSpace(id)
		if id != "" {
			seen[id] = true
		}
	}

	pinnedRe := regexp.MustCompile(`(?s)pinned_winget_steps\s*=\s*\[(.*?)\]`)
	if m := pinnedRe.FindStringSubmatch(hcl); len(m) >= 2 {
		for _, sm := range quotedStringRe.FindAllStringSubmatch(m[1], -1) {
			add(sm[1])
		}
	} else {
		t.Fatal("could not find pinned_winget_steps in locals.tf")
	}

	selfUpdRe := regexp.MustCompile(`(?s)self_updating_winget_scopes\s*=\s*\{(.*?)\}`)
	mapKeyRe := regexp.MustCompile(`(?m)^\s*"([^"]+)"\s*=`)
	if m := selfUpdRe.FindStringSubmatch(hcl); len(m) >= 2 {
		for _, sm := range mapKeyRe.FindAllStringSubmatch(m[1], -1) {
			add(sm[1])
		}
	} else {
		t.Fatal("could not find self_updating_winget_scopes in locals.tf")
	}

	specsRe := regexp.MustCompile(`(?s)winget_package_specs\s*=\s*merge\((.*?)\)\s*active_winget_packages`)
	unpinnedKeyRe := regexp.MustCompile(`(?m)^\s*"([^"]+)"\s*=\s*\{`)
	if m := specsRe.FindStringSubmatch(hcl); len(m) >= 2 {
		for _, sm := range unpinnedKeyRe.FindAllStringSubmatch(m[1], -1) {
			add(sm[1])
		}
	} else {
		t.Fatal("could not find winget_package_specs block in locals.tf")
	}

	out := make([]string, 0, len(seen))
	for id := range seen {
		out = append(out, id)
	}
	slices.Sort(out)
	return out
}

func TestLoadSupportedPilotStepsMatchesRepo(t *testing.T) {
	root := repoRootForTest(t)
	steps, err := LoadSupportedPilotSteps(root)
	if err != nil {
		t.Fatalf("LoadSupportedPilotSteps: %v", err)
	}
	if len(steps) < 49 {
		t.Fatalf("expected at least 49 supported_pilot_steps, got %d: %v", len(steps), steps)
	}
	groups, err := LoadGroups(root)
	if err != nil {
		t.Fatalf("LoadGroups: %v", err)
	}
	knownTools := groups.Groups["minimum"].Tools

	// Verify every supported pilot step has a Gate mapping in StepGateTools and valid tool switches.
	for _, id := range steps {
		gateTools, ok := StepGateTools[id]
		if !ok {
			t.Errorf("supported_pilot_steps entry %q is missing from StepGateTools", id)
			continue
		}
		for _, tool := range gateTools {
			if _, exists := knownTools[tool]; !exists {
				t.Errorf("StepGateTools[%q] references unknown groups.json tool %q", id, tool)
			}
		}
	}
	// Verify StepGateTools does not contain stale IDs removed from locals.tf.
	for id := range StepGateTools {
		if !slices.Contains(steps, id) {
			t.Errorf("StepGateTools entry %q is not present in locals.tf supported_pilot_steps", id)
		}
	}

	// Verify wingetPilotSteps matches winget_package_specs in locals.tf 1:1.
	wantWinget := extractWingetStepsFromLocalsTF(t, root)
	for _, id := range wantWinget {
		if !IsWingetPilotStep(id) {
			t.Errorf("locals.tf winget step %q is missing from wingetPilotSteps", id)
		}
	}
	for id := range wingetPilotSteps {
		if !slices.Contains(wantWinget, id) {
			t.Errorf("wingetPilotSteps entry %q is not present in locals.tf winget_package_specs", id)
		}
	}
}

func TestLoadProviderVersionAndPins(t *testing.T) {
	root := repoRootForTest(t)
	ver, err := LoadProviderVersion(root)
	if err != nil {
		t.Fatalf("LoadProviderVersion: %v", err)
	}
	if ver == "" {
		t.Fatal("provider version must not be empty")
	}

	pins, err := LoadPins(root)
	if err != nil {
		t.Fatalf("LoadPins: %v", err)
	}
	for _, tool := range []string{"opentofu", "cua-driver", "cc-pages", "ask-reason", "link-picker", "pjpd", "fzf", "ghq", "thorium", "agy", "mupdf", "gcloud"} {
		spec, ok := pins.Tools[tool]
		if !ok || spec.Version == "" {
			t.Errorf("win/pins.json missing version for %q", tool)
		}
	}
}

func TestRequiredToolsExpandsTransitiveDependencies(t *testing.T) {
	root := repoRootForTest(t)
	groups, err := LoadGroups(root)
	if err != nil {
		t.Fatalf("LoadGroups: %v", err)
	}
	tools := RequiredToolsForSteps([]string{"agy-keybindings", "orca-settings", "op-cli", "mupdf", "gcloud", "treesize"}, groups)
	for _, want := range []string{"windowsAgy", "windowsChrome", "windowsOrca", "onePassword", "windowsMupdf", "windowsGcloud", "windowsTreeSize"} {
		if !tools[want] {
			t.Errorf("expected tool %q to be enabled, got %v", want, tools)
		}
	}
}

func TestParseCasesAndValidation(t *testing.T) {
	root := repoRootForTest(t)

	// Default cases with empty pilot-steps -> T1..T9
	opts, err := ParseArgs([]string{"-repo", root}, nil)
	if err != nil {
		t.Fatalf("default ParseArgs: %v", err)
	}
	if !slices.Equal(opts.Cases, AllStandardCases) {
		t.Fatalf("expected %v, got %v", AllStandardCases, opts.Cases)
	}

	// Default cases with -pilot-steps -> CUSTOM only
	opts, err = ParseArgs([]string{"-repo", root, "-pilot-steps", "cc-pages,ask-reason,terminal,treesize"}, nil)
	if err != nil {
		t.Fatalf("pilot-steps ParseArgs: %v", err)
	}
	if !slices.Equal(opts.Cases, []string{CaseCustom}) {
		t.Fatalf("expected [CUSTOM], got %v", opts.Cases)
	}
	if !slices.Equal(opts.PilotSteps, []string{"cc-pages", "ask-reason", "terminal", "treesize"}) {
		t.Fatalf("unexpected pilot steps: %v", opts.PilotSteps)
	}

	// Explicit -cases all + -pilot-steps -> T1..T9 + CUSTOM
	opts, err = ParseArgs([]string{"-repo", root, "-cases", "all", "-pilot-steps", "terminal"}, nil)
	if err != nil {
		t.Fatalf("all+pilot-steps ParseArgs: %v", err)
	}
	wantAllCustom := append(append([]string(nil), AllStandardCases...), CaseCustom)
	if !slices.Equal(opts.Cases, wantAllCustom) {
		t.Fatalf("expected %v, got %v", wantAllCustom, opts.Cases)
	}

	// Subset + case-insensitivity + deduplication
	opts, err = ParseArgs([]string{"-repo", root, "-cases", "t1,T4,t1,T9", "-suite", "full", "-winget-mode", "real", "-shell", "powershell"}, nil)
	if err != nil {
		t.Fatalf("subset ParseArgs: %v", err)
	}
	if !slices.Equal(opts.Cases, []string{"T1", "T4", "T9"}) {
		t.Fatalf("unexpected cases: %v", opts.Cases)
	}
	if opts.Suite != SuiteFull || opts.WingetMode != WingetModeReal || opts.Shell != ShellPowerShell {
		t.Fatalf("unexpected mode flags: suite=%s winget=%s shell=%s", opts.Suite, opts.WingetMode, opts.Shell)
	}

	// Strict error rejections
	badArgs := [][]string{
		{"-repo", root, "-cases", "T10"},
		{"-repo", root, "-cases", "T1,"},
		{"-repo", root, "-cases", "CUSTOM"},
		{"-repo", root, "-pilot-steps", "does-not-exist"},
		{"-repo", root, "-pilot-steps", "terminal,"},
		{"-repo", root, "-suite", "fast"},
		{"-repo", root, "-winget-mode", "mock"},
		{"-repo", root, "-shell", "cmd"},
		{"-repo", root, "-pilot-steps", "fzf", "-winget-mode", "skip"},
		{"-repo", root, "-pilot-steps", "treesize", "-winget-mode", "skip"},
		{"-repo", root, "-pilot-steps", "op-cli", "-winget-mode", "skip"},
		{"-repo", root, "-pilot-steps", "vscode"},
		{"-repo", root, "unexpected-positional"},
	}
	for _, argv := range badArgs {
		if _, err := ParseArgs(argv, nil); err == nil {
			t.Errorf("expected ParseArgs(%v) to fail, but it succeeded", argv)
		}
	}
}
