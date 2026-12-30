package provider

import (
	"context"
	"os"
	"strings"
	"sync"

	"github.com/hashicorp/terraform-plugin-framework/datasource"
	"github.com/hashicorp/terraform-plugin-framework/provider"
	"github.com/hashicorp/terraform-plugin-framework/provider/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
)

var _ provider.Provider = &WindotfilesProvider{}

// ProviderConfig is shared with all resources via Configure.
type ProviderConfig struct {
	Force   bool
	Backend *backend.Backend

	// pathMu serializes read-modify-write mutations on HKCU\Environment\Path
	// across concurrent windotfiles_user_path Create/Update/Delete calls.
	// Lock ordering: ProviderConfig.pathMu -> Backend.Path (leaf store).
	// PathStore implementations live in internal/backend and never acquire pathMu.
	pathMu sync.Mutex
}

// WindotfilesProvider implements the OpenTofu/Terraform provider for Windows dotfiles.
type WindotfilesProvider struct {
	version string
	backend *backend.Backend
}

type providerModel struct {
	Force types.Bool `tfsdk:"force"`
}

// New returns a provider factory using the real platform backend.
func New(version string) func() provider.Provider {
	return NewWithBackend(version, nil)
}

// NewWithBackend returns a provider factory with a custom Backend (for unit/acceptance tests).
func NewWithBackend(version string, b *backend.Backend) func() provider.Provider {
	return func() provider.Provider {
		return &WindotfilesProvider{
			version: version,
			backend: b,
		}
	}
}

func (p *WindotfilesProvider) Metadata(_ context.Context, _ provider.MetadataRequest, resp *provider.MetadataResponse) {
	resp.TypeName = "windotfiles"
	resp.Version = p.version
}

func (p *WindotfilesProvider) Schema(_ context.Context, _ provider.SchemaRequest, resp *provider.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Declarative Windows dotfiles provider with origin ownership protection and 3-way conflict guards.",
		Attributes: map[string]schema.Attribute{
			"force": schema.BoolAttribute{
				Optional:    true,
				Description: "When true (or when DOTFILES_FORCE=1), allow overwriting or destroying drifted targets after taking a backup.",
			},
		},
	}
}

func (p *WindotfilesProvider) Configure(ctx context.Context, req provider.ConfigureRequest, resp *provider.ConfigureResponse) {
	var data providerModel
	resp.Diagnostics.Append(req.Config.Get(ctx, &data)...)
	if resp.Diagnostics.HasError() {
		return
	}

	force := envForceEnabled()
	if !data.Force.IsNull() && !data.Force.IsUnknown() {
		force = force || data.Force.ValueBool()
	}

	b := p.backend
	if b == nil {
		b = backend.NewDefault()
	}

	cfg := &ProviderConfig{
		Force:   force,
		Backend: b,
	}
	resp.DataSourceData = cfg
	resp.ResourceData = cfg
}

func (p *WindotfilesProvider) Resources(_ context.Context) []func() resource.Resource {
	return []func() resource.Resource{
		NewReleaseBinaryResource,
		NewManagedFileResource,
		NewEnvVarResource,
		NewUserPathResource,
		NewWingetPackageResource,
		NewRegistryValueResource,
		NewMsiPackageResource,
		NewScheduledTaskResource,
		NewSkillDeployResource,
		NewJsonMergeResource,
		NewVSCodeExtensionsResource,
	}
}

func (p *WindotfilesProvider) DataSources(_ context.Context) []func() datasource.DataSource {
	return nil
}

func envForceEnabled() bool {
	// dotfiles-ref.LINT.IfChange(windotfiles-force-env)
	v := strings.TrimSpace(strings.ToLower(os.Getenv("DOTFILES_FORCE")))
	// dotfiles-ref.LINT.ThenChange(win/runner/src/steps/tofu.rs:windotfiles-force-env)
	return v == "1" || v == "true" || v == "yes"
}
