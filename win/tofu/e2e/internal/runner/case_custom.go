package runner

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"

	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/config"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/tfgen"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/wingetstub"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/winos"
)

// runCustom executes an arbitrary user-supplied subset of supported_pilot_steps
// through a full round-trip: apply -> check (zero diff) -> teardown (pilot_steps=[]).
func runCustom(ctx context.Context, c *CaseContext) error {
	steps := c.Suite.Opts.PilotSteps
	if len(steps) == 0 {
		return fmt.Errorf("CUSTOM case requires non-empty -pilot-steps")
	}
	c.Logf("CUSTOM pilot_steps: %s", strings.Join(steps, ", "))

	// Snapshot all HKCU registry keys that any base module step may touch.
	hkcuSpecs := []winos.RegKeySpec{
		{KeyPath: "Environment", ValueName: "Path"},
		{KeyPath: "Environment", ValueName: "ORCA_TELEMETRY_DISABLED"},
		{KeyPath: "Environment", ValueName: "DO_NOT_TRACK"},
		{KeyPath: "Environment", ValueName: "T3CODE_TELEMETRY_ENABLED"},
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

	preMSIs, _ := winos.ListInstalledMSIs()
	preMsiCodes := map[string]bool{}
	for _, p := range preMSIs {
		if p.ProductCode != "" {
			preMsiCodes[strings.ToUpper(p.ProductCode)] = true
		}
	}
	sid, _ := winos.CurrentUserSID()

	defer func() {
		if slices.Contains(steps, "cc-pages") && sid != "" {
			_ = winos.DeleteScheduledTask(context.Background(), c.Suite.ShellExe, `\`, "cc-pages-serve-"+sid)
		}
		if slices.Contains(steps, "hc-core-at-logon") && sid != "" {
			_ = winos.DeleteScheduledTask(context.Background(), c.Suite.ShellExe, `\`, "hc-core-at-logon-"+sid)
		}
		_ = winos.StopProcessesUnderDir(context.Background(), c.Suite.ShellExe, c.CaseDir)
		// Cleanup any newly installed per-user MSIs if teardown failed mid-way.
		if after, lErr := winos.ListInstalledMSIs(); lErr == nil {
			for step, prefix := range map[string]string{
				"ask-reason":  "ask-reason",
				"link-picker": "Link Picker",
				"pjpd":        "pJPD",
			} {
				if !slices.Contains(steps, step) {
					continue
				}
				if prod, ok := winos.FindMsiByPrefix(after, prefix); ok && prod.ProductCode != "" && !preMsiCodes[strings.ToUpper(prod.ProductCode)] {
					_ = winos.UninstallMSI(context.Background(), prod.ProductCode)
				}
			}
		}
		if rErr := winos.RestoreHKCU(snap); rErr != nil {
			c.Logf("cleanup warning: restore HKCU: %v", rErr)
		}
	}()

	// Seed prerequisites for steps whose resources require pre-existing files.
	if slices.Contains(steps, "terminal") {
		p := filepath.Join(c.LocalAppData, "Packages", "Microsoft.WindowsTerminal_8wekyb3d8bbwe", "LocalState", "settings.json")
		if err := writeJSONFile(p, map[string]any{"customUnmanaged": true}); err != nil {
			return err
		}
	}
	if slices.Contains(steps, "herdr-app-keys") {
		p := filepath.Join(c.HomeDir, ".config", "herdr-app", "keys.json")
		if err := writeJSONFile(p, map[string]any{"customUnmanaged": true}); err != nil {
			return err
		}
	}
	if slices.Contains(steps, "op-reason-skill") || slices.Contains(steps, "agy-op-reason-skill") || slices.Contains(steps, "codex-op-reason-skill") {
		p := filepath.Join(c.LocalAppData, "Programs", "op-reason", "SKILL.md")
		if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
			return err
		}
		if err := os.WriteFile(p, []byte("# Example op-reason skill\n"), 0o644); err != nil {
			return err
		}
	}

	// Wire up winget/agy stubs when any winget step is requested under -winget-mode=stub.
	hasWinget := false
	for _, s := range steps {
		if config.IsWingetPilotStep(s) {
			hasWinget = true
			break
		}
	}
	if hasWinget && c.Suite.Opts.WingetMode == config.WingetModeStub {
		if _, err := c.InstallStubBinary("winget.exe"); err != nil {
			return err
		}
		statePath := filepath.Join(c.CaseDir, "winget-state.json")
		if err := wingetstub.SaveState(statePath, wingetstub.State{Packages: map[string]wingetstub.PackageRecord{}}); err != nil {
			return err
		}
		c.PrependPathDirs = []string{c.StubBinDir}
		c.ExtraEnv[wingetstub.EnvStateFile] = statePath
		if slices.Contains(steps, "agy") {
			if _, err := c.InstallStubBinary("agy.exe"); err != nil {
				return err
			}
			c.ExtraEnv[wingetstub.EnvAgyVersion] = c.Suite.Opts.Pins.Tools["agy"].Version
		}
	}

	tools := config.RequiredToolsForSteps(steps, c.Suite.Opts.Groups)
	if err := c.WriteHostTOML("minimum", tools); err != nil {
		return err
	}

	assignee := "example-user"
	notionProf := "personal"
	hcLogon := slices.Contains(steps, "hc-core-at-logon")
	spec := tfgen.MainTFSpec{
		Group:      "minimum",
		Tools:      tools,
		PilotSteps: steps,
		PrAssignee: &assignee,
		ClaudeTokens: map[string]tfgen.ClaudeTokenDecl{
			"main": {Label: "main", Item: "op://ExampleVault/ExampleItem/token"},
		},
		GithubTokens: map[string]tfgen.GithubTokenDecl{
			"github.com": {Account: "example-user", Label: "example"},
		},
		NotionProfile: &notionProf,
		HcCoreAtLogon: &hcLogon,
	}
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	if err := c.EnsureTofuAndProvider(ctx); err != nil {
		return err
	}

	// 1. Apply
	res, err := c.RunDotfiles(ctx, 15*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || res.ExitCode != 0 {
		return cmdErr("CUSTOM apply", res, err)
	}
	c.AssertOK("CUSTOM apply succeeded for [" + strings.Join(steps, ", ") + "]")

	// 2. Idempotency check
	chk, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"check", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || chk.ExitCode != 0 || !strings.Contains(chk.Combined, "OpenTofu: 差分なし") {
		return cmdErr("CUSTOM 2nd check expected zero diff", chk, err)
	}
	c.AssertOK("CUSTOM 2nd check returned zero diff")

	// Stop sandbox processes before teardown in case cc-pages task fired.
	_ = winos.StopProcessesUnderDir(ctx, c.Suite.ShellExe, c.CaseDir)

	// 3. Teardown (pilot_steps = [])
	spec.PilotSteps = nil
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	delRes, err := c.RunDotfiles(ctx, 10*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || delRes.ExitCode != 0 {
		return cmdErr("CUSTOM teardown", delRes, err)
	}
	afterInst, err := c.ReadStateInstances()
	if err != nil {
		return err
	}
	if len(afterInst) != 0 {
		return fmt.Errorf("CUSTOM expected 0 remaining state instances after teardown, got %d", len(afterInst))
	}
	c.AssertOK("CUSTOM teardown removed all managed resources cleanly")
	return nil
}
