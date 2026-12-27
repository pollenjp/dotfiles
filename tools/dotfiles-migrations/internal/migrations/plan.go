package migrations

import (
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
)

var sha40Pattern = regexp.MustCompile(`^[0-9a-f]{40}$`)

// PlanOptions は plan サブコマンドの入力パラメータを表す。
type PlanOptions struct {
	RepoDir       string
	OS            string
	StatePath     string
	BeforeVersion string
	BeforeCommit  string
}

// PlanItem は実行対象に抽出された 1 件の migration を表す。
type PlanItem struct {
	ID            string   `json:"id"`
	Path          string   `json:"path"`
	Title         string   `json:"title"`
	OS            []string `json:"os"`
	Phase         string   `json:"phase"`
	Mode          string   `json:"mode"`
	EffectiveMode string   `json:"effective_mode"`
	Escalated     bool     `json:"escalated,omitempty"`
	Blocking      bool     `json:"blocking"`
	IntroducedIn  string   `json:"introduced_in,omitempty"`
	Condition     string   `json:"condition,omitempty"`
	Body          string   `json:"body"`
}

// PlanSummary は実効モードごとの件数と blocking 件数を集計する。
type PlanSummary struct {
	Total    int `json:"total"`
	Auto     int `json:"auto"`
	Confirm  int `json:"confirm"`
	Manual   int `json:"manual"`
	Blocking int `json:"blocking"`
}

// PlanResult は plan サブコマンドの出力構造を表す。
type PlanResult struct {
	SchemaVersion  int             `json:"schema_version"`
	OS             string          `json:"os"`
	Baseline       string          `json:"baseline"`
	FromVersion    string          `json:"from_version"`
	ToVersion      string          `json:"to_version"`
	FromCommit     string          `json:"from_commit"`
	ToCommit       string          `json:"to_commit"`
	PreApply       []PlanItem      `json:"pre_apply"`
	PostApply      []PlanItem      `json:"post_apply"`
	Summary        PlanSummary     `json:"summary"`
	ChangelogNotes []ChangelogNote `json:"changelog_notes"`
}

// BuildPlan は applied.json とリポジトリ差分から未適用 migration と CHANGELOG 抜粋を構築する。
func BuildPlan(opts PlanOptions, stdin io.Reader) (*PlanResult, error) {
	if !slices.Contains(SupportedOS, opts.OS) {
		return nil, fmt.Errorf("--os が不正です: %q (許可: %s)", opts.OS, strings.Join(SupportedOS, ", "))
	}
	if opts.BeforeVersion != "" {
		if _, err := ParseSemVer(opts.BeforeVersion); err != nil {
			return nil, fmt.Errorf("--before-version: %w", err)
		}
	}

	migs, errs := LoadAll(opts.RepoDir)
	if len(errs) > 0 {
		msgs := make([]string, len(errs))
		for i, e := range errs {
			msgs[i] = e.Error()
		}
		return nil, fmt.Errorf("migrations/ に不備があります:\n  %s", strings.Join(msgs, "\n  "))
	}

	statePath := opts.StatePath
	if statePath == "" {
		var err error
		statePath, err = DefaultStatePath()
		if err != nil {
			return nil, err
		}
	}
	st, stateExists, err := LoadState(statePath, stdin)
	if err != nil {
		return nil, err
	}

	toVersion := ""
	if verBytes, err := os.ReadFile(filepath.Join(opts.RepoDir, "VERSION")); err == nil {
		v := strings.TrimSpace(string(verBytes))
		if _, err := ParseSemVer(v); err == nil {
			toVersion = v
		}
	}
	toCommit := gitHeadCommit(opts.RepoDir)

	var (
		baseline    string
		fromVersion string
		fromCommit  string
	)
	if stateExists && (st.Version != "" || st.Commit != "") {
		baseline = "state"
		fromVersion = st.Version
		fromCommit = st.Commit
		if fromVersion == "" {
			fromVersion = opts.BeforeVersion
		}
		if fromCommit == "" {
			fromCommit = opts.BeforeCommit
		}
	} else if opts.BeforeCommit != "" || opts.BeforeVersion != "" {
		baseline = "before"
		fromVersion = opts.BeforeVersion
		fromCommit = opts.BeforeCommit
	} else {
		baseline = "unknown"
	}

	var (
		hasFromSV bool
		fromSV    SemVer
	)
	if fromVersion != "" {
		fromSV, err = ParseSemVer(fromVersion)
		if err != nil {
			return nil, fmt.Errorf("適用済み version が不正です: %w", err)
		}
		hasFromSV = true
	}

	var (
		addedSet  map[string]bool
		haveAdded bool
	)
	if baseline != "unknown" && fromCommit != "" {
		if added, err := gitAddedMigrations(opts.RepoDir, fromCommit); err == nil {
			addedSet = make(map[string]bool, len(added))
			for _, p := range added {
				addedSet[p] = true
			}
			haveAdded = true
		}
	}

	res := &PlanResult{
		SchemaVersion:  1,
		OS:             opts.OS,
		Baseline:       baseline,
		FromVersion:    fromVersion,
		ToVersion:      toVersion,
		FromCommit:     fromCommit,
		ToCommit:       toCommit,
		PreApply:       []PlanItem{},
		PostApply:      []PlanItem{},
		ChangelogNotes: []ChangelogNote{},
	}

	for _, m := range migs {
		if !slices.Contains(m.OS, opts.OS) {
			continue
		}
		if _, done := st.AppliedMigrations[m.ID]; done {
			continue
		}
		if !includedByBaseline(m, baseline, haveAdded, addedSet, hasFromSV, fromSV) {
			continue
		}

		effMode := m.Mode
		escalated := false
		if baseline == "unknown" && m.Mode == "auto" {
			effMode = "confirm"
			escalated = true
		}

		item := PlanItem{
			ID:            m.ID,
			Path:          m.Path,
			Title:         m.Title,
			OS:            m.OS,
			Phase:         m.Phase,
			Mode:          m.Mode,
			EffectiveMode: effMode,
			Escalated:     escalated,
			Blocking:      m.Blocking,
			IntroducedIn:  m.IntroducedIn,
			Condition:     m.Condition,
			Body:          m.Body,
		}
		if m.Phase == "pre-apply" {
			res.PreApply = append(res.PreApply, item)
		} else {
			res.PostApply = append(res.PostApply, item)
		}
		res.Summary.Total++
		switch effMode {
		case "auto":
			res.Summary.Auto++
		case "confirm":
			res.Summary.Confirm++
		case "manual":
			res.Summary.Manual++
		}
		if m.Blocking {
			res.Summary.Blocking++
		}
	}

	if clBytes, err := os.ReadFile(filepath.Join(opts.RepoDir, "CHANGELOG.md")); err == nil {
		if notes, err := ParseChangelog(clBytes); err == nil {
			filtered, err := FilterChangelogNotes(notes, fromVersion, toVersion, baseline)
			if err != nil {
				return nil, err
			}
			res.ChangelogNotes = filtered
		}
	}

	return res, nil
}

func includedByBaseline(m Migration, baseline string, haveAdded bool, addedSet map[string]bool, hasFromSV bool, fromSV SemVer) bool {
	if baseline == "unknown" {
		return true
	}
	if haveAdded && addedSet[m.Path] {
		return true
	}
	if hasFromSV && m.IntroducedIn != "" {
		if introSV, err := ParseSemVer(m.IntroducedIn); err == nil && CompareSemVer(introSV, fromSV) > 0 {
			return true
		}
	}
	// git 履歴で追加差分を引けない場合 (浅い clone や非 git 環境) は introduced_in 未設定も取りこぼさない
	if !haveAdded && m.IntroducedIn == "" {
		return true
	}
	return false
}

func gitHeadCommit(repoDir string) string {
	cmd := exec.Command("git", "-C", repoDir, "rev-parse", "HEAD")
	b, err := cmd.Output()
	if err != nil {
		return ""
	}
	sha := strings.TrimSpace(string(b))
	if !sha40Pattern.MatchString(sha) {
		return ""
	}
	return sha
}

// FormatPlanText は PlanResult を人間・エージェント向けの読みやすいテキストへ整形する。
func FormatPlanText(p *PlanResult) string {
	var b strings.Builder
	fmt.Fprintf(&b, "os: %s  baseline: %s\n", p.OS, p.Baseline)
	fmt.Fprintf(&b, "version: %s -> %s\n", emptyDash(p.FromVersion), emptyDash(p.ToVersion))
	fmt.Fprintf(&b, "commit:  %s -> %s\n", shortSHA(p.FromCommit), shortSHA(p.ToCommit))
	fmt.Fprintf(&b, "migrations: total=%d (auto=%d confirm=%d manual=%d blocking=%d)\n",
		p.Summary.Total, p.Summary.Auto, p.Summary.Confirm, p.Summary.Manual, p.Summary.Blocking)

	if p.Baseline == "unknown" && p.Summary.Total > 0 {
		b.WriteString("※ 基準不明 (baseline=unknown) のため、auto は実効 confirm へ格上げしています。\n")
	}

	writePhase := func(label string, items []PlanItem) {
		if len(items) == 0 {
			return
		}
		fmt.Fprintf(&b, "\n[%s]\n", label)
		for _, it := range items {
			tag := it.EffectiveMode
			if it.Blocking {
				tag += "!blocking"
			}
			if it.Escalated {
				tag += " (from auto)"
			}
			fmt.Fprintf(&b, "- [%s] %s: %s (%s)\n", tag, it.ID, it.Title, it.Path)
			if it.Condition != "" {
				fmt.Fprintf(&b, "  condition: %s\n", it.Condition)
			}
		}
	}
	writePhase("pre-apply", p.PreApply)
	writePhase("post-apply", p.PostApply)

	if len(p.ChangelogNotes) > 0 {
		b.WriteString("\n[CHANGELOG: 反映のときにすること]\n")
		for _, n := range p.ChangelogNotes {
			fmt.Fprintf(&b, "## %s — %s\n%s\n\n", n.Version, n.Date, n.Apply)
		}
	}
	return b.String()
}

func emptyDash(s string) string {
	if s == "" {
		return "-"
	}
	return s
}

func shortSHA(sha string) string {
	if sha == "" {
		return "-"
	}
	if len(sha) > 7 {
		return sha[:7]
	}
	return sha
}
