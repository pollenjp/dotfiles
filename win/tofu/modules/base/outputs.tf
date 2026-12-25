output "group" {
  description = "Selected host setting group."
  value       = var.group
}

output "effective_tools" {
  description = "Resolved tool switches after merging groups.json defaults with host overrides."
  value       = local.effective_tools
}

output "managed_step_ids" {
  description = "win/runner step IDs delegated to OpenTofu (skipped by legacy runner to prevent dual management)."
  value       = local.managed_step_ids
}

output "manage_orca_settings" {
  description = "Whether orca-settings resources are active."
  value       = local.manage_orca_settings
}

output "manage_cua_driver" {
  description = "Whether cua-driver resources are active."
  value       = local.manage_cua_driver
}
