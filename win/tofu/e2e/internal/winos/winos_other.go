//go:build !windows

package winos

import (
	"context"
	"errors"
)

var errWindowsOnly = errors.New("windows OS APIs are only supported on Windows")

func CurrentUserSID() (string, error) {
	return "", errWindowsOnly
}

func GetHKCUValue(_, _ string) (RegValue, error) {
	return RegValue{}, errWindowsOnly
}

func SetHKCUValue(_, _ string, _ RegValue) error {
	return errWindowsOnly
}

func DeleteHKCUValue(_, _ string) error {
	return errWindowsOnly
}

func SnapshotHKCU(_ []RegKeySpec) ([]RegSnapshotEntry, error) {
	return nil, errWindowsOnly
}

func RestoreHKCU(_ []RegSnapshotEntry) error {
	return errWindowsOnly
}

func ListInstalledMSIs() ([]MsiProduct, error) {
	return nil, errWindowsOnly
}

func UninstallMSI(_ context.Context, _ string) error {
	return errWindowsOnly
}

func GetScheduledTask(_ context.Context, _, _, _ string) (ScheduledTaskInfo, bool, error) {
	return ScheduledTaskInfo{}, false, errWindowsOnly
}

func DeleteScheduledTask(_ context.Context, _, _, _ string) error {
	return errWindowsOnly
}

func StopProcessesUnderDir(_ context.Context, _, _ string) error {
	return errWindowsOnly
}
