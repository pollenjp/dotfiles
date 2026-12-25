package provider

import (
	"context"
	"fmt"
	"os"
	"path/filepath"

	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/boolplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
)

var (
	_ resource.Resource               = &JsonMergeResource{}
	_ resource.ResourceWithConfigure  = &JsonMergeResource{}
	_ resource.ResourceWithModifyPlan = &JsonMergeResource{}
)

// JsonMergeResource declaratively manages a subset of keys inside a JSON object file,
// preserving unmanaged keys, guarding managed leaves with 3-way conflict detection,
// and restoring or removing managed leaves on update and destroy.
type JsonMergeResource struct {
	cfg *ProviderConfig
}

type jsonMergeModel struct {
	ID                  types.String `tfsdk:"id"`
	Path                types.String `tfsdk:"path"`
	ManagedJSON         types.String `tfsdk:"managed_json"`
	CreateIfMissing     types.Bool   `tfsdk:"create_if_missing"`
	BackupOnForce       types.Bool   `tfsdk:"backup_on_force"`
	RemoveEmptyFile     types.Bool   `tfsdk:"remove_empty_file"`
	ForceDestroyAdopted types.Bool   `tfsdk:"force_destroy_adopted"`
	Origin              types.String `tfsdk:"origin"`
	HadFile             types.Bool   `tfsdk:"had_file"`
	PreviousValuesJSON  types.String `tfsdk:"previous_values_json"`
	LastAppliedJSON     types.String `tfsdk:"last_applied_json"`
	CurrentManagedJSON  types.String `tfsdk:"current_managed_json"`
}

type jsonObjectValidator struct{}

func (v jsonObjectValidator) Description(_ context.Context) string {
	return "value must be a valid JSON object ({...})"
}

func (v jsonObjectValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (v jsonObjectValidator) ValidateString(_ context.Context, req validator.StringRequest, resp *validator.StringResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	if _, err := backend.ParseJSONObject(req.ConfigValue.ValueString()); err != nil {
		resp.Diagnostics.AddAttributeError(
			req.Path,
			"Invalid managed_json value",
			fmt.Sprintf("managed_json must be a valid JSON object: %v", err),
		)
	}
}

func NewJsonMergeResource() resource.Resource {
	return &JsonMergeResource{}
}

func (r *JsonMergeResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_json_merge"
}

func (r *JsonMergeResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Declaratively merges managed JSON keys into a local JSON file while preserving unmanaged keys, with 3-way conflict protection and key-level restore/removal on destroy.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"path": schema.StringAttribute{
				Required:    true,
				Description: "Destination JSON file path.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"managed_json": schema.StringAttribute{
				Required:    true,
				Description: "JSON object string (typically via jsonencode({...})) containing the keys managed by dotfiles. Root must be a JSON object.",
				Validators: []validator.String{
					jsonObjectValidator{},
				},
			},
			"create_if_missing": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(true),
				Description: "Create the target JSON file if it does not exist.",
			},
			"backup_on_force": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(true),
				Description: "Take a .dotfiles-bak-<timestamp> backup before overwriting or reverting a conflicted JSON file under --force.",
			},
			"remove_empty_file": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "Remove the file on destroy if removing managed keys leaves {} and the file did not exist prior to Create (had_file == false).",
			},
			"force_destroy_adopted": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "Allow reverting/removing managed keys when origin=adopted on destroy.",
			},
			"origin": schema.StringAttribute{
				Computed:    true,
				Description: "Ownership origin: 'installed' or 'adopted'.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"had_file": schema.BoolAttribute{
				Computed:    true,
				Description: "Whether the target JSON file already existed prior to Create.",
				PlanModifiers: []planmodifier.Bool{
					boolplanmodifier.UseStateForUnknown(),
				},
			},
			"previous_values_json": schema.StringAttribute{
				Computed:    true,
				Description: "Canonical JSON recording pre-existing values of managed leaves captured prior to Create/Update.",
			},
			"last_applied_json": schema.StringAttribute{
				Computed:    true,
				Description: "Canonical JSON of managed leaves recorded at the last apply (3-way Base).",
			},
			"current_managed_json": schema.StringAttribute{
				Computed:    true,
				Description: "Canonical JSON of managed leaves currently observed on disk (3-way Actual).",
			},
		},
	}
}

func (r *JsonMergeResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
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

func readJSONObjectFile(filePath string) (map[string]any, bool, error) {
	b, err := os.ReadFile(filePath)
	if err != nil {
		if os.IsNotExist(err) {
			return nil, false, nil
		}
		return nil, false, fmt.Errorf("read JSON file %s: %w", filePath, err)
	}
	obj, err := backend.ParseJSONObject(string(b))
	if err != nil {
		return nil, true, fmt.Errorf("parse JSON file %s: %w", filePath, err)
	}
	return obj, true, nil
}

func parseStateJSONObject(raw types.String) (map[string]any, error) {
	if raw.IsNull() || raw.IsUnknown() || raw.ValueString() == "" {
		return map[string]any{}, nil
	}
	return backend.ParseJSONObject(raw.ValueString())
}

func writeJSONObjectFile(filePath string, obj map[string]any) error {
	formatted, err := backend.FormatJSONFile(obj)
	if err != nil {
		return err
	}
	if err := os.MkdirAll(filepath.Dir(filePath), 0o755); err != nil {
		return fmt.Errorf("create parent directory for %s: %w", filePath, err)
	}
	if err := os.WriteFile(filePath, formatted, 0o644); err != nil {
		return fmt.Errorf("write JSON file %s: %w", filePath, err)
	}
	return nil
}

func (r *JsonMergeResource) ModifyPlan(ctx context.Context, req resource.ModifyPlanRequest, resp *resource.ModifyPlanResponse) {
	force := r.cfg != nil && r.cfg.Force

	// 1. Destroy plan
	if req.Plan.Raw.IsNull() {
		if req.State.Raw.IsNull() {
			return
		}
		var state jsonMergeModel
		resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
		if resp.Diagnostics.HasError() {
			return
		}
		filePath := state.Path.ValueString()
		doc, exists, err := readJSONObjectFile(filePath)
		if err != nil {
			resp.Diagnostics.AddError("Read JSON file failed", err.Error())
			return
		}
		if !exists {
			return
		}
		if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
			resp.Diagnostics.AddWarning(
				"origin=adopted の JSON 設定を保護します",
				fmt.Sprintf("%s は既存設定と一致 (origin=adopted) のため、Destroy では実ファイルを変更せず state から外します。", filePath),
			)
			return
		}
		baseObj, err := parseStateJSONObject(state.LastAppliedJSON)
		if err != nil {
			resp.Diagnostics.AddError("Parse last_applied_json failed", err.Error())
			return
		}
		prevObj, err := parseStateJSONObject(state.PreviousValuesJSON)
		if err != nil {
			resp.Diagnostics.AddError("Parse previous_values_json failed", err.Error())
			return
		}
		conflicts := backend.DetectJSONDestroyConflicts(doc, baseObj, prevObj)
		if len(conflicts) > 0 {
			if !force {
				resp.Diagnostics.AddError(
					fmt.Sprintf("%s json_merge の撤去を停止: %s", backend.ConflictMarker, filePath),
					backend.FormatJSONConflicts("撤去 (destroy)", filePath, conflicts),
				)
				return
			}
			resp.Diagnostics.AddWarning(
				"DOTFILES_FORCE=1 で衝突 JSON ファイルを退避後に撤去します",
				fmt.Sprintf("%s 内の %d 件の管理キーが手動変更されています。退避バックアップ後に管理キーのみ撤去します。", filePath, len(conflicts)),
			)
		}
		return
	}

	var plan jsonMergeModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if plan.Path.IsUnknown() || plan.ManagedJSON.IsUnknown() || plan.CreateIfMissing.IsUnknown() {
		return
	}

	desiredObj, err := backend.ParseJSONObject(plan.ManagedJSON.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Invalid managed_json", err.Error())
		return
	}
	desiredCanon, err := backend.CanonicalJSON(desiredObj)
	if err != nil {
		resp.Diagnostics.AddError("Canonicalize managed_json failed", err.Error())
		return
	}

	filePath := plan.Path.ValueString()
	doc, exists, err := readJSONObjectFile(filePath)
	if err != nil {
		resp.Diagnostics.AddError("Read JSON file failed", err.Error())
		return
	}

	// 2. Create plan
	if req.State.Raw.IsNull() {
		if !exists && !plan.CreateIfMissing.ValueBool() {
			resp.Diagnostics.AddError(
				"Target JSON file does not exist",
				fmt.Sprintf("%s が存在せず、create_if_missing = false のため新規作成できません。", filePath),
			)
			return
		}
		var prevObj map[string]any
		origin := "installed"
		if exists {
			prevObj = backend.ExtractPreviousValues(doc, desiredObj)
			if backend.AllManagedLeavesMatch(doc, desiredObj) {
				origin = "adopted"
			}
		} else {
			prevObj = map[string]any{}
		}
		prevCanon, err := backend.CanonicalJSON(prevObj)
		if err != nil {
			resp.Diagnostics.AddError("Canonicalize previous_values_json failed", err.Error())
			return
		}
		plan.ID = types.StringValue(filePath)
		plan.Origin = types.StringValue(origin)
		plan.HadFile = types.BoolValue(exists)
		plan.PreviousValuesJSON = types.StringValue(prevCanon)
		plan.LastAppliedJSON = types.StringValue(desiredCanon)
		plan.CurrentManagedJSON = types.StringValue(desiredCanon)
		resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
		return
	}

	// 3. Update / Drift check plan
	var state jsonMergeModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if !exists && !plan.CreateIfMissing.ValueBool() {
		resp.Diagnostics.AddError(
			"Target JSON file does not exist",
			fmt.Sprintf("%s が存在せず、create_if_missing = false のため更新できません。", filePath),
		)
		return
	}

	baseObj, err := parseStateJSONObject(state.LastAppliedJSON)
	if err != nil {
		resp.Diagnostics.AddError("Parse last_applied_json failed", err.Error())
		return
	}
	prevObj, err := parseStateJSONObject(state.PreviousValuesJSON)
	if err != nil {
		resp.Diagnostics.AddError("Parse previous_values_json failed", err.Error())
		return
	}

	if exists {
		conflicts := backend.DetectJSONUpdateConflicts(doc, baseObj, desiredObj, prevObj)
		if len(conflicts) > 0 {
			if !force {
				resp.Diagnostics.AddError(
					fmt.Sprintf("%s json_merge の更新を停止: %s", backend.ConflictMarker, filePath),
					backend.FormatJSONConflicts("更新 (update)", filePath, conflicts),
				)
				return
			}
			resp.Diagnostics.AddWarning(
				"DOTFILES_FORCE=1 で衝突 JSON ファイルを退避後に更新します",
				fmt.Sprintf("%s 内の %d 件の管理キーが手動変更されています。退避バックアップ後に強制適用します。", filePath, len(conflicts)),
			)
		}
	}

	_, nextPrev := backend.ApplyJSONMerge(doc, baseObj, desiredObj, prevObj)
	nextPrevCanon, err := backend.CanonicalJSON(nextPrev)
	if err != nil {
		resp.Diagnostics.AddError("Canonicalize previous_values_json failed", err.Error())
		return
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.HadFile = state.HadFile
	plan.PreviousValuesJSON = types.StringValue(nextPrevCanon)
	plan.LastAppliedJSON = types.StringValue(desiredCanon)
	plan.CurrentManagedJSON = types.StringValue(desiredCanon)
	resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
}

func (r *JsonMergeResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan jsonMergeModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}

	desiredObj, err := backend.ParseJSONObject(plan.ManagedJSON.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Invalid managed_json", err.Error())
		return
	}
	desiredCanon, err := backend.CanonicalJSON(desiredObj)
	if err != nil {
		resp.Diagnostics.AddError("Canonicalize managed_json failed", err.Error())
		return
	}

	filePath := plan.Path.ValueString()
	doc, exists, err := readJSONObjectFile(filePath)
	if err != nil {
		resp.Diagnostics.AddError("Read JSON file failed", err.Error())
		return
	}
	if !exists && !plan.CreateIfMissing.ValueBool() {
		resp.Diagnostics.AddError(
			"Target JSON file does not exist",
			fmt.Sprintf("%s が存在せず、create_if_missing = false のため新規作成できません。", filePath),
		)
		return
	}

	origin := "installed"
	var prevObj map[string]any
	if exists {
		prevObj = backend.ExtractPreviousValues(doc, desiredObj)
		if backend.AllManagedLeavesMatch(doc, desiredObj) {
			origin = "adopted"
		} else {
			merged, _ := backend.ApplyJSONMerge(doc, map[string]any{}, desiredObj, map[string]any{})
			if err := writeJSONObjectFile(filePath, merged); err != nil {
				resp.Diagnostics.AddError("Write merged JSON file failed", err.Error())
				return
			}
		}
	} else {
		prevObj = map[string]any{}
		merged, _ := backend.ApplyJSONMerge(map[string]any{}, map[string]any{}, desiredObj, map[string]any{})
		if err := writeJSONObjectFile(filePath, merged); err != nil {
			resp.Diagnostics.AddError("Create JSON file failed", err.Error())
			return
		}
	}

	prevCanon, err := backend.CanonicalJSON(prevObj)
	if err != nil {
		resp.Diagnostics.AddError("Canonicalize previous_values_json failed", err.Error())
		return
	}

	plan.ID = types.StringValue(filePath)
	plan.Origin = types.StringValue(origin)
	plan.HadFile = types.BoolValue(exists)
	plan.PreviousValuesJSON = types.StringValue(prevCanon)
	plan.LastAppliedJSON = types.StringValue(desiredCanon)
	plan.CurrentManagedJSON = types.StringValue(desiredCanon)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *JsonMergeResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state jsonMergeModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}

	filePath := state.Path.ValueString()
	doc, exists, err := readJSONObjectFile(filePath)
	if err != nil {
		resp.Diagnostics.AddError("Read JSON file failed", err.Error())
		return
	}
	if !exists {
		resp.State.RemoveResource(ctx)
		return
	}

	baseObj, err := parseStateJSONObject(state.LastAppliedJSON)
	if err != nil {
		resp.Diagnostics.AddError("Parse last_applied_json failed", err.Error())
		return
	}

	subset := backend.ExtractManagedSubset(doc, baseObj)
	if backend.JSONValuesEqual(subset, baseObj) {
		state.CurrentManagedJSON = state.LastAppliedJSON
	} else {
		curCanon, err := backend.CanonicalJSON(subset)
		if err != nil {
			resp.Diagnostics.AddError("Canonicalize current_managed_json failed", err.Error())
			return
		}
		state.CurrentManagedJSON = types.StringValue(curCanon)
	}
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *JsonMergeResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state jsonMergeModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}

	desiredObj, err := backend.ParseJSONObject(plan.ManagedJSON.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Invalid managed_json", err.Error())
		return
	}
	desiredCanon, err := backend.CanonicalJSON(desiredObj)
	if err != nil {
		resp.Diagnostics.AddError("Canonicalize managed_json failed", err.Error())
		return
	}

	baseObj, err := parseStateJSONObject(state.LastAppliedJSON)
	if err != nil {
		resp.Diagnostics.AddError("Parse last_applied_json failed", err.Error())
		return
	}
	prevObj, err := parseStateJSONObject(state.PreviousValuesJSON)
	if err != nil {
		resp.Diagnostics.AddError("Parse previous_values_json failed", err.Error())
		return
	}

	filePath := plan.Path.ValueString()
	doc, exists, err := readJSONObjectFile(filePath)
	if err != nil {
		resp.Diagnostics.AddError("Read JSON file failed", err.Error())
		return
	}
	if !exists && !plan.CreateIfMissing.ValueBool() {
		resp.Diagnostics.AddError(
			"Target JSON file does not exist",
			fmt.Sprintf("%s が存在せず、create_if_missing = false のため更新できません。", filePath),
		)
		return
	}

	if exists {
		conflicts := backend.DetectJSONUpdateConflicts(doc, baseObj, desiredObj, prevObj)
		if len(conflicts) > 0 {
			if r.cfg == nil || !r.cfg.Force {
				resp.Diagnostics.AddError(
					fmt.Sprintf("%s json_merge の更新を停止: %s", backend.ConflictMarker, filePath),
					"3-way 衝突のため更新を中止しました。",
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

	merged, nextPrev := backend.ApplyJSONMerge(doc, baseObj, desiredObj, prevObj)
	if err := writeJSONObjectFile(filePath, merged); err != nil {
		resp.Diagnostics.AddError("Write merged JSON file failed", err.Error())
		return
	}

	nextPrevCanon, err := backend.CanonicalJSON(nextPrev)
	if err != nil {
		resp.Diagnostics.AddError("Canonicalize previous_values_json failed", err.Error())
		return
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.HadFile = state.HadFile
	plan.PreviousValuesJSON = types.StringValue(nextPrevCanon)
	plan.LastAppliedJSON = types.StringValue(desiredCanon)
	plan.CurrentManagedJSON = types.StringValue(desiredCanon)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *JsonMergeResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state jsonMergeModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}

	filePath := state.Path.ValueString()
	doc, exists, err := readJSONObjectFile(filePath)
	if err != nil {
		resp.Diagnostics.AddError("Read JSON file failed", err.Error())
		return
	}
	if !exists {
		return
	}

	force := r.cfg != nil && r.cfg.Force
	if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
		resp.Diagnostics.AddWarning(
			"origin=adopted の JSON 設定を保護しました",
			fmt.Sprintf("%s は既存設定と一致のため実ファイルを変更せず state から外しました。", filePath),
		)
		return
	}

	baseObj, err := parseStateJSONObject(state.LastAppliedJSON)
	if err != nil {
		resp.Diagnostics.AddError("Parse last_applied_json failed", err.Error())
		return
	}
	prevObj, err := parseStateJSONObject(state.PreviousValuesJSON)
	if err != nil {
		resp.Diagnostics.AddError("Parse previous_values_json failed", err.Error())
		return
	}

	conflicts := backend.DetectJSONDestroyConflicts(doc, baseObj, prevObj)
	if len(conflicts) > 0 {
		if !force {
			resp.Diagnostics.AddError(
				fmt.Sprintf("%s json_merge の撤去を停止: %s", backend.ConflictMarker, filePath),
				"3-way 衝突のため撤去を中止しました。",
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

	reverted := backend.RevertJSONMerge(doc, baseObj, prevObj)
	if len(reverted) == 0 && state.RemoveEmptyFile.ValueBool() && !state.HadFile.ValueBool() {
		if err := os.Remove(filePath); err != nil && !os.IsNotExist(err) {
			resp.Diagnostics.AddError("Remove empty JSON file failed", err.Error())
		}
		return
	}

	if err := writeJSONObjectFile(filePath, reverted); err != nil {
		resp.Diagnostics.AddError("Write reverted JSON file failed", err.Error())
	}
}
