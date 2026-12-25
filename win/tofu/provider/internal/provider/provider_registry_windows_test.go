//go:build windows

package provider_test

import (
	"context"
	"fmt"
	"strings"
	"testing"
	"time"

	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/tfsdk"
	"github.com/hashicorp/terraform-plugin-go/tftypes"
	"golang.org/x/sys/windows/registry"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/provider"
)

func cleanupHKCUTree(subPath string) {
	k, err := registry.OpenKey(registry.CURRENT_USER, subPath, registry.ENUMERATE_SUB_KEYS|registry.QUERY_VALUE)
	if err == nil {
		names, _ := k.ReadSubKeyNames(-1)
		_ = k.Close()
		for _, name := range names {
			cleanupHKCUTree(subPath + `\` + name)
		}
	}
	_ = registry.DeleteKey(registry.CURRENT_USER, subPath)
}

func TestRegistryValueResourceLiveTempHKCU(t *testing.T) {
	ctx := context.Background()
	parentKey := fmt.Sprintf(`Software\PollenjpDotfilesResTest-%d`, time.Now().UnixNano())
	subKey := parentKey + `\App`
	t.Cleanup(func() {
		cleanupHKCUTree(parentKey)
	})

	b := backend.NewDefault()
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewRegistryValueResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	// Pre-populate an existing value to verify restore on Delete.
	if err := b.Registry.Set(ctx, subKey, "RestoreMe", backend.RegistryValue{
		Type:  backend.RegTypeSZ,
		Value: "before-dotfiles",
	}); err != nil {
		t.Fatalf("seed registry failed: %v", err)
	}

	buildVal := func(name, valType, val string) tftypes.Value {
		return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
			"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
			"key_path":              tftypes.NewValue(tftypes.String, subKey),
			"value_name":            tftypes.NewValue(tftypes.String, name),
			"value_type":            tftypes.NewValue(tftypes.String, valType),
			"value":                 tftypes.NewValue(tftypes.String, val),
			"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, false),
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

	// Create overwrites seeded value with REG_DWORD, saving previous REG_SZ
	var cr resource.CreateResponse
	cr.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{Schema: schemaResp.Schema, Raw: buildVal("RestoreMe", backend.RegTypeDWord, "7")},
	}, &cr)
	if cr.Diagnostics.HasError() {
		t.Fatalf("live HKCU Create failed: %v", cr.Diagnostics)
	}

	// Simulate manual drift directly in HKCU -> ModifyPlan must block Destroy with [DOTFILES_CONFLICT_3WAY]
	if err := b.Registry.Set(ctx, subKey, "RestoreMe", backend.RegistryValue{
		Type:  backend.RegTypeDWord,
		Value: "99",
	}); err != nil {
		t.Fatal(err)
	}
	var delMP resource.ModifyPlanResponse
	delMP.Plan = tfsdk.Plan{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)}
	mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: cr.State, Plan: delMP.Plan}, &delMP)
	if !delMP.Diagnostics.HasError() || !strings.Contains(delMP.Diagnostics[0].Summary(), backend.ConflictMarker) {
		t.Fatalf("expected 3-way conflict error on live HKCU destroy, got %v", delMP.Diagnostics)
	}

	// Revert drift to base, then Delete must restore original REG_SZ:"before-dotfiles"
	if err := b.Registry.Set(ctx, subKey, "RestoreMe", backend.RegistryValue{
		Type:  backend.RegTypeDWord,
		Value: "7",
	}); err != nil {
		t.Fatal(err)
	}
	var dr resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: cr.State}, &dr)
	if dr.Diagnostics.HasError() {
		t.Fatalf("live HKCU Delete failed: %v", dr.Diagnostics)
	}
	got, ok, err := b.Registry.Get(ctx, subKey, "RestoreMe")
	if err != nil || !ok || got.Type != backend.RegTypeSZ || got.Value != "before-dotfiles" {
		t.Fatalf("expected live HKCU restored to REG_SZ:before-dotfiles, got %+v ok=%v err=%v", got, ok, err)
	}
}
