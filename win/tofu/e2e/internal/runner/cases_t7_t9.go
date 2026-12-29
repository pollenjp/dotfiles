package runner

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"time"

	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/pwshguard"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/tfgen"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/wingetstub"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/winos"
)

var lockH1Re = regexp.MustCompile(`"h1:[^"]+"`)

// T7: origin=adopted 保護 & state CLI
func runT7(ctx context.Context, c *CaseContext) error {
	snap, err := winos.SnapshotHKCU([]winos.RegKeySpec{
		{KeyPath: "Environment", ValueName: "Path"},
		{KeyPath: "Environment", ValueName: "ORCA_TELEMETRY_DISABLED"},
		{KeyPath: "Environment", ValueName: "DO_NOT_TRACK"},
		{KeyPath: `Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`, ValueName: "MultiTaskingAltTabFilter"},
	})
	if err != nil {
		return fmt.Errorf("snapshot HKCU: %w", err)
	}
	defer func() {
		if rErr := winos.RestoreHKCU(snap); rErr != nil {
			c.Logf("cleanup warning: restore HKCU: %v", rErr)
		}
	}()

	// Pre-seed 4 existing resources to be adopted:
	// 1) managed_file: pr-assignee.json (exact desired content)
	assignee := "example-user"
	prAssigneePath := filepath.Join(c.HomeDir, ".local", "state", "dotfiles", "pr-assignee.json")
	if err := os.MkdirAll(filepath.Dir(prAssigneePath), 0o755); err != nil {
		return err
	}
	if err := os.WriteFile(prAssigneePath, []byte(`{"assignee":"example-user"}`+"\n"), 0o644); err != nil {
		return err
	}

	// 2) user_path: mise-shims-path pre-added to HKCU\Environment\Path
	miseEntry := filepath.Join(c.LocalAppData, "mise", "shims")
	curPath, err := winos.GetHKCUValue("Environment", "Path")
	if err != nil {
		return err
	}
	pathType := curPath.Type
	if pathType == "" {
		pathType = winos.RegTypeExpandSZ
	}
	if err := winos.SetHKCUValue("Environment", "Path", winos.RegValue{
		Exists: true,
		Type:   pathType,
		Value:  winos.PathWithEntry(curPath.Value, miseEntry, "prepend"),
	}); err != nil {
		return fmt.Errorf("pre-seed PATH: %w", err)
	}

	// 3) registry_value: alt-tab pre-set to desired DWORD 3
	if err := winos.SetHKCUValue(`Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`, "MultiTaskingAltTabFilter",
		winos.RegValue{Exists: true, Type: winos.RegTypeDWord, Value: "3"}); err != nil {
		return fmt.Errorf("pre-seed alt-tab=3: %w", err)
	}

	// 4) stub winget package: fzf pre-seeded at pinned version
	if _, err := c.InstallStubBinary("winget.exe"); err != nil {
		return err
	}
	wingetStatePath := filepath.Join(c.CaseDir, "winget-state.json")
	fzfPin := c.Suite.Opts.Pins.Tools["fzf"]
	st := wingetstub.State{Packages: map[string]wingetstub.PackageRecord{}}
	st.SetPackage(wingetstub.PackageRecord{
		ID:      fzfPin.PackageID,
		Version: fzfPin.Version,
		Source:  "winget",
		Scope:   "user",
	})
	if err := wingetstub.SaveState(wingetStatePath, st); err != nil {
		return err
	}
	c.PrependPathDirs = []string{c.StubBinDir}
	c.ExtraEnv[wingetstub.EnvStateFile] = wingetStatePath

	// Ensure fresh installed items are absent beforehand.
	_ = winos.DeleteHKCUValue("Environment", "ORCA_TELEMETRY_DISABLED")
	_ = winos.DeleteHKCUValue("Environment", "DO_NOT_TRACK")

	tools := map[string]bool{
		"windowsClaudeCode": true,
		"windowsOrca":       true,
	}
	if err := c.WriteHostTOML("minimum", tools); err != nil {
		return err
	}
	spec := tfgen.MainTFSpec{
		Group:      "minimum",
		Tools:      tools,
		PilotSteps: []string{"pr-assignee", "mise-shims-path", "alt-tab", "fzf", "github-tokens", "orca-settings"},
		PrAssignee: &assignee,
		GithubTokens: map[string]tfgen.GithubTokenDecl{
			"github.com": {Account: "example-user", Label: "example"},
		},
	}
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	if err := c.EnsureTofuAndProvider(ctx); err != nil {
		return err
	}

	// 1. Apply -> pre-existing targets adopted, fresh targets installed
	res, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || res.ExitCode != 0 {
		return cmdErr("T7 apply", res, err)
	}

	// 2. dotfiles tofu state list
	listRes, err := c.RunDotfiles(ctx, 1*time.Minute, nil,
		"tofu", "state", "list", "--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || listRes.ExitCode != 0 {
		return cmdErr("T7 tofu state list", listRes, err)
	}
	for _, needle := range []string{
		"module.base.windotfiles_managed_file.pr_assignee[0]",
		"module.base.windotfiles_user_path.mise_shims_path[0]",
		"module.base.windotfiles_registry_value.alt_tab[0]",
		`module.base.windotfiles_winget_package.packages["fzf"]`,
		"adopted",
		"削除時実物保護",
		"installed",
		"削除時自動撤去",
	} {
		if !strings.Contains(listRes.Combined, needle) {
			return fmt.Errorf("tofu state list missing %q:\n%s", needle, listRes.Combined)
		}
	}
	c.AssertOK("dotfiles tofu state list displayed adopted (4) and installed (3) resources")

	// 3. dotfiles tofu state rm on github_tokens -> detaches from state while keeping file on disk
	rmAddr := "module.base.windotfiles_managed_file.github_tokens[0]"
	rmRes, err := c.RunDotfiles(ctx, 2*time.Minute, nil,
		"tofu", "state", "rm", rmAddr, "--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || rmRes.ExitCode != 0 {
		return cmdErr("T7 tofu state rm", rmRes, err)
	}
	ghTokensPath := filepath.Join(c.HomeDir, ".local", "state", "dotfiles", "github-tokens.json")
	if _, err := os.Stat(ghTokensPath); err != nil {
		return fmt.Errorf("expected github-tokens.json preserved on disk after state rm: %w", err)
	}
	listAfterRm, err := c.RunDotfiles(ctx, 1*time.Minute, nil,
		"tofu", "state", "list", "--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || listAfterRm.ExitCode != 0 {
		return cmdErr("T7 tofu state list after rm", listAfterRm, err)
	}
	if strings.Contains(listAfterRm.Combined, "github_tokens") {
		return fmt.Errorf("expected github_tokens absent from state list after state rm:\n%s", listAfterRm.Combined)
	}
	c.AssertOK("dotfiles tofu state rm detached github_tokens while keeping disk file intact")

	// 4. Remove all pilot_steps -> adopted targets protected, installed orca-settings deleted
	spec.PilotSteps = nil
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	delRes, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || delRes.ExitCode != 0 {
		return cmdErr("T7 teardown apply", delRes, err)
	}

	// Verify all 4 adopted resources survived untouched
	if b, err := os.ReadFile(prAssigneePath); err != nil || strings.TrimSpace(string(b)) != `{"assignee":"example-user"}` {
		return detailErr(fmt.Sprintf("adopted pr-assignee.json was not protected (data=%q)", string(b)), err)
	}
	if pAfter, err := winos.GetHKCUValue("Environment", "Path"); err != nil || !winos.PathContains(pAfter.Value, miseEntry) {
		return detailErr(fmt.Sprintf("adopted mise-shims-path was not protected (val=%+v)", pAfter), err)
	}
	if vAfter, err := winos.GetHKCUValue(`Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`, "MultiTaskingAltTabFilter"); err != nil || !vAfter.Exists || vAfter.Value != "3" {
		return detailErr(fmt.Sprintf("adopted alt-tab registry value was not protected (val=%+v)", vAfter), err)
	}
	stAfter, err := wingetstub.LoadState(wingetStatePath)
	if err != nil {
		return err
	}
	if _, ok := stAfter.FindPackage(fzfPin.PackageID, "winget"); !ok {
		return fmt.Errorf("adopted stub winget package %s was not protected", fzfPin.PackageID)
	}
	if _, err := os.Stat(ghTokensPath); err != nil {
		return fmt.Errorf("state-rm'd github-tokens.json should still exist: %w", err)
	}
	// Verify installed orca-settings was removed
	for _, envName := range []string{"ORCA_TELEMETRY_DISABLED", "DO_NOT_TRACK"} {
		if v, err := winos.GetHKCUValue("Environment", envName); err != nil || v.Exists {
			return detailErr(fmt.Sprintf("expected installed env var %s deleted, got %+v", envName, v), err)
		}
	}
	c.AssertOK("all 4 adopted targets (file/PATH/registry/winget) protected while installed env_var removed")
	return nil
}

// T8: [段 2: 画面] 撤去前提ガード (LinkPickerDefaultBrowserGuard)
func runT8(ctx context.Context, c *CaseContext) error {
	snap, err := winos.SnapshotHKCU([]winos.RegKeySpec{
		{KeyPath: "Environment", ValueName: "Path"},
	})
	if err != nil {
		return fmt.Errorf("snapshot HKCU Path: %w", err)
	}
	preMSIs, err := winos.ListInstalledMSIs()
	if err != nil {
		return fmt.Errorf("list pre-existing MSIs: %w", err)
	}
	if prod, ok := winos.FindMsiByPrefix(preMSIs, "Link Picker"); ok {
		return fmt.Errorf("T8 precondition failed: Link Picker (%s) is already installed", prod.ProductCode)
	}
	defer func() {
		if after, lErr := winos.ListInstalledMSIs(); lErr == nil {
			if prod, ok := winos.FindMsiByPrefix(after, "Link Picker"); ok && prod.ProductCode != "" {
				c.Logf("cleanup: uninstalling leftover Link Picker MSI (%s)", prod.ProductCode)
				_ = winos.UninstallMSI(context.Background(), prod.ProductCode)
			}
		}
		if rErr := winos.RestoreHKCU(snap); rErr != nil {
			c.Logf("cleanup warning: restore HKCU Path: %v", rErr)
		}
	}()

	tools := map[string]bool{"windowsLinkPicker": true}
	if err := c.WriteHostTOML("minimum", tools); err != nil {
		return err
	}
	spec := tfgen.MainTFSpec{
		Group:      "minimum",
		Tools:      tools,
		PilotSteps: []string{"link-picker"},
	}
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	if err := c.EnsureTofuAndProvider(ctx); err != nil {
		return err
	}

	// 1. Install real link-picker MSI (without PowerShell guard stub on PATH)
	instRes, err := c.RunDotfiles(ctx, 8*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || instRes.ExitCode != 0 {
		return cmdErr("T8 link-picker install", instRes, err)
	}
	afterInst, err := winos.ListInstalledMSIs()
	if err != nil {
		return err
	}
	if _, ok := winos.FindMsiByPrefix(afterInst, "Link Picker"); !ok {
		return fmt.Errorf("T8 expected Link Picker MSI installed after apply")
	}
	c.AssertOK("installed real Link Picker MSI for destroy-guard verification")

	// 2. Remove link-picker from pilot_steps to trigger pure delete plan
	spec.PilotSteps = nil
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}

	// Install PowerShell guard stubs (pwsh.exe & powershell.exe) in StubBinDir and prepend to PATH
	// so READ_DEFAULT_BROWSER_SCRIPT is deterministically controlled even on UCPD / Windows Server.
	if _, err := c.InstallStubBinary("pwsh.exe"); err != nil {
		return err
	}
	if _, err := c.InstallStubBinary("powershell.exe"); err != nil {
		return err
	}
	c.PrependPathDirs = []string{c.StubBinDir}
	c.ExtraEnv[pwshguard.EnvEnabled] = "1"
	c.ExtraEnv[pwshguard.EnvRealShell] = c.Suite.ShellExe

	// 8a. Blocked on `check` when ProgId == LinkPickerURL
	blockedEnv := map[string]string{
		pwshguard.EnvHTTP:  "LinkPickerURL",
		pwshguard.EnvHTTPS: "LinkPickerURL",
		pwshguard.EnvError: "",
	}
	chkBlocked, err := c.RunDotfiles(ctx, 3*time.Minute, blockedEnv,
		"check", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil {
		return err
	}
	if chkBlocked.ExitCode == 0 || !strings.Contains(chkBlocked.Combined, "[段 2: 画面]") || !strings.Contains(chkBlocked.Combined, "LinkPickerURL") {
		return fmt.Errorf("T8a expected check blocked with [段 2: 画面] and LinkPickerURL (exit %d):\n%s", chkBlocked.ExitCode, chkBlocked.Combined)
	}
	c.AssertOK("check stopped with Kind::Manual ([段 2: 画面]) when LinkPickerURL is default browser")

	// 8b. Blocked even on `apply --force` (fail-closed; MSI remains installed)
	forceBlocked, err := c.RunDotfiles(ctx, 3*time.Minute, blockedEnv,
		"apply", "--steps", "tofu", "--force", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil {
		return err
	}
	if forceBlocked.ExitCode == 0 || !strings.Contains(forceBlocked.Combined, "--force 指定時でも停止します") {
		return fmt.Errorf("T8b expected apply --force blocked (exit %d):\n%s", forceBlocked.ExitCode, forceBlocked.Combined)
	}
	midMSIs, err := winos.ListInstalledMSIs()
	if err != nil {
		return err
	}
	if _, ok := winos.FindMsiByPrefix(midMSIs, "Link Picker"); !ok {
		return fmt.Errorf("T8b Link Picker MSI was uninstalled despite destroy guard")
	}
	c.AssertOK("apply --force remained blocked and protected Link Picker MSI")

	// 8c. Fail-closed on guard registry read error
	errEnv := map[string]string{
		pwshguard.EnvHTTP:  "",
		pwshguard.EnvHTTPS: "",
		pwshguard.EnvError: "simulated-ucpd-error",
	}
	errBlocked, err := c.RunDotfiles(ctx, 3*time.Minute, errEnv,
		"apply", "--steps", "tofu", "--force", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil {
		return err
	}
	if errBlocked.ExitCode == 0 || !strings.Contains(errBlocked.Combined, "撤去前提ガードの検査に失敗したため停止した") {
		return fmt.Errorf("T8c expected fail-closed stop on guard read error (exit %d):\n%s", errBlocked.ExitCode, errBlocked.Combined)
	}
	midMSIs2, err := winos.ListInstalledMSIs()
	if err != nil {
		return err
	}
	if _, ok := winos.FindMsiByPrefix(midMSIs2, "Link Picker"); !ok {
		return fmt.Errorf("T8c Link Picker MSI was uninstalled despite fail-closed error")
	}
	c.AssertOK("guard read error failed closed and protected Link Picker MSI")

	// 8d. Allowed after default browser switched away from LinkPickerURL
	allowedEnv := map[string]string{
		pwshguard.EnvHTTP:  "ChromeHTML",
		pwshguard.EnvHTTPS: "ChromeHTML",
		pwshguard.EnvError: "",
	}
	delAllowed, err := c.RunDotfiles(ctx, 8*time.Minute, allowedEnv,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || delAllowed.ExitCode != 0 {
		return cmdErr("T8d expected uninstall allowed after switching default browser", delAllowed, err)
	}
	afterMSIs, err := winos.ListInstalledMSIs()
	if err != nil {
		return err
	}
	if prod, ok := winos.FindMsiByPrefix(afterMSIs, "Link Picker"); ok {
		return fmt.Errorf("T8d expected Link Picker MSI uninstalled, still found %+v", prod)
	}
	c.AssertOK("uninstall succeeded after default browser switched to ChromeHTML")
	return nil
}

// T9: 二重管理防止スキップ & Provider lock 復旧
func runT9(ctx context.Context, c *CaseContext) error {
	snap, err := winos.SnapshotHKCU([]winos.RegKeySpec{
		{KeyPath: "Environment", ValueName: "Path"},
		{KeyPath: "Environment", ValueName: "ORCA_TELEMETRY_DISABLED"},
		{KeyPath: "Environment", ValueName: "DO_NOT_TRACK"},
		{KeyPath: `Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`, ValueName: "MultiTaskingAltTabFilter"},
	})
	if err != nil {
		return fmt.Errorf("snapshot HKCU: %w", err)
	}
	defer func() {
		if rErr := winos.RestoreHKCU(snap); rErr != nil {
			c.Logf("cleanup warning: restore HKCU: %v", rErr)
		}
	}()
	_ = winos.DeleteHKCUValue("Environment", "ORCA_TELEMETRY_DISABLED")
	_ = winos.DeleteHKCUValue("Environment", "DO_NOT_TRACK")
	if err := winos.SetHKCUValue(`Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`, "MultiTaskingAltTabFilter",
		winos.RegValue{Exists: true, Type: winos.RegTypeDWord, Value: "1"}); err != nil {
		return err
	}

	tools := map[string]bool{"windowsOrca": true}
	if err := c.WriteHostTOML("minimum", tools); err != nil {
		return err
	}
	delegatedSteps := []string{"orca-settings", "mise-shims-path", "alt-tab"}
	spec := tfgen.MainTFSpec{
		Group:      "minimum",
		Tools:      tools,
		PilotSteps: delegatedSteps,
	}
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	if err := c.EnsureTofuAndProvider(ctx); err != nil {
		return err
	}

	// Part A: Dual-management prevention (Kind::Info skip in both serial and parallel modes)
	for _, jobs := range []string{"1", "4"} {
		chkRes, err := c.RunDotfiles(ctx, 3*time.Minute, nil,
			"check", "--steps", "orca-settings,mise-shims-path,alt-tab,tofu", "--jobs", jobs,
			"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
		if err != nil {
			return err
		}
		// tofu itself reports Missing (exit 3), while the 3 legacy steps must be skipped as Kind::Info.
		if chkRes.ExitCode != 3 {
			return fmt.Errorf("T9 part A check (--jobs %s) expected exit 3 (tofu missing only), got %d:\n%s", jobs, chkRes.ExitCode, chkRes.Combined)
		}
		skipCount := strings.Count(chkRes.Combined, "OpenTofu 層へ移管済み (手順 tofu で管理)")
		if skipCount < 3 {
			return fmt.Errorf("T9 part A check (--jobs %s) expected 3 delegated Kind::Info skips, got %d:\n%s", jobs, skipCount, chkRes.Combined)
		}
	}
	c.AssertOK("delegated pilot_steps automatically skipped as Kind::Info in both serial (--jobs 1) and parallel (--jobs 4) check")

	applyRes, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"apply", "--steps", "orca-settings,mise-shims-path,alt-tab,tofu", "--jobs", "4",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || applyRes.ExitCode != 0 {
		return cmdErr("T9 part A apply", applyRes, err)
	}
	if strings.Count(applyRes.Combined, "OpenTofu 層へ移管済み (手順 tofu で管理)") < 3 {
		return fmt.Errorf("T9 part A apply expected 3 delegated skips:\n%s", applyRes.Combined)
	}
	c.AssertOK("parallel apply skipped legacy steps and converged resources via tofu")

	// Part B: Provider binary swap (SHA-256 change) -> .terraform.lock.hcl auto-tracking & reactive recovery
	lockPath := filepath.Join(c.TofuDir, ".terraform.lock.hcl")
	lockV1Bytes, err := os.ReadFile(lockPath)
	if err != nil {
		return fmt.Errorf("read initial .terraform.lock.hcl: %w", err)
	}
	hashV1 := lockH1Re.FindString(string(lockV1Bytes))
	if hashV1 == "" {
		return fmt.Errorf("initial .terraform.lock.hcl missing h1 hash:\n%s", string(lockV1Bytes))
	}

	v1SHA, err := sha256File(c.Suite.ProviderBin)
	if err != nil {
		return err
	}
	providerV2Path := filepath.Join(c.CaseDir, "provider-v2", "terraform-provider-windotfiles.exe")
	v2SHA, err := CopyWithOverlayTrailer(c.Suite.ProviderBin, providerV2Path, []byte("\n# dotfiles-e2e-provider-sha-bump\n"))
	if err != nil {
		return fmt.Errorf("create provider-v2 binary: %w", err)
	}
	if v1SHA == v2SHA {
		return fmt.Errorf("provider-v2 SHA-256 unexpectedly matched v1 (%s)", v1SHA)
	}

	// B1: Proactive lock & cache reset when provider binary SHA-256 changes
	v2Env := map[string]string{"DOTFILES_TOFU_PROVIDER_BIN": providerV2Path}
	swapRes, err := c.RunDotfiles(ctx, 5*time.Minute, v2Env,
		"apply", "--steps", "tofu-provider,tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || swapRes.ExitCode != 0 {
		return cmdErr("T9 part B1 provider swap", swapRes, err)
	}
	if !strings.Contains(swapRes.Combined, "自前 Go Provider バイナリの更新を検知したため") {
		return fmt.Errorf("T9 part B1 missing proactive provider update detection log:\n%s", swapRes.Combined)
	}
	lockV2Bytes, err := os.ReadFile(lockPath)
	if err != nil {
		return fmt.Errorf("read updated .terraform.lock.hcl: %w", err)
	}
	hashV2 := lockH1Re.FindString(string(lockV2Bytes))
	if hashV2 == "" || hashV2 == hashV1 {
		return fmt.Errorf("expected .terraform.lock.hcl h1 hash to update after provider swap (v1=%s, v2=%s)", hashV1, hashV2)
	}
	c.AssertOK(fmt.Sprintf("proactive lock sync updated .terraform.lock.hcl hash (%s -> %s)", hashV1, hashV2))

	// B2: Reactive recovery when .terraform.lock.hcl has a mismatched checksum even while lock-sync.json matches
	bogusHash := `"h1:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="`
	tampered := lockH1Re.ReplaceAllString(string(lockV2Bytes), bogusHash)
	if err := os.WriteFile(lockPath, []byte(tampered), 0o644); err != nil {
		return err
	}
	recRes, err := c.RunDotfiles(ctx, 3*time.Minute, v2Env,
		"check", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || recRes.ExitCode != 0 || !strings.Contains(recRes.Combined, "OpenTofu: 差分なし") {
		return cmdErr("T9 part B2 reactive lock recovery", recRes, err)
	}
	if !strings.Contains(recRes.Combined, ".terraform.lock.hcl ハッシュ不一致を検知したため") {
		return fmt.Errorf("T9 part B2 missing reactive checksum mismatch recovery log:\n%s", recRes.Combined)
	}
	lockRecBytes, err := os.ReadFile(lockPath)
	if err != nil {
		return err
	}
	if strings.Contains(string(lockRecBytes), bogusHash) || lockH1Re.FindString(string(lockRecBytes)) != hashV2 {
		return fmt.Errorf("T9 part B2 lockfile was not restored to valid v2 hash:\n%s", string(lockRecBytes))
	}
	c.AssertOK("reactive lockfile checksum mismatch recovery restored valid .terraform.lock.hcl")

	// Teardown
	spec.PilotSteps = nil
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	delRes, err := c.RunDotfiles(ctx, 5*time.Minute, v2Env,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || delRes.ExitCode != 0 {
		return cmdErr("T9 teardown", delRes, err)
	}
	return nil
}
