package backend

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"regexp"
	"strconv"
	"strings"
	"sync"
)

// Supported trigger_type values for windotfiles_scheduled_task.
const (
	TriggerLogon            = "logon"
	TriggerDaily            = "daily"
	TriggerInterval         = "interval"
	TriggerLogonAndInterval = "logon_and_interval"

	DefaultMultipleInstances  = "IgnoreNew"
	DefaultExecutionTimeLimit = "PT72H"
	DefaultTaskPriority       = int64(7)
)

var (
	dailyTimePattern   = regexp.MustCompile(`^([01][0-9]|2[0-3]):[0-5][0-9]$`)
	isoDurationPattern = regexp.MustCompile(`^P(?:(\d+)D)?(?:T(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?)?$`)
)

// ScheduledTaskSpec is the canonical, serializable specification of a user-level Windows scheduled task.
type ScheduledTaskSpec struct {
	TaskName                 string `json:"task_name"`
	TaskPath                 string `json:"task_path"`
	Execute                  string `json:"execute"`
	Arguments                string `json:"arguments"`
	WorkingDir               string `json:"working_dir"`
	TriggerType              string `json:"trigger_type"`
	DailyTime                string `json:"daily_time"`
	IntervalMinutes          int64  `json:"interval_minutes"`
	Description              string `json:"description"`
	Enabled                  bool   `json:"enabled"`
	MultipleInstances        string `json:"multiple_instances"`
	ExecutionTimeLimit       string `json:"execution_time_limit"`
	Hidden                   bool   `json:"hidden"`
	Priority                 int64  `json:"priority"`
	DisallowStartOnBatteries bool   `json:"disallow_start_on_batteries"`
	StopIfGoingOnBatteries   bool   `json:"stop_if_going_on_batteries"`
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

// ResolveTaskName returns the effective Windows Task Scheduler task name, optionally
// appending "-<sid>" when appendUserSID is true.
func ResolveTaskName(taskName string, appendUserSID bool, sid string) (string, error) {
	base := strings.TrimSpace(taskName)
	if base == "" {
		return "", errors.New("task_name must not be empty")
	}
	if strings.ContainsAny(base, `\/:*?"<>|`) {
		return "", fmt.Errorf("task_name contains invalid characters: %q", base)
	}
	if !appendUserSID {
		return base, nil
	}
	s := strings.TrimSpace(sid)
	if s == "" {
		return "", errors.New("cannot resolve task_name with append_user_sid=true: user SID is empty")
	}
	if strings.ContainsAny(s, `\/:*?"<>|`) {
		return "", fmt.Errorf("resolved user SID contains invalid characters: %q", s)
	}
	prefix := strings.TrimSuffix(base, "-")
	if prefix == "" {
		return "", fmt.Errorf("task_name prefix must not be empty when append_user_sid=true: %q", taskName)
	}
	return prefix + "-" + s, nil
}

// NormalizeMultipleInstances validates and canonicalizes a Task Scheduler MultipleInstances policy.
func NormalizeMultipleInstances(raw string) (string, error) {
	s := strings.TrimSpace(raw)
	if s == "" {
		return DefaultMultipleInstances, nil
	}
	switch strings.ToLower(s) {
	case "0", "parallel":
		return "Parallel", nil
	case "1", "queue":
		return "Queue", nil
	case "2", "ignorenew":
		return "IgnoreNew", nil
	case "3", "stopexisting":
		return "StopExisting", nil
	default:
		return "", fmt.Errorf("invalid multiple_instances %q (expected 'IgnoreNew', 'Parallel', 'Queue', or 'StopExisting')", raw)
	}
}

// NormalizeExecutionTimeLimit validates and canonicalizes an ISO 8601 duration (e.g. "PT0S", "PT72H", "P3D").
// Empty input defaults to DefaultExecutionTimeLimit ("PT72H"). Zero durations normalize to "PT0S".
func NormalizeExecutionTimeLimit(raw string) (string, error) {
	s := strings.ToUpper(strings.TrimSpace(raw))
	if s == "" {
		return DefaultExecutionTimeLimit, nil
	}
	m := isoDurationPattern.FindStringSubmatch(s)
	if m == nil || (m[1] == "" && m[2] == "" && m[3] == "" && m[4] == "") {
		return "", fmt.Errorf("invalid execution_time_limit %q (expected ISO 8601 duration like 'PT0S' or 'PT72H')", raw)
	}
	parsePart := func(part string) (int64, error) {
		if part == "" {
			return 0, nil
		}
		v, err := strconv.ParseInt(part, 10, 64)
		if err != nil || v < 0 {
			return 0, fmt.Errorf("invalid execution_time_limit component %q in %q", part, raw)
		}
		return v, nil
	}
	days, err := parsePart(m[1])
	if err != nil {
		return "", err
	}
	hours, err := parsePart(m[2])
	if err != nil {
		return "", err
	}
	mins, err := parsePart(m[3])
	if err != nil {
		return "", err
	}
	secs, err := parsePart(m[4])
	if err != nil {
		return "", err
	}
	// Cap at ~100 years to prevent integer overflow.
	if days > 36500 || hours > 876000 || mins > 52560000 || secs > 3153600000 {
		return "", fmt.Errorf("execution_time_limit out of range: %q", raw)
	}
	totalSecs := days*86400 + hours*3600 + mins*60 + secs
	if totalSecs == 0 {
		return "PT0S", nil
	}
	h := totalSecs / 3600
	rem := totalSecs % 3600
	minPart := rem / 60
	secPart := rem % 60
	var b strings.Builder
	b.WriteString("PT")
	if h > 0 {
		fmt.Fprintf(&b, "%dH", h)
	}
	if minPart > 0 {
		fmt.Fprintf(&b, "%dM", minPart)
	}
	if secPart > 0 {
		fmt.Fprintf(&b, "%dS", secPart)
	}
	return b.String(), nil
}

// NormalizeTaskPriority validates Task Scheduler priority (1..10; 0 defaults to 7).
func NormalizeTaskPriority(p int64) (int64, error) {
	if p == 0 {
		return DefaultTaskPriority, nil
	}
	if p < 1 || p > 10 {
		return 0, fmt.Errorf("priority must be between 1 and 10 (default: %d): %d", DefaultTaskPriority, p)
	}
	return p, nil
}

// NormalizeScheduledTaskSpec normalizes and validates a ScheduledTaskSpec.
func NormalizeScheduledTaskSpec(in ScheduledTaskSpec) (ScheduledTaskSpec, error) {
	multipleInstances, err := NormalizeMultipleInstances(in.MultipleInstances)
	if err != nil {
		return ScheduledTaskSpec{}, err
	}
	execTimeLimit, err := NormalizeExecutionTimeLimit(in.ExecutionTimeLimit)
	if err != nil {
		return ScheduledTaskSpec{}, err
	}
	priority, err := NormalizeTaskPriority(in.Priority)
	if err != nil {
		return ScheduledTaskSpec{}, err
	}

	spec := ScheduledTaskSpec{
		TaskName:                 strings.TrimSpace(in.TaskName),
		TaskPath:                 NormalizeTaskPath(in.TaskPath),
		Execute:                  strings.TrimSpace(in.Execute),
		Arguments:                in.Arguments,
		WorkingDir:               strings.TrimSpace(in.WorkingDir),
		TriggerType:              strings.ToLower(strings.TrimSpace(in.TriggerType)),
		DailyTime:                strings.TrimSpace(in.DailyTime),
		IntervalMinutes:          in.IntervalMinutes,
		Description:              in.Description,
		Enabled:                  in.Enabled,
		MultipleInstances:        multipleInstances,
		ExecutionTimeLimit:       execTimeLimit,
		Hidden:                   in.Hidden,
		Priority:                 priority,
		DisallowStartOnBatteries: in.DisallowStartOnBatteries,
		StopIfGoingOnBatteries:   in.StopIfGoingOnBatteries,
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
	case TriggerInterval, TriggerLogonAndInterval:
		if spec.IntervalMinutes <= 0 {
			return ScheduledTaskSpec{}, fmt.Errorf("interval_minutes must be >= 1 when trigger_type is %q: %d", spec.TriggerType, spec.IntervalMinutes)
		}
		spec.DailyTime = ""
	default:
		return ScheduledTaskSpec{}, fmt.Errorf("unsupported trigger_type %q (expected 'logon', 'daily', 'interval', or 'logon_and_interval')", in.TriggerType)
	}

	return spec, nil
}

// SpecSHA256 computes a deterministic SHA-256 digest of a ScheduledTaskSpec.
// Windows paths (TaskPath, Execute, WorkingDir) and TaskName are compared case-insensitively
// to match Windows Task Scheduler semantics (e.g. C:\WINDOWS vs C:\Windows).
func SpecSHA256(spec ScheduledTaskSpec) string {
	multipleInstances, err := NormalizeMultipleInstances(spec.MultipleInstances)
	if err != nil {
		multipleInstances = strings.TrimSpace(spec.MultipleInstances)
	}
	execTimeLimit, err := NormalizeExecutionTimeLimit(spec.ExecutionTimeLimit)
	if err != nil {
		execTimeLimit = strings.ToUpper(strings.TrimSpace(spec.ExecutionTimeLimit))
	}
	priority := spec.Priority
	if priority == 0 {
		priority = DefaultTaskPriority
	}

	canonical := ScheduledTaskSpec{
		TaskName:                 strings.ToLower(strings.TrimSpace(spec.TaskName)),
		TaskPath:                 strings.ToLower(NormalizeTaskPath(spec.TaskPath)),
		Execute:                  strings.ToLower(strings.ReplaceAll(strings.TrimSpace(spec.Execute), "/", `\`)),
		Arguments:                spec.Arguments,
		WorkingDir:               strings.ToLower(strings.ReplaceAll(strings.TrimSpace(spec.WorkingDir), "/", `\`)),
		TriggerType:              strings.ToLower(strings.TrimSpace(spec.TriggerType)),
		DailyTime:                strings.TrimSpace(spec.DailyTime),
		IntervalMinutes:          spec.IntervalMinutes,
		Description:              spec.Description,
		Enabled:                  spec.Enabled,
		MultipleInstances:        multipleInstances,
		ExecutionTimeLimit:       execTimeLimit,
		Hidden:                   spec.Hidden,
		Priority:                 priority,
		DisallowStartOnBatteries: spec.DisallowStartOnBatteries,
		StopIfGoingOnBatteries:   spec.StopIfGoingOnBatteries,
	}
	switch canonical.TriggerType {
	case TriggerLogon:
		canonical.DailyTime = ""
		canonical.IntervalMinutes = 0
	case TriggerDaily:
		canonical.IntervalMinutes = 0
	case TriggerInterval, TriggerLogonAndInterval:
		canonical.DailyTime = ""
	}
	b, _ := json.Marshal(canonical)
	return SHA256Hex(b)
}

// FormatTaskSpecSummary formats a ScheduledTaskSpec as stable key=value lines for 3-way conflict diffs.
func FormatTaskSpecSummary(spec ScheduledTaskSpec) string {
	multipleInstances, err := NormalizeMultipleInstances(spec.MultipleInstances)
	if err != nil {
		multipleInstances = spec.MultipleInstances
	}
	execTimeLimit, err := NormalizeExecutionTimeLimit(spec.ExecutionTimeLimit)
	if err != nil {
		execTimeLimit = spec.ExecutionTimeLimit
	}
	priority := spec.Priority
	if priority == 0 {
		priority = DefaultTaskPriority
	}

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
	fmt.Fprintf(&b, "multiple_instances=%s\n", multipleInstances)
	fmt.Fprintf(&b, "execution_time_limit=%s\n", execTimeLimit)
	fmt.Fprintf(&b, "hidden=%t\n", spec.Hidden)
	fmt.Fprintf(&b, "priority=%d\n", priority)
	fmt.Fprintf(&b, "allow_start_if_on_batteries=%t\n", !spec.DisallowStartOnBatteries)
	fmt.Fprintf(&b, "dont_stop_if_going_on_batteries=%t\n", !spec.StopIfGoingOnBatteries)
	fmt.Fprintf(&b, "description=%s\n", spec.Description)
	fmt.Fprintf(&b, "enabled=%t\n", spec.Enabled)
	return b.String()
}

// TaskGetResponse represents the JSON payload emitted by the Windows PowerShell Get script.
type TaskGetResponse struct {
	Found                    bool   `json:"found"`
	TaskName                 string `json:"task_name"`
	TaskPath                 string `json:"task_path"`
	Execute                  string `json:"execute"`
	Arguments                string `json:"arguments"`
	WorkingDir               string `json:"working_dir"`
	TriggerType              string `json:"trigger_type"`
	DailyTime                string `json:"daily_time"`
	IntervalMinutes          int64  `json:"interval_minutes"`
	Description              string `json:"description"`
	Enabled                  bool   `json:"enabled"`
	MultipleInstances        string `json:"multiple_instances"`
	ExecutionTimeLimit       string `json:"execution_time_limit"`
	Hidden                   bool   `json:"hidden"`
	Priority                 int64  `json:"priority"`
	DisallowStartOnBatteries bool   `json:"disallow_start_on_batteries"`
	StopIfGoingOnBatteries   bool   `json:"stop_if_going_on_batteries"`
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
	multipleInstances, err := NormalizeMultipleInstances(resp.MultipleInstances)
	if err != nil {
		multipleInstances = strings.TrimSpace(resp.MultipleInstances)
	}
	execTimeLimit, err := NormalizeExecutionTimeLimit(resp.ExecutionTimeLimit)
	if err != nil {
		execTimeLimit = strings.TrimSpace(resp.ExecutionTimeLimit)
	}
	priority := resp.Priority
	if priority == 0 {
		priority = DefaultTaskPriority
	}
	return ScheduledTaskSpec{
		TaskName:                 resp.TaskName,
		TaskPath:                 NormalizeTaskPath(resp.TaskPath),
		Execute:                  resp.Execute,
		Arguments:                resp.Arguments,
		WorkingDir:               resp.WorkingDir,
		TriggerType:              strings.ToLower(strings.TrimSpace(resp.TriggerType)),
		DailyTime:                strings.TrimSpace(resp.DailyTime),
		IntervalMinutes:          resp.IntervalMinutes,
		Description:              resp.Description,
		Enabled:                  resp.Enabled,
		MultipleInstances:        multipleInstances,
		ExecutionTimeLimit:       execTimeLimit,
		Hidden:                   resp.Hidden,
		Priority:                 priority,
		DisallowStartOnBatteries: resp.DisallowStartOnBatteries,
		StopIfGoingOnBatteries:   resp.StopIfGoingOnBatteries,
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
