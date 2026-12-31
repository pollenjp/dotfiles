package runner

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"time"

	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/tfgen"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/winos"
)

var (
	baseModuleSourceRe = regexp.MustCompile(`(?s)module\s+"base"\s*\{[^}]*?\bsource\s*=\s*"([^"]+)"`)
	winDrivePrefixRe   = regexp.MustCompile(`^[A-Za-z]:[\\/]`)
)

func extractBaseModuleSource(mainTF string) (string, bool) {
	m := baseModuleSourceRe.FindStringSubmatch(mainTF)
	if len(m) < 2 {
		return "", false
	}
	return m[1], true
}

// T1: 基盤導入・冪等性
func runT1(ctx context.Context, c *CaseContext) error {
	snap, err := winos.SnapshotHKCU([]winos.RegKeySpec{
		{KeyPath: "Environment", ValueName: "Path"},
	})
	if err != nil {
		return fmt.Errorf("snapshot HKCU Path: %w", err)
	}
	defer func() {
		if rErr := winos.RestoreHKCU(snap); rErr != nil {
			c.Logf("cleanup warning: restore HKCU Path: %v", rErr)
		}
	}()

	if err := c.WriteHostTOML("minimum", nil); err != nil {
		return err
	}

	// 1. dotfiles tofu init (into default %USERPROFILE%\.config\dotfiles\tofu\main.tf)
	res, err := c.RunDotfiles(ctx, 2*time.Minute, nil,
		"tofu", "init", "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil {
		return fmt.Errorf("tofu init exec: %w", err)
	}
	if res.ExitCode != 0 {
		return fmt.Errorf("tofu init failed (exit %d):\n%s", res.ExitCode, res.Combined)
	}

	defaultTofuDir := filepath.Join(c.HomeDir, ".config", "dotfiles", "tofu")
	mainTFPath := filepath.Join(defaultTofuDir, "main.tf")
	rawTF, err := os.ReadFile(mainTFPath)
	if err != nil {
		return fmt.Errorf("read generated main.tf %s: %w", mainTFPath, err)
	}
	gotSource, ok := extractBaseModuleSource(string(rawTF))
	if !ok {
		return fmt.Errorf("generated main.tf missing module \"base\" source attribute:\n%s", string(rawTF))
	}
	if winDrivePrefixRe.MatchString(gotSource) {
		return fmt.Errorf("generated main.tf used raw Windows drive path in module.source: %q", gotSource)
	}
	if sameVolume(defaultTofuDir, c.Suite.Opts.RepoRoot) {
		if !strings.HasPrefix(gotSource, "./") && !strings.HasPrefix(gotSource, "../") {
			return fmt.Errorf("expected relative module.source on same drive, got %q", gotSource)
		}
		c.AssertOK("tofu init generated relative module.source: " + gotSource)
	} else {
		if !strings.HasPrefix(gotSource, "file:///") {
			return fmt.Errorf("expected file:/// module.source across drives, got %q", gotSource)
		}
		c.AssertOK("tofu init generated cross-drive file:/// module.source: " + gotSource)
	}

	// Verify 2nd tofu init without --force refuses overwrite.
	res2, err := c.RunDotfiles(ctx, 1*time.Minute, nil,
		"tofu", "init", "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil {
		return fmt.Errorf("2nd tofu init exec: %w", err)
	}
	if res2.ExitCode == 0 {
		return fmt.Errorf("expected 2nd tofu init without --force to fail/stop, got exit 0")
	}
	c.AssertOK("2nd tofu init without --force refused overwrite")

	// 2. dotfiles apply --steps opentofu,tofu-provider,tofu
	applyRes, err := c.RunDotfiles(ctx, 8*time.Minute, nil,
		"apply", "--steps", "opentofu,tofu-provider,tofu", "--jobs", "1",
		"--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil {
		return fmt.Errorf("T1 apply exec: %w", err)
	}
	if applyRes.ExitCode != 0 {
		return fmt.Errorf("T1 apply failed (exit %d):\n%s", applyRes.ExitCode, applyRes.Combined)
	}

	tofuExe := filepath.Join(c.LocalAppData, "Programs", "opentofu", "tofu.exe")
	if _, err := os.Stat(tofuExe); err != nil {
		return fmt.Errorf("expected tofu.exe at %s: %w", tofuExe, err)
	}
	verRes, err := c.RunCmd(ctx, 30*time.Second, nil, tofuExe, "version")
	if err != nil || verRes.ExitCode != 0 {
		return cmdErr("tofu.exe version", verRes, err)
	}
	wantTofuVer := c.Suite.Opts.Pins.Tools["opentofu"].Version
	if !strings.Contains(verRes.Combined, "v"+wantTofuVer) {
		return fmt.Errorf("tofu.exe version %q does not match pinned v%s", verRes.Combined, wantTofuVer)
	}
	c.AssertOK("opentofu installed pinned v" + wantTofuVer + " at isolated LOCALAPPDATA")

	// Seed shared tofu cache for T2..T9 so GitHub Release is downloaded only once.
	sharedExe := filepath.Join(c.Suite.SharedTofuDir, "tofu.exe")
	if _, statErr := os.Stat(sharedExe); statErr != nil {
		_ = copyFile(tofuExe, sharedExe, 0o755)
		_ = copyFile(filepath.Join(c.LocalAppData, "Programs", "opentofu", ".dotfiles-version.json"),
			filepath.Join(c.Suite.SharedTofuDir, ".dotfiles-version.json"), 0o644)
	}

	if _, err := os.Stat(c.ProviderMirrorBinPath()); err != nil {
		return fmt.Errorf("expected provider binary in mirror %s: %w", c.ProviderMirrorBinPath(), err)
	}
	if _, err := os.Stat(filepath.Join(c.LocalAppData, "dotfiles", "tofu", "tofurc")); err != nil {
		return fmt.Errorf("expected generated tofurc: %w", err)
	}
	if pathVal, err := winos.GetHKCUValue("Environment", "Path"); err != nil || !winos.PathContains(pathVal.Value, filepath.Join(c.LocalAppData, "Programs", "opentofu")) {
		return detailErr(fmt.Sprintf("expected opentofu dir in HKCU Path (val=%+v)", pathVal), err)
	}
	c.AssertOK("tofu-provider placed mirror binary and opentofu added user PATH")

	// 3. 2nd pass check -> diff zero (exit 0)
	chkRes, err := c.RunDotfiles(ctx, 3*time.Minute, nil,
		"check", "--steps", "opentofu,tofu-provider,tofu", "--jobs", "1",
		"--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil {
		return fmt.Errorf("T1 check exec: %w", err)
	}
	if chkRes.ExitCode != 0 {
		return fmt.Errorf("T1 2nd check expected exit 0, got %d:\n%s", chkRes.ExitCode, chkRes.Combined)
	}
	if !strings.Contains(chkRes.Combined, "OpenTofu: 差分なし") {
		return fmt.Errorf("T1 2nd check missing zero-diff message:\n%s", chkRes.Combined)
	}
	c.AssertOK("2nd check returned exit 0 with zero OpenTofu diff")
	return nil
}

// T2: Tier 1 軽量設定の完全ライフサイクル
func runT2(ctx context.Context, c *CaseContext) error {
	hkcuSpecs := []winos.RegKeySpec{
		{KeyPath: "Environment", ValueName: "Path"},
		{KeyPath: "Environment", ValueName: "ORCA_TELEMETRY_DISABLED"},
		{KeyPath: "Environment", ValueName: "DO_NOT_TRACK"},
		{KeyPath: `Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`, ValueName: "MultiTaskingAltTabFilter"},
		{KeyPath: `Software\Microsoft\Input\TIPC`, ValueName: "Enabled"},
		{KeyPath: `Software\Microsoft\Windows\CurrentVersion\Privacy`, ValueName: "TailoredExperiencesWithDiagnosticDataEnabled"},
		{KeyPath: `Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo`, ValueName: "Enabled"},
		{KeyPath: `Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy`, ValueName: "HasAccepted"},
		{KeyPath: `Control Panel\International`, ValueName: "sShortDate"},
		{KeyPath: `Control Panel\International`, ValueName: "sTimeFormat"},
		{KeyPath: `Control Panel\International`, ValueName: "sShortTime"},
	}
	snap, err := winos.SnapshotHKCU(hkcuSpecs)
	if err != nil {
		return fmt.Errorf("snapshot HKCU: %w", err)
	}
	defer func() {
		if rErr := winos.RestoreHKCU(snap); rErr != nil {
			c.Logf("cleanup warning: restore HKCU: %v", rErr)
		}
	}()

	// Seed deterministic pre-existing HKCU values so every resource takes origin=installed
	// and we test both "restore previous value" and "delete newly created value".
	_ = winos.DeleteHKCUValue("Environment", "ORCA_TELEMETRY_DISABLED")
	_ = winos.DeleteHKCUValue("Environment", "DO_NOT_TRACK")
	if err := winos.SetHKCUValue(`Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`, "MultiTaskingAltTabFilter",
		winos.RegValue{Exists: true, Type: winos.RegTypeDWord, Value: "1"}); err != nil {
		return fmt.Errorf("seed alt-tab: %w", err)
	}
	if err := winos.SetHKCUValue(`Software\Microsoft\Input\TIPC`, "Enabled",
		winos.RegValue{Exists: true, Type: winos.RegTypeDWord, Value: "1"}); err != nil {
		return fmt.Errorf("seed privacy inking_typing: %w", err)
	}
	if err := winos.SetHKCUValue(`Software\Microsoft\Windows\CurrentVersion\Privacy`, "TailoredExperiencesWithDiagnosticDataEnabled",
		winos.RegValue{Exists: true, Type: winos.RegTypeDWord, Value: "1"}); err != nil {
		return fmt.Errorf("seed privacy tailored_experiences: %w", err)
	}
	_ = winos.DeleteHKCUValue(`Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo`, "Enabled")
	_ = winos.DeleteHKCUValue(`Software\Microsoft\Speech_OneCore\Settings\OnlineSpeechPrivacy`, "HasAccepted")
	if err := winos.SetHKCUValue(`Control Panel\International`, "sShortDate",
		winos.RegValue{Exists: true, Type: winos.RegTypeSZ, Value: "M/d/yyyy"}); err != nil {
		return fmt.Errorf("seed sShortDate: %w", err)
	}
	if err := winos.SetHKCUValue(`Control Panel\International`, "sTimeFormat",
		winos.RegValue{Exists: true, Type: winos.RegTypeSZ, Value: "h:mm:ss tt"}); err != nil {
		return fmt.Errorf("seed sTimeFormat: %w", err)
	}
	if err := winos.SetHKCUValue(`Control Panel\International`, "sShortTime",
		winos.RegValue{Exists: true, Type: winos.RegTypeSZ, Value: "h:mm tt"}); err != nil {
		return fmt.Errorf("seed sShortTime: %w", err)
	}

	// Pre-create op-reason SKILL.md source file required by op-reason-skill.
	opReasonSrc := filepath.Join(c.LocalAppData, "Programs", "op-reason", "SKILL.md")
	if err := os.MkdirAll(filepath.Dir(opReasonSrc), 0o755); err != nil {
		return err
	}
	if err := os.WriteFile(opReasonSrc, []byte("# Example op-reason skill\n"), 0o644); err != nil {
		return err
	}

	tools := map[string]bool{
		"windowsOrca":           true,
		"windowsClaudeCode":     true,
		"windowsClaudeAccounts": true,
		"windowsPrivacy":        true,
		"windowsHerdr":          true,
		"onePassword":           true,
	}
	if err := c.WriteHostTOML("minimum", tools); err != nil {
		return err
	}

	assignee := "example-user"
	notionProf := "personal"
	pilotSteps := []string{
		"orca-settings",
		"mise-shims-path",
		"orca-cli-path",
		"pr-assignee",
		"notion",
		"claude-tokens",
		"github-tokens",
		"claude-t3",
		"alt-tab",
		"privacy-user",
		"international",
		"herdr-app-mods",
		"op-reason-skill",
	}
	baseSpec := tfgen.MainTFSpec{
		Group:      "minimum",
		Tools:      tools,
		PilotSteps: pilotSteps,
		PrAssignee: &assignee,
		ClaudeTokens: map[string]tfgen.ClaudeTokenDecl{
			"main": {Label: "main", Item: "op://ExampleVault/ExampleItem/token"},
		},
		GithubTokens: map[string]tfgen.GithubTokenDecl{
			"github.com": {Account: "example-user", Label: "example"},
		},
		NotionProfile:     &notionProf,
		NotionRoutes:      map[string]string{"example-org/*": "work"},
		NotionOverrideHCL: `{ work = { devTracker = { linkFromRepo = true } } }`,
	}
	if err := c.WriteMainTF("", baseSpec); err != nil {
		return err
	}
	if err := c.EnsureTofuAndProvider(ctx); err != nil {
		return err
	}

	// 1. Apply all Tier 1 steps
	res, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || res.ExitCode != 0 {
		return cmdErr("T2 apply", res, err)
	}

	// Verify all resources recorded origin=installed
	instances, err := c.ReadStateInstances()
	if err != nil {
		return err
	}
	if len(instances) < 20 {
		return fmt.Errorf("T2 expected >=20 managed instances, got %d", len(instances))
	}
	for _, inst := range instances {
		if inst.Origin != "installed" {
			return fmt.Errorf("T2 expected origin=installed for %s, got %q", inst.Address, inst.Origin)
		}
	}
	c.AssertOK(fmt.Sprintf("all %d Tier 1 resources created with origin=installed", len(instances)))

	// Verify env vars
	for _, envName := range []string{"ORCA_TELEMETRY_DISABLED", "DO_NOT_TRACK"} {
		v, err := winos.GetHKCUValue("Environment", envName)
		if err != nil || !v.Exists || v.Value != "1" {
			return detailErr(fmt.Sprintf("expected HKCU\\Environment\\%s=1, got %+v", envName, v), err)
		}
	}
	// Verify PATH entries (mise prepend at index 0, orca append present)
	miseEntry := filepath.Join(c.LocalAppData, "mise", "shims")
	orcaEntry := filepath.Join(c.LocalAppData, "Programs", "orca", "resources", "bin")
	pathVal, err := winos.GetHKCUValue("Environment", "Path")
	if err != nil {
		return err
	}
	if idx := winos.PathIndex(pathVal.Value, miseEntry); idx != 0 {
		return fmt.Errorf("expected mise-shims-path prepended at index 0, got index %d (path=%q)", idx, pathVal.Value)
	}
	if !winos.PathContains(pathVal.Value, orcaEntry) {
		return fmt.Errorf("expected orca-cli-path %q in HKCU Path (%q)", orcaEntry, pathVal.Value)
	}
	// Verify managed files
	notionPath := filepath.Join(c.HomeDir, ".local", "state", "dotfiles", "notion.json")
	managedFiles := []string{
		filepath.Join(c.HomeDir, ".local", "state", "dotfiles", "pr-assignee.json"),
		notionPath,
		filepath.Join(c.HomeDir, ".local", "state", "dotfiles", "claude-tokens.json"),
		filepath.Join(c.HomeDir, ".local", "state", "dotfiles", "github-tokens.json"),
		filepath.Join(c.HomeDir, ".claude", "t3", "settings.json"),
		filepath.Join(c.HomeDir, ".claude", "t3", "CLAUDE.t3.md"),
		filepath.Join(c.HomeDir, ".claude", "skills", "op-reason", "SKILL.md"),
	}
	for _, p := range managedFiles {
		if _, err := os.Stat(p); err != nil {
			return fmt.Errorf("expected managed file %s to exist: %w", p, err)
		}
	}
	wantNotion := "{\"override\":{\"work\":{\"devTracker\":{\"linkFromRepo\":true}}},\"profile\":\"personal\",\"routes\":{\"example-org/*\":\"work\"}}\n"
	if gotNotion, err := os.ReadFile(notionPath); err != nil || string(gotNotion) != wantNotion {
		return detailErr(fmt.Sprintf("unexpected notion.json content: got=%q want=%q", string(gotNotion), wantNotion), err)
	}
	// Verify registry values
	if v, err := winos.GetHKCUValue(`Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`, "MultiTaskingAltTabFilter"); err != nil || !v.Exists || v.Value != "3" {
		return detailErr(fmt.Sprintf("expected alt-tab=3, got %+v", v), err)
	}
	for _, spec := range hkcuSpecs[4:8] {
		if v, err := winos.GetHKCUValue(spec.KeyPath, spec.ValueName); err != nil || !v.Exists || v.Value != "0" {
			return detailErr(fmt.Sprintf("expected privacy %s\\%s=0, got %+v", spec.KeyPath, spec.ValueName, v), err)
		}
	}
	for k, want := range map[string]string{"sShortDate": "yyyy-MM-dd", "sTimeFormat": "HH:mm:ss", "sShortTime": "HH:mm"} {
		if v, err := winos.GetHKCUValue(`Control Panel\International`, k); err != nil || !v.Exists || v.Value != want {
			return detailErr(fmt.Sprintf("expected international %s=%s, got %+v", k, want, v), err)
		}
	}
	// Verify skill_deploy (herdr-app-mods): non-pjp-spaces deployed, pjp-spaces & excluded files absent
	modsDst := filepath.Join(c.HomeDir, ".config", "herdr-app", "mods")
	if _, err := os.Stat(filepath.Join(modsDst, "pjp-prefix")); err != nil {
		return fmt.Errorf("expected pjp-prefix mod deployed at %s: %w", modsDst, err)
	}
	if _, err := os.Stat(filepath.Join(modsDst, "pjp-spaces")); err == nil {
		return fmt.Errorf("pjp-spaces should not be deployed by herdr-app-mods")
	}
	c.AssertOK("env_var, user_path, managed_file, registry_value, and skill_deploy verified on OS")

	// 2. 2nd pass check -> diff zero
	chkRes, err := c.RunDotfiles(ctx, 3*time.Minute, nil,
		"check", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || chkRes.ExitCode != 0 || !strings.Contains(chkRes.Combined, "OpenTofu: 差分なし") {
		return cmdErr("T2 2nd check expected diff zero", chkRes, err)
	}
	c.AssertOK("T2 2nd check returned zero diff")

	// 3. Remove all pilot_steps -> destroy & restore previous values
	baseSpec.PilotSteps = nil
	if err := c.WriteMainTF("", baseSpec); err != nil {
		return err
	}
	delRes, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || delRes.ExitCode != 0 {
		return cmdErr("T2 teardown apply", delRes, err)
	}

	// Verify complete teardown & restoration
	for _, envName := range []string{"ORCA_TELEMETRY_DISABLED", "DO_NOT_TRACK"} {
		if v, err := winos.GetHKCUValue("Environment", envName); err != nil || v.Exists {
			return detailErr(fmt.Sprintf("expected %s deleted on teardown, got %+v", envName, v), err)
		}
	}
	pathAfter, err := winos.GetHKCUValue("Environment", "Path")
	if err != nil {
		return err
	}
	if winos.PathContains(pathAfter.Value, miseEntry) || winos.PathContains(pathAfter.Value, orcaEntry) {
		return fmt.Errorf("expected PATH entries removed on teardown, still present in %q", pathAfter.Value)
	}
	for _, p := range managedFiles {
		if _, err := os.Stat(p); err == nil {
			return fmt.Errorf("expected managed file %s removed on teardown", p)
		}
	}
	if _, err := os.Stat(filepath.Join(modsDst, "pjp-prefix")); err == nil {
		return fmt.Errorf("expected herdr-app-mods pjp-prefix removed on teardown")
	}
	// Restored previous values
	if v, err := winos.GetHKCUValue(`Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`, "MultiTaskingAltTabFilter"); err != nil || !v.Exists || v.Value != "1" {
		return detailErr(fmt.Sprintf("expected alt-tab restored to 1, got %+v", v), err)
	}
	for _, spec := range hkcuSpecs[4:6] {
		if v, err := winos.GetHKCUValue(spec.KeyPath, spec.ValueName); err != nil || !v.Exists || v.Value != "1" {
			return detailErr(fmt.Sprintf("expected seeded privacy %s\\%s restored to 1, got %+v", spec.KeyPath, spec.ValueName, v), err)
		}
	}
	for _, spec := range hkcuSpecs[6:8] {
		if v, err := winos.GetHKCUValue(spec.KeyPath, spec.ValueName); err != nil || v.Exists {
			return detailErr(fmt.Sprintf("expected initially-absent privacy %s\\%s deleted, got %+v", spec.KeyPath, spec.ValueName, v), err)
		}
	}
	for k, want := range map[string]string{"sShortDate": "M/d/yyyy", "sTimeFormat": "h:mm:ss tt", "sShortTime": "h:mm tt"} {
		if v, err := winos.GetHKCUValue(`Control Panel\International`, k); err != nil || !v.Exists || v.Value != want {
			return detailErr(fmt.Sprintf("expected international %s restored to %s, got %+v", k, want, v), err)
		}
	}
	c.AssertOK("teardown removed all installed items and restored previous registry values")
	return nil
}

// T3: json_merge & 3-way 衝突 3 択ガード
func runT3(ctx context.Context, c *CaseContext) error {
	snap, err := winos.SnapshotHKCU([]winos.RegKeySpec{
		{KeyPath: "Environment", ValueName: "T3CODE_TELEMETRY_ENABLED"},
	})
	if err != nil {
		return fmt.Errorf("snapshot HKCU: %w", err)
	}
	defer func() {
		if rErr := winos.RestoreHKCU(snap); rErr != nil {
			c.Logf("cleanup warning: restore HKCU: %v", rErr)
		}
	}()
	_ = winos.DeleteHKCUValue("Environment", "T3CODE_TELEMETRY_ENABLED")

	terminalPath := filepath.Join(c.LocalAppData, "Packages", "Microsoft.WindowsTerminal_8wekyb3d8bbwe", "LocalState", "settings.json")
	herdrKeysPath := filepath.Join(c.HomeDir, ".config", "herdr-app", "keys.json")
	t3Path := filepath.Join(c.HomeDir, ".t3", "userdata", "settings.json")
	agyKeybindingsPath := filepath.Join(c.HomeDir, ".gemini", "antigravity-cli", "keybindings.json")
	claudePath := filepath.Join(c.HomeDir, ".claude", "settings.json")
	detachPath := filepath.Join(c.HomeDir, ".config", "example-app", "settings.json")

	// Pre-populate files with unmanaged keys AND pre-existing managed keys (for restore checks).
	if err := writeJSONFile(terminalPath, map[string]any{
		"customTheme":    "solarized",
		"defaultProfile": "{00000000-0000-0000-0000-000000000000}",
	}); err != nil {
		return err
	}
	if err := writeJSONFile(herdrKeysPath, map[string]any{
		"customSection": map[string]any{"alt-z": "noop"},
		"global":        map[string]any{"ctrl-k": "user.original"},
	}); err != nil {
		return err
	}
	if err := writeJSONFile(t3Path, map[string]any{
		"theme": "dark",
	}); err != nil {
		return err
	}
	if err := writeJSONFile(agyKeybindingsPath, map[string]any{
		"custom.action": "ctrl+k",
	}); err != nil {
		return err
	}
	if err := writeJSONFile(claudePath, map[string]any{
		"customFlag": true,
		"env": map[string]any{
			"USER_CUSTOM_VAR":     "keep-me",
			"DISABLE_AUTOUPDATER": "0",
		},
		"modelSettings": map[string]any{
			"custom-model": map[string]any{
				"autoCompactWindow": 200000,
			},
		},
	}); err != nil {
		return err
	}
	if err := writeJSONFile(detachPath, map[string]any{
		"userKeep": 42,
	}); err != nil {
		return err
	}

	tools := map[string]bool{
		"windowsHerdr":      true,
		"windowsT3Code":     true,
		"windowsClaudeCode": true,
		"windowsAgy":        true,
		"windowsChrome":     true, // required by windowsAgy in groups.json
	}
	if err := c.WriteHostTOML("minimum", tools); err != nil {
		return err
	}

	assignee := "example-user"
	port := 18779
	detachResourceHCL := fmt.Sprintf(`resource "windotfiles_json_merge" "detach_demo" {
  path         = %q
  managed_json = jsonencode({ managedKey = "from-tofu" })
}
`, detachPath)
	detachRemovedHCL := `removed {
  from = windotfiles_json_merge.detach_demo
  lifecycle {
    destroy = false
  }
}
`
	spec := tfgen.MainTFSpec{
		Group: "minimum",
		Tools: tools,
		PilotSteps: []string{
			"terminal",
			"herdr-app-keys",
			"t3-code-settings",
			"agy-keybindings",
			"claude-env",
			"claude-model-settings",
			"claude-footer-links",
			"claude-statusline",
		},
		PrAssignee:  &assignee,
		CcPagesPort: &port,
		ExtraHCL:    detachResourceHCL,
	}
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	if err := c.EnsureTofuAndProvider(ctx); err != nil {
		return err
	}

	// 1. Initial apply -> unmanaged keys preserved & managed keys merged
	res, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || res.ExitCode != 0 {
		return cmdErr("T3 initial apply", res, err)
	}

	termDoc, err := readJSONFile(terminalPath)
	if err != nil {
		return err
	}
	if termDoc["customTheme"] != "solarized" || termDoc["defaultProfile"] == "{00000000-0000-0000-0000-000000000000}" {
		return fmt.Errorf("unexpected terminal merged JSON: %+v", termDoc)
	}
	agyDoc, err := readJSONFile(agyKeybindingsPath)
	if err != nil {
		return err
	}
	subAlt, _ := agyDoc["prompt.submit_alternate"].([]any)
	if agyDoc["custom.action"] != "ctrl+k" || len(subAlt) != 2 || subAlt[0] != "ctrl+enter" || subAlt[1] != "alt+m" {
		return fmt.Errorf("unexpected agy-keybindings merged JSON: %+v", agyDoc)
	}

	claudeDoc, err := readJSONFile(claudePath)
	if err != nil {
		return err
	}
	envMap, _ := claudeDoc["env"].(map[string]any)
	if claudeDoc["customFlag"] != true || envMap["USER_CUSTOM_VAR"] != "keep-me" || envMap["DISABLE_AUTOUPDATER"] != "1" || envMap["PJP_PR_ASSIGNEE"] != "example-user" {
		return fmt.Errorf("unexpected claude_settings env merged JSON: %+v", claudeDoc)
	}
	modelMap, _ := claudeDoc["modelSettings"].(map[string]any)
	customModel, _ := modelMap["custom-model"].(map[string]any)
	opusModel, _ := modelMap["claude-opus-5-6"].(map[string]any)
	if customModel["autoCompactWindow"] != float64(200000) || opusModel["autoCompactWindow"] != float64(1000000) {
		return fmt.Errorf("unexpected claude_settings modelSettings merged JSON: %+v", modelMap)
	}
	footerBytes, _ := json.Marshal(claudeDoc["footerLinksRegexes"])
	if !strings.Contains(string(footerBytes), "localhost:18779/p/") || strings.Contains(string(footerBytes), "@ccPagesPort@") {
		return fmt.Errorf("unexpected claude_settings footerLinksRegexes: %s", string(footerBytes))
	}
	statusLineMap, _ := claudeDoc["statusLine"].(map[string]any)
	wantStatusCmd := "~/.claude/hooks/dotfiles-claude.exe claude-statusline --cc-pages-port 18779"
	if statusLineMap["type"] != "command" || statusLineMap["command"] != wantStatusCmd {
		return fmt.Errorf("unexpected claude_settings statusLine: %+v", statusLineMap)
	}
	initInsts, err := c.ReadStateInstances()
	if err != nil {
		return err
	}
	claudeSettingsCount := 0
	for _, inst := range initInsts {
		if inst.Address == "module.base.windotfiles_json_merge.claude_settings[0]" {
			claudeSettingsCount++
		}
	}
	if claudeSettingsCount != 1 {
		return fmt.Errorf("expected single unified claude_settings[0] resource in state, got %d", claudeSettingsCount)
	}

	t3Doc, err := readJSONFile(t3Path)
	if err != nil {
		return err
	}
	if t3Doc["theme"] != "dark" || t3Doc["providerInstances"] == nil {
		return fmt.Errorf("unexpected t3-code-settings merged JSON: %+v", t3Doc)
	}
	if v, err := winos.GetHKCUValue("Environment", "T3CODE_TELEMETRY_ENABLED"); err != nil || !v.Exists || v.Value != "false" {
		return detailErr(fmt.Sprintf("expected T3CODE_TELEMETRY_ENABLED=false, got %+v", v), err)
	}
	c.AssertOK("initial json_merge preserved unmanaged keys across terminal, herdr-app-keys, t3-code-settings, agy-keybindings, and unified claude_settings (4 steps)")

	// 2. Manual local edit -> 3-way conflict blocks both check and apply without --force
	envMap["DISABLE_AUTOUPDATER"] = "manual-override"
	if err := writeJSONFile(claudePath, claudeDoc); err != nil {
		return err
	}
	termDoc["defaultProfile"] = "{manual-edited-guid}"
	if err := writeJSONFile(terminalPath, termDoc); err != nil {
		return err
	}

	chkConflict, err := c.RunDotfiles(ctx, 3*time.Minute, nil,
		"check", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil {
		return err
	}
	if chkConflict.ExitCode == 0 || !strings.Contains(chkConflict.Combined, "[DOTFILES_CONFLICT_3WAY]") || !strings.Contains(chkConflict.Combined, "3-way 衝突を検知したため停止") {
		return fmt.Errorf("expected 3-way conflict Kind::Manual on check (exit %d):\n%s", chkConflict.ExitCode, chkConflict.Combined)
	}
	applyNoForce, err := c.RunDotfiles(ctx, 3*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil {
		return err
	}
	if applyNoForce.ExitCode == 0 {
		return fmt.Errorf("expected apply without --force to stop on 3-way conflict, got exit 0")
	}
	// Verify disk still retains manual edit
	claudeAfterBlock, err := readJSONFile(claudePath)
	if err != nil {
		return err
	}
	if m, _ := claudeAfterBlock["env"].(map[string]any); m["DISABLE_AUTOUPDATER"] != "manual-override" {
		return fmt.Errorf("manual edit should remain untouched without --force, got %+v", m)
	}
	c.AssertOK("3-way conflict stopped check and non-force apply with [DOTFILES_CONFLICT_3WAY] (Kind::Manual)")

	// 3. Resolution 2: --force backs up to .dotfiles-bak-* and overwrites managed keys
	forceRes, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"apply", "--steps", "tofu", "--force", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || forceRes.ExitCode != 0 {
		return cmdErr("T3 --force apply", forceRes, err)
	}
	for _, target := range []string{claudePath, terminalPath} {
		baks, gErr := filepath.Glob(target + ".dotfiles-bak-*")
		if gErr != nil || len(baks) == 0 {
			return detailErr(fmt.Sprintf("expected .dotfiles-bak-* backup beside %s", target), gErr)
		}
	}
	claudeAfterForce, err := readJSONFile(claudePath)
	if err != nil {
		return err
	}
	if m, _ := claudeAfterForce["env"].(map[string]any); m["DISABLE_AUTOUPDATER"] != "1" || m["USER_CUSTOM_VAR"] != "keep-me" {
		return fmt.Errorf("unexpected claude-env after --force: %+v", claudeAfterForce)
	}
	c.AssertOK("--force created .dotfiles-bak-* backups and converged managed keys while keeping unmanaged keys")

	// 4. Resolution 3: removed { lifecycle { destroy = false } } detaches while keeping disk file intact
	spec.ExtraHCL = detachRemovedHCL
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	forgetRes, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || forgetRes.ExitCode != 0 {
		return cmdErr("T3 removed(destroy=false) apply", forgetRes, err)
	}
	instances, err := c.ReadStateInstances()
	if err != nil {
		return err
	}
	for _, inst := range instances {
		if strings.Contains(inst.Address, "detach_demo") {
			return fmt.Errorf("expected detach_demo removed from state, still found %s", inst.Address)
		}
	}
	detachDoc, err := readJSONFile(detachPath)
	if err != nil {
		return fmt.Errorf("expected detached file %s to remain on disk: %w", detachPath, err)
	}
	if detachDoc["managedKey"] != "from-tofu" || detachDoc["userKeep"] != float64(42) {
		return fmt.Errorf("detached file contents altered: %+v", detachDoc)
	}
	c.AssertOK("removed { lifecycle { destroy = false } } forgot state while preserving file and managed keys")

	// 5. Destroy all 4 module json_merge steps -> revert managed keys & restore pre-existing values
	spec.PilotSteps = nil
	spec.ExtraHCL = ""
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	delRes, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || delRes.ExitCode != 0 {
		return cmdErr("T3 teardown apply", delRes, err)
	}

	termAfter, err := readJSONFile(terminalPath)
	if err != nil {
		return err
	}
	if termAfter["customTheme"] != "solarized" || termAfter["defaultProfile"] != "{00000000-0000-0000-0000-000000000000}" {
		return fmt.Errorf("terminal teardown did not restore previous value / keep unmanaged key: %+v", termAfter)
	}
	if _, stillHas := termAfter["disabledProfileSources"]; stillHas {
		return fmt.Errorf("terminal teardown left added managed key disabledProfileSources: %+v", termAfter)
	}

	herdrAfter, err := readJSONFile(herdrKeysPath)
	if err != nil {
		return err
	}
	if gMap, _ := herdrAfter["global"].(map[string]any); gMap["ctrl-k"] != "user.original" || herdrAfter["customSection"] == nil {
		return fmt.Errorf("herdr-app-keys teardown did not restore previous value / keep unmanaged section: %+v", herdrAfter)
	}

	agyAfterDel, err := readJSONFile(agyKeybindingsPath)
	if err != nil {
		return err
	}
	if agyAfterDel["custom.action"] != "ctrl+k" {
		return fmt.Errorf("agy-keybindings teardown lost unmanaged key: %+v", agyAfterDel)
	}
	if _, stillHas := agyAfterDel["prompt.submit_alternate"]; stillHas {
		return fmt.Errorf("agy-keybindings teardown left prompt.submit_alternate: %+v", agyAfterDel)
	}

	claudeAfterDel, err := readJSONFile(claudePath)
	if err != nil {
		return err
	}
	envAfterDel, _ := claudeAfterDel["env"].(map[string]any)
	if claudeAfterDel["customFlag"] != true || envAfterDel["USER_CUSTOM_VAR"] != "keep-me" || envAfterDel["DISABLE_AUTOUPDATER"] != "0" {
		return fmt.Errorf("claude_settings teardown did not restore previous value / keep unmanaged vars: %+v", claudeAfterDel)
	}
	if _, stillHas := envAfterDel["PJP_PR_ASSIGNEE"]; stillHas {
		return fmt.Errorf("claude_settings teardown left PJP_PR_ASSIGNEE: %+v", envAfterDel)
	}
	modelAfterDel, _ := claudeAfterDel["modelSettings"].(map[string]any)
	if cm, _ := modelAfterDel["custom-model"].(map[string]any); cm["autoCompactWindow"] != float64(200000) {
		return fmt.Errorf("claude_settings teardown lost unmanaged custom-model: %+v", claudeAfterDel)
	}
	if _, stillHas := modelAfterDel["claude-opus-5-6"]; stillHas {
		return fmt.Errorf("claude_settings teardown left claude-opus-5-6: %+v", modelAfterDel)
	}
	if _, stillHas := claudeAfterDel["footerLinksRegexes"]; stillHas {
		return fmt.Errorf("claude_settings teardown left footerLinksRegexes: %+v", claudeAfterDel)
	}
	if _, stillHas := claudeAfterDel["statusLine"]; stillHas {
		return fmt.Errorf("claude_settings teardown left statusLine: %+v", claudeAfterDel)
	}

	t3After, err := readJSONFile(t3Path)
	if err != nil {
		return err
	}
	if t3After["theme"] != "dark" || t3After["providerInstances"] != nil {
		return fmt.Errorf("t3-code-settings teardown left managed keys or lost unmanaged key: %+v", t3After)
	}
	if v, err := winos.GetHKCUValue("Environment", "T3CODE_TELEMETRY_ENABLED"); err != nil || v.Exists {
		return detailErr(fmt.Sprintf("expected T3CODE_TELEMETRY_ENABLED deleted on teardown, got %+v", v), err)
	}
	c.AssertOK("teardown reverted managed keys only, restored previous values, and preserved unmanaged keys")
	return nil
}

func writeJSONFile(path string, obj map[string]any) error {
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return err
	}
	b, err := json.MarshalIndent(obj, "", "  ")
	if err != nil {
		return err
	}
	b = append(b, '\n')
	return os.WriteFile(path, b, 0o644)
}

func readJSONFile(path string) (map[string]any, error) {
	b, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	var obj map[string]any
	if err := json.Unmarshal(b, &obj); err != nil {
		return nil, fmt.Errorf("parse %s: %w", path, err)
	}
	return obj, nil
}
