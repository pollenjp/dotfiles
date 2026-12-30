output "vscode_user_dir" {
  description = "Resolved VS Code User configuration directory path."
  value       = local.vscode_user_dir
}

output "settings_path" {
  description = "Target path for VS Code settings.json."
  value       = local.settings_path
}

output "keybindings_path" {
  description = "Target path for VS Code keybindings.json (null when keybindings_source is omitted)."
  value       = var.keybindings_source != null ? local.keybindings_path : null
}

output "declared_extensions" {
  description = "Map of lowercase extension IDs to pinned versions extracted from settings.json extensions.allowed."
  value       = local.declared_extensions
}

output "installed_extensions" {
  description = "Declared VS Code extensions currently installed on the machine (empty when enabled = false)."
  value       = var.enabled ? windotfiles_vscode_extensions.managed[0].installed_extensions : {}
}

output "unmanaged_extensions" {
  description = "Unmanaged VS Code extensions observed on the machine (empty when enabled = false)."
  value       = var.enabled ? windotfiles_vscode_extensions.managed[0].unmanaged_extensions : {}
}
