package provider

import (
	"context"
	"fmt"

	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
)

var (
	_ resource.Resource               = &RegistryValueResource{}
	_ resource.ResourceWithConfigure  = &RegistryValueResource{}
	_ resource.ResourceWithModifyPlan = &RegistryValueResource{}
)

// RegistryValueResource manages an HKCU registry value (REG_SZ / REG_EXPAND_SZ / REG_DWORD / REG_QWORD)
// with origin ownership protection, 3-way conflict detection, and previous value restoration on Delete.
type RegistryValueResource struct {
	cfg *ProviderConfig
}

type registryValueModel struct {
	ID                  types.String `tfsdk:"id"`
	KeyPath             types.String `tfsdk:"key_path"`
	ValueName           types.String `tfsdk:"value_name"`
	ValueType           types.String `tfsdk:"value_type"`
	Value               types.String `tfsdk:"value"`
	ForceDestroyAdopted types.Bool   `tfsdk:"force_destroy_adopted"`
	Origin              types.String `tfsdk:"origin"`
	HadPrevious         types.Bool   `tfsdk:"had_previous"`
	PreviousType        types.String `tfsdk:"previous_type"`
	PreviousValue       types.String `tfsdk:"previous_value"`
	LastAppliedType     types.String `tfsdk:"last_applied_type"`
	LastAppliedValue    types.String `tfsdk:"last_applied_value"`
	CurrentType         types.String `tfsdk:"current_type"`
	CurrentValue        types.String `tfsdk:"current_value"`
}

func NewRegistryValueResource() resource.Resource {
	return &RegistryValueResource{}
}

func (r *RegistryValueResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_registry_value"
}

func (r *RegistryValueResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Manages an HKCU registry value (REG_SZ, REG_EXPAND_SZ, REG_DWORD, REG_QWORD) with 3-way conflict guards and previous value restoration.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"key_path": schema.StringAttribute{
				Required:    true,
				Description: "Subkey path under HKEY_CURRENT_USER (without hive prefix, e.g. Software\\Example\\App).",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"value_name": schema.StringAttribute{
				Required:    true,
				Description: "Registry value name (empty string targets the key's default value).",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"value_type": schema.StringAttribute{
				Required:    true,
				Description: "Registry value type: REG_SZ, REG_EXPAND_SZ, REG_DWORD, or REG_QWORD.",
			},
			"value": schema.StringAttribute{
				Required:    true,
				Description: "Desired registry value (decimal string for REG_DWORD and REG_QWORD).",
			},
			"force_destroy_adopted": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "Allow restoring or deleting a registry value with origin=adopted on destroy.",
			},
			"origin": schema.StringAttribute{
				Computed:    true,
				Description: "Ownership origin: 'installed' or 'adopted'.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"had_previous": schema.BoolAttribute{
				Computed:    true,
				Description: "Whether the registry value existed prior to Create.",
			},
			"previous_type": schema.StringAttribute{
				Computed:    true,
				Description: "Registry value type recorded before Create (restored on Delete if had_previous is true).",
			},
			"previous_value": schema.StringAttribute{
				Computed:    true,
				Description: "Registry value recorded before Create (restored on Delete if had_previous is true).",
			},
			"last_applied_type": schema.StringAttribute{
				Computed:    true,
				Description: "Registry value type recorded at last apply (3-way Base).",
			},
			"last_applied_value": schema.StringAttribute{
				Computed:    true,
				Description: "Registry value recorded at last apply (3-way Base).",
			},
			"current_type": schema.StringAttribute{
				Computed:    true,
				Description: "Current registry value type observed on the system (3-way Actual).",
			},
			"current_value": schema.StringAttribute{
				Computed:    true,
				Description: "Current registry value observed on the system (3-way Actual).",
			},
		},
	}
}

func (r *RegistryValueResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	if req.ProviderData == nil {
		return
	}
	cfg, ok := req.ProviderData.(*ProviderConfig)
	if !ok {
		resp.Diagnostics.AddError("Unexpected ProviderData", fmt.Sprintf("expected *ProviderConfig, got %T", req.ProviderData))
		return
	}
	r.cfg = cfg
}

func registryTargetID(normKeyPath, valueName string) string {
	return fmt.Sprintf(`HKCU\%s\%s`, normKeyPath, valueName)
}

func (r *RegistryValueResource) ModifyPlan(ctx context.Context, req resource.ModifyPlanRequest, resp *resource.ModifyPlanResponse) {
	if r.cfg == nil {
		return
	}
	force := r.cfg.Force

	// 1. Destroy plan
	if req.Plan.Raw.IsNull() {
		if req.State.Raw.IsNull() {
			return
		}
		var state registryValueModel
		resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
		if resp.Diagnostics.HasError() {
			return
		}
		normPath, err := backend.NormalizeRegistryKeyPath(state.KeyPath.ValueString())
		if err != nil {
			resp.Diagnostics.AddError("Invalid registry key_path", err.Error())
			return
		}
		valName := state.ValueName.ValueString()
		target := registryTargetID(normPath, valName)

		cur, exists, err := r.cfg.Backend.Registry.Get(ctx, normPath, valName)
		if err != nil {
			resp.Diagnostics.AddError("Read registry value failed", err.Error())
			return
		}
		if !exists {
			return
		}
		if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
			resp.Diagnostics.AddWarning(
				"origin=adopted のレジストリ値を保護します",
				fmt.Sprintf("%s は既存値 (origin=adopted) のため、Destroy では変更せず state から外します。", target),
			)
			return
		}
		base := backend.RegistryValue{
			Type:  state.LastAppliedType.ValueString(),
			Value: state.LastAppliedValue.ValueString(),
		}
		if cur != base {
			if !force {
				diff := backend.SimpleLineDiff("actual ("+target+")", cur.FormatDesc(), "base (last_applied)", base.FormatDesc())
				resp.Diagnostics.AddError(
					fmt.Sprintf("%s registry_value の削除を停止: %s", backend.ConflictMarker, target),
					backend.FormatConflictDetail("削除 (destroy)", target, base.FormatDesc(), cur.FormatDesc(), "", diff, ""),
				)
				return
			}
			resp.Diagnostics.AddWarning(
				"DOTFILES_FORCE=1 で衝突レジストリ値を強制削除/復元します",
				fmt.Sprintf("%s は前回適用 (%s) から変更されています (%s)。強制適用により復元/削除します。", target, base.FormatDesc(), cur.FormatDesc()),
			)
		}
		return
	}

	var plan registryValueModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if plan.KeyPath.IsUnknown() || plan.ValueName.IsUnknown() || plan.ValueType.IsUnknown() || plan.Value.IsUnknown() {
		return
	}

	normPath, err := backend.NormalizeRegistryKeyPath(plan.KeyPath.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Invalid registry key_path", err.Error())
		return
	}
	desired, err := backend.ValidateRegistryValue(plan.ValueType.ValueString(), plan.Value.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Invalid registry value", err.Error())
		return
	}
	valName := plan.ValueName.ValueString()
	target := registryTargetID(normPath, valName)

	// 2. Create plan
	if req.State.Raw.IsNull() {
		cur, exists, err := r.cfg.Backend.Registry.Get(ctx, normPath, valName)
		if err != nil {
			resp.Diagnostics.AddError("Read registry value failed", err.Error())
			return
		}
		plan.ID = types.StringValue(target)
		plan.HadPrevious = types.BoolValue(exists)
		if exists {
			plan.PreviousType = types.StringValue(cur.Type)
			plan.PreviousValue = types.StringValue(cur.Value)
		} else {
			plan.PreviousType = types.StringNull()
			plan.PreviousValue = types.StringNull()
		}
		if exists && cur == desired {
			plan.Origin = types.StringValue("adopted")
		} else {
			plan.Origin = types.StringValue("installed")
		}
		plan.LastAppliedType = types.StringValue(desired.Type)
		plan.LastAppliedValue = types.StringValue(desired.Value)
		plan.CurrentType = types.StringValue(desired.Type)
		plan.CurrentValue = types.StringValue(desired.Value)
		resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
		return
	}

	// 3. Update / Drift check plan
	var state registryValueModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	cur, exists, err := r.cfg.Backend.Registry.Get(ctx, normPath, valName)
	if err != nil {
		resp.Diagnostics.AddError("Read registry value failed", err.Error())
		return
	}
	base := backend.RegistryValue{
		Type:  state.LastAppliedType.ValueString(),
		Value: state.LastAppliedValue.ValueString(),
	}
	if exists && cur != base && cur != desired {
		if !force {
			diff := backend.SimpleLineDiff("actual ("+target+")", cur.FormatDesc(), "desired", desired.FormatDesc())
			resp.Diagnostics.AddError(
				fmt.Sprintf("%s registry_value の上書きを停止: %s", backend.ConflictMarker, target),
				backend.FormatConflictDetail("更新 (update)", target, base.FormatDesc(), cur.FormatDesc(), desired.FormatDesc(), diff, ""),
			)
			return
		}
		resp.Diagnostics.AddWarning(
			"DOTFILES_FORCE=1 で衝突レジストリ値を上書きします",
			fmt.Sprintf("%s は前回適用 (%s) から変更されています (%s)。強制適用により上書きします。", target, base.FormatDesc(), cur.FormatDesc()),
		)
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.HadPrevious = state.HadPrevious
	plan.PreviousType = state.PreviousType
	plan.PreviousValue = state.PreviousValue
	plan.LastAppliedType = types.StringValue(desired.Type)
	plan.LastAppliedValue = types.StringValue(desired.Value)
	plan.CurrentType = types.StringValue(desired.Type)
	plan.CurrentValue = types.StringValue(desired.Value)
	resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
}

func (r *RegistryValueResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan registryValueModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	normPath, err := backend.NormalizeRegistryKeyPath(plan.KeyPath.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Invalid registry key_path", err.Error())
		return
	}
	desired, err := backend.ValidateRegistryValue(plan.ValueType.ValueString(), plan.Value.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Invalid registry value", err.Error())
		return
	}
	valName := plan.ValueName.ValueString()
	target := registryTargetID(normPath, valName)

	prev, exists, err := r.cfg.Backend.Registry.Get(ctx, normPath, valName)
	if err != nil {
		resp.Diagnostics.AddError("Read registry value failed", err.Error())
		return
	}

	origin := "installed"
	if exists && prev == desired {
		origin = "adopted"
	} else {
		if err := r.cfg.Backend.Registry.Set(ctx, normPath, valName, desired); err != nil {
			resp.Diagnostics.AddError("Set registry value failed", err.Error())
			return
		}
	}

	plan.ID = types.StringValue(target)
	plan.Origin = types.StringValue(origin)
	plan.HadPrevious = types.BoolValue(exists)
	if exists {
		plan.PreviousType = types.StringValue(prev.Type)
		plan.PreviousValue = types.StringValue(prev.Value)
	} else {
		plan.PreviousType = types.StringNull()
		plan.PreviousValue = types.StringNull()
	}
	plan.LastAppliedType = types.StringValue(desired.Type)
	plan.LastAppliedValue = types.StringValue(desired.Value)
	plan.CurrentType = types.StringValue(desired.Type)
	plan.CurrentValue = types.StringValue(desired.Value)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *RegistryValueResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state registryValueModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	normPath, err := backend.NormalizeRegistryKeyPath(state.KeyPath.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Invalid registry key_path", err.Error())
		return
	}
	cur, exists, err := r.cfg.Backend.Registry.Get(ctx, normPath, state.ValueName.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Read registry value failed", err.Error())
		return
	}
	if !exists {
		resp.State.RemoveResource(ctx)
		return
	}
	state.CurrentType = types.StringValue(cur.Type)
	state.CurrentValue = types.StringValue(cur.Value)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *RegistryValueResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state registryValueModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	normPath, err := backend.NormalizeRegistryKeyPath(plan.KeyPath.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Invalid registry key_path", err.Error())
		return
	}
	desired, err := backend.ValidateRegistryValue(plan.ValueType.ValueString(), plan.Value.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Invalid registry value", err.Error())
		return
	}
	valName := plan.ValueName.ValueString()
	target := registryTargetID(normPath, valName)

	cur, exists, err := r.cfg.Backend.Registry.Get(ctx, normPath, valName)
	if err != nil {
		resp.Diagnostics.AddError("Read registry value failed", err.Error())
		return
	}
	base := backend.RegistryValue{
		Type:  state.LastAppliedType.ValueString(),
		Value: state.LastAppliedValue.ValueString(),
	}
	if exists && cur != base && cur != desired && !r.cfg.Force {
		resp.Diagnostics.AddError(
			fmt.Sprintf("%s registry_value の上書きを停止: %s", backend.ConflictMarker, target),
			"3-way 衝突のため上書きを中止しました。",
		)
		return
	}

	if err := r.cfg.Backend.Registry.Set(ctx, normPath, valName, desired); err != nil {
		resp.Diagnostics.AddError("Set registry value failed", err.Error())
		return
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.HadPrevious = state.HadPrevious
	plan.PreviousType = state.PreviousType
	plan.PreviousValue = state.PreviousValue
	plan.LastAppliedType = types.StringValue(desired.Type)
	plan.LastAppliedValue = types.StringValue(desired.Value)
	plan.CurrentType = types.StringValue(desired.Type)
	plan.CurrentValue = types.StringValue(desired.Value)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *RegistryValueResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state registryValueModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	normPath, err := backend.NormalizeRegistryKeyPath(state.KeyPath.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Invalid registry key_path", err.Error())
		return
	}
	valName := state.ValueName.ValueString()
	target := registryTargetID(normPath, valName)

	force := r.cfg != nil && r.cfg.Force
	if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
		resp.Diagnostics.AddWarning(
			"origin=adopted のレジストリ値を保護しました",
			fmt.Sprintf("%s は既存値のため変更せず state から外しました。", target),
		)
		return
	}

	cur, exists, err := r.cfg.Backend.Registry.Get(ctx, normPath, valName)
	if err != nil {
		resp.Diagnostics.AddError("Read registry value failed", err.Error())
		return
	}
	if !exists {
		return
	}

	base := backend.RegistryValue{
		Type:  state.LastAppliedType.ValueString(),
		Value: state.LastAppliedValue.ValueString(),
	}
	if cur != base && !force {
		resp.Diagnostics.AddError(
			fmt.Sprintf("%s registry_value の削除を停止: %s", backend.ConflictMarker, target),
			"3-way 衝突のため削除を中止しました。",
		)
		return
	}

	if state.HadPrevious.ValueBool() && !state.PreviousType.IsNull() && !state.PreviousValue.IsNull() {
		prev := backend.RegistryValue{
			Type:  state.PreviousType.ValueString(),
			Value: state.PreviousValue.ValueString(),
		}
		if err := r.cfg.Backend.Registry.Set(ctx, normPath, valName, prev); err != nil {
			resp.Diagnostics.AddError("Restore previous registry value failed", err.Error())
		}
		return
	}

	if err := r.cfg.Backend.Registry.Delete(ctx, normPath, valName); err != nil {
		resp.Diagnostics.AddError("Delete registry value failed", err.Error())
	}
}
