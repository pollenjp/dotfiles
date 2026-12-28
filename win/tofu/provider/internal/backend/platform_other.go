//go:build !windows

package backend

import (
	"context"
	"os/user"
)

func newPlatformEnvStore() EnvStore {
	return NewMemoryEnvStore(nil)
}

func newPlatformPathStore() PathStore {
	return NewMemoryPathStore(RawPath{Kind: "ExpandString"})
}

func newPlatformRegistryStore() RegistryStore {
	return NewMemoryRegistryStore(nil)
}

func newPlatformMsiClient() MsiClient {
	return NewMemoryMsiClient(nil)
}

func defaultMsiLookup(_ context.Context) ([]MsiProduct, error) {
	return nil, nil
}

func newPlatformTaskSchedulerClient() TaskSchedulerClient {
	return NewMemoryTaskSchedulerClient(nil)
}

func newPlatformCurrentUserSID() (string, error) {
	if u, err := user.Current(); err == nil && u != nil && u.Uid != "" {
		return "S-1-5-21-0-0-0-" + u.Uid, nil
	}
	return "S-1-5-21-0-0-0-1000", nil
}
