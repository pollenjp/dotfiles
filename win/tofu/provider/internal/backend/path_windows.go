//go:build windows

package backend

import (
	"context"
	"errors"
	"fmt"

	"golang.org/x/sys/windows/registry"
)

type windowsPathStore struct{}

func newPlatformPathStore() PathStore {
	return &windowsPathStore{}
}

func (s *windowsPathStore) Read(_ context.Context) (RawPath, error) {
	k, err := registry.OpenKey(registry.CURRENT_USER, `Environment`, registry.QUERY_VALUE)
	if err != nil {
		if errors.Is(err, registry.ErrNotExist) {
			return RawPath{Raw: "", Kind: "None"}, nil
		}
		return RawPath{}, fmt.Errorf("open HKCU\\Environment: %w", err)
	}
	defer func() { _ = k.Close() }()

	val, valType, err := k.GetStringValue("Path")
	if err != nil {
		if errors.Is(err, registry.ErrNotExist) {
			return RawPath{Raw: "", Kind: "None"}, nil
		}
		return RawPath{}, fmt.Errorf("read HKCU\\Environment\\Path: %w", err)
	}
	kind := "ExpandString"
	if valType == registry.SZ {
		kind = "String"
	}
	return RawPath{Raw: val, Kind: kind}, nil
}

func (s *windowsPathStore) Write(_ context.Context, value RawPath) error {
	k, _, err := registry.CreateKey(registry.CURRENT_USER, `Environment`, registry.SET_VALUE)
	if err != nil {
		return fmt.Errorf("create/open HKCU\\Environment: %w", err)
	}
	defer func() { _ = k.Close() }()

	if value.Kind == "String" {
		if err := k.SetStringValue("Path", value.Raw); err != nil {
			return fmt.Errorf("set HKCU\\Environment\\Path (REG_SZ): %w", err)
		}
	} else {
		if err := k.SetExpandStringValue("Path", value.Raw); err != nil {
			return fmt.Errorf("set HKCU\\Environment\\Path (REG_EXPAND_SZ): %w", err)
		}
	}
	broadcastEnvironmentChange()
	return nil
}
