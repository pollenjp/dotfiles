package backend

import (
	"context"
	"net/http"
	"sync"
	"time"
)

// EnvStore abstracts user-scope environment variable storage (HKCU\Environment on Windows).
type EnvStore interface {
	Get(ctx context.Context, name string) (value string, exists bool, err error)
	Set(ctx context.Context, name, value string) error
	Delete(ctx context.Context, name string) error
}

// RawPath represents the raw registry value of HKCU\Environment\Path without expanding %VAR%.
type RawPath struct {
	Raw  string
	Kind string // "ExpandString", "String", or "None"
}

// PathStore abstracts user-scope PATH storage (HKCU\Environment\Path on Windows).
type PathStore interface {
	Read(ctx context.Context) (RawPath, error)
	Write(ctx context.Context, value RawPath) error
}

// WingetEntry holds an installed package discovered via `winget list`.
type WingetEntry struct {
	ID      string
	Version string
	Source  string
}

// WingetClient abstracts winget CLI queries and install/uninstall actions.
type WingetClient interface {
	FindInstalled(ctx context.Context, packageID, source string) (WingetEntry, bool, error)
	Install(ctx context.Context, packageID, version, source, scope string) error
	Uninstall(ctx context.Context, packageID string) error
	Invalidate()
}

// CommandRunner executes a command directly without a shell and returns combined stdout/stderr.
type CommandRunner func(ctx context.Context, argv []string) (string, error)

// Backend aggregates OS-interacting dependencies so every resource can run natively on Windows
// and deterministically in cross-platform unit tests.
type Backend struct {
	Env            EnvStore
	Path           PathStore
	Winget         WingetClient
	Registry       RegistryStore
	Msi            MsiClient
	TaskScheduler  TaskSchedulerClient
	VSCode         VSCodeClient
	CommandRunner  CommandRunner
	CurrentUserSID func() (string, error)
	HTTPClient     *http.Client
	Now            func() time.Time
}

// NewDefault returns the production Backend for the current OS.
func NewDefault() *Backend {
	return &Backend{
		Env:            newPlatformEnvStore(),
		Path:           newPlatformPathStore(),
		Winget:         NewExecWingetClient(nil),
		Registry:       newPlatformRegistryStore(),
		Msi:            newPlatformMsiClient(),
		TaskScheduler:  newPlatformTaskSchedulerClient(),
		VSCode:         NewExecVSCodeClient(nil),
		CommandRunner:  DefaultCommandRunner,
		CurrentUserSID: newPlatformCurrentUserSID,
		HTTPClient:     &http.Client{Timeout: 5 * time.Minute},
		Now:            time.Now,
	}
}

// MemoryEnvStore is a thread-safe in-memory EnvStore for tests and non-Windows fallback.
type MemoryEnvStore struct {
	mu   sync.Mutex
	vars map[string]string
}

// NewMemoryEnvStore constructs a MemoryEnvStore with optional initial variables.
func NewMemoryEnvStore(initial map[string]string) *MemoryEnvStore {
	m := make(map[string]string, len(initial))
	for k, v := range initial {
		m[k] = v
	}
	return &MemoryEnvStore{vars: m}
}

func (s *MemoryEnvStore) Get(_ context.Context, name string) (string, bool, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	v, ok := s.vars[name]
	return v, ok, nil
}

func (s *MemoryEnvStore) Set(_ context.Context, name, value string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.vars[name] = value
	return nil
}

func (s *MemoryEnvStore) Delete(_ context.Context, name string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	delete(s.vars, name)
	return nil
}

// MemoryPathStore is a thread-safe in-memory PathStore for tests and non-Windows fallback.
type MemoryPathStore struct {
	mu  sync.Mutex
	val RawPath
}

// NewMemoryPathStore constructs a MemoryPathStore with an initial RawPath value.
func NewMemoryPathStore(initial RawPath) *MemoryPathStore {
	if initial.Kind == "" {
		initial.Kind = "ExpandString"
	}
	return &MemoryPathStore{val: initial}
}

func (s *MemoryPathStore) Read(_ context.Context) (RawPath, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.val, nil
}

func (s *MemoryPathStore) Write(_ context.Context, value RawPath) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.val = value
	return nil
}
