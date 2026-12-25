check "groups_requires_satisfied" {
  assert {
    condition     = length(local.all_missing_requires) == 0
    error_message = "groups.json の依存 (requires / requiresAny) を満たしていません: ${join(", ", local.all_missing_requires)}"
  }
}

check "tools_switches_known" {
  assert {
    condition     = length(local.unknown_tool_switches) == 0
    error_message = "tools に win/runner/groups.json に存在しない未知のスイッチがあります: ${join(", ", local.unknown_tool_switches)}"
  }
}

check "pilot_steps_known" {
  assert {
    condition     = length(local.unknown_pilot_steps) == 0
    error_message = "未対応の pilot_steps ID が指定されています: ${join(", ", local.unknown_pilot_steps)} (対応一覧: ${join(", ", local.supported_pilot_steps)})"
  }
}

# ---------------------------------------------------------------------------
# Tier 1: 環境変数系 (orca-settings)
# ---------------------------------------------------------------------------

resource "windotfiles_env_var" "orca_telemetry_disabled" {
  count = local.manage_orca_settings ? 1 : 0
  name  = "ORCA_TELEMETRY_DISABLED"
  value = "1"
}

resource "windotfiles_env_var" "do_not_track" {
  count = local.manage_orca_settings ? 1 : 0
  name  = "DO_NOT_TRACK"
  value = "1"
}

# ---------------------------------------------------------------------------
# Tier 1: ユーザー PATH 系 (mise-shims-path / orca-cli-path)
# ---------------------------------------------------------------------------

resource "windotfiles_user_path" "mise_shims_path" {
  count    = local.manage_mise_shims_path ? 1 : 0
  entry    = local.mise_shims_entry
  position = "prepend"
}

resource "windotfiles_user_path" "orca_cli_path" {
  count    = local.manage_orca_cli_path ? 1 : 0
  entry    = local.orca_cli_entry
  position = "append"
}

# ---------------------------------------------------------------------------
# Tier 1: 状態・設定ファイル系 (pr-assignee / claude-tokens / github-tokens / claude-t3)
# ---------------------------------------------------------------------------

resource "windotfiles_managed_file" "pr_assignee" {
  count               = local.manage_pr_assignee ? 1 : 0
  path                = "${var.user_profile}\\.local\\state\\dotfiles\\pr-assignee.json"
  content             = local.pr_assignee_json
  remove_empty_parent = true
}

resource "windotfiles_managed_file" "claude_tokens" {
  count               = local.manage_claude_tokens ? 1 : 0
  path                = "${var.user_profile}\\.local\\state\\dotfiles\\claude-tokens.json"
  content             = local.claude_tokens_json
  remove_empty_parent = true
}

resource "windotfiles_managed_file" "github_tokens" {
  count               = local.manage_github_tokens ? 1 : 0
  path                = "${var.user_profile}\\.local\\state\\dotfiles\\github-tokens.json"
  content             = local.github_tokens_json
  remove_empty_parent = true
}

resource "windotfiles_managed_file" "claude_t3" {
  for_each            = local.claude_t3_files
  path                = "${var.user_profile}\\.claude\\t3\\${each.key}"
  content             = each.value
  remove_empty_parent = true
}

# ---------------------------------------------------------------------------
# Tier 1: Release バイナリ + ユーザー PATH + Capability Manifest (cua-driver)
# ---------------------------------------------------------------------------

resource "windotfiles_release_binary" "cua_driver" {
  count          = local.manage_cua_driver ? 1 : 0
  name           = "cua-driver"
  version        = local.cua_driver_effective_version
  url            = local.cua_driver_zip_url
  sha256         = local.cua_driver_effective_sha256
  install_dir    = local.cua_driver_install_dir
  archive_format = "zip"
  expected_files = [
    "cua-driver.exe",
    "cua-driver-uia.exe",
    "cua-cursor-theme.exe",
    "cua_driver_sdk.dll",
    "cua_driver_node_runtime.node",
    "cua_driver_abi.h",
  ]
}

resource "windotfiles_user_path" "cua_driver" {
  count = local.manage_cua_driver ? 1 : 0
  entry = windotfiles_release_binary.cua_driver[0].install_dir
}

resource "windotfiles_managed_file" "cua_driver_manifest" {
  count               = local.manage_cua_driver ? 1 : 0
  path                = "${var.user_profile}\\.config\\cua-driver\\dotfiles-gui.yaml"
  content             = local.cua_driver_manifest_yaml
  remove_empty_parent = true

  depends_on = [windotfiles_release_binary.cua_driver]
}

# ---------------------------------------------------------------------------
# Tier 2: user-scope / portable winget パッケージ系
# ---------------------------------------------------------------------------

resource "windotfiles_winget_package" "packages" {
  for_each   = local.active_winget_packages
  package_id = each.value.package_id
  version    = each.value.version
  source     = each.value.source
  scope      = each.value.scope
}
