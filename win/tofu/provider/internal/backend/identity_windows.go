//go:build windows

package backend

import (
	"fmt"

	"golang.org/x/sys/windows"
)

func newPlatformCurrentUserSID() (string, error) {
	tu, err := windows.GetCurrentProcessToken().GetTokenUser()
	if err != nil {
		return "", fmt.Errorf("resolve current Windows user SID: %w", err)
	}
	if tu == nil || tu.User.Sid == nil {
		return "", fmt.Errorf("resolve current Windows user SID: empty token user")
	}
	return tu.User.Sid.String(), nil
}

func currentUserSID() string {
	sid, err := newPlatformCurrentUserSID()
	if err != nil {
		return ""
	}
	return sid
}
