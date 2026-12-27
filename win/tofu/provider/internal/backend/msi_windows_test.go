//go:build windows

package backend

import (
	"context"
	"fmt"
	"testing"
	"time"

	"golang.org/x/sys/windows/registry"
)

func createTestUninstallEntry(t *testing.T, path, displayName, displayVersion, uninstallString string) {
	t.Helper()
	k, _, err := registry.CreateKey(registry.CURRENT_USER, path, registry.SET_VALUE)
	if err != nil {
		t.Fatalf("CreateKey(%s) failed: %v", path, err)
	}
	defer func() { _ = k.Close() }()
	if displayName != "" {
		if err := k.SetStringValue("DisplayName", displayName); err != nil {
			t.Fatal(err)
		}
	}
	if displayVersion != "" {
		if err := k.SetStringValue("DisplayVersion", displayVersion); err != nil {
			t.Fatal(err)
		}
	}
	if uninstallString != "" {
		if err := k.SetStringValue("UninstallString", uninstallString); err != nil {
			t.Fatal(err)
		}
	}
}

func TestLookupMsiProductsScansMultipleRootsAndUserDataAndDeduplicates(t *testing.T) {
	base := fmt.Sprintf(`Software\PollenjpDotfilesMsiTest-%d`, time.Now().UnixNano())
	t.Cleanup(func() {
		deleteRegistryTree(registry.CURRENT_USER, base)
	})

	hkcuRoot := base + `\HKCU\Uninstall`
	hklmRoot := base + `\HKLM\Uninstall`
	hklmWowRoot := base + `\HKLM\WOW6432Node\Uninstall`
	missingRoot := base + `\Missing\Uninstall`
	userDataRoot := base + `\Installer\UserData\Products`

	// 1. Entry in first root (simulating HKCU)
	createTestUninstallEntry(t,
		hkcuRoot+`\{11111111-1111-1111-1111-111111111111}`,
		"Example User Tool",
		"1.0.0",
		`MsiExec.exe /X{11111111-1111-1111-1111-111111111111}`,
	)
	// 2. Entry in second root (simulating HKLM) + duplicate of #1 with a different version to verify first-root-wins dedup
	createTestUninstallEntry(t,
		hklmRoot+`\{22222222-2222-2222-2222-222222222222}`,
		"Example Machine Tool",
		"2.1.0",
		`MsiExec.exe /I{22222222-2222-2222-2222-222222222222}`,
	)
	createTestUninstallEntry(t,
		hklmRoot+`\{11111111-1111-1111-1111-111111111111}`,
		"Example User Tool",
		"9.9.9",
		`MsiExec.exe /X{11111111-1111-1111-1111-111111111111}`,
	)
	// 3. Entry in WOW6432Node root with GUID only in UninstallString
	createTestUninstallEntry(t,
		hklmWowRoot+`\LegacyAppKey`,
		"Example Wow Tool",
		"3.2.1",
		`MsiExec.exe /X{33333333-3333-3333-3333-333333333333}`,
	)
	// 4. Entry in Installer\UserData\<SID>\Products\<packed>\InstallProperties (GUID in UninstallString)
	createTestUninstallEntry(t,
		userDataRoot+`\44444444444444444444444444444444\InstallProperties`,
		"Example UserData MSI",
		"4.0.0",
		`MsiExec.exe /I{44444444-4444-4444-4444-444444444444}`,
	)

	roots := []msiUninstallRoot{
		{hive: registry.CURRENT_USER, hiveName: "HKCU", path: hkcuRoot},
		{hive: registry.CURRENT_USER, hiveName: "HKCU", path: missingRoot},
		{hive: registry.CURRENT_USER, hiveName: "HKLM-sim", path: hklmRoot},
		{hive: registry.CURRENT_USER, hiveName: "HKLM-wow-sim", path: hklmWowRoot},
	}
	ud := &msiUninstallRoot{hive: registry.CURRENT_USER, hiveName: "HKLM-ud-sim", path: userDataRoot}

	products, err := lookupMsiProducts(roots, ud)
	if err != nil {
		t.Fatalf("lookupMsiProducts failed: %v", err)
	}
	if len(products) != 4 {
		t.Fatalf("expected 4 deduplicated products, got %d: %+v", len(products), products)
	}

	byCode := make(map[string]MsiProduct, len(products))
	for _, p := range products {
		byCode[p.ProductCode] = p
	}
	if p := byCode["{11111111-1111-1111-1111-111111111111}"]; p.Version != "1.0.0" {
		t.Fatalf("expected first-root dedup version 1.0.0, got %+v", p)
	}
	if p := byCode["{22222222-2222-2222-2222-222222222222}"]; p.DisplayName != "Example Machine Tool" || p.Version != "2.1.0" {
		t.Fatalf("HKLM product mismatch: %+v", p)
	}
	if p := byCode["{33333333-3333-3333-3333-333333333333}"]; p.DisplayName != "Example Wow Tool" || p.Version != "3.2.1" {
		t.Fatalf("WOW6432Node product mismatch: %+v", p)
	}
	if p := byCode["{44444444-4444-4444-4444-444444444444}"]; p.DisplayName != "Example UserData MSI" || p.Version != "4.0.0" {
		t.Fatalf("UserData InstallProperties product mismatch: %+v", p)
	}
}

func TestDefaultMsiLookupRunsOnLiveWindows(t *testing.T) {
	products, err := defaultMsiLookup(context.Background())
	if err != nil {
		t.Fatalf("defaultMsiLookup failed on live Windows: %v", err)
	}
	if len(products) == 0 {
		t.Fatalf("expected at least 1 installed product from HKCU/HKLM Uninstall on Windows")
	}
}
