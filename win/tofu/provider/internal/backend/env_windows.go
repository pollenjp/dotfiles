//go:build windows

package backend

import (
	"context"
	"errors"
	"fmt"
	"syscall"
	"unsafe"

	"golang.org/x/sys/windows/registry"
)

var (
	user32                 = syscall.NewLazyDLL("user32.dll")
	procSendMessageTimeout = user32.NewProc("SendMessageTimeoutW")
)

const (
	hwndBroadcast   = 0xffff
	wmSettingChange = 0x001a
	smtoAbortIfHung = 0x0002
)

func broadcastEnvironmentChange() {
	envPtr, err := syscall.UTF16PtrFromString("Environment")
	if err != nil {
		return
	}
	_, _, _ = procSendMessageTimeout.Call(
		uintptr(hwndBroadcast),
		uintptr(wmSettingChange),
		0,
		uintptr(unsafe.Pointer(envPtr)),
		uintptr(smtoAbortIfHung),
		uintptr(5000),
		0,
	)
}

type windowsEnvStore struct{}

func newPlatformEnvStore() EnvStore {
	return &windowsEnvStore{}
}

func (s *windowsEnvStore) Get(_ context.Context, name string) (string, bool, error) {
	k, err := registry.OpenKey(registry.CURRENT_USER, `Environment`, registry.QUERY_VALUE)
	if err != nil {
		if errors.Is(err, registry.ErrNotExist) {
			return "", false, nil
		}
		return "", false, fmt.Errorf("open HKCU\\Environment: %w", err)
	}
	defer func() { _ = k.Close() }()

	val, _, err := k.GetStringValue(name)
	if err != nil {
		if errors.Is(err, registry.ErrNotExist) {
			return "", false, nil
		}
		return "", false, fmt.Errorf("read HKCU\\Environment\\%s: %w", name, err)
	}
	return val, true, nil
}

func (s *windowsEnvStore) Set(_ context.Context, name, value string) error {
	k, _, err := registry.CreateKey(registry.CURRENT_USER, `Environment`, registry.SET_VALUE)
	if err != nil {
		return fmt.Errorf("create/open HKCU\\Environment: %w", err)
	}
	defer func() { _ = k.Close() }()

	if err := k.SetStringValue(name, value); err != nil {
		return fmt.Errorf("set HKCU\\Environment\\%s: %w", name, err)
	}
	broadcastEnvironmentChange()
	return nil
}

func (s *windowsEnvStore) Delete(_ context.Context, name string) error {
	k, err := registry.OpenKey(registry.CURRENT_USER, `Environment`, registry.SET_VALUE)
	if err != nil {
		if errors.Is(err, registry.ErrNotExist) {
			return nil
		}
		return fmt.Errorf("open HKCU\\Environment: %w", err)
	}
	defer func() { _ = k.Close() }()

	if err := k.DeleteValue(name); err != nil && !errors.Is(err, registry.ErrNotExist) {
		return fmt.Errorf("delete HKCU\\Environment\\%s: %w", name, err)
	}
	broadcastEnvironmentChange()
	return nil
}
