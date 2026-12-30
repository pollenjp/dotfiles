package provider

import (
	"context"
	"fmt"
	"os"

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
	_ resource.Resource               = &UserPathResource{}
	_ resource.ResourceWithConfigure  = &UserPathResource{}
	_ resource.ResourceWithModifyPlan = &UserPathResource{}
)

// UserPathResource manages an entry in the user PATH (HKCU\Environment\Path).
type UserPathResource struct {
	cfg *ProviderConfig
}

type userPathModel struct {
	ID                  types.String `tfsdk:"id"`
	Entry               types.String `tfsdk:"entry"`
	Position            types.String `tfsdk:"position"`
	ForceDestroyAdopted types.Bool   `tfsdk:"force_destroy_adopted"`
	Origin              types.String `tfsdk:"origin"`
	Present             types.Bool   `tfsdk:"present"`
}

func NewUserPathResource() resource.Resource {
	return &UserPathResource{}
}

func (r *UserPathResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_user_path"
}

func (r *UserPathResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Manages a single user PATH entry while preserving raw REG_EXPAND_SZ values and %VAR% expressions.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"entry": schema.StringAttribute{
				Required:    true,
				Description: "Directory entry to ensure in the user PATH.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"position": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString("append"),
				Description: "Placement when adding: 'append' or 'prepend'.",
			},
			"force_destroy_adopted": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "Allow removing an entry with origin=adopted on destroy.",
			},
			"origin": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"present": schema.BoolAttribute{
				Computed:    true,
				Description: "Whether the entry is currently present in the user PATH.",
			},
		},
	}
}

func (r *UserPathResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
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

func (r *UserPathResource) ModifyPlan(ctx context.Context, req resource.ModifyPlanRequest, resp *resource.ModifyPlanResponse) {
	if req.Plan.Raw.IsNull() {
		if req.State.Raw.IsNull() {
			return
		}
		var state userPathModel
		resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
		if resp.Diagnostics.HasError() {
			return
		}
		force := r.cfg != nil && r.cfg.Force
		if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
			resp.Diagnostics.AddWarning(
				"origin=adopted の PATH エントリを保護します",
				fmt.Sprintf("%s は既存 PATH エントリのため、Destroy では削除せず state から外します。", state.Entry.ValueString()),
			)
		}
		return
	}

	var plan userPathModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if !plan.Position.IsNull() && !plan.Position.IsUnknown() {
		pos := plan.Position.ValueString()
		if pos != "append" && pos != "prepend" {
			resp.Diagnostics.AddError("Invalid position", "position must be 'append' or 'prepend'")
			return
		}
	}
	plan.Present = types.BoolValue(true)
	resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
}

func (r *UserPathResource) createPathEntry(ctx context.Context, entry, pos string) (origin, stage string, err error) {
	r.cfg.pathMu.Lock()
	defer r.cfg.pathMu.Unlock()

	cur, err := r.cfg.Backend.Path.Read(ctx)
	if err != nil {
		return "", "Read user PATH failed", err
	}
	if backend.PathContains(cur.Raw, entry, os.LookupEnv) {
		return "adopted", "", nil
	}
	next := cur
	if next.Kind == "" || next.Kind == "None" {
		next.Kind = "ExpandString"
	}
	next.Raw = backend.PathWithEntry(cur.Raw, entry, pos, os.LookupEnv)
	if err := r.cfg.Backend.Path.Write(ctx, next); err != nil {
		return "", "Write user PATH failed", err
	}
	return "installed", "", nil
}

func (r *UserPathResource) updatePathEntry(ctx context.Context, entry, pos string) (stage string, err error) {
	r.cfg.pathMu.Lock()
	defer r.cfg.pathMu.Unlock()

	cur, err := r.cfg.Backend.Path.Read(ctx)
	if err != nil {
		return "Read user PATH failed", err
	}
	next := cur
	if next.Kind == "" || next.Kind == "None" {
		next.Kind = "ExpandString"
	}
	next.Raw = backend.PathWithEntry(cur.Raw, entry, pos, os.LookupEnv)
	if next.Raw != cur.Raw {
		if err := r.cfg.Backend.Path.Write(ctx, next); err != nil {
			return "Write user PATH failed", err
		}
	}
	return "", nil
}

func (r *UserPathResource) deletePathEntry(ctx context.Context, entry string) (stage string, err error) {
	r.cfg.pathMu.Lock()
	defer r.cfg.pathMu.Unlock()

	cur, err := r.cfg.Backend.Path.Read(ctx)
	if err != nil {
		return "Read user PATH failed", err
	}
	next := cur
	next.Raw = backend.PathWithoutEntry(cur.Raw, entry, os.LookupEnv)
	if next.Raw != cur.Raw {
		if err := r.cfg.Backend.Path.Write(ctx, next); err != nil {
			return "Write user PATH failed", err
		}
	}
	return "", nil
}

func (r *UserPathResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan userPathModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	entry := plan.Entry.ValueString()
	pos := plan.Position.ValueString()

	origin, stage, err := r.createPathEntry(ctx, entry, pos)
	if err != nil {
		resp.Diagnostics.AddError(stage, err.Error())
		return
	}

	plan.ID = types.StringValue(backend.NormalizePathEntry(entry))
	plan.Origin = types.StringValue(origin)
	plan.Present = types.BoolValue(true)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *UserPathResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state userPathModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	cur, err := r.cfg.Backend.Path.Read(ctx)
	if err != nil {
		resp.Diagnostics.AddError("Read user PATH failed", err.Error())
		return
	}
	if !backend.PathContains(cur.Raw, state.Entry.ValueString(), os.LookupEnv) {
		resp.State.RemoveResource(ctx)
		return
	}
	state.Present = types.BoolValue(true)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *UserPathResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state userPathModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if stage, err := r.updatePathEntry(ctx, plan.Entry.ValueString(), plan.Position.ValueString()); err != nil {
		resp.Diagnostics.AddError(stage, err.Error())
		return
	}
	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.Present = types.BoolValue(true)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *UserPathResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state userPathModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	force := r.cfg != nil && r.cfg.Force
	if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
		resp.Diagnostics.AddWarning(
			"origin=adopted の PATH エントリを保護しました",
			fmt.Sprintf("%s は既存 PATH エントリのため削除せず state から外しました。", state.Entry.ValueString()),
		)
		return
	}

	if stage, err := r.deletePathEntry(ctx, state.Entry.ValueString()); err != nil {
		resp.Diagnostics.AddError(stage, err.Error())
	}
}
