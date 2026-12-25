package provider

import (
	"context"
	"fmt"

	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
)

var (
	_ resource.Resource               = &EnvVarResource{}
	_ resource.ResourceWithConfigure  = &EnvVarResource{}
	_ resource.ResourceWithModifyPlan = &EnvVarResource{}
)

// EnvVarResource manages a user-scope Windows environment variable with previous_value restoration on Delete.
type EnvVarResource struct {
	cfg *ProviderConfig
}

type envVarModel struct {
	ID                  types.String `tfsdk:"id"`
	Name                types.String `tfsdk:"name"`
	Value               types.String `tfsdk:"value"`
	Scope               types.String `tfsdk:"scope"`
	ForceDestroyAdopted types.Bool   `tfsdk:"force_destroy_adopted"`
	Origin              types.String `tfsdk:"origin"`
	HadPrevious         types.Bool   `tfsdk:"had_previous"`
	PreviousValue       types.String `tfsdk:"previous_value"`
	LastAppliedValue    types.String `tfsdk:"last_applied_value"`
	CurrentValue        types.String `tfsdk:"current_value"`
}

func NewEnvVarResource() resource.Resource {
	return &EnvVarResource{}
}

func (r *EnvVarResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_env_var"
}

func (r *EnvVarResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Manages a user-scope environment variable, saving previous_value at Create and restoring or deleting on Delete.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"name": schema.StringAttribute{
				Required:    true,
				Description: "Environment variable name.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"value": schema.StringAttribute{
				Required:    true,
				Description: "Desired environment variable value.",
			},
			"scope": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString("user"),
				Description: "Scope of the environment variable (Phase 1 supports 'user').",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"force_destroy_adopted": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "Allow deleting or restoring an env var with origin=adopted on destroy.",
			},
			"origin": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"had_previous": schema.BoolAttribute{
				Computed:    true,
				Description: "Whether the environment variable already existed before Create.",
			},
			"previous_value": schema.StringAttribute{
				Computed:    true,
				Description: "Value of the environment variable before Create (restored on Delete if had_previous is true).",
			},
			"last_applied_value": schema.StringAttribute{
				Computed:    true,
				Description: "Value recorded at last apply (3-way Base).",
			},
			"current_value": schema.StringAttribute{
				Computed:    true,
				Description: "Current value observed on the system (3-way Actual).",
			},
		},
	}
}

func (r *EnvVarResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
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

func (r *EnvVarResource) ModifyPlan(ctx context.Context, req resource.ModifyPlanRequest, resp *resource.ModifyPlanResponse) {
	if r.cfg == nil {
		return
	}
	force := r.cfg.Force

	// Destroy
	if req.Plan.Raw.IsNull() {
		if req.State.Raw.IsNull() {
			return
		}
		var state envVarModel
		resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
		if resp.Diagnostics.HasError() {
			return
		}
		name := state.Name.ValueString()
		cur, exists, err := r.cfg.Backend.Env.Get(ctx, name)
		if err != nil {
			resp.Diagnostics.AddError("Read env var failed", err.Error())
			return
		}
		if !exists {
			return
		}
		if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
			resp.Diagnostics.AddWarning(
				"origin=adopted の環境変数を保護します",
				fmt.Sprintf("環境変数 %s は既存値 (origin=adopted) のため、Destroy では変更せず state から外します。", name),
			)
			return
		}
		base := state.LastAppliedValue.ValueString()
		if cur != base && !force {
			diff := backend.SimpleLineDiff("actual ("+name+")", cur, "base (last_applied)", base)
			resp.Diagnostics.AddError(
				fmt.Sprintf("%s env_var の削除を停止: %s", backend.ConflictMarker, name),
				backend.FormatConflictDetail("削除 (destroy)", "HKCU\\Environment\\"+name, base, cur, "", diff, ""),
			)
			return
		}
		return
	}

	var plan envVarModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if plan.Name.IsUnknown() || plan.Value.IsUnknown() {
		return
	}
	if !plan.Scope.IsNull() && !plan.Scope.IsUnknown() && plan.Scope.ValueString() != "user" {
		resp.Diagnostics.AddError("Unsupported scope", "Phase 1 の windotfiles_env_var は scope = \"user\" のみ対応します。")
		return
	}

	name := plan.Name.ValueString()
	desired := plan.Value.ValueString()

	// Create
	if req.State.Raw.IsNull() {
		cur, exists, err := r.cfg.Backend.Env.Get(ctx, name)
		if err != nil {
			resp.Diagnostics.AddError("Read env var failed", err.Error())
			return
		}
		plan.ID = types.StringValue("user:" + name)
		plan.HadPrevious = types.BoolValue(exists)
		if exists {
			plan.PreviousValue = types.StringValue(cur)
		} else {
			plan.PreviousValue = types.StringNull()
		}
		if exists && cur == desired {
			plan.Origin = types.StringValue("adopted")
		} else {
			plan.Origin = types.StringValue("installed")
		}
		plan.LastAppliedValue = types.StringValue(desired)
		plan.CurrentValue = types.StringValue(desired)
		resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
		return
	}

	// Update / Drift check
	var state envVarModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	cur, exists, err := r.cfg.Backend.Env.Get(ctx, name)
	if err != nil {
		resp.Diagnostics.AddError("Read env var failed", err.Error())
		return
	}
	base := state.LastAppliedValue.ValueString()
	if exists && cur != base && cur != desired && !force {
		diff := backend.SimpleLineDiff("actual ("+name+")", cur, "desired", desired)
		resp.Diagnostics.AddError(
			fmt.Sprintf("%s env_var の上書きを停止: %s", backend.ConflictMarker, name),
			backend.FormatConflictDetail("更新 (update)", "HKCU\\Environment\\"+name, base, cur, desired, diff, ""),
		)
		return
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.HadPrevious = state.HadPrevious
	plan.PreviousValue = state.PreviousValue
	plan.LastAppliedValue = types.StringValue(desired)
	plan.CurrentValue = types.StringValue(desired)
	resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
}

func (r *EnvVarResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan envVarModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	name := plan.Name.ValueString()
	desired := plan.Value.ValueString()

	prev, exists, err := r.cfg.Backend.Env.Get(ctx, name)
	if err != nil {
		resp.Diagnostics.AddError("Read env var failed", err.Error())
		return
	}

	origin := "installed"
	if exists && prev == desired {
		origin = "adopted"
	} else {
		if err := r.cfg.Backend.Env.Set(ctx, name, desired); err != nil {
			resp.Diagnostics.AddError("Set env var failed", err.Error())
			return
		}
	}

	plan.ID = types.StringValue("user:" + name)
	plan.Origin = types.StringValue(origin)
	plan.HadPrevious = types.BoolValue(exists)
	if exists {
		plan.PreviousValue = types.StringValue(prev)
	} else {
		plan.PreviousValue = types.StringNull()
	}
	plan.LastAppliedValue = types.StringValue(desired)
	plan.CurrentValue = types.StringValue(desired)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *EnvVarResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state envVarModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	cur, exists, err := r.cfg.Backend.Env.Get(ctx, state.Name.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Read env var failed", err.Error())
		return
	}
	if !exists {
		resp.State.RemoveResource(ctx)
		return
	}
	state.CurrentValue = types.StringValue(cur)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *EnvVarResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state envVarModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	name := plan.Name.ValueString()
	desired := plan.Value.ValueString()
	if err := r.cfg.Backend.Env.Set(ctx, name, desired); err != nil {
		resp.Diagnostics.AddError("Set env var failed", err.Error())
		return
	}
	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.HadPrevious = state.HadPrevious
	plan.PreviousValue = state.PreviousValue
	plan.LastAppliedValue = types.StringValue(desired)
	plan.CurrentValue = types.StringValue(desired)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *EnvVarResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state envVarModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	name := state.Name.ValueString()
	force := r.cfg != nil && r.cfg.Force
	if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
		resp.Diagnostics.AddWarning(
			"origin=adopted の環境変数を保護しました",
			fmt.Sprintf("環境変数 %s は既存値のため変更せず state から外しました。", name),
		)
		return
	}
	if state.HadPrevious.ValueBool() && !state.PreviousValue.IsNull() {
		if err := r.cfg.Backend.Env.Set(ctx, name, state.PreviousValue.ValueString()); err != nil {
			resp.Diagnostics.AddError("Restore previous env var failed", err.Error())
			return
		}
		return
	}
	if err := r.cfg.Backend.Env.Delete(ctx, name); err != nil {
		resp.Diagnostics.AddError("Delete env var failed", err.Error())
	}
}
