output "group" {
  description = "Selected host setting group."
  value       = var.group
}

output "effective_tools" {
  description = "Resolved tool switches after merging groups.json defaults with host overrides."
  value       = local.effective_tools
}

output "supported_pilot_steps" {
  description = "Sorted list of all win/runner step IDs supported by this OpenTofu base module."
  value       = local.supported_pilot_steps
}

output "managed_step_ids" {
  description = "win/runner step IDs delegated to OpenTofu (skipped by legacy runner to prevent dual management)."
  value       = local.managed_step_ids
}

output "active_pilot_steps" {
  description = "Subset of managed_step_ids whose host Gate condition is currently active."
  value       = local.active_pilot_steps
}

output "manage_orca_settings" {
  description = "Whether orca-settings resources are active."
  value       = local.manage_orca_settings
}

output "manage_cua_driver" {
  description = "Whether cua-driver resources are active."
  value       = local.manage_cua_driver
}
