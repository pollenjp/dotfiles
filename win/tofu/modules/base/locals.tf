locals {
  groups_spec     = jsondecode(file("${var.repo_root}/win/runner/groups.json"))
  group_defaults  = local.groups_spec.groups[var.group].tools
  effective_tools = merge(local.group_defaults, var.tools)

  unknown_tool_switches = sort(tolist(setsubtract(
    toset(keys(var.tools)),
    toset(keys(local.group_defaults)),
  )))

  # Validate requires / requiresAny dependencies defined in win/runner/groups.json.
  requires_map = try(local.groups_spec.requires, {})
  missing_requires = flatten([
    for tool_name, deps in local.requires_map : [
      for dep in deps : "${tool_name} requires ${dep}"
      if try(local.effective_tools[tool_name], false) && !try(local.effective_tools[dep], false)
    ]
  ])

  requires_any_map = try(local.groups_spec.requiresAny, {})
  missing_requires_any = flatten([
    for tool_name, rules in local.requires_any_map : [
      for rule in rules : "${tool_name} requires any of [${join(", ", rule.tools)}]"
      if try(local.effective_tools[tool_name], false) && !anytrue([
        for candidate in rule.tools : try(local.effective_tools[candidate], false)
      ])
    ]
  ])

  all_missing_requires = concat(local.missing_requires, local.missing_requires_any)

  # Supported strangler pilot step IDs (1:1 with win/runner StepInfo::id).
  # dotfiles-ref.LINT.IfChange(supported-pilot-steps)
  supported_pilot_steps = [
    "aws-cli",
    "claude-t3",
    "claude-tokens",
    "cua-driver",
    "discord",
    "fzf",
    "gemini-desktop",
    "ghq",
    "github-tokens",
    "glab",
    "line",
    "mise",
    "mise-shims-path",
    "notion-app",
    "ntn",
    "orca-cli-path",
    "orca-settings",
    "pr-assignee",
    "slack",
    "starship",
    "treesize",
  ]
  # dotfiles-ref.LINT.ThenChange(win/runner/src/steps/tofu.rs:supported-pilot-steps)

  supported_pilot_steps_set = toset(local.supported_pilot_steps)
  unknown_pilot_steps       = sort(tolist(setsubtract(var.pilot_steps, local.supported_pilot_steps_set)))

  # Gate conditions matching win/runner StepInfo::gate 100%.
  step_gates = {
    "orca-settings"   = try(local.effective_tools["windowsOrca"], false)
    "mise-shims-path" = true
    "orca-cli-path"   = try(local.effective_tools["windowsOrca"], false)
    "pr-assignee" = anytrue([
      for k in ["windowsClaudeCode", "windowsAgy", "windowsCodex", "privateSkills"] :
      try(local.effective_tools[k], false)
    ])
    "claude-tokens" = alltrue([
      for k in ["windowsClaudeAccounts", "windowsClaudeCode"] :
      try(local.effective_tools[k], false)
    ])
    "github-tokens"  = true
    "claude-t3"      = try(local.effective_tools["windowsClaudeCode"], false)
    "cua-driver"     = try(local.effective_tools["windowsCuaDriver"], false)
    "ntn"            = try(local.effective_tools["windowsNtn"], false)
    "ghq"            = true
    "fzf"            = true
    "starship"       = true
    "mise"           = true
    "glab"           = try(local.effective_tools["windowsGlab"], false)
    "aws-cli"        = try(local.effective_tools["windowsAwsCli"], false)
    "notion-app"     = try(local.effective_tools["windowsNotionApp"], false)
    "discord"        = try(local.effective_tools["windowsDiscord"], false)
    "slack"          = try(local.effective_tools["windowsSlack"], false)
    "gemini-desktop" = try(local.effective_tools["windowsGeminiDesktop"], false)
    "treesize"       = try(local.effective_tools["windowsTreeSize"], false)
    "line"           = try(local.effective_tools["windowsLine"], false)
  }

  # Per-step active flags: step is opted into pilot_steps AND its host Gate condition is satisfied.
  manage_orca_settings   = contains(var.pilot_steps, "orca-settings") && local.step_gates["orca-settings"]
  manage_mise_shims_path = contains(var.pilot_steps, "mise-shims-path") && local.step_gates["mise-shims-path"]
  manage_orca_cli_path   = contains(var.pilot_steps, "orca-cli-path") && local.step_gates["orca-cli-path"]
  manage_pr_assignee     = contains(var.pilot_steps, "pr-assignee") && local.step_gates["pr-assignee"]
  manage_claude_tokens   = contains(var.pilot_steps, "claude-tokens") && local.step_gates["claude-tokens"]
  manage_github_tokens   = contains(var.pilot_steps, "github-tokens") && local.step_gates["github-tokens"]
  manage_claude_t3       = contains(var.pilot_steps, "claude-t3") && local.step_gates["claude-t3"]
  manage_cua_driver      = contains(var.pilot_steps, "cua-driver") && local.step_gates["cua-driver"]

  # List of known step IDs delegated from win/runner to OpenTofu (prevents dual management).
  managed_step_ids = sort(tolist(setintersection(var.pilot_steps, local.supported_pilot_steps_set)))

  # Subset of managed_step_ids whose Gate condition is currently active on this host.
  active_pilot_steps = sort([
    for step_id in local.managed_step_ids : step_id
    if try(local.step_gates[step_id], false)
  ])

  # ---------------------------------------------------------------------------
  # Tier 1: PATH entries
  # ---------------------------------------------------------------------------
  mise_shims_entry = (
    var.mise_shims_dir != ""
    ? var.mise_shims_dir
    : "${var.local_app_data}\\mise\\shims"
  )
  orca_cli_entry = "${var.local_app_data}\\Programs\\orca\\resources\\bin"

  # ---------------------------------------------------------------------------
  # Tier 1: State / Configuration files
  # ---------------------------------------------------------------------------
  pr_assignee_json = "${jsonencode({ assignee = var.pr_assignee })}\n"

  claude_tokens_json = "${jsonencode({
    accounts = {
      for name, t in var.claude_tokens : name => {
        item  = t.item
        label = t.label != null ? t.label : name
      }
    }
  })}\n"

  github_tokens_json = "${jsonencode({
    hosts = {
      for host, t in var.github_tokens : host => {
        account = t.account
        item    = t.item
        label   = t.label != null ? t.label : lower(t.account)
      }
    }
  })}\n"

  claude_t3_files = local.manage_claude_t3 ? {
    "settings.json" = replace(file("${var.repo_root}/win/claude-code/t3/settings.json"), "\r\n", "\n")
    "CLAUDE.t3.md"  = replace(file("${var.repo_root}/win/claude-code/t3/CLAUDE.t3.md"), "\r\n", "\n")
  } : {}

  # ---------------------------------------------------------------------------
  # Tier 1: Cua Driver (single source of truth from Install-CuaDriver.ps1 & cua_driver.rs)
  # ---------------------------------------------------------------------------
  cua_driver_ps1            = file("${var.repo_root}/win/cua-driver/Install-CuaDriver.ps1")
  cua_driver_pinned_version = regex("\\[string\\]\\$Version\\s*=\\s*'([^']+)'", local.cua_driver_ps1)[0]
  cua_driver_effective_version = (
    var.cua_driver_version != ""
    ? var.cua_driver_version
    : local.cua_driver_pinned_version
  )
  cua_driver_effective_sha256 = (
    var.cua_driver_sha256 != ""
    ? var.cua_driver_sha256
    : regex("'${replace(local.cua_driver_effective_version, ".", "\\.")}'\\s*=\\s*'([0-9a-f]{64})'", local.cua_driver_ps1)[0]
  )
  cua_driver_install_dir = "${var.local_app_data}\\Programs\\cua-driver"
  cua_driver_zip_url = (
    var.cua_driver_url != ""
    ? var.cua_driver_url
    : "https://github.com/trycua/cua/releases/download/cua-driver-rs-v${local.cua_driver_effective_version}/cua-driver-rs-${local.cua_driver_effective_version}-windows-x86_64-binary.zip"
  )

  local_app_data_trimmed = trimsuffix(trimsuffix(var.local_app_data, "\\"), "/")
  local_app_data_is_win = (
    strcontains(var.local_app_data, "\\")
    || can(regex("^[A-Za-z]:", var.local_app_data))
  )
  native_sep = local.local_app_data_is_win ? "\\" : "/"

  cua_app_paths = {
    link_picker = join(local.native_sep, [local.local_app_data_trimmed, "Programs", "link-picker", "link-picker.exe"])
    orca        = join(local.native_sep, [local.local_app_data_trimmed, "Programs", "orca", "Orca.exe"])
    t3          = join(local.native_sep, [local.local_app_data_trimmed, "Programs", "T3 Code", "T3 Code.exe"])
    t3_beta     = join(local.native_sep, [local.local_app_data_trimmed, "Programs", "T3 Code (Beta)", "T3 Code (Beta).exe"])
    onedrive    = join(local.native_sep, [local.local_app_data_trimmed, "Microsoft", "OneDrive", "OneDrive.exe"])
  }

  cua_app_paths_yaml = {
    for k, p in local.cua_app_paths :
    k => "\"${replace(replace(p, "\\", "\\\\"), "\"", "\\\"")}\""
  }

  # Capability Manifest YAML (UTF-8 without BOM, LF) kept identical to win/runner/src/steps/cua_driver.rs.
  # dotfiles-ref.LINT.IfChange(cua-driver-manifest-yaml)
  cua_driver_manifest_yaml = join("\n", [
    "# dotfiles が生成する Cua Driver Capability Manifest (UTF-8 BOM なし・LF)",
    "# 手で編集しないこと (再生成: dotfiles apply --steps cua-driver)",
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
    "    - bundle_id: \"Claude_pzs8sxrjxfjjc!Claude\"",
    "      launch: true",
    "      windows: all",
    "      terminate: deny",
    "    - executable: ${local.cua_app_paths_yaml.link_picker}",
    "      launch: true",
    "      windows: all",
    "      terminate: deny",
    "    - executable: ${local.cua_app_paths_yaml.orca}",
    "      launch: true",
    "      windows: all",
    "      terminate: deny",
    "    - executable: ${local.cua_app_paths_yaml.t3}",
    "      launch: true",
    "      windows: all",
    "      terminate: deny",
    "    - executable: ${local.cua_app_paths_yaml.t3_beta}",
    "      launch: true",
    "      windows: all",
    "      terminate: deny",
    "    - executable: ${local.cua_app_paths_yaml.onedrive}",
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
    "    - double_click",
    "    - right_click",
    "    - invoke_menu",
    "    - set_value",
    "    - type_text",
    "    - press_key",
    "    - hotkey",
    "    - scroll",
    "    - run_steps",
    "deny:",
    "  tools:",
    "    - kill_app",
    "    - clipboard_read",
    "    - clipboard_write",
    "    - get_desktop_state",
    "    - run_script",
    "    - set_config",
    "    - install_extension",
    "    - page",
    "    - get_browser_state",
    "    - browser_prepare",
    "    - browser_navigate",
    "    - browser_click",
    "    - browser_type",
    "    - browser_select",
    "    - browser_dialog",
    "    - browser_set_input_files",
    "    - browser_download",
    "    - browser_pointer",
    "    - browser_motion_policy",
    "    - start_recording",
    "    - stop_recording",
    "    - zoom",
    "    - parse_visual_regions",
    "",
  ])
  # dotfiles-ref.LINT.ThenChange(win/runner/src/steps/cua_driver.rs:cua-driver-manifest-yaml)

  # ---------------------------------------------------------------------------
  # Tier 2: user-scope / portable winget packages
  # Pinned versions are read directly from win/*/Install-*.ps1 to prevent dual maintenance.
  # ---------------------------------------------------------------------------
  pinned_winget_scripts = {
    "ntn"      = "win/ntn/Install-Ntn.ps1"
    "ghq"      = "win/ghq/Install-Ghq.ps1"
    "fzf"      = "win/fzf/Install-Fzf.ps1"
    "starship" = "win/starship/Install-Starship.ps1"
    "mise"     = "win/mise/Install-Mise.ps1"
    "glab"     = "win/glab/Install-Glab.ps1"
    "aws-cli"  = "win/aws-cli/Install-AwsCli.ps1"
  }

  pinned_winget_versions = {
    for step_id, rel in local.pinned_winget_scripts :
    step_id => regex("\\[string\\]\\$Version\\s*=\\s*'([^']+)'", file("${var.repo_root}/${rel}"))[0]
  }

  winget_package_specs = {
    # Pinned user-scope / portable CLI tools (Policy::Sync in win/runner/src/steps/ps1.rs)
    "ntn" = {
      package_id = "Notion.ntn"
      version    = local.pinned_winget_versions["ntn"]
      source     = "winget"
      scope      = "user"
    }
    "ghq" = {
      package_id = "x-motemen.ghq"
      version    = local.pinned_winget_versions["ghq"]
      source     = "winget"
      scope      = "user"
    }
    "fzf" = {
      package_id = "junegunn.fzf"
      version    = local.pinned_winget_versions["fzf"]
      source     = "winget"
      scope      = "user"
    }
    "starship" = {
      package_id = "Starship.Starship"
      version    = local.pinned_winget_versions["starship"]
      source     = "winget"
      scope      = "user"
    }
    "mise" = {
      package_id = "jdx.mise"
      version    = local.pinned_winget_versions["mise"]
      source     = "winget"
      scope      = "user"
    }
    "glab" = {
      package_id = "GLab.GLab"
      version    = local.pinned_winget_versions["glab"]
      source     = "winget"
      scope      = "user"
    }
    "aws-cli" = {
      package_id = "Amazon.AWSCLI"
      version    = local.pinned_winget_versions["aws-cli"]
      source     = "winget"
      scope      = "user"
    }

    # Unpinned user-scope applications (Install-WingetApp.ps1 without --scope in win/runner/src/steps/ensure.rs)
    "notion-app" = {
      package_id = "Notion.Notion"
      version    = null
      source     = "winget"
      scope      = ""
    }
    "discord" = {
      package_id = "Discord.Discord"
      version    = null
      source     = "winget"
      scope      = ""
    }
    "slack" = {
      package_id = "SlackTechnologies.Slack"
      version    = null
      source     = "winget"
      scope      = ""
    }
    "gemini-desktop" = {
      package_id = "Google.GeminiDesktop"
      version    = null
      source     = "winget"
      scope      = ""
    }
    "treesize" = {
      package_id = "JAMSoftware.TreeSize.Free"
      version    = null
      source     = "winget"
      scope      = ""
    }
    "line" = {
      package_id = "XPFCC4CD725961"
      version    = null
      source     = "msstore"
      scope      = ""
    }
  }

  active_winget_packages = {
    for step_id, spec in local.winget_package_specs :
    step_id => spec
    if contains(var.pilot_steps, step_id) && local.step_gates[step_id]
  }
}
