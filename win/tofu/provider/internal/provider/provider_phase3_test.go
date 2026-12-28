package provider_test

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"

	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/providerserver"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/tfsdk"
	"github.com/hashicorp/terraform-plugin-framework/types"
	"github.com/hashicorp/terraform-plugin-go/tfprotov6"
	"github.com/hashicorp/terraform-plugin-go/tftypes"
	accresource "github.com/hashicorp/terraform-plugin-testing/helper/resource"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/provider"
)

func (f *fakeWinget) setInstalledDirect(packageID, version string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.installed[strings.ToLower(packageID)] = backend.WingetEntry{ID: packageID, Version: version, Source: "winget"}
}

func (f *fakeWinget) installCallCount() int {
	f.mu.Lock()
	defer f.mu.Unlock()
	return len(f.installCalls)
}

func TestJsonMergeCreateMissingAndRemoveEmptyFile(t *testing.T) {
	ctx := context.Background()
	b, _, _, _ := newTestBackend(nil, "", nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewJsonMergeResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	tmpDir := t.TempDir()
	missingPath := filepath.Join(tmpDir, "missing", "settings.json")

	buildVal := func(filePath, managedJSON string, createIfMissing, removeEmpty, forceAdopted bool) tftypes.Value {
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"path":                  tftypes.NewValue(tftypes.String, filePath),
			"managed_json":          tftypes.NewValue(tftypes.String, managedJSON),
			"create_if_missing":     tftypes.NewValue(tftypes.Bool, createIfMissing),
			"backup_on_force":       tftypes.NewValue(tftypes.Bool, true),
			"remove_empty_file":     tftypes.NewValue(tftypes.Bool, removeEmpty),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, forceAdopted),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"had_file":              tftypes.NewValue(tftypes.Bool, tftypes.UnknownValue),
			"previous_values_json":  tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"last_applied_json":     tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"current_managed_json":  tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		})
	}

	// 1. create_if_missing = false rejects missing target file
	var denyMP resource.ModifyPlanResponse
	denyMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(missingPath, `{"theme":"dark"}`, false, false, false)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{
		State: tfsdk.State{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)},
		Plan:  denyMP.Plan,
	}, &denyMP)
	if !denyMP.Diagnostics.HasError() {
		t.Fatal("expected error when target file is missing and create_if_missing=false")
	}

	// 2. create_if_missing = true creates formatted JSON (2-space indent + LF) and removes empty file on delete when remove_empty_file=true
	var createResp resource.CreateResponse
	createResp.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(missingPath, `{"b":2,"a":1}`, true, true, false)},
	}, &createResp)
	if createResp.Diagnostics.HasError() {
		t.Fatalf("Create failed: %v", createResp.Diagnostics)
	}
	raw, err := os.ReadFile(missingPath)
	if err != nil {
		t.Fatalf("read created file: %v", err)
	}
	wantFormatted := "{\n  \"a\": 1,\n  \"b\": 2\n}\n"
	if string(raw) != wantFormatted {
		t.Fatalf("unexpected file formatting:\ngot:\n%s\nwant:\n%s", string(raw), wantFormatted)
	}

	var delResp resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: createResp.State}, &delResp)
	if delResp.Diagnostics.HasError() {
		t.Fatalf("Delete failed: %v", delResp.Diagnostics)
	}
	if _, err := os.Stat(missingPath); !os.IsNotExist(err) {
		t.Fatalf("expected empty created file to be removed when remove_empty_file=true, err=%v", err)
	}

	// 3. remove_empty_file = false leaves "{}\n" on disk
	keepPath := filepath.Join(tmpDir, "keep.json")
	var cr2 resource.CreateResponse
	cr2.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(keepPath, `{"k":"v"}`, true, false, false)},
	}, &cr2)
	if cr2.Diagnostics.HasError() {
		t.Fatalf("Create keep.json failed: %v", cr2.Diagnostics)
	}
	var dr2 resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: cr2.State}, &dr2)
	if dr2.Diagnostics.HasError() {
		t.Fatalf("Delete keep.json failed: %v", dr2.Diagnostics)
	}
	gotKeep, err := os.ReadFile(keepPath)
	if err != nil || string(gotKeep) != "{}\n" {
		t.Fatalf("expected {}\n left on disk, got %q err=%v", string(gotKeep), err)
	}
}

func TestJsonMergeExistingPreserveUnmanagedUpdateRestoreConflictAndAdopted(t *testing.T) {
	ctx := context.Background()
	b, _, _, _ := newTestBackend(nil, "", nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewJsonMergeResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	tmpDir := t.TempDir()
	dst := filepath.Join(tmpDir, "settings.json")
	initialBody := `{
  "userOnly": "keep",
  "theme": "system",
  "profiles": {
    "defaults": {
      "fontFace": "Consolas",
      "opacity": 90
    },
    "list": [{"name": "PowerShell"}]
  }
}
`
	if err := os.WriteFile(dst, []byte(initialBody), 0o644); err != nil {
		t.Fatal(err)
	}

	buildVal := func(filePath, managedJSON string, forceAdopted bool) tftypes.Value {
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"path":                  tftypes.NewValue(tftypes.String, filePath),
			"managed_json":          tftypes.NewValue(tftypes.String, managedJSON),
			"create_if_missing":     tftypes.NewValue(tftypes.Bool, true),
			"backup_on_force":       tftypes.NewValue(tftypes.Bool, true),
			"remove_empty_file":     tftypes.NewValue(tftypes.Bool, true),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, forceAdopted),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"had_file":              tftypes.NewValue(tftypes.Bool, tftypes.UnknownValue),
			"previous_values_json":  tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"last_applied_json":     tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"current_managed_json":  tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		})
	}

	// 1. Create merges managed keys into existing file, preserving unmanaged keys
	v1 := `{"theme":"dark","profiles":{"defaults":{"fontFace":"Cascadia Mono","fontSize":11}},"actions":[{"command":"copy"}]}`
	var cr resource.CreateResponse
	cr.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(dst, v1, false)}}, &cr)
	if cr.Diagnostics.HasError() {
		t.Fatalf("Create failed: %v", cr.Diagnostics)
	}

	disk1Bytes, _ := os.ReadFile(dst)
	disk1, err := backend.ParseJSONObject(string(disk1Bytes))
	if err != nil {
		t.Fatal(err)
	}
	if disk1["userOnly"] != "keep" || disk1["theme"] != "dark" {
		t.Fatalf("unexpected merged file: %s", string(disk1Bytes))
	}

	// 2. Edit unmanaged key on disk -> NO conflict on Update; removing theme restores "system"
	disk1["userOnly"] = "user-updated"
	disk1["profiles"].(map[string]any)["defaults"].(map[string]any)["opacity"] = 80
	out1, _ := backend.FormatJSONFile(disk1)
	if err := os.WriteFile(dst, out1, 0o644); err != nil {
		t.Fatal(err)
	}

	v2 := `{"profiles":{"defaults":{"fontFace":"JetBrains Mono","fontSize":12}},"actions":[{"command":"paste"}]}`
	var mpUpd resource.ModifyPlanResponse
	mpUpd.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(dst, v2, false)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: cr.State, Plan: mpUpd.Plan}, &mpUpd)
	if mpUpd.Diagnostics.HasError() {
		t.Fatalf("expected no conflict when only unmanaged keys changed, got %v", mpUpd.Diagnostics)
	}
	var updResp resource.UpdateResponse
	updResp.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{Plan: mpUpd.Plan, State: cr.State}, &updResp)
	if updResp.Diagnostics.HasError() {
		t.Fatalf("Update failed: %v", updResp.Diagnostics)
	}

	disk2Bytes, _ := os.ReadFile(dst)
	disk2, _ := backend.ParseJSONObject(string(disk2Bytes))
	if disk2["theme"] != "system" {
		t.Fatalf("expected removed managed key theme restored to 'system', got %#v", disk2["theme"])
	}
	if disk2["userOnly"] != "user-updated" {
		t.Fatalf("expected unmanaged edit preserved, got %#v", disk2["userOnly"])
	}

	// 3. Manual drift on managed key profiles.defaults.fontFace -> ModifyPlan blocks Update and Destroy
	disk2["profiles"].(map[string]any)["defaults"].(map[string]any)["fontFace"] = "ManualFont"
	out2, _ := backend.FormatJSONFile(disk2)
	if err := os.WriteFile(dst, out2, 0o644); err != nil {
		t.Fatal(err)
	}

	v3 := `{"profiles":{"defaults":{"fontFace":"Fira Code","fontSize":12}},"actions":[{"command":"paste"}]}`
	var conflictUpd resource.ModifyPlanResponse
	conflictUpd.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(dst, v3, false)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: updResp.State, Plan: conflictUpd.Plan}, &conflictUpd)
	if !conflictUpd.Diagnostics.HasError() || !strings.Contains(conflictUpd.Diagnostics[0].Summary(), backend.ConflictMarker) {
		t.Fatalf("expected [DOTFILES_CONFLICT_3WAY] on update, got %v", conflictUpd.Diagnostics)
	}

	var conflictDel resource.ModifyPlanResponse
	conflictDel.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: updResp.State, Plan: conflictDel.Plan}, &conflictDel)
	if !conflictDel.Diagnostics.HasError() || !strings.Contains(conflictDel.Diagnostics[0].Summary(), backend.ConflictMarker) {
		t.Fatalf("expected [DOTFILES_CONFLICT_3WAY] on destroy, got %v", conflictDel.Diagnostics)
	}

	// 4. Force Update creates .dotfiles-bak-* and writes v3 while preserving unmanaged keys
	cfg.Force = true
	var forceMP resource.ModifyPlanResponse
	forceMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(dst, v3, false)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: updResp.State, Plan: forceMP.Plan}, &forceMP)
	if forceMP.Diagnostics.HasError() {
		t.Fatalf("force ModifyPlan failed: %v", forceMP.Diagnostics)
	}
	var forceUpd resource.UpdateResponse
	forceUpd.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{Plan: forceMP.Plan, State: updResp.State}, &forceUpd)
	if forceUpd.Diagnostics.HasError() {
		t.Fatalf("force Update failed: %v", forceUpd.Diagnostics)
	}
	baks, _ := filepath.Glob(dst + ".dotfiles-bak-*")
	if len(baks) != 1 {
		t.Fatalf("expected 1 backup file, got %v", baks)
	}
	bakBody, _ := os.ReadFile(baks[0])
	if !strings.Contains(string(bakBody), "ManualFont") {
		t.Fatalf("backup did not capture drifted file: %s", string(bakBody))
	}

	// 5. Clean Destroy restores Consolas, deletes fontSize & actions, preserves userOnly & opacity & list
	cfg.Force = false
	var delResp resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: forceUpd.State}, &delResp)
	if delResp.Diagnostics.HasError() {
		t.Fatalf("Delete failed: %v", delResp.Diagnostics)
	}
	diskFinalBytes, _ := os.ReadFile(dst)
	diskFinal, _ := backend.ParseJSONObject(string(diskFinalBytes))
	defaultsFinal := diskFinal["profiles"].(map[string]any)["defaults"].(map[string]any)
	if defaultsFinal["fontFace"] != "Consolas" {
		t.Fatalf("expected fontFace restored to Consolas, got %#v", defaultsFinal["fontFace"])
	}
	if _, exists := defaultsFinal["fontSize"]; exists {
		t.Fatal("expected managed-only key fontSize deleted on destroy")
	}
	if _, exists := diskFinal["actions"]; exists {
		t.Fatal("expected managed-only key actions deleted on destroy")
	}
	if diskFinal["userOnly"] != "user-updated" || !backend.JSONValuesEqual(defaultsFinal["opacity"], 80) {
		t.Fatalf("expected unmanaged keys preserved after destroy: %s", string(diskFinalBytes))
	}

	// 6. Adopted file (all managed leaves already match): untouched on Create and protected on Destroy
	adoptedPath := filepath.Join(tmpDir, "adopted.json")
	rawCompact := `{"theme":"dark","custom":123}`
	if err := os.WriteFile(adoptedPath, []byte(rawCompact), 0o644); err != nil {
		t.Fatal(err)
	}
	var crAdopted resource.CreateResponse
	crAdopted.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(adoptedPath, `{"theme":"dark"}`, false)},
	}, &crAdopted)
	if crAdopted.Diagnostics.HasError() {
		t.Fatalf("Create adopted failed: %v", crAdopted.Diagnostics)
	}
	if afterCreate, _ := os.ReadFile(adoptedPath); string(afterCreate) != rawCompact {
		t.Fatalf("adopted file must not be rewritten on Create, got %q", string(afterCreate))
	}
	var drAdopted resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: crAdopted.State}, &drAdopted)
	if drAdopted.Diagnostics.HasError() {
		t.Fatalf("Delete adopted failed: %v", drAdopted.Diagnostics)
	}
	if len(drAdopted.Diagnostics.Warnings()) == 0 {
		t.Fatal("expected warning when protecting adopted json_merge on Delete")
	}
	if afterDelete, _ := os.ReadFile(adoptedPath); string(afterDelete) != rawCompact {
		t.Fatalf("adopted file must remain untouched on Delete, got %q", string(afterDelete))
	}

	// 7. Invalid JSON and non-object JSON rejected by both schema validator and ModifyPlan
	managedAttr := schemaResp.Schema.Attributes["managed_json"].(schema.StringAttribute)
	for _, bad := range []string{`[1, 2, 3]`, `"scalar"`, `123`, `not-json`} {
		var valResp validator.StringResponse
		for _, v := range managedAttr.Validators {
			v.ValidateString(ctx, validator.StringRequest{
				Path:        path.Root("managed_json"),
				ConfigValue: types.StringValue(bad),
			}, &valResp)
		}
		if !valResp.Diagnostics.HasError() {
			t.Fatalf("expected schema validator to reject managed_json %q", bad)
		}

		var badMP resource.ModifyPlanResponse
		badMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(filepath.Join(tmpDir, "bad.json"), bad, false)}
		mp.ModifyPlan(ctx, resource.ModifyPlanRequest{
			State: tfsdk.State{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)},
			Plan:  badMP.Plan,
		}, &badMP)
		if !badMP.Diagnostics.HasError() {
			t.Fatalf("expected invalid managed_json %q to fail ModifyPlan", bad)
		}
	}

	// 8. Read detects drift, tolerates unmanaged edits, and removes state if file disappeared;
	// force Destroy backs up drifted file before reverting managed keys only.
	forceDelPath := filepath.Join(tmpDir, "force-del.json")
	if err := os.WriteFile(forceDelPath, []byte(`{"unmanaged":"ok","k":"orig"}`), 0o644); err != nil {
		t.Fatal(err)
	}
	var crFD resource.CreateResponse
	crFD.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(forceDelPath, `{"k":"managed","added":1}`, false)},
	}, &crFD)
	if crFD.Diagnostics.HasError() {
		t.Fatalf("Create force-del failed: %v", crFD.Diagnostics)
	}

	// Drift managed key k and verify Read updates current_managed_json
	if err := os.WriteFile(forceDelPath, []byte(`{"unmanaged":"ok","k":"drifted","added":1}`), 0o644); err != nil {
		t.Fatal(err)
	}
	var readFD resource.ReadResponse
	readFD.State = crFD.State
	r.Read(ctx, resource.ReadRequest{State: crFD.State}, &readFD)
	if readFD.Diagnostics.HasError() {
		t.Fatalf("Read force-del failed: %v", readFD.Diagnostics)
	}
	var fdState map[string]tftypes.Value
	_ = readFD.State.Raw.As(&fdState)
	var curManaged string
	_ = fdState["current_managed_json"].As(&curManaged)
	if !strings.Contains(curManaged, `"drifted"`) {
		t.Fatalf("expected Read to capture drifted managed value, got %q", curManaged)
	}

	// Force Destroy creates backup and restores k="orig", removes added, keeps unmanaged="ok"
	cfg.Force = true
	var drFD resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: readFD.State}, &drFD)
	if drFD.Diagnostics.HasError() {
		t.Fatalf("Force Delete failed: %v", drFD.Diagnostics)
	}
	fdBaks, _ := filepath.Glob(forceDelPath + ".dotfiles-bak-*")
	if len(fdBaks) != 1 {
		t.Fatalf("expected 1 backup file on force destroy, got %v", fdBaks)
	}
	afterFDBytes, _ := os.ReadFile(forceDelPath)
	afterFD, _ := backend.ParseJSONObject(string(afterFDBytes))
	if afterFD["k"] != "orig" || afterFD["unmanaged"] != "ok" {
		t.Fatalf("expected k restored and unmanaged kept after force destroy, got %s", string(afterFDBytes))
	}
	if _, exists := afterFD["added"]; exists {
		t.Fatal("expected added key removed after force destroy")
	}

	// Read when file does not exist removes resource from state
	cfg.Force = false
	if err := os.Remove(forceDelPath); err != nil {
		t.Fatal(err)
	}
	var readGone resource.ReadResponse
	readGone.State = readFD.State
	r.Read(ctx, resource.ReadRequest{State: readFD.State}, &readGone)
	if readGone.Diagnostics.HasError() {
		t.Fatalf("Read missing file failed: %v", readGone.Diagnostics)
	}
	if !readGone.State.Raw.IsNull() {
		t.Fatal("expected Read to remove resource from state when target JSON file is absent")
	}
}

func TestWingetPackageVersionPolicyUnit(t *testing.T) {
	ctx := context.Background()
	b, _, _, wg := newTestBackend(nil, "", map[string]string{
		"Old.App":   "0.9.0",
		"Newer.App": "2.1.0",
	})
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewWingetPackageResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	buildVal := func(pkgID, ver, policy string) tftypes.Value {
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
			"version_policy":        tftypes.NewValue(tftypes.String, policy),
			"version_command":       tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, nil),
			"source":                tftypes.NewValue(tftypes.String, "winget"),
			"scope":                 tftypes.NewValue(tftypes.String, "user"),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, false),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"installed_version":     tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		})
	}

	// 1. Pre-existing Newer.App (2.1.0) with at_least 1.5.0 -> adopted, NO install/downgrade
	var crNewer resource.CreateResponse
	crNewer.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Newer.App", "1.5.0", "at_least")},
	}, &crNewer)
	if crNewer.Diagnostics.HasError() {
		t.Fatalf("Create Newer.App failed: %v", crNewer.Diagnostics)
	}
	if wg.installCallCount() != 0 {
		t.Fatalf("expected 0 install calls when 2.1.0 >= 1.5.0, got %d", wg.installCallCount())
	}

	// 2. Pre-existing Old.App (0.9.0) with at_least 1.0.0 -> upgrades to 1.0.0
	var crOld resource.CreateResponse
	crOld.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Old.App", "1.0.0", "at_least")},
	}, &crOld)
	if crOld.Diagnostics.HasError() {
		t.Fatalf("Create Old.App failed: %v", crOld.Diagnostics)
	}
	if wg.installCallCount() != 1 {
		t.Fatalf("expected 1 upgrade install call when 0.9.0 < 1.0.0, got %d", wg.installCallCount())
	}
	if e, ok, _ := wg.FindInstalled(ctx, "Old.App", "winget"); !ok || e.Version != "1.0.0" {
		t.Fatalf("expected Old.App upgraded to 1.0.0, got %+v ok=%v", e, ok)
	}

	// 3. Fresh SelfUpdating.App installed at 1.0.0 -> self-updates to 1.8.0 -> Read + ModifyPlan produces NO downgrade
	var crSelf resource.CreateResponse
	crSelf.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("SelfUpdating.App", "1.0.0", "at_least")},
	}, &crSelf)
	if crSelf.Diagnostics.HasError() {
		t.Fatalf("Create SelfUpdating.App failed: %v", crSelf.Diagnostics)
	}
	callsAfterCreate := wg.installCallCount()

	// App self-updates out-of-band to 1.8.0
	wg.setInstalledDirect("SelfUpdating.App", "1.8.0")
	var readResp resource.ReadResponse
	readResp.State = crSelf.State
	r.Read(ctx, resource.ReadRequest{State: crSelf.State}, &readResp)
	if readResp.Diagnostics.HasError() {
		t.Fatalf("Read failed: %v", readResp.Diagnostics)
	}

	// ModifyPlan with version="1.0.0" keeps installed_version="1.8.0" (no update triggered)
	var mpKeep resource.ModifyPlanResponse
	mpKeep.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("SelfUpdating.App", "1.0.0", "at_least")}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: readResp.State, Plan: mpKeep.Plan}, &mpKeep)
	if mpKeep.Diagnostics.HasError() {
		t.Fatalf("ModifyPlan keep failed: %v", mpKeep.Diagnostics)
	}
	var plannedKeep map[string]tftypes.Value
	_ = mpKeep.Plan.Raw.As(&plannedKeep)
	var gotPlannedVer string
	_ = plannedKeep["installed_version"].As(&gotPlannedVer)
	if gotPlannedVer != "1.8.0" {
		t.Fatalf("expected ModifyPlan to preserve installed_version=1.8.0 (no downgrade), got %q (known=%v)", gotPlannedVer, plannedKeep["installed_version"].IsKnown())
	}

	// Bump config version to 1.5.0 (still <= 1.8.0) -> Update must NOT invoke winget install
	var updNoop resource.UpdateResponse
	updNoop.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{
		Plan:  tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("SelfUpdating.App", "1.5.0", "at_least")},
		State: readResp.State,
	}, &updNoop)
	if updNoop.Diagnostics.HasError() {
		t.Fatalf("Update noop failed: %v", updNoop.Diagnostics)
	}
	if wg.installCallCount() != callsAfterCreate {
		t.Fatalf("expected no downgrade install call for 1.8.0 >= 1.5.0, got calls=%d", wg.installCallCount())
	}

	// Bump config version to 2.0.0 (> 1.8.0) -> ModifyPlan marks installed_version Unknown and Update upgrades
	var mpUpgrade resource.ModifyPlanResponse
	mpUpgrade.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("SelfUpdating.App", "2.0.0", "at_least")}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: updNoop.State, Plan: mpUpgrade.Plan}, &mpUpgrade)
	if mpUpgrade.Diagnostics.HasError() {
		t.Fatalf("ModifyPlan upgrade failed: %v", mpUpgrade.Diagnostics)
	}
	var plannedUp map[string]tftypes.Value
	_ = mpUpgrade.Plan.Raw.As(&plannedUp)
	if plannedUp["installed_version"].IsKnown() {
		t.Fatal("expected ModifyPlan to mark installed_version unknown to trigger upgrade from 1.8.0 to 2.0.0")
	}
	var updUp resource.UpdateResponse
	updUp.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{Plan: mpUpgrade.Plan, State: updNoop.State}, &updUp)
	if updUp.Diagnostics.HasError() {
		t.Fatalf("Update upgrade failed: %v", updUp.Diagnostics)
	}
	if wg.installCallCount() != callsAfterCreate+1 {
		t.Fatalf("expected upgrade install call to 2.0.0, got calls=%d", wg.installCallCount())
	}

	// 4. Exact policy still triggers convergence when installed version drifts from pinned version
	var crExact resource.CreateResponse
	crExact.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Exact.App", "1.0.0", "exact")},
	}, &crExact)
	if crExact.Diagnostics.HasError() {
		t.Fatalf("Create Exact.App failed: %v", crExact.Diagnostics)
	}
	wg.setInstalledDirect("Exact.App", "1.5.0")
	var readExact resource.ReadResponse
	readExact.State = crExact.State
	r.Read(ctx, resource.ReadRequest{State: crExact.State}, &readExact)
	var mpExact resource.ModifyPlanResponse
	mpExact.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Exact.App", "1.0.0", "exact")}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: readExact.State, Plan: mpExact.Plan}, &mpExact)
	var plannedExact map[string]tftypes.Value
	_ = mpExact.Plan.Raw.As(&plannedExact)
	if plannedExact["installed_version"].IsKnown() {
		t.Fatal("expected exact policy to plan convergence update when installed version drifted to 1.5.0")
	}

	// 5. Invalid version_policy rejected by both schema validator and ModifyPlan
	policyAttr := schemaResp.Schema.Attributes["version_policy"].(schema.StringAttribute)
	var pvResp validator.StringResponse
	for _, v := range policyAttr.Validators {
		v.ValidateString(ctx, validator.StringRequest{
			Path:        path.Root("version_policy"),
			ConfigValue: types.StringValue("latest"),
		}, &pvResp)
	}
	if !pvResp.Diagnostics.HasError() {
		t.Fatal("expected schema validator to reject invalid version_policy")
	}

	var badPolicyMP resource.ModifyPlanResponse
	badPolicyMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Bad.App", "1.0.0", "latest")}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{
		State: tfsdk.State{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)},
		Plan:  badPolicyMP.Plan,
	}, &badPolicyMP)
	if !badPolicyMP.Diagnostics.HasError() {
		t.Fatal("expected invalid version_policy to fail ModifyPlan")
	}

	// 6. 4-part Windows version and pre-release comparison in at_least policy
	wg.setInstalledDirect("Win4.App", "1.2.3.4")
	var crWin4 resource.CreateResponse
	crWin4.State = tfsdk.State{Schema: schemaResp.Schema}
	callsBeforeWin4 := wg.installCallCount()
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Win4.App", "v1.2.3", "at_least")},
	}, &crWin4)
	if crWin4.Diagnostics.HasError() {
		t.Fatalf("Create Win4.App failed: %v", crWin4.Diagnostics)
	}
	if wg.installCallCount() != callsBeforeWin4 {
		t.Fatalf("expected 1.2.3.4 >= v1.2.3 without install, got calls=%d", wg.installCallCount())
	}
}

// TestAccJsonMergeLifecycleAndConflict runs end-to-end acceptance tests for windotfiles_json_merge when TF_ACC=1.
func TestAccJsonMergeLifecycleAndConflict(t *testing.T) {
	b, _, _, _ := newTestBackend(nil, "", nil)
	tmpDir := t.TempDir()
	dst := filepath.ToSlash(filepath.Join(tmpDir, "terminal-settings.json"))

	if err := os.WriteFile(filepath.FromSlash(dst), []byte("{\n  \"userKey\": \"stay\",\n  \"theme\": \"system\"\n}\n"), 0o644); err != nil {
		t.Fatal(err)
	}

	factories := map[string]func() (tfprotov6.ProviderServer, error){
		"windotfiles": providerserver.NewProtocol6WithError(provider.NewWithBackend("test", b)()),
	}

	accresource.Test(t, accresource.TestCase{
		ProtoV6ProviderFactories: factories,
		Steps: []accresource.TestStep{
			// Invalid non-object JSON rejected
			{
				Config: fmt.Sprintf(`
resource "windotfiles_json_merge" "demo" {
  path         = %q
  managed_json = jsonencode(["not", "an", "object"])
}
`, dst),
				ExpectError: regexp.MustCompile(`JSON root must be an object`),
			},
			// Merge into existing file
			{
				Config: fmt.Sprintf(`
resource "windotfiles_json_merge" "demo" {
  path = %q
  managed_json = jsonencode({
    theme = "dark"
    profiles = {
      defaults = {
        fontFace = "Cascadia Mono"
      }
    }
  })
}
`, dst),
				Check: accresource.ComposeAggregateTestCheckFunc(
					accresource.TestCheckResourceAttr("windotfiles_json_merge.demo", "origin", "installed"),
					accresource.TestCheckResourceAttr("windotfiles_json_merge.demo", "had_file", "true"),
				),
			},
			// Unmanaged key edit causes no drift/conflict
			{
				PreConfig: func() {
					p := filepath.FromSlash(dst)
					raw, err := os.ReadFile(p)
					if err != nil {
						t.Fatal(err)
					}
					obj, err := backend.ParseJSONObject(string(raw))
					if err != nil {
						t.Fatal(err)
					}
					obj["userKey"] = "edited-by-user"
					out, _ := backend.FormatJSONFile(obj)
					if err := os.WriteFile(p, out, 0o644); err != nil {
						t.Fatal(err)
					}
				},
				Config: fmt.Sprintf(`
resource "windotfiles_json_merge" "demo" {
  path = %q
  managed_json = jsonencode({
    theme = "dark"
    profiles = {
      defaults = {
        fontFace = "Cascadia Mono"
      }
    }
  })
}
`, dst),
				PlanOnly: true,
			},
			// Managed leaf drift triggers 3-way conflict
			{
				PreConfig: func() {
					p := filepath.FromSlash(dst)
					raw, err := os.ReadFile(p)
					if err != nil {
						t.Fatal(err)
					}
					obj, err := backend.ParseJSONObject(string(raw))
					if err != nil {
						t.Fatal(err)
					}
					obj["theme"] = "manual-theme"
					out, _ := backend.FormatJSONFile(obj)
					if err := os.WriteFile(p, out, 0o644); err != nil {
						t.Fatal(err)
					}
				},
				Config: fmt.Sprintf(`
resource "windotfiles_json_merge" "demo" {
  path = %q
  managed_json = jsonencode({
    theme = "solarized"
  })
}
`, dst),
				ExpectError: regexp.MustCompile(`DOTFILES_CONFLICT_3WAY`),
			},
			// Force update takes backup and applies new managed_json
			{
				Config: fmt.Sprintf(`
provider "windotfiles" {
  force = true
}
resource "windotfiles_json_merge" "demo" {
  path = %q
  managed_json = jsonencode({
    theme = "solarized"
  })
}
`, dst),
				Check: accresource.ComposeAggregateTestCheckFunc(
					accresource.TestCheckResourceAttr("windotfiles_json_merge.demo", "origin", "installed"),
				),
			},
		},
	})
}

// TestAccWingetPackageVersionPolicy runs end-to-end acceptance tests for winget version_policy when TF_ACC=1.
func TestAccWingetPackageVersionPolicy(t *testing.T) {
	b, _, _, wg := newTestBackend(nil, "", nil)
	factories := map[string]func() (tfprotov6.ProviderServer, error){
		"windotfiles": providerserver.NewProtocol6WithError(provider.NewWithBackend("test", b)()),
	}

	accresource.Test(t, accresource.TestCase{
		ProtoV6ProviderFactories: factories,
		Steps: []accresource.TestStep{
			// Invalid version_policy rejected
			{
				Config: `
resource "windotfiles_winget_package" "selfupdate" {
  package_id     = "Example.SelfUpdater"
  version        = "1.0.0"
  version_policy = "invalid"
}
`,
				ExpectError: regexp.MustCompile(`Invalid version_policy`),
			},
			// Initial install at 1.0.0 with at_least
			{
				Config: `
resource "windotfiles_winget_package" "selfupdate" {
  package_id     = "Example.SelfUpdater"
  version        = "1.0.0"
  version_policy = "at_least"
}
`,
				Check: accresource.ComposeAggregateTestCheckFunc(
					accresource.TestCheckResourceAttr("windotfiles_winget_package.selfupdate", "origin", "installed"),
					accresource.TestCheckResourceAttr("windotfiles_winget_package.selfupdate", "version_policy", "at_least"),
					accresource.TestCheckResourceAttr("windotfiles_winget_package.selfupdate", "installed_version", "1.0.0"),
				),
			},
			// App self-updates to 1.4.2 -> PlanOnly succeeds with empty plan (no downgrade!)
			{
				PreConfig: func() {
					wg.setInstalledDirect("Example.SelfUpdater", "1.4.2")
				},
				Config: `
resource "windotfiles_winget_package" "selfupdate" {
  package_id     = "Example.SelfUpdater"
  version        = "1.0.0"
  version_policy = "at_least"
}
`,
				PlanOnly: true,
			},
			// Bump minimum version to 2.0.0 -> upgrades from 1.4.2 to 2.0.0
			{
				Config: `
resource "windotfiles_winget_package" "selfupdate" {
  package_id     = "Example.SelfUpdater"
  version        = "2.0.0"
  version_policy = "at_least"
}
`,
				Check: accresource.ComposeAggregateTestCheckFunc(
					accresource.TestCheckResourceAttr("windotfiles_winget_package.selfupdate", "installed_version", "2.0.0"),
				),
			},
		},
	})
}
