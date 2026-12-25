package backend

import (
	"context"
	"errors"
	"fmt"
	"strconv"
	"strings"
	"sync"
)

// Supported HKCU registry value types.
const (
	RegTypeSZ       = "REG_SZ"
	RegTypeExpandSZ = "REG_EXPAND_SZ"
	RegTypeDWord    = "REG_DWORD"
	RegTypeQWord    = "REG_QWORD"
)

// RegistryValue represents a typed value stored under HKCU.
type RegistryValue struct {
	Type  string // REG_SZ, REG_EXPAND_SZ, REG_DWORD, REG_QWORD
	Value string // canonical string form (decimal string for DWORD/QWORD)
}

// FormatDesc returns a compact "TYPE:VALUE" description for diagnostics.
func (v RegistryValue) FormatDesc() string {
	return fmt.Sprintf("%s:%s", v.Type, v.Value)
}

// RegistryStore abstracts HKCU registry value operations.
type RegistryStore interface {
	Get(ctx context.Context, keyPath, valueName string) (val RegistryValue, exists bool, err error)
	Set(ctx context.Context, keyPath, valueName string, val RegistryValue) error
	Delete(ctx context.Context, keyPath, valueName string) error
}

// NormalizeRegistryKeyPath validates and normalizes an HKCU relative subkey path.
func NormalizeRegistryKeyPath(keyPath string) (string, error) {
	p := strings.TrimSpace(keyPath)
	p = strings.ReplaceAll(p, "/", `\`)
	p = strings.Trim(p, `\`)
	if p == "" {
		return "", errors.New("key_path must not be empty")
	}
	upper := strings.ToUpper(p)
	for _, forbidden := range []string{
		"HKCU\\", "HKEY_CURRENT_USER\\",
		"HKLM\\", "HKEY_LOCAL_MACHINE\\",
		"HKCR\\", "HKEY_CLASSES_ROOT\\",
		"HKU\\", "HKEY_USERS\\",
		"HKCC\\", "HKEY_CURRENT_CONFIG\\",
	} {
		if strings.HasPrefix(upper, forbidden) || upper == strings.TrimSuffix(forbidden, `\`) {
			return "", fmt.Errorf("key_path must be a relative subkey under HKCU without hive prefix: %q", keyPath)
		}
	}
	return p, nil
}

// ValidateRegistryValue validates valType and normalizes raw into canonical RegistryValue.
func ValidateRegistryValue(valType, raw string) (RegistryValue, error) {
	t := strings.ToUpper(strings.TrimSpace(valType))
	switch t {
	case RegTypeSZ, RegTypeExpandSZ:
		return RegistryValue{Type: t, Value: raw}, nil
	case RegTypeDWord:
		n, err := strconv.ParseUint(strings.TrimSpace(raw), 10, 32)
		if err != nil {
			return RegistryValue{}, fmt.Errorf("REG_DWORD value must be an unsigned 32-bit decimal integer (0..4294967295): %q", raw)
		}
		return RegistryValue{Type: t, Value: strconv.FormatUint(n, 10)}, nil
	case RegTypeQWord:
		n, err := strconv.ParseUint(strings.TrimSpace(raw), 10, 64)
		if err != nil {
			return RegistryValue{}, fmt.Errorf("REG_QWORD value must be an unsigned 64-bit decimal integer: %q", raw)
		}
		return RegistryValue{Type: t, Value: strconv.FormatUint(n, 10)}, nil
	default:
		return RegistryValue{}, fmt.Errorf("unsupported value_type %q (expected REG_SZ, REG_EXPAND_SZ, REG_DWORD, or REG_QWORD)", valType)
	}
}

// MemoryRegistryStore is a thread-safe in-memory RegistryStore for tests and non-Windows builds.
type MemoryRegistryStore struct {
	mu     sync.Mutex
	values map[string]RegistryValue
}

// NewMemoryRegistryStore constructs a MemoryRegistryStore with optional initial entries.
// Keys in initial are formatted as "<keyPath>\\<valueName>" (case-insensitive).
func NewMemoryRegistryStore(initial map[string]RegistryValue) *MemoryRegistryStore {
	m := make(map[string]RegistryValue, len(initial))
	for k, v := range initial {
		m[strings.ToLower(strings.ReplaceAll(k, "/", `\`))] = v
	}
	return &MemoryRegistryStore{values: m}
}

func memRegKey(keyPath, valueName string) string {
	normPath := strings.Trim(strings.ReplaceAll(strings.TrimSpace(keyPath), "/", `\`), `\`)
	return strings.ToLower(normPath + `\` + valueName)
}

func (s *MemoryRegistryStore) Get(_ context.Context, keyPath, valueName string) (RegistryValue, bool, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	v, ok := s.values[memRegKey(keyPath, valueName)]
	return v, ok, nil
}

func (s *MemoryRegistryStore) Set(_ context.Context, keyPath, valueName string, val RegistryValue) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.values[memRegKey(keyPath, valueName)] = val
	return nil
}

func (s *MemoryRegistryStore) Delete(_ context.Context, keyPath, valueName string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	delete(s.values, memRegKey(keyPath, valueName))
	return nil
}
