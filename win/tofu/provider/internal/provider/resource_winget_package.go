package provider

import (
	"context"
	"fmt"
	"strings"

	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/types"
)

var (
	_ resource.Resource               = &WingetPackageResource{}
	_ resource.ResourceWithConfigure  = &WingetPackageResource{}
	_ resource.ResourceWithModifyPlan = &WingetPackageResource{}
)

// WingetPackageResource manages a user-scope / portable winget package with shared list caching
// and origin ownership protection (installed -> uninstall on Delete, adopted -> protected by default).
type WingetPackageResource struct {
	cfg *ProviderConfig
}

type wingetPackageModel struct {
	ID                  types.String `tfsdk:"id"`
	PackageID           types.String `tfsdk:"package_id"`
	Version             types.String `tfsdk:"version"`
	Source              types.String `tfsdk:"source"`
	Scope               types.String `tfsdk:"scope"`
	ForceDestroyAdopted types.Bool   `tfsdk:"force_destroy_adopted"`
	Origin              types.String `tfsdk:"origin"`
	InstalledVersion    types.String `tfsdk:"installed_version"`
}

func NewWingetPackageResource() resource.Resource {
	return &WingetPackageResource{}
}

func (r *WingetPackageResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_winget_package"
}

func (r *WingetPackageResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Manages a winget package with shared sync.Once list caching and origin ownership protection.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"package_id": schema.StringAttribute{
				Required:    true,
				Description: "Exact winget package ID (e.g. junegunn.fzf).",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"version": schema.StringAttribute{
				Optional:    true,
				Description: "Optional pinned package version.",
			},
			"source": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString("winget"),
				Description: "winget source name (default: 'winget').",
			},
			"scope": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString("user"),
				Description: "Install scope ('user' or 'machine'; Phase 1 recommends 'user').",
			},
			"force_destroy_adopted": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "Allow uninstalling a package with origin=adopted on destroy.",
			},
			"origin": schema.StringAttribute{
				Computed:    true,
				Description: "Ownership origin: 'installed' or 'adopted'.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"installed_version": schema.StringAttribute{
				Computed:    true,
				Description: "Installed version observed via winget list.",
			},
		},
	}
}

func (r *WingetPackageResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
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

func (r *WingetPackageResource) ModifyPlan(ctx context.Context, req resource.ModifyPlanRequest, resp *resource.ModifyPlanResponse) {
	if req.Plan.Raw.IsNull() {
		if req.State.Raw.IsNull() {
			return
		}
		var state wingetPackageModel
		resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
		if resp.Diagnostics.HasError() {
			return
		}
		force := r.cfg != nil && r.cfg.Force
		if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
			resp.Diagnostics.AddWarning(
				"origin=adopted の winget パッケージを保護します",
				fmt.Sprintf("%s は既存導入済み (origin=adopted) のため、Destroy では winget uninstall せず state から外します。", state.PackageID.ValueString()),
			)
		}
		return
	}
}

func (r *WingetPackageResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan wingetPackageModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	pkgID := plan.PackageID.ValueString()
	wantVer := ""
	if !plan.Version.IsNull() && !plan.Version.IsUnknown() {
		wantVer = plan.Version.ValueString()
	}

	entry, found, err := r.cfg.Backend.Winget.FindInstalled(ctx, pkgID)
	if err != nil {
		resp.Diagnostics.AddError("Query winget list failed", err.Error())
		return
	}

	origin := "installed"
	installedVer := ""
	if found {
		origin = "adopted"
		installedVer = entry.Version
	} else {
		if err := r.cfg.Backend.Winget.Install(ctx, pkgID, wantVer, plan.Source.ValueString(), plan.Scope.ValueString()); err != nil {
			resp.Diagnostics.AddError("winget install failed", err.Error())
			return
		}
		after, ok, findErr := r.cfg.Backend.Winget.FindInstalled(ctx, pkgID)
		if findErr != nil {
			resp.Diagnostics.AddError("Verify winget install failed", findErr.Error())
			return
		}
		if ok {
			installedVer = after.Version
		} else if wantVer != "" {
			installedVer = wantVer
		}
	}

	plan.ID = types.StringValue(strings.ToLower(pkgID))
	plan.Origin = types.StringValue(origin)
	plan.InstalledVersion = types.StringValue(installedVer)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *WingetPackageResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state wingetPackageModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	entry, found, err := r.cfg.Backend.Winget.FindInstalled(ctx, state.PackageID.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Query winget list failed", err.Error())
		return
	}
	if !found {
		resp.State.RemoveResource(ctx)
		return
	}
	state.InstalledVersion = types.StringValue(entry.Version)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *WingetPackageResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state wingetPackageModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	pkgID := plan.PackageID.ValueString()
	wantVer := ""
	if !plan.Version.IsNull() && !plan.Version.IsUnknown() {
		wantVer = plan.Version.ValueString()
	}

	installedVer := state.InstalledVersion.ValueString()
	if wantVer != "" && wantVer != installedVer {
		if err := r.cfg.Backend.Winget.Install(ctx, pkgID, wantVer, plan.Source.ValueString(), plan.Scope.ValueString()); err != nil {
			resp.Diagnostics.AddError("winget update failed", err.Error())
			return
		}
		if after, ok, err := r.cfg.Backend.Winget.FindInstalled(ctx, pkgID); err == nil && ok {
			installedVer = after.Version
		} else {
			installedVer = wantVer
		}
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.InstalledVersion = types.StringValue(installedVer)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *WingetPackageResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state wingetPackageModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	force := r.cfg != nil && r.cfg.Force
	if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
		resp.Diagnostics.AddWarning(
			"origin=adopted の winget パッケージを保護しました",
			fmt.Sprintf("%s は既存導入済みのため winget uninstall せず state から外しました。", state.PackageID.ValueString()),
		)
		return
	}
	if err := r.cfg.Backend.Winget.Uninstall(ctx, state.PackageID.ValueString()); err != nil {
		resp.Diagnostics.AddError("winget uninstall failed", err.Error())
	}
}
