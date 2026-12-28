package backend

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"os/exec"
	"regexp"
	"strings"
	"time"
)

const (
	VersionPolicyExact   = "exact"
	VersionPolicyAtLeast = "at_least"

	defaultCommandProbeTimeout = 10 * time.Second
)

var versionTokenPattern = regexp.MustCompile(
	`(?i)(?:^|[^0-9A-Za-z._-])v?(\d+\.\d+(?:\.\d+){0,2}(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?)(?:$|[^0-9A-Za-z._-])`,
)

// ValidateVersionPolicy checks that policy is one of "exact" or "at_least".
func ValidateVersionPolicy(policy string) error {
	switch policy {
	case VersionPolicyExact, VersionPolicyAtLeast:
		return nil
	default:
		return fmt.Errorf("invalid version_policy %q: must be %q or %q", policy, VersionPolicyExact, VersionPolicyAtLeast)
	}
}

// ParsedVersion represents a parsed SemVer or N-part Windows version (e.g. 1.2.3.4, v1.2.3-rc.1+build).
type ParsedVersion struct {
	Core       []string
	Prerelease []string
}

// ParseVersion parses SemVer (1.2.3), 4-part Windows versions (1.2.3.4), optional leading v/V,
// pre-release identifiers (-alpha.1, -rc.2), and optional build metadata (+build.123).
func ParseVersion(raw string) (ParsedVersion, error) {
	s := strings.TrimSpace(raw)
	if s == "" {
		return ParsedVersion{}, errors.New("version string is empty")
	}

	// Strip a single optional leading v or V when followed by a digit.
	if len(s) >= 2 && (s[0] == 'v' || s[0] == 'V') && isASCIIDigit(s[1]) {
		s = s[1:]
	}

	// Strip build metadata (+...) which does not affect precedence per SemVer 2.0.0.
	if idx := strings.IndexByte(s, '+'); idx >= 0 {
		if idx == len(s)-1 {
			return ParsedVersion{}, fmt.Errorf("invalid version %q: empty build metadata", raw)
		}
		s = s[:idx]
	}

	// Split optional pre-release suffix at the first '-'.
	coreStr := s
	var prerelease []string
	if idx := strings.IndexByte(s, '-'); idx >= 0 {
		coreStr = s[:idx]
		preStr := s[idx+1:]
		if preStr == "" {
			return ParsedVersion{}, fmt.Errorf("invalid version %q: empty pre-release suffix", raw)
		}
		parts := strings.Split(preStr, ".")
		for _, p := range parts {
			if p == "" || !isValidPrereleaseIdent(p) {
				return ParsedVersion{}, fmt.Errorf("invalid version %q: malformed pre-release identifier %q", raw, p)
			}
		}
		prerelease = parts
	}

	if coreStr == "" {
		return ParsedVersion{}, fmt.Errorf("invalid version %q: empty numeric core", raw)
	}
	rawSegments := strings.Split(coreStr, ".")
	core := make([]string, len(rawSegments))
	for i, seg := range rawSegments {
		if seg == "" || !isAllASCIIDigits(seg) {
			return ParsedVersion{}, fmt.Errorf("invalid version %q: non-numeric segment %q", raw, seg)
		}
		core[i] = trimLeadingZeros(seg)
	}

	return ParsedVersion{
		Core:       core,
		Prerelease: prerelease,
	}, nil
}

// CompareVersion compares two version strings and returns:
//   - -1 if a < b
//   - 0 if a == b
//   - +1 if a > b
//
// Trailing zero numeric segments are equivalent (e.g. 1.2.3 == 1.2.3.0),
// build metadata (+...) is ignored, and pre-release versions sort before release versions.
func CompareVersion(a, b string) (int, error) {
	va, err := ParseVersion(a)
	if err != nil {
		return 0, fmt.Errorf("parse left version: %w", err)
	}
	vb, err := ParseVersion(b)
	if err != nil {
		return 0, fmt.Errorf("parse right version: %w", err)
	}

	maxLen := len(va.Core)
	if len(vb.Core) > maxLen {
		maxLen = len(vb.Core)
	}
	for i := 0; i < maxLen; i++ {
		sa := "0"
		if i < len(va.Core) {
			sa = va.Core[i]
		}
		sb := "0"
		if i < len(vb.Core) {
			sb = vb.Core[i]
		}
		if cmp := compareNumericStrings(sa, sb); cmp != 0 {
			return cmp, nil
		}
	}

	// Numeric cores are equal; compare pre-release per SemVer 2.0.0.
	hasPreA := len(va.Prerelease) > 0
	hasPreB := len(vb.Prerelease) > 0
	switch {
	case !hasPreA && !hasPreB:
		return 0, nil
	case !hasPreA && hasPreB:
		return 1, nil
	case hasPreA && !hasPreB:
		return -1, nil
	}

	minPre := len(va.Prerelease)
	if len(vb.Prerelease) < minPre {
		minPre = len(vb.Prerelease)
	}
	for i := 0; i < minPre; i++ {
		pa := va.Prerelease[i]
		pb := vb.Prerelease[i]
		numA := isAllASCIIDigits(pa)
		numB := isAllASCIIDigits(pb)
		switch {
		case numA && numB:
			if cmp := compareNumericStrings(trimLeadingZeros(pa), trimLeadingZeros(pb)); cmp != 0 {
				return cmp, nil
			}
		case numA && !numB:
			return -1, nil
		case !numA && numB:
			return 1, nil
		default:
			if cmp := strings.Compare(pa, pb); cmp != 0 {
				return cmp, nil
			}
		}
	}
	if len(va.Prerelease) < len(vb.Prerelease) {
		return -1, nil
	}
	if len(va.Prerelease) > len(vb.Prerelease) {
		return 1, nil
	}
	return 0, nil
}

// VersionAtLeast reports whether installed >= minimum according to CompareVersion.
func VersionAtLeast(installed, minimum string) (bool, error) {
	cmp, err := CompareVersion(installed, minimum)
	if err != nil {
		return false, err
	}
	return cmp >= 0, nil
}

// DefaultCommandRunner executes argv[0] directly with argv[1:] via exec.CommandContext
// (never through a shell) using a bounded timeout derived from ctx.
func DefaultCommandRunner(ctx context.Context, argv []string) (string, error) {
	if len(argv) == 0 || strings.TrimSpace(argv[0]) == "" {
		return "", errors.New("command argv must not be empty")
	}
	probeCtx, cancel := context.WithTimeout(ctx, defaultCommandProbeTimeout)
	defer cancel()

	cmd := exec.CommandContext(probeCtx, argv[0], argv[1:]...)
	var buf bytes.Buffer
	cmd.Stdout = &buf
	cmd.Stderr = &buf
	err := cmd.Run()
	return buf.String(), err
}

// ExtractVersionFromOutput extracts the first valid version string (containing at least
// major.minor) from command output such as `agy --version`.
// Standalone lines that parse cleanly take precedence over embedded version tokens.
func ExtractVersionFromOutput(raw string) (string, bool) {
	normalized := strings.ReplaceAll(raw, "\r\n", "\n")
	normalized = strings.ReplaceAll(normalized, "\r", "\n")
	lines := strings.Split(normalized, "\n")

	for _, line := range lines {
		trimmed := strings.TrimSpace(line)
		if trimmed == "" || !strings.Contains(trimmed, ".") {
			continue
		}
		if _, err := ParseVersion(trimmed); err == nil {
			return stripLeadingVersionPrefix(trimmed), true
		}
	}

	for _, line := range lines {
		rest := line
		for len(rest) > 0 {
			loc := versionTokenPattern.FindStringSubmatchIndex(rest)
			if loc == nil {
				break
			}
			cand := rest[loc[2]:loc[3]]
			if _, err := ParseVersion(cand); err == nil {
				return cand, true
			}
			if loc[3] <= 0 {
				break
			}
			rest = rest[loc[3]:]
		}
	}

	return "", false
}

func stripLeadingVersionPrefix(s string) string {
	if len(s) >= 2 && (s[0] == 'v' || s[0] == 'V') && isASCIIDigit(s[1]) {
		return s[1:]
	}
	return s
}

func isASCIIDigit(c byte) bool {
	return c >= '0' && c <= '9'
}

func isAllASCIIDigits(s string) bool {
	if s == "" {
		return false
	}
	for i := 0; i < len(s); i++ {
		if !isASCIIDigit(s[i]) {
			return false
		}
	}
	return true
}

func isValidPrereleaseIdent(s string) bool {
	for i := 0; i < len(s); i++ {
		c := s[i]
		if (c >= '0' && c <= '9') || (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '-' {
			continue
		}
		return false
	}
	return true
}

func trimLeadingZeros(s string) string {
	trimmed := strings.TrimLeft(s, "0")
	if trimmed == "" {
		return "0"
	}
	return trimmed
}

func compareNumericStrings(a, b string) int {
	if len(a) != len(b) {
		if len(a) < len(b) {
			return -1
		}
		return 1
	}
	return strings.Compare(a, b)
}
