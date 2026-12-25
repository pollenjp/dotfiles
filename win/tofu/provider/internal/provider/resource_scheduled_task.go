package provider

import (
	"context"
	"fmt"

	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/int64default"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
)

var (
	_ resource.Resource               = &ScheduledTaskResource{}
	_ resource.ResourceWithConfigure  = &ScheduledTaskResource{}
	_ resource.ResourceWithModifyPlan = &ScheduledTaskResource{}
)

// ScheduledTaskResource manages a user-level Windows Scheduled Task with origin protection
// and ModifyPlan 3-way conflict guards based on canonical spec SHA-256.
type ScheduledTaskResource struct {
	cfg *ProviderConfig
}

type scheduledTaskModel struct {
	ID                    types.String `tfsdk:"id"`
	TaskName              types.String `tfsdk:"task_name"`
	TaskPath              types.String `tfsdk:"task_path"`
	Execute               types.String `tfsdk:"execute"`
	Arguments             types.String `tfsdk:"arguments"`
	WorkingDir            types.String `tfsdk:"working_dir"`
	TriggerType           types.String `tfsdk:"trigger_type"`
	DailyTime             types.String `tfsdk:"daily_time"`
	IntervalMinutes       types.Int64  `tfsdk:"interval_minutes"`
	Description           types.String `tfsdk:"description"`
	Enabled               types.Bool   `tfsdk:"enabled"`
	ForceDestroyAdopted   types.Bool   `tfsdk:"force_destroy_adopted"`
	Origin                types.String `tfsdk:"origin"`
	LastAppliedSpecSHA256 types.String `tfsdk:"last_applied_spec_sha256"`
	CurrentSpecSHA256     types.String `tfsdk:"current_spec_sha256"`
}

func NewScheduledTaskResource() resource.Resource {
	return &ScheduledTaskResource{}
}

func (r *ScheduledTaskResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_scheduled_task"
}

func (r *ScheduledTaskResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Manages a user-level Windows Scheduled Task with origin protection and ModifyPlan 3-way conflict detection.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"task_name": schema.StringAttribute{
				Required:    true,
				Description: "Scheduled task name.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"task_path": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString(`\dotfiles\`),
				Description: `Task Scheduler folder path (default: '\dotfiles\').`,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"execute": schema.StringAttribute{
				Required:    true,
				Description: "Executable path to launch.",
			},
			"arguments": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString(""),
				Description: "Optional arguments string passed to the executable.",
			},
			"working_dir": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString(""),
				Description: "Optional working directory for the task action.",
			},
			"trigger_type": schema.StringAttribute{
				Required:    true,
				Description: "Trigger type: 'logon', 'daily', or 'interval'.",
			},
			"daily_time": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString(""),
				Description: "Time of day in HH:MM (00:00..23:59) when trigger_type is 'daily'.",
			},
			"interval_minutes": schema.Int64Attribute{
				Optional:    true,
				Computed:    true,
				Default:     int64default.StaticInt64(0),
				Description: "Repetition interval in minutes (>= 1) when trigger_type is 'interval'.",
			},
			"description": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString(""),
				Description: "Optional task description.",
			},
			"enabled": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(true),
				Description: "Whether the scheduled task is enabled.",
			},
			"force_destroy_adopted": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "Allow deleting a task with origin=adopted on destroy.",
			},
			"origin": schema.StringAttribute{
				Computed:    true,
				Description: "Ownership origin: 'installed' or 'adopted'.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"last_applied_spec_sha256": schema.StringAttribute{
				Computed:    true,
				Description: "SHA-256 of the canonical task spec at last apply (3-way Base).",
			},
			"current_spec_sha256": schema.StringAttribute{
				Computed:    true,
				Description: "SHA-256 of the task spec observed on the system (3-way Actual).",
			},
		},
	}
}

func (r *ScheduledTaskResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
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

func modelToTaskSpec(m *scheduledTaskModel) (backend.ScheduledTaskSpec, error) {
	return backend.NormalizeScheduledTaskSpec(backend.ScheduledTaskSpec{
		TaskName:        m.TaskName.ValueString(),
		TaskPath:        m.TaskPath.ValueString(),
		Execute:         m.Execute.ValueString(),
		Arguments:       m.Arguments.ValueString(),
		WorkingDir:      m.WorkingDir.ValueString(),
		TriggerType:     m.TriggerType.ValueString(),
		DailyTime:       m.DailyTime.ValueString(),
		IntervalMinutes: m.IntervalMinutes.ValueInt64(),
		Description:     m.Description.ValueString(),
		Enabled:         m.Enabled.ValueBool(),
	})
}

func taskTargetID(taskPath, taskName string) string {
	return backend.NormalizeTaskPath(taskPath) + taskName
}

func (r *ScheduledTaskResource) ModifyPlan(ctx context.Context, req resource.ModifyPlanRequest, resp *resource.ModifyPlanResponse) {
	if r.cfg == nil {
		return
	}
	force := r.cfg.Force

	// 1. Destroy plan
	if req.Plan.Raw.IsNull() {
		if req.State.Raw.IsNull() {
			return
		}
		var state scheduledTaskModel
		resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
		if resp.Diagnostics.HasError() {
			return
		}
		target := taskTargetID(state.TaskPath.ValueString(), state.TaskName.ValueString())
		cur, exists, err := r.cfg.Backend.TaskScheduler.Get(ctx, state.TaskPath.ValueString(), state.TaskName.ValueString())
		if err != nil {
			resp.Diagnostics.AddError("Read scheduled task failed", err.Error())
			return
		}
		if !exists {
			return
		}
		if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
			resp.Diagnostics.AddWarning(
				"origin=adopted のスケジュールタスクを保護します",
				fmt.Sprintf("%s は既存タスク (origin=adopted) のため、Destroy では削除せず state から外します。", target),
			)
			return
		}
		baseHash := state.LastAppliedSpecSHA256.ValueString()
		actualHash := backend.SpecSHA256(cur)
		if backend.HasDestroyConflict(baseHash, actualHash) {
			if !force {
				diff := backend.SimpleLineDiff("actual ("+target+")", backend.FormatTaskSpecSummary(cur), "base (last_applied)", "(前回適用 spec SHA-256: "+baseHash+")")
				resp.Diagnostics.AddError(
					fmt.Sprintf("%s scheduled_task の削除を停止: %s", backend.ConflictMarker, target),
					backend.FormatConflictDetail("削除 (destroy)", target, baseHash, actualHash, "", diff, ""),
				)
				return
			}
			resp.Diagnostics.AddWarning(
				"DOTFILES_FORCE=1 で衝突スケジュールタスクを削除します",
				fmt.Sprintf("%s は前回適用 (%s) から変更されています (%s)。強制適用により削除します。", target, baseHash, actualHash),
			)
		}
		return
	}

	var plan scheduledTaskModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if plan.TaskName.IsUnknown() || plan.TaskPath.IsUnknown() || plan.Execute.IsUnknown() || plan.TriggerType.IsUnknown() {
		return
	}
	if plan.Arguments.IsUnknown() || plan.WorkingDir.IsUnknown() || plan.DailyTime.IsUnknown() || plan.IntervalMinutes.IsUnknown() || plan.Description.IsUnknown() || plan.Enabled.IsUnknown() {
		return
	}

	desired, err := modelToTaskSpec(&plan)
	if err != nil {
		resp.Diagnostics.AddError("Invalid scheduled_task configuration", err.Error())
		return
	}
	desiredHash := backend.SpecSHA256(desired)
	target := taskTargetID(desired.TaskPath, desired.TaskName)

	// 2. Create plan
	if req.State.Raw.IsNull() {
		cur, exists, err := r.cfg.Backend.TaskScheduler.Get(ctx, desired.TaskPath, desired.TaskName)
		if err != nil {
			resp.Diagnostics.AddError("Read scheduled task failed", err.Error())
			return
		}
		actualHash := ""
		if exists {
			actualHash = backend.SpecSHA256(cur)
			if actualHash != desiredHash && !force {
				diff := backend.SimpleLineDiff("actual ("+target+")", backend.FormatTaskSpecSummary(cur), "desired", backend.FormatTaskSpecSummary(desired))
				resp.Diagnostics.AddError(
					fmt.Sprintf("%s 既存スケジュールタスクと設定が異なるため作成を停止: %s", backend.ConflictMarker, target),
					backend.FormatConflictDetail("新規作成 (create)", target, "(記録なし)", actualHash, desiredHash, diff, ""),
				)
				return
			}
		}
		plan.ID = types.StringValue(target)
		if exists && actualHash == desiredHash {
			plan.Origin = types.StringValue("adopted")
		} else {
			plan.Origin = types.StringValue("installed")
		}
		plan.LastAppliedSpecSHA256 = types.StringValue(desiredHash)
		plan.CurrentSpecSHA256 = types.StringValue(desiredHash)
		resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
		return
	}

	// 3. Update / Drift check plan
	var state scheduledTaskModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	cur, exists, err := r.cfg.Backend.TaskScheduler.Get(ctx, desired.TaskPath, desired.TaskName)
	if err != nil {
		resp.Diagnostics.AddError("Read scheduled task failed", err.Error())
		return
	}
	baseHash := state.LastAppliedSpecSHA256.ValueString()
	if exists {
		actualHash := backend.SpecSHA256(cur)
		if backend.HasUpdateConflict(baseHash, actualHash, desiredHash) {
			if !force {
				diff := backend.SimpleLineDiff("actual ("+target+")", backend.FormatTaskSpecSummary(cur), "desired", backend.FormatTaskSpecSummary(desired))
				resp.Diagnostics.AddError(
					fmt.Sprintf("%s scheduled_task の上書きを停止: %s", backend.ConflictMarker, target),
					backend.FormatConflictDetail("更新 (update)", target, baseHash, actualHash, desiredHash, diff, ""),
				)
				return
			}
			resp.Diagnostics.AddWarning(
				"DOTFILES_FORCE=1 で衝突スケジュールタスクを上書きします",
				fmt.Sprintf("%s は前回適用 (%s) から変更されています (%s)。強制適用により上書きします。", target, baseHash, actualHash),
			)
		}
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.LastAppliedSpecSHA256 = types.StringValue(desiredHash)
	plan.CurrentSpecSHA256 = types.StringValue(desiredHash)
	resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
}

func (r *ScheduledTaskResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan scheduledTaskModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	desired, err := modelToTaskSpec(&plan)
	if err != nil {
		resp.Diagnostics.AddError("Invalid scheduled_task configuration", err.Error())
		return
	}
	desiredHash := backend.SpecSHA256(desired)
	target := taskTargetID(desired.TaskPath, desired.TaskName)

	cur, exists, err := r.cfg.Backend.TaskScheduler.Get(ctx, desired.TaskPath, desired.TaskName)
	if err != nil {
		resp.Diagnostics.AddError("Read scheduled task failed", err.Error())
		return
	}

	origin := "installed"
	if exists {
		actualHash := backend.SpecSHA256(cur)
		if actualHash == desiredHash {
			origin = "adopted"
		} else if !r.cfg.Force {
			resp.Diagnostics.AddError(
				fmt.Sprintf("%s 既存スケジュールタスクと設定が異なるため作成を停止: %s", backend.ConflictMarker, target),
				"DOTFILES_FORCE=1 または --force なしで既存タスクを上書きできません。",
			)
			return
		}
	}

	if origin == "installed" {
		if err := r.cfg.Backend.TaskScheduler.Upsert(ctx, desired); err != nil {
			resp.Diagnostics.AddError("Create scheduled task failed", err.Error())
			return
		}
	}

	plan.ID = types.StringValue(target)
	plan.Origin = types.StringValue(origin)
	plan.LastAppliedSpecSHA256 = types.StringValue(desiredHash)
	plan.CurrentSpecSHA256 = types.StringValue(desiredHash)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *ScheduledTaskResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state scheduledTaskModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	cur, exists, err := r.cfg.Backend.TaskScheduler.Get(ctx, state.TaskPath.ValueString(), state.TaskName.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Read scheduled task failed", err.Error())
		return
	}
	if !exists {
		resp.State.RemoveResource(ctx)
		return
	}
	state.CurrentSpecSHA256 = types.StringValue(backend.SpecSHA256(cur))
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *ScheduledTaskResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state scheduledTaskModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	desired, err := modelToTaskSpec(&plan)
	if err != nil {
		resp.Diagnostics.AddError("Invalid scheduled_task configuration", err.Error())
		return
	}
	desiredHash := backend.SpecSHA256(desired)
	target := taskTargetID(desired.TaskPath, desired.TaskName)

	cur, exists, err := r.cfg.Backend.TaskScheduler.Get(ctx, desired.TaskPath, desired.TaskName)
	if err != nil {
		resp.Diagnostics.AddError("Read scheduled task failed", err.Error())
		return
	}
	baseHash := state.LastAppliedSpecSHA256.ValueString()
	if exists && backend.HasUpdateConflict(baseHash, backend.SpecSHA256(cur), desiredHash) && !r.cfg.Force {
		resp.Diagnostics.AddError(
			fmt.Sprintf("%s scheduled_task の上書きを停止: %s", backend.ConflictMarker, target),
			"3-way 衝突のため上書きを中止しました。",
		)
		return
	}

	if err := r.cfg.Backend.TaskScheduler.Upsert(ctx, desired); err != nil {
		resp.Diagnostics.AddError("Update scheduled task failed", err.Error())
		return
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.LastAppliedSpecSHA256 = types.StringValue(desiredHash)
	plan.CurrentSpecSHA256 = types.StringValue(desiredHash)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *ScheduledTaskResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state scheduledTaskModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	target := taskTargetID(state.TaskPath.ValueString(), state.TaskName.ValueString())
	force := r.cfg != nil && r.cfg.Force
	if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
		resp.Diagnostics.AddWarning(
			"origin=adopted のスケジュールタスクを保護しました",
			fmt.Sprintf("%s は既存タスクのため削除せず state から外しました。", target),
		)
		return
	}

	cur, exists, err := r.cfg.Backend.TaskScheduler.Get(ctx, state.TaskPath.ValueString(), state.TaskName.ValueString())
	if err != nil {
		resp.Diagnostics.AddError("Read scheduled task failed", err.Error())
		return
	}
	if !exists {
		return
	}

	baseHash := state.LastAppliedSpecSHA256.ValueString()
	if backend.HasDestroyConflict(baseHash, backend.SpecSHA256(cur)) && !force {
		resp.Diagnostics.AddError(
			fmt.Sprintf("%s scheduled_task の削除を停止: %s", backend.ConflictMarker, target),
			"3-way 衝突のため削除を中止しました。",
		)
		return
	}

	if err := r.cfg.Backend.TaskScheduler.Delete(ctx, state.TaskPath.ValueString(), state.TaskName.ValueString()); err != nil {
		resp.Diagnostics.AddError("Delete scheduled task failed", err.Error())
	}
}
