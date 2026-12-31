package tfgen

import (
	"fmt"
	"path"
	"sort"
	"strconv"
	"strings"
)

// ClaudeTokenDecl represents an entry in base module's claude_tokens variable.
type ClaudeTokenDecl struct {
	Label string
	Item  string
}

// GithubTokenDecl represents an entry in base module's github_tokens variable.
type GithubTokenDecl struct {
	Account string
	Label   string
	Item    string
}

// MainTFSpec specifies the contents of a generated host main.tf for an E2E test case.
type MainTFSpec struct {
	ProviderVersion       string
	ModuleSource          string
	RepoRoot              string
	Group                 string
	UserProfile           string
	LocalAppData          string
	SystemRoot            string
	PilotSteps            []string
	Tools                 map[string]bool
	PrAssignee            *string
	ClaudeTokens          map[string]ClaudeTokenDecl
	GithubTokens          map[string]GithubTokenDecl
	CcPagesPort           *int
	CcPagesTaskName       string
	NotionProfile         *string
	NotionRoutes          map[string]string
	NotionOverrideHCL     string
	HcCoreAtLogon         *bool
	HcCoreAtLogonTaskName string
	MupdfVersion          string
	MupdfSHA256           string
	MupdfURL              string
	GcloudVersion         string
	GcloudSHA256          string
	GcloudURL             string
	ExtraHCL              string
}

// RenderMainTF renders a formatted OpenTofu main.tf file from spec.
func RenderMainTF(spec MainTFSpec) string {
	group := spec.Group
	if strings.TrimSpace(group) == "" {
		group = "minimum"
	}
	provVer := spec.ProviderVersion
	if strings.TrimSpace(provVer) == "" {
		provVer = "0.1.0"
	}

	var b strings.Builder
	b.WriteString("terraform {\n")
	b.WriteString("  required_version = \">= 1.13.0\"\n\n")
	b.WriteString("  required_providers {\n")
	b.WriteString("    windotfiles = {\n")
	b.WriteString("      source  = \"registry.opentofu.org/pollenjp/windotfiles\"\n")
	fmt.Fprintf(&b, "      version = %s\n", hclQuote(provVer))
	b.WriteString("    }\n")
	b.WriteString("  }\n")
	b.WriteString("}\n\n")
	b.WriteString("provider \"windotfiles\" {}\n\n")

	b.WriteString("module \"base\" {\n")
	fmt.Fprintf(&b, "  source         = %s\n", hclQuote(spec.ModuleSource))
	fmt.Fprintf(&b, "  repo_root      = %s\n", hclQuote(toForwardSlash(spec.RepoRoot)))
	fmt.Fprintf(&b, "  group          = %s\n", hclQuote(group))
	fmt.Fprintf(&b, "  user_profile   = %s\n", hclQuote(spec.UserProfile))
	fmt.Fprintf(&b, "  local_app_data = %s\n", hclQuote(spec.LocalAppData))
	if strings.TrimSpace(spec.SystemRoot) != "" {
		fmt.Fprintf(&b, "  system_root    = %s\n", hclQuote(spec.SystemRoot))
	}

	if len(spec.PilotSteps) == 0 {
		b.WriteString("  pilot_steps    = []\n")
	} else {
		b.WriteString("  pilot_steps = [\n")
		for _, step := range spec.PilotSteps {
			fmt.Fprintf(&b, "    %s,\n", hclQuote(step))
		}
		b.WriteString("  ]\n")
	}

	if len(spec.Tools) == 0 {
		b.WriteString("  tools          = {}\n")
	} else {
		keys := make([]string, 0, len(spec.Tools))
		for k := range spec.Tools {
			keys = append(keys, k)
		}
		sort.Strings(keys)
		b.WriteString("  tools = {\n")
		for _, k := range keys {
			fmt.Fprintf(&b, "    %s = %t\n", k, spec.Tools[k])
		}
		b.WriteString("  }\n")
	}

	if spec.PrAssignee != nil {
		fmt.Fprintf(&b, "  pr_assignee = %s\n", hclQuote(*spec.PrAssignee))
	}

	if len(spec.ClaudeTokens) > 0 {
		keys := make([]string, 0, len(spec.ClaudeTokens))
		for k := range spec.ClaudeTokens {
			keys = append(keys, k)
		}
		sort.Strings(keys)
		b.WriteString("  claude_tokens = {\n")
		for _, k := range keys {
			t := spec.ClaudeTokens[k]
			fmt.Fprintf(&b, "    %s = {\n", hclQuote(k))
			if t.Label != "" {
				fmt.Fprintf(&b, "      label = %s\n", hclQuote(t.Label))
			}
			if t.Item != "" {
				fmt.Fprintf(&b, "      item  = %s\n", hclQuote(t.Item))
			}
			b.WriteString("    }\n")
		}
		b.WriteString("  }\n")
	}

	if len(spec.GithubTokens) > 0 {
		keys := make([]string, 0, len(spec.GithubTokens))
		for k := range spec.GithubTokens {
			keys = append(keys, k)
		}
		sort.Strings(keys)
		b.WriteString("  github_tokens = {\n")
		for _, k := range keys {
			t := spec.GithubTokens[k]
			fmt.Fprintf(&b, "    %s = {\n", hclQuote(k))
			fmt.Fprintf(&b, "      account = %s\n", hclQuote(t.Account))
			if t.Label != "" {
				fmt.Fprintf(&b, "      label   = %s\n", hclQuote(t.Label))
			}
			if t.Item != "" {
				fmt.Fprintf(&b, "      item    = %s\n", hclQuote(t.Item))
			}
			b.WriteString("    }\n")
		}
		b.WriteString("  }\n")
	}

	if spec.CcPagesPort != nil {
		fmt.Fprintf(&b, "  cc_pages_port = %d\n", *spec.CcPagesPort)
	}
	if strings.TrimSpace(spec.CcPagesTaskName) != "" {
		fmt.Fprintf(&b, "  cc_pages_task_name = %s\n", hclQuote(spec.CcPagesTaskName))
	}

	if spec.NotionProfile != nil {
		fmt.Fprintf(&b, "  notion_profile = %s\n", hclQuote(*spec.NotionProfile))
	}
	if len(spec.NotionRoutes) > 0 {
		keys := make([]string, 0, len(spec.NotionRoutes))
		for k := range spec.NotionRoutes {
			keys = append(keys, k)
		}
		sort.Strings(keys)
		b.WriteString("  notion_routes = {\n")
		for _, k := range keys {
			fmt.Fprintf(&b, "    %s = %s\n", hclQuote(k), hclQuote(spec.NotionRoutes[k]))
		}
		b.WriteString("  }\n")
	}
	if strings.TrimSpace(spec.NotionOverrideHCL) != "" {
		fmt.Fprintf(&b, "  notion_override = %s\n", strings.TrimSpace(spec.NotionOverrideHCL))
	}

	if spec.HcCoreAtLogon != nil {
		fmt.Fprintf(&b, "  hc_core_at_logon = %t\n", *spec.HcCoreAtLogon)
	}
	if strings.TrimSpace(spec.HcCoreAtLogonTaskName) != "" {
		fmt.Fprintf(&b, "  hc_core_at_logon_task_name = %s\n", hclQuote(spec.HcCoreAtLogonTaskName))
	}

	if strings.TrimSpace(spec.MupdfVersion) != "" {
		fmt.Fprintf(&b, "  mupdf_version = %s\n", hclQuote(spec.MupdfVersion))
	}
	if strings.TrimSpace(spec.MupdfSHA256) != "" {
		fmt.Fprintf(&b, "  mupdf_sha256 = %s\n", hclQuote(spec.MupdfSHA256))
	}
	if strings.TrimSpace(spec.MupdfURL) != "" {
		fmt.Fprintf(&b, "  mupdf_url = %s\n", hclQuote(spec.MupdfURL))
	}

	if strings.TrimSpace(spec.GcloudVersion) != "" {
		fmt.Fprintf(&b, "  gcloud_version = %s\n", hclQuote(spec.GcloudVersion))
	}
	if strings.TrimSpace(spec.GcloudSHA256) != "" {
		fmt.Fprintf(&b, "  gcloud_sha256 = %s\n", hclQuote(spec.GcloudSHA256))
	}
	if strings.TrimSpace(spec.GcloudURL) != "" {
		fmt.Fprintf(&b, "  gcloud_url = %s\n", hclQuote(spec.GcloudURL))
	}

	b.WriteString("}\n")

	if strings.TrimSpace(spec.ExtraHCL) != "" {
		b.WriteString("\n")
		b.WriteString(strings.TrimRight(spec.ExtraHCL, "\r\n"))
		b.WriteString("\n")
	}
	return b.String()
}

// RenderHostTOML renders a minimal host.toml file for dotfiles-win --host-file.
func RenderHostTOML(group string, tools map[string]bool) string {
	if strings.TrimSpace(group) == "" {
		group = "minimum"
	}
	var b strings.Builder
	fmt.Fprintf(&b, "group = %q\n", group)
	if len(tools) > 0 {
		keys := make([]string, 0, len(tools))
		for k := range tools {
			keys = append(keys, k)
		}
		sort.Strings(keys)
		b.WriteString("\n[tools]\n")
		for _, k := range keys {
			fmt.Fprintf(&b, "%s = %t\n", k, tools[k])
		}
	}
	return b.String()
}

// ComputeModuleSource computes an OpenTofu-safe module source path from fromDir to targetDir.
// On the same Windows drive (or POSIX root), it produces a relative path ("./..." or "../...")
// because OpenTofu v1.13+ rejects Windows drive paths ("C:/...") as unknown URL schemes.
// Across different drives, it falls back to a file:///D:/... URL.
func ComputeModuleSource(fromDir, targetDir string) string {
	fromRoot, fromComps := splitNormalizedPath(fromDir)
	targetRoot, targetComps := splitNormalizedPath(targetDir)

	if fromRoot == targetRoot {
		caseInsensitive := strings.HasPrefix(fromRoot, "drive:") || strings.HasPrefix(fromRoot, "unc:")
		common := 0
		for common < len(fromComps) && common < len(targetComps) {
			eq := fromComps[common] == targetComps[common]
			if caseInsensitive {
				eq = strings.EqualFold(fromComps[common], targetComps[common])
			}
			if !eq {
				break
			}
			common++
		}
		rel := make([]string, 0, (len(fromComps)-common)+(len(targetComps)-common))
		for i := common; i < len(fromComps); i++ {
			rel = append(rel, "..")
		}
		rel = append(rel, targetComps[common:]...)
		if len(rel) == 0 {
			return "./"
		}
		joined := strings.Join(rel, "/")
		if strings.HasPrefix(joined, "./") || strings.HasPrefix(joined, "../") || joined == ".." {
			return joined
		}
		return "./" + joined
	}

	encoded := make([]string, len(targetComps))
	for i, seg := range targetComps {
		encoded[i] = encodeFileURLSegment(seg)
	}
	switch {
	case strings.HasPrefix(targetRoot, "drive:"):
		drive := strings.TrimPrefix(targetRoot, "drive:")
		if len(encoded) == 0 {
			return fmt.Sprintf("file:///%s:/", drive)
		}
		return fmt.Sprintf("file:///%s:/%s", drive, strings.Join(encoded, "/"))
	case strings.HasPrefix(targetRoot, "unc:"):
		hostShare := strings.TrimPrefix(targetRoot, "unc:")
		if len(encoded) == 0 {
			return "file://" + hostShare
		}
		return "file://" + hostShare + "/" + strings.Join(encoded, "/")
	case targetRoot == "posix":
		return "file:///" + strings.Join(encoded, "/")
	default:
		joined := path.Clean(strings.Join(targetComps, "/"))
		if joined == "." || joined == "" {
			return "./"
		}
		if strings.HasPrefix(joined, "./") || strings.HasPrefix(joined, "../") {
			return joined
		}
		return "./" + joined
	}
}

func splitNormalizedPath(raw string) (string, []string) {
	s := strings.ReplaceAll(raw, `\`, "/")
	var root, rest string
	switch {
	case len(s) >= 2 && isASCIIAlpha(s[0]) && s[1] == ':':
		drive := strings.ToUpper(s[:1])
		root = "drive:" + drive
		rest = strings.TrimLeft(s[2:], "/")
	case strings.HasPrefix(s, "//"):
		trimmed := strings.TrimPrefix(s, "//")
		parts := strings.SplitN(trimmed, "/", 3)
		if len(parts) >= 2 && parts[0] != "" && parts[1] != "" {
			root = "unc:" + strings.ToLower(parts[0]) + "/" + strings.ToLower(parts[1])
			if len(parts) == 3 {
				rest = parts[2]
			}
		} else {
			root = "posix"
			rest = strings.TrimLeft(trimmed, "/")
		}
	case strings.HasPrefix(s, "/"):
		root = "posix"
		rest = strings.TrimLeft(s, "/")
	default:
		root = "rel"
		rest = s
	}

	var comps []string
	for _, seg := range strings.Split(rest, "/") {
		switch seg {
		case "", ".":
		case "..":
			if len(comps) > 0 && comps[len(comps)-1] != ".." {
				comps = comps[:len(comps)-1]
			} else if root == "rel" {
				comps = append(comps, "..")
			}
		default:
			comps = append(comps, seg)
		}
	}
	return root, comps
}

func encodeFileURLSegment(seg string) string {
	var b strings.Builder
	for i := 0; i < len(seg); i++ {
		c := seg[i]
		keep := isASCIIAlpha(c) || (c >= '0' && c <= '9') ||
			c == '-' || c == '_' || c == '.' || c == '~' || c == '@' || c == '+'
		if keep {
			b.WriteByte(c)
		} else {
			fmt.Fprintf(&b, "%%%02X", c)
		}
	}
	return b.String()
}

func isASCIIAlpha(b byte) bool {
	return (b >= 'a' && b <= 'z') || (b >= 'A' && b <= 'Z')
}

func toForwardSlash(s string) string {
	return strings.ReplaceAll(s, `\`, "/")
}

// hclQuote escapes a string as a double-quoted HCL string literal.
func hclQuote(s string) string {
	quoted := strconv.Quote(s)
	// Escape HCL template sequences "${" and "%{" so literal values are never interpolated.
	quoted = strings.ReplaceAll(quoted, "${", "$${")
	quoted = strings.ReplaceAll(quoted, "%{", "%%{")
	return quoted
}
