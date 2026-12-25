check "groups_requires_satisfied" {
  assert {
    condition     = length(local.missing_requires) == 0
    error_message = "groups.json の依存 (requires) を満たしていません: ${join(", ", local.missing_requires)}"
  }
}

# ---------------------------------------------------------------------------
# Phase 1 パイロット 1: orca-settings (ユーザー環境変数)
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
# Phase 1 パイロット 2: cua-driver (バイナリ展開 + ユーザー PATH + Capability Manifest)
# ---------------------------------------------------------------------------

resource "windotfiles_release_binary" "cua_driver" {
  count          = local.manage_cua_driver ? 1 : 0
  name           = "cua-driver"
  version        = var.cua_driver_version
  url            = local.cua_driver_zip_url
  sha256         = var.cua_driver_sha256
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
