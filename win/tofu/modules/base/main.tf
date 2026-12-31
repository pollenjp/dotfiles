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
# Tier 1: 環境変数系 (orca-settings / t3-code-settings)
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

resource "windotfiles_env_var" "t3_code_telemetry_disabled" {
  count = local.manage_t3_code_settings ? 1 : 0
  name  = "T3CODE_TELEMETRY_ENABLED"
  value = "false"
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
# Tier 1: 状態・設定ファイル系 (pr-assignee / notion / claude-tokens / github-tokens / claude-t3)
# ---------------------------------------------------------------------------

resource "windotfiles_managed_file" "pr_assignee" {
  count               = local.manage_pr_assignee ? 1 : 0
  path                = "${var.user_profile}\\.local\\state\\dotfiles\\pr-assignee.json"
  content             = local.pr_assignee_json
  remove_empty_parent = true
}

resource "windotfiles_managed_file" "notion" {
  count               = local.manage_notion ? 1 : 0
  path                = "${var.user_profile}\\.local\\state\\dotfiles\\notion.json"
  content             = local.notion_json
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
# Tier 1: JSON 部分マージ系 (terminal / herdr-app-keys / t3-code-settings / agy-keybindings / claude-*)
# ---------------------------------------------------------------------------

resource "windotfiles_json_merge" "terminal" {
  count             = local.manage_terminal ? 1 : 0
  path              = local.terminal_settings_path
  managed_json      = local.terminal_managed_json
  create_if_missing = false
}

resource "windotfiles_json_merge" "herdr_app_keys" {
  count             = local.manage_herdr_app_keys ? 1 : 0
  path              = local.herdr_app_keys_path
  managed_json      = local.herdr_app_keys_managed_json
  create_if_missing = false
}

resource "windotfiles_json_merge" "t3_code_settings" {
  count             = local.manage_t3_code_settings ? 1 : 0
  path              = "${var.user_profile}\\.t3\\userdata\\settings.json"
  managed_json      = local.t3_code_settings_managed_json
  create_if_missing = true

  depends_on = [windotfiles_managed_file.claude_t3]
}

resource "windotfiles_json_merge" "agy_keybindings" {
  count             = local.manage_agy_keybindings ? 1 : 0
  path              = local.agy_keybindings_path
  managed_json      = local.agy_keybindings_managed_json
  create_if_missing = true
}

moved {
  from = windotfiles_json_merge.claude_env[0]
  to   = windotfiles_json_merge.claude_settings[0]
}

resource "windotfiles_json_merge" "claude_settings" {
  count             = local.manage_claude_settings ? 1 : 0
  path              = "${var.user_profile}\\.claude\\settings.json"
  managed_json      = local.claude_settings_managed_json
  create_if_missing = true
}

# ---------------------------------------------------------------------------
# Tier 1: HKCU レジストリ系 (alt-tab / privacy-user / international)
# ---------------------------------------------------------------------------

resource "windotfiles_registry_value" "alt_tab" {
  count      = local.manage_alt_tab ? 1 : 0
  key_path   = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"
  value_name = "MultiTaskingAltTabFilter"
  value_type = "REG_DWORD"
  value      = "3"
}

resource "windotfiles_registry_value" "privacy_user" {
  for_each   = local.privacy_user_registry_values
  key_path   = each.value.key_path
  value_name = each.value.value_name
  value_type = each.value.value_type
  value      = each.value.value
}

resource "windotfiles_registry_value" "international" {
  for_each   = local.international_registry_values
  key_path   = "Control Panel\\International"
  value_name = each.key
  value_type = "REG_SZ"
  value      = each.value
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
# Tier 1/2: Release バイナリ + ユーザー PATH + config.toml + スケジュールタスク (cc-pages)
# ---------------------------------------------------------------------------

resource "windotfiles_release_binary" "cc_pages" {
  count          = local.manage_cc_pages ? 1 : 0
  name           = "cc-pages"
  version        = local.cc_pages_effective_version
  url            = local.cc_pages_zip_url
  sha256         = local.cc_pages_effective_sha256
  install_dir    = local.cc_pages_install_dir
  shared_dir     = true
  archive_format = "zip"
  expected_files = ["cc-pages.exe"]
}

resource "windotfiles_user_path" "cc_pages" {
  count    = local.manage_cc_pages ? 1 : 0
  entry    = windotfiles_release_binary.cc_pages[0].install_dir
  position = "append"
}

resource "windotfiles_managed_file" "cc_pages_config" {
  count               = local.manage_cc_pages && var.cc_pages_port != null ? 1 : 0
  path                = "${var.user_profile}\\.config\\cc-pages\\config.toml"
  content             = "addr = \"127.0.0.1:${var.cc_pages_port}\"\n"
  remove_empty_parent = true
}

resource "windotfiles_scheduled_task" "cc_pages" {
  count                           = local.manage_cc_pages ? 1 : 0
  task_name                       = var.cc_pages_task_name
  append_user_sid                 = true
  task_path                       = "\\"
  execute                         = "${var.system_root}\\System32\\conhost.exe"
  arguments                       = "--headless \"${windotfiles_release_binary.cc_pages[0].install_dir}\\cc-pages.exe\" serve"
  trigger_type                    = "logon_and_interval"
  interval_minutes                = 1
  multiple_instances              = "IgnoreNew"
  execution_time_limit            = "PT0S"
  hidden                          = true
  priority                        = 5
  allow_start_if_on_batteries     = true
  dont_stop_if_going_on_batteries = true
  description                     = local.cc_pages_task_description
  enabled                         = true

  depends_on = [windotfiles_release_binary.cc_pages]
}

# ---------------------------------------------------------------------------
# Tier 2: スケジュールタスク (hc-core-at-logon)
# ---------------------------------------------------------------------------

resource "windotfiles_scheduled_task" "hc_core_at_logon" {
  count                           = local.manage_hc_core_at_logon && var.hc_core_at_logon ? 1 : 0
  task_name                       = var.hc_core_at_logon_task_name
  append_user_sid                 = true
  task_path                       = "\\"
  execute                         = "${var.system_root}\\System32\\conhost.exe"
  arguments                       = "--headless \"${var.local_app_data}\\Programs\\herdr-core\\herdr-core.exe\" server start"
  working_dir                     = var.user_profile
  trigger_type                    = "logon"
  multiple_instances              = "IgnoreNew"
  execution_time_limit            = "PT0S"
  hidden                          = true
  priority                        = 4
  allow_start_if_on_batteries     = true
  dont_stop_if_going_on_batteries = true
  description                     = local.hc_core_at_logon_task_description
  enabled                         = true
}

# ---------------------------------------------------------------------------
# Tier 2: Release zip + strip_prefix + ユーザー PATH (mupdf / gcloud)
# ---------------------------------------------------------------------------

resource "windotfiles_release_binary" "mupdf" {
  count          = local.manage_mupdf ? 1 : 0
  name           = "mupdf"
  version        = local.mupdf_effective_version
  url            = local.mupdf_zip_url
  sha256         = local.mupdf_effective_sha256
  install_dir    = local.mupdf_install_dir
  archive_format = "zip"
  strip_prefix   = local.mupdf_strip_prefix
  symlink_policy = "reject"
  expected_files = ["mutool.exe"]
}

resource "windotfiles_user_path" "mupdf" {
  count    = local.manage_mupdf ? 1 : 0
  entry    = windotfiles_release_binary.mupdf[0].install_dir
  position = "append"
}

resource "windotfiles_release_binary" "gcloud" {
  count          = local.manage_gcloud ? 1 : 0
  name           = "gcloud"
  version        = local.gcloud_effective_version
  url            = local.gcloud_zip_url
  sha256         = local.gcloud_effective_sha256
  install_dir    = local.gcloud_install_dir
  archive_format = "zip"
  strip_prefix   = local.gcloud_strip_prefix
  symlink_policy = "skip"
  expected_files = [
    "VERSION",
    "properties",
    "bin/gcloud.cmd",
    "bin/gcloud.ps1",
    "bin/bq.cmd",
    "bin/gsutil.cmd",
    "platform/bundledpython/python.exe",
  ]
}

resource "windotfiles_user_path" "gcloud" {
  count    = local.manage_gcloud ? 1 : 0
  entry    = "${windotfiles_release_binary.gcloud[0].install_dir}\\bin"
  position = "append"
}

# ---------------------------------------------------------------------------
# Tier 2: user-scope / portable winget パッケージ系 (exact & at_least)
# ---------------------------------------------------------------------------

resource "windotfiles_winget_package" "packages" {
  for_each        = local.active_winget_packages
  package_id      = each.value.package_id
  version         = each.value.version
  version_policy  = each.value.version_policy
  version_command = each.value.version_command
  source          = each.value.source
  scope           = each.value.scope
}

# ---------------------------------------------------------------------------
# Tier 2: per-user MSI パッケージ系 (ask-reason / link-picker / pjpd)
# ---------------------------------------------------------------------------

resource "windotfiles_msi_package" "ask_reason" {
  count               = local.manage_ask_reason ? 1 : 0
  name                = "ask-reason"
  version             = local.ask_reason_version
  url                 = local.ask_reason_url
  sha256              = local.ask_reason_sha256
  display_name_prefix = "ask-reason"
  install_args        = local.ask_reason_install_args
}

resource "windotfiles_msi_package" "link_picker" {
  count               = local.manage_link_picker ? 1 : 0
  name                = "link-picker"
  version             = local.link_picker_version
  url                 = local.link_picker_url
  sha256              = local.link_picker_sha256
  product_code        = local.link_picker_product_code
  display_name_prefix = "Link Picker"
  install_args        = local.link_picker_install_args
}

resource "windotfiles_msi_package" "pjpd" {
  count               = local.manage_pjpd ? 1 : 0
  name                = "pjpd"
  version             = local.pjpd_version
  url                 = local.pjpd_url
  sha256              = local.pjpd_sha256
  display_name_prefix = "pJPD"
  install_args        = local.pjpd_install_args
}

# ---------------------------------------------------------------------------
# Tier 2: ツール付属スキル・ディレクトリ配布系 (op-reason-skill / herdr-app-mods)
# ---------------------------------------------------------------------------

resource "windotfiles_managed_file" "op_reason_skill" {
  for_each            = local.active_op_reason_skills
  path                = "${var.user_profile}\\${each.value}\\op-reason\\SKILL.md"
  source              = local.op_reason_skill_source
  remove_empty_parent = true
}

resource "windotfiles_skill_deploy" "herdr_app_mods" {
  for_each          = local.manage_herdr_app_mods ? toset(local.herdr_app_mod_names) : toset([])
  source_dir        = "${var.repo_root}/win/herdr-app/mods/${each.key}"
  dest_dir          = "${local.herdr_app_home}\\mods\\${each.key}"
  exclude_patterns  = ["gpui-kit.d.ts", "jsconfig.json", ".*"]
  remove_empty_dirs = true
}
