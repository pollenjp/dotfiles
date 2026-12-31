package provider_test

import (
	"archive/zip"
	"bytes"
	"context"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/hashicorp/terraform-plugin-framework/providerserver"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/tfsdk"
	"github.com/hashicorp/terraform-plugin-go/tfprotov6"
	"github.com/hashicorp/terraform-plugin-go/tftypes"
	accresource "github.com/hashicorp/terraform-plugin-testing/helper/resource"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/provider"
)

type fakeWinget struct {
	mu           sync.Mutex
	installed    map[string]backend.WingetEntry
	installCalls []string
	removeCalls  []string
}

func newFakeWinget(initial map[string]string) *fakeWinget {
	m := make(map[string]backend.WingetEntry, len(initial))
	for id, ver := range initial {
		m[strings.ToLower(id)] = backend.WingetEntry{ID: id, Version: ver, Source: "winget"}
	}
	return &fakeWinget{installed: m}
}

func (f *fakeWinget) FindInstalled(_ context.Context, packageID, _ string) (backend.WingetEntry, bool, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	e, ok := f.installed[strings.ToLower(packageID)]
	return e, ok, nil
}

func (f *fakeWinget) Install(_ context.Context, packageID, version, source, _ string) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.installCalls = append(f.installCalls, packageID)
	if version == "" {
		version = "1.0.0"
	}
	f.installed[strings.ToLower(packageID)] = backend.WingetEntry{ID: packageID, Version: version, Source: source}
	return nil
}

func (f *fakeWinget) Uninstall(_ context.Context, packageID string) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.removeCalls = append(f.removeCalls, packageID)
	delete(f.installed, strings.ToLower(packageID))
	return nil
}

func (f *fakeWinget) Invalidate() {}

func newTestBackend(envInit map[string]string, pathRaw string, wingetInit map[string]string) (*backend.Backend, *backend.MemoryEnvStore, *backend.MemoryPathStore, *fakeWinget) {
	env := backend.NewMemoryEnvStore(envInit)
	ps := backend.NewMemoryPathStore(backend.RawPath{Raw: pathRaw, Kind: "ExpandString"})
	wg := newFakeWinget(wingetInit)
	b := &backend.Backend{
		Env:        env,
		Path:       ps,
		Winget:     wg,
		HTTPClient: http.DefaultClient,
		Now:        func() time.Time { return time.Date(2026, 12, 25, 18, 0, 0, 0, time.UTC) },
	}
	return b, env, ps, wg
}

func makeZipBytes(t *testing.T, files map[string]string) []byte {
	t.Helper()
	var buf bytes.Buffer
	zw := zip.NewWriter(&buf)
	for name, body := range files {
		w, err := zw.Create(name)
		if err != nil {
			t.Fatal(err)
		}
		if _, err := w.Write([]byte(body)); err != nil {
			t.Fatal(err)
		}
	}
	if err := zw.Close(); err != nil {
		t.Fatal(err)
	}
	return buf.Bytes()
}

func configureResource(t *testing.T, r resource.Resource, cfg *provider.ProviderConfig) resource.SchemaResponse {
	t.Helper()
	ctx := context.Background()
	var schemaResp resource.SchemaResponse
	r.Schema(ctx, resource.SchemaRequest{}, &schemaResp)
	if schemaResp.Diagnostics.HasError() {
		t.Fatalf("schema error: %v", schemaResp.Diagnostics)
	}
	if rc, ok := r.(resource.ResourceWithConfigure); ok {
		var cfgResp resource.ConfigureResponse
		rc.Configure(ctx, resource.ConfigureRequest{ProviderData: cfg}, &cfgResp)
		if cfgResp.Diagnostics.HasError() {
			t.Fatalf("configure error: %v", cfgResp.Diagnostics)
		}
	}
	return schemaResp
}

func TestManagedFileThreeWayConflictAndForceBackup(t *testing.T) {
	ctx := context.Background()
	b, _, _, _ := newTestBackend(nil, "", nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewManagedFileResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	tmpDir := t.TempDir()
	dst := filepath.Join(tmpDir, "sub", "app.conf")

	buildVal := func(content string) tftypes.Value {
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"path":                  tftypes.NewValue(tftypes.String, dst),
			"content":               tftypes.NewValue(tftypes.String, content),
			"source":                tftypes.NewValue(tftypes.String, nil),
			"backup_on_force":       tftypes.NewValue(tftypes.Bool, true),
			"remove_empty_parent":   tftypes.NewValue(tftypes.Bool, true),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, false),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"desired_sha256":        tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"last_applied_sha256":   tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"current_sha256":        tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		})
	}

	// 1. Create
	plan := tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("v1\n")}
	var createResp resource.CreateResponse
	createResp.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: plan}, &createResp)
	if createResp.Diagnostics.HasError() {
		t.Fatalf("Create failed: %v", createResp.Diagnostics)
	}
	state := createResp.State
	if got, err := os.ReadFile(dst); err != nil || string(got) != "v1\n" {
		t.Fatalf("expected v1 on disk, got %q err=%v", string(got), err)
	}

	// 2. Manual drift on disk -> ModifyPlan for Update must fail with [DOTFILES_CONFLICT_3WAY]
	if err := os.WriteFile(dst, []byte("manual-gui-edit\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	var mpResp resource.ModifyPlanResponse
	mpResp.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("v2\n")}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{
		State: state,
		Plan:  mpResp.Plan,
	}, &mpResp)
	if !mpResp.Diagnostics.HasError() {
		t.Fatalf("expected 3-way conflict error on update, got none")
	}
	if !strings.Contains(mpResp.Diagnostics[0].Summary(), backend.ConflictMarker) {
		t.Fatalf("expected conflict marker in summary, got %q", mpResp.Diagnostics[0].Summary())
	}

	// 3. Manual drift on disk -> ModifyPlan for Destroy must also fail with [DOTFILES_CONFLICT_3WAY]
	var destroyMPResp resource.ModifyPlanResponse
	destroyMPResp.Plan = tfsdk.Plan{
		Schema: schemaResp.Schema,
		Raw:    tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil),
	}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{
		State: state,
		Plan:  destroyMPResp.Plan,
	}, &destroyMPResp)
	if !destroyMPResp.Diagnostics.HasError() {
		t.Fatalf("expected 3-way conflict error on destroy, got none")
	}
	if !strings.Contains(destroyMPResp.Diagnostics[0].Summary(), backend.ConflictMarker) {
		t.Fatalf("expected conflict marker on destroy, got %q", destroyMPResp.Diagnostics[0].Summary())
	}

	// 4. Enable Force -> ModifyPlan warns (no error) and Update writes v2 after creating backup
	cfg.Force = true
	var forceMPResp resource.ModifyPlanResponse
	forceMPResp.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("v2\n")}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{
		State: state,
		Plan:  forceMPResp.Plan,
	}, &forceMPResp)
	if forceMPResp.Diagnostics.HasError() {
		t.Fatalf("expected force ModifyPlan to succeed with warning, got %v", forceMPResp.Diagnostics)
	}
	var updateResp resource.UpdateResponse
	updateResp.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{Plan: forceMPResp.Plan, State: state}, &updateResp)
	if updateResp.Diagnostics.HasError() {
		t.Fatalf("Force Update failed: %v", updateResp.Diagnostics)
	}
	if got, err := os.ReadFile(dst); err != nil || string(got) != "v2\n" {
		t.Fatalf("expected v2 on disk, got %q err=%v", string(got), err)
	}
	matches, _ := filepath.Glob(dst + ".dotfiles-bak-*")
	if len(matches) != 1 {
		t.Fatalf("expected 1 backup file, got %v", matches)
	}
	if bakBody, _ := os.ReadFile(matches[0]); string(bakBody) != "manual-gui-edit\n" {
		t.Fatalf("backup content mismatch: %q", string(bakBody))
	}

	// 5. Clean Destroy (Actual == Base) removes file cleanly without Force
	cfg.Force = false
	var delResp resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: updateResp.State}, &delResp)
	if delResp.Diagnostics.HasError() {
		t.Fatalf("Delete failed: %v", delResp.Diagnostics)
	}
	if _, err := os.Stat(dst); !os.IsNotExist(err) {
		t.Fatalf("expected file removed on delete, err=%v", err)
	}
}

func TestEnvVarRestoresPreviousOrDeletes(t *testing.T) {
	ctx := context.Background()
	b, envStore, _, _ := newTestBackend(map[string]string{"EXISTING_VAR": "orig"}, "", nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewEnvVarResource()
	schemaResp := configureResource(t, r, cfg)

	buildVal := func(name, val string) tftypes.Value {
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"name":                  tftypes.NewValue(tftypes.String, name),
			"value":                 tftypes.NewValue(tftypes.String, val),
			"scope":                 tftypes.NewValue(tftypes.String, "user"),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, false),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"had_previous":          tftypes.NewValue(tftypes.Bool, tftypes.UnknownValue),
			"previous_value":        tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"last_applied_value":    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"current_value":         tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		})
	}

	// Case 1: EXISTING_VAR had "orig" -> Create sets "new" -> Delete restores "orig"
	var cr1 resource.CreateResponse
	cr1.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("EXISTING_VAR", "new")}}, &cr1)
	if cr1.Diagnostics.HasError() {
		t.Fatalf("Create EXISTING_VAR failed: %v", cr1.Diagnostics)
	}
	if v, ok, _ := envStore.Get(ctx, "EXISTING_VAR"); !ok || v != "new" {
		t.Fatalf("expected EXISTING_VAR=new, got %q ok=%v", v, ok)
	}
	var dr1 resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: cr1.State}, &dr1)
	if dr1.Diagnostics.HasError() {
		t.Fatalf("Delete EXISTING_VAR failed: %v", dr1.Diagnostics)
	}
	if v, ok, _ := envStore.Get(ctx, "EXISTING_VAR"); !ok || v != "orig" {
		t.Fatalf("expected EXISTING_VAR restored to orig, got %q ok=%v", v, ok)
	}

	// Case 2: NEW_VAR had no previous -> Create sets "1" -> Delete removes it completely
	var cr2 resource.CreateResponse
	cr2.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("NEW_VAR", "1")}}, &cr2)
	if cr2.Diagnostics.HasError() {
		t.Fatalf("Create NEW_VAR failed: %v", cr2.Diagnostics)
	}
	var dr2 resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: cr2.State}, &dr2)
	if dr2.Diagnostics.HasError() {
		t.Fatalf("Delete NEW_VAR failed: %v", dr2.Diagnostics)
	}
	if v, ok, _ := envStore.Get(ctx, "NEW_VAR"); ok {
		t.Fatalf("expected NEW_VAR deleted, still exists with %q", v)
	}
}

func TestUserPathInstalledAndAdopted(t *testing.T) {
	ctx := context.Background()
	b, _, pathStore, _ := newTestBackend(nil, `%USERPROFILE%\bin;C:\ExistingTool`, nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewUserPathResource()
	schemaResp := configureResource(t, r, cfg)

	buildVal := func(entry string) tftypes.Value {
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"entry":                 tftypes.NewValue(tftypes.String, entry),
			"position":              tftypes.NewValue(tftypes.String, "append"),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, false),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"present":               tftypes.NewValue(tftypes.Bool, true),
		})
	}

	// Installed entry -> added and cleanly removed on Delete
	var cr1 resource.CreateResponse
	cr1.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(`C:\NewTool`)}}, &cr1)
	if cr1.Diagnostics.HasError() {
		t.Fatalf("Create NewTool failed: %v", cr1.Diagnostics)
	}
	cur, _ := pathStore.Read(ctx)
	if cur.Raw != `%USERPROFILE%\bin;C:\ExistingTool;C:\NewTool` {
		t.Fatalf("unexpected PATH after create: %q", cur.Raw)
	}
	var dr1 resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: cr1.State}, &dr1)
	if dr1.Diagnostics.HasError() {
		t.Fatalf("Delete NewTool failed: %v", dr1.Diagnostics)
	}
	cur, _ = pathStore.Read(ctx)
	if cur.Raw != `%USERPROFILE%\bin;C:\ExistingTool` {
		t.Fatalf("unexpected PATH after delete: %q", cur.Raw)
	}

	// Adopted entry -> preserved on Delete
	var cr2 resource.CreateResponse
	cr2.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(`C:\ExistingTool`)}}, &cr2)
	if cr2.Diagnostics.HasError() {
		t.Fatalf("Create ExistingTool failed: %v", cr2.Diagnostics)
	}
	var dr2 resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: cr2.State}, &dr2)
	if dr2.Diagnostics.HasError() {
		t.Fatalf("Delete ExistingTool failed: %v", dr2.Diagnostics)
	}
	cur, _ = pathStore.Read(ctx)
	if cur.Raw != `%USERPROFILE%\bin;C:\ExistingTool` {
		t.Fatalf("adopted entry must not be removed, got %q", cur.Raw)
	}
}

// slowPathStore injects brief delays in Read/Write so unserialized concurrent
// read-modify-write calls reliably collide and lose updates.
type slowPathStore struct {
	inner *backend.MemoryPathStore
	delay time.Duration
}

func (s *slowPathStore) Read(ctx context.Context) (backend.RawPath, error) {
	v, err := s.inner.Read(ctx)
	time.Sleep(s.delay)
	return v, err
}

func (s *slowPathStore) Write(ctx context.Context, value backend.RawPath) error {
	time.Sleep(s.delay)
	return s.inner.Write(ctx, value)
}

func TestUserPathConcurrentCreateAndDeleteNoLostUpdates(t *testing.T) {
	ctx, cancel := context.WithTimeout(context.Background(), 15*time.Second)
	defer cancel()

	mem := backend.NewMemoryPathStore(backend.RawPath{
		Raw:  `%USERPROFILE%\bin;C:\ExistingTool`,
		Kind: "ExpandString",
	})
	slow := &slowPathStore{inner: mem, delay: 5 * time.Millisecond}
	b := &backend.Backend{Path: slow}
	cfg := &provider.ProviderConfig{Force: false, Backend: b}

	const count = 8
	entries := make([]string, count)
	resources := make([]resource.Resource, count)
	schemas := make([]resource.SchemaResponse, count)
	for i := 0; i < count; i++ {
		entries[i] = fmt.Sprintf(`C:\Tools\Tool%d`, i)
		resources[i] = provider.NewUserPathResource()
		schemas[i] = configureResource(t, resources[i], cfg)
	}

	buildVal := func(sc resource.SchemaResponse, entry string) tftypes.Value {
		return tftypes.NewValue(sc.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"entry":                 tftypes.NewValue(tftypes.String, entry),
			"position":              tftypes.NewValue(tftypes.String, "append"),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, false),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"present":               tftypes.NewValue(tftypes.Bool, true),
		})
	}

	// 1. Concurrent Create across all entries must not lose any entry.
	states := make([]tfsdk.State, count)
	createErrs := make([]error, count)
	var wg sync.WaitGroup
	for i := 0; i < count; i++ {
		wg.Add(1)
		go func(idx int) {
			defer wg.Done()
			var resp resource.CreateResponse
			resp.State = tfsdk.State{Schema: schemas[idx].Schema}
			resources[idx].Create(ctx, resource.CreateRequest{
				Plan: tfsdk.Plan{Schema: schemas[idx].Schema, Raw: buildVal(schemas[idx], entries[idx])},
			}, &resp)
			if resp.Diagnostics.HasError() {
				createErrs[idx] = fmt.Errorf("create[%d] failed: %v", idx, resp.Diagnostics)
				return
			}
			states[idx] = resp.State
		}(i)
	}
	wg.Wait()

	for i, err := range createErrs {
		if err != nil {
			t.Fatalf("concurrent create[%d]: %v", i, err)
		}
	}
	cur, err := mem.Read(ctx)
	if err != nil {
		t.Fatal(err)
	}
	for _, entry := range entries {
		if !backend.PathContains(cur.Raw, entry, os.LookupEnv) {
			t.Fatalf("expected %q present after concurrent create, got PATH=%q", entry, cur.Raw)
		}
	}

	// 2. Concurrent Delete across all entries must remove every created entry
	//    while leaving pre-existing entries intact.
	deleteErrs := make([]error, count)
	for i := 0; i < count; i++ {
		wg.Add(1)
		go func(idx int) {
			defer wg.Done()
			var resp resource.DeleteResponse
			resources[idx].Delete(ctx, resource.DeleteRequest{State: states[idx]}, &resp)
			if resp.Diagnostics.HasError() {
				deleteErrs[idx] = fmt.Errorf("delete[%d] failed: %v", idx, resp.Diagnostics)
			}
		}(i)
	}
	wg.Wait()

	for i, err := range deleteErrs {
		if err != nil {
			t.Fatalf("concurrent delete[%d]: %v", i, err)
		}
	}
	cur, err = mem.Read(ctx)
	if err != nil {
		t.Fatal(err)
	}
	if cur.Raw != `%USERPROFILE%\bin;C:\ExistingTool` {
		t.Fatalf("expected original PATH restored after concurrent delete, got %q", cur.Raw)
	}
}

func TestReleaseBinaryVerifyExtractShimAndDestroy(t *testing.T) {
	ctx := context.Background()
	zipBytes := makeZipBytes(t, map[string]string{
		"demo.exe":  "binary-payload",
		"README.md": "hello",
	})
	zipHash := backend.SHA256Hex(zipBytes)

	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		_, _ = w.Write(zipBytes)
	}))
	defer srv.Close()

	b, _, _, _ := newTestBackend(nil, "", nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewReleaseBinaryResource()
	schemaResp := configureResource(t, r, cfg)

	tmpDir := t.TempDir()
	installDir := filepath.Join(tmpDir, "install", "demo")
	shimDir := filepath.Join(tmpDir, "bin")

	buildVal := func(hash string) tftypes.Value {
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"name":                  tftypes.NewValue(tftypes.String, "demo"),
			"version":               tftypes.NewValue(tftypes.String, "1.0.0"),
			"url":                   tftypes.NewValue(tftypes.String, srv.URL+"/demo.zip"),
			"sha256":                tftypes.NewValue(tftypes.String, hash),
			"install_dir":           tftypes.NewValue(tftypes.String, installDir),
			"shared_dir":            tftypes.NewValue(tftypes.Bool, false),
			"archive_format":        tftypes.NewValue(tftypes.String, "zip"),
			"strip_prefix":          tftypes.NewValue(tftypes.String, ""),
			"symlink_policy":        tftypes.NewValue(tftypes.String, "reject"),
			"expected_files":        tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, []tftypes.Value{tftypes.NewValue(tftypes.String, "demo.exe")}),
			"shim_dir":              tftypes.NewValue(tftypes.String, shimDir),
			"shim_name":             tftypes.NewValue(tftypes.String, "demo.exe"),
			"shim_target":           tftypes.NewValue(tftypes.String, "demo.exe"),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, false),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"installed_sha256":      tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"deployed_files":        tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, tftypes.UnknownValue),
		})
	}

	// Bad SHA-256 rejected
	var badResp resource.CreateResponse
	badResp.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(strings.Repeat("0", 64))}}, &badResp)
	if !badResp.Diagnostics.HasError() {
		t.Fatal("expected SHA-256 mismatch error")
	}
	if _, err := os.Stat(installDir); !os.IsNotExist(err) {
		t.Fatalf("installDir must not exist on hash mismatch")
	}

	// Good SHA-256 installs + creates shim
	var okResp resource.CreateResponse
	okResp.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(zipHash)}}, &okResp)
	if okResp.Diagnostics.HasError() {
		t.Fatalf("Create failed: %v", okResp.Diagnostics)
	}
	if _, err := os.Stat(filepath.Join(installDir, "demo.exe")); err != nil {
		t.Fatalf("expected demo.exe extracted: %v", err)
	}
	if _, err := os.Stat(filepath.Join(shimDir, "demo.exe")); err != nil {
		t.Fatalf("expected shim created: %v", err)
	}

	// Delete removes both install_dir and shim
	var delResp resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: okResp.State}, &delResp)
	if delResp.Diagnostics.HasError() {
		t.Fatalf("Delete failed: %v", delResp.Diagnostics)
	}
	if _, err := os.Stat(installDir); !os.IsNotExist(err) {
		t.Fatalf("expected installDir removed on delete")
	}
	if _, err := os.Stat(filepath.Join(shimDir, "demo.exe")); !os.IsNotExist(err) {
		t.Fatalf("expected shim removed on delete")
	}
}

func TestWingetPackageOriginProtectionAndUninstall(t *testing.T) {
	ctx := context.Background()
	b, _, _, wg := newTestBackend(nil, "", map[string]string{
		"Existing.App": "2.0.0",
	})
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewWingetPackageResource()
	schemaResp := configureResource(t, r, cfg)

	buildVal := func(pkgID, ver string, forceAdopted bool) tftypes.Value {
		var verVal tftypes.Value
		if ver == "" {
			verVal = tftypes.NewValue(tftypes.String, nil)
		} else {
			verVal = tftypes.NewValue(tftypes.String, ver)
		}
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"package_id":            tftypes.NewValue(tftypes.String, pkgID),
			"version":               verVal,
			"version_policy":        tftypes.NewValue(tftypes.String, "exact"),
			"version_command":       tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, nil),
			"source":                tftypes.NewValue(tftypes.String, "winget"),
			"scope":                 tftypes.NewValue(tftypes.String, "user"),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, forceAdopted),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"installed_version":     tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		})
	}

	// 1. Pre-existing package -> adopted -> Delete does NOT call winget uninstall
	var crAdopted resource.CreateResponse
	crAdopted.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Existing.App", "", false)}}, &crAdopted)
	if crAdopted.Diagnostics.HasError() {
		t.Fatalf("Create adopted failed: %v", crAdopted.Diagnostics)
	}
	var drAdopted resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: crAdopted.State}, &drAdopted)
	if drAdopted.Diagnostics.HasError() {
		t.Fatalf("Delete adopted failed: %v", drAdopted.Diagnostics)
	}
	if len(wg.removeCalls) != 0 {
		t.Fatalf("adopted package must not be uninstalled, got calls=%v", wg.removeCalls)
	}

	// 2. Fresh package -> installed -> Delete DOES call winget uninstall
	var crInstalled resource.CreateResponse
	crInstalled.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Fresh.Tool", "1.2.3", false)}}, &crInstalled)
	if crInstalled.Diagnostics.HasError() {
		t.Fatalf("Create installed failed: %v", crInstalled.Diagnostics)
	}
	var drInstalled resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: crInstalled.State}, &drInstalled)
	if drInstalled.Diagnostics.HasError() {
		t.Fatalf("Delete installed failed: %v", drInstalled.Diagnostics)
	}
	if len(wg.removeCalls) != 1 || wg.removeCalls[0] != "Fresh.Tool" {
		t.Fatalf("expected Fresh.Tool uninstalled, got calls=%v", wg.removeCalls)
	}
}

// TestAccManagedFileConflictAndDestroy runs end-to-end via terraform-plugin-testing when TF_ACC=1.
func TestAccManagedFileConflictAndDestroy(t *testing.T) {
	b, _, _, _ := newTestBackend(nil, "", nil)
	tmpDir := t.TempDir()
	dst := filepath.ToSlash(filepath.Join(tmpDir, "acc.txt"))

	factories := map[string]func() (tfprotov6.ProviderServer, error){
		"windotfiles": providerserver.NewProtocol6WithError(provider.NewWithBackend("test", b)()),
	}

	accresource.Test(t, accresource.TestCase{
		ProtoV6ProviderFactories: factories,
		Steps: []accresource.TestStep{
			{
				Config: fmt.Sprintf(`
resource "windotfiles_managed_file" "demo" {
  path    = %q
  content = "initial\n"
}
`, dst),
				Check: accresource.ComposeAggregateTestCheckFunc(
					accresource.TestCheckResourceAttr("windotfiles_managed_file.demo", "origin", "installed"),
				),
			},
			{
				PreConfig: func() {
					if err := os.WriteFile(filepath.FromSlash(dst), []byte("manual-drift\n"), 0o644); err != nil {
						t.Fatal(err)
					}
				},
				Config: fmt.Sprintf(`
resource "windotfiles_managed_file" "demo" {
  path    = %q
  content = "updated\n"
}
`, dst),
				ExpectError: regexp.MustCompile(`DOTFILES_CONFLICT_3WAY`),
			},
			{
				Config: fmt.Sprintf(`
provider "windotfiles" {
  force = true
}
resource "windotfiles_managed_file" "demo" {
  path    = %q
  content = "updated\n"
}
`, dst),
				Check: accresource.ComposeAggregateTestCheckFunc(
					accresource.TestCheckResourceAttr("windotfiles_managed_file.demo", "origin", "installed"),
				),
			},
		},
	})
}
