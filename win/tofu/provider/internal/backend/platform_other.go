//go:build !windows

package backend

func newPlatformEnvStore() EnvStore {
	return NewMemoryEnvStore(nil)
}

func newPlatformPathStore() PathStore {
	return NewMemoryPathStore(RawPath{Kind: "ExpandString"})
}
