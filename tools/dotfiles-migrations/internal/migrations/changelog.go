package migrations

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"sort"
	"strings"
)

var changelogHeadingRe = regexp.MustCompile(`^## ([0-9]+\.[0-9]+\.[0-9]+) — ([0-9]{4}-[0-9]{2}-[0-9]{2})$`)

// ChangelogNote は CHANGELOG.md の 1 バージョン節から抽出した「反映のときにすること」を表す。
type ChangelogNote struct {
	Version string `json:"version"`
	Date    string `json:"date"`
	Apply   string `json:"apply_notes"`
}

// ParseChangelog は CHANGELOG.md から全バージョン節の「反映のときにすること」を抽出する。
func ParseChangelog(data []byte) ([]ChangelogNote, error) {
	text := strings.ReplaceAll(string(data), "\r\n", "\n")
	lines := strings.Split(text, "\n")

	var notes []ChangelogNote
	var (
		inVersion bool
		curVer    string
		curDate   string
		inApply   bool
		applyBuf  []string
	)
	flush := func() {
		if !inVersion {
			return
		}
		body := strings.TrimSpace(strings.Join(applyBuf, "\n"))
		notes = append(notes, ChangelogNote{
			Version: curVer,
			Date:    curDate,
			Apply:   body,
		})
		inVersion = false
		curVer = ""
		curDate = ""
		inApply = false
		applyBuf = nil
	}

	for _, line := range lines {
		if strings.HasPrefix(line, "## ") {
			flush()
			if m := changelogHeadingRe.FindStringSubmatch(line); m != nil {
				if _, err := ParseSemVer(m[1]); err == nil {
					inVersion = true
					curVer = m[1]
					curDate = m[2]
				}
			}
			continue
		}
		if !inVersion {
			continue
		}
		trimmed := strings.TrimSpace(line)
		if trimmed == "**反映のときにすること**" {
			inApply = true
			continue
		}
		if inApply && strings.HasPrefix(trimmed, "**") && strings.HasSuffix(trimmed, "**") && len(trimmed) > 4 {
			inApply = false
			continue
		}
		if inApply {
			applyBuf = append(applyBuf, line)
		}
	}
	flush()
	return notes, nil
}

// FilterChangelogNotes は fromVer < v <= toVer (baseline=="unknown" なら v == toVer) の
// 「反映のときにすること」節を古い版から昇順で返す。
func FilterChangelogNotes(notes []ChangelogNote, fromVer, toVer, baseline string) ([]ChangelogNote, error) {
	var (
		hasFrom bool
		fromSV  SemVer
		hasTo   bool
		toSV    SemVer
		err     error
	)
	if fromVer != "" {
		fromSV, err = ParseSemVer(fromVer)
		if err != nil {
			return nil, fmt.Errorf("from_version が不正です: %w", err)
		}
		hasFrom = true
	}
	if toVer != "" {
		toSV, err = ParseSemVer(toVer)
		if err != nil {
			return nil, fmt.Errorf("to_version が不正です: %w", err)
		}
		hasTo = true
	}

	type paired struct {
		sv   SemVer
		note ChangelogNote
	}
	var matched []paired
	for _, n := range notes {
		if n.Apply == "" {
			continue
		}
		sv, err := ParseSemVer(n.Version)
		if err != nil {
			continue
		}
		if baseline == "unknown" && !hasFrom {
			if hasTo && CompareSemVer(sv, toSV) == 0 {
				matched = append(matched, paired{sv: sv, note: n})
			}
			continue
		}
		if hasFrom && CompareSemVer(sv, fromSV) <= 0 {
			continue
		}
		if hasTo && CompareSemVer(sv, toSV) > 0 {
			continue
		}
		if !hasFrom && !hasTo {
			continue
		}
		matched = append(matched, paired{sv: sv, note: n})
	}

	sort.Slice(matched, func(i, j int) bool {
		return CompareSemVer(matched[i].sv, matched[j].sv) < 0
	})
	out := make([]ChangelogNote, 0, len(matched))
	for _, p := range matched {
		out = append(out, p.note)
	}
	return out, nil
}

// CheckReleaseSince は sinceTag 以降に追加された migrations/ (および introduced_in == VERSION のもの) が
// CHANGELOG.md の現行版「反映のときにすること」節から参照されているかを検査する。
func CheckReleaseSince(repoDir, sinceTag string) []error {
	verBytes, err := os.ReadFile(filepath.Join(repoDir, "VERSION"))
	if err != nil {
		return []error{fmt.Errorf("VERSION を読めません: %w", err)}
	}
	curVer := strings.TrimSpace(string(verBytes))
	if _, err := ParseSemVer(curVer); err != nil {
		return []error{fmt.Errorf("VERSION が不正です: %w", err)}
	}

	migs, errs := LoadAll(repoDir)
	if len(errs) > 0 {
		return errs
	}
	existingByPath := make(map[string]Migration, len(migs))
	for _, m := range migs {
		existingByPath[m.Path] = m
	}

	requiredIDs := make(map[string]bool)
	for _, m := range migs {
		if m.IntroducedIn == curVer {
			requiredIDs[m.ID] = true
		}
	}

	if sinceTag != "" {
		added, err := gitAddedMigrations(repoDir, sinceTag)
		if err != nil {
			return []error{fmt.Errorf("--check-release-since %s: %w", sinceTag, err)}
		}
		for _, p := range added {
			if m, ok := existingByPath[p]; ok {
				requiredIDs[m.ID] = true
			}
		}
	}

	if len(requiredIDs) == 0 {
		return nil
	}

	clBytes, err := os.ReadFile(filepath.Join(repoDir, "CHANGELOG.md"))
	if err != nil {
		return []error{fmt.Errorf("CHANGELOG.md を読めません: %w", err)}
	}
	notes, err := ParseChangelog(clBytes)
	if err != nil {
		return []error{err}
	}
	var curApply string
	var foundVer bool
	for _, n := range notes {
		if n.Version == curVer {
			foundVer = true
			curApply = n.Apply
			break
		}
	}
	if !foundVer {
		return []error{fmt.Errorf("CHANGELOG.md に現行版 ## %s の節がありません", curVer)}
	}

	ids := make([]string, 0, len(requiredIDs))
	for id := range requiredIDs {
		ids = append(ids, id)
	}
	sort.Strings(ids)

	var out []error
	for _, id := range ids {
		if !strings.Contains(curApply, id) {
			out = append(out, fmt.Errorf("CHANGELOG.md の ## %s「反映のときにすること」に migration %q の参照がありません", curVer, id))
		}
	}
	return out
}

func gitAddedMigrations(repoDir, fromRef string) ([]string, error) {
	cmd := exec.Command("git", "-C", repoDir, "log", fromRef+"..HEAD", "--diff-filter=A", "--name-only", "--format=", "--", "migrations/")
	b, err := cmd.CombinedOutput()
	if err != nil {
		return nil, fmt.Errorf("git log %s..HEAD に失敗しました: %w (%s)", fromRef, err, strings.TrimSpace(string(b)))
	}
	seen := make(map[string]bool)
	var out []string
	for _, raw := range strings.Split(strings.ReplaceAll(string(b), "\r\n", "\n"), "\n") {
		p := strings.TrimSpace(raw)
		if p == "" || p == "migrations/README.md" {
			continue
		}
		p = filepath.ToSlash(p)
		if !seen[p] {
			seen[p] = true
			out = append(out, p)
		}
	}
	sort.Strings(out)
	return out, nil
}
