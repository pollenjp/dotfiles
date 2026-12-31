package provider

import (
	"archive/zip"
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"time"

	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
)

const (
	releaseMetaFilename     = ".dotfiles-release-meta.json"
	releaseMetaPrefix       = ".dotfiles-release-meta-"
	symlinkPolicyReject     = "reject"
	symlinkPolicySkip       = "skip"
	maxTrackedDeployedFiles = 500
)

var (
	_ resource.Resource               = &ReleaseBinaryResource{}
	_ resource.ResourceWithConfigure  = &ReleaseBinaryResource{}
	_ resource.ResourceWithModifyPlan = &ReleaseBinaryResource{}
)

// ReleaseBinaryResource downloads a pinned release archive or binary with SHA-256 verification,
// extracts it safely, optionally deploys a shim, and removes everything cleanly on Delete.
type ReleaseBinaryResource struct {
	cfg *ProviderConfig
}

type releaseBinaryModel struct {
	ID                  types.String `tfsdk:"id"`
	Name                types.String `tfsdk:"name"`
	Version             types.String `tfsdk:"version"`
	URL                 types.String `tfsdk:"url"`
	SHA256              types.String `tfsdk:"sha256"`
	InstallDir          types.String `tfsdk:"install_dir"`
	SharedDir           types.Bool   `tfsdk:"shared_dir"`
	ArchiveFormat       types.String `tfsdk:"archive_format"`
	StripPrefix         types.String `tfsdk:"strip_prefix"`
	SymlinkPolicy       types.String `tfsdk:"symlink_policy"`
	ExpectedFiles       types.List   `tfsdk:"expected_files"`
	ShimDir             types.String `tfsdk:"shim_dir"`
	ShimName            types.String `tfsdk:"shim_name"`
	ShimTarget          types.String `tfsdk:"shim_target"`
	ForceDestroyAdopted types.Bool   `tfsdk:"force_destroy_adopted"`
	Origin              types.String `tfsdk:"origin"`
	InstalledSHA256     types.String `tfsdk:"installed_sha256"`
	DeployedFiles       types.List   `tfsdk:"deployed_files"`
}

type releaseMeta struct {
	Name    string `json:"name"`
	Version string `json:"version"`
	SHA256  string `json:"sha256"`
}

func NewReleaseBinaryResource() resource.Resource {
	return &ReleaseBinaryResource{}
}

func (r *ReleaseBinaryResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_release_binary"
}

func (r *ReleaseBinaryResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Downloads a SHA-256 pinned release binary or zip archive, extracts to install_dir, optionally creates a shim, and removes cleanly on destroy.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"name": schema.StringAttribute{
				Required:    true,
				Description: "Logical tool name.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"version": schema.StringAttribute{
				Required:    true,
				Description: "Pinned release version.",
			},
			"url": schema.StringAttribute{
				Required:    true,
				Description: "Download URL (https://, http://, or file:// for local testing).",
			},
			"sha256": schema.StringAttribute{
				Required:    true,
				Description: "Expected lowercase 64-char hex SHA-256 of the downloaded artifact.",
			},
			"install_dir": schema.StringAttribute{
				Required:    true,
				Description: "Target installation directory.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"shared_dir": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "When true, treat install_dir as a shared directory containing other tools: only deploy/track/remove expected_files and a per-tool metadata file (.dotfiles-release-meta-<name>.json) without touching sibling files or removing install_dir itself.",
			},
			"archive_format": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString("zip"),
				Description: "Artifact format: 'zip' or 'raw'.",
			},
			"strip_prefix": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString(""),
				Description: "Optional top-level directory prefix inside a zip archive to verify and strip during extraction. When non-empty, every zip entry must stay under '<strip_prefix>/'.",
			},
			"symlink_policy": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString(symlinkPolicyReject),
				Description: "How to handle symbolic link entries inside a zip archive: 'reject' (default, fail extraction) or 'skip' (validate entry path and omit symlinks without extracting them).",
			},
			"expected_files": schema.ListAttribute{
				Optional:    true,
				ElementType: types.StringType,
				Description: "Relative file paths expected inside install_dir after extraction.",
			},
			"shim_dir": schema.StringAttribute{
				Optional:    true,
				Description: "Optional directory to place a copy/shim of shim_target.",
			},
			"shim_name": schema.StringAttribute{
				Optional:    true,
				Description: "Filename for the shim inside shim_dir.",
			},
			"shim_target": schema.StringAttribute{
				Optional:    true,
				Description: "Relative path inside install_dir to expose via shim_dir/shim_name.",
			},
			"force_destroy_adopted": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "Allow deleting an install_dir with origin=adopted on destroy.",
			},
			"origin": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"installed_sha256": schema.StringAttribute{
				Computed:    true,
				Description: "SHA-256 recorded in install_dir metadata.",
			},
			"deployed_files": schema.ListAttribute{
				Computed:    true,
				ElementType: types.StringType,
				Description: "Sorted list of relative files deployed in install_dir.",
			},
		},
	}
}

func (r *ReleaseBinaryResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	if req.ProviderData == nil {
		return
	}
	cfg, ok := req.ProviderData.(*ProviderConfig)
	if !ok {
		resp.Diagnostics.AddError("Unexpected ProviderData", fmt.Sprintf("expected *ProviderConfig, got %T", req.ProviderData))
		return
	}
	r.cfg = cfg
}

func (r *ReleaseBinaryResource) ModifyPlan(ctx context.Context, req resource.ModifyPlanRequest, resp *resource.ModifyPlanResponse) {
	if req.Plan.Raw.IsNull() {
		if req.State.Raw.IsNull() {
			return
		}
		var state releaseBinaryModel
		resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
		if resp.Diagnostics.HasError() {
			return
		}
		force := r.cfg != nil && r.cfg.Force
		if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
			resp.Diagnostics.AddWarning(
				"origin=adopted の配置ディレクトリを保護します",
				fmt.Sprintf("%s は既存導入物 (origin=adopted) のため、Destroy では削除せず state から外します。", state.InstallDir.ValueString()),
			)
		}
		return
	}

	var plan releaseBinaryModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	archiveFormat := ""
	if !plan.ArchiveFormat.IsNull() && !plan.ArchiveFormat.IsUnknown() {
		archiveFormat = plan.ArchiveFormat.ValueString()
		if archiveFormat != "zip" && archiveFormat != "raw" {
			resp.Diagnostics.AddError("Invalid archive_format", "archive_format must be 'zip' or 'raw'")
		}
	}
	if !plan.StripPrefix.IsNull() && !plan.StripPrefix.IsUnknown() && plan.StripPrefix.ValueString() != "" {
		if _, err := normalizeStripPrefix(plan.StripPrefix.ValueString()); err != nil {
			resp.Diagnostics.AddError("Invalid strip_prefix", err.Error())
		}
		if archiveFormat != "" && archiveFormat != "zip" {
			resp.Diagnostics.AddError("Invalid strip_prefix", "strip_prefix is only supported when archive_format is 'zip'")
		}
	}
	if !plan.SymlinkPolicy.IsNull() && !plan.SymlinkPolicy.IsUnknown() {
		if _, err := normalizeSymlinkPolicy(plan.SymlinkPolicy.ValueString()); err != nil {
			resp.Diagnostics.AddError("Invalid symlink_policy", err.Error())
		}
	}
	if !plan.SharedDir.IsNull() && !plan.SharedDir.IsUnknown() && plan.SharedDir.ValueBool() {
		if plan.ExpectedFiles.IsNull() {
			resp.Diagnostics.AddError("Invalid shared_dir configuration", "expected_files must contain at least one relative file path when shared_dir is true")
			return
		}
		if !plan.ExpectedFiles.IsUnknown() {
			expected := listStrings(ctx, plan.ExpectedFiles)
			if len(expected) == 0 {
				resp.Diagnostics.AddError("Invalid shared_dir configuration", "expected_files must contain at least one relative file path when shared_dir is true")
				return
			}
			if _, err := canonicalExpectedFiles(expected); err != nil {
				resp.Diagnostics.AddError("Invalid expected_files entry", err.Error())
				return
			}
		}
	}
}

func (r *ReleaseBinaryResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan releaseBinaryModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}

	expected := listStrings(ctx, plan.ExpectedFiles)
	installDir := plan.InstallDir.ValueString()
	sharedDir := plan.SharedDir.ValueBool()
	toolName := plan.Name.ValueString()

	if sharedDir {
		if len(expected) == 0 {
			resp.Diagnostics.AddError("Invalid shared_dir configuration", "expected_files must contain at least one relative file path when shared_dir is true")
			return
		}
		if _, err := canonicalExpectedFiles(expected); err != nil {
			resp.Diagnostics.AddError("Invalid expected_files entry", err.Error())
			return
		}
	}

	// Check if an unmanaged (pre-existing) installation already satisfies expected_files.
	_, metaErr := readReleaseMeta(installDir, toolName, sharedDir)
	if metaErr != nil && len(expected) > 0 && allFilesExist(installDir, expected) {
		var deployed []string
		var err error
		if sharedDir {
			deployed, err = canonicalExpectedFiles(expected)
		} else {
			deployed, err = listDeployedFiles(installDir, expected)
		}
		if err != nil {
			resp.Diagnostics.AddError("Scan install_dir failed", err.Error())
			return
		}
		plan.ID = types.StringValue(toolName + ":" + installDir)
		plan.Origin = types.StringValue("adopted")
		plan.InstalledSHA256 = types.StringValue(strings.ToLower(plan.SHA256.ValueString()))
		deployedList, diags := types.ListValueFrom(ctx, types.StringType, deployed)
		resp.Diagnostics.Append(diags...)
		plan.DeployedFiles = deployedList
		resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
		return
	}

	deployed, err := r.deployArtifact(ctx, &plan, expected)
	if err != nil {
		resp.Diagnostics.AddError("Deploy release_binary failed", err.Error())
		return
	}

	plan.ID = types.StringValue(toolName + ":" + installDir)
	plan.Origin = types.StringValue("installed")
	plan.InstalledSHA256 = types.StringValue(strings.ToLower(plan.SHA256.ValueString()))
	deployedList, diags := types.ListValueFrom(ctx, types.StringType, deployed)
	resp.Diagnostics.Append(diags...)
	plan.DeployedFiles = deployedList
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *ReleaseBinaryResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state releaseBinaryModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	installDir := state.InstallDir.ValueString()
	sharedDir := state.SharedDir.ValueBool()
	toolName := state.Name.ValueString()

	info, err := os.Stat(installDir)
	if err != nil || !info.IsDir() {
		resp.State.RemoveResource(ctx)
		return
	}
	expected := listStrings(ctx, state.ExpectedFiles)
	if len(expected) > 0 && !allFilesExist(installDir, expected) {
		resp.State.RemoveResource(ctx)
		return
	}
	if meta, err := readReleaseMeta(installDir, toolName, sharedDir); err == nil {
		state.InstalledSHA256 = types.StringValue(meta.SHA256)
	}
	if shim := shimPath(&state); shim != "" {
		if _, err := os.Stat(shim); err != nil {
			resp.State.RemoveResource(ctx)
			return
		}
	}
	var deployed []string
	if sharedDir {
		deployed, err = canonicalExpectedFiles(expected)
	} else {
		deployed, err = listDeployedFiles(installDir, expected)
	}
	if err != nil {
		resp.Diagnostics.AddError("Scan install_dir failed", err.Error())
		return
	}
	deployedList, diags := types.ListValueFrom(ctx, types.StringType, deployed)
	resp.Diagnostics.Append(diags...)
	state.DeployedFiles = deployedList
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *ReleaseBinaryResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state releaseBinaryModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	expected := listStrings(ctx, plan.ExpectedFiles)
	sharedDir := plan.SharedDir.ValueBool()
	if sharedDir {
		if len(expected) == 0 {
			resp.Diagnostics.AddError("Invalid shared_dir configuration", "expected_files must contain at least one relative file path when shared_dir is true")
			return
		}
		if _, err := canonicalExpectedFiles(expected); err != nil {
			resp.Diagnostics.AddError("Invalid expected_files entry", err.Error())
			return
		}
	}

	deployed, err := r.deployArtifact(ctx, &plan, expected)
	if err != nil {
		resp.Diagnostics.AddError("Update release_binary failed", err.Error())
		return
	}

	// In shared_dir mode, prune any previously managed files that are no longer in expected_files
	// without touching sibling tools or install_dir itself.
	if sharedDir {
		newSet := make(map[string]struct{}, len(deployed))
		for _, f := range deployed {
			newSet[f] = struct{}{}
		}
		installDir := plan.InstallDir.ValueString()
		for _, prev := range listStrings(ctx, state.DeployedFiles) {
			if _, keep := newSet[prev]; keep {
				continue
			}
			if p, joinErr := safeJoin(installDir, prev); joinErr == nil {
				_ = os.Remove(p)
				pruneEmptyParentsUnder(filepath.Dir(p), installDir)
			}
		}
	}

	// If shim path changed, remove old shim.
	oldShim := shimPath(&state)
	newShim := shimPath(&plan)
	if oldShim != "" && oldShim != newShim {
		_ = os.Remove(oldShim)
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.InstalledSHA256 = types.StringValue(strings.ToLower(plan.SHA256.ValueString()))
	deployedList, diags := types.ListValueFrom(ctx, types.StringType, deployed)
	resp.Diagnostics.Append(diags...)
	plan.DeployedFiles = deployedList
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *ReleaseBinaryResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state releaseBinaryModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	force := r.cfg != nil && r.cfg.Force
	if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
		resp.Diagnostics.AddWarning(
			"origin=adopted の配置ディレクトリを保護しました",
			fmt.Sprintf("%s は既存導入物のため削除せず state から外しました。", state.InstallDir.ValueString()),
		)
		return
	}
	if shim := shimPath(&state); shim != "" {
		if err := os.Remove(shim); err != nil && !os.IsNotExist(err) {
			resp.Diagnostics.AddError("Remove shim failed", err.Error())
			return
		}
	}

	installDir := state.InstallDir.ValueString()
	if state.SharedDir.ValueBool() {
		managed := listStrings(ctx, state.DeployedFiles)
		if len(managed) == 0 {
			managed = listStrings(ctx, state.ExpectedFiles)
		}
		for _, rel := range managed {
			p, err := safeJoin(installDir, rel)
			if err != nil {
				resp.Diagnostics.AddError("Invalid managed file path", err.Error())
				return
			}
			if err := os.Remove(p); err != nil && !os.IsNotExist(err) {
				resp.Diagnostics.AddError("Remove managed file failed", fmt.Sprintf("remove %s: %v", p, err))
				return
			}
			pruneEmptyParentsUnder(filepath.Dir(p), installDir)
		}
		metaPath := filepath.Join(installDir, releaseMetaFilenameFor(state.Name.ValueString(), true))
		if err := os.Remove(metaPath); err != nil && !os.IsNotExist(err) {
			resp.Diagnostics.AddError("Remove release metadata failed", err.Error())
			return
		}
		return
	}

	if err := os.RemoveAll(installDir); err != nil {
		resp.Diagnostics.AddError("Remove install_dir failed", err.Error())
	}
}

func (r *ReleaseBinaryResource) deployArtifact(ctx context.Context, plan *releaseBinaryModel, expected []string) ([]string, error) {
	data, err := r.fetchURL(ctx, plan.URL.ValueString())
	if err != nil {
		return nil, err
	}
	wantHash := strings.ToLower(strings.TrimSpace(plan.SHA256.ValueString()))
	actualHash := backend.SHA256Hex(data)
	if actualHash != wantHash {
		return nil, fmt.Errorf("SHA-256 mismatch for %s: expected %s, got %s", plan.URL.ValueString(), wantHash, actualHash)
	}

	installDir := plan.InstallDir.ValueString()
	parent := filepath.Dir(installDir)
	if err := os.MkdirAll(parent, 0o755); err != nil {
		return nil, fmt.Errorf("mkdir parent %s: %w", parent, err)
	}

	stageDir, err := os.MkdirTemp(parent, ".windotfiles-stage-*")
	if err != nil {
		return nil, fmt.Errorf("create stage dir: %w", err)
	}
	defer func() { _ = os.RemoveAll(stageDir) }()

	stripPrefix := ""
	if !plan.StripPrefix.IsNull() && !plan.StripPrefix.IsUnknown() {
		stripPrefix = plan.StripPrefix.ValueString()
	}
	symlinkPolicy := symlinkPolicyReject
	if !plan.SymlinkPolicy.IsNull() && !plan.SymlinkPolicy.IsUnknown() {
		symlinkPolicy = plan.SymlinkPolicy.ValueString()
	}
	if _, err := normalizeSymlinkPolicy(symlinkPolicy); err != nil {
		return nil, err
	}

	switch plan.ArchiveFormat.ValueString() {
	case "zip":
		if err := extractZipBytes(data, stageDir, stripPrefix, symlinkPolicy); err != nil {
			return nil, err
		}
	case "raw":
		if stripPrefix != "" {
			return nil, errors.New("strip_prefix is only supported when archive_format is 'zip'")
		}
		targetName := plan.Name.ValueString()
		if len(expected) > 0 {
			targetName = expected[0]
		}
		outPath, err := safeJoin(stageDir, targetName)
		if err != nil {
			return nil, err
		}
		if err := os.MkdirAll(filepath.Dir(outPath), 0o755); err != nil {
			return nil, err
		}
		if err := os.WriteFile(outPath, data, 0o755); err != nil {
			return nil, err
		}
	default:
		return nil, fmt.Errorf("unsupported archive_format: %s", plan.ArchiveFormat.ValueString())
	}

	if len(expected) > 0 && !allFilesExist(stageDir, expected) {
		return nil, fmt.Errorf("extracted archive missing expected files: %v", expected)
	}

	meta := releaseMeta{
		Name:    plan.Name.ValueString(),
		Version: plan.Version.ValueString(),
		SHA256:  wantHash,
	}
	metaBytes, err := json.MarshalIndent(meta, "", "  ")
	if err != nil {
		return nil, err
	}
	metaPayload := append(metaBytes, '\n')
	sharedDir := plan.SharedDir.ValueBool()
	metaName := releaseMetaFilenameFor(plan.Name.ValueString(), sharedDir)

	var deployed []string
	if sharedDir {
		deployed, err = deploySharedFiles(stageDir, installDir, expected, metaName, metaPayload)
		if err != nil {
			return nil, err
		}
	} else {
		if err := os.WriteFile(filepath.Join(stageDir, metaName), metaPayload, 0o644); err != nil {
			return nil, err
		}

		// Swap stageDir into installDir safely.
		backupDir := ""
		if _, statErr := os.Stat(installDir); statErr == nil {
			backupDir = installDir + ".old"
			_ = os.RemoveAll(backupDir)
			if err := os.Rename(installDir, backupDir); err != nil {
				return nil, fmt.Errorf("move old install_dir aside: %w", err)
			}
		}
		if err := os.Rename(stageDir, installDir); err != nil {
			if backupDir != "" {
				_ = os.Rename(backupDir, installDir)
			}
			return nil, fmt.Errorf("move stage into install_dir: %w", err)
		}
		if backupDir != "" {
			_ = os.RemoveAll(backupDir)
		}
		deployed, err = listDeployedFiles(installDir, expected)
		if err != nil {
			return nil, err
		}
	}

	if shim := shimPath(plan); shim != "" {
		targetRel := plan.ShimTarget.ValueString()
		if targetRel == "" && len(expected) > 0 {
			targetRel = expected[0]
		}
		srcPath, err := safeJoin(installDir, targetRel)
		if err != nil {
			return nil, fmt.Errorf("invalid shim_target: %w", err)
		}
		srcBytes, err := os.ReadFile(srcPath)
		if err != nil {
			return nil, fmt.Errorf("read shim target %s: %w", srcPath, err)
		}
		if err := os.MkdirAll(filepath.Dir(shim), 0o755); err != nil {
			return nil, err
		}
		if err := os.WriteFile(shim, srcBytes, 0o755); err != nil {
			return nil, fmt.Errorf("write shim %s: %w", shim, err)
		}
	}

	return deployed, nil
}

func (r *ReleaseBinaryResource) fetchURL(ctx context.Context, rawURL string) ([]byte, error) {
	return fetchURLBytes(ctx, r.cfg.Backend.HTTPClient, rawURL)
}

func fetchURLBytes(ctx context.Context, client *http.Client, rawURL string) ([]byte, error) {
	u, err := url.Parse(rawURL)
	if err != nil {
		return nil, fmt.Errorf("parse url %s: %w", rawURL, err)
	}
	if u.Scheme == "file" {
		localPath := u.Path
		if len(localPath) >= 3 && localPath[0] == '/' && localPath[2] == ':' {
			localPath = localPath[1:]
		}
		localPath = filepath.FromSlash(localPath)
		return os.ReadFile(localPath)
	}
	if u.Scheme != "https" && u.Scheme != "http" {
		return nil, fmt.Errorf("unsupported url scheme: %s", u.Scheme)
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, rawURL, nil)
	if err != nil {
		return nil, err
	}
	if client == nil {
		client = http.DefaultClient
	}
	resp, err := client.Do(req)
	if err != nil {
		return nil, err
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("HTTP %d fetching %s", resp.StatusCode, rawURL)
	}
	return io.ReadAll(resp.Body)
}

func normalizeStripPrefix(raw string) (string, error) {
	if raw == "" {
		return "", nil
	}
	if strings.ContainsRune(raw, '\x00') || strings.Contains(raw, ":") || strings.HasPrefix(raw, "/") || strings.HasPrefix(raw, `\`) {
		return "", fmt.Errorf("invalid strip_prefix %q: absolute path or drive prefix not allowed", raw)
	}
	norm := strings.ReplaceAll(raw, `\`, "/")
	trimmed := strings.TrimSuffix(norm, "/")
	if trimmed == "" {
		return "", fmt.Errorf("invalid strip_prefix %q: prefix must not be empty", raw)
	}
	for _, seg := range strings.Split(trimmed, "/") {
		if seg == "" || seg == "." || seg == ".." {
			return "", fmt.Errorf("invalid strip_prefix %q: must not contain empty, '.', or '..' segments", raw)
		}
	}
	return trimmed, nil
}

func normalizeSymlinkPolicy(raw string) (string, error) {
	if raw == "" {
		return symlinkPolicyReject, nil
	}
	switch raw {
	case symlinkPolicyReject, symlinkPolicySkip:
		return raw, nil
	default:
		return "", fmt.Errorf("invalid symlink_policy %q: must be %q or %q", raw, symlinkPolicyReject, symlinkPolicySkip)
	}
}

func isZipSymlink(f *zip.File) bool {
	if f.Mode()&os.ModeSymlink != 0 {
		return true
	}
	return ((f.ExternalAttrs >> 16) & 0xF000) == 0xA000
}

type zipExtractItem struct {
	file    *zip.File
	outPath string
}

func validateZipEntry(f *zip.File, destDir, normPrefix, symlinkPolicy string) (string, bool, error) {
	name := f.Name
	if name == "" || strings.ContainsRune(name, '\x00') || strings.Contains(name, ":") || strings.HasPrefix(name, "/") || strings.HasPrefix(name, `\`) {
		return "", false, fmt.Errorf("unsafe zip entry %q: path traversal or absolute path not allowed", name)
	}
	isSym := isZipSymlink(f)
	norm := strings.ReplaceAll(name, `\`, "/")
	hasTrailingSlash := strings.HasSuffix(norm, "/")
	isDir := !isSym && (f.FileInfo().IsDir() || hasTrailingSlash)

	var rel string
	if normPrefix != "" {
		trimmed := strings.TrimSuffix(norm, "/")
		if trimmed == "" {
			return "", false, fmt.Errorf("unsafe zip entry %q: empty path", name)
		}
		segs := strings.Split(trimmed, "/")
		for _, seg := range segs {
			if seg == "" || seg == "." || seg == ".." {
				return "", false, fmt.Errorf("unsafe zip entry %q: invalid path segment %q", name, seg)
			}
		}
		prefixSegs := strings.Split(normPrefix, "/")
		if len(segs) < len(prefixSegs) {
			return "", false, fmt.Errorf("zip entry %q is outside strip_prefix %q", name, normPrefix)
		}
		for i, ps := range prefixSegs {
			if segs[i] != ps {
				return "", false, fmt.Errorf("zip entry %q is outside strip_prefix %q", name, normPrefix)
			}
		}
		if len(segs) == len(prefixSegs) {
			if isSym {
				if symlinkPolicy == symlinkPolicyReject {
					return "", false, fmt.Errorf("zip entry %q is a symbolic link (rejected by symlink_policy=%q)", name, symlinkPolicy)
				}
				return "", true, nil
			}
			if isDir {
				return "", true, nil
			}
			return "", false, fmt.Errorf("zip entry %q matches strip_prefix %q as a file instead of a directory", name, normPrefix)
		}
		rel = strings.Join(segs[len(prefixSegs):], "/")
	} else {
		clean := filepath.Clean(filepath.FromSlash(norm))
		if clean == ".." || strings.HasPrefix(clean, ".."+string(filepath.Separator)) {
			return "", false, fmt.Errorf("unsafe zip entry %q: path escapes destination directory", name)
		}
		if isDir {
			if clean != "." {
				if _, err := safeJoin(destDir, filepath.ToSlash(clean)); err != nil {
					return "", false, fmt.Errorf("unsafe zip entry %q: %w", name, err)
				}
			}
			return "", true, nil
		}
		rel = norm
	}

	outPath, err := safeJoin(destDir, rel)
	if err != nil {
		return "", false, fmt.Errorf("unsafe zip entry %q: %w", name, err)
	}
	if isSym {
		if symlinkPolicy == symlinkPolicyReject {
			return "", false, fmt.Errorf("zip entry %q is a symbolic link (rejected by symlink_policy=%q)", name, symlinkPolicy)
		}
		return "", true, nil
	}
	if isDir {
		return "", true, nil
	}
	return outPath, false, nil
}

func extractZipBytes(data []byte, destDir, stripPrefix, symlinkPolicy string) error {
	normPrefix, err := normalizeStripPrefix(stripPrefix)
	if err != nil {
		return err
	}
	policy, err := normalizeSymlinkPolicy(symlinkPolicy)
	if err != nil {
		return err
	}

	zr, err := zip.NewReader(bytes.NewReader(data), int64(len(data)))
	if err != nil {
		return fmt.Errorf("open zip: %w", err)
	}
	if len(zr.File) == 0 {
		return errors.New("zip archive is empty")
	}

	items := make([]zipExtractItem, 0, len(zr.File))
	for _, f := range zr.File {
		outPath, skip, err := validateZipEntry(f, destDir, normPrefix, policy)
		if err != nil {
			return err
		}
		if skip {
			continue
		}
		items = append(items, zipExtractItem{file: f, outPath: outPath})
	}

	createdDirs := make(map[string]struct{})
	for _, item := range items {
		dir := filepath.Dir(item.outPath)
		if _, ok := createdDirs[dir]; !ok {
			if err := os.MkdirAll(dir, 0o755); err != nil {
				return err
			}
			createdDirs[dir] = struct{}{}
		}
		if err := extractSingleZipFile(item.file, item.outPath); err != nil {
			return err
		}
	}
	return nil
}

func extractSingleZipFile(f *zip.File, outPath string) error {
	rc, err := f.Open()
	if err != nil {
		return err
	}
	defer func() { _ = rc.Close() }()

	out, err := os.OpenFile(outPath, os.O_CREATE|os.O_WRONLY|os.O_TRUNC, 0o755)
	if err != nil {
		return err
	}
	if _, err := io.Copy(out, rc); err != nil {
		_ = out.Close()
		return err
	}
	return out.Close()
}

func safeJoin(root, rel string) (string, error) {
	if rel == "" || strings.Contains(rel, ":") || strings.HasPrefix(rel, "/") || strings.HasPrefix(rel, `\`) {
		return "", errors.New("path traversal or absolute path not allowed")
	}
	cleanRel := filepath.Clean(filepath.FromSlash(rel))
	if cleanRel == ".." || strings.HasPrefix(cleanRel, ".."+string(filepath.Separator)) {
		return "", errors.New("path escapes destination directory")
	}
	full := filepath.Join(root, cleanRel)
	absRoot, err := filepath.Abs(root)
	if err != nil {
		return "", err
	}
	absFull, err := filepath.Abs(full)
	if err != nil {
		return "", err
	}
	if absFull != absRoot && !strings.HasPrefix(absFull, absRoot+string(filepath.Separator)) {
		return "", errors.New("resolved path escapes destination directory")
	}
	return full, nil
}

func sanitizeMetaName(name string) string {
	trimmed := strings.TrimSpace(name)
	var b strings.Builder
	for _, r := range trimmed {
		if (r >= 'a' && r <= 'z') || (r >= 'A' && r <= 'Z') || (r >= '0' && r <= '9') || r == '-' || r == '_' || r == '.' {
			b.WriteRune(r)
		} else {
			b.WriteByte('_')
		}
	}
	out := strings.Trim(b.String(), ".")
	if out == "" {
		return "tool"
	}
	return out
}

func releaseMetaFilenameFor(name string, sharedDir bool) string {
	if !sharedDir {
		return releaseMetaFilename
	}
	return releaseMetaPrefix + sanitizeMetaName(name) + ".json"
}

func isReleaseMetaFile(rel string) bool {
	base := filepath.Base(filepath.FromSlash(rel))
	if base == releaseMetaFilename {
		return true
	}
	return strings.HasPrefix(base, releaseMetaPrefix) && strings.HasSuffix(base, ".json")
}

func canonicalExpectedFiles(expected []string) ([]string, error) {
	seen := make(map[string]struct{}, len(expected))
	files := make([]string, 0, len(expected))
	for _, rel := range expected {
		if rel == "" || strings.Contains(rel, ":") || strings.HasPrefix(rel, "/") || strings.HasPrefix(rel, `\`) {
			return nil, fmt.Errorf("unsafe expected_files entry %q: path traversal or absolute path not allowed", rel)
		}
		cleanRel := filepath.Clean(filepath.FromSlash(rel))
		if cleanRel == "." || cleanRel == ".." || strings.HasPrefix(cleanRel, ".."+string(filepath.Separator)) {
			return nil, fmt.Errorf("unsafe expected_files entry %q: path escapes install_dir", rel)
		}
		slash := filepath.ToSlash(cleanRel)
		if _, dup := seen[slash]; dup {
			continue
		}
		seen[slash] = struct{}{}
		files = append(files, slash)
	}
	sort.Strings(files)
	return files, nil
}

func deploySharedFiles(stageDir, installDir string, expected []string, metaName string, metaPayload []byte) ([]string, error) {
	canonical, err := canonicalExpectedFiles(expected)
	if err != nil {
		return nil, err
	}
	if err := os.MkdirAll(installDir, 0o755); err != nil {
		return nil, fmt.Errorf("mkdir install_dir %s: %w", installDir, err)
	}
	for _, rel := range canonical {
		srcPath, err := safeJoin(stageDir, rel)
		if err != nil {
			return nil, err
		}
		dstPath, err := safeJoin(installDir, rel)
		if err != nil {
			return nil, err
		}
		content, err := os.ReadFile(srcPath)
		if err != nil {
			return nil, fmt.Errorf("read staged file %s: %w", srcPath, err)
		}
		if err := writeFileReplaceSafe(dstPath, content, 0o755); err != nil {
			return nil, fmt.Errorf("deploy shared file %s: %w", dstPath, err)
		}
	}
	metaPath := filepath.Join(installDir, metaName)
	if err := writeFileReplaceSafe(metaPath, metaPayload, 0o644); err != nil {
		return nil, fmt.Errorf("write release metadata %s: %w", metaPath, err)
	}
	return canonical, nil
}

// writeFileReplaceSafe writes content via a sibling temp file and renames it into dstPath.
// On Windows, if dstPath is locked by a running process, moving dstPath aside to a sibling
// backup name before renaming allows updating executables safely in place.
func writeFileReplaceSafe(dstPath string, content []byte, perm os.FileMode) error {
	dir := filepath.Dir(dstPath)
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	sweepOldReplacedFiles(dstPath)

	tmpFile, err := os.CreateTemp(dir, ".windotfiles-tmp-*")
	if err != nil {
		return err
	}
	tmpPath := tmpFile.Name()
	cleanupTmp := true
	defer func() {
		if cleanupTmp {
			_ = os.Remove(tmpPath)
		}
	}()

	if _, err := tmpFile.Write(content); err != nil {
		_ = tmpFile.Close()
		return err
	}
	if err := tmpFile.Close(); err != nil {
		return err
	}
	_ = os.Chmod(tmpPath, perm)

	if err := os.Rename(tmpPath, dstPath); err == nil {
		cleanupTmp = false
		return nil
	} else if _, statErr := os.Stat(dstPath); os.IsNotExist(statErr) {
		return err
	}

	// Destination already exists (and direct overwrite rename failed, e.g. Windows running exe).
	oldPath := fmt.Sprintf("%s.windotfiles-old-%d", dstPath, time.Now().UnixNano())
	for i := 1; i < 100; i++ {
		if _, statErr := os.Stat(oldPath); os.IsNotExist(statErr) {
			break
		}
		oldPath = fmt.Sprintf("%s.windotfiles-old-%d-%d", dstPath, time.Now().UnixNano(), i)
	}
	if err := os.Rename(dstPath, oldPath); err != nil {
		return err
	}
	if err := os.Rename(tmpPath, dstPath); err != nil {
		_ = os.Rename(oldPath, dstPath)
		return err
	}
	cleanupTmp = false
	_ = os.Remove(oldPath)
	return nil
}

func sweepOldReplacedFiles(dstPath string) {
	dir := filepath.Dir(dstPath)
	prefix := filepath.Base(dstPath) + ".windotfiles-old-"
	entries, err := os.ReadDir(dir)
	if err != nil {
		return
	}
	for _, e := range entries {
		if strings.HasPrefix(e.Name(), prefix) {
			_ = os.Remove(filepath.Join(dir, e.Name()))
		}
	}
}

func pruneEmptyParentsUnder(dir, stopAt string) {
	absStop, err := filepath.Abs(stopAt)
	if err != nil {
		return
	}
	cur, err := filepath.Abs(dir)
	if err != nil {
		return
	}
	for cur != absStop && strings.HasPrefix(cur, absStop+string(filepath.Separator)) {
		if err := os.Remove(cur); err != nil {
			break
		}
		next := filepath.Dir(cur)
		if next == cur {
			break
		}
		cur = next
	}
}

func readReleaseMeta(installDir, name string, sharedDir bool) (releaseMeta, error) {
	var m releaseMeta
	b, err := os.ReadFile(filepath.Join(installDir, releaseMetaFilenameFor(name, sharedDir)))
	if err != nil {
		return m, err
	}
	err = json.Unmarshal(b, &m)
	return m, err
}

func allFilesExist(root string, rels []string) bool {
	for _, rel := range rels {
		p, err := safeJoin(root, rel)
		if err != nil {
			return false
		}
		info, err := os.Stat(p)
		if err != nil || info.IsDir() {
			return false
		}
	}
	return true
}

func listDeployedFiles(root string, expected []string) ([]string, error) {
	var files []string
	truncated := false
	err := filepath.WalkDir(root, func(p string, d os.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if d.IsDir() {
			return nil
		}
		rel, err := filepath.Rel(root, p)
		if err != nil {
			return err
		}
		if isReleaseMetaFile(rel) {
			return nil
		}
		files = append(files, filepath.ToSlash(rel))
		if len(expected) > 0 && len(files) > maxTrackedDeployedFiles {
			truncated = true
			return fs.SkipAll
		}
		return nil
	})
	if err != nil {
		return nil, err
	}
	if truncated {
		return canonicalExpectedFiles(expected)
	}
	sort.Strings(files)
	return files, nil
}

func listStrings(ctx context.Context, list types.List) []string {
	if list.IsNull() || list.IsUnknown() {
		return nil
	}
	var out []string
	_ = list.ElementsAs(ctx, &out, false)
	return out
}

func shimPath(m *releaseBinaryModel) string {
	if m.ShimDir.IsNull() || m.ShimDir.IsUnknown() || m.ShimDir.ValueString() == "" {
		return ""
	}
	if m.ShimName.IsNull() || m.ShimName.IsUnknown() || m.ShimName.ValueString() == "" {
		return ""
	}
	return filepath.Join(m.ShimDir.ValueString(), m.ShimName.ValueString())
}
