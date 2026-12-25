//go:build !windows

package backend

import "context"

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
