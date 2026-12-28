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
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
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
	VersionPolicy       types.String `tfsdk:"version_policy"`
	VersionCommand      types.List   `tfsdk:"version_command"`
	Source              types.String `tfsdk:"source"`
	Scope               types.String `tfsdk:"scope"`
	ForceDestroyAdopted types.Bool   `tfsdk:"force_destroy_adopted"`
	Origin              types.String `tfsdk:"origin"`
	InstalledVersion    types.String `tfsdk:"installed_version"`
}

type versionPolicyValidator struct{}

func (v versionPolicyValidator) Description(_ context.Context) string {
	return `value must be "exact" or "at_least"`
}

func (v versionPolicyValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (v versionPolicyValidator) ValidateString(_ context.Context, req validator.StringRequest, resp *validator.StringResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	if err := backend.ValidateVersionPolicy(req.ConfigValue.ValueString()); err != nil {
		resp.Diagnostics.AddAttributeError(req.Path, "Invalid version_policy", err.Error())
	}
}

type versionCommandValidator struct{}

func (v versionCommandValidator) Description(_ context.Context) string {
	return "non-empty list of command arguments (executable name first, executed directly without a shell)"
}

func (v versionCommandValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (v versionCommandValidator) ValidateList(ctx context.Context, req validator.ListRequest, resp *validator.ListResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	var elems []types.String
	diags := req.ConfigValue.ElementsAs(ctx, &elems, false)
	resp.Diagnostics.Append(diags...)
	if resp.Diagnostics.HasError() {
		return
	}
	if len(elems) == 0 {
		resp.Diagnostics.AddAttributeError(req.Path, "Invalid version_command", "version_command must contain at least one element (executable name)")
		return
	}
	for i, elem := range elems {
		if elem.IsUnknown() {
			continue
		}
		if elem.IsNull() {
			resp.Diagnostics.AddAttributeError(req.Path, "Invalid version_command", fmt.Sprintf("version_command[%d] must not be null", i))
			return
		}
		if i == 0 && strings.TrimSpace(elem.ValueString()) == "" {
			resp.Diagnostics.AddAttributeError(req.Path, "Invalid version_command", "version_command[0] (executable name) must not be empty")
			return
		}
	}
}

func NewWingetPackageResource() resource.Resource {
	return &WingetPackageResource{}
}

func (r *WingetPackageResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_winget_package"
}

func (r *WingetPackageResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Manages a winget package with shared sync.Once list caching, version_policy support, and origin ownership protection.",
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
				Description: "Optional pinned (exact) or minimum (at_least) package version.",
			},
			"version_policy": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString(backend.VersionPolicyExact),
				Description: "Version convergence policy: 'exact' (default, exact match) or 'at_least' (install/upgrade when installed_version < version, never downgrade self-updated versions >= version).",
				Validators: []validator.String{
					versionPolicyValidator{},
				},
			},
			"version_command": schema.ListAttribute{
				Optional:    true,
				ElementType: types.StringType,
				Description: "Optional command argv (executed directly without a shell, e.g. [\"agy\", \"--version\"]) to probe the actual binary version for self-updating packages whose winget list metadata lags behind. Falls back to winget list on command or parse failure.",
				Validators: []validator.List{
					versionCommandValidator{},
				},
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
				Description: "Installed version observed via version_command (when configured and parseable) or winget list.",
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

func effectiveVersionPolicy(v types.String) string {
	if v.IsNull() || v.IsUnknown() || v.ValueString() == "" {
		return backend.VersionPolicyExact
	}
	return v.ValueString()
}

func wingetNeedsVersionInstall(installedVer, wantVer, policy string) bool {
	if wantVer == "" {
		return false
	}
	if policy == backend.VersionPolicyAtLeast {
		ok, err := backend.VersionAtLeast(installedVer, wantVer)
		if err == nil {
			return !ok
		}
		// Fallback if winget reported an unparseable version string (e.g. "Unknown").
		return installedVer != wantVer
	}
	return installedVer != wantVer
}

func (r *WingetPackageResource) resolveInstalledVersion(ctx context.Context, wingetVer string, versionCmd types.List) string {
	argv := listStrings(ctx, versionCmd)
	if len(argv) == 0 || strings.TrimSpace(argv[0]) == "" {
		return wingetVer
	}
	var runner backend.CommandRunner
	if r.cfg != nil && r.cfg.Backend != nil {
		runner = r.cfg.Backend.CommandRunner
	}
	if runner == nil {
		runner = backend.DefaultCommandRunner
	}
	out, err := runner(ctx, argv)
	if err != nil {
		return wingetVer
	}
	if ver, ok := backend.ExtractVersionFromOutput(out); ok {
		return ver
	}
	return wingetVer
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

	var plan wingetPackageModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if plan.VersionPolicy.IsUnknown() || plan.Version.IsUnknown() || plan.VersionCommand.IsUnknown() {
		return
	}

	policy := effectiveVersionPolicy(plan.VersionPolicy)
	if err := backend.ValidateVersionPolicy(policy); err != nil {
		resp.Diagnostics.AddError("Invalid version_policy", err.Error())
		return
	}
	wantVer := ""
	if !plan.Version.IsNull() {
		wantVer = plan.Version.ValueString()
	}
	if policy == backend.VersionPolicyAtLeast && wantVer != "" {
		if _, err := backend.ParseVersion(wantVer); err != nil {
			resp.Diagnostics.AddError("Invalid version for version_policy=at_least", err.Error())
			return
		}
	}

	// Create plan: leave computed attributes unknown for Create to populate.
	if req.State.Raw.IsNull() {
		return
	}

	// Update / Drift check plan
	var state wingetPackageModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}

	installedVer := state.InstalledVersion.ValueString()
	versionChanged := !plan.Version.Equal(state.Version)
	versionCmdChanged := !plan.VersionCommand.Equal(state.VersionCommand)
	needsInstall := wingetNeedsVersionInstall(installedVer, wantVer, policy)
	if policy == backend.VersionPolicyExact && state.Origin.ValueString() == "adopted" && !versionChanged {
		// Preserve existing exact-policy behavior for pre-existing adopted packages unless version config changes.
		needsInstall = false
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	if needsInstall || versionCmdChanged {
		plan.InstalledVersion = types.StringUnknown()
	} else {
		plan.InstalledVersion = state.InstalledVersion
	}
	resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
}

func (r *WingetPackageResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan wingetPackageModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	pkgID := plan.PackageID.ValueString()
	policy := effectiveVersionPolicy(plan.VersionPolicy)
	if err := backend.ValidateVersionPolicy(policy); err != nil {
		resp.Diagnostics.AddError("Invalid version_policy", err.Error())
		return
	}
	wantVer := ""
	if !plan.Version.IsNull() && !plan.Version.IsUnknown() {
		wantVer = plan.Version.ValueString()
	}
	if policy == backend.VersionPolicyAtLeast && wantVer != "" {
		if _, err := backend.ParseVersion(wantVer); err != nil {
			resp.Diagnostics.AddError("Invalid version for version_policy=at_least", err.Error())
			return
		}
	}

	source := plan.Source.ValueString()
	entry, found, err := r.cfg.Backend.Winget.FindInstalled(ctx, pkgID, source)
	if err != nil {
		resp.Diagnostics.AddError("Query winget list failed", err.Error())
		return
	}

	origin := "installed"
	installedVer := ""
	needInstall := !found
	if found {
		origin = "adopted"
		installedVer = r.resolveInstalledVersion(ctx, entry.Version, plan.VersionCommand)
		if policy == backend.VersionPolicyAtLeast && wingetNeedsVersionInstall(installedVer, wantVer, policy) {
			needInstall = true
		}
	}

	if needInstall {
		if err := r.cfg.Backend.Winget.Install(ctx, pkgID, wantVer, plan.Source.ValueString(), plan.Scope.ValueString()); err != nil {
			resp.Diagnostics.AddError("winget install failed", err.Error())
			return
		}
		after, ok, findErr := r.cfg.Backend.Winget.FindInstalled(ctx, pkgID, source)
		if findErr != nil {
			resp.Diagnostics.AddError("Verify winget install failed", findErr.Error())
			return
		}
		if ok {
			installedVer = r.resolveInstalledVersion(ctx, after.Version, plan.VersionCommand)
		} else if wantVer != "" {
			installedVer = wantVer
		}
	}

	plan.ID = types.StringValue(strings.ToLower(pkgID))
	plan.VersionPolicy = types.StringValue(policy)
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
	entry, found, err := r.cfg.Backend.Winget.FindInstalled(ctx, state.PackageID.ValueString(), state.Source.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Query winget list failed", err.Error())
		return
	}
	if !found {
		resp.State.RemoveResource(ctx)
		return
	}
	installedVer := r.resolveInstalledVersion(ctx, entry.Version, state.VersionCommand)
	state.InstalledVersion = types.StringValue(installedVer)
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
	policy := effectiveVersionPolicy(plan.VersionPolicy)
	if err := backend.ValidateVersionPolicy(policy); err != nil {
		resp.Diagnostics.AddError("Invalid version_policy", err.Error())
		return
	}
	wantVer := ""
	if !plan.Version.IsNull() && !plan.Version.IsUnknown() {
		wantVer = plan.Version.ValueString()
	}
	if policy == backend.VersionPolicyAtLeast && wantVer != "" {
		if _, err := backend.ParseVersion(wantVer); err != nil {
			resp.Diagnostics.AddError("Invalid version for version_policy=at_least", err.Error())
			return
		}
	}

	installedVer := state.InstalledVersion.ValueString()
	if !plan.VersionCommand.Equal(state.VersionCommand) {
		if entry, ok, err := r.cfg.Backend.Winget.FindInstalled(ctx, pkgID, plan.Source.ValueString()); err == nil && ok {
			installedVer = r.resolveInstalledVersion(ctx, entry.Version, plan.VersionCommand)
		} else {
			installedVer = r.resolveInstalledVersion(ctx, installedVer, plan.VersionCommand)
		}
	}
	if wingetNeedsVersionInstall(installedVer, wantVer, policy) {
		if err := r.cfg.Backend.Winget.Install(ctx, pkgID, wantVer, plan.Source.ValueString(), plan.Scope.ValueString()); err != nil {
			resp.Diagnostics.AddError("winget update failed", err.Error())
			return
		}
		if after, ok, err := r.cfg.Backend.Winget.FindInstalled(ctx, pkgID, plan.Source.ValueString()); err == nil && ok {
			installedVer = r.resolveInstalledVersion(ctx, after.Version, plan.VersionCommand)
		} else {
			installedVer = wantVer
		}
	}

	plan.ID = state.ID
	plan.VersionPolicy = types.StringValue(policy)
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
