package provider

import (
	"context"
	"fmt"
	"io/fs"
	"os"
	"path"
	"path/filepath"
	"sort"
	"strings"

	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
)

var (
	_ resource.Resource               = &SkillDeployResource{}
	_ resource.ResourceWithConfigure  = &SkillDeployResource{}
	_ resource.ResourceWithModifyPlan = &SkillDeployResource{}
)

// SkillDeployResource recursively deploys a directory of skill/config files tracked by a
// per-file SHA-256 manifest, guarding against 3-way conflicts, symlink escapes, and untracked file loss.
type SkillDeployResource struct {
	cfg *ProviderConfig
}

type skillDeployModel struct {
	ID                  types.String `tfsdk:"id"`
	SourceDir           types.String `tfsdk:"source_dir"`
	DestDir             types.String `tfsdk:"dest_dir"`
	ExcludePatterns     types.List   `tfsdk:"exclude_patterns"`
	BackupOnForce       types.Bool   `tfsdk:"backup_on_force"`
	RemoveEmptyDirs     types.Bool   `tfsdk:"remove_empty_dirs"`
	ForceDestroyAdopted types.Bool   `tfsdk:"force_destroy_adopted"`
	Origin              types.String `tfsdk:"origin"`
	ManagedFiles        types.Map    `tfsdk:"managed_files"`
	CurrentFiles        types.Map    `tfsdk:"current_files"`
}

type sourceFileEntry struct {
	RelPath string
	SHA256  string
	Bytes   []byte
}

type fileConflict struct {
	RelPath      string
	DestPath     string
	BaseHash     string
	ActualHash   string
	DesiredHash  string
	ActualBytes  []byte
	DesiredBytes []byte
}

func NewSkillDeployResource() resource.Resource {
	return &SkillDeployResource{}
}

func (r *SkillDeployResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_skill_deploy"
}

func (r *SkillDeployResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		Description: "Manifest-based directory deployment for skills/config trees with 3-way conflict protection, symlink escape rejection, and untracked file preservation.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true,
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"source_dir": schema.StringAttribute{
				Required:    true,
				Description: "Source directory to mirror into dest_dir.",
			},
			"dest_dir": schema.StringAttribute{
				Required:    true,
				Description: "Destination directory.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.RequiresReplace(),
				},
			},
			"exclude_patterns": schema.ListAttribute{
				Optional:    true,
				ElementType: types.StringType,
				Description: "Optional glob patterns excluded during source_dir traversal.",
			},
			"backup_on_force": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(true),
				Description: "Take .dotfiles-bak-<timestamp> backups of conflicted files before overwriting or removing under --force.",
			},
			"remove_empty_dirs": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(true),
				Description: "Remove empty subdirectories (and dest_dir if empty) after deleting managed files.",
			},
			"force_destroy_adopted": schema.BoolAttribute{
				Optional:    true,
				Computed:    true,
				Default:     booldefault.StaticBool(false),
				Description: "Allow removing files with origin=adopted on destroy.",
			},
			"origin": schema.StringAttribute{
				Computed:    true,
				Description: "Ownership origin: 'installed' or 'adopted'.",
				PlanModifiers: []planmodifier.String{
					stringplanmodifier.UseStateForUnknown(),
				},
			},
			"managed_files": schema.MapAttribute{
				Computed:    true,
				ElementType: types.StringType,
				Description: "Manifest mapping POSIX relative file paths to last applied SHA-256 digests (3-way Base).",
			},
			"current_files": schema.MapAttribute{
				Computed:    true,
				ElementType: types.StringType,
				Description: "Observed SHA-256 digests of managed files on disk (3-way Actual).",
			},
		},
	}
}

func (r *SkillDeployResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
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

func matchesExclude(relSlash string, patterns []string) (bool, error) {
	segments := strings.Split(relSlash, "/")
	baseName := segments[len(segments)-1]
	for _, rawPat := range patterns {
		pat := strings.TrimSpace(filepath.ToSlash(rawPat))
		if pat == "" {
			continue
		}
		if ok, err := path.Match(pat, relSlash); err != nil {
			return false, fmt.Errorf("invalid exclude pattern %q: %w", rawPat, err)
		} else if ok {
			return true, nil
		}
		if ok, err := path.Match(pat, baseName); err != nil {
			return false, fmt.Errorf("invalid exclude pattern %q: %w", rawPat, err)
		} else if ok {
			return true, nil
		}
		for _, seg := range segments {
			if ok, err := path.Match(pat, seg); err != nil {
				return false, fmt.Errorf("invalid exclude pattern %q: %w", rawPat, err)
			} else if ok {
				return true, nil
			}
		}
	}
	return false, nil
}

func isWithinRoot(rootAbs, targetAbs string) bool {
	if targetAbs == rootAbs {
		return true
	}
	return strings.HasPrefix(targetAbs, rootAbs+string(filepath.Separator))
}

func scanSourceDir(sourceDir, destDir string, excludePatterns []string) (map[string]sourceFileEntry, error) {
	info, err := os.Stat(sourceDir)
	if err != nil {
		return nil, fmt.Errorf("stat source_dir %s: %w", sourceDir, err)
	}
	if !info.IsDir() {
		return nil, fmt.Errorf("source_dir is not a directory: %s", sourceDir)
	}
	realRoot, err := filepath.EvalSymlinks(sourceDir)
	if err != nil {
		return nil, fmt.Errorf("resolve source_dir %s: %w", sourceDir, err)
	}
	realRootAbs, err := filepath.Abs(realRoot)
	if err != nil {
		return nil, fmt.Errorf("abs source_dir %s: %w", sourceDir, err)
	}

	entries := make(map[string]sourceFileEntry)
	walkErr := filepath.WalkDir(sourceDir, func(p string, d fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if p == sourceDir {
			return nil
		}
		rel, err := filepath.Rel(sourceDir, p)
		if err != nil {
			return err
		}
		relSlash := filepath.ToSlash(rel)

		excluded, err := matchesExclude(relSlash, excludePatterns)
		if err != nil {
			return err
		}
		if excluded {
			if d.IsDir() {
				return filepath.SkipDir
			}
			return nil
		}

		// Reject symlinks escaping source_dir, broken symlinks, and directory symlinks.
		if d.Type()&os.ModeSymlink != 0 {
			resolved, evalErr := filepath.EvalSymlinks(p)
			if evalErr != nil {
				return fmt.Errorf("unsafe or broken symlink %q in source_dir: %w", relSlash, evalErr)
			}
			resolvedAbs, absErr := filepath.Abs(resolved)
			if absErr != nil {
				return absErr
			}
			if !isWithinRoot(realRootAbs, resolvedAbs) {
				return fmt.Errorf("symlink %q escapes source_dir (%s)", relSlash, sourceDir)
			}
			targetInfo, statErr := os.Stat(resolvedAbs)
			if statErr != nil {
				return statErr
			}
			if targetInfo.IsDir() {
				return fmt.Errorf("directory symlink %q is not allowed in source_dir", relSlash)
			}
		}

		if d.IsDir() {
			return nil
		}

		// Validate destination path against path traversal.
		if _, err := safeJoin(destDir, relSlash); err != nil {
			return fmt.Errorf("unsafe relative path %q: %w", relSlash, err)
		}

		b, err := os.ReadFile(p)
		if err != nil {
			return fmt.Errorf("read source file %s: %w", p, err)
		}
		entries[relSlash] = sourceFileEntry{
			RelPath: relSlash,
			SHA256:  backend.SHA256Hex(b),
			Bytes:   b,
		}
		return nil
	})
	if walkErr != nil {
		return nil, walkErr
	}
	return entries, nil
}

func mapStringValues(ctx context.Context, m types.Map) map[string]string {
	out := make(map[string]string)
	if m.IsNull() || m.IsUnknown() {
		return out
	}
	_ = m.ElementsAs(ctx, &out, false)
	return out
}

func hashesFromSource(entries map[string]sourceFileEntry) map[string]string {
	out := make(map[string]string, len(entries))
	for k, e := range entries {
		out[k] = e.SHA256
	}
	return out
}

func ensureDestNotSymlinkEscape(destDir, destPath string) error {
	// Ensure neither destPath nor any existing parent component below destDir is a symlink.
	rel, err := filepath.Rel(destDir, destPath)
	if err != nil {
		return err
	}
	parts := strings.Split(filepath.ToSlash(rel), "/")
	cur := destDir
	for _, seg := range parts {
		if seg == "" || seg == "." {
			continue
		}
		cur = filepath.Join(cur, seg)
		fi, lstatErr := os.Lstat(cur)
		if lstatErr != nil {
			if os.IsNotExist(lstatErr) {
				break
			}
			return lstatErr
		}
		if fi.Mode()&os.ModeSymlink != 0 {
			return fmt.Errorf("destination path contains symlink: %s", cur)
		}
	}
	return nil
}

func detectCreateConflicts(destDir string, desired map[string]sourceFileEntry) (conflicts []fileConflict, allMatch bool, err error) {
	keys := sortedKeys(desired)
	allMatch = len(keys) > 0
	for _, rel := range keys {
		entry := desired[rel]
		destPath, joinErr := safeJoin(destDir, rel)
		if joinErr != nil {
			return nil, false, joinErr
		}
		if err := ensureDestNotSymlinkEscape(destDir, destPath); err != nil {
			return nil, false, err
		}
		actualBytes, actualHash, exists, readErr := readDiskFile(destPath)
		if readErr != nil {
			return nil, false, readErr
		}
		if !exists {
			allMatch = false
			continue
		}
		if actualHash != entry.SHA256 {
			allMatch = false
			conflicts = append(conflicts, fileConflict{
				RelPath:      rel,
				DestPath:     destPath,
				BaseHash:     "(記録なし)",
				ActualHash:   actualHash,
				DesiredHash:  entry.SHA256,
				ActualBytes:  actualBytes,
				DesiredBytes: entry.Bytes,
			})
		}
	}
	return conflicts, allMatch, nil
}

func detectUpdateConflicts(destDir string, base map[string]string, desired map[string]sourceFileEntry) ([]fileConflict, error) {
	keySet := make(map[string]struct{}, len(base)+len(desired))
	for k := range base {
		keySet[k] = struct{}{}
	}
	for k := range desired {
		keySet[k] = struct{}{}
	}
	keys := make([]string, 0, len(keySet))
	for k := range keySet {
		keys = append(keys, k)
	}
	sort.Strings(keys)

	var conflicts []fileConflict
	for _, rel := range keys {
		destPath, joinErr := safeJoin(destDir, rel)
		if joinErr != nil {
			return nil, joinErr
		}
		if err := ensureDestNotSymlinkEscape(destDir, destPath); err != nil {
			return nil, err
		}
		actualBytes, actualHash, exists, readErr := readDiskFile(destPath)
		if readErr != nil {
			return nil, readErr
		}
		if !exists {
			continue
		}

		baseHash, inBase := base[rel]
		desiredEntry, inDesired := desired[rel]

		switch {
		case inBase && inDesired:
			if backend.HasUpdateConflict(baseHash, actualHash, desiredEntry.SHA256) {
				conflicts = append(conflicts, fileConflict{
					RelPath:      rel,
					DestPath:     destPath,
					BaseHash:     baseHash,
					ActualHash:   actualHash,
					DesiredHash:  desiredEntry.SHA256,
					ActualBytes:  actualBytes,
					DesiredBytes: desiredEntry.Bytes,
				})
			}
		case inBase && !inDesired:
			// File removed from source_dir -> delete target; protect manual edits.
			if backend.HasDestroyConflict(baseHash, actualHash) {
				conflicts = append(conflicts, fileConflict{
					RelPath:     rel,
					DestPath:    destPath,
					BaseHash:    baseHash,
					ActualHash:  actualHash,
					DesiredHash: "(削除予定)",
					ActualBytes: actualBytes,
				})
			}
		case !inBase && inDesired:
			// Newly added in source_dir, but a different unmanaged file already exists at dest_dir.
			if actualHash != desiredEntry.SHA256 {
				conflicts = append(conflicts, fileConflict{
					RelPath:      rel,
					DestPath:     destPath,
					BaseHash:     "(管理外既存ファイル)",
					ActualHash:   actualHash,
					DesiredHash:  desiredEntry.SHA256,
					ActualBytes:  actualBytes,
					DesiredBytes: desiredEntry.Bytes,
				})
			}
		}
	}
	return conflicts, nil
}

func detectDestroyConflicts(destDir string, base map[string]string) ([]fileConflict, error) {
	keys := sortedStringMapKeys(base)
	var conflicts []fileConflict
	for _, rel := range keys {
		destPath, joinErr := safeJoin(destDir, rel)
		if joinErr != nil {
			return nil, joinErr
		}
		actualBytes, actualHash, exists, readErr := readDiskFile(destPath)
		if readErr != nil {
			return nil, readErr
		}
		if !exists {
			continue
		}
		baseHash := base[rel]
		if backend.HasDestroyConflict(baseHash, actualHash) {
			conflicts = append(conflicts, fileConflict{
				RelPath:     rel,
				DestPath:    destPath,
				BaseHash:    baseHash,
				ActualHash:  actualHash,
				ActualBytes: actualBytes,
			})
		}
	}
	return conflicts, nil
}

func formatSkillConflicts(operation, destDir string, conflicts []fileConflict) string {
	var diffBuf strings.Builder
	names := make([]string, 0, len(conflicts))
	for _, c := range conflicts {
		names = append(names, c.RelPath)
		if len(c.DesiredBytes) > 0 {
			diffBuf.WriteString(backend.SimpleLineDiff("actual ("+c.RelPath+")", string(c.ActualBytes), "desired ("+c.RelPath+")", string(c.DesiredBytes)))
		} else {
			diffBuf.WriteString(backend.SimpleLineDiff("actual ("+c.RelPath+")", string(c.ActualBytes), "base ("+c.RelPath+")", "(前回適用 SHA-256: "+c.BaseHash+")"))
		}
	}
	first := conflicts[0]
	target := fmt.Sprintf("%s (%d ファイル衝突: %s)", destDir, len(conflicts), strings.Join(names, ", "))
	return backend.FormatConflictDetail(operation, target, first.BaseHash, first.ActualHash, first.DesiredHash, diffBuf.String(), "")
}

func sortedKeys(m map[string]sourceFileEntry) []string {
	keys := make([]string, 0, len(m))
	for k := range m {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	return keys
}

func sortedStringMapKeys(m map[string]string) []string {
	keys := make([]string, 0, len(m))
	for k := range m {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	return keys
}

func pruneEmptyDirs(destDir string, removedRelPaths []string) {
	dirSet := make(map[string]struct{})
	absDest, err := filepath.Abs(destDir)
	if err != nil {
		return
	}
	for _, rel := range removedRelPaths {
		p, err := safeJoin(absDest, rel)
		if err != nil {
			continue
		}
		cur := filepath.Dir(p)
		for isWithinRoot(absDest, cur) {
			dirSet[cur] = struct{}{}
			if cur == absDest {
				break
			}
			next := filepath.Dir(cur)
			if next == cur {
				break
			}
			cur = next
		}
	}
	dirs := make([]string, 0, len(dirSet))
	for d := range dirSet {
		dirs = append(dirs, d)
	}
	// Remove deepest directories first.
	sort.Slice(dirs, func(i, j int) bool {
		if len(dirs[i]) != len(dirs[j]) {
			return len(dirs[i]) > len(dirs[j])
		}
		return dirs[i] > dirs[j]
	})
	for _, d := range dirs {
		_ = os.Remove(d) // Fails harmlessly if non-empty (e.g. untracked files or backups remain).
	}
}

func (r *SkillDeployResource) ModifyPlan(ctx context.Context, req resource.ModifyPlanRequest, resp *resource.ModifyPlanResponse) {
	force := r.cfg != nil && r.cfg.Force

	// 1. Destroy plan
	if req.Plan.Raw.IsNull() {
		if req.State.Raw.IsNull() {
			return
		}
		var state skillDeployModel
		resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
		if resp.Diagnostics.HasError() {
			return
		}
		destDir := state.DestDir.ValueString()
		if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
			resp.Diagnostics.AddWarning(
				"origin=adopted のスキル配布先を保護します",
				fmt.Sprintf("%s は既存ファイル群 (origin=adopted) のため、Destroy では実物を削除せず state から外します。", destDir),
			)
			return
		}
		base := mapStringValues(ctx, state.ManagedFiles)
		conflicts, err := detectDestroyConflicts(destDir, base)
		if err != nil {
			resp.Diagnostics.AddError("Check skill_deploy destroy conflicts failed", err.Error())
			return
		}
		if len(conflicts) > 0 {
			if !force {
				resp.Diagnostics.AddError(
					fmt.Sprintf("%s skill_deploy の削除を停止: %s", backend.ConflictMarker, destDir),
					formatSkillConflicts("削除 (destroy)", destDir, conflicts),
				)
				return
			}
			resp.Diagnostics.AddWarning(
				"DOTFILES_FORCE=1 で衝突ファイルを退避後に削除します",
				fmt.Sprintf("%s 内の %d 件の管理ファイルが手動編集されています。退避バックアップ後に削除します。", destDir, len(conflicts)),
			)
		}
		return
	}

	var plan skillDeployModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if plan.SourceDir.IsUnknown() || plan.DestDir.IsUnknown() || plan.ExcludePatterns.IsUnknown() {
		return
	}

	sourceDir := plan.SourceDir.ValueString()
	destDir := plan.DestDir.ValueString()
	excludes := listStrings(ctx, plan.ExcludePatterns)
	desired, err := scanSourceDir(sourceDir, destDir, excludes)
	if err != nil {
		resp.Diagnostics.AddError("Scan source_dir failed", err.Error())
		return
	}
	desiredHashes := hashesFromSource(desired)
	desiredMap, diags := types.MapValueFrom(ctx, types.StringType, desiredHashes)
	resp.Diagnostics.Append(diags...)
	if resp.Diagnostics.HasError() {
		return
	}

	// 2. Create plan
	if req.State.Raw.IsNull() {
		conflicts, allMatch, err := detectCreateConflicts(destDir, desired)
		if err != nil {
			resp.Diagnostics.AddError("Check skill_deploy create conflicts failed", err.Error())
			return
		}
		if len(conflicts) > 0 {
			if !force {
				resp.Diagnostics.AddError(
					fmt.Sprintf("%s 既存ファイルと内容が異なるため配布を停止: %s", backend.ConflictMarker, destDir),
					formatSkillConflicts("新規配布 (create)", destDir, conflicts),
				)
				return
			}
			resp.Diagnostics.AddWarning(
				"DOTFILES_FORCE=1 で衝突ファイルを退避後に配布します",
				fmt.Sprintf("%s 内の %d 件の既存ファイルが配布内容と異なります。退避バックアップ後に上書きします。", destDir, len(conflicts)),
			)
		}
		plan.ID = types.StringValue(destDir)
		if allMatch {
			plan.Origin = types.StringValue("adopted")
		} else {
			plan.Origin = types.StringValue("installed")
		}
		plan.ManagedFiles = desiredMap
		plan.CurrentFiles = desiredMap
		resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
		return
	}

	// 3. Update / Drift check plan
	var state skillDeployModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	base := mapStringValues(ctx, state.ManagedFiles)
	conflicts, err := detectUpdateConflicts(destDir, base, desired)
	if err != nil {
		resp.Diagnostics.AddError("Check skill_deploy update conflicts failed", err.Error())
		return
	}
	if len(conflicts) > 0 {
		if !force {
			resp.Diagnostics.AddError(
				fmt.Sprintf("%s skill_deploy の更新を停止: %s", backend.ConflictMarker, destDir),
				formatSkillConflicts("更新 (update)", destDir, conflicts),
			)
			return
		}
		resp.Diagnostics.AddWarning(
			"DOTFILES_FORCE=1 で衝突ファイルを退避後に更新します",
			fmt.Sprintf("%s 内の %d 件の管理ファイルが手動編集されています。退避バックアップ後に上書き/削除します。", destDir, len(conflicts)),
		)
	}

	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.ManagedFiles = desiredMap
	plan.CurrentFiles = desiredMap
	resp.Diagnostics.Append(resp.Plan.Set(ctx, &plan)...)
}

func (r *SkillDeployResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan skillDeployModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	sourceDir := plan.SourceDir.ValueString()
	destDir := plan.DestDir.ValueString()
	excludes := listStrings(ctx, plan.ExcludePatterns)

	desired, err := scanSourceDir(sourceDir, destDir, excludes)
	if err != nil {
		resp.Diagnostics.AddError("Scan source_dir failed", err.Error())
		return
	}
	conflicts, allMatch, err := detectCreateConflicts(destDir, desired)
	if err != nil {
		resp.Diagnostics.AddError("Check skill_deploy create conflicts failed", err.Error())
		return
	}
	if len(conflicts) > 0 {
		if !r.cfg.Force {
			resp.Diagnostics.AddError(
				fmt.Sprintf("%s 既存ファイルと内容が異なるため配布を停止: %s", backend.ConflictMarker, destDir),
				"DOTFILES_FORCE=1 または --force なしで既存ファイルを上書きできません。",
			)
			return
		}
		if plan.BackupOnForce.ValueBool() {
			for _, c := range conflicts {
				if _, bakErr := backend.BackupFile(c.DestPath, r.cfg.Backend.Now()); bakErr != nil {
					resp.Diagnostics.AddError("Backup failed", bakErr.Error())
					return
				}
			}
		}
	}

	origin := "installed"
	if allMatch {
		origin = "adopted"
	} else {
		if err := os.MkdirAll(destDir, 0o755); err != nil {
			resp.Diagnostics.AddError("Create dest_dir failed", err.Error())
			return
		}
		for _, rel := range sortedKeys(desired) {
			entry := desired[rel]
			destPath, err := safeJoin(destDir, rel)
			if err != nil {
				resp.Diagnostics.AddError("Unsafe path", err.Error())
				return
			}
			if err := os.MkdirAll(filepath.Dir(destPath), 0o755); err != nil {
				resp.Diagnostics.AddError("Create parent directory failed", err.Error())
				return
			}
			if err := os.WriteFile(destPath, entry.Bytes, 0o644); err != nil {
				resp.Diagnostics.AddError("Write deployed file failed", err.Error())
				return
			}
		}
	}

	desiredMap, diags := types.MapValueFrom(ctx, types.StringType, hashesFromSource(desired))
	resp.Diagnostics.Append(diags...)
	plan.ID = types.StringValue(destDir)
	plan.Origin = types.StringValue(origin)
	plan.ManagedFiles = desiredMap
	plan.CurrentFiles = desiredMap
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *SkillDeployResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state skillDeployModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	destDir := state.DestDir.ValueString()
	info, err := os.Stat(destDir)
	if err != nil || !info.IsDir() {
		resp.State.RemoveResource(ctx)
		return
	}

	base := mapStringValues(ctx, state.ManagedFiles)
	current := make(map[string]string, len(base))
	for _, rel := range sortedStringMapKeys(base) {
		destPath, joinErr := safeJoin(destDir, rel)
		if joinErr != nil {
			continue
		}
		_, actualHash, exists, readErr := readDiskFile(destPath)
		if readErr != nil {
			resp.Diagnostics.AddError("Read deployed file failed", readErr.Error())
			return
		}
		if exists {
			current[rel] = actualHash
		}
	}

	if len(base) > 0 && len(current) == 0 {
		resp.State.RemoveResource(ctx)
		return
	}

	curMap, diags := types.MapValueFrom(ctx, types.StringType, current)
	resp.Diagnostics.Append(diags...)
	state.CurrentFiles = curMap
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *SkillDeployResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state skillDeployModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}

	sourceDir := plan.SourceDir.ValueString()
	destDir := plan.DestDir.ValueString()
	excludes := listStrings(ctx, plan.ExcludePatterns)
	base := mapStringValues(ctx, state.ManagedFiles)

	desired, err := scanSourceDir(sourceDir, destDir, excludes)
	if err != nil {
		resp.Diagnostics.AddError("Scan source_dir failed", err.Error())
		return
	}

	conflicts, err := detectUpdateConflicts(destDir, base, desired)
	if err != nil {
		resp.Diagnostics.AddError("Check skill_deploy update conflicts failed", err.Error())
		return
	}
	if len(conflicts) > 0 {
		if !r.cfg.Force {
			resp.Diagnostics.AddError(
				fmt.Sprintf("%s skill_deploy の更新を停止: %s", backend.ConflictMarker, destDir),
				"3-way 衝突のため更新を中止しました。",
			)
			return
		}
		if plan.BackupOnForce.ValueBool() {
			for _, c := range conflicts {
				if _, bakErr := backend.BackupFile(c.DestPath, r.cfg.Backend.Now()); bakErr != nil {
					resp.Diagnostics.AddError("Backup failed", bakErr.Error())
					return
				}
			}
		}
	}

	if err := os.MkdirAll(destDir, 0o755); err != nil {
		resp.Diagnostics.AddError("Create dest_dir failed", err.Error())
		return
	}

	// Write all desired files (new or modified or missing on disk).
	for _, rel := range sortedKeys(desired) {
		entry := desired[rel]
		destPath, err := safeJoin(destDir, rel)
		if err != nil {
			resp.Diagnostics.AddError("Unsafe path", err.Error())
			return
		}
		_, actualHash, exists, readErr := readDiskFile(destPath)
		if readErr != nil {
			resp.Diagnostics.AddError("Read destination file failed", readErr.Error())
			return
		}
		if exists && actualHash == entry.SHA256 {
			continue
		}
		if err := os.MkdirAll(filepath.Dir(destPath), 0o755); err != nil {
			resp.Diagnostics.AddError("Create parent directory failed", err.Error())
			return
		}
		if err := os.WriteFile(destPath, entry.Bytes, 0o644); err != nil {
			resp.Diagnostics.AddError("Write deployed file failed", err.Error())
			return
		}
	}

	// Remove only previously managed files that are no longer in source_dir.
	var removed []string
	for _, rel := range sortedStringMapKeys(base) {
		if _, stillWanted := desired[rel]; stillWanted {
			continue
		}
		destPath, err := safeJoin(destDir, rel)
		if err != nil {
			continue
		}
		if err := os.Remove(destPath); err != nil && !os.IsNotExist(err) {
			resp.Diagnostics.AddError("Remove obsolete managed file failed", err.Error())
			return
		}
		removed = append(removed, rel)
	}
	if plan.RemoveEmptyDirs.ValueBool() && len(removed) > 0 {
		pruneEmptyDirs(destDir, removed)
	}

	desiredMap, diags := types.MapValueFrom(ctx, types.StringType, hashesFromSource(desired))
	resp.Diagnostics.Append(diags...)
	plan.ID = state.ID
	plan.Origin = state.Origin
	plan.ManagedFiles = desiredMap
	plan.CurrentFiles = desiredMap
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *SkillDeployResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state skillDeployModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}

	destDir := state.DestDir.ValueString()
	force := r.cfg != nil && r.cfg.Force
	if state.Origin.ValueString() == "adopted" && !force && !state.ForceDestroyAdopted.ValueBool() {
		resp.Diagnostics.AddWarning(
			"origin=adopted のスキル配布先を保護しました",
			fmt.Sprintf("%s は既存ファイル群のため削除せず state から外しました。", destDir),
		)
		return
	}

	base := mapStringValues(ctx, state.ManagedFiles)
	conflicts, err := detectDestroyConflicts(destDir, base)
	if err != nil {
		resp.Diagnostics.AddError("Check skill_deploy destroy conflicts failed", err.Error())
		return
	}
	if len(conflicts) > 0 {
		if !force {
			resp.Diagnostics.AddError(
				fmt.Sprintf("%s skill_deploy の削除を停止: %s", backend.ConflictMarker, destDir),
				"3-way 衝突のため削除を中止しました。",
			)
			return
		}
		if state.BackupOnForce.ValueBool() {
			for _, c := range conflicts {
				if _, bakErr := backend.BackupFile(c.DestPath, r.cfg.Backend.Now()); bakErr != nil {
					resp.Diagnostics.AddError("Backup failed", bakErr.Error())
					return
				}
			}
		}
	}

	removed := sortedStringMapKeys(base)
	for _, rel := range removed {
		destPath, err := safeJoin(destDir, rel)
		if err != nil {
			continue
		}
		if err := os.Remove(destPath); err != nil && !os.IsNotExist(err) {
			resp.Diagnostics.AddError("Remove managed file failed", err.Error())
			return
		}
	}
	if state.RemoveEmptyDirs.ValueBool() && len(removed) > 0 {
		pruneEmptyDirs(destDir, removed)
	}
}
