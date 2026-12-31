package tfgen

import (
	"strings"
	"testing"
)

func TestComputeModuleSource(t *testing.T) {
	tests := []struct {
		name   string
		from   string
		target string
		want   string
	}{
		{
			name:   "same windows drive relative",
			from:   `D:\a\_temp\e2e-T1\tofu`,
			target: `D:\a\dotfiles\dotfiles\win\tofu\modules\base`,
			want:   `../../../dotfiles/dotfiles/win/tofu/modules/base`,
		},
		{
			name:   "same windows drive case insensitive",
			from:   `c:\Users\alice\.config\dotfiles\tofu`,
			target: `C:\Users\Alice\ghq\github.com\pollenjp\dotfiles\win\tofu\modules\base`,
			want:   `../../../ghq/github.com/pollenjp/dotfiles/win/tofu/modules/base`,
		},
		{
			name:   "different windows drives fallback to file url",
			from:   `C:\Users\alice\tofu`,
			target: `D:\my repos\dotfiles\win\tofu\modules\base`,
			want:   `file:///D:/my%20repos/dotfiles/win/tofu/modules/base`,
		},
		{
			name:   "posix relative",
			from:   `/tmp/e2e/tofu`,
			target: `/tmp/dotfiles/win/tofu/modules/base`,
			want:   `../../dotfiles/win/tofu/modules/base`,
		},
	}

	for _, tc := range tests {
		t.Run(tc.name, func(t *testing.T) {
			got := ComputeModuleSource(tc.from, tc.target)
			if got != tc.want {
				t.Fatalf("ComputeModuleSource(%q, %q) = %q, want %q", tc.from, tc.target, got, tc.want)
			}
		})
	}
}

func TestRenderMainTFAndHostTOML(t *testing.T) {
	assignee := "example-user"
	port := 18777
	notionProf := "personal"
	hcLogon := true
	tf := RenderMainTF(MainTFSpec{
		ProviderVersion: "0.1.0",
		ModuleSource:    "../../win/tofu/modules/base",
		RepoRoot:        `D:\a\dotfiles\dotfiles`,
		Group:           "minimum",
		UserProfile:     `D:\a\_temp\t2\home`,
		LocalAppData:    `D:\a\_temp\t2\home\AppData\Local`,
		PilotSteps:      []string{"orca-settings", "cc-pages", "notion", "hc-core-at-logon", "mupdf", "gcloud"},
		Tools: map[string]bool{
			"windowsOrca":    true,
			"windowsCcPages": true,
		},
		PrAssignee: &assignee,
		ClaudeTokens: map[string]ClaudeTokenDecl{
			"main": {Label: "main", Item: "op://ExampleVault/ExampleItem/token"},
		},
		GithubTokens: map[string]GithubTokenDecl{
			"github.com": {Account: "example-user", Label: "example"},
		},
		CcPagesPort:       &port,
		NotionProfile:     &notionProf,
		NotionRoutes:      map[string]string{"example-org/*": "work"},
		NotionOverrideHCL: `{ work = { devTracker = { linkFromRepo = true } } }`,
		HcCoreAtLogon:     &hcLogon,
		MupdfURL:          "file:///D:/a/mupdf.zip",
		GcloudURL:         "file:///D:/a/gcloud.zip",
		ExtraHCL:          `removed { from = windotfiles_json_merge.demo lifecycle { destroy = false } }`,
	})

	for _, needle := range []string{
		`version = "0.1.0"`,
		`source         = "../../win/tofu/modules/base"`,
		`repo_root      = "D:/a/dotfiles/dotfiles"`,
		`user_profile   = "D:\\a\\_temp\\t2\\home"`,
		`"orca-settings",`,
		`windowsCcPages = true`,
		`pr_assignee = "example-user"`,
		`cc_pages_port = 18777`,
		`notion_profile = "personal"`,
		`"example-org/*" = "work"`,
		`notion_override = { work = { devTracker = { linkFromRepo = true } } }`,
		`hc_core_at_logon = true`,
		`mupdf_url = "file:///D:/a/mupdf.zip"`,
		`gcloud_url = "file:///D:/a/gcloud.zip"`,
		`removed { from = windotfiles_json_merge.demo`,
	} {
		if !strings.Contains(tf, needle) {
			t.Errorf("rendered main.tf missing %q:\n%s", needle, tf)
		}
	}

	toml := RenderHostTOML("minimum", map[string]bool{"windowsOrca": true})
	if !strings.Contains(toml, "group = \"minimum\"") || !strings.Contains(toml, "windowsOrca = true") {
		t.Fatalf("unexpected host.toml:\n%s", toml)
	}
}
