//go:build windows

package backend

import (
	"context"
	"errors"
	"fmt"
	"strconv"

	"golang.org/x/sys/windows/registry"
)

type windowsRegistryStore struct{}

func newPlatformRegistryStore() RegistryStore {
	return &windowsRegistryStore{}
}

func (s *windowsRegistryStore) Get(_ context.Context, keyPath, valueName string) (RegistryValue, bool, error) {
	normPath, err := NormalizeRegistryKeyPath(keyPath)
	if err != nil {
		return RegistryValue{}, false, err
	}
	k, err := registry.OpenKey(registry.CURRENT_USER, normPath, registry.QUERY_VALUE)
	if err != nil {
		if errors.Is(err, registry.ErrNotExist) {
			return RegistryValue{}, false, nil
		}
		return RegistryValue{}, false, fmt.Errorf("open HKCU\\%s: %w", normPath, err)
	}
	defer func() { _ = k.Close() }()

	_, valType, err := k.GetValue(valueName, nil)
	if err != nil && !errors.Is(err, registry.ErrShortBuffer) {
		if errors.Is(err, registry.ErrNotExist) {
			return RegistryValue{}, false, nil
		}
		return RegistryValue{}, false, fmt.Errorf("stat HKCU\\%s\\%s: %w", normPath, valueName, err)
	}

	switch valType {
	case registry.SZ:
		v, _, err := k.GetStringValue(valueName)
		if err != nil {
			return RegistryValue{}, false, fmt.Errorf("read REG_SZ HKCU\\%s\\%s: %w", normPath, valueName, err)
		}
		return RegistryValue{Type: RegTypeSZ, Value: v}, true, nil
	case registry.EXPAND_SZ:
		v, _, err := k.GetStringValue(valueName)
		if err != nil {
			return RegistryValue{}, false, fmt.Errorf("read REG_EXPAND_SZ HKCU\\%s\\%s: %w", normPath, valueName, err)
		}
		return RegistryValue{Type: RegTypeExpandSZ, Value: v}, true, nil
	case registry.DWORD:
		v, _, err := k.GetIntegerValue(valueName)
		if err != nil {
			return RegistryValue{}, false, fmt.Errorf("read REG_DWORD HKCU\\%s\\%s: %w", normPath, valueName, err)
		}
		return RegistryValue{Type: RegTypeDWord, Value: strconv.FormatUint(v, 10)}, true, nil
	case registry.QWORD:
		v, _, err := k.GetIntegerValue(valueName)
		if err != nil {
			return RegistryValue{}, false, fmt.Errorf("read REG_QWORD HKCU\\%s\\%s: %w", normPath, valueName, err)
		}
		return RegistryValue{Type: RegTypeQWord, Value: strconv.FormatUint(v, 10)}, true, nil
	default:
		return RegistryValue{}, false, fmt.Errorf("unsupported existing registry value type (%d) at HKCU\\%s\\%s", valType, normPath, valueName)
	}
}

func (s *windowsRegistryStore) Set(_ context.Context, keyPath, valueName string, val RegistryValue) error {
	normPath, err := NormalizeRegistryKeyPath(keyPath)
	if err != nil {
		return err
	}
	normVal, err := ValidateRegistryValue(val.Type, val.Value)
	if err != nil {
		return err
	}

	k, _, err := registry.CreateKey(registry.CURRENT_USER, normPath, registry.SET_VALUE)
	if err != nil {
		return fmt.Errorf("create/open HKCU\\%s: %w", normPath, err)
	}
	defer func() { _ = k.Close() }()

	switch normVal.Type {
	case RegTypeSZ:
		if err := k.SetStringValue(valueName, normVal.Value); err != nil {
			return fmt.Errorf("set REG_SZ HKCU\\%s\\%s: %w", normPath, valueName, err)
		}
	case RegTypeExpandSZ:
		if err := k.SetExpandStringValue(valueName, normVal.Value); err != nil {
			return fmt.Errorf("set REG_EXPAND_SZ HKCU\\%s\\%s: %w", normPath, valueName, err)
		}
	case RegTypeDWord:
		n, err := strconv.ParseUint(normVal.Value, 10, 32)
		if err != nil {
			return err
		}
		if err := k.SetDWordValue(valueName, uint32(n)); err != nil {
			return fmt.Errorf("set REG_DWORD HKCU\\%s\\%s: %w", normPath, valueName, err)
		}
	case RegTypeQWord:
		n, err := strconv.ParseUint(normVal.Value, 10, 64)
		if err != nil {
			return err
		}
		if err := k.SetQWordValue(valueName, n); err != nil {
			return fmt.Errorf("set REG_QWORD HKCU\\%s\\%s: %w", normPath, valueName, err)
		}
	default:
		return fmt.Errorf("unsupported registry value type %q", normVal.Type)
	}
	return nil
}

func (s *windowsRegistryStore) Delete(_ context.Context, keyPath, valueName string) error {
	normPath, err := NormalizeRegistryKeyPath(keyPath)
	if err != nil {
		return err
	}
	k, err := registry.OpenKey(registry.CURRENT_USER, normPath, registry.SET_VALUE)
	if err != nil {
		if errors.Is(err, registry.ErrNotExist) {
			return nil
		}
		return fmt.Errorf("open HKCU\\%s: %w", normPath, err)
	}
	defer func() { _ = k.Close() }()

	if err := k.DeleteValue(valueName); err != nil && !errors.Is(err, registry.ErrNotExist) {
		return fmt.Errorf("delete HKCU\\%s\\%s: %w", normPath, valueName, err)
	}
	return nil
}
