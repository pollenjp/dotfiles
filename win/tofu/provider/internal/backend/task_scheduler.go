package backend

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"regexp"
	"strings"
	"sync"
)

// Supported trigger_type values for windotfiles_scheduled_task.
const (
	TriggerLogon    = "logon"
	TriggerDaily    = "daily"
	TriggerInterval = "interval"
)

var dailyTimePattern = regexp.MustCompile(`^([01][0-9]|2[0-3]):[0-5][0-9]$`)

// ScheduledTaskSpec is the canonical, serializable specification of a user-level Windows scheduled task.
type ScheduledTaskSpec struct {
	TaskName        string `json:"task_name"`
	TaskPath        string `json:"task_path"`
	Execute         string `json:"execute"`
	Arguments       string `json:"arguments"`
	WorkingDir      string `json:"working_dir"`
	TriggerType     string `json:"trigger_type"`
	DailyTime       string `json:"daily_time"`
	IntervalMinutes int64  `json:"interval_minutes"`
	Description     string `json:"description"`
	Enabled         bool   `json:"enabled"`
}

// TaskSchedulerClient abstracts Windows Task Scheduler operations for user-level tasks.
type TaskSchedulerClient interface {
	Get(ctx context.Context, taskPath, taskName string) (ScheduledTaskSpec, bool, error)
	Upsert(ctx context.Context, spec ScheduledTaskSpec) error
	Delete(ctx context.Context, taskPath, taskName string) error
}

// NormalizeTaskPath canonicalizes a Task Scheduler folder path to have leading and trailing backslashes.
func NormalizeTaskPath(p string) string {
	s := strings.TrimSpace(p)
	if s == "" {
		return `\dotfiles\`
	}
	s = strings.ReplaceAll(s, "/", `\`)
	s = strings.Trim(s, `\`)
	if s == "" {
		return `\`
	}
	return `\` + s + `\`
}

// NormalizeScheduledTaskSpec normalizes and validates a ScheduledTaskSpec.
func NormalizeScheduledTaskSpec(in ScheduledTaskSpec) (ScheduledTaskSpec, error) {
	spec := ScheduledTaskSpec{
		TaskName:        strings.TrimSpace(in.TaskName),
		TaskPath:        NormalizeTaskPath(in.TaskPath),
		Execute:         strings.TrimSpace(in.Execute),
		Arguments:       in.Arguments,
		WorkingDir:      strings.TrimSpace(in.WorkingDir),
		TriggerType:     strings.ToLower(strings.TrimSpace(in.TriggerType)),
		DailyTime:       strings.TrimSpace(in.DailyTime),
		IntervalMinutes: in.IntervalMinutes,
		Description:     in.Description,
		Enabled:         in.Enabled,
	}

	if spec.TaskName == "" {
		return ScheduledTaskSpec{}, errors.New("task_name must not be empty")
	}
	if strings.ContainsAny(spec.TaskName, `\/:*?"<>|`) {
		return ScheduledTaskSpec{}, fmt.Errorf("task_name contains invalid characters: %q", spec.TaskName)
	}
	if spec.Execute == "" {
		return ScheduledTaskSpec{}, errors.New("execute must not be empty")
	}

	switch spec.TriggerType {
	case TriggerLogon:
		spec.DailyTime = ""
		spec.IntervalMinutes = 0
	case TriggerDaily:
		if !dailyTimePattern.MatchString(spec.DailyTime) {
			return ScheduledTaskSpec{}, fmt.Errorf("daily_time must be in HH:MM (00:00..23:59) format when trigger_type is 'daily': %q", spec.DailyTime)
		}
		spec.IntervalMinutes = 0
	case TriggerInterval:
		if spec.IntervalMinutes <= 0 {
			return ScheduledTaskSpec{}, fmt.Errorf("interval_minutes must be >= 1 when trigger_type is 'interval': %d", spec.IntervalMinutes)
		}
		spec.DailyTime = ""
	default:
		return ScheduledTaskSpec{}, fmt.Errorf("unsupported trigger_type %q (expected 'logon', 'daily', or 'interval')", in.TriggerType)
	}

	return spec, nil
}

// SpecSHA256 computes a deterministic SHA-256 digest of a ScheduledTaskSpec.
func SpecSHA256(spec ScheduledTaskSpec) string {
	canonical := ScheduledTaskSpec{
		TaskName:        strings.TrimSpace(spec.TaskName),
		TaskPath:        NormalizeTaskPath(spec.TaskPath),
		Execute:         strings.TrimSpace(spec.Execute),
		Arguments:       spec.Arguments,
		WorkingDir:      strings.TrimSpace(spec.WorkingDir),
		TriggerType:     strings.ToLower(strings.TrimSpace(spec.TriggerType)),
		DailyTime:       strings.TrimSpace(spec.DailyTime),
		IntervalMinutes: spec.IntervalMinutes,
		Description:     spec.Description,
		Enabled:         spec.Enabled,
	}
	switch canonical.TriggerType {
	case TriggerLogon:
		canonical.DailyTime = ""
		canonical.IntervalMinutes = 0
	case TriggerDaily:
		canonical.IntervalMinutes = 0
	case TriggerInterval:
		canonical.DailyTime = ""
	}
	b, _ := json.Marshal(canonical)
	return SHA256Hex(b)
}

// FormatTaskSpecSummary formats a ScheduledTaskSpec as stable key=value lines for 3-way conflict diffs.
func FormatTaskSpecSummary(spec ScheduledTaskSpec) string {
	var b strings.Builder
	fmt.Fprintf(&b, "task_path=%s\n", NormalizeTaskPath(spec.TaskPath))
	fmt.Fprintf(&b, "task_name=%s\n", spec.TaskName)
	fmt.Fprintf(&b, "execute=%s\n", spec.Execute)
	fmt.Fprintf(&b, "arguments=%s\n", spec.Arguments)
	fmt.Fprintf(&b, "working_dir=%s\n", spec.WorkingDir)
	fmt.Fprintf(&b, "trigger_type=%s\n", spec.TriggerType)
	if spec.DailyTime != "" {
		fmt.Fprintf(&b, "daily_time=%s\n", spec.DailyTime)
	}
	if spec.IntervalMinutes > 0 {
		fmt.Fprintf(&b, "interval_minutes=%d\n", spec.IntervalMinutes)
	}
	fmt.Fprintf(&b, "description=%s\n", spec.Description)
	fmt.Fprintf(&b, "enabled=%t\n", spec.Enabled)
	return b.String()
}

// TaskGetResponse represents the JSON payload emitted by the Windows PowerShell Get script.
type TaskGetResponse struct {
	Found           bool   `json:"found"`
	TaskName        string `json:"task_name"`
	TaskPath        string `json:"task_path"`
	Execute         string `json:"execute"`
	Arguments       string `json:"arguments"`
	WorkingDir      string `json:"working_dir"`
	TriggerType     string `json:"trigger_type"`
	DailyTime       string `json:"daily_time"`
	IntervalMinutes int64  `json:"interval_minutes"`
	Description     string `json:"description"`
	Enabled         bool   `json:"enabled"`
}

// ParseTaskGetResponse decodes the JSON output of the Windows Task Scheduler probe script.
func ParseTaskGetResponse(raw string) (ScheduledTaskSpec, bool, error) {
	trimmed := strings.TrimSpace(raw)
	// Strip UTF-8 BOM if present.
	trimmed = strings.TrimPrefix(trimmed, "\ufeff")
	if trimmed == "" {
		return ScheduledTaskSpec{}, false, nil
	}
	var resp TaskGetResponse
	if err := json.Unmarshal([]byte(trimmed), &resp); err != nil {
		return ScheduledTaskSpec{}, false, fmt.Errorf("parse scheduled task json: %w (raw=%q)", err, trimmed)
	}
	if !resp.Found {
		return ScheduledTaskSpec{}, false, nil
	}
	return ScheduledTaskSpec{
		TaskName:        resp.TaskName,
		TaskPath:        NormalizeTaskPath(resp.TaskPath),
		Execute:         resp.Execute,
		Arguments:       resp.Arguments,
		WorkingDir:      resp.WorkingDir,
		TriggerType:     strings.ToLower(strings.TrimSpace(resp.TriggerType)),
		DailyTime:       strings.TrimSpace(resp.DailyTime),
		IntervalMinutes: resp.IntervalMinutes,
		Description:     resp.Description,
		Enabled:         resp.Enabled,
	}, true, nil
}

// MemoryTaskSchedulerClient is a thread-safe in-memory TaskSchedulerClient for tests and non-Windows builds.
type MemoryTaskSchedulerClient struct {
	mu          sync.Mutex
	tasks       map[string]ScheduledTaskSpec
	UpsertCalls []ScheduledTaskSpec
	DeleteCalls []string
}

// NewMemoryTaskSchedulerClient constructs a MemoryTaskSchedulerClient with optional initial tasks.
func NewMemoryTaskSchedulerClient(initial []ScheduledTaskSpec) *MemoryTaskSchedulerClient {
	m := make(map[string]ScheduledTaskSpec, len(initial))
	for _, t := range initial {
		t.TaskPath = NormalizeTaskPath(t.TaskPath)
		m[memTaskKey(t.TaskPath, t.TaskName)] = t
	}
	return &MemoryTaskSchedulerClient{tasks: m}
}

func memTaskKey(taskPath, taskName string) string {
	return strings.ToLower(NormalizeTaskPath(taskPath) + strings.TrimSpace(taskName))
}

func (c *MemoryTaskSchedulerClient) Get(_ context.Context, taskPath, taskName string) (ScheduledTaskSpec, bool, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	t, ok := c.tasks[memTaskKey(taskPath, taskName)]
	return t, ok, nil
}

func (c *MemoryTaskSchedulerClient) Upsert(_ context.Context, spec ScheduledTaskSpec) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	spec.TaskPath = NormalizeTaskPath(spec.TaskPath)
	c.tasks[memTaskKey(spec.TaskPath, spec.TaskName)] = spec
	c.UpsertCalls = append(c.UpsertCalls, spec)
	return nil
}

func (c *MemoryTaskSchedulerClient) Delete(_ context.Context, taskPath, taskName string) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	key := memTaskKey(taskPath, taskName)
	c.DeleteCalls = append(c.DeleteCalls, NormalizeTaskPath(taskPath)+taskName)
	delete(c.tasks, key)
	return nil
}

// SetDirect mutates a task directly without recording UpsertCalls (simulates out-of-band GUI drift in tests).
func (c *MemoryTaskSchedulerClient) SetDirect(spec ScheduledTaskSpec) {
	c.mu.Lock()
	defer c.mu.Unlock()
	spec.TaskPath = NormalizeTaskPath(spec.TaskPath)
	c.tasks[memTaskKey(spec.TaskPath, spec.TaskName)] = spec
}
