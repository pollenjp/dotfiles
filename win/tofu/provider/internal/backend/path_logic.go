package backend

import (
	"os"
	"strings"
)

// NormalizePathEntry canonicalizes a Windows PATH entry for case-insensitive comparison.
func NormalizePathEntry(entry string) string {
	s := strings.TrimSpace(entry)
	s = strings.Trim(s, `"`)
	s = strings.ReplaceAll(s, "/", `\`)
	for len(s) > 3 && strings.HasSuffix(s, `\`) {
		s = strings.TrimSuffix(s, `\`)
	}
	if len(s) > 1 && strings.HasSuffix(s, `\`) && !strings.HasSuffix(s, `:\`) {
		s = strings.TrimSuffix(s, `\`)
	}
	return strings.ToLower(s)
}

// ExpandWindowsEnv expands %VAR% references using lookup (leaving unknown %VAR% intact).
func ExpandWindowsEnv(s string, lookup func(string) (string, bool)) string {
	if lookup == nil {
		lookup = os.LookupEnv
	}
	var out strings.Builder
	out.Grow(len(s))
	rest := s
	for {
		i := strings.IndexByte(rest, '%')
		if i < 0 {
			out.WriteString(rest)
			break
		}
		out.WriteString(rest[:i])
		after := rest[i+1:]
		j := strings.IndexByte(after, '%')
		if j <= 0 {
			out.WriteByte('%')
			rest = after
			continue
		}
		name := after[:j]
		if v, ok := lookup(name); ok {
			out.WriteString(v)
		} else {
			out.WriteByte('%')
			out.WriteString(name)
			out.WriteByte('%')
		}
		rest = after[j+1:]
	}
	return out.String()
}

func pathEntryMatches(part, targetNorm string, lookup func(string) (string, bool)) bool {
	trimmed := strings.TrimSpace(part)
	if trimmed == "" {
		return false
	}
	if NormalizePathEntry(trimmed) == targetNorm {
		return true
	}
	expanded := ExpandWindowsEnv(strings.Trim(trimmed, `"`), lookup)
	return expanded != "" && NormalizePathEntry(expanded) == targetNorm
}

// PathContains reports whether raw semicolon-delimited PATH contains target.
func PathContains(raw, target string, lookup func(string) (string, bool)) bool {
	want := NormalizePathEntry(ExpandWindowsEnv(target, lookup))
	if want == "" {
		return false
	}
	for _, part := range strings.Split(raw, ";") {
		if pathEntryMatches(part, want, lookup) {
			return true
		}
	}
	return false
}

// PathWithEntry returns raw with target added at position ("append" or "prepend"),
// preserving all other entries and %VAR% expressions.
func PathWithEntry(raw, target, position string, lookup func(string) (string, bool)) string {
	want := NormalizePathEntry(ExpandWindowsEnv(target, lookup))
	if want == "" {
		return raw
	}
	base := strings.TrimRight(raw, ";")
	if position == "prepend" {
		rest := make([]string, 0)
		if base != "" {
			for _, part := range strings.Split(base, ";") {
				if !pathEntryMatches(part, want, lookup) {
					rest = append(rest, part)
				}
			}
		}
		if len(rest) == 0 {
			return target
		}
		return target + ";" + strings.Join(rest, ";")
	}
	// append
	if PathContains(raw, target, lookup) {
		return raw
	}
	if base == "" {
		return target
	}
	return base + ";" + target
}

// PathWithoutEntry removes entries matching target from raw while preserving all other entries.
func PathWithoutEntry(raw, target string, lookup func(string) (string, bool)) string {
	want := NormalizePathEntry(ExpandWindowsEnv(target, lookup))
	if want == "" || raw == "" {
		return raw
	}
	trimmed := strings.TrimRight(raw, ";")
	if trimmed == "" {
		return ""
	}
	kept := make([]string, 0)
	for _, part := range strings.Split(trimmed, ";") {
		if !pathEntryMatches(part, want, lookup) {
			kept = append(kept, part)
		}
	}
	return strings.Join(kept, ";")
}
