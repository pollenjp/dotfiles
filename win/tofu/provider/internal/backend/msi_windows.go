//go:build windows

package backend

import (
	"context"
	"errors"
	"fmt"
	"os"
	"regexp"
	"strings"

	"golang.org/x/sys/windows"
	"golang.org/x/sys/windows/registry"
)

var guidPattern = regexp.MustCompile(`\{[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}\}`)

type msiUninstallRoot struct {
	hive     registry.Key
	hiveName string
	path     string
}

func newPlatformMsiClient() MsiClient {
	return NewExecMsiClient(nil, nil)
}

func currentUserSID() string {
	tu, err := windows.GetCurrentProcessToken().GetTokenUser()
	if err != nil || tu == nil || tu.User.Sid == nil {
		return ""
	}
	return tu.User.Sid.String()
}

func isSkippableRegistryErr(err error) bool {
	return errors.Is(err, registry.ErrNotExist) ||
		errors.Is(err, os.ErrPermission) ||
		errors.Is(err, windows.ERROR_ACCESS_DENIED)
}

func defaultMsiLookup(_ context.Context) ([]MsiProduct, error) {
	roots := []msiUninstallRoot{
		{hive: registry.CURRENT_USER, hiveName: "HKCU", path: `Software\Microsoft\Windows\CurrentVersion\Uninstall`},
		{hive: registry.CURRENT_USER, hiveName: "HKCU", path: `Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall`},
		{hive: registry.LOCAL_MACHINE, hiveName: "HKLM", path: `Software\Microsoft\Windows\CurrentVersion\Uninstall`},
		{hive: registry.LOCAL_MACHINE, hiveName: "HKLM", path: `Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall`},
	}

	var userDataProducts *msiUninstallRoot
	if sid := currentUserSID(); sid != "" {
		userDataProducts = &msiUninstallRoot{
			hive:     registry.LOCAL_MACHINE,
			hiveName: "HKLM",
			path:     `Software\Microsoft\Windows\CurrentVersion\Installer\UserData\` + sid + `\Products`,
		}
	}

	return lookupMsiProducts(roots, userDataProducts)
}

func lookupMsiProducts(roots []msiUninstallRoot, userDataProducts *msiUninstallRoot) ([]MsiProduct, error) {
	seen := make(map[string]struct{})
	var products []MsiProduct

	for _, root := range roots {
		if err := scanUninstallRoot(root, "", seen, &products); err != nil {
			return nil, err
		}
	}

	if userDataProducts != nil {
		if err := scanUninstallRoot(*userDataProducts, "InstallProperties", seen, &products); err != nil {
			return nil, err
		}
	}

	return products, nil
}

func scanUninstallRoot(root msiUninstallRoot, childSuffix string, seen map[string]struct{}, products *[]MsiProduct) error {
	parent, err := registry.OpenKey(root.hive, root.path, registry.ENUMERATE_SUB_KEYS)
	if err != nil {
		if isSkippableRegistryErr(err) {
			return nil
		}
		return fmt.Errorf("open %s\\%s: %w", root.hiveName, root.path, err)
	}
	names, readErr := parent.ReadSubKeyNames(-1)
	_ = parent.Close()
	if readErr != nil {
		if isSkippableRegistryErr(readErr) {
			return nil
		}
		return fmt.Errorf("enumerate %s\\%s: %w", root.hiveName, root.path, readErr)
	}

	for _, subName := range names {
		subPath := root.path + `\` + subName
		if childSuffix != "" {
			subPath += `\` + childSuffix
		}
		sub, err := registry.OpenKey(root.hive, subPath, registry.QUERY_VALUE)
		if err != nil {
			continue
		}
		displayName, _, _ := sub.GetStringValue("DisplayName")
		displayVersion, _, _ := sub.GetStringValue("DisplayVersion")
		uninstallString, _, _ := sub.GetStringValue("UninstallString")
		_ = sub.Close()

		code := extractProductCode(subName, uninstallString)
		if code == "" && strings.TrimSpace(displayName) == "" {
			continue
		}
		dedupKey := strings.ToLower(code + "|" + displayName)
		if _, ok := seen[dedupKey]; ok {
			continue
		}
		seen[dedupKey] = struct{}{}
		*products = append(*products, MsiProduct{
			ProductCode: code,
			DisplayName: displayName,
			Version:     displayVersion,
		})
	}
	return nil
}

func extractProductCode(subKeyName, uninstallString string) string {
	if m := guidPattern.FindString(subKeyName); m != "" {
		return NormalizeProductCode(m)
	}
	if m := guidPattern.FindString(uninstallString); m != "" {
		return NormalizeProductCode(m)
	}
	return ""
}
