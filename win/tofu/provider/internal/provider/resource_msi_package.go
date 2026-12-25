package provider

import (
	"context"
	"encoding/hex"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
)

var (
	_ resource.Resource               = &MsiPackageResource{}
	_ resource.ResourceWithConfigure  = &MsiPackageResource{}
	_ resource.ResourceWithModifyPlan = &MsiPackageResource{}
)

// MsiPackageResource manages a per-user MSI package with SHA-256 verification and origin protection.
type MsiPackageResource struct {
	cfg *ProviderConfig
}

type msiPackageModel struct {
	ID                   types.String `tfsdk:"id"`
	Name                 types.String `tfsdk:"name"`
	Version              types.String `tfsdk:"version"`
	URL                  types.String `tfsdk:"url"`
	SHA256               types.String `tfsdk:"sha256"`
	ProductCode          types.String `tfsdk:"product_code"`
	DisplayNamePrefix    types.String `tfsdk:"display_name_prefix"`
	InstallArgs          types.List   `tfsdk:"install_args"`
	ForceDestroyAdopted  types.Bool   `tfsdk:"force_destroy_adopted"`
	Origin               types.String `tfsdk:"origin"`
	InstalledProductCode types.String `tfsdk:"installed_product_code"`
	InstalledVersion     types.String `tfsdk:"installed_version"`
	InstalledDisplayName types.String `tfsdk:"installed_display_name"`
}

func NewMsiPackageResource() resource.Resource {
	return &MsiPackageResource{}
}

func (r *MsiPackageResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_msi_package"
}

func (r *MsiPackageResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Manages a per-user MSI package with SHA-256 download verification, msiexec silent install/uninstall, and origin ownership protection.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"name": schema.StringAttribute{
				Required:    true,
				Description: "Logical package name.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"version": schema.StringAttribute{
				Required:    true,
				Description: "Pinned MSI package version.",
			},
			"url": schema.StringAttribute{
				Required:    true,
				Description: "MSI download URL (https://, http://, or file:// for testing).",
			},
			"sha256": schema.StringAttribute{
				Required:    true,
				Description: "Expected 64-char hex SHA-256 of the MSI artifact.",
			},
			"product_code": schema.StringAttribute{
				Optional:    true,
				Description: "Optional MSI ProductCode GUID for HKCU Uninstall lookup and msiexec /x.",
			},
			"display_name_prefix": schema.StringAttribute{
				Optional:    true,
				Description: "Optional DisplayName prefix to locate the installed package under HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall.",
			},
			"install_args": schema.ListAttribute{
				Optional:    true,
				ElementType: types.StringType,
				Description: "Optional extra arguments passed to msiexec /i (e.g. ALLUSERS=0).",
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
			"installed_product_code": schema.StringAttribute{
				Computed:    true,
				Description: "ProductCode observed after installation or adoption.",
			},
			"installed_version": schema.StringAttribute{
				Computed:    true,
				Description: "DisplayVersion observed in HKCU Uninstall registry.",
			},
			"installed_display_name": schema.StringAttribute{
				Computed:    true,
				Description: "DisplayName observed in HKCU Uninstall registry.",
			},
		},
	}
}

func (r *MsiPackageResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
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

func buildMsiQuery(m *msiPackageModel) backend.MsiQuery {
	q := backend.MsiQuery{}
	if !m.ProductCode.IsNull() && !m.ProductCode.IsUnknown() {
		q.ProductCode = strings.TrimSpace(m.ProductCode.ValueString())
	}
	if !m.DisplayNamePrefix.IsNull() && !m.DisplayNamePrefix.IsUnknown() {
		q.DisplayNamePrefix = strings.TrimSpace(m.DisplayNamePrefix.ValueString())
	}
	if !m.Version.IsNull() && !m.Version.IsUnknown() {
		q.PreferredVersion = strings.TrimSpace(m.Version.ValueString())
	}
	return q
}

func validateHexSHA256(raw string) (string, error) {
	s := strings.ToLower(strings.TrimSpace(raw))
	if len(s) != 64 {
		return "", fmt.Errorf("sha256 must be 64 hex characters, got length %d", len(s))
	}
	if _, err := hex.DecodeString(s); err != nil {
		return "", fmt.Errorf("sha256 must be valid hexadecimal: %w", err)
	}
	return s, nil
}

func (r *MsiPackageResource) ModifyPlan(ctx context.Context, req resource.ModifyPlanRequest, resp *resource.ModifyPlanResponse) {
	if req.Plan.Raw.IsNull() {
		if req.State.Raw.IsNull() {
			return
		}
		var state msiPackageModel
		resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
		if resp.Diagnostics.HasError() {
			return
		}
		force := r.cfg != nil && r.cfg.Force
		if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
			resp.Diagnostics.AddWarning(
				"origin=adopted の MSI パッケージを保護します",
				fmt.Sprintf("%s は既存導入済み (origin=adopted) のため、Destroy では msiexec /x を実行せず state から外します。", state.Name.ValueString()),
			)
		}
		return
	}

	var plan msiPackageModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if !plan.ProductCode.IsUnknown() && !plan.DisplayNamePrefix.IsUnknown() {
		q := buildMsiQuery(&plan)
		if q.ProductCode == "" && q.DisplayNamePrefix == "" {
			resp.Diagnostics.AddError(
				"Invalid msi_package configuration",
				"at least one of 'product_code' or 'display_name_prefix' must be set to detect installed state",
			)
			return
		}
	}
	if !plan.SHA256.IsUnknown() && !plan.SHA256.IsNull() {
		if _, err := validateHexSHA256(plan.SHA256.ValueString()); err != nil {
			resp.Diagnostics.AddError("Invalid sha256", err.Error())
		}
	}
}

func (r *MsiPackageResource) downloadAndInstall(ctx context.Context, plan *msiPackageModel) (backend.MsiProduct, error) {
	wantHash, err := validateHexSHA256(plan.SHA256.ValueString())
	if err != nil {
		return backend.MsiProduct{}, err
	}
	data, err := fetchURLBytes(ctx, r.cfg.Backend.HTTPClient, plan.URL.ValueString())
	if err != nil {
		return backend.MsiProduct{}, err
	}
	actualHash := backend.SHA256Hex(data)
	if actualHash != wantHash {
		return backend.MsiProduct{}, fmt.Errorf("SHA-256 mismatch for %s: expected %s, got %s", plan.URL.ValueString(), wantHash, actualHash)
	}

	tmpDir, err := os.MkdirTemp("", "windotfiles-msi-*")
	if err != nil {
		return backend.MsiProduct{}, fmt.Errorf("create temp dir for MSI: %w", err)
	}
	defer func() { _ = os.RemoveAll(tmpDir) }()

	safeName := sanitizeFileStem(plan.Name.ValueString())
	msiPath := filepath.Join(tmpDir, safeName+".msi")
	if err := os.WriteFile(msiPath, data, 0o600); err != nil {
		return backend.MsiProduct{}, fmt.Errorf("write temp MSI %s: %w", msiPath, err)
	}

	extraArgs := listStrings(ctx, plan.InstallArgs)
	if err := r.cfg.Backend.Msi.Install(ctx, msiPath, extraArgs); err != nil {
		return backend.MsiProduct{}, err
	}

	q := buildMsiQuery(plan)
	prod, found, err := r.cfg.Backend.Msi.FindInstalled(ctx, q)
	if err != nil {
		return backend.MsiProduct{}, fmt.Errorf("verify MSI installation failed: %w", err)
	}
	if !found {
		return backend.MsiProduct{}, fmt.Errorf("MSI package %q was installed but could not be detected via query (product_code=%q, display_name_prefix=%q)", plan.Name.ValueString(), q.ProductCode, q.DisplayNamePrefix)
	}
	return prod, nil
}

func sanitizeFileStem(name string) string {
	var b strings.Builder
	for _, r := range name {
		if (r >= 'a' && r <= 'z') || (r >= 'A' && r <= 'Z') || (r >= '0' && r <= '9') || r == '-' || r == '_' {
			b.WriteRune(r)
		} else {
			b.WriteByte('_')
		}
	}
	if b.Len() == 0 {
		return "package"
	}
	return b.String()
}

func (r *MsiPackageResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan msiPackageModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	q := buildMsiQuery(&plan)
	if q.ProductCode == "" && q.DisplayNamePrefix == "" {
		resp.Diagnostics.AddError("Invalid msi_package configuration", "at least one of 'product_code' or 'display_name_prefix' must be set")
		return
	}

	existing, found, err := r.cfg.Backend.Msi.FindInstalled(ctx, q)
	if err != nil {
		resp.Diagnostics.AddError("Query installed MSI failed", err.Error())
		return
	}

	origin := "installed"
	prod := existing
	if found {
		origin = "adopted"
	} else {
		prod, err = r.downloadAndInstall(ctx, &plan)
		if err != nil {
			resp.Diagnostics.AddError("Install MSI package failed", err.Error())
			return
		}
	}

	plan.ID = types.StringValue(strings.ToLower(plan.Name.ValueString()))
	plan.Origin = types.StringValue(origin)
	plan.InstalledProductCode = types.StringValue(backend.NormalizeProductCode(prod.ProductCode))
	plan.InstalledVersion = types.StringValue(prod.Version)
	plan.InstalledDisplayName = types.StringValue(prod.DisplayName)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *MsiPackageResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state msiPackageModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}

	var prod backend.MsiProduct
	var found bool
	var err error

	if !state.InstalledProductCode.IsNull() && state.InstalledProductCode.ValueString() != "" {
		prod, found, err = r.cfg.Backend.Msi.FindInstalled(ctx, backend.MsiQuery{
			ProductCode: state.InstalledProductCode.ValueString(),
		})
		if err != nil {
			resp.Diagnostics.AddError("Query installed MSI failed", err.Error())
			return
		}
	}
	if !found {
		q := buildMsiQuery(&state)
		if q.ProductCode != "" || q.DisplayNamePrefix != "" {
			prod, found, err = r.cfg.Backend.Msi.FindInstalled(ctx, q)
			if err != nil {
				resp.Diagnostics.AddError("Query installed MSI failed", err.Error())
				return
			}
		}
	}

	if !found {
		resp.State.RemoveResource(ctx)
		return
	}

	state.InstalledProductCode = types.StringValue(backend.NormalizeProductCode(prod.ProductCode))
	state.InstalledVersion = types.StringValue(prod.Version)
	state.InstalledDisplayName = types.StringValue(prod.DisplayName)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *MsiPackageResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state msiPackageModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}

	prod, err := r.downloadAndInstall(ctx, &plan)
	if err != nil {
		resp.Diagnostics.AddError("Update MSI package failed", err.Error())
		return
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.InstalledProductCode = types.StringValue(backend.NormalizeProductCode(prod.ProductCode))
	plan.InstalledVersion = types.StringValue(prod.Version)
	plan.InstalledDisplayName = types.StringValue(prod.DisplayName)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *MsiPackageResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state msiPackageModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	force := r.cfg != nil && r.cfg.Force
	if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
		resp.Diagnostics.AddWarning(
			"origin=adopted の MSI パッケージを保護しました",
			fmt.Sprintf("%s は既存導入済みのため msiexec /x を実行せず state から外しました。", state.Name.ValueString()),
		)
		return
	}

	code := strings.TrimSpace(state.InstalledProductCode.ValueString())
	if code == "" && !state.ProductCode.IsNull() {
		code = strings.TrimSpace(state.ProductCode.ValueString())
	}
	if code == "" {
		resp.Diagnostics.AddError(
			"Missing product_code for MSI uninstall",
			fmt.Sprintf("package %s has no installed_product_code or product_code to pass to msiexec /x", state.Name.ValueString()),
		)
		return
	}
	if err := r.cfg.Backend.Msi.Uninstall(ctx, code); err != nil {
		resp.Diagnostics.AddError("Uninstall MSI package failed", err.Error())
	}
}
