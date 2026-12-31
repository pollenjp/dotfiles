package provider_test

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"sync/atomic"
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

func TestWingetPackageVersionCommandAgySelfUpdateAndFallback(t *testing.T) {
	ctx := context.Background()
	b, _, _, wg := newTestBackend(nil, "", map[string]string{
		"Google.AntigravityCLI": "1.5.14",
		"Fallback.ErrApp":       "1.5.24",
		"Fallback.BadOutApp":    "1.5.24",
		"Legacy.AddCmdApp":      "1.5.14",
	})

	agyOutput := "1.6.4\r\n"
	var agyErr error
	var probeCalls [][]string
	b.CommandRunner = func(_ context.Context, argv []string) (string, error) {
		cp := append([]string(nil), argv...)
		probeCalls = append(probeCalls, cp)
		switch argv[0] {
		case "agy":
			return agyOutput, agyErr
		case "fail-bin":
			return "", errors.New("executable not found")
		case "garbage-bin":
			return "no version number here\n", nil
		default:
			return "", errors.New("unexpected command")
		}
	}

	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewWingetPackageResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	buildVal := func(pkgID, ver, policy string, versionCmd []string) tftypes.Value {
		var verVal tftypes.Value
		if ver == "" {
			verVal = tftypes.NewValue(tftypes.String, nil)
		} else {
			verVal = tftypes.NewValue(tftypes.String, ver)
		}
		var cmdVal tftypes.Value
		if versionCmd == nil {
			cmdVal = tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, nil)
		} else {
			elems := make([]tftypes.Value, 0, len(versionCmd))
			for _, s := range versionCmd {
				elems = append(elems, tftypes.NewValue(tftypes.String, s))
			}
			cmdVal = tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, elems)
		}
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"package_id":            tftypes.NewValue(tftypes.String, pkgID),
			"version":               verVal,
			"version_policy":        tftypes.NewValue(tftypes.String, policy),
			"version_command":       cmdVal,
			"source":                tftypes.NewValue(tftypes.String, "winget"),
			"scope":                 tftypes.NewValue(tftypes.String, "user"),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, false),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"installed_version":     tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		})
	}

	getAttrStr := func(st tfsdk.State, key string) string {
		var m map[string]tftypes.Value
		_ = st.Raw.As(&m)
		var out string
		_ = m[key].As(&out)
		return out
	}

	// 1. Self-updated agy: winget list=1.5.14 < pinned=1.5.24, but real binary agy --version=1.6.4 >= 1.5.24
	// -> adopted, NO downgrade install, installed_version=1.6.4
	var crAgy resource.CreateResponse
	crAgy.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Google.AntigravityCLI", "1.5.24", "at_least", []string{"agy", "--version"})},
	}, &crAgy)
	if crAgy.Diagnostics.HasError() {
		t.Fatalf("Create agy failed: %v", crAgy.Diagnostics)
	}
	if wg.installCallCount() != 0 {
		t.Fatalf("must not downgrade self-updated agy (1.6.4 >= 1.5.24), got installCalls=%d", wg.installCallCount())
	}
	if got := getAttrStr(crAgy.State, "origin"); got != "adopted" {
		t.Fatalf("expected origin=adopted, got %q", got)
	}
	if got := getAttrStr(crAgy.State, "installed_version"); got != "1.6.4" {
		t.Fatalf("expected installed_version=1.6.4, got %q", got)
	}
	if len(probeCalls) != 1 || !reflect.DeepEqual(probeCalls[0], []string{"agy", "--version"}) {
		t.Fatalf("unexpected probeCalls: %v", probeCalls)
	}

	// 2. Second Read + ModifyPlan produces zero drift
	var readAgy resource.ReadResponse
	readAgy.State = crAgy.State
	r.Read(ctx, resource.ReadRequest{State: crAgy.State}, &readAgy)
	if readAgy.Diagnostics.HasError() {
		t.Fatalf("Read agy failed: %v", readAgy.Diagnostics)
	}
	if got := getAttrStr(readAgy.State, "installed_version"); got != "1.6.4" {
		t.Fatalf("expected Read installed_version=1.6.4, got %q", got)
	}
	var mpNoop resource.ModifyPlanResponse
	mpNoop.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Google.AntigravityCLI", "1.5.24", "at_least", []string{"agy", "--version"})}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: readAgy.State, Plan: mpNoop.Plan}, &mpNoop)
	if mpNoop.Diagnostics.HasError() {
		t.Fatalf("ModifyPlan agy noop failed: %v", mpNoop.Diagnostics)
	}
	var plannedNoop map[string]tftypes.Value
	_ = mpNoop.Plan.Raw.As(&plannedNoop)
	var plannedNoopVer string
	_ = plannedNoop["installed_version"].As(&plannedNoopVer)
	if !plannedNoop["installed_version"].IsKnown() || plannedNoopVer != "1.6.4" {
		t.Fatalf("expected ModifyPlan to keep installed_version=1.6.4 with zero diff, got known=%v val=%q", plannedNoop["installed_version"].IsKnown(), plannedNoopVer)
	}

	// 3. Further self-update to 1.7.0 -> Read + ModifyPlan preserves 1.7.0 with no downgrade
	agyOutput = "agy 1.7.0 (release)\n"
	var readAgy2 resource.ReadResponse
	readAgy2.State = readAgy.State
	r.Read(ctx, resource.ReadRequest{State: readAgy.State}, &readAgy2)
	if got := getAttrStr(readAgy2.State, "installed_version"); got != "1.7.0" {
		t.Fatalf("expected refreshed installed_version=1.7.0, got %q", got)
	}
	var mpSelfUpd resource.ModifyPlanResponse
	mpSelfUpd.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Google.AntigravityCLI", "1.5.24", "at_least", []string{"agy", "--version"})}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: readAgy2.State, Plan: mpSelfUpd.Plan}, &mpSelfUpd)
	var plannedSelf map[string]tftypes.Value
	_ = mpSelfUpd.Plan.Raw.As(&plannedSelf)
	var plannedSelfVer string
	_ = plannedSelf["installed_version"].As(&plannedSelfVer)
	if !plannedSelf["installed_version"].IsKnown() || plannedSelfVer != "1.7.0" {
		t.Fatalf("expected ModifyPlan to preserve 1.7.0 without downgrade, got known=%v val=%q", plannedSelf["installed_version"].IsKnown(), plannedSelfVer)
	}

	// 4. Raise pinned minimum version to 1.8.0 (> 1.7.0) -> ModifyPlan marks Unknown and Update installs 1.8.0
	var mpUpgrade resource.ModifyPlanResponse
	mpUpgrade.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Google.AntigravityCLI", "1.8.0", "at_least", []string{"agy", "--version"})}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: readAgy2.State, Plan: mpUpgrade.Plan}, &mpUpgrade)
	var plannedUp map[string]tftypes.Value
	_ = mpUpgrade.Plan.Raw.As(&plannedUp)
	if plannedUp["installed_version"].IsKnown() {
		t.Fatal("expected ModifyPlan to mark installed_version unknown when upgrading 1.7.0 -> 1.8.0")
	}
	agyOutput = "1.8.0\n"
	var updAgy resource.UpdateResponse
	updAgy.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{Plan: mpUpgrade.Plan, State: readAgy2.State}, &updAgy)
	if updAgy.Diagnostics.HasError() {
		t.Fatalf("Update agy failed: %v", updAgy.Diagnostics)
	}
	if wg.installCallCount() != 1 {
		t.Fatalf("expected 1 upgrade install call, got %d", wg.installCallCount())
	}
	if got := getAttrStr(updAgy.State, "installed_version"); got != "1.8.0" {
		t.Fatalf("expected installed_version=1.8.0 after upgrade, got %q", got)
	}

	// 5. Fallback to winget list when version_command fails or returns unparseable output
	var crFailCmd resource.CreateResponse
	crFailCmd.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Fallback.ErrApp", "1.5.24", "at_least", []string{"fail-bin", "--version"})},
	}, &crFailCmd)
	if crFailCmd.Diagnostics.HasError() {
		t.Fatalf("Create Fallback.ErrApp failed: %v", crFailCmd.Diagnostics)
	}
	if got := getAttrStr(crFailCmd.State, "installed_version"); got != "1.5.24" {
		t.Fatalf("expected fallback to winget list 1.5.24 on command error, got %q", got)
	}

	var crBadOut resource.CreateResponse
	crBadOut.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Fallback.BadOutApp", "1.5.24", "at_least", []string{"garbage-bin", "--version"})},
	}, &crBadOut)
	if crBadOut.Diagnostics.HasError() {
		t.Fatalf("Create Fallback.BadOutApp failed: %v", crBadOut.Diagnostics)
	}
	if got := getAttrStr(crBadOut.State, "installed_version"); got != "1.5.24" {
		t.Fatalf("expected fallback to winget list 1.5.24 on unparseable output, got %q", got)
	}

	// 6. Package absent in winget list -> must NOT run version_command before installing
	probesBefore := len(probeCalls)
	installsBefore := wg.installCallCount()
	var crAbsent resource.CreateResponse
	crAbsent.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Fresh.AbsentApp", "1.5.24", "at_least", []string{"fail-bin", "--version"})},
	}, &crAbsent)
	if crAbsent.Diagnostics.HasError() {
		t.Fatalf("Create Fresh.AbsentApp failed: %v", crAbsent.Diagnostics)
	}
	if wg.installCallCount() != installsBefore+1 {
		t.Fatalf("expected 1 install call for absent package, got %d", wg.installCallCount()-installsBefore)
	}
	// Only the post-install probe should have run (never pre-install when winget list reported absent).
	if len(probeCalls) != probesBefore+1 {
		t.Fatalf("expected only 1 post-install probe call, got %d", len(probeCalls)-probesBefore)
	}
	if got := getAttrStr(crAbsent.State, "installed_version"); got != "1.5.24" {
		t.Fatalf("expected fallback installed_version=1.5.24 after fresh install, got %q", got)
	}

	// 7. Existing state without version_command (installed_version=1.5.14) updated to add version_command=["agy","--version"]
	// -> must probe real binary (1.8.0) and NOT downgrade to 1.5.24!
	var crLegacy resource.CreateResponse
	crLegacy.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Legacy.AddCmdApp", "1.5.14", "at_least", nil)},
	}, &crLegacy)
	if crLegacy.Diagnostics.HasError() {
		t.Fatalf("Create Legacy.AddCmdApp failed: %v", crLegacy.Diagnostics)
	}
	installsBeforeLegacyUpd := wg.installCallCount()
	var updLegacy resource.UpdateResponse
	updLegacy.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{
		Plan:  tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("Legacy.AddCmdApp", "1.5.24", "at_least", []string{"agy", "--version"})},
		State: crLegacy.State,
	}, &updLegacy)
	if updLegacy.Diagnostics.HasError() {
		t.Fatalf("Update Legacy.AddCmdApp failed: %v", updLegacy.Diagnostics)
	}
	if wg.installCallCount() != installsBeforeLegacyUpd {
		t.Fatalf("expected 0 install calls when newly added version_command reports 1.8.0 >= 1.5.24, got %d", wg.installCallCount()-installsBeforeLegacyUpd)
	}
	if got := getAttrStr(updLegacy.State, "installed_version"); got != "1.8.0" {
		t.Fatalf("expected installed_version updated to 1.8.0, got %q", got)
	}

	// 8. Schema validator rejects empty list and blank executable
	cmdAttr := schemaResp.Schema.Attributes["version_command"].(schema.ListAttribute)
	emptyList, _ := types.ListValueFrom(ctx, types.StringType, []string{})
	blankExecList, _ := types.ListValueFrom(ctx, types.StringType, []string{"  ", "--version"})
	for _, badList := range []types.List{emptyList, blankExecList} {
		var valResp validator.ListResponse
		for _, v := range cmdAttr.Validators {
			v.ValidateList(ctx, validator.ListRequest{
				Path:        path.Root("version_command"),
				ConfigValue: badList,
			}, &valResp)
		}
		if !valResp.Diagnostics.HasError() {
			t.Fatalf("expected schema validator to reject version_command=%v", badList)
		}
	}
}

func TestReleaseBinarySharedDirSafeCoexistenceAndAdopted(t *testing.T) {
	ctx := context.Background()
	ccPagesV1Zip := makeZipBytes(t, map[string]string{
		"cc-pages.exe": "cc-pages-v1-binary",
		"README.md":    "should-not-pollute-shared-bin",
	})
	ccPagesV2Zip := makeZipBytes(t, map[string]string{
		"cc-pages.exe": "cc-pages-v2-binary",
		"LICENSE":      "should-not-pollute-shared-bin",
	})
	otherToolZip := makeZipBytes(t, map[string]string{
		"other-tool.exe": "other-tool-v1-binary",
	})
	hashV1 := backend.SHA256Hex(ccPagesV1Zip)
	hashV2 := backend.SHA256Hex(ccPagesV2Zip)
	hashOther := backend.SHA256Hex(otherToolZip)

	var fetchCount atomic.Int32
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		fetchCount.Add(1)
		switch r.URL.Path {
		case "/cc-pages-v1.zip":
			_, _ = w.Write(ccPagesV1Zip)
		case "/cc-pages-v2.zip":
			_, _ = w.Write(ccPagesV2Zip)
		case "/other-tool.zip":
			_, _ = w.Write(otherToolZip)
		default:
			http.NotFound(w, r)
		}
	}))
	defer srv.Close()

	b, _, _, _ := newTestBackend(nil, "", nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewReleaseBinaryResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	buildVal := func(name, ver, urlStr, hash, installDir string, sharedDir bool, expected []string) tftypes.Value {
		expVals := make([]tftypes.Value, 0, len(expected))
		for _, f := range expected {
			expVals = append(expVals, tftypes.NewValue(tftypes.String, f))
		}
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"name":                  tftypes.NewValue(tftypes.String, name),
			"version":               tftypes.NewValue(tftypes.String, ver),
			"url":                   tftypes.NewValue(tftypes.String, urlStr),
			"sha256":                tftypes.NewValue(tftypes.String, hash),
			"install_dir":           tftypes.NewValue(tftypes.String, installDir),
			"shared_dir":            tftypes.NewValue(tftypes.Bool, sharedDir),
			"archive_format":        tftypes.NewValue(tftypes.String, "zip"),
			"strip_prefix":          tftypes.NewValue(tftypes.String, ""),
			"symlink_policy":        tftypes.NewValue(tftypes.String, "reject"),
			"expected_files":        tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, expVals),
			"shim_dir":              tftypes.NewValue(tftypes.String, nil),
			"shim_name":             tftypes.NewValue(tftypes.String, nil),
			"shim_target":           tftypes.NewValue(tftypes.String, nil),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, false),
			"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"installed_sha256":      tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"deployed_files":        tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, tftypes.UnknownValue),
		})
	}

	// 1. ModifyPlan rejects shared_dir=true with empty expected_files
	tmpRoot := t.TempDir()
	var badMP resource.ModifyPlanResponse
	badMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("cc-pages", "0.2.0", srv.URL+"/cc-pages-v1.zip", hashV1, filepath.Join(tmpRoot, "empty"), true, []string{})}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{
		State: tfsdk.State{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)},
		Plan:  badMP.Plan,
	}, &badMP)
	if !badMP.Diagnostics.HasError() {
		t.Fatal("expected ModifyPlan error when shared_dir=true and expected_files is empty")
	}

	// 2. Pre-existing runner-deployed cc-pages.exe inside shared dotfiles/bin alongside sibling tools
	adoptedBin := filepath.Join(tmpRoot, "adopted-bin")
	if err := os.MkdirAll(adoptedBin, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(adoptedBin, "cc-pages.exe"), []byte("existing-running-cc-pages"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(adoptedBin, "sibling-tool.exe"), []byte("sibling-keep"), 0o755); err != nil {
		t.Fatal(err)
	}
	// Another tool's metadata already exists in the same shared dir; must not interfere with cc-pages adoption!
	if err := os.WriteFile(filepath.Join(adoptedBin, ".dotfiles-release-meta-other-tool.json"), []byte(`{"name":"other-tool"}`), 0o644); err != nil {
		t.Fatal(err)
	}

	var crAdopted resource.CreateResponse
	crAdopted.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("cc-pages", "0.2.0", srv.URL+"/cc-pages-v1.zip", hashV1, adoptedBin, true, []string{"cc-pages.exe"})},
	}, &crAdopted)
	if crAdopted.Diagnostics.HasError() {
		t.Fatalf("Create adopted shared_dir failed: %v", crAdopted.Diagnostics)
	}
	if fetchCount.Load() != 0 {
		t.Fatalf("adopted shared_dir binary must not download artifact, got fetchCount=%d", fetchCount.Load())
	}
	var adoptedState map[string]tftypes.Value
	_ = crAdopted.State.Raw.As(&adoptedState)
	var gotOrigin string
	_ = adoptedState["origin"].As(&gotOrigin)
	if gotOrigin != "adopted" {
		t.Fatalf("expected origin=adopted, got %q", gotOrigin)
	}
	var deployedVals []tftypes.Value
	_ = adoptedState["deployed_files"].As(&deployedVals)
	if len(deployedVals) != 1 {
		t.Fatalf("expected deployed_files to track only cc-pages.exe (not siblings), got %v", deployedVals)
	}

	// Adding another sibling file in shared dir must not cause Read drift
	if err := os.WriteFile(filepath.Join(adoptedBin, "new-sibling.exe"), []byte("extra"), 0o755); err != nil {
		t.Fatal(err)
	}
	var readAdopted resource.ReadResponse
	readAdopted.State = crAdopted.State
	r.Read(ctx, resource.ReadRequest{State: crAdopted.State}, &readAdopted)
	if readAdopted.Diagnostics.HasError() {
		t.Fatalf("Read adopted shared_dir failed: %v", readAdopted.Diagnostics)
	}
	if !readAdopted.State.Raw.Equal(crAdopted.State.Raw) {
		t.Fatalf("expected zero state drift on Read when sibling file is added to shared_dir:\nbefore=%v\nafter=%v", crAdopted.State.Raw, readAdopted.State.Raw)
	}

	// Delete of adopted shared_dir preserves everything
	var delAdopted resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: readAdopted.State}, &delAdopted)
	if delAdopted.Diagnostics.HasError() {
		t.Fatalf("Delete adopted shared_dir failed: %v", delAdopted.Diagnostics)
	}
	if got, err := os.ReadFile(filepath.Join(adoptedBin, "cc-pages.exe")); err != nil || string(got) != "existing-running-cc-pages" {
		t.Fatalf("adopted cc-pages.exe must remain untouched, got %q err=%v", string(got), err)
	}
	if _, err := os.Stat(filepath.Join(adoptedBin, "sibling-tool.exe")); err != nil {
		t.Fatalf("sibling-tool.exe must remain untouched: %v", err)
	}

	// 3. Fresh Create + Coexistence of 2 tools + Update + Delete in shared dir (installed)
	sharedBin := filepath.Join(tmpRoot, "shared-bin")
	if err := os.MkdirAll(sharedBin, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(sharedBin, "pjp-like.exe"), []byte("unmanaged-sibling"), 0o755); err != nil {
		t.Fatal(err)
	}

	var crCC resource.CreateResponse
	crCC.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("cc-pages", "0.2.0", srv.URL+"/cc-pages-v1.zip", hashV1, sharedBin, true, []string{"cc-pages.exe"})},
	}, &crCC)
	if crCC.Diagnostics.HasError() {
		t.Fatalf("Create installed shared cc-pages failed: %v", crCC.Diagnostics)
	}
	if got, err := os.ReadFile(filepath.Join(sharedBin, "cc-pages.exe")); err != nil || string(got) != "cc-pages-v1-binary" {
		t.Fatalf("expected cc-pages v1 deployed, got %q err=%v", string(got), err)
	}
	if _, err := os.Stat(filepath.Join(sharedBin, "README.md")); !os.IsNotExist(err) {
		t.Fatal("shared_dir mode must not deploy non-expected files like README.md into shared bin")
	}
	if _, err := os.Stat(filepath.Join(sharedBin, ".dotfiles-release-meta-cc-pages.json")); err != nil {
		t.Fatalf("expected per-tool metadata .dotfiles-release-meta-cc-pages.json: %v", err)
	}
	if got, err := os.ReadFile(filepath.Join(sharedBin, "pjp-like.exe")); err != nil || string(got) != "unmanaged-sibling" {
		t.Fatalf("unmanaged sibling tool must remain intact, got %q err=%v", string(got), err)
	}

	// Coexisting second release_binary in the same shared dir
	var crOther resource.CreateResponse
	crOther.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("other-tool", "1.0.0", srv.URL+"/other-tool.zip", hashOther, sharedBin, true, []string{"other-tool.exe"})},
	}, &crOther)
	if crOther.Diagnostics.HasError() {
		t.Fatalf("Create coexisting other-tool failed: %v", crOther.Diagnostics)
	}
	if _, err := os.Stat(filepath.Join(sharedBin, ".dotfiles-release-meta-other-tool.json")); err != nil {
		t.Fatalf("expected distinct metadata for other-tool: %v", err)
	}

	// Update cc-pages to v2 -> only cc-pages.exe and its metadata change; siblings stay untouched
	var updCC resource.UpdateResponse
	updCC.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{
		Plan:  tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("cc-pages", "0.3.0", srv.URL+"/cc-pages-v2.zip", hashV2, sharedBin, true, []string{"cc-pages.exe"})},
		State: crCC.State,
	}, &updCC)
	if updCC.Diagnostics.HasError() {
		t.Fatalf("Update shared cc-pages failed: %v", updCC.Diagnostics)
	}
	if got, err := os.ReadFile(filepath.Join(sharedBin, "cc-pages.exe")); err != nil || string(got) != "cc-pages-v2-binary" {
		t.Fatalf("expected cc-pages v2 deployed, got %q err=%v", string(got), err)
	}
	if _, err := os.Stat(filepath.Join(sharedBin, "LICENSE")); !os.IsNotExist(err) {
		t.Fatal("shared_dir Update must not deploy non-expected LICENSE")
	}
	if got, err := os.ReadFile(filepath.Join(sharedBin, "other-tool.exe")); err != nil || string(got) != "other-tool-v1-binary" {
		t.Fatalf("other-tool.exe must remain intact on cc-pages update, got %q err=%v", string(got), err)
	}

	// Delete cc-pages (origin=installed) -> removes ONLY cc-pages.exe and .dotfiles-release-meta-cc-pages.json;
	// sharedBin directory, pjp-like.exe, other-tool.exe, and other-tool metadata MUST survive!
	var delCC resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: updCC.State}, &delCC)
	if delCC.Diagnostics.HasError() {
		t.Fatalf("Delete installed shared cc-pages failed: %v", delCC.Diagnostics)
	}
	if _, err := os.Stat(filepath.Join(sharedBin, "cc-pages.exe")); !os.IsNotExist(err) {
		t.Fatal("expected cc-pages.exe deleted")
	}
	if _, err := os.Stat(filepath.Join(sharedBin, ".dotfiles-release-meta-cc-pages.json")); !os.IsNotExist(err) {
		t.Fatal("expected .dotfiles-release-meta-cc-pages.json deleted")
	}
	for _, mustKeep := range []string{"pjp-like.exe", "other-tool.exe", ".dotfiles-release-meta-other-tool.json"} {
		if _, err := os.Stat(filepath.Join(sharedBin, mustKeep)); err != nil {
			t.Fatalf("shared_dir Delete must preserve %s: %v", mustKeep, err)
		}
	}
}

func TestScheduledTaskCcPagesAlignmentRootPathSIDAndResidentSettings(t *testing.T) {
	ctx := context.Background()
	const testSID = "S-1-5-21-1000-2000-3000-1001"
	const ccPagesDesc = "cc-pages serve (dotfiles の runner の手順 cc-pages が置く。win/README.md の「cc-pages」)"
	const ccPagesArgs = `--headless "C:\Users\example\AppData\Local\dotfiles\bin\cc-pages.exe" serve`

	// Simulate existing win/runner task at root "\" with SID suffix and uppercase C:\WINDOWS execute path.
	runnerTask := backend.ScheduledTaskSpec{
		TaskName:                 "cc-pages-serve-" + testSID,
		TaskPath:                 `\`,
		Execute:                  `C:\WINDOWS\System32\conhost.exe`,
		Arguments:                ccPagesArgs,
		TriggerType:              backend.TriggerLogonAndInterval,
		IntervalMinutes:          1,
		Description:              ccPagesDesc,
		Enabled:                  true,
		MultipleInstances:        "IgnoreNew",
		ExecutionTimeLimit:       "PT0S",
		Hidden:                   true,
		Priority:                 5,
		DisallowStartOnBatteries: false,
		StopIfGoingOnBatteries:   false,
	}

	b, _, _, taskClient := newPhase2TestBackend(nil, nil, []backend.ScheduledTaskSpec{runnerTask})
	b.CurrentUserSID = func() (string, error) { return testSID, nil }
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewScheduledTaskResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	buildVal := func(taskName string, appendSID bool, taskPath, execute, args, trigger string, interval int64, multi, limit string, hidden bool, priority int64, allowBat, dontStopBat bool, desc string) tftypes.Value {
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                              tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"task_name":                       tftypes.NewValue(tftypes.String, taskName),
			"append_user_sid":                 tftypes.NewValue(tftypes.Bool, appendSID),
			"resolved_task_name":              tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"task_path":                       tftypes.NewValue(tftypes.String, taskPath),
			"execute":                         tftypes.NewValue(tftypes.String, execute),
			"arguments":                       tftypes.NewValue(tftypes.String, args),
			"working_dir":                     tftypes.NewValue(tftypes.String, ""),
			"trigger_type":                    tftypes.NewValue(tftypes.String, trigger),
			"daily_time":                      tftypes.NewValue(tftypes.String, ""),
			"interval_minutes":                tftypes.NewValue(tftypes.Number, interval),
			"multiple_instances":              tftypes.NewValue(tftypes.String, multi),
			"execution_time_limit":            tftypes.NewValue(tftypes.String, limit),
			"hidden":                          tftypes.NewValue(tftypes.Bool, hidden),
			"priority":                        tftypes.NewValue(tftypes.Number, priority),
			"allow_start_if_on_batteries":     tftypes.NewValue(tftypes.Bool, allowBat),
			"dont_stop_if_going_on_batteries": tftypes.NewValue(tftypes.Bool, dontStopBat),
			"description":                     tftypes.NewValue(tftypes.String, desc),
			"enabled":                         tftypes.NewValue(tftypes.Bool, true),
			"force_destroy_adopted":           tftypes.NewValue(tftypes.Bool, false),
			"origin":                          tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"last_applied_spec_sha256":        tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"current_spec_sha256":             tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		})
	}

	ccPlanVal := buildVal("cc-pages-serve", true, `\`, `C:\Windows\System32\conhost.exe`, ccPagesArgs, backend.TriggerLogonAndInterval, 1, "IgnoreNew", "PT0S", true, 5, true, true, ccPagesDesc)

	// 1. ModifyPlan + Create adopts existing win/runner task with zero conflict and zero Upsert calls
	var mpCreate resource.ModifyPlanResponse
	mpCreate.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: ccPlanVal}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{
		State: tfsdk.State{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)},
		Plan:  mpCreate.Plan,
	}, &mpCreate)
	if mpCreate.Diagnostics.HasError() {
		t.Fatalf("ModifyPlan for adopting cc-pages task failed: %v", mpCreate.Diagnostics)
	}

	var crAdopted resource.CreateResponse
	crAdopted.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: mpCreate.Plan}, &crAdopted)
	if crAdopted.Diagnostics.HasError() {
		t.Fatalf("Create adopted cc-pages task failed: %v", crAdopted.Diagnostics)
	}
	if len(taskClient.UpsertCalls) != 0 {
		t.Fatalf("expected 0 Upsert calls when adopting matching cc-pages task, got %d", len(taskClient.UpsertCalls))
	}

	var stMap map[string]tftypes.Value
	_ = crAdopted.State.Raw.As(&stMap)
	var gotID, gotOrigin, gotResolved string
	_ = stMap["id"].As(&gotID)
	_ = stMap["origin"].As(&gotOrigin)
	_ = stMap["resolved_task_name"].As(&gotResolved)
	if gotID != `\cc-pages-serve-`+testSID || gotOrigin != "adopted" || gotResolved != "cc-pages-serve-"+testSID {
		t.Fatalf("unexpected adopted state: id=%q origin=%q resolved=%q", gotID, gotOrigin, gotResolved)
	}

	// 2. Second Read + ModifyPlan produces zero diff
	var readResp resource.ReadResponse
	readResp.State = crAdopted.State
	r.Read(ctx, resource.ReadRequest{State: crAdopted.State}, &readResp)
	if readResp.Diagnostics.HasError() {
		t.Fatalf("Read adopted cc-pages task failed: %v", readResp.Diagnostics)
	}
	var mpSecond resource.ModifyPlanResponse
	mpSecond.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: ccPlanVal}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: readResp.State, Plan: mpSecond.Plan}, &mpSecond)
	if mpSecond.Diagnostics.HasError() {
		t.Fatalf("second ModifyPlan failed: %v", mpSecond.Diagnostics)
	}
	if !mpSecond.Plan.Raw.Equal(readResp.State.Raw) {
		t.Fatalf("expected zero diff on second ModifyPlan:\nplan=%v\nstate=%v", mpSecond.Plan.Raw, readResp.State.Raw)
	}

	// 3. Switching append_user_sid triggers RequiresReplace on append_user_sid
	noSIDVal := buildVal("cc-pages-serve", false, `\`, `C:\Windows\System32\conhost.exe`, ccPagesArgs, backend.TriggerLogonAndInterval, 1, "IgnoreNew", "PT0S", true, 5, true, true, ccPagesDesc)
	var mpToggleSID resource.ModifyPlanResponse
	mpToggleSID.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: noSIDVal}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: readResp.State, Plan: mpToggleSID.Plan}, &mpToggleSID)
	if mpToggleSID.Diagnostics.HasError() {
		t.Fatalf("ModifyPlan toggling append_user_sid failed: %v", mpToggleSID.Diagnostics)
	}
	if len(mpToggleSID.RequiresReplace) != 1 || !mpToggleSID.RequiresReplace[0].Equal(path.Root("append_user_sid")) {
		t.Fatalf("expected RequiresReplace on append_user_sid, got %v", mpToggleSID.RequiresReplace)
	}

	// 4. Fresh creation of a new SID-suffixed resident task registers full spec via Upsert
	freshPlan := buildVal("demo-daemon", true, `\`, `C:\Windows\System32\conhost.exe`, `--headless "C:\Tools\demo.exe" serve`, backend.TriggerLogonAndInterval, 1, "IgnoreNew", "PT0S", true, 5, true, true, "demo daemon")
	var crFresh resource.CreateResponse
	crFresh.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: freshPlan}}, &crFresh)
	if crFresh.Diagnostics.HasError() {
		t.Fatalf("Create fresh SID task failed: %v", crFresh.Diagnostics)
	}
	if len(taskClient.UpsertCalls) != 1 {
		t.Fatalf("expected 1 Upsert call, got %d", len(taskClient.UpsertCalls))
	}
	up := taskClient.UpsertCalls[0]
	if up.TaskPath != `\` || up.TaskName != "demo-daemon-"+testSID || up.TriggerType != backend.TriggerLogonAndInterval || up.IntervalMinutes != 1 || up.MultipleInstances != "IgnoreNew" || up.ExecutionTimeLimit != "PT0S" || !up.Hidden || up.Priority != 5 || up.DisallowStartOnBatteries || up.StopIfGoingOnBatteries {
		t.Fatalf("unexpected Upsert spec: %+v", up)
	}

	// 5. Out-of-band GUI drift in resident setting (Priority changed 5 -> 7) triggers [DOTFILES_CONFLICT_3WAY]
	drifted := up
	drifted.Priority = 7
	taskClient.SetDirect(drifted)
	updatedFresh := buildVal("demo-daemon", true, `\`, `C:\Windows\System32\conhost.exe`, `--headless "C:\Tools\demo.exe" serve`, backend.TriggerLogonAndInterval, 2, "IgnoreNew", "PT0S", true, 5, true, true, "demo daemon")
	var mpConflict resource.ModifyPlanResponse
	mpConflict.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: updatedFresh}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: crFresh.State, Plan: mpConflict.Plan}, &mpConflict)
	if !mpConflict.Diagnostics.HasError() || !strings.Contains(mpConflict.Diagnostics[0].Summary(), backend.ConflictMarker) {
		t.Fatalf("expected 3-way conflict on resident setting drift, got %v", mpConflict.Diagnostics)
	}

	// 6. Schema validator rejects out-of-range priority (0 and 11)
	prioAttr := schemaResp.Schema.Attributes["priority"].(schema.Int64Attribute)
	for _, badPrio := range []int64{0, 11, -1} {
		var pvResp validator.Int64Response
		for _, v := range prioAttr.Validators {
			v.ValidateInt64(ctx, validator.Int64Request{
				Path:        path.Root("priority"),
				ConfigValue: types.Int64Value(badPrio),
			}, &pvResp)
		}
		if !pvResp.Diagnostics.HasError() {
			t.Fatalf("expected schema validator to reject priority=%d", badPrio)
		}
	}
}

// TestAccAgyAndCcPagesAlignment runs end-to-end acceptance tests for agy version_command,
// shared_dir release_binary, and SID-suffixed resident scheduled_task when TF_ACC=1.
func TestAccAgyAndCcPagesAlignment(t *testing.T) {
	const testSID = "S-1-5-21-1000-2000-3000-1001"
	const ccPagesDesc = "cc-pages serve (dotfiles の runner の手順 cc-pages が置く。win/README.md の「cc-pages」)"

	tmpDir := t.TempDir()
	sharedBin := filepath.Join(tmpDir, "dotfiles", "bin")
	if err := os.MkdirAll(sharedBin, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(sharedBin, "cc-pages.exe"), []byte("existing-cc-pages"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(sharedBin, "sibling.exe"), []byte("keep-sibling"), 0o755); err != nil {
		t.Fatal(err)
	}

	zipBytes := makeZipBytes(t, map[string]string{"cc-pages.exe": "zip-cc-pages"})
	zipHash := backend.SHA256Hex(zipBytes)
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		_, _ = w.Write(zipBytes)
	}))
	defer srv.Close()

	sharedBinSlash := filepath.ToSlash(sharedBin)
	ccArgs := fmt.Sprintf(`--headless "%s/cc-pages.exe" serve`, sharedBinSlash)

	b, _, _, _ := newPhase2TestBackend(nil, nil, []backend.ScheduledTaskSpec{
		{
			TaskName:           "cc-pages-serve-" + testSID,
			TaskPath:           `\`,
			Execute:            `C:\WINDOWS\System32\conhost.exe`,
			Arguments:          ccArgs,
			TriggerType:        backend.TriggerLogonAndInterval,
			IntervalMinutes:    1,
			Description:        ccPagesDesc,
			Enabled:            true,
			MultipleInstances:  "IgnoreNew",
			ExecutionTimeLimit: "PT0S",
			Hidden:             true,
			Priority:           5,
		},
	})
	b.Winget = newFakeWinget(map[string]string{"Google.AntigravityCLI": "1.5.14"})
	b.CurrentUserSID = func() (string, error) { return testSID, nil }
	b.CommandRunner = func(_ context.Context, argv []string) (string, error) {
		if len(argv) >= 2 && argv[0] == "agy" && argv[1] == "--version" {
			return "1.6.4\n", nil
		}
		return "", errors.New("unexpected command")
	}

	factories := map[string]func() (tfprotov6.ProviderServer, error){
		"windotfiles": providerserver.NewProtocol6WithError(provider.NewWithBackend("test", b)()),
	}

	config := fmt.Sprintf(`
resource "windotfiles_winget_package" "agy" {
  package_id      = "Google.AntigravityCLI"
  version         = "1.5.24"
  version_policy  = "at_least"
  version_command = ["agy", "--version"]
  source          = "winget"
  scope           = "user"
}

resource "windotfiles_release_binary" "cc_pages" {
  name           = "cc-pages"
  version        = "0.2.0"
  url            = %q
  sha256         = %q
  install_dir    = %q
  shared_dir     = true
  archive_format = "zip"
  expected_files = ["cc-pages.exe"]
}

resource "windotfiles_scheduled_task" "cc_pages" {
  task_name                       = "cc-pages-serve"
  append_user_sid                 = true
  task_path                       = "\\"
  execute                         = "C:\\Windows\\System32\\conhost.exe"
  arguments                       = %q
  trigger_type                    = "logon_and_interval"
  interval_minutes                = 1
  multiple_instances              = "IgnoreNew"
  execution_time_limit            = "PT0S"
  hidden                          = true
  priority                        = 5
  allow_start_if_on_batteries     = true
  dont_stop_if_going_on_batteries = true
  description                     = %q
  enabled                         = true
}
`, srv.URL+"/cc-pages.zip", zipHash, sharedBinSlash, ccArgs, ccPagesDesc)

	accresource.Test(t, accresource.TestCase{
		ProtoV6ProviderFactories: factories,
		Steps: []accresource.TestStep{
			{
				Config: config,
				Check: accresource.ComposeAggregateTestCheckFunc(
					accresource.TestCheckResourceAttr("windotfiles_winget_package.agy", "origin", "adopted"),
					accresource.TestCheckResourceAttr("windotfiles_winget_package.agy", "installed_version", "1.6.4"),
					accresource.TestCheckResourceAttr("windotfiles_release_binary.cc_pages", "origin", "adopted"),
					accresource.TestCheckResourceAttr("windotfiles_release_binary.cc_pages", "shared_dir", "true"),
					accresource.TestCheckResourceAttr("windotfiles_scheduled_task.cc_pages", "origin", "adopted"),
					accresource.TestCheckResourceAttr("windotfiles_scheduled_task.cc_pages", "resolved_task_name", "cc-pages-serve-"+testSID),
				),
			},
			// Second plan must have zero diff!
			{
				Config:   config,
				PlanOnly: true,
			},
		},
	})
}
