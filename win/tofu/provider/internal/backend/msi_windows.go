//go:build windows

package backend

import (
	"context"
	"errors"
	"fmt"
	"regexp"
	"strings"

	"golang.org/x/sys/windows/registry"
)

var guidPattern = regexp.MustCompile(`\{[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}\}`)

func newPlatformMsiClient() MsiClient {
	return NewExecMsiClient(nil, nil)
}

func defaultMsiLookup(_ context.Context) ([]MsiProduct, error) {
	uninstallKeys := []string{
		`Software\Microsoft\Windows\CurrentVersion\Uninstall`,
		`Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall`,
	}

	seen := make(map[string]struct{})
	var products []MsiProduct

	for _, basePath := range uninstallKeys {
		parent, err := registry.OpenKey(registry.CURRENT_USER, basePath, registry.ENUMERATE_SUB_KEYS)
		if err != nil {
			if errors.Is(err, registry.ErrNotExist) {
				continue
			}
			return nil, fmt.Errorf("open HKCU\\%s: %w", basePath, err)
		}
		names, readErr := parent.ReadSubKeyNames(-1)
		_ = parent.Close()
		if readErr != nil {
			return nil, fmt.Errorf("enumerate HKCU\\%s: %w", basePath, readErr)
		}

		for _, subName := range names {
			sub, err := registry.OpenKey(registry.CURRENT_USER, basePath+`\`+subName, registry.QUERY_VALUE)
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
			products = append(products, MsiProduct{
				ProductCode: code,
				DisplayName: displayName,
				Version:     displayVersion,
			})
		}
	}

	return products, nil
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
