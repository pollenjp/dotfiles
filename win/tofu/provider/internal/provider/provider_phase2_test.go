package provider_test

import (
	"context"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"regexp"
	"runtime"
	"strings"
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

func newPhase2TestBackend(
	regInit map[string]backend.RegistryValue,
	msiInit []backend.MsiProduct,
	taskInit []backend.ScheduledTaskSpec,
) (*backend.Backend, *backend.MemoryRegistryStore, *backend.MemoryMsiClient, *backend.MemoryTaskSchedulerClient) {
	reg := backend.NewMemoryRegistryStore(regInit)
	msi := backend.NewMemoryMsiClient(msiInit)
	tasks := backend.NewMemoryTaskSchedulerClient(taskInit)
	b := &backend.Backend{
		Env:            backend.NewMemoryEnvStore(nil),
		Path:           backend.NewMemoryPathStore(backend.RawPath{Kind: "ExpandString"}),
		Winget:         newFakeWinget(nil),
		Registry:       reg,
		Msi:            msi,
		TaskScheduler:  tasks,
		CurrentUserSID: func() (string, error) { return "S-1-5-21-1000-2000-3000-1001", nil },
		HTTPClient:     http.DefaultClient,
		Now:            func() time.Time { return time.Date(2026, 12, 25, 19, 0, 0, 0, time.UTC) },
	}
	return b, reg, msi, tasks
}

func TestProviderRegistersAllResources(t *testing.T) {
	p := provider.New("test")()
	resources := p.Resources(context.Background())
	got := make(map[string]bool, len(resources))
	for _, fn := range resources {
		r := fn()
		var meta resource.MetadataResponse
		r.Metadata(context.Background(), resource.MetadataRequest{ProviderTypeName: "windotfiles"}, &meta)
		got[meta.TypeName] = true
	}
	want := []string{
		"windotfiles_release_binary",
		"windotfiles_managed_file",
		"windotfiles_env_var",
		"windotfiles_user_path",
		"windotfiles_winget_package",
		"windotfiles_registry_value",
		"windotfiles_msi_package",
		"windotfiles_scheduled_task",
		"windotfiles_skill_deploy",
		"windotfiles_json_merge",
		"windotfiles_vscode_extensions",
	}
	for _, name := range want {
		if !got[name] {
			t.Fatalf("expected resource %q registered, got map=%v", name, got)
		}
	}
	if len(got) != len(want) {
		t.Fatalf("unexpected resource count: got %d, want %d", len(got), len(want))
	}
}

func TestRegistryValueLifecycleConflictRestoreAndAdopted(t *testing.T) {
	ctx := context.Background()
	b, regStore, _, _ := newPhase2TestBackend(map[string]backend.RegistryValue{
		`Software\Demo\Existing`: {Type: backend.RegTypeSZ, Value: "orig-str"},
		`Software\Demo\Adopted`:  {Type: backend.RegTypeDWord, Value: "1"},
	}, nil, nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewRegistryValueResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	buildVal := func(keyPath, name, valType, val string, forceAdopted bool) tftypes.Value {
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"key_path":              tftypes.NewValue(tftypes.String, keyPath),
			"value_name":            tftypes.NewValue(tftypes.String, name),
			"value_type":            tftypes.NewValue(tftypes.String, valType),
			"value":                 tftypes.NewValue(tftypes.String, val),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, forceAdopted),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"had_previous":          tftypes.NewValue(tftypes.Bool, tftypes.UnknownValue),
			"previous_type":         tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"previous_value":        tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"last_applied_type":     tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"last_applied_value":    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"current_type":          tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"current_value":         tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		})
	}

	// 1. Existing value overwritten -> previous saved -> 3-way conflict blocks update/destroy -> force allows -> Delete restores previous type+value
	var cr1 resource.CreateResponse
	cr1.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(`Software\Demo`, "Existing", backend.RegTypeDWord, "42", false)},
	}, &cr1)
	if cr1.Diagnostics.HasError() {
		t.Fatalf("Create Existing failed: %v", cr1.Diagnostics)
	}
	if cur, ok, _ := regStore.Get(ctx, `Software\Demo`, "Existing"); !ok || cur.Type != backend.RegTypeDWord || cur.Value != "42" {
		t.Fatalf("expected REG_DWORD=42, got %+v ok=%v", cur, ok)
	}

	// Simulate manual drift on the registry value
	if err := regStore.Set(ctx, `Software\Demo`, "Existing", backend.RegistryValue{Type: backend.RegTypeDWord, Value: "99"}); err != nil {
		t.Fatal(err)
	}
	var updMP resource.ModifyPlanResponse
	updMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(`Software\Demo`, "Existing", backend.RegTypeDWord, "100", false)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: cr1.State, Plan: updMP.Plan}, &updMP)
	if !updMP.Diagnostics.HasError() || !strings.Contains(updMP.Diagnostics[0].Summary(), backend.ConflictMarker) {
		t.Fatalf("expected 3-way conflict error on registry update, got %v", updMP.Diagnostics)
	}

	var delMP resource.ModifyPlanResponse
	delMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: cr1.State, Plan: delMP.Plan}, &delMP)
	if !delMP.Diagnostics.HasError() || !strings.Contains(delMP.Diagnostics[0].Summary(), backend.ConflictMarker) {
		t.Fatalf("expected 3-way conflict error on registry destroy, got %v", delMP.Diagnostics)
	}

	// Enable Force -> Update succeeds, then clean Delete restores REG_SZ:"orig-str"
	cfg.Force = true
	var forceMP resource.ModifyPlanResponse
	forceMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(`Software\Demo`, "Existing", backend.RegTypeQWord, "1000", false)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: cr1.State, Plan: forceMP.Plan}, &forceMP)
	if forceMP.Diagnostics.HasError() {
		t.Fatalf("force ModifyPlan failed: %v", forceMP.Diagnostics)
	}
	var updResp resource.UpdateResponse
	updResp.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{Plan: forceMP.Plan, State: cr1.State}, &updResp)
	if updResp.Diagnostics.HasError() {
		t.Fatalf("force Update failed: %v", updResp.Diagnostics)
	}

	cfg.Force = false
	var dr1 resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: updResp.State}, &dr1)
	if dr1.Diagnostics.HasError() {
		t.Fatalf("Delete Existing failed: %v", dr1.Diagnostics)
	}
	if cur, ok, _ := regStore.Get(ctx, `Software\Demo`, "Existing"); !ok || cur.Type != backend.RegTypeSZ || cur.Value != "orig-str" {
		t.Fatalf("expected original REG_SZ:orig-str restored, got %+v ok=%v", cur, ok)
	}

	// 2. Adopted value (matches existing type+value) -> protected on Delete
	var cr2 resource.CreateResponse
	cr2.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(`Software\Demo`, "Adopted", backend.RegTypeDWord, "1", false)},
	}, &cr2)
	if cr2.Diagnostics.HasError() {
		t.Fatalf("Create Adopted failed: %v", cr2.Diagnostics)
	}
	var dr2 resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: cr2.State}, &dr2)
	if dr2.Diagnostics.HasError() {
		t.Fatalf("Delete Adopted failed: %v", dr2.Diagnostics)
	}
	if cur, ok, _ := regStore.Get(ctx, `Software\Demo`, "Adopted"); !ok || cur.Value != "1" {
		t.Fatalf("adopted registry value must remain intact, got %+v ok=%v", cur, ok)
	}

	// 3. Fresh value -> Delete removes it completely
	var cr3 resource.CreateResponse
	cr3.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(`Software\Demo`, "Fresh", backend.RegTypeExpandSZ, `%LOCALAPPDATA%\bin`, false)},
	}, &cr3)
	if cr3.Diagnostics.HasError() {
		t.Fatalf("Create Fresh failed: %v", cr3.Diagnostics)
	}
	var dr3 resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: cr3.State}, &dr3)
	if dr3.Diagnostics.HasError() {
		t.Fatalf("Delete Fresh failed: %v", dr3.Diagnostics)
	}
	if _, ok, _ := regStore.Get(ctx, `Software\Demo`, "Fresh"); ok {
		t.Fatal("expected Fresh registry value removed on delete")
	}
}

func TestMsiPackageLifecycleAdoptedHashMismatchAndReinstall(t *testing.T) {
	ctx := context.Background()
	msiV1 := []byte("fake-msi-payload-v1")
	msiV2 := []byte("fake-msi-payload-v2")
	hashV1 := backend.SHA256Hex(msiV1)
	hashV2 := backend.SHA256Hex(msiV2)

	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/app-v1.msi":
			_, _ = w.Write(msiV1)
		case "/app-v2.msi":
			_, _ = w.Write(msiV2)
		default:
			http.NotFound(w, r)
		}
	}))
	defer srv.Close()

	preinstalled := backend.MsiProduct{
		ProductCode: "{AAAAAAAA-AAAA-AAAA-AAAA-AAAAAAAAAAAA}",
		DisplayName: "Legacy Suite 1.0",
		Version:     "1.0.0",
	}
	b, _, msiClient, _ := newPhase2TestBackend(nil, []backend.MsiProduct{preinstalled}, nil)
	currentInstallVer := "1.0.0"
	currentInstallCode := "{BBBBBBBB-BBBB-BBBB-BBBB-BBBBBBBBBBBB}"
	msiClient.OnInstall = func(_ string, _ []string) (backend.MsiProduct, error) {
		return backend.MsiProduct{
			ProductCode: currentInstallCode,
			DisplayName: "Demo App " + currentInstallVer,
			Version:     currentInstallVer,
		}, nil
	}

	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewMsiPackageResource()
	schemaResp := configureResource(t, r, cfg)

	buildVal := func(name, ver, dlURL, sha, code, prefix string, extraArgs []string, forceAdopted bool) tftypes.Value {
		var codeVal, prefixVal tftypes.Value
		if code == "" {
			codeVal = tftypes.NewValue(tftypes.String, nil)
		} else {
			codeVal = tftypes.NewValue(tftypes.String, code)
		}
		if prefix == "" {
			prefixVal = tftypes.NewValue(tftypes.String, nil)
		} else {
			prefixVal = tftypes.NewValue(tftypes.String, prefix)
		}
		argVals := make([]tftypes.Value, 0, len(extraArgs))
		for _, a := range extraArgs {
			argVals = append(argVals, tftypes.NewValue(tftypes.String, a))
		}
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                     tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"name":                   tftypes.NewValue(tftypes.String, name),
			"version":                tftypes.NewValue(tftypes.String, ver),
			"url":                    tftypes.NewValue(tftypes.String, dlURL),
			"sha256":                 tftypes.NewValue(tftypes.String, sha),
			"product_code":           codeVal,
			"display_name_prefix":    prefixVal,
			"install_args":           tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, argVals),
			"force_destroy_adopted":  tftypes.NewValue(tftypes.Bool, forceAdopted),
			"origin":                 tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"installed_product_code": tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"installed_version":      tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"installed_display_name": tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		})
	}

	// 1. Pre-existing package -> adopted -> no install call, protected on Delete
	var crAdopted resource.CreateResponse
	crAdopted.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("legacy", "1.0.0", srv.URL+"/app-v1.msi", hashV1, "", "Legacy Suite", nil, false)},
	}, &crAdopted)
	if crAdopted.Diagnostics.HasError() {
		t.Fatalf("Create adopted MSI failed: %v", crAdopted.Diagnostics)
	}
	if len(msiClient.InstallCalls) != 0 {
		t.Fatalf("adopted MSI must not invoke Install, got %v", msiClient.InstallCalls)
	}
	var drAdopted resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: crAdopted.State}, &drAdopted)
	if drAdopted.Diagnostics.HasError() {
		t.Fatalf("Delete adopted MSI failed: %v", drAdopted.Diagnostics)
	}
	if len(msiClient.UninstallCalls) != 0 {
		t.Fatalf("adopted MSI must not invoke Uninstall, got %v", msiClient.UninstallCalls)
	}

	// 2. SHA-256 mismatch rejected before msiexec runs
	var badResp resource.CreateResponse
	badResp.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("demo", "1.0.0", srv.URL+"/app-v1.msi", strings.Repeat("a", 64), "", "Demo App", nil, false)},
	}, &badResp)
	if !badResp.Diagnostics.HasError() {
		t.Fatal("expected SHA-256 mismatch error")
	}
	if len(msiClient.InstallCalls) != 0 {
		t.Fatalf("SHA-256 mismatch must not invoke Install, got %v", msiClient.InstallCalls)
	}

	// 3. Valid install -> Read -> Update to v2 -> Out-of-band removal detected by Read -> Delete calls Uninstall
	var crInstalled resource.CreateResponse
	crInstalled.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("demo", "1.0.0", srv.URL+"/app-v1.msi", hashV1, "", "Demo App", []string{"ALLUSERS=0"}, false)},
	}, &crInstalled)
	if crInstalled.Diagnostics.HasError() {
		t.Fatalf("Create installed MSI failed: %v", crInstalled.Diagnostics)
	}
	if len(msiClient.InstallCalls) != 1 || msiClient.InstallCalls[0][1] != "ALLUSERS=0" {
		t.Fatalf("unexpected InstallCalls: %v", msiClient.InstallCalls)
	}

	// Update to v2
	currentInstallVer = "2.0.0"
	currentInstallCode = "{CCCCCCCC-CCCC-CCCC-CCCC-CCCCCCCCCCCC}"
	var updResp resource.UpdateResponse
	updResp.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{
		Plan:  tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("demo", "2.0.0", srv.URL+"/app-v2.msi", hashV2, "", "Demo App", []string{"ALLUSERS=0"}, false)},
		State: crInstalled.State,
	}, &updResp)
	if updResp.Diagnostics.HasError() {
		t.Fatalf("Update MSI failed: %v", updResp.Diagnostics)
	}

	// Delete uninstalls new product code
	var drInstalled resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: updResp.State}, &drInstalled)
	if drInstalled.Diagnostics.HasError() {
		t.Fatalf("Delete installed MSI failed: %v", drInstalled.Diagnostics)
	}
	if len(msiClient.UninstallCalls) != 1 || msiClient.UninstallCalls[0] != "{CCCCCCCC-CCCC-CCCC-CCCC-CCCCCCCCCCCC}" {
		t.Fatalf("expected uninstall of v2 code, got %v", msiClient.UninstallCalls)
	}

	// Simulate out-of-band removal of v1 entry too, then Read triggers state removal for reinstall
	msiClient.RemoveDirect("{BBBBBBBB-BBBB-BBBB-BBBB-BBBBBBBBBBBB}")
	var readResp resource.ReadResponse
	readResp.State = updResp.State
	r.Read(ctx, resource.ReadRequest{State: updResp.State}, &readResp)
	if readResp.Diagnostics.HasError() {
		t.Fatalf("Read failed: %v", readResp.Diagnostics)
	}
	if !readResp.State.Raw.IsNull() {
		t.Fatal("expected Read to remove absent MSI package from state for reinstallation")
	}

	// 4. file:// URL install and force_destroy_adopted uninstall
	localMSI := filepath.Join(t.TempDir(), "local.msi")
	if err := os.WriteFile(localMSI, msiV1, 0o600); err != nil {
		t.Fatal(err)
	}
	fileURL := "file:///" + strings.TrimPrefix(filepath.ToSlash(localMSI), "/")
	currentInstallVer = "1.0.0"
	currentInstallCode = "{EEEEEEEE-EEEE-EEEE-EEEE-EEEEEEEEEEEE}"
	var crFile resource.CreateResponse
	crFile.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("local-pkg", "1.0.0", fileURL, hashV1, currentInstallCode, "", nil, false)},
	}, &crFile)
	if crFile.Diagnostics.HasError() {
		t.Fatalf("Create file:// MSI failed: %v", crFile.Diagnostics)
	}

	var crAdoptedForce resource.CreateResponse
	crAdoptedForce.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("legacy-force", "1.0.0", fileURL, hashV1, "", "Legacy Suite", nil, true)},
	}, &crAdoptedForce)
	if crAdoptedForce.Diagnostics.HasError() {
		t.Fatalf("Create adopted force MSI failed: %v", crAdoptedForce.Diagnostics)
	}
	var drAdoptedForce resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: crAdoptedForce.State}, &drAdoptedForce)
	if drAdoptedForce.Diagnostics.HasError() {
		t.Fatalf("Delete adopted force MSI failed: %v", drAdoptedForce.Diagnostics)
	}
	if len(msiClient.UninstallCalls) != 2 || msiClient.UninstallCalls[1] != "{AAAAAAAA-AAAA-AAAA-AAAA-AAAAAAAAAAAA}" {
		t.Fatalf("expected force_destroy_adopted to uninstall legacy code, got %v", msiClient.UninstallCalls)
	}
}

func TestScheduledTaskLifecycleConflictAndAdopted(t *testing.T) {
	ctx := context.Background()
	adoptedTask := backend.ScheduledTaskSpec{
		TaskName:        "ExistingTask",
		TaskPath:        `\dotfiles\`,
		Execute:         `C:\Tools\agent.exe`,
		Arguments:       "--daemon",
		TriggerType:     backend.TriggerLogon,
		IntervalMinutes: 0,
		Enabled:         true,
	}
	b, _, _, taskClient := newPhase2TestBackend(nil, nil, []backend.ScheduledTaskSpec{adoptedTask})
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewScheduledTaskResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	buildVal := func(spec backend.ScheduledTaskSpec, forceAdopted bool) tftypes.Value {
		multipleInstances := spec.MultipleInstances
		if multipleInstances == "" {
			multipleInstances = backend.DefaultMultipleInstances
		}
		execTimeLimit := spec.ExecutionTimeLimit
		if execTimeLimit == "" {
			execTimeLimit = backend.DefaultExecutionTimeLimit
		}
		priority := spec.Priority
		if priority == 0 {
			priority = backend.DefaultTaskPriority
		}
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                              tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"task_name":                       tftypes.NewValue(tftypes.String, spec.TaskName),
			"append_user_sid":                 tftypes.NewValue(tftypes.Bool, false),
			"resolved_task_name":              tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"task_path":                       tftypes.NewValue(tftypes.String, spec.TaskPath),
			"execute":                         tftypes.NewValue(tftypes.String, spec.Execute),
			"arguments":                       tftypes.NewValue(tftypes.String, spec.Arguments),
			"working_dir":                     tftypes.NewValue(tftypes.String, spec.WorkingDir),
			"trigger_type":                    tftypes.NewValue(tftypes.String, spec.TriggerType),
			"daily_time":                      tftypes.NewValue(tftypes.String, spec.DailyTime),
			"interval_minutes":                tftypes.NewValue(tftypes.Number, spec.IntervalMinutes),
			"multiple_instances":              tftypes.NewValue(tftypes.String, multipleInstances),
			"execution_time_limit":            tftypes.NewValue(tftypes.String, execTimeLimit),
			"hidden":                          tftypes.NewValue(tftypes.Bool, spec.Hidden),
			"priority":                        tftypes.NewValue(tftypes.Number, priority),
			"allow_start_if_on_batteries":     tftypes.NewValue(tftypes.Bool, !spec.DisallowStartOnBatteries),
			"dont_stop_if_going_on_batteries": tftypes.NewValue(tftypes.Bool, !spec.StopIfGoingOnBatteries),
			"description":                     tftypes.NewValue(tftypes.String, spec.Description),
			"enabled":                         tftypes.NewValue(tftypes.Bool, spec.Enabled),
			"force_destroy_adopted":           tftypes.NewValue(tftypes.Bool, forceAdopted),
			"origin":                          tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"last_applied_spec_sha256":        tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"current_spec_sha256":             tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		})
	}

	// 1. Adopted task -> matches existing -> no upsert, protected on Delete
	var crAdopted resource.CreateResponse
	crAdopted.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(adoptedTask, false)}}, &crAdopted)
	if crAdopted.Diagnostics.HasError() {
		t.Fatalf("Create adopted task failed: %v", crAdopted.Diagnostics)
	}
	if len(taskClient.UpsertCalls) != 0 {
		t.Fatalf("adopted task must not call Upsert, got %d", len(taskClient.UpsertCalls))
	}
	var drAdopted resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: crAdopted.State}, &drAdopted)
	if drAdopted.Diagnostics.HasError() {
		t.Fatalf("Delete adopted task failed: %v", drAdopted.Diagnostics)
	}
	if len(taskClient.DeleteCalls) != 0 {
		t.Fatalf("adopted task must not be deleted, got %v", taskClient.DeleteCalls)
	}

	// 2. Fresh interval task -> manual GUI drift -> ModifyPlan blocks Update & Destroy -> Force allows -> Clean Delete removes
	specV1 := backend.ScheduledTaskSpec{
		TaskName:        "BackupSync",
		TaskPath:        `\dotfiles\`,
		Execute:         `C:\Tools\sync.exe`,
		Arguments:       "--run",
		TriggerType:     backend.TriggerInterval,
		IntervalMinutes: 30,
		Description:     "Periodic sync",
		Enabled:         true,
	}
	var crInstalled resource.CreateResponse
	crInstalled.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(specV1, false)}}, &crInstalled)
	if crInstalled.Diagnostics.HasError() {
		t.Fatalf("Create installed task failed: %v", crInstalled.Diagnostics)
	}

	// Simulate manual drift in Task Scheduler GUI
	drifted := specV1
	drifted.IntervalMinutes = 5
	taskClient.SetDirect(drifted)

	specV2 := specV1
	specV2.IntervalMinutes = 60
	var updMP resource.ModifyPlanResponse
	updMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(specV2, false)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: crInstalled.State, Plan: updMP.Plan}, &updMP)
	if !updMP.Diagnostics.HasError() || !strings.Contains(updMP.Diagnostics[0].Summary(), backend.ConflictMarker) {
		t.Fatalf("expected 3-way conflict on scheduled_task update, got %v", updMP.Diagnostics)
	}

	var delMP resource.ModifyPlanResponse
	delMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: crInstalled.State, Plan: delMP.Plan}, &delMP)
	if !delMP.Diagnostics.HasError() || !strings.Contains(delMP.Diagnostics[0].Summary(), backend.ConflictMarker) {
		t.Fatalf("expected 3-way conflict on scheduled_task destroy, got %v", delMP.Diagnostics)
	}

	// Force Update succeeds
	cfg.Force = true
	var forceMP resource.ModifyPlanResponse
	forceMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(specV2, false)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: crInstalled.State, Plan: forceMP.Plan}, &forceMP)
	if forceMP.Diagnostics.HasError() {
		t.Fatalf("force ModifyPlan failed: %v", forceMP.Diagnostics)
	}
	var updResp resource.UpdateResponse
	updResp.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{Plan: forceMP.Plan, State: crInstalled.State}, &updResp)
	if updResp.Diagnostics.HasError() {
		t.Fatalf("force Update failed: %v", updResp.Diagnostics)
	}

	// Clean Delete removes task
	cfg.Force = false
	var drInstalled resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: updResp.State}, &drInstalled)
	if drInstalled.Diagnostics.HasError() {
		t.Fatalf("Delete installed task failed: %v", drInstalled.Diagnostics)
	}
	if _, exists, _ := taskClient.Get(ctx, `\dotfiles\`, "BackupSync"); exists {
		t.Fatal("expected BackupSync deleted")
	}
}

func TestSkillDeployFullLifecycleUntrackedProtectionConflictAndSymlinkGuard(t *testing.T) {
	ctx := context.Background()
	b, _, _, _ := newPhase2TestBackend(nil, nil, nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewSkillDeployResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	tmp := t.TempDir()
	srcDir := filepath.Join(tmp, "src")
	destDir := filepath.Join(tmp, "dest")
	writeFile := func(root, rel, body string) {
		t.Helper()
		full := filepath.Join(root, filepath.FromSlash(rel))
		if err := os.MkdirAll(filepath.Dir(full), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(full, []byte(body), 0o644); err != nil {
			t.Fatal(err)
		}
	}

	writeFile(srcDir, "SKILL.md", "# Demo Skill v1\n")
	writeFile(srcDir, "references/guide.md", "guide v1\n")
	writeFile(srcDir, "ignore.tmp", "excluded\n")
	// Pre-existing untracked file in destDir must never be touched
	writeFile(destDir, "user-local-note.md", "do-not-touch\n")

	buildVal := func(excludes []string) tftypes.Value {
		exVals := make([]tftypes.Value, 0, len(excludes))
		for _, e := range excludes {
			exVals = append(exVals, tftypes.NewValue(tftypes.String, e))
		}
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"source_dir":            tftypes.NewValue(tftypes.String, srcDir),
			"dest_dir":              tftypes.NewValue(tftypes.String, destDir),
			"exclude_patterns":      tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, exVals),
			"backup_on_force":       tftypes.NewValue(tftypes.Bool, true),
			"remove_empty_dirs":     tftypes.NewValue(tftypes.Bool, true),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, false),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"managed_files":         tftypes.NewValue(tftypes.Map{ElementType: tftypes.String}, tftypes.UnknownValue),
			"current_files":         tftypes.NewValue(tftypes.Map{ElementType: tftypes.String}, tftypes.UnknownValue),
		})
	}

	// 1. Create deploys managed files while honoring exclude_patterns and leaving untracked files alone
	var cr resource.CreateResponse
	cr.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal([]string{"*.tmp"})}}, &cr)
	if cr.Diagnostics.HasError() {
		t.Fatalf("Create skill_deploy failed: %v", cr.Diagnostics)
	}
	if _, err := os.Stat(filepath.Join(destDir, "SKILL.md")); err != nil {
		t.Fatalf("expected SKILL.md deployed: %v", err)
	}
	if _, err := os.Stat(filepath.Join(destDir, "ignore.tmp")); !os.IsNotExist(err) {
		t.Fatalf("expected ignore.tmp excluded")
	}

	// 2. Source mutation: add new file, modify SKILL.md, delete references/guide.md
	writeFile(srcDir, "SKILL.md", "# Demo Skill v2\n")
	writeFile(srcDir, "scripts/helper.txt", "helper\n")
	if err := os.Remove(filepath.Join(srcDir, "references", "guide.md")); err != nil {
		t.Fatal(err)
	}
	var upd1 resource.UpdateResponse
	upd1.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{
		Plan:  tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal([]string{"*.tmp"})},
		State: cr.State,
	}, &upd1)
	if upd1.Diagnostics.HasError() {
		t.Fatalf("Update1 failed: %v", upd1.Diagnostics)
	}
	if _, err := os.Stat(filepath.Join(destDir, "references", "guide.md")); !os.IsNotExist(err) {
		t.Fatal("expected obsolete managed file removed")
	}
	if _, err := os.Stat(filepath.Join(destDir, "references")); !os.IsNotExist(err) {
		t.Fatal("expected empty subdirectory 'references' pruned")
	}
	if got, err := os.ReadFile(filepath.Join(destDir, "user-local-note.md")); err != nil || string(got) != "do-not-touch\n" {
		t.Fatalf("untracked file must remain intact, got %q err=%v", string(got), err)
	}

	// 3. Manual edit on deployed SKILL.md -> ModifyPlan blocks Update and Destroy with [DOTFILES_CONFLICT_3WAY]
	writeFile(destDir, "SKILL.md", "manual local edit\n")
	writeFile(srcDir, "SKILL.md", "# Demo Skill v3\n")

	var conflictMP resource.ModifyPlanResponse
	conflictMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal([]string{"*.tmp"})}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: upd1.State, Plan: conflictMP.Plan}, &conflictMP)
	if !conflictMP.Diagnostics.HasError() || !strings.Contains(conflictMP.Diagnostics[0].Summary(), backend.ConflictMarker) {
		t.Fatalf("expected 3-way conflict error on skill_deploy update, got %v", conflictMP.Diagnostics)
	}

	var delConflictMP resource.ModifyPlanResponse
	delConflictMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: upd1.State, Plan: delConflictMP.Plan}, &delConflictMP)
	if !delConflictMP.Diagnostics.HasError() || !strings.Contains(delConflictMP.Diagnostics[0].Summary(), backend.ConflictMarker) {
		t.Fatalf("expected 3-way conflict error on skill_deploy destroy, got %v", delConflictMP.Diagnostics)
	}

	// 4. Force Update creates .dotfiles-bak-<timestamp> and writes v3
	cfg.Force = true
	var upd2 resource.UpdateResponse
	upd2.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{
		Plan:  tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal([]string{"*.tmp"})},
		State: upd1.State,
	}, &upd2)
	if upd2.Diagnostics.HasError() {
		t.Fatalf("Force Update2 failed: %v", upd2.Diagnostics)
	}
	baks, _ := filepath.Glob(filepath.Join(destDir, "SKILL.md.dotfiles-bak-*"))
	if len(baks) != 1 {
		t.Fatalf("expected 1 backup file for SKILL.md, got %v", baks)
	}
	if bakContent, _ := os.ReadFile(baks[0]); string(bakContent) != "manual local edit\n" {
		t.Fatalf("unexpected backup content: %q", string(bakContent))
	}

	// 5. Clean Destroy removes managed files & empty subdirs, preserving untracked file and backup
	cfg.Force = false
	var delResp resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: upd2.State}, &delResp)
	if delResp.Diagnostics.HasError() {
		t.Fatalf("Delete skill_deploy failed: %v", delResp.Diagnostics)
	}
	if _, err := os.Stat(filepath.Join(destDir, "SKILL.md")); !os.IsNotExist(err) {
		t.Fatal("expected SKILL.md removed on delete")
	}
	if _, err := os.Stat(filepath.Join(destDir, "scripts")); !os.IsNotExist(err) {
		t.Fatal("expected empty scripts subdir removed on delete")
	}
	if _, err := os.Stat(filepath.Join(destDir, "user-local-note.md")); err != nil {
		t.Fatalf("untracked user file must survive destroy: %v", err)
	}

	// 6. Adopted skill_deploy (all desired files already match on disk) -> protected on Delete
	adoptSrc := filepath.Join(tmp, "adopt-src")
	adoptDest := filepath.Join(tmp, "adopt-dest")
	writeFile(adoptSrc, "SKILL.md", "# Adopted Skill\n")
	writeFile(adoptDest, "SKILL.md", "# Adopted Skill\n")
	adoptVal := tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
		"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		"source_dir":            tftypes.NewValue(tftypes.String, adoptSrc),
		"dest_dir":              tftypes.NewValue(tftypes.String, adoptDest),
		"exclude_patterns":      tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, []tftypes.Value{}),
		"backup_on_force":       tftypes.NewValue(tftypes.Bool, true),
		"remove_empty_dirs":     tftypes.NewValue(tftypes.Bool, true),
		"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, false),
		"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		"managed_files":         tftypes.NewValue(tftypes.Map{ElementType: tftypes.String}, tftypes.UnknownValue),
		"current_files":         tftypes.NewValue(tftypes.Map{ElementType: tftypes.String}, tftypes.UnknownValue),
	})
	var crAdopt resource.CreateResponse
	crAdopt.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: adoptVal}}, &crAdopt)
	if crAdopt.Diagnostics.HasError() {
		t.Fatalf("Create adopted skill_deploy failed: %v", crAdopt.Diagnostics)
	}
	var drAdopt resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: crAdopt.State}, &drAdopt)
	if drAdopt.Diagnostics.HasError() {
		t.Fatalf("Delete adopted skill_deploy failed: %v", drAdopt.Diagnostics)
	}
	if _, err := os.Stat(filepath.Join(adoptDest, "SKILL.md")); err != nil {
		t.Fatalf("adopted skill file must remain after destroy: %v", err)
	}

	// 7. Symlink escape inside source_dir must be rejected
	outsideFile := filepath.Join(tmp, "secret.txt")
	if err := os.WriteFile(outsideFile, []byte("outside"), 0o600); err != nil {
		t.Fatal(err)
	}
	escapeLink := filepath.Join(srcDir, "escape.txt")
	if err := os.Symlink(outsideFile, escapeLink); err == nil {
		var symMP resource.ModifyPlanResponse
		symMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal([]string{"*.tmp"})}
		mp.ModifyPlan(ctx, resource.ModifyPlanRequest{
			State: tfsdk.State{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)},
			Plan:  symMP.Plan,
		}, &symMP)
		if !symMP.Diagnostics.HasError() {
			t.Fatal("expected symlink escape to be rejected")
		}
	} else if runtime.GOOS != "windows" {
		t.Fatalf("failed to create test symlink: %v", err)
	}
}

// TestAccPhase2Resources runs end-to-end acceptance tests for all 4 Phase 2a resources when TF_ACC=1.
func TestAccPhase2Resources(t *testing.T) {
	msiBytes := []byte("acc-msi-v1")
	msiHash := backend.SHA256Hex(msiBytes)
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		_, _ = w.Write(msiBytes)
	}))
	defer srv.Close()

	b, _, msiClient, taskClient := newPhase2TestBackend(nil, nil, nil)
	msiClient.OnInstall = func(_ string, _ []string) (backend.MsiProduct, error) {
		return backend.MsiProduct{
			ProductCode: "{DDDDDDDD-DDDD-DDDD-DDDD-DDDDDDDDDDDD}",
			DisplayName: "AccTool 1.0",
			Version:     "1.0.0",
		}, nil
	}

	tmp := t.TempDir()
	srcDir := filepath.Join(tmp, "skill-src")
	destDir := filepath.Join(tmp, "skill-dest")
	if err := os.MkdirAll(srcDir, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(srcDir, "SKILL.md"), []byte("acc v1\n"), 0o644); err != nil {
		t.Fatal(err)
	}

	factories := map[string]func() (tfprotov6.ProviderServer, error){
		"windotfiles": providerserver.NewProtocol6WithError(provider.NewWithBackend("test", b)()),
	}

	srcSlash := filepath.ToSlash(srcDir)
	destSlash := filepath.ToSlash(destDir)

	accresource.Test(t, accresource.TestCase{
		ProtoV6ProviderFactories: factories,
		Steps: []accresource.TestStep{
			{
				Config: fmt.Sprintf(`
resource "windotfiles_registry_value" "demo" {
  key_path   = "Software\\AccDemo"
  value_name = "Mode"
  value_type = "REG_DWORD"
  value      = "1"
}

resource "windotfiles_msi_package" "demo" {
  name                = "acctool"
  version             = "1.0.0"
  url                 = %q
  sha256              = %q
  display_name_prefix = "AccTool"
}

resource "windotfiles_scheduled_task" "demo" {
  task_name    = "AccJob"
  execute      = "C:\\Tools\\acc.exe"
  arguments    = "--check"
  trigger_type = "daily"
  daily_time   = "08:00"
}

resource "windotfiles_skill_deploy" "demo" {
  source_dir = %q
  dest_dir   = %q
}
`, srv.URL+"/acctool.msi", msiHash, srcSlash, destSlash),
				Check: accresource.ComposeAggregateTestCheckFunc(
					accresource.TestCheckResourceAttr("windotfiles_registry_value.demo", "origin", "installed"),
					accresource.TestCheckResourceAttr("windotfiles_registry_value.demo", "current_value", "1"),
					accresource.TestCheckResourceAttr("windotfiles_msi_package.demo", "origin", "installed"),
					accresource.TestCheckResourceAttr("windotfiles_msi_package.demo", "installed_version", "1.0.0"),
					accresource.TestCheckResourceAttr("windotfiles_scheduled_task.demo", "origin", "installed"),
					accresource.TestCheckResourceAttr("windotfiles_skill_deploy.demo", "origin", "installed"),
				),
			},
			// Verify 3-way conflict blocks drifted scheduled_task update
			{
				PreConfig: func() {
					taskClient.SetDirect(backend.ScheduledTaskSpec{
						TaskName:    "AccJob",
						TaskPath:    `\dotfiles\`,
						Execute:     `C:\Tools\acc.exe`,
						Arguments:   "--manual-edit",
						TriggerType: backend.TriggerDaily,
						DailyTime:   "08:00",
						Enabled:     true,
					})
				},
				Config: fmt.Sprintf(`
resource "windotfiles_registry_value" "demo" {
  key_path   = "Software\\AccDemo"
  value_name = "Mode"
  value_type = "REG_DWORD"
  value      = "1"
}

resource "windotfiles_msi_package" "demo" {
  name                = "acctool"
  version             = "1.0.0"
  url                 = %q
  sha256              = %q
  display_name_prefix = "AccTool"
}

resource "windotfiles_scheduled_task" "demo" {
  task_name    = "AccJob"
  execute      = "C:\\Tools\\acc.exe"
  arguments    = "--updated"
  trigger_type = "daily"
  daily_time   = "09:00"
}

resource "windotfiles_skill_deploy" "demo" {
  source_dir = %q
  dest_dir   = %q
}
`, srv.URL+"/acctool.msi", msiHash, srcSlash, destSlash),
				ExpectError: regexp.MustCompile(`DOTFILES_CONFLICT_3WAY`),
			},
			// Resolve with force = true
			{
				Config: fmt.Sprintf(`
provider "windotfiles" {
  force = true
}

resource "windotfiles_registry_value" "demo" {
  key_path   = "Software\\AccDemo"
  value_name = "Mode"
  value_type = "REG_DWORD"
  value      = "2"
}

resource "windotfiles_msi_package" "demo" {
  name                = "acctool"
  version             = "1.0.0"
  url                 = %q
  sha256              = %q
  display_name_prefix = "AccTool"
}

resource "windotfiles_scheduled_task" "demo" {
  task_name    = "AccJob"
  execute      = "C:\\Tools\\acc.exe"
  arguments    = "--updated"
  trigger_type = "daily"
  daily_time   = "09:00"
}

resource "windotfiles_skill_deploy" "demo" {
  source_dir = %q
  dest_dir   = %q
}
`, srv.URL+"/acctool.msi", msiHash, srcSlash, destSlash),
				Check: accresource.ComposeAggregateTestCheckFunc(
					accresource.TestCheckResourceAttr("windotfiles_registry_value.demo", "current_value", "2"),
					accresource.TestCheckResourceAttr("windotfiles_scheduled_task.demo", "origin", "installed"),
				),
			},
		},
	})
}
