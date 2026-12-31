package runner

import (
	"archive/zip"
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/config"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/tfgen"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/wingetstub"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/winos"
)

type testZipEntry struct {
	name      string
	body      string
	isDir     bool
	isSymlink bool
}

func localFileURL(p string) string {
	slashed := strings.ReplaceAll(p, `\`, "/")
	if !strings.HasPrefix(slashed, "/") {
		slashed = "/" + slashed
	}
	u := url.URL{Scheme: "file", Path: slashed}
	return u.String()
}

func writeLocalTestZip(zipPath string, entries []testZipEntry) (string, string, error) {
	var buf bytes.Buffer
	zw := zip.NewWriter(&buf)
	for _, e := range entries {
		hdr := &zip.FileHeader{
			Name:   e.name,
			Method: zip.Deflate,
		}
		switch {
		case e.isSymlink:
			hdr.SetMode(os.ModeSymlink | 0o777)
		case e.isDir:
			hdr.SetMode(os.ModeDir | 0o755)
		default:
			hdr.SetMode(0o644)
		}
		w, err := zw.CreateHeader(hdr)
		if err != nil {
			return "", "", err
		}
		if !e.isDir {
			if _, err := w.Write([]byte(e.body)); err != nil {
				return "", "", err
			}
		}
	}
	if err := zw.Close(); err != nil {
		return "", "", err
	}
	if err := os.MkdirAll(filepath.Dir(zipPath), 0o755); err != nil {
		return "", "", err
	}
	data := buf.Bytes()
	if err := os.WriteFile(zipPath, data, 0o644); err != nil {
		return "", "", err
	}
	sum := sha256.Sum256(data)
	return hex.EncodeToString(sum[:]), localFileURL(zipPath), nil
}

// T4: Release バイナリ + Scheduled Task (cua-driver / cc-pages / hc-core-at-logon / mupdf / gcloud)
func runT4(ctx context.Context, c *CaseContext) error {
	sid, err := winos.CurrentUserSID()
	if err != nil {
		return fmt.Errorf("get current user SID: %w", err)
	}
	taskName := "cc-pages-serve-" + sid
	hcTaskName := "hc-core-at-logon-" + sid

	snap, err := winos.SnapshotHKCU([]winos.RegKeySpec{
		{KeyPath: "Environment", ValueName: "Path"},
	})
	if err != nil {
		return fmt.Errorf("snapshot HKCU Path: %w", err)
	}
	defer func() {
		_ = winos.DeleteScheduledTask(context.Background(), c.Suite.ShellExe, `\`, taskName)
		_ = winos.DeleteScheduledTask(context.Background(), c.Suite.ShellExe, `\`, hcTaskName)
		_ = winos.StopProcessesUnderDir(context.Background(), c.Suite.ShellExe, c.CaseDir)
		if rErr := winos.RestoreHKCU(snap); rErr != nil {
			c.Logf("cleanup warning: restore HKCU Path: %v", rErr)
		}
	}()

	// Pre-place a sibling file in dotfiles\bin to verify shared_dir=true coexistence.
	binDir := filepath.Join(c.LocalAppData, "dotfiles", "bin")
	siblingFile := filepath.Join(binDir, "coexist-sibling.txt")
	if err := os.MkdirAll(binDir, 0o755); err != nil {
		return err
	}
	if err := os.WriteFile(siblingFile, []byte("sibling-keep\n"), 0o644); err != nil {
		return err
	}

	// Build deterministic local strip_prefix zip fixtures for mupdf and gcloud (including a
	// Unix symlink entry inside gcloud to verify symlink_policy = "skip" on real Windows).
	mupdfVer := c.Suite.Opts.Pins.Tools["mupdf"].Version
	mupdfPrefix := "mupdf-" + mupdfVer + "-windows"
	mupdfSHA, mupdfURL, err := writeLocalTestZip(filepath.Join(c.CaseDir, "fixtures", "mupdf.zip"), []testZipEntry{
		{name: mupdfPrefix + "/", isDir: true},
		{name: mupdfPrefix + "/mutool.exe", body: "stub-mutool-binary"},
		{name: mupdfPrefix + "/README.txt", body: "stub-mupdf-readme"},
	})
	if err != nil {
		return fmt.Errorf("build local mupdf fixture zip: %w", err)
	}

	gcloudVer := c.Suite.Opts.Pins.Tools["gcloud"].Version
	gcloudSHA, gcloudURL, err := writeLocalTestZip(filepath.Join(c.CaseDir, "fixtures", "gcloud.zip"), []testZipEntry{
		{name: "google-cloud-sdk/", isDir: true},
		{name: "google-cloud-sdk/VERSION", body: gcloudVer + "\n"},
		{name: "google-cloud-sdk/properties", body: "[core]\ndisable_usage_reporting = True\n"},
		{name: "google-cloud-sdk/bin/gcloud.cmd", body: "@echo off\r\n"},
		{name: "google-cloud-sdk/bin/gcloud.ps1", body: "# stub\n"},
		{name: "google-cloud-sdk/bin/bq.cmd", body: "@echo off\r\n"},
		{name: "google-cloud-sdk/bin/gsutil.cmd", body: "@echo off\r\n"},
		{name: "google-cloud-sdk/platform/bundledpython/python.exe", body: "stub-python"},
		{name: "google-cloud-sdk/lib/skip-link", body: "../VERSION", isSymlink: true},
	})
	if err != nil {
		return fmt.Errorf("build local gcloud fixture zip: %w", err)
	}

	tools := map[string]bool{
		"windowsCuaDriver": true,
		"windowsCcPages":   true,
		"windowsMupdf":     true,
		"windowsGcloud":    true,
	}
	if err := c.WriteHostTOML("minimum", tools); err != nil {
		return err
	}

	port := 18777
	hcLogon := true
	spec := tfgen.MainTFSpec{
		Group:         "minimum",
		Tools:         tools,
		PilotSteps:    []string{"cua-driver", "cc-pages", "hc-core-at-logon", "mupdf", "gcloud"},
		CcPagesPort:   &port,
		HcCoreAtLogon: &hcLogon,
		MupdfVersion:  mupdfVer,
		MupdfSHA256:   mupdfSHA,
		MupdfURL:      mupdfURL,
		GcloudVersion: gcloudVer,
		GcloudSHA256:  gcloudSHA,
		GcloudURL:     gcloudURL,
	}
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	if err := c.EnsureTofuAndProvider(ctx); err != nil {
		return err
	}

	// 1. Apply cua-driver & cc-pages
	res, err := c.RunDotfiles(ctx, 8*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || res.ExitCode != 0 {
		return cmdErr("T4 apply", res, err)
	}

	// Verify cua-driver extraction + manifest + PATH
	cuaDir := filepath.Join(c.LocalAppData, "Programs", "cua-driver")
	for _, f := range []string{
		"cua-driver.exe",
		"cua-driver-uia.exe",
		"cua-cursor-theme.exe",
		"cua_driver_sdk.dll",
		"cua_driver_node_runtime.node",
		"cua_driver_abi.h",
		".dotfiles-release-meta.json",
	} {
		if _, err := os.Stat(filepath.Join(cuaDir, f)); err != nil {
			return fmt.Errorf("cua-driver missing expected file %s: %w", f, err)
		}
	}
	manifestPath := filepath.Join(c.HomeDir, ".config", "cua-driver", "dotfiles-gui.yaml")
	manifestBytes, err := os.ReadFile(manifestPath)
	if err != nil {
		return fmt.Errorf("cua-driver manifest missing at %s: %w", manifestPath, err)
	}
	if !strings.Contains(string(manifestBytes), "version: 3") {
		return fmt.Errorf("unexpected cua-driver manifest contents:\n%s", string(manifestBytes))
	}

	// Verify cc-pages binary + shared_dir coexistence + config.toml + PATH + scheduled task
	ccPagesExe := filepath.Join(binDir, "cc-pages.exe")
	ccPagesMeta := filepath.Join(binDir, ".dotfiles-release-meta-cc-pages.json")
	if _, err := os.Stat(ccPagesExe); err != nil {
		return fmt.Errorf("cc-pages.exe missing: %w", err)
	}
	if _, err := os.Stat(ccPagesMeta); err != nil {
		return fmt.Errorf("cc-pages shared_dir metadata missing: %w", err)
	}
	if b, err := os.ReadFile(siblingFile); err != nil || string(b) != "sibling-keep\n" {
		return detailErr(fmt.Sprintf("sibling file in dotfiles\\bin was damaged (data=%q)", string(b)), err)
	}
	ccCfgPath := filepath.Join(c.HomeDir, ".config", "cc-pages", "config.toml")
	if b, err := os.ReadFile(ccCfgPath); err != nil || strings.TrimSpace(string(b)) != `addr = "127.0.0.1:18777"` {
		return detailErr(fmt.Sprintf("unexpected cc-pages config.toml (data=%q)", string(b)), err)
	}

	mupdfDir := filepath.Join(c.LocalAppData, "Programs", "mupdf")
	if got, err := os.ReadFile(filepath.Join(mupdfDir, "mutool.exe")); err != nil || string(got) != "stub-mutool-binary" {
		return detailErr(fmt.Sprintf("mupdf stripped mutool.exe mismatch (data=%q)", string(got)), err)
	}
	if _, err := os.Stat(filepath.Join(mupdfDir, mupdfPrefix)); !os.IsNotExist(err) {
		return fmt.Errorf("mupdf strip_prefix dir %s should not exist under %s", mupdfPrefix, mupdfDir)
	}

	gcloudDir := filepath.Join(c.LocalAppData, "Programs", "google-cloud-sdk")
	gcloudBinDir := filepath.Join(gcloudDir, "bin")
	for _, rel := range []string{
		"VERSION",
		"properties",
		filepath.Join("bin", "gcloud.cmd"),
		filepath.Join("bin", "gcloud.ps1"),
		filepath.Join("bin", "bq.cmd"),
		filepath.Join("bin", "gsutil.cmd"),
		filepath.Join("platform", "bundledpython", "python.exe"),
	} {
		if _, err := os.Stat(filepath.Join(gcloudDir, rel)); err != nil {
			return fmt.Errorf("gcloud missing expected stripped file %s: %w", rel, err)
		}
	}
	if _, err := os.Stat(filepath.Join(gcloudDir, "google-cloud-sdk")); !os.IsNotExist(err) {
		return fmt.Errorf("gcloud strip_prefix dir google-cloud-sdk should not exist under %s", gcloudDir)
	}
	if _, err := os.Lstat(filepath.Join(gcloudDir, "lib", "skip-link")); !os.IsNotExist(err) {
		return fmt.Errorf("gcloud symlink entry lib/skip-link should have been skipped")
	}

	pathVal, err := winos.GetHKCUValue("Environment", "Path")
	if err != nil {
		return err
	}
	if !winos.PathContains(pathVal.Value, cuaDir) || !winos.PathContains(pathVal.Value, binDir) || !winos.PathContains(pathVal.Value, mupdfDir) || !winos.PathContains(pathVal.Value, gcloudBinDir) {
		return fmt.Errorf("expected cua-driver, dotfiles\\bin, mupdf, and gcloud\\bin in HKCU Path (%q)", pathVal.Value)
	}

	taskInfo, found, err := winos.GetScheduledTask(ctx, c.Suite.ShellExe, `\`, taskName)
	if err != nil || !found {
		return detailErr(fmt.Sprintf("expected scheduled task \\%s to exist (found=%v)", taskName, found), err)
	}
	if !taskInfo.Enabled || !taskInfo.Hidden || !strings.Contains(strings.ToLower(taskInfo.Execute), "conhost.exe") || !strings.Contains(strings.ToLower(taskInfo.Arguments), "cc-pages.exe") || taskInfo.TriggerCnt < 2 {
		return fmt.Errorf("unexpected scheduled task spec: %+v", taskInfo)
	}

	hcTaskInfo, hcFound, err := winos.GetScheduledTask(ctx, c.Suite.ShellExe, `\`, hcTaskName)
	if err != nil || !hcFound {
		return detailErr(fmt.Sprintf("expected scheduled task \\%s to exist (found=%v)", hcTaskName, hcFound), err)
	}
	if !hcTaskInfo.Enabled || !hcTaskInfo.Hidden || hcTaskInfo.Priority != 4 || hcTaskInfo.TriggerCnt != 1 ||
		!strings.Contains(strings.ToLower(hcTaskInfo.Execute), "conhost.exe") ||
		!strings.Contains(strings.ToLower(hcTaskInfo.Arguments), "herdr-core.exe") ||
		!strings.Contains(hcTaskInfo.Arguments, "server start") ||
		!strings.EqualFold(strings.TrimRight(hcTaskInfo.WorkingDir, `\`), strings.TrimRight(c.HomeDir, `\`)) {
		return fmt.Errorf("unexpected hc-core-at-logon scheduled task spec: %+v", hcTaskInfo)
	}
	c.AssertOK("cua-driver, cc-pages, hc-core-at-logon, mupdf (strip_prefix), and gcloud (strip_prefix + symlink skip) installed and verified")

	// 2. PS5.1 non-hang idempotency check (bounded timeout 2m)
	chkRes, err := c.RunDotfiles(ctx, 2*time.Minute, nil,
		"check", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || chkRes.ExitCode != 0 || !strings.Contains(chkRes.Combined, "OpenTofu: 差分なし") {
		return cmdErr("T4 idempotency check", chkRes, err)
	}
	c.AssertOK(fmt.Sprintf("T4 idempotency check completed without PS5.1 hang in %.1fs with zero diff", chkRes.Duration.Seconds()))

	// Stop any sandbox cc-pages.exe that Task Scheduler's 1-minute interval trigger may have launched
	// before testing declarative teardown, while leaving the task itself registered for OpenTofu to destroy.
	_ = winos.StopProcessesUnderDir(ctx, c.Suite.ShellExe, c.CaseDir)

	// 3. Teardown -> remove cua-driver, cc-pages binary/meta/config/task while preserving sibling file
	spec.PilotSteps = nil
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	delRes, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || delRes.ExitCode != 0 {
		return cmdErr("T4 teardown apply", delRes, err)
	}

	if _, err := os.Stat(cuaDir); err == nil {
		return fmt.Errorf("expected cua-driver dir %s removed", cuaDir)
	}
	if _, err := os.Stat(manifestPath); err == nil {
		return fmt.Errorf("expected cua-driver manifest %s removed", manifestPath)
	}
	if _, err := os.Stat(ccPagesExe); err == nil {
		return fmt.Errorf("expected cc-pages.exe %s removed", ccPagesExe)
	}
	if _, err := os.Stat(ccPagesMeta); err == nil {
		return fmt.Errorf("expected cc-pages metadata %s removed", ccPagesMeta)
	}
	if _, err := os.Stat(ccCfgPath); err == nil {
		return fmt.Errorf("expected cc-pages config.toml %s removed", ccCfgPath)
	}
	if b, err := os.ReadFile(siblingFile); err != nil || string(b) != "sibling-keep\n" {
		return detailErr(fmt.Sprintf("expected sibling file %s preserved after shared_dir destroy", siblingFile), err)
	}
	if _, stillFound, err := winos.GetScheduledTask(ctx, c.Suite.ShellExe, `\`, taskName); err != nil || stillFound {
		return detailErr(fmt.Sprintf("expected scheduled task \\%s unregistered (found=%v)", taskName, stillFound), err)
	}
	if _, stillFound, err := winos.GetScheduledTask(ctx, c.Suite.ShellExe, `\`, hcTaskName); err != nil || stillFound {
		return detailErr(fmt.Sprintf("expected scheduled task \\%s unregistered (found=%v)", hcTaskName, stillFound), err)
	}
	if _, err := os.Stat(mupdfDir); err == nil {
		return fmt.Errorf("expected mupdf dir %s removed", mupdfDir)
	}
	if _, err := os.Stat(gcloudDir); err == nil {
		return fmt.Errorf("expected gcloud dir %s removed", gcloudDir)
	}
	pathAfter, err := winos.GetHKCUValue("Environment", "Path")
	if err != nil {
		return err
	}
	if winos.PathContains(pathAfter.Value, cuaDir) || winos.PathContains(pathAfter.Value, binDir) || winos.PathContains(pathAfter.Value, mupdfDir) || winos.PathContains(pathAfter.Value, gcloudBinDir) {
		return fmt.Errorf("expected cua-driver, dotfiles\\bin, mupdf, and gcloud\\bin removed from HKCU Path (%q)", pathAfter.Value)
	}
	c.AssertOK("teardown removed cua-driver, cc-pages, hc-core-at-logon, mupdf, gcloud binaries/tasks/PATH while preserving sibling file")
	return nil
}

// T5: per-user MSI 3 種 (ask-reason / link-picker / pjpd)
func runT5(ctx context.Context, c *CaseContext) error {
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
	preExisting := map[string]bool{}
	for _, p := range preMSIs {
		if p.ProductCode != "" {
			preExisting[strings.ToUpper(p.ProductCode)] = true
		}
	}

	msiPrefixes := []struct {
		step   string
		prefix string
		dir    string
	}{
		{step: "ask-reason", prefix: "ask-reason", dir: filepath.Join(c.LocalAppData, "Programs", "ask-reason")},
		{step: "link-picker", prefix: "Link Picker", dir: filepath.Join(c.LocalAppData, "Programs", "link-picker")},
		{step: "pjpd", prefix: "pJPD", dir: filepath.Join(c.LocalAppData, "Programs", "pJPD")},
	}

	defer func() {
		// Emergency cleanup: uninstall any of the 3 MSIs that were installed during T5 if teardown failed.
		if after, lErr := winos.ListInstalledMSIs(); lErr == nil {
			for _, m := range msiPrefixes {
				if prod, ok := winos.FindMsiByPrefix(after, m.prefix); ok && prod.ProductCode != "" && !preExisting[strings.ToUpper(prod.ProductCode)] {
					c.Logf("cleanup: uninstalling leftover MSI %s (%s)", prod.DisplayName, prod.ProductCode)
					_ = winos.UninstallMSI(context.Background(), prod.ProductCode)
				}
			}
		}
		if rErr := winos.RestoreHKCU(snap); rErr != nil {
			c.Logf("cleanup warning: restore HKCU Path: %v", rErr)
		}
	}()

	for _, m := range msiPrefixes {
		if prod, ok := winos.FindMsiByPrefix(preMSIs, m.prefix); ok {
			return fmt.Errorf("T5 precondition failed: %s (%s) is already installed on this machine", prod.DisplayName, prod.ProductCode)
		}
	}

	tools := map[string]bool{
		"windowsAskReason":  true,
		"windowsLinkPicker": true,
		"windowsPjpd":       true,
	}
	if err := c.WriteHostTOML("minimum", tools); err != nil {
		return err
	}
	spec := tfgen.MainTFSpec{
		Group:      "minimum",
		Tools:      tools,
		PilotSteps: []string{"ask-reason", "link-picker", "pjpd"},
	}
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	if err := c.EnsureTofuAndProvider(ctx); err != nil {
		return err
	}

	// 1. Real msiexec install of all 3 MSIs
	res, err := c.RunDotfiles(ctx, 10*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || res.ExitCode != 0 {
		return cmdErr("T5 apply", res, err)
	}

	installedMSIs, err := winos.ListInstalledMSIs()
	if err != nil {
		return fmt.Errorf("list MSIs after install: %w", err)
	}
	for _, m := range msiPrefixes {
		prod, ok := winos.FindMsiByPrefix(installedMSIs, m.prefix)
		if !ok {
			return fmt.Errorf("expected MSI %q registered in Uninstall/UserData after apply", m.prefix)
		}
		if _, err := os.Stat(m.dir); err != nil {
			return fmt.Errorf("expected MSI install dir %s to exist: %w", m.dir, err)
		}
		c.Logf("verified MSI installed: %s %s (%s)", prod.DisplayName, prod.Version, prod.ProductCode)
	}
	instances, err := c.ReadStateInstances()
	if err != nil {
		return err
	}
	if len(instances) != 3 {
		return fmt.Errorf("expected 3 MSI resources in state, got %d", len(instances))
	}
	for _, inst := range instances {
		if inst.Origin != "installed" {
			return fmt.Errorf("expected origin=installed for %s, got %q", inst.Address, inst.Origin)
		}
	}
	c.AssertOK("installed ask-reason, link-picker, and pjpd via real msiexec with origin=installed")

	// 2. 2nd pass check -> diff zero (verifies HKCU/HKLM/UserData scan regression)
	chkRes, err := c.RunDotfiles(ctx, 3*time.Minute, nil,
		"check", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || chkRes.ExitCode != 0 || !strings.Contains(chkRes.Combined, "OpenTofu: 差分なし") {
		return cmdErr("T5 2nd check expected diff zero", chkRes, err)
	}
	c.AssertOK("2nd check detected all 3 MSIs via HKCU/HKLM/UserData with zero diff")

	// 3. Remove from pilot_steps -> real msiexec /x uninstall
	spec.PilotSteps = nil
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	delRes, err := c.RunDotfiles(ctx, 10*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || delRes.ExitCode != 0 {
		return cmdErr("T5 teardown apply", delRes, err)
	}

	afterMSIs, err := winos.ListInstalledMSIs()
	if err != nil {
		return fmt.Errorf("list MSIs after uninstall: %w", err)
	}
	for _, m := range msiPrefixes {
		if prod, ok := winos.FindMsiByPrefix(afterMSIs, m.prefix); ok {
			return fmt.Errorf("expected MSI %q uninstalled, still found %+v", m.prefix, prod)
		}
	}
	afterInst, err := c.ReadStateInstances()
	if err != nil {
		return err
	}
	if len(afterInst) != 0 {
		return fmt.Errorf("expected 0 resources in state after MSI teardown, got %d", len(afterInst))
	}
	c.AssertOK("uninstalled all 3 MSIs cleanly via real msiexec /x")
	return nil
}

// T6: winget_package 往復 (stub / real / skip)
func runT6(ctx context.Context, c *CaseContext) error {
	switch c.Suite.Opts.WingetMode {
	case config.WingetModeSkip:
		return ErrSkip{Reason: "winget-mode=skip"}
	case config.WingetModeStub:
		return runT6Stub(ctx, c)
	case config.WingetModeReal:
		return runT6Real(ctx, c)
	default:
		return fmt.Errorf("unsupported winget mode %q", c.Suite.Opts.WingetMode)
	}
}

func runT6Stub(ctx context.Context, c *CaseContext) error {
	if _, err := c.InstallStubBinary("winget.exe"); err != nil {
		return err
	}
	if _, err := c.InstallStubBinary("agy.exe"); err != nil {
		return err
	}
	statePath := filepath.Join(c.CaseDir, "winget-state.json")
	agyVerFile := filepath.Join(c.CaseDir, "agy-version.txt")

	pins := c.Suite.Opts.Pins.Tools
	ghqPin := pins["ghq"]
	fzfPin := pins["fzf"]
	thoriumPin := pins["thorium"]
	agyPin := pins["agy"]

	// Pre-seed ghq so it is adopted (and protected on destroy).
	initState := wingetstub.State{Packages: map[string]wingetstub.PackageRecord{}}
	initState.SetPackage(wingetstub.PackageRecord{
		ID:      ghqPin.PackageID,
		Version: ghqPin.Version,
		Source:  "winget",
		Scope:   "user",
	})
	if err := wingetstub.SaveState(statePath, initState); err != nil {
		return err
	}
	// Initial agy --version matches pinned version.
	if err := os.WriteFile(agyVerFile, []byte(agyPin.Version+"\n"), 0o644); err != nil {
		return err
	}

	c.PrependPathDirs = []string{c.StubBinDir}
	c.ExtraEnv[wingetstub.EnvStateFile] = statePath
	c.ExtraEnv[wingetstub.EnvAgyVersionFile] = agyVerFile

	tools := map[string]bool{
		"windowsThorium":  true,
		"windowsAgy":      true,
		"windowsChrome":   true, // required by windowsAgy in groups.json
		"windowsTreeSize": true,
		"onePassword":     true,
	}
	if err := c.WriteHostTOML("minimum", tools); err != nil {
		return err
	}
	spec := tfgen.MainTFSpec{
		Group:      "minimum",
		Tools:      tools,
		PilotSteps: []string{"fzf", "ghq", "thorium", "agy", "treesize", "op-cli"},
	}
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	if err := c.EnsureTofuAndProvider(ctx); err != nil {
		return err
	}

	// 1. Apply all 5 winget packages (exact + adopted + at_least + at_least/version_command + unpinned)
	res, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || res.ExitCode != 0 {
		return cmdErr("T6(stub) apply", res, err)
	}

	instances, err := c.ReadStateInstances()
	if err != nil {
		return err
	}
	originByAddr := map[string]string{}
	for _, inst := range instances {
		originByAddr[inst.Address] = inst.Origin
	}
	wantOrigins := map[string]string{
		`module.base.windotfiles_winget_package.packages["fzf"]`:      "installed",
		`module.base.windotfiles_winget_package.packages["ghq"]`:      "adopted",
		`module.base.windotfiles_winget_package.packages["thorium"]`:  "installed",
		`module.base.windotfiles_winget_package.packages["agy"]`:      "installed",
		`module.base.windotfiles_winget_package.packages["treesize"]`: "installed",
		`module.base.windotfiles_winget_package.packages["op-cli"]`:   "installed",
	}
	for addr, wantOrigin := range wantOrigins {
		if got := originByAddr[addr]; got != wantOrigin {
			return fmt.Errorf("state origin for %s = %q, want %q (all=%+v)", addr, got, wantOrigin, originByAddr)
		}
	}

	st, err := wingetstub.LoadState(statePath)
	if err != nil {
		return err
	}
	for _, checkPkg := range []struct {
		id  string
		ver string
	}{
		{fzfPin.PackageID, fzfPin.Version},
		{ghqPin.PackageID, ghqPin.Version},
		{thoriumPin.PackageID, thoriumPin.Version},
		{agyPin.PackageID, agyPin.Version},
		{"JAMSoftware.TreeSize.Free", wingetstub.DefaultUnpinnedVersion},
		{"AgileBits.1Password.CLI", wingetstub.DefaultUnpinnedVersion},
	} {
		rec, ok := st.FindPackage(checkPkg.id, "winget")
		if !ok || rec.Version != checkPkg.ver {
			return fmt.Errorf("stub state mismatch for %s: ok=%v rec=%+v wantVer=%s", checkPkg.id, ok, rec, checkPkg.ver)
		}
	}
	c.AssertOK("winget stub applied exact (fzf), adopted (ghq), at_least (thorium/agy), and unpinned (treesize)")

	// 2. 2nd check -> diff zero
	chk1, err := c.RunDotfiles(ctx, 3*time.Minute, nil,
		"check", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || chk1.ExitCode != 0 || !strings.Contains(chk1.Combined, "OpenTofu: 差分なし") {
		return cmdErr("T6(stub) 2nd check expected diff zero", chk1, err)
	}
	c.AssertOK("2nd check returned zero diff")

	// 3. Simulate in-app self-updates:
	//    - thorium bumped in winget list to 99.0.0 (>= pinned)
	//    - agy winget list metadata stays stale at 0.0.1 while `agy --version` reports 99.0.0 (>= pinned)
	st.SetPackage(wingetstub.PackageRecord{
		ID:      thoriumPin.PackageID,
		Version: "99.0.0",
		Source:  "winget",
		Scope:   "user",
	})
	st.SetPackage(wingetstub.PackageRecord{
		ID:      agyPin.PackageID,
		Version: "0.0.1",
		Source:  "winget",
		Scope:   "user",
	})
	if err := wingetstub.SaveState(statePath, st); err != nil {
		return err
	}
	if err := os.WriteFile(agyVerFile, []byte("99.0.0\n"), 0o644); err != nil {
		return err
	}

	chkSelfUpd, err := c.RunDotfiles(ctx, 3*time.Minute, nil,
		"check", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || chkSelfUpd.ExitCode != 0 || !strings.Contains(chkSelfUpd.Combined, "OpenTofu: 差分なし") {
		return cmdErr("T6(stub) at_least + version_command check expected zero diff without downgrade", chkSelfUpd, err)
	}
	c.AssertOK("at_least (thorium) and version_command (agy --version) prevented false downgrade on self-updated versions")

	// 4. Teardown -> installed packages uninstalled; adopted ghq protected!
	spec.PilotSteps = nil
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	delRes, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || delRes.ExitCode != 0 {
		return cmdErr("T6(stub) teardown", delRes, err)
	}

	stAfter, err := wingetstub.LoadState(statePath)
	if err != nil {
		return err
	}
	for _, removedID := range []string{fzfPin.PackageID, thoriumPin.PackageID, agyPin.PackageID, "JAMSoftware.TreeSize.Free", "AgileBits.1Password.CLI"} {
		if _, still := stAfter.FindPackage(removedID, ""); still {
			return fmt.Errorf("expected %s uninstalled on teardown, still present in stub state", removedID)
		}
	}
	if _, kept := stAfter.FindPackage(ghqPin.PackageID, "winget"); !kept {
		return fmt.Errorf("expected origin=adopted package %s to be protected on teardown", ghqPin.PackageID)
	}
	c.AssertOK("teardown uninstalled all installed winget packages and protected adopted ghq")
	return nil
}

func runT6Real(ctx context.Context, c *CaseContext) error {
	steps := []string{"fzf", "ghq"}
	tools := map[string]bool{}
	if c.Suite.Opts.Suite == config.SuiteFull {
		steps = []string{"fzf", "ghq", "thorium", "treesize"}
		tools["windowsThorium"] = true
		tools["windowsTreeSize"] = true
	}

	pkgIDs := map[string]string{
		"fzf":      c.Suite.Opts.Pins.Tools["fzf"].PackageID,
		"ghq":      c.Suite.Opts.Pins.Tools["ghq"].PackageID,
		"thorium":  c.Suite.Opts.Pins.Tools["thorium"].PackageID,
		"treesize": "JAMSoftware.TreeSize.Free",
	}

	// Record pre-existing packages so emergency cleanup never removes user's pre-installed tools.
	preInstalled := map[string]bool{}
	for _, s := range steps {
		id := pkgIDs[s]
		res, _ := c.RunCmd(ctx, 1*time.Minute, nil, "winget",
			"list", "--id", id, "--exact", "--source", "winget", "--accept-source-agreements", "--disable-interactivity")
		if res.ExitCode == 0 && strings.Contains(strings.ToLower(res.Combined), strings.ToLower(id)) {
			preInstalled[id] = true
		}
	}
	defer func() {
		for _, s := range steps {
			id := pkgIDs[s]
			if preInstalled[id] {
				continue
			}
			_, _ = c.RunCmd(context.Background(), 2*time.Minute, nil, "winget",
				"uninstall", "--id", id, "--exact", "--silent", "--accept-source-agreements", "--disable-interactivity")
		}
	}()

	if err := c.WriteHostTOML("minimum", tools); err != nil {
		return err
	}
	spec := tfgen.MainTFSpec{
		Group:      "minimum",
		Tools:      tools,
		PilotSteps: steps,
	}
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	if err := c.EnsureTofuAndProvider(ctx); err != nil {
		return err
	}

	// 1. Apply via real winget
	res, err := c.RunDotfiles(ctx, 15*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || res.ExitCode != 0 {
		return cmdErr("T6(real/"+c.Suite.Opts.Suite+") apply", res, err)
	}
	c.AssertOK(fmt.Sprintf("real winget applied suite=%s (%s)", c.Suite.Opts.Suite, strings.Join(steps, ",")))

	// 2. Idempotency check
	chk, err := c.RunDotfiles(ctx, 5*time.Minute, nil,
		"check", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || chk.ExitCode != 0 || !strings.Contains(chk.Combined, "OpenTofu: 差分なし") {
		return cmdErr("T6(real/"+c.Suite.Opts.Suite+") 2nd check expected zero diff", chk, err)
	}
	c.AssertOK("real winget 2nd check returned zero diff")

	// 3. Teardown
	spec.PilotSteps = nil
	if err := c.WriteMainTF("", spec); err != nil {
		return err
	}
	delRes, err := c.RunDotfiles(ctx, 10*time.Minute, nil,
		"apply", "--steps", "tofu", "--jobs", "1",
		"--tofu-dir", c.TofuDir, "--host-file", c.HostFile, "--repo", c.Suite.Opts.RepoRoot)
	if err != nil || delRes.ExitCode != 0 {
		return cmdErr("T6(real/"+c.Suite.Opts.Suite+") teardown", delRes, err)
	}
	c.AssertOK("real winget teardown completed cleanly")
	return nil
}
