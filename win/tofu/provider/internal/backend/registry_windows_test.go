//go:build windows

package backend

import (
	"context"
	"fmt"
	"testing"
	"time"

	"golang.org/x/sys/windows/registry"
)

func deleteRegistryTree(root registry.Key, subPath string) {
	k, err := registry.OpenKey(root, subPath, registry.ENUMERATE_SUB_KEYS|registry.QUERY_VALUE)
	if err == nil {
		names, _ := k.ReadSubKeyNames(-1)
		_ = k.Close()
		for _, name := range names {
			deleteRegistryTree(root, subPath+`\`+name)
		}
	}
	_ = registry.DeleteKey(root, subPath)
}

func TestWindowsRegistryStoreLiveTempHKCU(t *testing.T) {
	ctx := context.Background()
	store := newPlatformRegistryStore()

	parentKey := fmt.Sprintf(`Software\PollenjpDotfilesProviderTest-%d`, time.Now().UnixNano())
	subKey := parentKey + `\Nested`
	t.Cleanup(func() {
		deleteRegistryTree(registry.CURRENT_USER, parentKey)
	})

	cases := []struct {
		name string
		val  RegistryValue
	}{
		{name: "StringVal", val: RegistryValue{Type: RegTypeSZ, Value: "hello-world"}},
		{name: "ExpandVal", val: RegistryValue{Type: RegTypeExpandSZ, Value: `%USERPROFILE%\example\path`}},
		{name: "DwordVal", val: RegistryValue{Type: RegTypeDWord, Value: "123456"}},
		{name: "QwordVal", val: RegistryValue{Type: RegTypeQWord, Value: "9876543210123"}},
	}

	for _, tc := range cases {
		if _, exists, err := store.Get(ctx, subKey, tc.name); err != nil || exists {
			t.Fatalf("expected %s absent initially: exists=%v err=%v", tc.name, exists, err)
		}
		if err := store.Set(ctx, subKey, tc.name, tc.val); err != nil {
			t.Fatalf("Set %s failed: %v", tc.name, err)
		}
		got, exists, err := store.Get(ctx, subKey, tc.name)
		if err != nil || !exists {
			t.Fatalf("Get %s failed: exists=%v err=%v", tc.name, exists, err)
		}
		if got != tc.val {
			t.Fatalf("Get %s mismatch: got %+v, want %+v", tc.name, got, tc.val)
		}
		if err := store.Delete(ctx, subKey, tc.name); err != nil {
			t.Fatalf("Delete %s failed: %v", tc.name, err)
		}
		if _, exists, err := store.Get(ctx, subKey, tc.name); err != nil || exists {
			t.Fatalf("expected %s deleted: exists=%v err=%v", tc.name, exists, err)
		}
	}

	// Idempotent delete on missing key/value must not error.
	if err := store.Delete(ctx, parentKey+`\NonExistent`, "Missing"); err != nil {
		t.Fatalf("Delete on nonexistent key failed: %v", err)
	}
}
