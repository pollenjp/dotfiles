package provider

import (
	"context"
	"errors"
	"fmt"
	"sort"
	"strings"

	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
)

const vscodeExtensionsResourceID = "vscode-extensions"

var (
	_ resource.Resource               = &VSCodeExtensionsResource{}
	_ resource.ResourceWithConfigure  = &VSCodeExtensionsResource{}
	_ resource.ResourceWithModifyPlan = &VSCodeExtensionsResource{}
)

// VSCodeExtensionsResource declaratively manages VS Code extensions pinned to exact versions
// and optionally prunes unmanaged extensions with explicit plan/apply diagnostics.
type VSCodeExtensionsResource struct {
	cfg *ProviderConfig
}

type vscodeExtensionsModel struct {
	ID                  types.String `tfsdk:"id"`
	Extensions          types.Map    `tfsdk:"extensions"`
	PruneUnmanaged      types.Bool   `tfsdk:"prune_unmanaged"`
	CodeCommand         types.String `tfsdk:"code_command"`
	InstalledExtensions types.Map    `tfsdk:"installed_extensions"`
	UnmanagedExtensions types.Map    `tfsdk:"unmanaged_extensions"`
}

type vscodeExtensionsMapValidator struct{}

func (v vscodeExtensionsMapValidator) Description(_ context.Context) string {
	return "map of valid VS Code extension IDs (<publisher>.<name>, unique case-insensitively) to exact version strings"
}

func (v vscodeExtensionsMapValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (v vscodeExtensionsMapValidator) ValidateMap(ctx context.Context, req validator.MapRequest, resp *validator.MapResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	var elems map[string]types.String
	diags := req.ConfigValue.ElementsAs(ctx, &elems, false)
	resp.Diagnostics.Append(diags...)
	if resp.Diagnostics.HasError() {
		return
	}

	keys := make([]string, 0, len(elems))
	for k := range elems {
		keys = append(keys, k)
	}
	sort.Strings(keys)

	seenLower := make(map[string]string, len(keys))
	for _, rawID := range keys {
		if err := backend.ValidateVSCodeExtensionID(rawID); err != nil {
			resp.Diagnostics.AddAttributeError(req.Path, "Invalid VS Code extension ID", err.Error())
			continue
		}
		normID := backend.NormalizeVSCodeExtensionID(rawID)
		if prev, dup := seenLower[normID]; dup {
			resp.Diagnostics.AddAttributeError(
				req.Path,
				"Duplicate VS Code extension ID",
				fmt.Sprintf("extension IDs %q and %q collide after lowercase normalization (%q)", prev, rawID, normID),
			)
		} else {
			seenLower[normID] = rawID
		}

		val := elems[rawID]
		if val.IsUnknown() {
			continue
		}
		if val.IsNull() {
			resp.Diagnostics.AddAttributeError(
				req.Path,
				"Invalid VS Code extension version",
				fmt.Sprintf("extension %q version must not be null", rawID),
			)
			continue
		}
		if err := backend.ValidateVSCodeExtensionVersion(val.ValueString()); err != nil {
			resp.Diagnostics.AddAttributeError(
				req.Path,
				"Invalid VS Code extension version",
				fmt.Sprintf("extension %q: %v", rawID, err),
			)
		}
	}
}

type nonBlankStringValidator struct{}

func (v nonBlankStringValidator) Description(_ context.Context) string {
	return "value must not be empty or whitespace-only when set"
}

func (v nonBlankStringValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (v nonBlankStringValidator) ValidateString(_ context.Context, req validator.StringRequest, resp *validator.StringResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	if strings.TrimSpace(req.ConfigValue.ValueString()) == "" {
		resp.Diagnostics.AddAttributeError(req.Path, "Invalid code_command", "code_command must not be empty or whitespace-only when set")
	}
}

// NewVSCodeExtensionsResource constructs the windotfiles_vscode_extensions resource.
func NewVSCodeExtensionsResource() resource.Resource {
	return &VSCodeExtensionsResource{}
}

func (r *VSCodeExtensionsResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_vscode_extensions"
}

func (r *VSCodeExtensionsResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Declaratively manages VS Code extensions pinned to exact versions and optionally prunes unmanaged extensions.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"extensions": schema.MapAttribute{
				Required:    true,
				ElementType: types.StringType,
				Description: "Map of declared VS Code extension IDs to exact versions (IDs are compared and managed in lowercase).",
				Validators: []validator.Map{
					vscodeExtensionsMapValidator{},
				},
			},
			"prune_unmanaged": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(true),
				Description: "When true (default), automatically uninstall VS Code extensions not declared in extensions on apply.",
			},
			"code_command": schema.StringAttribute{
				Optional:    true,
				Description: "Optional explicit path or command name for the VS Code CLI (defaults to PATH code.cmd / code, then %LOCALAPPDATA% and %ProgramFiles% standard installs).",
				Validators: []validator.String{
					nonBlankStringValidator{},
				},
			},
			"installed_extensions": schema.MapAttribute{
				Computed:    true,
				ElementType: types.StringType,
				Description: "Declared extensions currently installed on the machine (lowercase ID -> version).",
			},
			"unmanaged_extensions": schema.MapAttribute{
				Computed:    true,
				ElementType: types.StringType,
				Description: "Undeclared extensions currently installed on the machine (lowercase ID -> version); planned to {} when prune_unmanaged is true.",
			},
		},
	}
}

func (r *VSCodeExtensionsResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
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

func (r *VSCodeExtensionsResource) vscodeClient() backend.VSCodeClient {
	if r.cfg != nil && r.cfg.Backend != nil && r.cfg.Backend.VSCode != nil {
		return r.cfg.Backend.VSCode
	}
	return backend.NewExecVSCodeClient(nil)
}

func effectiveCodeCommand(v types.String) string {
	if v.IsNull() || v.IsUnknown() {
		return ""
	}
	return strings.TrimSpace(v.ValueString())
}

func effectivePruneUnmanaged(v types.Bool) bool {
	if v.IsNull() || v.IsUnknown() {
		return true
	}
	return v.ValueBool()
}

func mapHasUnknownElement(ctx context.Context, m types.Map) bool {
	if m.IsUnknown() {
		return true
	}
	if m.IsNull() {
		return false
	}
	var elems map[string]types.String
	if diags := m.ElementsAs(ctx, &elems, false); diags.HasError() {
		return false
	}
	for _, v := range elems {
		if v.IsUnknown() {
			return true
		}
	}
	return false
}

func normalizeDesiredExtensions(ctx context.Context, m types.Map) (map[string]string, error) {
	if m.IsNull() || m.IsUnknown() {
		return map[string]string{}, nil
	}
	var raw map[string]string
	if diags := m.ElementsAs(ctx, &raw, false); diags.HasError() {
		return nil, fmt.Errorf("read extensions map: %s", diags.Errors()[0].Detail())
	}
	keys := make([]string, 0, len(raw))
	for k := range raw {
		keys = append(keys, k)
	}
	sort.Strings(keys)

	out := make(map[string]string, len(raw))
	seenOrig := make(map[string]string, len(raw))
	for _, k := range keys {
		if err := backend.ValidateVSCodeExtensionID(k); err != nil {
			return nil, err
		}
		ver := strings.TrimSpace(raw[k])
		if err := backend.ValidateVSCodeExtensionVersion(ver); err != nil {
			return nil, fmt.Errorf("extension %q: %w", k, err)
		}
		norm := backend.NormalizeVSCodeExtensionID(k)
		if prev, dup := seenOrig[norm]; dup {
			return nil, fmt.Errorf("duplicate extension IDs %q and %q after lowercase normalization", prev, k)
		}
		seenOrig[norm] = k
		out[norm] = ver
	}
	return out, nil
}

func readStringMap(ctx context.Context, m types.Map) map[string]string {
	if m.IsNull() || m.IsUnknown() {
		return map[string]string{}
	}
	var raw map[string]string
	if diags := m.ElementsAs(ctx, &raw, false); diags.HasError() || raw == nil {
		return map[string]string{}
	}
	out := make(map[string]string, len(raw))
	for k, v := range raw {
		out[backend.NormalizeVSCodeExtensionID(k)] = v
	}
	return out
}

func toTypesStringMap(ctx context.Context, m map[string]string) (types.Map, diag.Diagnostics) {
	if m == nil {
		m = map[string]string{}
	}
	return types.MapValueFrom(ctx, types.StringType, m)
}

func splitVSCodeExtensions(actual, desired map[string]string) (installed, unmanaged map[string]string) {
	installed = make(map[string]string)
	unmanaged = make(map[string]string)
	for id, ver := range actual {
		norm := backend.NormalizeVSCodeExtensionID(id)
		if _, ok := desired[norm]; ok {
			installed[norm] = ver
		} else {
			unmanaged[norm] = ver
		}
	}
	return installed, unmanaged
}

func stringMapsEqual(a, b map[string]string) bool {
	if len(a) != len(b) {
		return false
	}
	for k, va := range a {
		if vb, ok := b[k]; !ok || va != vb {
			return false
		}
	}
	return true
}

func copyStringMap(src map[string]string) map[string]string {
	dst := make(map[string]string, len(src))
	for k, v := range src {
		dst[k] = v
	}
	return dst
}

func formatVSCodeExtensionDetail(header string, specs []string) string {
	var b strings.Builder
	b.WriteString(header)
	for _, spec := range specs {
		b.WriteString("\n  - ")
		b.WriteString(spec)
	}
	return b.String()
}

func (r *VSCodeExtensionsResource) ModifyPlan(ctx context.Context, req resource.ModifyPlanRequest, resp *resource.ModifyPlanResponse) {
	// 1. Destroy plan: protect installed extensions from accidental removal.
	if req.Plan.Raw.IsNull() {
		if req.State.Raw.IsNull() {
			return
		}
		resp.Diagnostics.AddWarning(
			"VS Code 拡張機能を保護します",
			"windotfiles_vscode_extensions の撤去では実機の拡張機能をアンインストールせず、state からのみ安全に外します。",
		)
		return
	}

	var plan vscodeExtensionsModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if mapHasUnknownElement(ctx, plan.Extensions) || plan.PruneUnmanaged.IsUnknown() || plan.CodeCommand.IsUnknown() {
		return
	}

	desired, err := normalizeDesiredExtensions(ctx, plan.Extensions)
	if err != nil {
		resp.Diagnostics.AddError("Invalid windotfiles_vscode_extensions configuration", err.Error())
		return
	}
	prune := effectivePruneUnmanaged(plan.PruneUnmanaged)
	codeCmd := effectiveCodeCommand(plan.CodeCommand)

	installedPlanVal, d := toTypesStringMap(ctx, desired)
	resp.Diagnostics.Append(d...)
	if resp.Diagnostics.HasError() {
		return
	}
	emptyMapVal, d := toTypesStringMap(ctx, map[string]string{})
	resp.Diagnostics.Append(d...)
	if resp.Diagnostics.HasError() {
		return
	}

	// 2. Create plan: probe currently installed extensions to warn about any unmanaged extensions
	// that will be uninstalled on apply. If VS Code is not yet installed (e.g. being installed in
	// the same apply), emit a warning instead of aborting plan.
	if req.State.Raw.IsNull() {
		plan.ID = types.StringValue(vscodeExtensionsResourceID)
		plan.InstalledExtensions = installedPlanVal

		actual, listErr := r.vscodeClient().ListInstalled(ctx, codeCmd)
		if listErr != nil {
			if errors.Is(listErr, backend.ErrVSCodeNotFound) {
				resp.Diagnostics.AddWarning(
					"VS Code CLI (code) がまだ見つかりません",
					fmt.Sprintf("plan 時点で code CLI を検出できませんでした (%v)。apply 時に再探索して拡張機能を同期します。", listErr),
				)
				if prune {
					plan.UnmanagedExtensions = emptyMapVal
				} else {
					plan.UnmanagedExtensions = types.MapUnknown(types.StringType)
				}
				resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
				return
			}
			resp.Diagnostics.AddError("Query VS Code extensions failed", listErr.Error())
			return
		}

		actualDesired, actualUnmanaged := splitVSCodeExtensions(actual, desired)
		if prune {
			plan.UnmanagedExtensions = emptyMapVal
			if len(actualUnmanaged) > 0 {
				specs := backend.FormatVSCodeExtensionList(actualUnmanaged)
				resp.Diagnostics.AddWarning(
					fmt.Sprintf("宣言外の VS Code 拡張を %d 件アンインストール予定です", len(specs)),
					formatVSCodeExtensionDetail("apply 時に削除される宣言外の拡張機能:", specs),
				)
			}
		} else if stringMapsEqual(actualDesired, desired) {
			unmanagedVal, uDiag := toTypesStringMap(ctx, actualUnmanaged)
			resp.Diagnostics.Append(uDiag...)
			if resp.Diagnostics.HasError() {
				return
			}
			plan.UnmanagedExtensions = unmanagedVal
		} else {
			plan.UnmanagedExtensions = types.MapUnknown(types.StringType)
		}

		resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
		return
	}

	// 3. Update / Drift check plan: Read has refreshed state.InstalledExtensions and
	// state.UnmanagedExtensions from the live machine; merge them to re-classify against
	// the newly planned desired map (handling extensions removed from or added to config).
	var state vscodeExtensionsModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}

	actual := readStringMap(ctx, state.InstalledExtensions)
	for id, ver := range readStringMap(ctx, state.UnmanagedExtensions) {
		actual[id] = ver
	}
	actualDesired, actualUnmanaged := splitVSCodeExtensions(actual, desired)
	codeCmdChanged := !plan.CodeCommand.Equal(state.CodeCommand)

	plan.ID = state.ID
	plan.InstalledExtensions = installedPlanVal

	if prune {
		plan.UnmanagedExtensions = emptyMapVal
		if len(actualUnmanaged) > 0 {
			specs := backend.FormatVSCodeExtensionList(actualUnmanaged)
			resp.Diagnostics.AddWarning(
				fmt.Sprintf("宣言外の VS Code 拡張を %d 件アンインストール予定です", len(specs)),
				formatVSCodeExtensionDetail("apply 時に削除される宣言外の拡張機能:", specs),
			)
		}
	} else if !codeCmdChanged && stringMapsEqual(actualDesired, desired) {
		unmanagedVal, uDiag := toTypesStringMap(ctx, actualUnmanaged)
		resp.Diagnostics.Append(uDiag...)
		if resp.Diagnostics.HasError() {
			return
		}
		plan.UnmanagedExtensions = unmanagedVal
	} else {
		plan.UnmanagedExtensions = types.MapUnknown(types.StringType)
	}

	resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
}

func (r *VSCodeExtensionsResource) syncExtensions(
	ctx context.Context,
	codeCmd string,
	desired map[string]string,
	prune bool,
) (installed map[string]string, unmanaged map[string]string, diags diag.Diagnostics) {
	client := r.vscodeClient()
	actual, err := client.ListInstalled(ctx, codeCmd)
	if err != nil {
		diags.AddError("Query VS Code extensions failed", err.Error())
		return nil, nil, diags
	}

	desiredIDs := sortedStringMapKeys(desired)
	installedAny := false
	for _, id := range desiredIDs {
		wantVer := desired[id]
		if curVer, ok := actual[id]; ok && curVer == wantVer {
			continue
		}
		if err := client.Install(ctx, codeCmd, id, wantVer); err != nil {
			diags.AddError(
				fmt.Sprintf("VS Code 拡張のインストールに失敗しました: %s@%s", id, wantVer),
				err.Error(),
			)
			return nil, nil, diags
		}
		installedAny = true
	}

	if installedAny {
		actual, err = client.ListInstalled(ctx, codeCmd)
		if err != nil {
			diags.AddError("Verify VS Code extensions after install failed", err.Error())
			return nil, nil, diags
		}
	}

	var mismatches []string
	for _, id := range desiredIDs {
		wantVer := desired[id]
		gotVer, ok := actual[id]
		if !ok {
			mismatches = append(mismatches, fmt.Sprintf("%s (期待: %s, 実機: 未導入)", id, wantVer))
		} else if gotVer != wantVer {
			mismatches = append(mismatches, fmt.Sprintf("%s (期待: %s, 実機: %s)", id, wantVer, gotVer))
		}
	}
	if len(mismatches) > 0 {
		diags.AddError(
			"VS Code 拡張のバージョン同期が完了しませんでした",
			fmt.Sprintf("インストール後も期待バージョンと一致しない拡張があります:\n  - %s", strings.Join(mismatches, "\n  - ")),
		)
		return nil, nil, diags
	}

	if prune {
		_, initialUnmanaged := splitVSCodeExtensions(actual, desired)
		if len(initialUnmanaged) > 0 {
			remaining := copyStringMap(initialUnmanaged)
			lastErrs := make(map[string]error)

			for pass := 1; pass <= backend.MaxVSCodeUninstallPasses && len(remaining) > 0; pass++ {
				for _, id := range sortedStringMapKeys(remaining) {
					if err := client.Uninstall(ctx, codeCmd, id); err != nil {
						lastErrs[id] = err
					} else {
						delete(lastErrs, id)
					}
				}
				actual, err = client.ListInstalled(ctx, codeCmd)
				if err != nil {
					diags.AddError("Verify VS Code extensions after uninstall failed", err.Error())
					return nil, nil, diags
				}
				_, nextRemaining := splitVSCodeExtensions(actual, desired)
				if len(nextRemaining) == 0 {
					remaining = nextRemaining
					break
				}
				if len(nextRemaining) >= len(remaining) {
					remaining = nextRemaining
					break
				}
				remaining = nextRemaining
			}

			removedMap := make(map[string]string)
			for id, ver := range initialUnmanaged {
				if _, stillPresent := actual[id]; !stillPresent {
					removedMap[id] = ver
				}
			}
			removedSpecs := backend.FormatVSCodeExtensionList(removedMap)
			if len(removedSpecs) > 0 {
				diags.AddWarning(
					fmt.Sprintf("宣言外の VS Code 拡張を %d 件アンインストールしました", len(removedSpecs)),
					formatVSCodeExtensionDetail("削除した拡張機能:", removedSpecs),
				)
			}

			if len(remaining) > 0 {
				remIDs := sortedStringMapKeys(remaining)
				detailLines := make([]string, 0, len(remIDs))
				for _, id := range remIDs {
					ver := remaining[id]
					if lerr := lastErrs[id]; lerr != nil {
						detailLines = append(detailLines, fmt.Sprintf("  - %s@%s: %v", id, ver, lerr))
					} else {
						detailLines = append(detailLines, fmt.Sprintf("  - %s@%s: アンインストール後も残存しています", id, ver))
					}
				}
				diags.AddError(
					fmt.Sprintf("宣言外の VS Code 拡張 %d 件のアンインストールが完了しませんでした", len(remIDs)),
					fmt.Sprintf("最大 %d パスのアンインストール後も以下の拡張が残存しています:\n%s", backend.MaxVSCodeUninstallPasses, strings.Join(detailLines, "\n")),
				)
				return nil, nil, diags
			}
		}
	}

	installed, unmanaged = splitVSCodeExtensions(actual, desired)
	return installed, unmanaged, diags
}

func (r *VSCodeExtensionsResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan vscodeExtensionsModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}

	desired, err := normalizeDesiredExtensions(ctx, plan.Extensions)
	if err != nil {
		resp.Diagnostics.AddError("Invalid windotfiles_vscode_extensions configuration", err.Error())
		return
	}
	prune := effectivePruneUnmanaged(plan.PruneUnmanaged)
	codeCmd := effectiveCodeCommand(plan.CodeCommand)

	installed, unmanaged, syncDiags := r.syncExtensions(ctx, codeCmd, desired, prune)
	resp.Diagnostics.Append(syncDiags...)
	if resp.Diagnostics.HasError() {
		return
	}

	installedVal, d := toTypesStringMap(ctx, installed)
	resp.Diagnostics.Append(d...)
	unmanagedVal, d := toTypesStringMap(ctx, unmanaged)
	resp.Diagnostics.Append(d...)
	if resp.Diagnostics.HasError() {
		return
	}

	plan.ID = types.StringValue(vscodeExtensionsResourceID)
	plan.PruneUnmanaged = types.BoolValue(prune)
	plan.InstalledExtensions = installedVal
	plan.UnmanagedExtensions = unmanagedVal
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *VSCodeExtensionsResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state vscodeExtensionsModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}

	desired, err := normalizeDesiredExtensions(ctx, state.Extensions)
	if err != nil {
		resp.Diagnostics.AddError("Invalid windotfiles_vscode_extensions state", err.Error())
		return
	}

	actual, err := r.vscodeClient().ListInstalled(ctx, effectiveCodeCommand(state.CodeCommand))
	if err != nil {
		resp.Diagnostics.AddError("Query VS Code extensions failed", err.Error())
		return
	}

	installed, unmanaged := splitVSCodeExtensions(actual, desired)
	installedVal, d := toTypesStringMap(ctx, installed)
	resp.Diagnostics.Append(d...)
	unmanagedVal, d := toTypesStringMap(ctx, unmanaged)
	resp.Diagnostics.Append(d...)
	if resp.Diagnostics.HasError() {
		return
	}

	state.InstalledExtensions = installedVal
	state.UnmanagedExtensions = unmanagedVal
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *VSCodeExtensionsResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state vscodeExtensionsModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}

	desired, err := normalizeDesiredExtensions(ctx, plan.Extensions)
	if err != nil {
		resp.Diagnostics.AddError("Invalid windotfiles_vscode_extensions configuration", err.Error())
		return
	}
	prune := effectivePruneUnmanaged(plan.PruneUnmanaged)
	codeCmd := effectiveCodeCommand(plan.CodeCommand)

	installed, unmanaged, syncDiags := r.syncExtensions(ctx, codeCmd, desired, prune)
	resp.Diagnostics.Append(syncDiags...)
	if resp.Diagnostics.HasError() {
		return
	}

	installedVal, d := toTypesStringMap(ctx, installed)
	resp.Diagnostics.Append(d...)
	unmanagedVal, d := toTypesStringMap(ctx, unmanaged)
	resp.Diagnostics.Append(d...)
	if resp.Diagnostics.HasError() {
		return
	}

	plan.ID = state.ID
	plan.PruneUnmanaged = types.BoolValue(prune)
	plan.InstalledExtensions = installedVal
	plan.UnmanagedExtensions = unmanagedVal
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *VSCodeExtensionsResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state vscodeExtensionsModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	resp.Diagnostics.AddWarning(
		"VS Code 拡張機能を保護しました",
		"windotfiles_vscode_extensions の撤去では実機の拡張機能をアンインストールせず、state からのみ安全に外しました。",
	)
}
