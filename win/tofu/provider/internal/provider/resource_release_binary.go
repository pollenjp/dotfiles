package provider

import (
	"archive/zip"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"sort"
	"strings"

	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
)

const releaseMetaFilename = ".dotfiles-release-meta.json"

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
	ArchiveFormat       types.String `tfsdk:"archive_format"`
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
			"archive_format": schema.StringAttribute{
				Optional:    true,
				Computed:    true,
				Default:     stringdefault.StaticString("zip"),
				Description: "Artifact format: 'zip' or 'raw'.",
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
	if !plan.ArchiveFormat.IsNull() && !plan.ArchiveFormat.IsUnknown() {
		f := plan.ArchiveFormat.ValueString()
		if f != "zip" && f != "raw" {
			resp.Diagnostics.AddError("Invalid archive_format", "archive_format must be 'zip' or 'raw'")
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

	// Check if an unmanaged (pre-existing) installation already satisfies expected_files.
	_, metaErr := readReleaseMeta(installDir)
	if metaErr != nil && len(expected) > 0 && allFilesExist(installDir, expected) {
		deployed, err := listDeployedFiles(installDir)
		if err != nil {
			resp.Diagnostics.AddError("Scan install_dir failed", err.Error())
			return
		}
		plan.ID = types.StringValue(plan.Name.ValueString() + ":" + installDir)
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

	plan.ID = types.StringValue(plan.Name.ValueString() + ":" + installDir)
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
	if meta, err := readReleaseMeta(installDir); err == nil {
		state.InstalledSHA256 = types.StringValue(meta.SHA256)
	}
	if shim := shimPath(&state); shim != "" {
		if _, err := os.Stat(shim); err != nil {
			resp.State.RemoveResource(ctx)
			return
		}
	}
	deployed, err := listDeployedFiles(installDir)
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
	deployed, err := r.deployArtifact(ctx, &plan, expected)
	if err != nil {
		resp.Diagnostics.AddError("Update release_binary failed", err.Error())
		return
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
	if err := os.RemoveAll(state.InstallDir.ValueString()); err != nil {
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

	switch plan.ArchiveFormat.ValueString() {
	case "zip":
		if err := extractZipBytes(data, stageDir); err != nil {
			return nil, err
		}
	case "raw":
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
	if err := os.WriteFile(filepath.Join(stageDir, releaseMetaFilename), append(metaBytes, '\n'), 0o644); err != nil {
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

	return listDeployedFiles(installDir)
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

func extractZipBytes(data []byte, destDir string) error {
	zr, err := zip.NewReader(strings.NewReader(string(data)), int64(len(data)))
	if err != nil {
		return fmt.Errorf("open zip: %w", err)
	}
	for _, f := range zr.File {
		if f.FileInfo().IsDir() {
			continue
		}
		outPath, err := safeJoin(destDir, f.Name)
		if err != nil {
			return fmt.Errorf("unsafe zip entry %q: %w", f.Name, err)
		}
		if err := os.MkdirAll(filepath.Dir(outPath), 0o755); err != nil {
			return err
		}
		rc, err := f.Open()
		if err != nil {
			return err
		}
		content, readErr := io.ReadAll(rc)
		_ = rc.Close()
		if readErr != nil {
			return readErr
		}
		if err := os.WriteFile(outPath, content, 0o755); err != nil {
			return err
		}
	}
	return nil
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

func readReleaseMeta(installDir string) (releaseMeta, error) {
	var m releaseMeta
	b, err := os.ReadFile(filepath.Join(installDir, releaseMetaFilename))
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

func listDeployedFiles(root string) ([]string, error) {
	var files []string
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
		if rel == releaseMetaFilename {
			return nil
		}
		files = append(files, filepath.ToSlash(rel))
		return nil
	})
	sort.Strings(files)
	return files, err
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
