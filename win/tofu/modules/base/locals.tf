locals {
  groups_spec     = jsondecode(file("${var.repo_root}/win/runner/groups.json"))
  win_pins        = jsondecode(file("${var.repo_root}/win/pins.json")).tools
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

  # Supported strangler pilot step IDs (1:1 with win/runner StepInfo::id, sorted ascending).
  # dotfiles-ref.LINT.IfChange(supported-pilot-steps)
  supported_pilot_steps = [
    "agy",
    "agy-keybindings",
    "agy-op-reason-skill",
    "alt-tab",
    "ask-reason",
    "aws-cli",
    "cc-pages",
    "claude-env",
    "claude-footer-links",
    "claude-model-settings",
    "claude-statusline",
    "claude-t3",
    "claude-tokens",
    "codex-op-reason-skill",
    "cua-driver",
    "discord",
    "fzf",
    "gcloud",
    "gemini-desktop",
    "ghq",
    "github-tokens",
    "glab",
    "hc-core-at-logon",
    "herdr-app-keys",
    "herdr-app-mods",
    "international",
    "line",
    "link-picker",
    "mise",
    "mise-shims-path",
    "mupdf",
    "notion",
    "notion-app",
    "ntn",
    "op-cli",
    "op-reason-skill",
    "orca",
    "orca-cli-path",
    "orca-settings",
    "pjpd",
    "pr-assignee",
    "privacy-user",
    "slack",
    "starship",
    "t3-code",
    "t3-code-settings",
    "terminal",
    "thorium",
    "treesize",
  ]
  # dotfiles-ref.LINT.ThenChange(win/runner/src/steps/tofu.rs:supported-pilot-steps, win/tofu/e2e/internal/config/config.go:supported-pilot-steps)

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
    "github-tokens"         = true
    "claude-t3"             = try(local.effective_tools["windowsClaudeCode"], false)
    "cua-driver"            = try(local.effective_tools["windowsCuaDriver"], false)
    "ntn"                   = try(local.effective_tools["windowsNtn"], false)
    "ghq"                   = true
    "fzf"                   = true
    "starship"              = true
    "mise"                  = true
    "glab"                  = try(local.effective_tools["windowsGlab"], false)
    "aws-cli"               = try(local.effective_tools["windowsAwsCli"], false)
    "notion-app"            = try(local.effective_tools["windowsNotionApp"], false)
    "discord"               = try(local.effective_tools["windowsDiscord"], false)
    "slack"                 = try(local.effective_tools["windowsSlack"], false)
    "gemini-desktop"        = try(local.effective_tools["windowsGeminiDesktop"], false)
    "treesize"              = try(local.effective_tools["windowsTreeSize"], false)
    "line"                  = try(local.effective_tools["windowsLine"], false)
    "agy"                   = try(local.effective_tools["windowsAgy"], false)
    "t3-code"               = try(local.effective_tools["windowsT3Code"], false)
    "thorium"               = try(local.effective_tools["windowsThorium"], false)
    "orca"                  = try(local.effective_tools["windowsOrca"], false)
    "terminal"              = true
    "t3-code-settings"      = try(local.effective_tools["windowsT3Code"], false)
    "herdr-app-keys"        = try(local.effective_tools["windowsHerdr"], false)
    "herdr-app-mods"        = try(local.effective_tools["windowsHerdr"], false)
    "agy-keybindings"       = try(local.effective_tools["windowsAgy"], false)
    "claude-env"            = try(local.effective_tools["windowsClaudeCode"], false)
    "claude-model-settings" = try(local.effective_tools["windowsClaudeCode"], false)
    "claude-footer-links"   = try(local.effective_tools["windowsClaudeCode"], false)
    "claude-statusline"     = try(local.effective_tools["windowsClaudeCode"], false)
    "notion" = anytrue([
      for k in ["windowsClaudeCode", "windowsAgy", "windowsCodex", "privateSkills"] :
      try(local.effective_tools[k], false)
    ])
    "op-cli"           = try(local.effective_tools["onePassword"], false)
    "hc-core-at-logon" = true
    "mupdf"            = try(local.effective_tools["windowsMupdf"], false)
    "gcloud"           = try(local.effective_tools["windowsGcloud"], false)
    "ask-reason"       = try(local.effective_tools["windowsAskReason"], false)
    "link-picker"      = try(local.effective_tools["windowsLinkPicker"], false)
    "pjpd"             = try(local.effective_tools["windowsPjpd"], false)
    "alt-tab"          = true
    "privacy-user"     = try(local.effective_tools["windowsPrivacy"], false)
    "international"    = true
    "cc-pages"         = try(local.effective_tools["windowsCcPages"], false)
    "op-reason-skill" = alltrue([
      for k in ["onePassword", "windowsClaudeCode"] :
      try(local.effective_tools[k], false)
    ])
    "agy-op-reason-skill" = alltrue([
      for k in ["onePassword", "windowsAgy"] :
      try(local.effective_tools[k], false)
    ])
    "codex-op-reason-skill" = alltrue([
      for k in ["onePassword", "windowsCodex"] :
      try(local.effective_tools[k], false)
    ])
  }

  # Per-step active flags: step is opted into pilot_steps AND its host Gate condition is satisfied.
  manage_orca_settings         = contains(var.pilot_steps, "orca-settings") && local.step_gates["orca-settings"]
  manage_mise_shims_path       = contains(var.pilot_steps, "mise-shims-path") && local.step_gates["mise-shims-path"]
  manage_orca_cli_path         = contains(var.pilot_steps, "orca-cli-path") && local.step_gates["orca-cli-path"]
  manage_pr_assignee           = contains(var.pilot_steps, "pr-assignee") && local.step_gates["pr-assignee"]
  manage_claude_tokens         = contains(var.pilot_steps, "claude-tokens") && local.step_gates["claude-tokens"]
  manage_github_tokens         = contains(var.pilot_steps, "github-tokens") && local.step_gates["github-tokens"]
  manage_claude_t3             = contains(var.pilot_steps, "claude-t3") && local.step_gates["claude-t3"]
  manage_cua_driver            = contains(var.pilot_steps, "cua-driver") && local.step_gates["cua-driver"]
  manage_terminal              = contains(var.pilot_steps, "terminal") && local.step_gates["terminal"]
  manage_t3_code_settings      = contains(var.pilot_steps, "t3-code-settings") && local.step_gates["t3-code-settings"]
  manage_herdr_app_keys        = contains(var.pilot_steps, "herdr-app-keys") && local.step_gates["herdr-app-keys"]
  manage_herdr_app_mods        = contains(var.pilot_steps, "herdr-app-mods") && local.step_gates["herdr-app-mods"]
  manage_agy_keybindings       = contains(var.pilot_steps, "agy-keybindings") && local.step_gates["agy-keybindings"]
  manage_claude_env            = contains(var.pilot_steps, "claude-env") && local.step_gates["claude-env"]
  manage_claude_model_settings = contains(var.pilot_steps, "claude-model-settings") && local.step_gates["claude-model-settings"]
  manage_claude_footer_links   = contains(var.pilot_steps, "claude-footer-links") && local.step_gates["claude-footer-links"]
  manage_claude_statusline     = contains(var.pilot_steps, "claude-statusline") && local.step_gates["claude-statusline"]
  manage_claude_settings       = local.manage_claude_env || local.manage_claude_model_settings || local.manage_claude_footer_links || local.manage_claude_statusline
  manage_notion                = contains(var.pilot_steps, "notion") && local.step_gates["notion"]
  manage_hc_core_at_logon      = contains(var.pilot_steps, "hc-core-at-logon") && local.step_gates["hc-core-at-logon"]
  manage_mupdf                 = contains(var.pilot_steps, "mupdf") && local.step_gates["mupdf"]
  manage_gcloud                = contains(var.pilot_steps, "gcloud") && local.step_gates["gcloud"]
  manage_ask_reason            = contains(var.pilot_steps, "ask-reason") && local.step_gates["ask-reason"]
  manage_link_picker           = contains(var.pilot_steps, "link-picker") && local.step_gates["link-picker"]
  manage_pjpd                  = contains(var.pilot_steps, "pjpd") && local.step_gates["pjpd"]
  manage_alt_tab               = contains(var.pilot_steps, "alt-tab") && local.step_gates["alt-tab"]
  manage_privacy_user          = contains(var.pilot_steps, "privacy-user") && local.step_gates["privacy-user"]
  manage_international         = contains(var.pilot_steps, "international") && local.step_gates["international"]
  manage_cc_pages              = contains(var.pilot_steps, "cc-pages") && local.step_gates["cc-pages"]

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

  herdr_app_home = (
    var.herdr_app_home != ""
    ? var.herdr_app_home
    : "${var.user_profile}\\.config\\herdr-app"
  )

  # ---------------------------------------------------------------------------
  # Tier 1: State / Configuration files
  # ---------------------------------------------------------------------------
  pr_assignee_json = "${jsonencode({ assignee = var.pr_assignee })}\n"

  notion_json = "${jsonencode({
    override = var.notion_override
    profile  = var.notion_profile
    routes   = var.notion_routes
  })}\n"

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
  # Tier 1: JSON partial merges (terminal / herdr-app-keys / t3-code-settings / agy-keybindings / claude-*)
  # ---------------------------------------------------------------------------
  terminal_settings_path = "${var.local_app_data}\\Packages\\Microsoft.WindowsTerminal_8wekyb3d8bbwe\\LocalState\\settings.json"
  terminal_managed_json  = replace(file("${var.repo_root}/win/windows-terminal/managed.json"), "\r\n", "\n")

  herdr_app_keys_path         = "${local.herdr_app_home}\\keys.json"
  herdr_app_keys_managed_json = replace(file("${var.repo_root}/win/herdr-app/keys.json"), "\r\n", "\n")

  agy_keybindings_path = "${var.user_profile}\\.gemini\\antigravity-cli\\keybindings.json"
  # dotfiles-ref.LINT.IfChange(agy-keybindings)
  agy_keybindings_managed_json = jsonencode({
    "prompt.submit_alternate" = ["ctrl+enter", "alt+m"]
  })
  # dotfiles-ref.LINT.ThenChange(win/runner/src/steps/agy_keybindings.rs:agy-keybindings)

  t3_code_managed = jsondecode(file("${var.repo_root}/nix/files/t3-code/managed-settings.json"))
  t3_settings_file_arg = (
    can(regex("\\s", "${var.user_profile}\\.claude\\t3\\settings.json"))
    ? "\"${var.user_profile}\\.claude\\t3\\settings.json\""
    : "${var.user_profile}\\.claude\\t3\\settings.json"
  )
  t3_prompt_file_arg = (
    can(regex("\\s", "${var.user_profile}\\.claude\\t3\\CLAUDE.t3.md"))
    ? "\"${var.user_profile}\\.claude\\t3\\CLAUDE.t3.md\""
    : "${var.user_profile}\\.claude\\t3\\CLAUDE.t3.md"
  )
  t3_code_launch_args = "--settings ${local.t3_settings_file_arg} --append-system-prompt-file ${local.t3_prompt_file_arg}"

  t3_code_claude_config = merge(
    {
      homePath = local.t3_code_managed.claudeAgent.homePath
    },
    try(local.effective_tools["windowsClaudeCode"], false) ? {
      launchArgs = local.t3_code_launch_args
    } : {},
  )

  t3_code_claude_agent = merge(
    {
      driver = local.t3_code_managed.claudeAgent.driver
      config = local.t3_code_claude_config
    },
    var.t3_clear_claude_entrypoint ? {
      environment = [local.t3_code_managed.entrypointEnvironment]
    } : {},
  )

  t3_code_settings_managed_json = jsonencode({
    providerInstances = {
      claudeAgent = local.t3_code_claude_agent
    }
    defaultModelSelection = local.t3_code_managed.defaultModelSelection
    defaultThreadEnvMode  = local.t3_code_managed.defaultThreadEnvMode
  })

  # Claude Code settings.json env keys (kept identical to win/runner/src/steps/claude_env.rs).
  # dotfiles-ref.LINT.IfChange(claude-env-vars)
  claude_env_git_config = [
    { key = "commit.gpgsign", value = "false" },
    { key = "tag.gpgsign", value = "false" },
    { key = "url.https://github.com/.insteadOf", value = "git@github.com:" },
    { key = "url.https://github.com/.insteadOf", value = "ssh://git@github.com/" },
    { key = "credential.https://github.com.helper", value = "!gh auth git-credential" },
  ]

  claude_env_static_vars = {
    CLAUDE_CODE_PLUGIN_PREFER_HTTPS = "1"
    CLAUDE_CODE_SEND_FEEDBACK       = "0"
    DISABLE_FEEDBACK_COMMAND        = "1"
    DISABLE_AUTOUPDATER             = "1"
    DISABLE_INSTALLATION_CHECKS     = "1"
    FORCE_AUTOUPDATE_PLUGINS        = "1"
    GCM_INTERACTIVE                 = "never"
    CLAUDE_CODE_USE_POWERSHELL_TOOL = "1"
  }
  # dotfiles-ref.LINT.ThenChange(win/runner/src/steps/claude_env.rs:claude-env-vars)

  claude_env_git_entries = merge(
    {
      GIT_CONFIG_COUNT = tostring(length(local.claude_env_git_config))
    },
    {
      for idx, pair in local.claude_env_git_config :
      "GIT_CONFIG_KEY_${idx}" => pair.key
    },
    {
      for idx, pair in local.claude_env_git_config :
      "GIT_CONFIG_VALUE_${idx}" => pair.value
    },
  )

  claude_env_obj = {
    env = merge(
      local.claude_env_git_entries,
      local.claude_env_static_vars,
      var.pr_assignee != null ? { PJP_PR_ASSIGNEE = var.pr_assignee } : {},
    )
  }

  claude_model_settings_obj = {
    modelSettings = jsondecode(file("${var.repo_root}/nix/files/claude/model-settings.json"))
  }

  claude_footer_links_port = coalesce(var.cc_pages_port, 7777)
  claude_footer_links_obj = {
    footerLinksRegexes = jsondecode(replace(
      file("${var.repo_root}/nix/files/claude/footer-links.json"),
      "@ccPagesPort@",
      tostring(local.claude_footer_links_port),
    ))
  }

  # dotfiles-ref.LINT.IfChange(claude-statusline-command)
  claude_statusline_command = "~/.claude/hooks/dotfiles-claude.exe claude-statusline${var.cc_pages_port != null ? " --cc-pages-port ${var.cc_pages_port}" : ""}"
  # dotfiles-ref.LINT.ThenChange(win/runner/src/steps/claude_statusline.rs:claude-statusline-command)

  claude_statusline_obj = {
    statusLine = {
      type    = "command"
      command = local.claude_statusline_command
    }
  }

  claude_settings_managed_json = jsonencode(merge(
    local.manage_claude_env ? local.claude_env_obj : {},
    local.manage_claude_model_settings ? local.claude_model_settings_obj : {},
    local.manage_claude_footer_links ? local.claude_footer_links_obj : {},
    local.manage_claude_statusline ? local.claude_statusline_obj : {},
  ))

  # ---------------------------------------------------------------------------
  # Tier 1: HKCU registry settings (alt-tab / privacy-user / international)
  # ---------------------------------------------------------------------------
  privacy_user_registry_values = local.manage_privacy_user ? {
    inking_typing = {
      key_path   = "Software\\Microsoft\\Input\\TIPC"
      value_name = "Enabled"
      value_type = "REG_DWORD"
      value      = "0"
    }
    tailored_experiences = {
      key_path   = "Software\\Microsoft\\Windows\\CurrentVersion\\Privacy"
      value_name = "TailoredExperiencesWithDiagnosticDataEnabled"
      value_type = "REG_DWORD"
      value      = "0"
    }
    advertising_id = {
      key_path   = "Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo"
      value_name = "Enabled"
      value_type = "REG_DWORD"
      value      = "0"
    }
    online_speech = {
      key_path   = "Software\\Microsoft\\Speech_OneCore\\Settings\\OnlineSpeechPrivacy"
      value_name = "HasAccepted"
      value_type = "REG_DWORD"
      value      = "0"
    }
  } : {}

  international_managed = jsondecode(file("${var.repo_root}/win/international/managed.json"))
  international_registry_values = local.manage_international ? {
    for name, val in local.international_managed : name => tostring(val)
  } : {}

  # ---------------------------------------------------------------------------
  # Tier 1: Cua Driver (single source of truth from win/pins.json & cua_driver.rs)
  # ---------------------------------------------------------------------------
  cua_driver_pin            = local.win_pins["cua-driver"]
  cua_driver_pinned_version = local.cua_driver_pin.version
  cua_driver_effective_version = (
    var.cua_driver_version != ""
    ? var.cua_driver_version
    : local.cua_driver_pinned_version
  )
  cua_driver_effective_sha256 = (
    var.cua_driver_sha256 != ""
    ? var.cua_driver_sha256
    : local.cua_driver_pin.releases[local.cua_driver_effective_version].zip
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
  # Tier 1/2: cc-pages (Release binary + user PATH + optional config.toml + scheduled task)
  # ---------------------------------------------------------------------------
  cc_pages_pin            = local.win_pins["cc-pages"]
  cc_pages_pinned_version = local.cc_pages_pin.version
  cc_pages_effective_version = (
    var.cc_pages_version != ""
    ? var.cc_pages_version
    : local.cc_pages_pinned_version
  )
  cc_pages_effective_sha256 = (
    var.cc_pages_sha256 != ""
    ? var.cc_pages_sha256
    : local.cc_pages_pin.releases[local.cc_pages_effective_version][var.cc_pages_arch]
  )
  cc_pages_install_dir = "${var.local_app_data}\\dotfiles\\bin"
  # dotfiles-ref.LINT.IfChange(cc-pages-task-description)
  cc_pages_task_description = "cc-pages serve (dotfiles の runner の手順 cc-pages が置く。win/README.md の「cc-pages」)"
  # dotfiles-ref.LINT.ThenChange(win/runner/src/steps/cc_pages.rs:cc-pages-task-description)
  cc_pages_zip_url = (
    var.cc_pages_url != ""
    ? var.cc_pages_url
    : "https://github.com/pollenjp/cc-pages/releases/download/v${local.cc_pages_effective_version}/cc-pages-windows-${var.cc_pages_arch}.zip"
  )

  # ---------------------------------------------------------------------------
  # Tier 2: Scheduled task (hc-core-at-logon)
  # ---------------------------------------------------------------------------
  # dotfiles-ref.LINT.IfChange(hc-core-at-logon-task-description)
  hc_core_at_logon_task_description = "ログオンのときに hc の core を起こす (dotfiles の runner の手順 hc-core-at-logon が置く。win/README.md の「ログオンのときに hc の core を起こす」)"
  # dotfiles-ref.LINT.ThenChange(win/runner/src/steps/hc_core_at_logon.rs:hc-core-at-logon-task-description)

  # ---------------------------------------------------------------------------
  # Tier 2: MuPDF (mutool) (single source of truth from win/pins.json)
  # ---------------------------------------------------------------------------
  mupdf_pin            = local.win_pins["mupdf"]
  mupdf_pinned_version = local.mupdf_pin.version
  mupdf_effective_version = (
    var.mupdf_version != ""
    ? var.mupdf_version
    : local.mupdf_pinned_version
  )
  mupdf_effective_sha256 = (
    var.mupdf_sha256 != ""
    ? var.mupdf_sha256
    : local.mupdf_pin.releases[local.mupdf_effective_version].zip
  )
  mupdf_install_dir  = "${var.local_app_data}\\Programs\\mupdf"
  mupdf_strip_prefix = "mupdf-${local.mupdf_effective_version}-windows"
  mupdf_zip_url = (
    var.mupdf_url != ""
    ? var.mupdf_url
    : "https://mupdf.com/downloads/archive/mupdf-${local.mupdf_effective_version}-windows.zip"
  )

  # ---------------------------------------------------------------------------
  # Tier 2: Google Cloud CLI (gcloud) (single source of truth from win/pins.json)
  # ---------------------------------------------------------------------------
  gcloud_pin            = local.win_pins["gcloud"]
  gcloud_pinned_version = local.gcloud_pin.version
  gcloud_effective_version = (
    var.gcloud_version != ""
    ? var.gcloud_version
    : local.gcloud_pinned_version
  )
  gcloud_effective_sha256 = (
    var.gcloud_sha256 != ""
    ? var.gcloud_sha256
    : local.gcloud_pin.releases[local.gcloud_effective_version].zip
  )
  gcloud_install_dir  = "${var.local_app_data}\\Programs\\google-cloud-sdk"
  gcloud_strip_prefix = "google-cloud-sdk"
  gcloud_zip_url = (
    var.gcloud_url != ""
    ? var.gcloud_url
    : "https://storage.googleapis.com/cloud-sdk-release/google-cloud-sdk-${local.gcloud_effective_version}-windows-x86_64-bundled-python.zip"
  )

  # ---------------------------------------------------------------------------
  # Tier 2: per-user MSI packages (ask-reason / link-picker / pjpd) from win/pins.json
  # ---------------------------------------------------------------------------
  ask_reason_pin     = local.win_pins["ask-reason"]
  ask_reason_version = local.ask_reason_pin.version
  ask_reason_sha256  = local.ask_reason_pin.releases[local.ask_reason_version].msi
  ask_reason_url     = "https://github.com/pollenjp/ask-reason/releases/download/v${local.ask_reason_version}/ask-reason-windows.msi"
  ask_reason_install_args = [
    "INSTALLFOLDER=${var.local_app_data}\\Programs\\ask-reason",
    "ADDLOCAL=Core,PathExe,StartMenuShortcut",
  ]

  link_picker_pin          = local.win_pins["link-picker"]
  link_picker_version      = local.link_picker_pin.version
  link_picker_sha256       = local.link_picker_pin.releases[local.link_picker_version].msi
  link_picker_product_code = try(local.link_picker_pin.releases[local.link_picker_version].product_code, null)
  link_picker_url          = "https://github.com/pollenjp/link-picker/releases/download/v${local.link_picker_version}/link-picker-windows-x64.msi"
  link_picker_features = compact([
    "Core",
    "Registration",
    "StartMenuShortcut",
    var.link_picker_desktop_shortcut ? "DesktopShortcut" : "",
    var.link_picker_user_path ? "UserPath" : "",
  ])
  link_picker_install_args = [
    "INSTALLFOLDER=${var.local_app_data}\\Programs\\link-picker",
    "ADDLOCAL=${join(",", local.link_picker_features)}",
  ]

  pjpd_pin     = local.win_pins["pjpd"]
  pjpd_version = local.pjpd_pin.version
  pjpd_sha256  = local.pjpd_pin.releases[local.pjpd_version].msi
  pjpd_url     = "https://github.com/pollenjp/pjpd/releases/download/v${local.pjpd_version}/pjpd-windows-x86_64.msi"
  pjpd_features = compact([
    "Core",
    "PathExe",
    "StartMenuShortcut",
    var.pjpd_json_dispatcher ? "JsonDispatcher" : "",
  ])
  pjpd_install_args = [
    "INSTALLFOLDER=${var.local_app_data}\\Programs\\pJPD",
    "ADDLOCAL=${join(",", local.pjpd_features)}",
  ]

  # ---------------------------------------------------------------------------
  # Tier 2: Tool-bundled skills & directory deploys (op-reason-skill / herdr-app-mods)
  # ---------------------------------------------------------------------------
  op_reason_skill_source = "${var.local_app_data}\\Programs\\op-reason\\SKILL.md"
  op_reason_skill_roots = {
    "op-reason-skill"       = ".claude\\skills"
    "agy-op-reason-skill"   = ".gemini\\config\\skills"
    "codex-op-reason-skill" = ".codex\\skills"
  }
  active_op_reason_skills = {
    for step_id, skills_root in local.op_reason_skill_roots :
    step_id => skills_root
    if contains(var.pilot_steps, step_id) && local.step_gates[step_id]
  }

  # Non-hub herdr-app mods under win/herdr-app/mods/ (pjp-spaces is managed separately by herdr-app-pjp-spaces).
  herdr_app_mod_names = sort(distinct([
    for f in fileset("${var.repo_root}/win/herdr-app/mods", "*/*") :
    split("/", f)[0]
    if !startswith(split("/", f)[0], ".") && split("/", f)[0] != "pjp-spaces"
  ]))

  # ---------------------------------------------------------------------------
  # Tier 2: user-scope / portable winget packages
  # Pinned versions and package IDs are read directly from win/pins.json (SSOT).
  # ---------------------------------------------------------------------------
  pinned_winget_steps = [
    "ntn",
    "ghq",
    "fzf",
    "starship",
    "mise",
    "glab",
    "aws-cli",
  ]

  # Self-updating winget apps (version_policy = "at_least" allows in-app auto-updates >= pinned version).
  self_updating_winget_scopes = {
    "agy"     = "user"
    "t3-code" = "user"
    "thorium" = "user"
    "orca"    = ""
  }

  # Optional binary version probe commands for self-updating portable packages whose winget list
  # metadata stays on the initial version after in-place self-updates.
  self_updating_winget_version_commands = {
    "agy" = ["agy", "--version"]
  }

  winget_package_specs = merge(
    # Pinned user-scope / portable CLI tools (Policy::Sync in win/runner/src/steps/ps1.rs)
    {
      for step_id in local.pinned_winget_steps : step_id => {
        package_id      = local.win_pins[step_id].package_id
        version         = local.win_pins[step_id].version
        version_policy  = "exact"
        version_command = null
        source          = "winget"
        scope           = "user"
      }
    },
    # Self-updating pinned winget apps (Policy::Warn + >= version in win/runner/src/steps/ps1.rs)
    {
      for step_id, scope in local.self_updating_winget_scopes : step_id => {
        package_id      = local.win_pins[step_id].package_id
        version         = local.win_pins[step_id].version
        version_policy  = "at_least"
        version_command = lookup(local.self_updating_winget_version_commands, step_id, null)
        source          = "winget"
        scope           = scope
      }
    },
    # Unpinned user-scope applications (Install-WingetApp.ps1 without --scope in win/runner/src/steps/ensure.rs)
    {
      "notion-app" = {
        package_id      = "Notion.Notion"
        version         = null
        version_policy  = "exact"
        version_command = null
        source          = "winget"
        scope           = ""
      }
      "discord" = {
        package_id      = "Discord.Discord"
        version         = null
        version_policy  = "exact"
        version_command = null
        source          = "winget"
        scope           = ""
      }
      "slack" = {
        package_id      = "SlackTechnologies.Slack"
        version         = null
        version_policy  = "exact"
        version_command = null
        source          = "winget"
        scope           = ""
      }
      "gemini-desktop" = {
        package_id      = "Google.GeminiDesktop"
        version         = null
        version_policy  = "exact"
        version_command = null
        source          = "winget"
        scope           = ""
      }
      "treesize" = {
        package_id      = "JAMSoftware.TreeSize.Free"
        version         = null
        version_policy  = "exact"
        version_command = null
        source          = "winget"
        scope           = ""
      }
      "line" = {
        package_id      = "XPFCC4CD725961"
        version         = null
        version_policy  = "exact"
        version_command = null
        source          = "msstore"
        scope           = ""
      }
      "op-cli" = {
        package_id      = "AgileBits.1Password.CLI"
        version         = null
        version_policy  = "exact"
        version_command = null
        source          = "winget"
        scope           = ""
      }
    },
  )

  active_winget_packages = {
    for step_id, spec in local.winget_package_specs :
    step_id => spec
    if contains(var.pilot_steps, step_id) && local.step_gates[step_id]
  }
}
