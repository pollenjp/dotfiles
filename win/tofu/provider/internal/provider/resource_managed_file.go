package provider

import (
	"context"
	"errors"
	"fmt"
	"os"
	"path/filepath"

	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
)

var (
	_ resource.Resource                = &ManagedFileResource{}
	_ resource.ResourceWithConfigure   = &ManagedFileResource{}
	_ resource.ResourceWithModifyPlan  = &ManagedFileResource{}
	_ resource.ResourceWithImportState = &ManagedFileResource{}
)

// ManagedFileResource manages a file with 3-way conflict protection on Update and Destroy.
type ManagedFileResource struct {
	cfg *ProviderConfig
}

type managedFileModel struct {
	ID                  types.String `tfsdk:"id"`
	Path                types.String `tfsdk:"path"`
	Content             types.String `tfsdk:"content"`
	Source              types.String `tfsdk:"source"`
	BackupOnForce       types.Bool   `tfsdk:"backup_on_force"`
	RemoveEmptyParent   types.Bool   `tfsdk:"remove_empty_parent"`
	ForceDestroyAdopted types.Bool   `tfsdk:"force_destroy_adopted"`
	Origin              types.String `tfsdk:"origin"`
	DesiredSHA256       types.String `tfsdk:"desired_sha256"`
	LastAppliedSHA256   types.String `tfsdk:"last_applied_sha256"`
	CurrentSHA256       types.String `tfsdk:"current_sha256"`
}

func NewManagedFileResource() resource.Resource {
	return &ManagedFileResource{}
}

func (r *ManagedFileResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_managed_file"
}

func (r *ManagedFileResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Manages a local file with 3-way conflict detection (Base/Actual/Desired) in ModifyPlan.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"path": schema.StringAttribute{
				Required:    true,
				Description: "Destination file path.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"content": schema.StringAttribute{
				Optional:    true,
				Description: "Inline UTF-8 file content (mutually exclusive with source).",
			},
			"source": schema.StringAttribute{
				Optional:    true,
				Description: "Path to a source file to copy (mutually exclusive with content).",
			},
			"backup_on_force": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(true),
				Description: "Take a .dotfiles-bak-<timestamp> backup before overwriting or deleting a drifted file under --force.",
			},
			"remove_empty_parent": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "Remove empty parent directory after deleting the file.",
			},
			"force_destroy_adopted": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "Allow deleting a file with origin=adopted on destroy.",
			},
			"origin": schema.StringAttribute{
				Computed:    true,
				Description: "Ownership origin: 'installed' (created by dotfiles) or 'adopted' (pre-existing).",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"desired_sha256": schema.StringAttribute{
				Computed:    true,
				Description: "SHA-256 of the desired content.",
			},
			"last_applied_sha256": schema.StringAttribute{
				Computed:    true,
				Description: "SHA-256 recorded at the last apply (3-way Base).",
			},
			"current_sha256": schema.StringAttribute{
				Computed:    true,
				Description: "SHA-256 observed on disk during refresh (3-way Actual).",
			},
		},
	}
}

func (r *ManagedFileResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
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

func resolveDesiredFileBytes(content, source types.String) ([]byte, error) {
	hasContent := !content.IsNull() && !content.IsUnknown()
	hasSource := !source.IsNull() && !source.IsUnknown() && source.ValueString() != ""
	if hasContent == hasSource {
		return nil, errors.New("exactly one of 'content' or 'source' must be set")
	}
	if hasContent {
		return []byte(content.ValueString()), nil
	}
	b, err := os.ReadFile(source.ValueString())
	if err != nil {
		return nil, fmt.Errorf("read source file %s: %w", source.ValueString(), err)
	}
	return b, nil
}

func readDiskFile(filePath string) ([]byte, string, bool, error) {
	b, err := os.ReadFile(filePath)
	if err != nil {
		if os.IsNotExist(err) {
			return nil, "", false, nil
		}
		return nil, "", false, err
	}
	return b, backend.SHA256Hex(b), true, nil
}

func (r *ManagedFileResource) ModifyPlan(ctx context.Context, req resource.ModifyPlanRequest, resp *resource.ModifyPlanResponse) {
	force := r.cfg != nil && r.cfg.Force

	// 1. Destroy plan: req.Plan.Raw.IsNull()
	if req.Plan.Raw.IsNull() {
		if req.State.Raw.IsNull() {
			return
		}
		var state managedFileModel
		resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
		if resp.Diagnostics.HasError() {
			return
		}
		filePath := state.Path.ValueString()
		actualBytes, actualHash, exists, err := readDiskFile(filePath)
		if err != nil {
			resp.Diagnostics.AddError("Read file failed", err.Error())
			return
		}
		if !exists {
			return
		}
		if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
			resp.Diagnostics.AddWarning(
				"origin=adopted のファイルを保護します",
				fmt.Sprintf("%s は既存ファイル (origin=adopted) のため、Destroy では実物を削除せず state から外します。", filePath),
			)
			return
		}
		baseHash := state.LastAppliedSHA256.ValueString()
		if backend.HasDestroyConflict(baseHash, actualHash) {
			if !force {
				diff := backend.SimpleLineDiff("actual ("+filePath+")", string(actualBytes), "base (last_applied)", "(前回適用 SHA-256: "+baseHash+")")
				resp.Diagnostics.AddError(
					fmt.Sprintf("%s managed_file の削除を停止: %s", backend.ConflictMarker, filePath),
					backend.FormatConflictDetail("削除 (destroy)", filePath, baseHash, actualHash, "", diff, ""),
				)
				return
			}
			resp.Diagnostics.AddWarning(
				"DOTFILES_FORCE=1 で衝突ファイルを退避後に削除します",
				fmt.Sprintf("%s は前回適用 (%s) から変更されています (%s)。退避バックアップ後に削除します。", filePath, baseHash, actualHash),
			)
		}
		return
	}

	var plan managedFileModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if plan.Path.IsUnknown() || plan.Content.IsUnknown() || plan.Source.IsUnknown() {
		return
	}

	desiredBytes, err := resolveDesiredFileBytes(plan.Content, plan.Source)
	if err != nil {
		resp.Diagnostics.AddError("Invalid managed_file configuration", err.Error())
		return
	}
	desiredHash := backend.SHA256Hex(desiredBytes)
	filePath := plan.Path.ValueString()
	actualBytes, actualHash, exists, err := readDiskFile(filePath)
	if err != nil {
		resp.Diagnostics.AddError("Read file failed", err.Error())
		return
	}

	// 2. Create plan: req.State.Raw.IsNull()
	if req.State.Raw.IsNull() {
		if exists && actualHash != desiredHash && !force {
			diff := backend.SimpleLineDiff("actual ("+filePath+")", string(actualBytes), "desired", string(desiredBytes))
			resp.Diagnostics.AddError(
				fmt.Sprintf("%s 既存ファイルと内容が異なるため配置を停止: %s", backend.ConflictMarker, filePath),
				backend.FormatConflictDetail("新規配置 (create)", filePath, "(記録なし)", actualHash, desiredHash, diff, ""),
			)
			return
		}
		plan.ID = types.StringValue(filePath)
		plan.DesiredSHA256 = types.StringValue(desiredHash)
		plan.LastAppliedSHA256 = types.StringValue(desiredHash)
		plan.CurrentSHA256 = types.StringValue(desiredHash)
		if exists && actualHash == desiredHash {
			plan.Origin = types.StringValue("adopted")
		} else {
			plan.Origin = types.StringValue("installed")
		}
		resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
		return
	}

	// 3. Update / Drift check plan
	var state managedFileModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}

	baseHash := state.LastAppliedSHA256.ValueString()
	if exists && backend.HasUpdateConflict(baseHash, actualHash, desiredHash) {
		if !force {
			diff := backend.SimpleLineDiff("actual ("+filePath+")", string(actualBytes), "desired", string(desiredBytes))
			resp.Diagnostics.AddError(
				fmt.Sprintf("%s managed_file の上書きを停止: %s", backend.ConflictMarker, filePath),
				backend.FormatConflictDetail("更新 (update)", filePath, baseHash, actualHash, desiredHash, diff, ""),
			)
			return
		}
		resp.Diagnostics.AddWarning(
			"DOTFILES_FORCE=1 で衝突ファイルを退避後に上書きします",
			fmt.Sprintf("%s は前回適用 (%s) から変更されています (%s)。退避バックアップ後に上書きします。", filePath, baseHash, actualHash),
		)
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.DesiredSHA256 = types.StringValue(desiredHash)
	plan.LastAppliedSHA256 = types.StringValue(desiredHash)
	plan.CurrentSHA256 = types.StringValue(desiredHash)
	resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
}

func (r *ManagedFileResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan managedFileModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	desiredBytes, err := resolveDesiredFileBytes(plan.Content, plan.Source)
	if err != nil {
		resp.Diagnostics.AddError("Invalid managed_file configuration", err.Error())
		return
	}
	desiredHash := backend.SHA256Hex(desiredBytes)
	filePath := plan.Path.ValueString()

	_, actualHash, exists, err := readDiskFile(filePath)
	if err != nil {
		resp.Diagnostics.AddError("Read file failed", err.Error())
		return
	}

	origin := "installed"
	if exists {
		if actualHash == desiredHash {
			origin = "adopted"
		} else {
			if !r.cfg.Force {
				resp.Diagnostics.AddError(
					fmt.Sprintf("%s 既存ファイルと内容が異なるため配置を停止: %s", backend.ConflictMarker, filePath),
					"DOTFILES_FORCE=1 または --force なしで既存ファイルを上書きできません。",
				)
				return
			}
			if plan.BackupOnForce.ValueBool() {
				if _, bakErr := backend.BackupFile(filePath, r.cfg.Backend.Now()); bakErr != nil {
					resp.Diagnostics.AddError("Backup failed", bakErr.Error())
					return
				}
			}
		}
	}

	if origin == "installed" {
		if err := os.MkdirAll(filepath.Dir(filePath), 0o755); err != nil {
			resp.Diagnostics.AddError("Create parent directory failed", err.Error())
			return
		}
		if err := os.WriteFile(filePath, desiredBytes, 0o644); err != nil {
			resp.Diagnostics.AddError("Write file failed", err.Error())
			return
		}
	}

	plan.ID = types.StringValue(filePath)
	plan.Origin = types.StringValue(origin)
	plan.DesiredSHA256 = types.StringValue(desiredHash)
	plan.LastAppliedSHA256 = types.StringValue(desiredHash)
	plan.CurrentSHA256 = types.StringValue(desiredHash)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *ManagedFileResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state managedFileModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	filePath := state.Path.ValueString()
	_, actualHash, exists, err := readDiskFile(filePath)
	if err != nil {
		resp.Diagnostics.AddError("Read file failed", err.Error())
		return
	}
	if !exists {
		resp.State.RemoveResource(ctx)
		return
	}
	state.CurrentSHA256 = types.StringValue(actualHash)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *ManagedFileResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state managedFileModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	desiredBytes, err := resolveDesiredFileBytes(plan.Content, plan.Source)
	if err != nil {
		resp.Diagnostics.AddError("Invalid managed_file configuration", err.Error())
		return
	}
	desiredHash := backend.SHA256Hex(desiredBytes)
	filePath := plan.Path.ValueString()
	_, actualHash, exists, err := readDiskFile(filePath)
	if err != nil {
		resp.Diagnostics.AddError("Read file failed", err.Error())
		return
	}

	baseHash := state.LastAppliedSHA256.ValueString()
	if exists && backend.HasUpdateConflict(baseHash, actualHash, desiredHash) {
		if !r.cfg.Force {
			resp.Diagnostics.AddError(
				fmt.Sprintf("%s managed_file の上書きを停止: %s", backend.ConflictMarker, filePath),
				"3-way 衝突のため上書きを中止しました。",
			)
			return
		}
		if plan.BackupOnForce.ValueBool() {
			if _, bakErr := backend.BackupFile(filePath, r.cfg.Backend.Now()); bakErr != nil {
				resp.Diagnostics.AddError("Backup failed", bakErr.Error())
				return
			}
		}
	}

	if err := os.MkdirAll(filepath.Dir(filePath), 0o755); err != nil {
		resp.Diagnostics.AddError("Create parent directory failed", err.Error())
		return
	}
	if err := os.WriteFile(filePath, desiredBytes, 0o644); err != nil {
		resp.Diagnostics.AddError("Write file failed", err.Error())
		return
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.DesiredSHA256 = types.StringValue(desiredHash)
	plan.LastAppliedSHA256 = types.StringValue(desiredHash)
	plan.CurrentSHA256 = types.StringValue(desiredHash)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *ManagedFileResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state managedFileModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	filePath := state.Path.ValueString()
	_, actualHash, exists, err := readDiskFile(filePath)
	if err != nil {
		resp.Diagnostics.AddError("Read file failed", err.Error())
		return
	}
	if !exists {
		return
	}

	force := r.cfg != nil && r.cfg.Force
	if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
		resp.Diagnostics.AddWarning(
			"origin=adopted のファイルを保護しました",
			fmt.Sprintf("%s は既存ファイルのため削除せず state から外しました。", filePath),
		)
		return
	}

	baseHash := state.LastAppliedSHA256.ValueString()
	if backend.HasDestroyConflict(baseHash, actualHash) {
		if !force {
			resp.Diagnostics.AddError(
				fmt.Sprintf("%s managed_file の削除を停止: %s", backend.ConflictMarker, filePath),
				"3-way 衝突のため削除を中止しました。",
			)
			return
		}
		if state.BackupOnForce.ValueBool() {
			if _, bakErr := backend.BackupFile(filePath, r.cfg.Backend.Now()); bakErr != nil {
				resp.Diagnostics.AddError("Backup failed", bakErr.Error())
				return
			}
		}
	}

	if err := os.Remove(filePath); err != nil && !os.IsNotExist(err) {
		resp.Diagnostics.AddError("Remove file failed", err.Error())
		return
	}
	if state.RemoveEmptyParent.ValueBool() {
		_ = os.Remove(filepath.Dir(filePath))
	}
}

func (r *ManagedFileResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	filePath := req.ID
	_, actualHash, exists, err := readDiskFile(filePath)
	if err != nil {
		resp.Diagnostics.AddError("Import read failed", err.Error())
		return
	}
	if !exists {
		resp.Diagnostics.AddError("Import file not found", fmt.Sprintf("%s が存在しません", filePath))
		return
	}
	resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root("id"), filePath)...)
	resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root("path"), filePath)...)
	resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root("origin"), "adopted")...)
	resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root("last_applied_sha256"), actualHash)...)
	resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root("current_sha256"), actualHash)...)
}
