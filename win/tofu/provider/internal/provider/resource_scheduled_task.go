package provider

import (
	"context"
	"fmt"

	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/int64default"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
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
	ID                         types.String `tfsdk:"id"`
	TaskName                   types.String `tfsdk:"task_name"`
	AppendUserSID              types.Bool   `tfsdk:"append_user_sid"`
	ResolvedTaskName           types.String `tfsdk:"resolved_task_name"`
	TaskPath                   types.String `tfsdk:"task_path"`
	Execute                    types.String `tfsdk:"execute"`
	Arguments                  types.String `tfsdk:"arguments"`
	WorkingDir                 types.String `tfsdk:"working_dir"`
	TriggerType                types.String `tfsdk:"trigger_type"`
	DailyTime                  types.String `tfsdk:"daily_time"`
	IntervalMinutes            types.Int64  `tfsdk:"interval_minutes"`
	MultipleInstances          types.String `tfsdk:"multiple_instances"`
	ExecutionTimeLimit         types.String `tfsdk:"execution_time_limit"`
	Hidden                     types.Bool   `tfsdk:"hidden"`
	Priority                   types.Int64  `tfsdk:"priority"`
	AllowStartIfOnBatteries    types.Bool   `tfsdk:"allow_start_if_on_batteries"`
	DontStopIfGoingOnBatteries types.Bool   `tfsdk:"dont_stop_if_going_on_batteries"`
	Description                types.String `tfsdk:"description"`
	Enabled                    types.Bool   `tfsdk:"enabled"`
	ForceDestroyAdopted        types.Bool   `tfsdk:"force_destroy_adopted"`
	Origin                     types.String `tfsdk:"origin"`
	LastAppliedSpecSHA256      types.String `tfsdk:"last_applied_spec_sha256"`
	CurrentSpecSHA256          types.String `tfsdk:"current_spec_sha256"`
}

type taskPriorityValidator struct{}

func (v taskPriorityValidator) Description(_ context.Context) string {
	return "integer between 1 and 10 (Task Scheduler priority, default: 7)"
}

func (v taskPriorityValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (v taskPriorityValidator) ValidateInt64(_ context.Context, req validator.Int64Request, resp *validator.Int64Response) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	val := req.ConfigValue.ValueInt64()
	if val < 1 || val > 10 {
		resp.Diagnostics.AddAttributeError(
			req.Path,
			"Invalid priority",
			fmt.Sprintf("priority must be between 1 and 10 (got %d)", val),
		)
	}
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
				Description: "Scheduled task name (or prefix when append_user_sid is true).",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"append_user_sid": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "When true, append '-<current Windows user SID>' to task_name to isolate per-user tasks in shared folders such as '\\'.",
			},
			"resolved_task_name": schema.StringAttribute{
				Computed:    true,
				Description: "Effective task name registered in Windows Task Scheduler (equals task_name or '<task_name>-<USER_SID>').",
			},
			"task_path": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString(`\dotfiles\`),
				Description: `Task Scheduler folder path (default: '\dotfiles\'; use '\' for root folder).`,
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
				Description: "Trigger type: 'logon', 'daily', 'interval', or 'logon_and_interval'.",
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
				Description: "Repetition interval in minutes (>= 1) when trigger_type is 'interval' or 'logon_and_interval'.",
			},
			"multiple_instances": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString(backend.DefaultMultipleInstances),
				Description: "Policy when task is already running: 'IgnoreNew' (default), 'Parallel', 'Queue', or 'StopExisting'.",
			},
			"execution_time_limit": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString(backend.DefaultExecutionTimeLimit),
				Description: "ISO 8601 execution time limit (default: 'PT72H'; use 'PT0S' for unlimited).",
			},
			"hidden": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "Whether the scheduled task is hidden in Task Scheduler UI.",
			},
			"priority": schema.Int64Attribute{
				Optional:    true,
				Computed:    true,
				Default:     int64default.StaticInt64(backend.DefaultTaskPriority),
				Description: "Task Scheduler process priority (1..10, default: 7).",
				Validators: []validator.Int64{
					taskPriorityValidator{},
				},
			},
			"allow_start_if_on_batteries": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(true),
				Description: "Whether the task may start while on battery power (default: true).",
			},
			"dont_stop_if_going_on_batteries": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(true),
				Description: "Whether the task continues running when switching to battery power (default: true).",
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

func (r *ScheduledTaskResource) resolveTaskName(m *scheduledTaskModel) (string, error) {
	appendSID := !m.AppendUserSID.IsNull() && !m.AppendUserSID.IsUnknown() && m.AppendUserSID.ValueBool()
	sid := ""
	if appendSID {
		if r.cfg == nil || r.cfg.Backend == nil || r.cfg.Backend.CurrentUserSID == nil {
			return "", fmt.Errorf("cannot resolve current user SID: backend CurrentUserSID is not configured")
		}
		var err error
		sid, err = r.cfg.Backend.CurrentUserSID()
		if err != nil {
			return "", err
		}
	}
	return backend.ResolveTaskName(m.TaskName.ValueString(), appendSID, sid)
}

func (r *ScheduledTaskResource) stateTaskName(state *scheduledTaskModel) (string, error) {
	if !state.ResolvedTaskName.IsNull() && !state.ResolvedTaskName.IsUnknown() && state.ResolvedTaskName.ValueString() != "" {
		return state.ResolvedTaskName.ValueString(), nil
	}
	return r.resolveTaskName(state)
}

func (r *ScheduledTaskResource) modelToTaskSpec(m *scheduledTaskModel) (backend.ScheduledTaskSpec, error) {
	resolvedName, err := r.resolveTaskName(m)
	if err != nil {
		return backend.ScheduledTaskSpec{}, err
	}
	allowBattery := true
	if !m.AllowStartIfOnBatteries.IsNull() && !m.AllowStartIfOnBatteries.IsUnknown() {
		allowBattery = m.AllowStartIfOnBatteries.ValueBool()
	}
	dontStopBattery := true
	if !m.DontStopIfGoingOnBatteries.IsNull() && !m.DontStopIfGoingOnBatteries.IsUnknown() {
		dontStopBattery = m.DontStopIfGoingOnBatteries.ValueBool()
	}
	priority := backend.DefaultTaskPriority
	if !m.Priority.IsNull() && !m.Priority.IsUnknown() {
		priority = m.Priority.ValueInt64()
	}
	return backend.NormalizeScheduledTaskSpec(backend.ScheduledTaskSpec{
		TaskName:                 resolvedName,
		TaskPath:                 m.TaskPath.ValueString(),
		Execute:                  m.Execute.ValueString(),
		Arguments:                m.Arguments.ValueString(),
		WorkingDir:               m.WorkingDir.ValueString(),
		TriggerType:              m.TriggerType.ValueString(),
		DailyTime:                m.DailyTime.ValueString(),
		IntervalMinutes:          m.IntervalMinutes.ValueInt64(),
		Description:              m.Description.ValueString(),
		Enabled:                  m.Enabled.ValueBool(),
		MultipleInstances:        m.MultipleInstances.ValueString(),
		ExecutionTimeLimit:       m.ExecutionTimeLimit.ValueString(),
		Hidden:                   m.Hidden.ValueBool(),
		Priority:                 priority,
		DisallowStartOnBatteries: !allowBattery,
		StopIfGoingOnBatteries:   !dontStopBattery,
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
		resolvedName, err := r.stateTaskName(&state)
		if err != nil {
			resp.Diagnostics.AddError("Resolve scheduled task name failed", err.Error())
			return
		}
		target := taskTargetID(state.TaskPath.ValueString(), resolvedName)
		cur, exists, err := r.cfg.Backend.TaskScheduler.Get(ctx, state.TaskPath.ValueString(), resolvedName)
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
	if plan.TaskName.IsUnknown() || plan.AppendUserSID.IsUnknown() || plan.TaskPath.IsUnknown() || plan.Execute.IsUnknown() || plan.TriggerType.IsUnknown() {
		return
	}
	if plan.Arguments.IsUnknown() || plan.WorkingDir.IsUnknown() || plan.DailyTime.IsUnknown() || plan.IntervalMinutes.IsUnknown() || plan.Description.IsUnknown() || plan.Enabled.IsUnknown() {
		return
	}
	if plan.MultipleInstances.IsUnknown() || plan.ExecutionTimeLimit.IsUnknown() || plan.Hidden.IsUnknown() || plan.Priority.IsUnknown() || plan.AllowStartIfOnBatteries.IsUnknown() || plan.DontStopIfGoingOnBatteries.IsUnknown() {
		return
	}

	desired, err := r.modelToTaskSpec(&plan)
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
		plan.ResolvedTaskName = types.StringValue(desired.TaskName)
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

	prevResolved, err := r.stateTaskName(&state)
	if err == nil && prevResolved != "" && prevResolved != desired.TaskName {
		resp.RequiresReplace = append(resp.RequiresReplace, path.Root("append_user_sid"))
		plan.ID = types.StringValue(target)
		plan.ResolvedTaskName = types.StringValue(desired.TaskName)
		plan.LastAppliedSpecSHA256 = types.StringValue(desiredHash)
		plan.CurrentSpecSHA256 = types.StringValue(desiredHash)
		resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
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
	plan.ResolvedTaskName = types.StringValue(desired.TaskName)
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
	desired, err := r.modelToTaskSpec(&plan)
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
	plan.ResolvedTaskName = types.StringValue(desired.TaskName)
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
	resolvedName, err := r.stateTaskName(&state)
	if err != nil {
		resp.Diagnostics.AddError("Resolve scheduled task name failed", err.Error())
		return
	}
	cur, exists, err := r.cfg.Backend.TaskScheduler.Get(ctx, state.TaskPath.ValueString(), resolvedName)
	if err != nil {
		resp.Diagnostics.AddError("Read scheduled task failed", err.Error())
		return
	}
	if !exists {
		resp.State.RemoveResource(ctx)
		return
	}
	state.ResolvedTaskName = types.StringValue(resolvedName)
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
	desired, err := r.modelToTaskSpec(&plan)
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
	plan.ResolvedTaskName = types.StringValue(desired.TaskName)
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
	resolvedName, err := r.stateTaskName(&state)
	if err != nil {
		resp.Diagnostics.AddError("Resolve scheduled task name failed", err.Error())
		return
	}
	target := taskTargetID(state.TaskPath.ValueString(), resolvedName)
	force := r.cfg != nil && r.cfg.Force
	if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
		resp.Diagnostics.AddWarning(
			"origin=adopted のスケジュールタスクを保護しました",
			fmt.Sprintf("%s は既存タスクのため削除せず state から外しました。", target),
		)
		return
	}

	cur, exists, err := r.cfg.Backend.TaskScheduler.Get(ctx, state.TaskPath.ValueString(), resolvedName)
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

	if err := r.cfg.Backend.TaskScheduler.Delete(ctx, state.TaskPath.ValueString(), resolvedName); err != nil {
		resp.Diagnostics.AddError("Delete scheduled task failed", err.Error())
	}
}
