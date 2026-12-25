locals {
  groups_spec     = jsondecode(file("${var.repo_root}/win/runner/groups.json"))
  group_defaults  = local.groups_spec.groups[var.group].tools
  effective_tools = merge(local.group_defaults, var.tools)

  # Validate requires dependencies defined in win/runner/groups.json.
  requires_map = try(local.groups_spec.requires, {})
  missing_requires = flatten([
    for tool_name, deps in local.requires_map : [
      for dep in deps : "${tool_name} requires ${dep}"
      if try(local.effective_tools[tool_name], false) && !try(local.effective_tools[dep], false)
    ]
  ])

  # Phase 1 strangler pilot flags: enabled only when the host explicitly opts the step into pilot_steps
  # AND the corresponding tool switch is true in effective_tools.
  manage_orca_settings = contains(var.pilot_steps, "orca-settings") && try(local.effective_tools["windowsOrca"], false)
  manage_cua_driver    = contains(var.pilot_steps, "cua-driver") && try(local.effective_tools["windowsCuaDriver"], false)

  cua_driver_install_dir = "${var.local_app_data}\\Programs\\cua-driver"
  cua_driver_zip_url = (
    var.cua_driver_url != ""
    ? var.cua_driver_url
    : "https://github.com/trycua/cua/releases/download/cua-driver-rs-v${var.cua_driver_version}/cua-driver-rs-${var.cua_driver_version}-windows-x86_64-binary.zip"
  )

  # List of step IDs delegated from win/runner to OpenTofu (prevents dual management).
  managed_step_ids = sort(tolist(var.pilot_steps))

  # Capability Manifest YAML (UTF-8 without BOM, LF) for cua-driver pilot.
  cua_driver_manifest_yaml = join("\n", [
    "# Managed by dotfiles OpenTofu module (win/tofu/modules/base)",
    "version: 3",
    "expires_after: 1h",
    "idle_timeout: 10m",
    "resources:",
    "  desktop:",
    "    display: true",
    "  apps:",
    "    - bundle_id: \"windows.immersivecontrolpanel_cw5n1h2txyewy!Microsoft.Windows.ImmersiveControlPanel\"",
    "      launch: true",
    "      windows: all",
    "      terminate: deny",
    "    - executable: \"C:\\\\Windows\\\\ImmersiveControlPanel\\\\SystemSettings.exe\"",
    "      launch: false",
    "      windows: all",
    "      terminate: deny",
    "    - executable: \"C:\\\\Windows\\\\System32\\\\ApplicationFrameHost.exe\"",
    "      launch: false",
    "      windows: all",
    "      terminate: deny",
    "allow:",
    "  tools:",
    "    - start_session",
    "    - get_session",
    "    - end_session",
    "    - check_permissions",
    "    - list_apps",
    "    - list_windows",
    "    - get_window_state",
    "    - verify_state",
    "    - launch_app",
    "    - bring_to_front",
    "    - click",
    "    - set_value",
    "    - press_key",
    "    - hotkey",
    "    - scroll",
    "deny:",
    "  tools:",
    "    - kill_app",
    "    - clipboard_read",
    "    - clipboard_write",
    "    - get_desktop_state",
    "    - run_script",
    "    - set_config",
    ""
  ])
}
