package wingetstub

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"sort"
	"strings"
)

const (
	// EnvStateFile points to the JSON state file persisted by the winget.exe stub.
	EnvStateFile = "DOTFILES_E2E_WINGET_STATE"
	// EnvAgyVersion overrides the version printed by the agy.exe --version stub.
	EnvAgyVersion = "DOTFILES_E2E_AGY_VERSION"
	// EnvAgyVersionFile points to a text file containing the version printed by agy.exe --version.
	EnvAgyVersionFile = "DOTFILES_E2E_AGY_VERSION_FILE"

	// ExitNoApplicationsFound matches Windows Package Manager HRESULT 0x8A150014
	// (APPINSTALLER_CLI_ERROR_NO_APPLICATIONS_FOUND = -1978335212).
	ExitNoApplicationsFound = 0x8A150014

	// DefaultUnpinnedVersion is installed when `winget install` has no --version flag.
	DefaultUnpinnedVersion = "1.0.0"
)

// PackageRecord represents a single installed package in the stub's local JSON store.
type PackageRecord struct {
	ID      string `json:"id"`
	Version string `json:"version"`
	Source  string `json:"source"`
	Scope   string `json:"scope,omitempty"`
}

// CallLog records one invocation of the winget stub for test assertions.
type CallLog struct {
	Command string   `json:"command"`
	Args    []string `json:"args"`
}

// State is the JSON schema stored at EnvStateFile.
type State struct {
	Packages map[string]PackageRecord `json:"packages"`
	Calls    []CallLog                `json:"calls"`
}

// LoadState reads the stub state file, returning an empty State if it does not yet exist.
func LoadState(path string) (State, error) {
	b, err := os.ReadFile(path)
	if err != nil {
		if errors.Is(err, os.ErrNotExist) {
			return State{Packages: map[string]PackageRecord{}}, nil
		}
		return State{}, fmt.Errorf("read winget stub state %s: %w", path, err)
	}
	var st State
	if err := json.Unmarshal(b, &st); err != nil {
		return State{}, fmt.Errorf("parse winget stub state %s: %w", path, err)
	}
	if st.Packages == nil {
		st.Packages = map[string]PackageRecord{}
	}
	return st, nil
}

// SaveState writes State atomically to path.
func SaveState(path string, st State) error {
	if st.Packages == nil {
		st.Packages = map[string]PackageRecord{}
	}
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return err
	}
	b, err := json.MarshalIndent(st, "", "  ")
	if err != nil {
		return err
	}
	b = append(b, '\n')
	tmp, err := os.CreateTemp(filepath.Dir(path), ".winget-state-*.tmp")
	if err != nil {
		return err
	}
	tmpPath := tmp.Name()
	if _, err := tmp.Write(b); err != nil {
		_ = tmp.Close()
		_ = os.Remove(tmpPath)
		return err
	}
	if err := tmp.Close(); err != nil {
		_ = os.Remove(tmpPath)
		return err
	}
	if err := os.Rename(tmpPath, path); err != nil {
		// On Windows os.Rename may fail if destination exists on some filesystems; fallback to remove+rename.
		_ = os.Remove(path)
		if err2 := os.Rename(tmpPath, path); err2 != nil {
			_ = os.Remove(tmpPath)
			return err2
		}
	}
	return nil
}

// FindPackage looks up a package case-insensitively by ID (and optional source).
func (s State) FindPackage(pkgID, source string) (PackageRecord, bool) {
	key := strings.ToLower(strings.TrimSpace(pkgID))
	rec, ok := s.Packages[key]
	if !ok {
		return PackageRecord{}, false
	}
	if src := strings.TrimSpace(source); src != "" && rec.Source != "" && !strings.EqualFold(rec.Source, src) {
		return PackageRecord{}, false
	}
	return rec, true
}

// SetPackage inserts or updates a package in State.
func (s *State) SetPackage(rec PackageRecord) {
	if s.Packages == nil {
		s.Packages = map[string]PackageRecord{}
	}
	if rec.Source == "" {
		rec.Source = "winget"
	}
	s.Packages[strings.ToLower(strings.TrimSpace(rec.ID))] = rec
}

// DeletePackage removes a package from State by ID (case-insensitive).
func (s *State) DeletePackage(pkgID string) bool {
	key := strings.ToLower(strings.TrimSpace(pkgID))
	if _, ok := s.Packages[key]; !ok {
		return false
	}
	delete(s.Packages, key)
	return true
}

// RunWinget executes the stateful winget.exe stub CLI and returns the exit code.
func RunWinget(args []string, stdout, stderr io.Writer) int {
	if len(args) == 0 {
		_, _ = fmt.Fprintln(stdout, "Windows Package Manager stub v1.30.310")
		return 0
	}
	cmd := strings.ToLower(strings.TrimSpace(args[0]))
	if cmd == "--version" || cmd == "-v" {
		_, _ = fmt.Fprintln(stdout, "v1.30.310")
		return 0
	}

	statePath := strings.TrimSpace(os.Getenv(EnvStateFile))
	if statePath == "" {
		_, _ = fmt.Fprintf(stderr, "winget stub error: %s is not set\n", EnvStateFile)
		return 2
	}

	st, err := LoadState(statePath)
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "winget stub error: %v\n", err)
		return 2
	}

	parsed := parseWingetFlags(args[1:])
	st.Calls = append(st.Calls, CallLog{
		Command: cmd,
		Args:    append([]string(nil), args[1:]...),
	})

	switch cmd {
	case "list":
		if saveErr := SaveState(statePath, st); saveErr != nil {
			_, _ = fmt.Fprintf(stderr, "winget stub error: %v\n", saveErr)
			return 2
		}
		if parsed.id != "" {
			rec, ok := st.FindPackage(parsed.id, parsed.source)
			if !ok {
				_, _ = fmt.Fprintln(stdout, "No installed package found matching input criteria.")
				return int(uint32(ExitNoApplicationsFound))
			}
			writeWingetTable(stdout, []PackageRecord{rec})
			return 0
		}
		var matched []PackageRecord
		for _, rec := range st.Packages {
			if parsed.source != "" && rec.Source != "" && !strings.EqualFold(rec.Source, parsed.source) {
				continue
			}
			matched = append(matched, rec)
		}
		sort.Slice(matched, func(i, j int) bool {
			return strings.ToLower(matched[i].ID) < strings.ToLower(matched[j].ID)
		})
		writeWingetTable(stdout, matched)
		return 0

	case "install":
		if parsed.id == "" {
			_, _ = fmt.Fprintln(stderr, "winget stub error: install requires --id")
			return 2
		}
		ver := parsed.version
		if ver == "" {
			ver = DefaultUnpinnedVersion
		}
		src := parsed.source
		if src == "" {
			src = "winget"
		}
		st.SetPackage(PackageRecord{
			ID:      parsed.id,
			Version: ver,
			Source:  src,
			Scope:   parsed.scope,
		})
		if saveErr := SaveState(statePath, st); saveErr != nil {
			_, _ = fmt.Fprintf(stderr, "winget stub error: %v\n", saveErr)
			return 2
		}
		_, _ = fmt.Fprintf(stdout, "Successfully installed %s (%s)\n", parsed.id, ver)
		return 0

	case "uninstall":
		if parsed.id == "" {
			_, _ = fmt.Fprintln(stderr, "winget stub error: uninstall requires --id")
			return 2
		}
		removed := st.DeletePackage(parsed.id)
		if saveErr := SaveState(statePath, st); saveErr != nil {
			_, _ = fmt.Fprintf(stderr, "winget stub error: %v\n", saveErr)
			return 2
		}
		if !removed {
			_, _ = fmt.Fprintln(stdout, "No installed package found matching input criteria.")
			return int(uint32(ExitNoApplicationsFound))
		}
		_, _ = fmt.Fprintf(stdout, "Successfully uninstalled %s\n", parsed.id)
		return 0

	default:
		_, _ = fmt.Fprintf(stderr, "winget stub error: unsupported command %q\n", args[0])
		return 2
	}
}

type wingetFlags struct {
	id      string
	version string
	source  string
	scope   string
	exact   bool
}

func parseWingetFlags(args []string) wingetFlags {
	var f wingetFlags
	for i := 0; i < len(args); i++ {
		tok := args[i]
		lower := strings.ToLower(tok)
		nextVal := func() string {
			if i+1 < len(args) {
				i++
				return args[i]
			}
			return ""
		}
		switch {
		case lower == "--id" || lower == "-id":
			f.id = nextVal()
		case strings.HasPrefix(lower, "--id="):
			f.id = tok[len("--id="):]
		case lower == "--version" || lower == "-v":
			f.version = nextVal()
		case strings.HasPrefix(lower, "--version="):
			f.version = tok[len("--version="):]
		case lower == "--source" || lower == "-s":
			f.source = nextVal()
		case strings.HasPrefix(lower, "--source="):
			f.source = tok[len("--source="):]
		case lower == "--scope":
			f.scope = nextVal()
		case strings.HasPrefix(lower, "--scope="):
			f.scope = tok[len("--scope="):]
		case lower == "--exact" || lower == "-e":
			f.exact = true
		}
	}
	return f
}

// writeWingetTable prints the winget list table using a distinct Name column that never
// equals the package ID (matching real winget so token-based parsers always read Version
// from the column after Id).
func writeWingetTable(w io.Writer, records []PackageRecord) {
	_, _ = fmt.Fprintf(w, "%-24s %-32s %-16s %s\n", "Name", "Id", "Version", "Source")
	_, _ = fmt.Fprintln(w, strings.Repeat("-", 82))
	for _, r := range records {
		src := r.Source
		if src == "" {
			src = "winget"
		}
		name := displayNameForID(r.ID)
		_, _ = fmt.Fprintf(w, "%-24s %-32s %-16s %s\n", name, r.ID, r.Version, src)
	}
}

func displayNameForID(id string) string {
	// Always produce a Name distinct from id to avoid matching id in Name column.
	parts := strings.Split(id, ".")
	short := parts[len(parts)-1]
	if short == "" || strings.EqualFold(short, id) {
		return "StubPackage"
	}
	return "Stub_" + short
}

// RunAgy executes the lightweight agy.exe stub for testing version_command = ["agy", "--version"].
func RunAgy(args []string, stdout, stderr io.Writer) int {
	for _, a := range args {
		if a == "--version" || a == "-v" {
			ver := resolveAgyVersion()
			if ver == "" {
				_, _ = fmt.Fprintln(stderr, "agy stub error: no version configured")
				return 1
			}
			_, _ = fmt.Fprintf(stdout, "agy %s\n", ver)
			return 0
		}
	}
	_, _ = fmt.Fprintln(stdout, "agy stub")
	return 0
}

func resolveAgyVersion() string {
	if file := strings.TrimSpace(os.Getenv(EnvAgyVersionFile)); file != "" {
		if b, err := os.ReadFile(file); err == nil {
			if v := strings.TrimSpace(string(b)); v != "" {
				return v
			}
		}
	}
	if v := strings.TrimSpace(os.Getenv(EnvAgyVersion)); v != "" {
		return v
	}
	if statePath := strings.TrimSpace(os.Getenv(EnvStateFile)); statePath != "" {
		if st, err := LoadState(statePath); err == nil {
			if rec, ok := st.FindPackage("Google.AntigravityCLI", ""); ok && rec.Version != "" {
				return rec.Version
			}
		}
	}
	return ""
}
