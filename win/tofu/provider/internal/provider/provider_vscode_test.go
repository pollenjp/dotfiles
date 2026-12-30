package provider_test

import (
	"context"
	"net/http"
	"reflect"
	"regexp"
	"strings"
	"testing"
	"time"

	"github.com/hashicorp/terraform-plugin-framework/diag"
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

func newVSCodeTestBackend(initial map[string]string) (*backend.Backend, *backend.MemoryVSCodeClient) {
	vc := backend.NewMemoryVSCodeClient(initial)
	b := &backend.Backend{
		Env:        backend.NewMemoryEnvStore(nil),
		Path:       backend.NewMemoryPathStore(backend.RawPath{Kind: "ExpandString"}),
		Winget:     newFakeWinget(nil),
		VSCode:     vc,
		HTTPClient: http.DefaultClient,
		Now:        func() time.Time { return time.Date(2026, 12, 30, 10, 0, 0, 0, time.UTC) },
	}
	return b, vc
}

func warningsText(diags diag.Diagnostics) string {
	var parts []string
	for _, w := range diags.Warnings() {
		parts = append(parts, w.Summary()+"\n"+w.Detail())
	}
	return strings.Join(parts, "\n---\n")
}

func TestVSCodeExtensionsLifecycleMultiPassPruneAndDiagnostics(t *testing.T) {
	ctx := context.Background()
	// Initial machine state:
	// - golang.go at old version 0.45.0 (needs update to 0.46.1)
	// - example.dep-a/b/c/d are unmanaged with a 4-level dependency chain:
	//   dep-d -> dep-c -> dep-b -> dep-a (alphabetically worst-case order: a, b, c, d!)
	b, vc := newVSCodeTestBackend(map[string]string{
		"Golang.Go":     "0.45.0",
		"example.dep-a": "1.0.0",
		"example.dep-b": "2.0.0",
		"example.dep-c": "3.0.0",
		"example.dep-d": "4.0.0",
	})
	vc.Dependencies = map[string][]string{
		"example.dep-d": {"example.dep-c"},
		"example.dep-c": {"example.dep-b"},
		"example.dep-b": {"example.dep-a"},
	}

	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewVSCodeExtensionsResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	buildVal := func(exts map[string]string, prune bool, codeCmd *string) tftypes.Value {
		extVals := make(map[string]tftypes.Value, len(exts))
		for k, v := range exts {
			extVals[k] = tftypes.NewValue(tftypes.String, v)
		}
		var cmdVal tftypes.Value
		if codeCmd == nil {
			cmdVal = tftypes.NewValue(tftypes.String, nil)
		} else {
			cmdVal = tftypes.NewValue(tftypes.String, *codeCmd)
		}
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                   tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"extensions":           tftypes.NewValue(tftypes.Map{ElementType: tftypes.String}, extVals),
			"prune_unmanaged":      tftypes.NewValue(tftypes.Bool, prune),
			"code_command":         cmdVal,
			"installed_extensions": tftypes.NewValue(tftypes.Map{ElementType: tftypes.String}, tftypes.UnknownValue),
			"unmanaged_extensions": tftypes.NewValue(tftypes.Map{ElementType: tftypes.String}, tftypes.UnknownValue),
		})
	}

	readMapAttr := func(raw tftypes.Value, attr string) map[string]string {
		var top map[string]tftypes.Value
		if err := raw.As(&top); err != nil {
			t.Fatalf("unpack top: %v", err)
		}
		var inner map[string]tftypes.Value
		if err := top[attr].As(&inner); err != nil {
			t.Fatalf("unpack %s: %v", attr, err)
		}
		out := make(map[string]string, len(inner))
		for k, v := range inner {
			var s string
			_ = v.As(&s)
			out[k] = s
		}
		return out
	}

	desired := map[string]string{
		"Golang.Go":           "0.46.1",
		"hashicorp.terraform": "2.34.3",
	}

	// 1. Create ModifyPlan warns about all 4 unmanaged extensions and plans unmanaged_extensions = {}
	var mpCreate resource.ModifyPlanResponse
	mpCreate.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(desired, true, nil)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{
		State: tfsdk.State{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)},
		Plan:  mpCreate.Plan,
	}, &mpCreate)
	if mpCreate.Diagnostics.HasError() {
		t.Fatalf("Create ModifyPlan failed: %v", mpCreate.Diagnostics)
	}
	planWarn := warningsText(mpCreate.Diagnostics)
	for _, want := range []string{"4 件", "example.dep-a@1.0.0", "example.dep-b@2.0.0", "example.dep-c@3.0.0", "example.dep-d@4.0.0"} {
		if !strings.Contains(planWarn, want) {
			t.Fatalf("expected create plan warning to contain %q, got:\n%s", want, planWarn)
		}
	}
	if got := readMapAttr(mpCreate.Plan.Raw, "unmanaged_extensions"); len(got) != 0 {
		t.Fatalf("expected planned unmanaged_extensions empty, got %#v", got)
	}

	// 2. Create installs golang.go@0.46.1 and hashicorp.terraform@2.34.3 in ascending order,
	//    prunes 4-level dependency chain across 4 passes, and emits Warning listing removed extensions.
	var crResp resource.CreateResponse
	crResp.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{Plan: mpCreate.Plan}, &crResp)
	if crResp.Diagnostics.HasError() {
		t.Fatalf("Create failed: %v", crResp.Diagnostics)
	}
	wantInstalls := []string{"golang.go@0.46.1", "hashicorp.terraform@2.34.3"}
	if !reflect.DeepEqual(vc.InstallCalls, wantInstalls) {
		t.Fatalf("install order mismatch: got %v want %v", vc.InstallCalls, wantInstalls)
	}
	applyWarn := warningsText(crResp.Diagnostics)
	for _, want := range []string{"4 件", "example.dep-a@1.0.0", "example.dep-b@2.0.0", "example.dep-c@3.0.0", "example.dep-d@4.0.0"} {
		if !strings.Contains(applyWarn, want) {
			t.Fatalf("expected create apply warning to contain %q, got:\n%s", want, applyWarn)
		}
	}
	wantSnap := map[string]string{
		"golang.go":           "0.46.1",
		"hashicorp.terraform": "2.34.3",
	}
	if !reflect.DeepEqual(vc.Snapshot(), wantSnap) {
		t.Fatalf("final installed snapshot mismatch: got %#v want %#v", vc.Snapshot(), wantSnap)
	}
	if got := readMapAttr(crResp.State.Raw, "installed_extensions"); !reflect.DeepEqual(got, wantSnap) {
		t.Fatalf("state installed_extensions mismatch: got %#v want %#v", got, wantSnap)
	}
	if got := readMapAttr(crResp.State.Raw, "unmanaged_extensions"); len(got) != 0 {
		t.Fatalf("state unmanaged_extensions should be empty, got %#v", got)
	}

	// 3. Subsequent Read + ModifyPlan with same config (including mixed-case key) has ZERO diff and ZERO warnings.
	var readClean resource.ReadResponse
	readClean.State = crResp.State
	r.Read(ctx, resource.ReadRequest{State: crResp.State}, &readClean)
	if readClean.Diagnostics.HasError() {
		t.Fatalf("Read failed: %v", readClean.Diagnostics)
	}
	var mpClean resource.ModifyPlanResponse
	mpClean.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(desired, true, nil)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: readClean.State, Plan: mpClean.Plan}, &mpClean)
	if mpClean.Diagnostics.HasError() {
		t.Fatalf("Clean ModifyPlan failed: %v", mpClean.Diagnostics)
	}
	if len(mpClean.Diagnostics.Warnings()) != 0 {
		t.Fatalf("expected 0 warnings on clean plan, got %v", mpClean.Diagnostics.Warnings())
	}
	if !mpClean.Plan.Raw.Equal(readClean.State.Raw) {
		t.Fatalf("expected zero diff on clean plan:\nplan=%v\nstate=%v", mpClean.Plan.Raw, readClean.State.Raw)
	}

	// 4. Out-of-band rogue extension added -> Read captures it -> ModifyPlan warns & plans unmanaged -> {} -> Update prunes it.
	vc.SetDirect("Example.Rogue", "9.9.9")
	var readRogue resource.ReadResponse
	readRogue.State = readClean.State
	r.Read(ctx, resource.ReadRequest{State: readClean.State}, &readRogue)
	if got := readMapAttr(readRogue.State.Raw, "unmanaged_extensions"); !reflect.DeepEqual(got, map[string]string{"example.rogue": "9.9.9"}) {
		t.Fatalf("expected rogue in state unmanaged_extensions, got %#v", got)
	}

	var mpRogue resource.ModifyPlanResponse
	mpRogue.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(desired, true, nil)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: readRogue.State, Plan: mpRogue.Plan}, &mpRogue)
	if mpRogue.Diagnostics.HasError() {
		t.Fatalf("Rogue ModifyPlan failed: %v", mpRogue.Diagnostics)
	}
	if !strings.Contains(warningsText(mpRogue.Diagnostics), "example.rogue@9.9.9") {
		t.Fatalf("expected rogue extension in plan warning, got:\n%s", warningsText(mpRogue.Diagnostics))
	}
	if got := readMapAttr(mpRogue.Plan.Raw, "unmanaged_extensions"); len(got) != 0 {
		t.Fatalf("expected unmanaged_extensions planned to {}, got %#v", got)
	}

	var updRogue resource.UpdateResponse
	updRogue.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{Plan: mpRogue.Plan, State: readRogue.State}, &updRogue)
	if updRogue.Diagnostics.HasError() {
		t.Fatalf("Update rogue failed: %v", updRogue.Diagnostics)
	}
	if !strings.Contains(warningsText(updRogue.Diagnostics), "example.rogue@9.9.9") {
		t.Fatalf("expected removed rogue extension in update warning, got:\n%s", warningsText(updRogue.Diagnostics))
	}
	if !reflect.DeepEqual(vc.Snapshot(), wantSnap) {
		t.Fatalf("expected rogue pruned, got %#v", vc.Snapshot())
	}

	// 5. Removing hashicorp.terraform from config -> ModifyPlan warns about hashicorp.terraform@2.34.3
	//    even though Read classified it as installed_extensions before config changed!
	shrunk := map[string]string{"golang.go": "0.46.1"}
	var mpShrink resource.ModifyPlanResponse
	mpShrink.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal(shrunk, true, nil)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: updRogue.State, Plan: mpShrink.Plan}, &mpShrink)
	if mpShrink.Diagnostics.HasError() {
		t.Fatalf("Shrink ModifyPlan failed: %v", mpShrink.Diagnostics)
	}
	if !strings.Contains(warningsText(mpShrink.Diagnostics), "hashicorp.terraform@2.34.3") {
		t.Fatalf("expected config-removed extension in plan warning, got:\n%s", warningsText(mpShrink.Diagnostics))
	}
	var updShrink resource.UpdateResponse
	updShrink.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{Plan: mpShrink.Plan, State: updRogue.State}, &updShrink)
	if updShrink.Diagnostics.HasError() {
		t.Fatalf("Shrink Update failed: %v", updShrink.Diagnostics)
	}
	if !strings.Contains(warningsText(updShrink.Diagnostics), "hashicorp.terraform@2.34.3") {
		t.Fatalf("expected config-removed extension in update warning, got:\n%s", warningsText(updShrink.Diagnostics))
	}
	if !reflect.DeepEqual(vc.Snapshot(), shrunk) {
		t.Fatalf("expected shrunk snapshot, got %#v", vc.Snapshot())
	}

	// 6. Delete (ModifyPlan + Delete) protects extensions and never calls Uninstall.
	uninstallsBeforeDelete := len(vc.UninstallCalls)
	var mpDestroy resource.ModifyPlanResponse
	mpDestroy.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: updShrink.State, Plan: mpDestroy.Plan}, &mpDestroy)
	if mpDestroy.Diagnostics.HasError() || len(mpDestroy.Diagnostics.Warnings()) == 0 {
		t.Fatalf("expected destroy ModifyPlan warning without error, got %v", mpDestroy.Diagnostics)
	}
	var delResp resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: updShrink.State}, &delResp)
	if delResp.Diagnostics.HasError() || len(delResp.Diagnostics.Warnings()) == 0 {
		t.Fatalf("expected Delete warning without error, got %v", delResp.Diagnostics)
	}
	if len(vc.UninstallCalls) != uninstallsBeforeDelete {
		t.Fatalf("Delete must not uninstall extensions, got extra uninstall calls: %v", vc.UninstallCalls[uninstallsBeforeDelete:])
	}
	if !reflect.DeepEqual(vc.Snapshot(), shrunk) {
		t.Fatalf("extensions must remain intact after Delete, got %#v", vc.Snapshot())
	}
}

func TestVSCodeExtensionsPruneFalseAndResidualErrorAndNotFound(t *testing.T) {
	ctx := context.Background()

	// 1. prune_unmanaged = false preserves unmanaged extensions with no warnings and no drift.
	b1, vc1 := newVSCodeTestBackend(map[string]string{
		"golang.go":     "0.46.1",
		"example.extra": "1.0.0",
	})
	r1 := provider.NewVSCodeExtensionsResource()
	sc1 := configureResource(t, r1, &provider.ProviderConfig{Backend: b1})
	mp1 := r1.(resource.ResourceWithModifyPlan)

	makePlan := func(sc resource.SchemaResponse, exts map[string]string, prune bool) tftypes.Value {
		extVals := make(map[string]tftypes.Value, len(exts))
		for k, v := range exts {
			extVals[k] = tftypes.NewValue(tftypes.String, v)
		}
		return tftypes.NewValue(sc.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                   tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"extensions":           tftypes.NewValue(tftypes.Map{ElementType: tftypes.String}, extVals),
			"prune_unmanaged":      tftypes.NewValue(tftypes.Bool, prune),
			"code_command":         tftypes.NewValue(tftypes.String, nil),
			"installed_extensions": tftypes.NewValue(tftypes.Map{ElementType: tftypes.String}, tftypes.UnknownValue),
			"unmanaged_extensions": tftypes.NewValue(tftypes.Map{ElementType: tftypes.String}, tftypes.UnknownValue),
		})
	}

	var cr1 resource.CreateResponse
	cr1.State = tfsdk.State{Schema: sc1.Schema}
	r1.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: sc1.Schema, Raw: makePlan(sc1, map[string]string{"golang.go": "0.46.1"}, false)},
	}, &cr1)
	if cr1.Diagnostics.HasError() || len(cr1.Diagnostics.Warnings()) != 0 {
		t.Fatalf("expected clean create with prune_unmanaged=false, got %v", cr1.Diagnostics)
	}
	if len(vc1.UninstallCalls) != 0 {
		t.Fatalf("prune_unmanaged=false must not uninstall, got %v", vc1.UninstallCalls)
	}

	// ModifyPlan after Create with prune_unmanaged=false must have zero diff.
	var mpNoop resource.ModifyPlanResponse
	mpNoop.Plan = tfsdk.Plan{Schema: sc1.Schema, Raw: makePlan(sc1, map[string]string{"golang.go": "0.46.1"}, false)}
	mp1.ModifyPlan(ctx, resource.ModifyPlanRequest{State: cr1.State, Plan: mpNoop.Plan}, &mpNoop)
	if mpNoop.Diagnostics.HasError() || !mpNoop.Plan.Raw.Equal(cr1.State.Raw) {
		t.Fatalf("expected zero diff with prune_unmanaged=false, diags=%v plan=%v state=%v", mpNoop.Diagnostics, mpNoop.Plan.Raw, cr1.State.Raw)
	}

	// 2. Unmanaged extension blocked by a managed dependency -> returns Error while still warning about removed ones.
	b2, vc2 := newVSCodeTestBackend(map[string]string{
		"example.managed":   "1.0.0",
		"example.required":  "1.0.0",
		"example.removable": "2.0.0",
	})
	vc2.Dependencies = map[string][]string{
		"example.managed": {"example.required"},
	}
	r2 := provider.NewVSCodeExtensionsResource()
	sc2 := configureResource(t, r2, &provider.ProviderConfig{Backend: b2})
	var cr2 resource.CreateResponse
	cr2.State = tfsdk.State{Schema: sc2.Schema}
	r2.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: sc2.Schema, Raw: makePlan(sc2, map[string]string{"example.managed": "1.0.0"}, true)},
	}, &cr2)
	if !cr2.Diagnostics.HasError() {
		t.Fatal("expected error when unmanaged extension cannot be uninstalled")
	}
	if !strings.Contains(warningsText(cr2.Diagnostics), "example.removable@2.0.0") {
		t.Fatalf("expected warning for successfully removed extension, got:\n%s", warningsText(cr2.Diagnostics))
	}
	errDetail := cr2.Diagnostics.Errors()[0].Detail()
	if !strings.Contains(errDetail, "example.required@1.0.0") || !strings.Contains(errDetail, "depends on this") {
		t.Fatalf("expected residual extension error detail, got:\n%s", errDetail)
	}

	// 3. Create ModifyPlan when VS Code CLI is not yet installed -> Warning (not Error) so plan succeeds.
	b3, vc3 := newVSCodeTestBackend(nil)
	vc3.NotFound = true
	r3 := provider.NewVSCodeExtensionsResource()
	sc3 := configureResource(t, r3, &provider.ProviderConfig{Backend: b3})
	mp3 := r3.(resource.ResourceWithModifyPlan)
	var mpMissing resource.ModifyPlanResponse
	mpMissing.Plan = tfsdk.Plan{Schema: sc3.Schema, Raw: makePlan(sc3, map[string]string{"golang.go": "0.46.1"}, true)}
	mp3.ModifyPlan(ctx, resource.ModifyPlanRequest{
		State: tfsdk.State{Schema: sc3.Schema, Raw: tftypes.NewValue(sc3.Schema.Type().TerraformType(ctx), nil)},
		Plan:  mpMissing.Plan,
	}, &mpMissing)
	if mpMissing.Diagnostics.HasError() {
		t.Fatalf("Create ModifyPlan should warn rather than error when code CLI is absent, got %v", mpMissing.Diagnostics)
	}
	if len(mpMissing.Diagnostics.Warnings()) == 0 {
		t.Fatal("expected warning when code CLI is absent during Create ModifyPlan")
	}
}

func TestVSCodeExtensionsSchemaValidators(t *testing.T) {
	ctx := context.Background()
	r := provider.NewVSCodeExtensionsResource()
	var sc resource.SchemaResponse
	r.Schema(ctx, resource.SchemaRequest{}, &sc)

	extAttr := sc.Schema.Attributes["extensions"].(schema.MapAttribute)
	cases := []struct {
		name string
		val  map[string]string
	}{
		{"case_insensitive_duplicate", map[string]string{"Golang.Go": "0.46.1", "golang.go": "0.46.1"}},
		{"invalid_id", map[string]string{"invalid-id": "1.0.0"}},
		{"wildcard_key", map[string]string{"*": "1.0.0"}},
		{"empty_version", map[string]string{"golang.go": ""}},
		{"shell_metachar_version", map[string]string{"golang.go": "0.46.1&calc"}},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			mv, _ := types.MapValueFrom(ctx, types.StringType, tc.val)
			var resp validator.MapResponse
			for _, v := range extAttr.Validators {
				v.ValidateMap(ctx, validator.MapRequest{
					Path:        path.Root("extensions"),
					ConfigValue: mv,
				}, &resp)
			}
			if !resp.Diagnostics.HasError() {
				t.Fatalf("expected validator error for %s (%v)", tc.name, tc.val)
			}
		})
	}

	cmdAttr := sc.Schema.Attributes["code_command"].(schema.StringAttribute)
	var cmdResp validator.StringResponse
	for _, v := range cmdAttr.Validators {
		v.ValidateString(ctx, validator.StringRequest{
			Path:        path.Root("code_command"),
			ConfigValue: types.StringValue("   "),
		}, &cmdResp)
	}
	if !cmdResp.Diagnostics.HasError() {
		t.Fatal("expected code_command validator to reject whitespace-only string")
	}
}

// TestAccVSCodeExtensionsLifecycle runs end-to-end acceptance tests for windotfiles_vscode_extensions when TF_ACC=1.
func TestAccVSCodeExtensionsLifecycle(t *testing.T) {
	b, vc := newVSCodeTestBackend(map[string]string{
		"golang.go":        "0.45.0",
		"example.unwanted": "1.0.0",
	})
	factories := map[string]func() (tfprotov6.ProviderServer, error){
		"windotfiles": providerserver.NewProtocol6WithError(provider.NewWithBackend("test", b)()),
	}

	accresource.Test(t, accresource.TestCase{
		ProtoV6ProviderFactories: factories,
		Steps: []accresource.TestStep{
			{
				Config: `
resource "windotfiles_vscode_extensions" "managed" {
  extensions = {
    "Golang.Go" = "0.46.1"
    "golang.go" = "0.46.1"
  }
}
`,
				ExpectError: regexp.MustCompile(`Duplicate VS Code extension ID`),
			},
			{
				Config: `
resource "windotfiles_vscode_extensions" "managed" {
  extensions = {
    "golang.go"           = "0.46.1"
    "hashicorp.terraform" = "2.34.3"
  }
  prune_unmanaged = true
}
`,
				Check: accresource.ComposeAggregateTestCheckFunc(
					accresource.TestCheckResourceAttr("windotfiles_vscode_extensions.managed", "id", "vscode-extensions"),
					accresource.TestCheckResourceAttr("windotfiles_vscode_extensions.managed", "installed_extensions.golang.go", "0.46.1"),
					accresource.TestCheckResourceAttr("windotfiles_vscode_extensions.managed", "installed_extensions.hashicorp.terraform", "2.34.3"),
					accresource.TestCheckResourceAttr("windotfiles_vscode_extensions.managed", "unmanaged_extensions.%", "0"),
				),
			},
			// Out-of-band install of unwanted extension triggers convergence update back to empty unmanaged_extensions.
			{
				PreConfig: func() {
					vc.SetDirect("example.rogue", "3.0.0")
				},
				Config: `
resource "windotfiles_vscode_extensions" "managed" {
  extensions = {
    "golang.go"           = "0.46.1"
    "hashicorp.terraform" = "2.34.3"
  }
  prune_unmanaged = true
}
`,
				Check: accresource.ComposeAggregateTestCheckFunc(
					accresource.TestCheckResourceAttr("windotfiles_vscode_extensions.managed", "unmanaged_extensions.%", "0"),
				),
			},
		},
	})
}
