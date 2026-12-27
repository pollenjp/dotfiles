package migrations

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"
)

// SupportedStatuses は applied_migrations.<id>.status で許可する値。
var SupportedStatuses = []string{"applied", "skipped", "manual-notified"}

// MigrationRecord は applied.json の applied_migrations の 1 エントリを表す。
type MigrationRecord struct {
	Status string `json:"status"`
	At     string `json:"at"`
	Note   string `json:"note,omitempty"`
}

// dotfiles-ref.LINT.IfChange(applied-state-schema)
// AppliedState は ~/.local/state/dotfiles/applied.json の構造を表す。
type AppliedState struct {
	SchemaVersion     int                        `json:"schema_version"`
	Version           string                     `json:"version"`
	Commit            string                     `json:"commit"`
	UpdatedAt         string                     `json:"updated_at"`
	AppliedMigrations map[string]MigrationRecord `json:"applied_migrations"`
}

// dotfiles-ref.LINT.ThenChange(nix/scripts/setup.sh:applied-state-schema, win/runner/src/applied_state.rs:applied-state-schema)

// NewEmptyState は空の AppliedState を返す。
func NewEmptyState() *AppliedState {
	return &AppliedState{
		SchemaVersion:     1,
		AppliedMigrations: make(map[string]MigrationRecord),
	}
}

// DefaultStatePath は既定の ~/.local/state/dotfiles/applied.json の絶対パスを返す。
func DefaultStatePath() (string, error) {
	home, err := os.UserHomeDir()
	if err != nil {
		return "", fmt.Errorf("ホームディレクトリを取得できません: %w", err)
	}
	return filepath.Join(home, ".local", "state", "dotfiles", "applied.json"), nil
}

// LoadState は applied.json を読み込む。path が "-" の場合は stdin から読む。
// ファイルが存在しない場合は (空の状態, false, nil) を返す。
func LoadState(path string, stdin io.Reader) (*AppliedState, bool, error) {
	var (
		data []byte
		err  error
	)
	if path == "-" {
		if stdin == nil {
			return NewEmptyState(), false, nil
		}
		data, err = io.ReadAll(stdin)
		if err != nil {
			return nil, false, fmt.Errorf("標準入力から状態 JSON を読めません: %w", err)
		}
		if strings.TrimSpace(string(data)) == "" {
			return NewEmptyState(), false, nil
		}
	} else {
		data, err = os.ReadFile(path)
		if err != nil {
			if errors.Is(err, os.ErrNotExist) {
				return NewEmptyState(), false, nil
			}
			return nil, false, fmt.Errorf("%s を読めません: %w", path, err)
		}
	}

	var raw map[string]json.RawMessage
	if err := json.Unmarshal(data, &raw); err != nil {
		return nil, true, fmt.Errorf("状態ファイル (%s) が不正な JSON オブジェクトです: %w", path, err)
	}

	st := NewEmptyState()
	if err := json.Unmarshal(data, st); err != nil {
		return nil, true, fmt.Errorf("状態ファイル (%s) の構造が不正です: %w", path, err)
	}
	if st.SchemaVersion == 0 {
		st.SchemaVersion = 1
	}
	if st.AppliedMigrations == nil {
		st.AppliedMigrations = make(map[string]MigrationRecord)
	}
	return st, true, nil
}

// MarkState は AppliedState に 1 件の migration 実施記録をマージする。
func MarkState(st *AppliedState, id, status, note, at, version, commit string) error {
	if err := ValidID(id); err != nil {
		return err
	}
	if !slices.Contains(SupportedStatuses, status) {
		return fmt.Errorf("status が不正です: %q (許可: %s)", status, strings.Join(SupportedStatuses, ", "))
	}
	if at == "" {
		at = time.Now().UTC().Format(time.RFC3339)
	} else if _, err := time.Parse(time.RFC3339, at); err != nil {
		return fmt.Errorf("--at は RFC3339 形式で指定してください: %w", err)
	}
	if version != "" {
		if _, err := ParseSemVer(version); err != nil {
			return fmt.Errorf("--version: %w", err)
		}
		st.Version = version
	}
	if commit != "" {
		st.Commit = commit
	}
	st.SchemaVersion = 1
	if st.AppliedMigrations == nil {
		st.AppliedMigrations = make(map[string]MigrationRecord)
	}
	st.AppliedMigrations[id] = MigrationRecord{
		Status: status,
		At:     at,
		Note:   note,
	}
	return nil
}

// FormatStateJSON は AppliedState を 2 スペースインデント・末尾 LF の JSON へ整形する。
func FormatStateJSON(st *AppliedState) ([]byte, error) {
	if st.SchemaVersion == 0 {
		st.SchemaVersion = 1
	}
	if st.AppliedMigrations == nil {
		st.AppliedMigrations = make(map[string]MigrationRecord)
	}
	b, err := json.MarshalIndent(st, "", "  ")
	if err != nil {
		return nil, err
	}
	return append(b, '\n'), nil
}

// WriteAtomic は同ディレクトリの一時ファイル経由で原子的にファイルを書き換える。
func WriteAtomic(path string, data []byte) error {
	dir := filepath.Dir(path)
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return fmt.Errorf("ディレクトリを作成できません (%s): %w", dir, err)
	}
	tmp, err := os.CreateTemp(dir, ".applied.json.tmp.*")
	if err != nil {
		return fmt.Errorf("一時ファイルを作成できません (%s): %w", dir, err)
	}
	tmpName := tmp.Name()
	cleanup := true
	defer func() {
		if cleanup {
			_ = os.Remove(tmpName)
		}
	}()
	if _, err := tmp.Write(data); err != nil {
		_ = tmp.Close()
		return fmt.Errorf("一時ファイルへ書き込めません: %w", err)
	}
	if err := tmp.Close(); err != nil {
		return fmt.Errorf("一時ファイルを閉じられません: %w", err)
	}
	if err := os.Rename(tmpName, path); err != nil {
		return fmt.Errorf("ファイルを置き換えられません (%s): %w", path, err)
	}
	cleanup = false
	return nil
}
