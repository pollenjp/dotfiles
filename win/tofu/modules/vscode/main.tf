locals {
  user_profile_clean = trimsuffix(trimsuffix(var.user_profile, "\\"), "/")
  app_data_dir = trimsuffix(
    trimsuffix(
      var.app_data != null ? var.app_data : "${local.user_profile_clean}\\AppData\\Roaming",
      "\\"
    ),
    "/"
  )
  vscode_user_dir  = "${local.app_data_dir}\\Code\\User"
  settings_path    = "${local.vscode_user_dir}\\settings.json"
  keybindings_path = "${local.vscode_user_dir}\\keybindings.json"

  settings_raw            = var.enabled ? try(file(var.settings_source), null) : "{}"
  settings_file_readable  = !var.enabled || local.settings_raw != null
  settings_decoded        = local.settings_raw != null ? try(jsondecode(local.settings_raw), null) : null
  settings_is_json_object = !var.enabled || (local.settings_decoded != null && startswith(jsonencode(local.settings_decoded), "{"))

  extensions_allowed_raw = (
    var.enabled && local.settings_is_json_object
    ? try(local.settings_decoded["extensions.allowed"], null)
    : null
  )
  has_extensions_allowed_object = (
    !var.enabled || (local.extensions_allowed_raw != null && startswith(jsonencode(local.extensions_allowed_raw), "{"))
  )

  extensions_allowed_entries = (
    var.enabled && local.has_extensions_allowed_object && local.extensions_allowed_raw != null
    ? { for k, v in local.extensions_allowed_raw : k => v if k != "*" }
    : {}
  )

  invalid_extension_ids = sort([
    for k in keys(local.extensions_allowed_entries) : k
    if !can(regex("^[A-Za-z0-9][A-Za-z0-9_-]*\\.[A-Za-z0-9][A-Za-z0-9_.-]*$", k))
  ])

  extensions_allowed_by_lower = {
    for k, v in local.extensions_allowed_entries : lower(k) => k...
  }
  duplicate_extension_ids = sort([
    for lower_k, orig_keys in local.extensions_allowed_by_lower : lower_k
    if length(orig_keys) > 1
  ])

  invalid_extension_entries = sort([
    for k, v in local.extensions_allowed_entries : k
    if !try(
      startswith(jsonencode(v), "[")
      && length(v) >= 1
      && alltrue([
        for ver in v : (
          startswith(jsonencode(ver), "\"")
          && trimspace(ver) != ""
          && can(regex("^[0-9A-Za-z._+-]+$", ver))
        )
      ]),
      false
    )
  ])

  # Single Source of Truth: extract lowercase <id> => <first pinned version> from settings.json extensions.allowed.
  declared_extensions = (
    var.enabled && length(local.duplicate_extension_ids) == 0
    ? {
      for k, v in local.extensions_allowed_entries : lower(k) => try(v[0], "")
      if try(
        startswith(jsonencode(v), "[")
        && length(v) >= 1
        && startswith(jsonencode(v[0]), "\"")
        && trimspace(v[0]) != ""
        && can(regex("^[0-9A-Za-z._+-]+$", v[0])),
        false
      )
    }
    : {}
  )
}

resource "windotfiles_winget_package" "vscode" {
  count           = var.enabled && var.manage_package ? 1 : 0
  package_id      = "Microsoft.VisualStudioCode"
  version         = null
  version_policy  = "exact"
  version_command = null
  source          = "winget"
  scope           = ""
}

resource "windotfiles_managed_file" "settings" {
  count  = var.enabled ? 1 : 0
  path   = local.settings_path
  source = var.settings_source

  depends_on = [windotfiles_winget_package.vscode]
}

resource "windotfiles_managed_file" "keybindings" {
  count  = var.enabled && var.keybindings_source != null ? 1 : 0
  path   = local.keybindings_path
  source = var.keybindings_source

  depends_on = [windotfiles_winget_package.vscode]
}

resource "windotfiles_vscode_extensions" "managed" {
  count           = var.enabled ? 1 : 0
  extensions      = local.declared_extensions
  prune_unmanaged = var.prune_unmanaged
  code_command    = var.code_command

  depends_on = [
    windotfiles_winget_package.vscode,
    windotfiles_managed_file.settings,
  ]

  lifecycle {
    precondition {
      condition     = local.settings_file_readable
      error_message = "settings_source (${var.settings_source}) を読み込めません。ファイルパスを確認してください。"
    }

    precondition {
      condition     = local.settings_is_json_object
      error_message = "settings_source (${var.settings_source}) は有効な JSON オブジェクトである必要があります。"
    }

    precondition {
      condition     = local.has_extensions_allowed_object
      error_message = "settings_source (${var.settings_source}) にオブジェクト型の \"extensions.allowed\" が定義されていません。"
    }

    precondition {
      condition     = length(local.invalid_extension_ids) == 0
      error_message = "extensions.allowed に不正な拡張機能 ID があります: ${join(", ", local.invalid_extension_ids)}"
    }

    precondition {
      condition     = length(local.duplicate_extension_ids) == 0
      error_message = "extensions.allowed に大文字小文字の違いだけで重複する拡張機能 ID があります: ${join(", ", local.duplicate_extension_ids)}"
    }

    precondition {
      condition     = length(local.invalid_extension_entries) == 0
      error_message = "extensions.allowed にバージョン文字列配列 (1 要素以上) 以外の予期しない値があります: ${join(", ", local.invalid_extension_entries)}"
    }
  }
}
