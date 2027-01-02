mock_provider "windotfiles" {}

variables {
  repo_root      = "../../../.."
  user_profile   = "C:\\Users\\example"
  local_app_data = "C:\\Users\\example\\AppData\\Local"
}

run "minimum_defaults_leave_pilots_inactive" {
  command = apply

  variables {
    group       = "minimum"
    pilot_steps = []
  }

  assert {
    condition     = output.effective_tools["cleanup"] == true
    error_message = "minimum グループで cleanup は true のはず"
  }

  assert {
    condition     = output.effective_tools["windowsCuaDriver"] == false
    error_message = "minimum グループで windowsCuaDriver は false のはず"
  }

  assert {
    condition     = output.effective_tools["windowsOneDriveRemoval"] == false
    error_message = "minimum グループで windowsOneDriveRemoval は false のはず"
  }

  assert {
    condition     = length(output.supported_pilot_steps) == 49
    error_message = "supported_pilot_steps は 49 件のはず"
  }

  assert {
    condition     = length(output.managed_step_ids) == 0 && length(output.active_pilot_steps) == 0
    error_message = "pilot_steps 空のとき managed_step_ids と active_pilot_steps は空のはず"
  }

  assert {
    condition     = output.manage_orca_settings == false && output.manage_cua_driver == false
    error_message = "pilot_steps 空のときパイロットリソースは作成されないはず"
  }

  assert {
    condition = (
      length(windotfiles_env_var.orca_telemetry_disabled) == 0
      && length(windotfiles_env_var.do_not_track) == 0
      && length(windotfiles_env_var.t3_code_telemetry_disabled) == 0
      && length(windotfiles_user_path.mise_shims_path) == 0
      && length(windotfiles_user_path.orca_cli_path) == 0
      && length(windotfiles_managed_file.pr_assignee) == 0
      && length(windotfiles_managed_file.notion) == 0
      && length(windotfiles_managed_file.claude_tokens) == 0
      && length(windotfiles_managed_file.github_tokens) == 0
      && length(windotfiles_managed_file.claude_t3) == 0
      && length(windotfiles_json_merge.terminal) == 0
      && length(windotfiles_json_merge.herdr_app_keys) == 0
      && length(windotfiles_json_merge.t3_code_settings) == 0
      && length(windotfiles_json_merge.agy_keybindings) == 0
      && length(windotfiles_json_merge.claude_settings) == 0
      && length(windotfiles_registry_value.alt_tab) == 0
      && length(windotfiles_registry_value.privacy_user) == 0
      && length(windotfiles_registry_value.international) == 0
      && length(windotfiles_release_binary.cua_driver) == 0
      && length(windotfiles_user_path.cua_driver) == 0
      && length(windotfiles_managed_file.cua_driver_manifest) == 0
      && length(windotfiles_release_binary.cc_pages) == 0
      && length(windotfiles_user_path.cc_pages) == 0
      && length(windotfiles_managed_file.cc_pages_config) == 0
      && length(windotfiles_scheduled_task.cc_pages) == 0
      && length(windotfiles_scheduled_task.hc_core_at_logon) == 0
      && length(windotfiles_release_binary.mupdf) == 0
      && length(windotfiles_user_path.mupdf) == 0
      && length(windotfiles_release_binary.gcloud) == 0
      && length(windotfiles_user_path.gcloud) == 0
      && length(windotfiles_winget_package.packages) == 0
      && length(windotfiles_msi_package.ask_reason) == 0
      && length(windotfiles_msi_package.link_picker) == 0
      && length(windotfiles_msi_package.pjpd) == 0
      && length(windotfiles_managed_file.op_reason_skill) == 0
      && length(windotfiles_skill_deploy.herdr_app_mods) == 0
    )
    error_message = "pilot_steps 空のときは全 10 種のリソースがすべて 0 件のはず"
  }
}

run "tier1_env_and_path_steps_when_enabled" {
  command = apply

  variables {
    group       = "minimum"
    tools       = { windowsOrca = true }
    pilot_steps = ["orca-settings", "mise-shims-path", "orca-cli-path"]
  }

  assert {
    condition     = output.manage_orca_settings == true
    error_message = "windowsOrca = true かつ pilot_steps に orca-settings があるため有効になるはず"
  }

  assert {
    condition = (
      length(windotfiles_env_var.orca_telemetry_disabled) == 1
      && windotfiles_env_var.orca_telemetry_disabled[0].name == "ORCA_TELEMETRY_DISABLED"
      && windotfiles_env_var.orca_telemetry_disabled[0].value == "1"
      && length(windotfiles_env_var.do_not_track) == 1
      && windotfiles_env_var.do_not_track[0].name == "DO_NOT_TRACK"
      && windotfiles_env_var.do_not_track[0].value == "1"
    )
    error_message = "orca-settings の 2 つの環境変数が値 \"1\" で作成されるはず"
  }

  assert {
    condition = (
      length(windotfiles_user_path.mise_shims_path) == 1
      && windotfiles_user_path.mise_shims_path[0].entry == "C:\\Users\\example\\AppData\\Local\\mise\\shims"
      && windotfiles_user_path.mise_shims_path[0].position == "prepend"
    )
    error_message = "mise-shims-path が prepend で既定 shims パスを作成されるはず"
  }

  assert {
    condition = (
      length(windotfiles_user_path.orca_cli_path) == 1
      && windotfiles_user_path.orca_cli_path[0].entry == "C:\\Users\\example\\AppData\\Local\\Programs\\orca\\resources\\bin"
      && windotfiles_user_path.orca_cli_path[0].position == "append"
    )
    error_message = "orca-cli-path が append で resources\\bin パスを作成されるはず"
  }

  assert {
    condition     = output.managed_step_ids == tolist(["mise-shims-path", "orca-cli-path", "orca-settings"])
    error_message = "managed_step_ids がソート済みで 3 件一致するはず"
  }

  assert {
    condition     = output.active_pilot_steps == tolist(["mise-shims-path", "orca-cli-path", "orca-settings"])
    error_message = "active_pilot_steps が 3 件すべて有効のはず"
  }
}

run "tier1_env_and_path_respect_gate_and_shims_override" {
  command = apply

  variables {
    group          = "minimum"
    mise_shims_dir = "D:\\tools\\mise\\shims"
    pilot_steps    = ["orca-settings", "mise-shims-path", "orca-cli-path"]
  }

  assert {
    condition     = output.managed_step_ids == tolist(["mise-shims-path", "orca-cli-path", "orca-settings"])
    error_message = "Gate が off でも runner 側の二重管理を防ぐため managed_step_ids には含まれるはず"
  }

  assert {
    condition     = output.active_pilot_steps == tolist(["mise-shims-path"])
    error_message = "minimum 既定では windowsOrca = false のため mise-shims-path のみ active になるはず"
  }

  assert {
    condition = (
      length(windotfiles_env_var.orca_telemetry_disabled) == 0
      && length(windotfiles_env_var.do_not_track) == 0
      && length(windotfiles_user_path.orca_cli_path) == 0
    )
    error_message = "windowsOrca = false のとき orca 関連リソースは 0 件のはず"
  }

  assert {
    condition     = windotfiles_user_path.mise_shims_path[0].entry == "D:\\tools\\mise\\shims"
    error_message = "mise_shims_dir 指定時は上書きパスが使われるはず"
  }
}

run "tier1_state_and_config_files_in_almost_group" {
  command = apply

  variables {
    group       = "almost"
    pilot_steps = ["pr-assignee", "claude-tokens", "github-tokens", "claude-t3"]
    pr_assignee = "alice"
    claude_tokens = {
      alt    = { item = "op://Vault/ClaudeAlt/credential" }
      custom = { item = "op://Vault/ClaudeCustom/credential", label = "custom-lbl" }
    }
    github_tokens = {
      "github.com" = { account = "BotUser", item = "op://Vault/GitHubPat/token" }
    }
  }

  assert {
    condition = (
      length(windotfiles_managed_file.pr_assignee) == 1
      && windotfiles_managed_file.pr_assignee[0].path == "C:\\Users\\example\\.local\\state\\dotfiles\\pr-assignee.json"
      && windotfiles_managed_file.pr_assignee[0].content == "{\"assignee\":\"alice\"}\n"
      && windotfiles_managed_file.pr_assignee[0].remove_empty_parent == true
    )
    error_message = "pr-assignee.json が期待パス・JSON 内容で生成されるはず"
  }

  assert {
    condition = (
      length(windotfiles_managed_file.claude_tokens) == 1
      && windotfiles_managed_file.claude_tokens[0].path == "C:\\Users\\example\\.local\\state\\dotfiles\\claude-tokens.json"
      && jsondecode(windotfiles_managed_file.claude_tokens[0].content).accounts.alt.label == "alt"
      && jsondecode(windotfiles_managed_file.claude_tokens[0].content).accounts.custom.label == "custom-lbl"
      && endswith(windotfiles_managed_file.claude_tokens[0].content, "\n")
    )
    error_message = "claude-tokens.json の既定 label 補完と明示 label が一致するはず"
  }

  assert {
    condition = (
      length(windotfiles_managed_file.github_tokens) == 1
      && windotfiles_managed_file.github_tokens[0].path == "C:\\Users\\example\\.local\\state\\dotfiles\\github-tokens.json"
      && jsondecode(windotfiles_managed_file.github_tokens[0].content).hosts["github.com"].account == "BotUser"
      && jsondecode(windotfiles_managed_file.github_tokens[0].content).hosts["github.com"].label == "botuser"
      && endswith(windotfiles_managed_file.github_tokens[0].content, "\n")
    )
    error_message = "github-tokens.json の既定 label が lower(account) になるはず"
  }

  assert {
    condition = (
      length(windotfiles_managed_file.claude_t3) == 2
      && windotfiles_managed_file.claude_t3["settings.json"].path == "C:\\Users\\example\\.claude\\t3\\settings.json"
      && windotfiles_managed_file.claude_t3["CLAUDE.t3.md"].path == "C:\\Users\\example\\.claude\\t3\\CLAUDE.t3.md"
      && !strcontains(windotfiles_managed_file.claude_t3["settings.json"].content, "\r\n")
      && !strcontains(windotfiles_managed_file.claude_t3["CLAUDE.t3.md"].content, "\r\n")
      && can(jsondecode(windotfiles_managed_file.claude_t3["settings.json"].content).skillOverrides)
    )
    error_message = "claude-t3 の 2 ファイルが LF 正規化済みで配置されるはず"
  }
}

run "tier1_state_files_gates_and_empty_defaults" {
  command = apply

  variables {
    group = "minimum"
    tools = {
      windowsCodex          = true
      windowsClaudeAccounts = true
    }
    pilot_steps = ["pr-assignee", "claude-tokens", "github-tokens", "claude-t3"]
  }

  assert {
    condition = (
      length(windotfiles_managed_file.pr_assignee) == 1
      && windotfiles_managed_file.pr_assignee[0].content == "{\"assignee\":null}\n"
    )
    error_message = "windowsCodex = true (AnyTool 成立) かつ pr_assignee 未指定なら {\"assignee\":null} になるはず"
  }

  assert {
    condition     = length(windotfiles_managed_file.claude_tokens) == 0
    error_message = "claude-tokens は windowsClaudeAccounts と windowsClaudeCode の両方 (AllTools) が true でないと 0 件のはず"
  }

  assert {
    condition     = length(windotfiles_managed_file.claude_t3) == 0
    error_message = "windowsClaudeCode = false のとき claude-t3 は 0 件のはず"
  }

  assert {
    condition = (
      length(windotfiles_managed_file.github_tokens) == 1
      && windotfiles_managed_file.github_tokens[0].content == "{\"hosts\":{}}\n"
    )
    error_message = "github-tokens は Gate::Always のため minimum でも {\"hosts\":{}} が書かれるはず"
  }
}

run "phase3c_json_merge_steps_in_all_group" {
  command = apply

  variables {
    group                      = "all"
    pilot_steps                = ["terminal", "herdr-app-keys", "t3-code-settings", "claude-env"]
    pr_assignee                = "alice"
    herdr_app_home             = "D:\\herdr-home"
    t3_clear_claude_entrypoint = true
  }

  assert {
    condition = (
      length(windotfiles_json_merge.terminal) == 1
      && windotfiles_json_merge.terminal[0].path == "C:\\Users\\example\\AppData\\Local\\Packages\\Microsoft.WindowsTerminal_8wekyb3d8bbwe\\LocalState\\settings.json"
      && windotfiles_json_merge.terminal[0].create_if_missing == false
      && jsondecode(windotfiles_json_merge.terminal[0].managed_json).profiles.defaults.font.face == "MesloLGM Nerd Font"
    )
    error_message = "terminal が create_if_missing=false で win/windows-terminal/managed.json を適用するはず"
  }

  assert {
    condition = (
      length(windotfiles_json_merge.herdr_app_keys) == 1
      && windotfiles_json_merge.herdr_app_keys[0].path == "D:\\herdr-home\\keys.json"
      && windotfiles_json_merge.herdr_app_keys[0].create_if_missing == false
      && jsondecode(windotfiles_json_merge.herdr_app_keys[0].managed_json).global["ctrl-k"] == "mod.open:pjp-prefix"
    )
    error_message = "herdr-app-keys が herdr_app_home 上書きかつ create_if_missing=false で keys.json を適用するはず"
  }

  assert {
    condition = (
      length(windotfiles_env_var.t3_code_telemetry_disabled) == 1
      && windotfiles_env_var.t3_code_telemetry_disabled[0].name == "T3CODE_TELEMETRY_ENABLED"
      && windotfiles_env_var.t3_code_telemetry_disabled[0].value == "false"
      && length(windotfiles_json_merge.t3_code_settings) == 1
      && windotfiles_json_merge.t3_code_settings[0].path == "C:\\Users\\example\\.t3\\userdata\\settings.json"
      && windotfiles_json_merge.t3_code_settings[0].create_if_missing == true
      && jsondecode(windotfiles_json_merge.t3_code_settings[0].managed_json).providerInstances.claudeAgent.driver == "claudeAgent"
      && jsondecode(windotfiles_json_merge.t3_code_settings[0].managed_json).providerInstances.claudeAgent.config.homePath == "~/.claude-t3"
      && jsondecode(windotfiles_json_merge.t3_code_settings[0].managed_json).providerInstances.claudeAgent.config.launchArgs == "--settings C:\\Users\\example\\.claude\\t3\\settings.json --append-system-prompt-file C:\\Users\\example\\.claude\\t3\\CLAUDE.t3.md"
      && jsondecode(windotfiles_json_merge.t3_code_settings[0].managed_json).providerInstances.claudeAgent.environment[0].name == "CLAUDE_CODE_ENTRYPOINT"
      && jsondecode(windotfiles_json_merge.t3_code_settings[0].managed_json).defaultThreadEnvMode == "worktree"
    )
    error_message = "t3-code-settings が環境変数と settings.json (launchArgs・environment 含む) を生成するはず"
  }

  assert {
    condition = (
      length(windotfiles_json_merge.claude_settings) == 1
      && windotfiles_json_merge.claude_settings[0].path == "C:\\Users\\example\\.claude\\settings.json"
      && windotfiles_json_merge.claude_settings[0].create_if_missing == true
      && jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).env.GIT_CONFIG_COUNT == "5"
      && jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).env.GIT_CONFIG_KEY_0 == "commit.gpgsign"
      && jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).env.GIT_CONFIG_VALUE_4 == "!gh auth git-credential"
      && jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).env.GCM_INTERACTIVE == "never"
      && jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).env.CLAUDE_CODE_USE_POWERSHELL_TOOL == "1"
      && jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).env.PJP_PR_ASSIGNEE == "alice"
      && sort(keys(jsondecode(windotfiles_json_merge.claude_settings[0].managed_json))) == tolist(["env"])
    )
    error_message = "claude-env 単体指定時は claude_settings に env キーのみ (GIT_CONFIG 5 組・静的 8 変数・PJP_PR_ASSIGNEE) が生成されるはず"
  }
}

run "phase3c_json_merge_gates_and_optional_fields" {
  command = apply

  variables {
    group        = "minimum"
    user_profile = "C:\\Users\\Example User"
    tools = {
      windowsT3Code     = true
      windowsClaudeCode = false
    }
    pilot_steps = ["terminal", "herdr-app-keys", "t3-code-settings", "claude-env"]
  }

  assert {
    condition     = length(windotfiles_json_merge.terminal) == 1
    error_message = "terminal は Gate::Always のため minimum でも有効のはず"
  }

  assert {
    condition = (
      length(windotfiles_json_merge.herdr_app_keys) == 0
      && length(windotfiles_json_merge.claude_settings) == 0
    )
    error_message = "windowsHerdr / windowsClaudeCode が false のとき herdr-app-keys と claude_settings は 0 件のはず"
  }

  assert {
    condition = (
      length(windotfiles_json_merge.t3_code_settings) == 1
      && !contains(keys(jsondecode(windotfiles_json_merge.t3_code_settings[0].managed_json).providerInstances.claudeAgent.config), "launchArgs")
      && !contains(keys(jsondecode(windotfiles_json_merge.t3_code_settings[0].managed_json).providerInstances.claudeAgent), "environment")
    )
    error_message = "windowsClaudeCode = false かつ t3_clear_claude_entrypoint = false のとき launchArgs と environment は含めないはず"
  }
}

run "phase3c_t3_launch_args_quotes_spaces_and_claude_env_omits_null_assignee" {
  command = apply

  variables {
    group        = "minimum"
    user_profile = "C:\\Users\\Example User"
    tools = {
      windowsT3Code     = true
      windowsClaudeCode = true
    }
    pilot_steps = ["t3-code-settings", "claude-env"]
  }

  assert {
    condition = (
      jsondecode(windotfiles_json_merge.t3_code_settings[0].managed_json).providerInstances.claudeAgent.config.launchArgs
      == "--settings \"C:\\Users\\Example User\\.claude\\t3\\settings.json\" --append-system-prompt-file \"C:\\Users\\Example User\\.claude\\t3\\CLAUDE.t3.md\""
    )
    error_message = "user_profile に空白があるとき t3-code-settings の launchArgs パスが二重引用符で囲まれるはず"
  }

  assert {
    condition     = !contains(keys(jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).env), "PJP_PR_ASSIGNEE")
    error_message = "pr_assignee 未指定 (null) のとき claude-env に PJP_PR_ASSIGNEE を含めないはず"
  }
}

run "pilot_cua_driver_creates_binary_path_and_manifest_in_all_group" {
  command = apply

  variables {
    group       = "all"
    pilot_steps = ["cua-driver"]
  }

  assert {
    condition     = output.manage_cua_driver == true
    error_message = "all グループでは windowsCuaDriver が既定 true のため cua-driver パイロットが有効になるはず"
  }

  assert {
    condition     = output.effective_tools["windowsOneDriveRemoval"] == true
    error_message = "all グループで windowsOneDriveRemoval は true のはず"
  }

  assert {
    condition = (
      length(windotfiles_release_binary.cua_driver) == 1
      && can(regex("^[0-9]+\\.[0-9]+\\.[0-9]+$", windotfiles_release_binary.cua_driver[0].version))
      && can(regex("^[0-9a-f]{64}$", windotfiles_release_binary.cua_driver[0].sha256))
    )
    error_message = "cua_driver バイナリの version と sha256 が win/pins.json から自動解決されるはず"
  }

  assert {
    condition     = length(windotfiles_user_path.cua_driver) == 1
    error_message = "cua_driver の user_path リソースが 1 件作成されるはず"
  }

  assert {
    condition = (
      length(windotfiles_managed_file.cua_driver_manifest) == 1
      && !strcontains(windotfiles_managed_file.cua_driver_manifest[0].content, "\r\n")
      && strcontains(windotfiles_managed_file.cua_driver_manifest[0].content, "link-picker.exe")
      && strcontains(windotfiles_managed_file.cua_driver_manifest[0].content, "T3 Code (Beta).exe")
      && strcontains(windotfiles_managed_file.cua_driver_manifest[0].content, "OneDrive.exe")
      && strcontains(windotfiles_managed_file.cua_driver_manifest[0].content, "    - browser_cdp\n")
      && !strcontains(windotfiles_managed_file.cua_driver_manifest[0].content, "    - double_click\n")
      && !strcontains(windotfiles_managed_file.cua_driver_manifest[0].content, "    - hotkey\n")
      && !strcontains(windotfiles_managed_file.cua_driver_manifest[0].content, "    - page\n")
    )
    error_message = "cua_driver の Capability Manifest が全 9 アプリと Contract 0.10.0 ツール一覧を含む LF YAML として生成されるはず"
  }
}

run "disabling_tool_switch_removes_pilot_resources_in_plan" {
  command = apply

  variables {
    group       = "all"
    tools       = { windowsCuaDriver = false }
    pilot_steps = ["cua-driver"]
  }

  assert {
    condition     = output.manage_cua_driver == false
    error_message = "tools 上書きで windowsCuaDriver = false にしたら cua-driver リソースは 0 件 (destroy 対象) になるはず"
  }

  assert {
    condition     = length(windotfiles_release_binary.cua_driver) == 0 && length(windotfiles_managed_file.cua_driver_manifest) == 0
    error_message = "cua-driver 関連リソースがすべて 0 件になるはず"
  }
}

run "tier2_winget_packages_in_minimum_only_activate_always_gates" {
  command = apply

  variables {
    group = "minimum"
    pilot_steps = [
      "agy",
      "aws-cli",
      "discord",
      "fzf",
      "gemini-desktop",
      "ghq",
      "glab",
      "line",
      "mise",
      "notion-app",
      "ntn",
      "op-cli",
      "orca",
      "slack",
      "starship",
      "t3-code",
      "thorium",
      "treesize",
    ]
  }

  assert {
    condition     = sort(keys(windotfiles_winget_package.packages)) == tolist(["fzf", "ghq", "mise", "starship"])
    error_message = "minimum 既定では Gate::Always の 4 パッケージ (fzf, ghq, mise, starship) のみが有効になるはず"
  }

  assert {
    condition = (
      windotfiles_winget_package.packages["fzf"].package_id == "junegunn.fzf"
      && windotfiles_winget_package.packages["fzf"].scope == "user"
      && windotfiles_winget_package.packages["fzf"].source == "winget"
      && windotfiles_winget_package.packages["fzf"].version_policy == "exact"
      && can(regex("^[0-9]+\\.[0-9]+", windotfiles_winget_package.packages["fzf"].version))
    )
    error_message = "fzf の package_id / scope / source / version_policy=exact / win/pins.json 由来の version が設定されるはず"
  }
}

run "tier2_winget_packages_in_all_group_activate_all_18_packages" {
  command = apply

  variables {
    group = "all"
    pilot_steps = [
      "agy",
      "aws-cli",
      "discord",
      "fzf",
      "gemini-desktop",
      "ghq",
      "glab",
      "line",
      "mise",
      "notion-app",
      "ntn",
      "op-cli",
      "orca",
      "slack",
      "starship",
      "t3-code",
      "thorium",
      "treesize",
    ]
  }

  assert {
    condition     = length(windotfiles_winget_package.packages) == 18
    error_message = "all グループでは 18 個すべての winget パッケージが有効になるはず"
  }

  assert {
    condition = alltrue([
      for k in ["aws-cli", "fzf", "ghq", "glab", "mise", "ntn", "starship"] : (
        windotfiles_winget_package.packages[k].scope == "user"
        && windotfiles_winget_package.packages[k].source == "winget"
        && windotfiles_winget_package.packages[k].version_policy == "exact"
        && can(regex("^[0-9]+\\.[0-9]+", windotfiles_winget_package.packages[k].version))
      )
    ])
    error_message = "版固定 CLI 7 種はすべて scope=\"user\", source=\"winget\", version_policy=\"exact\", win/pins.json 由来の version を持つはず"
  }

  assert {
    condition = alltrue([
      for k in ["agy", "t3-code", "thorium"] : (
        windotfiles_winget_package.packages[k].scope == "user"
        && windotfiles_winget_package.packages[k].source == "winget"
        && windotfiles_winget_package.packages[k].version_policy == "at_least"
        && can(regex("^[0-9]+\\.[0-9]+", windotfiles_winget_package.packages[k].version))
      )
    ])
    error_message = "自己更新許容 winget 3 種 (agy, t3-code, thorium) は scope=\"user\", version_policy=\"at_least\" を持つはず"
  }

  assert {
    condition = (
      windotfiles_winget_package.packages["agy"].version_command == tolist(["agy", "--version"])
      && windotfiles_winget_package.packages["t3-code"].version_command == null
      && windotfiles_winget_package.packages["thorium"].version_command == null
      && windotfiles_winget_package.packages["orca"].version_command == null
      && windotfiles_winget_package.packages["fzf"].version_command == null
    )
    error_message = "agy のみ実バイナリ版参照の version_command = [\"agy\", \"--version\"] を持ち、他パッケージは null のはず"
  }

  assert {
    condition = (
      windotfiles_winget_package.packages["orca"].package_id == "StablyAI.Orca"
      && windotfiles_winget_package.packages["orca"].scope == ""
      && windotfiles_winget_package.packages["orca"].source == "winget"
      && windotfiles_winget_package.packages["orca"].version_policy == "at_least"
      && can(regex("^[0-9]+\\.[0-9]+", windotfiles_winget_package.packages["orca"].version))
    )
    error_message = "orca は scope=\"\" (--scope 省略), version_policy=\"at_least\", win/pins.json 由来の version を持つはず"
  }

  assert {
    condition = alltrue([
      for k in ["discord", "gemini-desktop", "notion-app", "op-cli", "slack", "treesize"] : (
        windotfiles_winget_package.packages[k].version == null
        && windotfiles_winget_package.packages[k].scope == ""
        && windotfiles_winget_package.packages[k].source == "winget"
        && windotfiles_winget_package.packages[k].version_policy == "exact"
      )
    ])
    error_message = "非固定 winget アプリ 6 種 (op-cli 含む) は version=null, scope=\"\", source=\"winget\" のはず"
  }

  assert {
    condition     = windotfiles_winget_package.packages["op-cli"].package_id == "AgileBits.1Password.CLI"
    error_message = "op-cli の package_id が AgileBits.1Password.CLI のはず"
  }

  assert {
    condition = (
      windotfiles_winget_package.packages["line"].package_id == "XPFCC4CD725961"
      && windotfiles_winget_package.packages["line"].version == null
      && windotfiles_winget_package.packages["line"].scope == ""
      && windotfiles_winget_package.packages["line"].source == "msstore"
    )
    error_message = "line は msstore ソース (XPFCC4CD725961), version=null, scope=\"\" のはず"
  }
}

run "phase3c_msi_packages_in_all_group_and_options" {
  command = apply

  variables {
    group                        = "all"
    pilot_steps                  = ["ask-reason", "link-picker", "pjpd"]
    link_picker_desktop_shortcut = true
    link_picker_user_path        = true
    pjpd_json_dispatcher         = false
  }

  assert {
    condition = (
      length(windotfiles_msi_package.ask_reason) == 1
      && windotfiles_msi_package.ask_reason[0].name == "ask-reason"
      && windotfiles_msi_package.ask_reason[0].display_name_prefix == "ask-reason"
      && can(regex("^[0-9a-f]{64}$", windotfiles_msi_package.ask_reason[0].sha256))
      && strcontains(windotfiles_msi_package.ask_reason[0].url, "/ask-reason-windows.msi")
      && contains(windotfiles_msi_package.ask_reason[0].install_args, "ADDLOCAL=Core,PathExe,StartMenuShortcut")
    )
    error_message = "ask-reason MSI が win/pins.json から構成されるはず"
  }

  assert {
    condition = (
      length(windotfiles_msi_package.link_picker) == 1
      && windotfiles_msi_package.link_picker[0].name == "link-picker"
      && windotfiles_msi_package.link_picker[0].display_name_prefix == "Link Picker"
      && can(regex("^\\{[0-9A-F-]+\\}$", windotfiles_msi_package.link_picker[0].product_code))
      && can(regex("^[0-9a-f]{64}$", windotfiles_msi_package.link_picker[0].sha256))
      && strcontains(windotfiles_msi_package.link_picker[0].url, "/link-picker-windows-x64.msi")
      && contains(windotfiles_msi_package.link_picker[0].install_args, "ADDLOCAL=Core,Registration,StartMenuShortcut,DesktopShortcut,UserPath")
    )
    error_message = "link-picker MSI が LinkPickerDefaultBrowserGuard 互換の属性と選択 Feature で構成されるはず"
  }

  assert {
    condition = (
      length(windotfiles_msi_package.pjpd) == 1
      && windotfiles_msi_package.pjpd[0].name == "pjpd"
      && windotfiles_msi_package.pjpd[0].display_name_prefix == "pJPD"
      && can(regex("^[0-9a-f]{64}$", windotfiles_msi_package.pjpd[0].sha256))
      && strcontains(windotfiles_msi_package.pjpd[0].url, "/pjpd-windows-x86_64.msi")
      && contains(windotfiles_msi_package.pjpd[0].install_args, "ADDLOCAL=Core,PathExe,StartMenuShortcut")
    )
    error_message = "pjpd MSI が pjpd_json_dispatcher=false のとき JsonDispatcher を省いて構成されるはず"
  }
}

run "phase3c_msi_packages_respect_gates_and_default_features" {
  command = apply

  variables {
    group = "minimum"
    tools = {
      windowsPjpd = true
    }
    pilot_steps = ["ask-reason", "link-picker", "pjpd"]
  }

  assert {
    condition = (
      length(windotfiles_msi_package.ask_reason) == 0
      && length(windotfiles_msi_package.link_picker) == 0
      && length(windotfiles_msi_package.pjpd) == 1
      && contains(windotfiles_msi_package.pjpd[0].install_args, "ADDLOCAL=Core,PathExe,StartMenuShortcut,JsonDispatcher")
    )
    error_message = "pjpd 既定は JsonDispatcher を含み、Gate off の ask-reason / link-picker は 0 件のはず"
  }
}

run "phase3c_msi_packages_on_by_default_in_almost_group" {
  command = apply

  variables {
    group       = "almost"
    pilot_steps = ["ask-reason", "cua-driver", "link-picker", "pjpd"]
  }

  assert {
    condition     = output.active_pilot_steps == tolist(["ask-reason", "link-picker", "pjpd"])
    error_message = "almost では ask-reason・link-picker・pjpd が既定で on、all だけの cua-driver は off のはず"
  }

  assert {
    condition     = output.effective_tools["windowsOneDriveRemoval"] == false
    error_message = "almost グループで all だけの windowsOneDriveRemoval は false のはず"
  }

  assert {
    condition = (
      length(windotfiles_msi_package.ask_reason) == 1
      && length(windotfiles_msi_package.link_picker) == 1
      && length(windotfiles_msi_package.pjpd) == 1
      && length(windotfiles_release_binary.cua_driver) == 0
    )
    error_message = "almost では 3 つの MSI が 1 件ずつ構成され、cua-driver のリソースは 0 件のはず"
  }
}

run "phase3c_hkcu_registry_values_and_gates" {
  command = apply

  variables {
    group       = "all"
    pilot_steps = ["alt-tab", "privacy-user", "international"]
  }

  assert {
    condition = (
      length(windotfiles_registry_value.alt_tab) == 1
      && windotfiles_registry_value.alt_tab[0].key_path == "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"
      && windotfiles_registry_value.alt_tab[0].value_name == "MultiTaskingAltTabFilter"
      && windotfiles_registry_value.alt_tab[0].value_type == "REG_DWORD"
      && windotfiles_registry_value.alt_tab[0].value == "3"
    )
    error_message = "alt-tab レジストリ値が MultiTaskingAltTabFilter=3 (REG_DWORD) で構成されるはず"
  }

  assert {
    condition = (
      length(windotfiles_registry_value.privacy_user) == 4
      && windotfiles_registry_value.privacy_user["inking_typing"].value == "0"
      && windotfiles_registry_value.privacy_user["tailored_experiences"].value == "0"
      && windotfiles_registry_value.privacy_user["advertising_id"].value == "0"
      && windotfiles_registry_value.privacy_user["online_speech"].value == "0"
    )
    error_message = "privacy-user が HKCU 4 項目すべて REG_DWORD=0 で構成されるはず"
  }

  assert {
    condition = (
      length(windotfiles_registry_value.international) == 3
      && windotfiles_registry_value.international["sShortDate"].key_path == "Control Panel\\International"
      && windotfiles_registry_value.international["sShortDate"].value_type == "REG_SZ"
      && windotfiles_registry_value.international["sShortDate"].value == "yyyy-MM-dd"
      && windotfiles_registry_value.international["sTimeFormat"].value == "HH:mm:ss"
      && windotfiles_registry_value.international["sShortTime"].value == "HH:mm"
    )
    error_message = "international が win/international/managed.json の 3 値を REG_SZ で構成するはず"
  }
}

run "phase3c_hkcu_registry_privacy_gate_off_in_minimum" {
  command = apply

  variables {
    group       = "minimum"
    pilot_steps = ["alt-tab", "privacy-user", "international"]
  }

  assert {
    condition = (
      length(windotfiles_registry_value.alt_tab) == 1
      && length(windotfiles_registry_value.international) == 3
      && length(windotfiles_registry_value.privacy_user) == 0
    )
    error_message = "minimum では alt-tab と international (Always) のみ有効で privacy-user は 0 件のはず"
  }
}

run "phase3c_cc_pages_binary_path_config_and_task" {
  command = apply

  variables {
    group         = "all"
    pilot_steps   = ["cc-pages"]
    cc_pages_port = 7778
    cc_pages_arch = "arm64"
  }

  assert {
    condition = (
      length(windotfiles_release_binary.cc_pages) == 1
      && windotfiles_release_binary.cc_pages[0].name == "cc-pages"
      && can(regex("^[0-9]+\\.[0-9]+\\.[0-9]+$", windotfiles_release_binary.cc_pages[0].version))
      && can(regex("^[0-9a-f]{64}$", windotfiles_release_binary.cc_pages[0].sha256))
      && strcontains(windotfiles_release_binary.cc_pages[0].url, "cc-pages-windows-arm64.zip")
      && windotfiles_release_binary.cc_pages[0].install_dir == "C:\\Users\\example\\AppData\\Local\\dotfiles\\bin"
      && windotfiles_release_binary.cc_pages[0].shared_dir == true
    )
    error_message = "cc-pages バイナリが win/pins.json の指定 arch から解決され、共有 dotfiles\\bin 配下に構成されるはず"
  }

  assert {
    condition = (
      length(windotfiles_user_path.cc_pages) == 1
      && windotfiles_user_path.cc_pages[0].entry == "C:\\Users\\example\\AppData\\Local\\dotfiles\\bin"
      && windotfiles_user_path.cc_pages[0].position == "append"
      && length(windotfiles_managed_file.cc_pages_config) == 1
      && windotfiles_managed_file.cc_pages_config[0].path == "C:\\Users\\example\\.config\\cc-pages\\config.toml"
      && windotfiles_managed_file.cc_pages_config[0].content == "addr = \"127.0.0.1:7778\"\n"
      && length(windotfiles_scheduled_task.cc_pages) == 1
      && windotfiles_scheduled_task.cc_pages[0].task_name == "cc-pages-serve"
      && windotfiles_scheduled_task.cc_pages[0].append_user_sid == true
      && windotfiles_scheduled_task.cc_pages[0].task_path == "\\"
      && windotfiles_scheduled_task.cc_pages[0].execute == "C:\\Windows\\System32\\conhost.exe"
      && windotfiles_scheduled_task.cc_pages[0].arguments == "--headless \"C:\\Users\\example\\AppData\\Local\\dotfiles\\bin\\cc-pages.exe\" serve"
      && windotfiles_scheduled_task.cc_pages[0].trigger_type == "logon_and_interval"
      && windotfiles_scheduled_task.cc_pages[0].interval_minutes == 1
      && windotfiles_scheduled_task.cc_pages[0].multiple_instances == "IgnoreNew"
      && windotfiles_scheduled_task.cc_pages[0].execution_time_limit == "PT0S"
      && windotfiles_scheduled_task.cc_pages[0].hidden == true
      && windotfiles_scheduled_task.cc_pages[0].priority == 5
      && windotfiles_scheduled_task.cc_pages[0].allow_start_if_on_batteries == true
      && windotfiles_scheduled_task.cc_pages[0].dont_stop_if_going_on_batteries == true
      && windotfiles_scheduled_task.cc_pages[0].description == "cc-pages serve (dotfiles の runner の手順 cc-pages が置く。win/README.md の「cc-pages」)"
      && windotfiles_scheduled_task.cc_pages[0].enabled == true
    )
    error_message = "cc-pages の PATH・config.toml・ルート常駐スケジュールタスク (SID 付き・logon+1分監視・常駐設定) が揃って構成されるはず"
  }
}

run "phase3c_cc_pages_omits_config_when_port_is_null" {
  command = apply

  variables {
    group       = "all"
    pilot_steps = ["cc-pages"]
  }

  assert {
    condition = (
      length(windotfiles_release_binary.cc_pages) == 1
      && length(windotfiles_managed_file.cc_pages_config) == 0
      && length(windotfiles_scheduled_task.cc_pages) == 1
    )
    error_message = "cc_pages_port 未指定 (null) のときは config.toml を作らずバイナリとタスクのみ構成するはず"
  }
}

run "phase3c_tool_skills_and_herdr_app_mods" {
  command = apply

  variables {
    group       = "all"
    pilot_steps = ["op-reason-skill", "agy-op-reason-skill", "codex-op-reason-skill", "herdr-app-mods"]
  }

  assert {
    condition = (
      length(windotfiles_managed_file.op_reason_skill) == 3
      && windotfiles_managed_file.op_reason_skill["op-reason-skill"].path == "C:\\Users\\example\\.claude\\skills\\op-reason\\SKILL.md"
      && windotfiles_managed_file.op_reason_skill["agy-op-reason-skill"].path == "C:\\Users\\example\\.gemini\\config\\skills\\op-reason\\SKILL.md"
      && windotfiles_managed_file.op_reason_skill["codex-op-reason-skill"].path == "C:\\Users\\example\\.codex\\skills\\op-reason\\SKILL.md"
      && windotfiles_managed_file.op_reason_skill["op-reason-skill"].source == "C:\\Users\\example\\AppData\\Local\\Programs\\op-reason\\SKILL.md"
    )
    error_message = "op-reason-skill 系 3 手順が各エージェントの skills 配下へ source 指定で配置されるはず"
  }

  assert {
    condition = (
      length(windotfiles_skill_deploy.herdr_app_mods) == 8
      && !contains(keys(windotfiles_skill_deploy.herdr_app_mods), "pjp-spaces")
      && contains(keys(windotfiles_skill_deploy.herdr_app_mods), "pjp-attention-tray")
      && contains(keys(windotfiles_skill_deploy.herdr_app_mods), "pjp-hub-panel")
      && contains(keys(windotfiles_skill_deploy.herdr_app_mods), "pjp-mq-sidebar")
      && contains(keys(windotfiles_skill_deploy.herdr_app_mods), "pjp-nav-history")
      && windotfiles_skill_deploy.herdr_app_mods["pjp-hub-panel"].dest_dir == "C:\\Users\\example\\.config\\herdr-app\\mods\\pjp-hub-panel"
      && contains(windotfiles_skill_deploy.herdr_app_mods["pjp-hub-panel"].exclude_patterns, "gpui-kit.d.ts")
      && contains(windotfiles_skill_deploy.herdr_app_mods["pjp-hub-panel"].exclude_patterns, "jsconfig.json")
    )
    error_message = "herdr-app-mods が pjp-spaces を除く 8 mod を windotfiles_skill_deploy で配置するはず"
  }
}

run "phase3c_op_reason_skills_require_one_password_gate" {
  command = apply

  variables {
    group = "minimum"
    tools = {
      windowsClaudeCode = true
      windowsCodex      = true
    }
    pilot_steps = ["op-reason-skill", "agy-op-reason-skill", "codex-op-reason-skill"]
  }

  assert {
    condition     = length(windotfiles_managed_file.op_reason_skill) == 0
    error_message = "onePassword = false のとき op-reason-skill 系はすべて 0 件のはず"
  }
}

run "unknown_pilot_step_fails_check" {
  command = plan

  variables {
    pilot_steps = ["orca-settings", "unknown-step-id"]
  }

  expect_failures = [
    check.pilot_steps_known,
  ]
}

run "unknown_tool_switch_fails_check" {
  command = plan

  variables {
    tools = {
      nonExistentSwitch = true
    }
  }

  expect_failures = [
    check.tools_switches_known,
  ]
}

run "unsatisfied_requires_fails_check" {
  command = plan

  variables {
    group = "minimum"
    tools = {
      windowsAgy = true
    }
  }

  expect_failures = [
    check.groups_requires_satisfied,
  ]
}

run "unsatisfied_requires_any_fails_check" {
  command = plan

  variables {
    group = "minimum"
    tools = {
      herdrHub     = true
      windowsHerdr = true
    }
  }

  expect_failures = [
    check.groups_requires_satisfied,
  ]
}

run "invalid_group_fails_validation" {
  command = plan

  variables {
    group = "unknown-group"
  }

  expect_failures = [
    var.group,
  ]
}

run "invalid_pr_assignee_fails_validation" {
  command = plan

  variables {
    pr_assignee = "-invalid-user-"
  }

  expect_failures = [
    var.pr_assignee,
  ]
}

run "invalid_cc_pages_arch_fails_validation" {
  command = plan

  variables {
    cc_pages_arch = "386"
  }

  expect_failures = [
    var.cc_pages_arch,
  ]
}

run "invalid_cc_pages_port_fails_validation" {
  command = plan

  variables {
    cc_pages_port = 70000
  }

  expect_failures = [
    var.cc_pages_port,
  ]
}

run "raw_secret_in_claude_tokens_fails_validation" {
  command = plan

  variables {
    claude_tokens = {
      "sk-ant-leak" = { item = "op://Vault/Item/field" }
    }
  }

  expect_failures = [
    var.claude_tokens,
  ]
}

run "raw_secret_in_github_tokens_fails_validation" {
  command = plan

  variables {
    github_tokens = {
      "github.com" = {
        account = "ghp_secretvalue"
        item    = "op://Vault/Item/field"
      }
    }
  }

  expect_failures = [
    var.github_tokens,
  ]
}

run "track_b1_agy_keybindings_and_unified_claude_settings" {
  command = apply

  variables {
    group         = "all"
    pr_assignee   = "alice"
    cc_pages_port = 7790
    pilot_steps = [
      "agy-keybindings",
      "claude-env",
      "claude-model-settings",
      "claude-footer-links",
      "claude-statusline",
    ]
  }

  assert {
    condition = (
      length(windotfiles_json_merge.agy_keybindings) == 1
      && windotfiles_json_merge.agy_keybindings[0].path == "C:\\Users\\example\\.gemini\\antigravity-cli\\keybindings.json"
      && windotfiles_json_merge.agy_keybindings[0].create_if_missing == true
      && tolist(jsondecode(windotfiles_json_merge.agy_keybindings[0].managed_json)["prompt.submit_alternate"]) == tolist(["ctrl+enter", "alt+m"])
    )
    error_message = "agy-keybindings が keybindings.json へ prompt.submit_alternate = [\"ctrl+enter\", \"alt+m\"] を設定するはず"
  }

  assert {
    condition = (
      length(windotfiles_json_merge.claude_settings) == 1
      && windotfiles_json_merge.claude_settings[0].path == "C:\\Users\\example\\.claude\\settings.json"
      && windotfiles_json_merge.claude_settings[0].create_if_missing == true
      && sort(keys(jsondecode(windotfiles_json_merge.claude_settings[0].managed_json))) == tolist(["env", "footerLinksRegexes", "modelSettings", "statusLine"])
      && jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).env.PJP_PR_ASSIGNEE == "alice"
      && jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).modelSettings["claude-opus-5-6"].autoCompactWindow == 1000000
      && jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).modelSettings["claude-opus-5-5"].autoCompactWindow == 1000000
      && !strcontains(windotfiles_json_merge.claude_settings[0].managed_json, "@ccPagesPort@")
      && strcontains(windotfiles_json_merge.claude_settings[0].managed_json, "localhost:7790/p/")
      && jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).statusLine.type == "command"
      && jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).statusLine.command == "~/.claude/hooks/dotfiles-claude.exe claude-statusline --cc-pages-port 7790"
    )
    error_message = "Claude 4 手順が単一 windotfiles_json_merge.claude_settings[0] に統合され、全 4 トップレベルキーが合成されるはず"
  }
}

run "track_b1_claude_settings_subset_and_default_port" {
  command = apply

  variables {
    group = "minimum"
    tools = {
      windowsClaudeCode = true
    }
    pilot_steps = [
      "claude-footer-links",
      "claude-statusline",
    ]
  }

  assert {
    condition = (
      length(windotfiles_json_merge.claude_settings) == 1
      && sort(keys(jsondecode(windotfiles_json_merge.claude_settings[0].managed_json))) == tolist(["footerLinksRegexes", "statusLine"])
      && !strcontains(windotfiles_json_merge.claude_settings[0].managed_json, "@ccPagesPort@")
      && strcontains(windotfiles_json_merge.claude_settings[0].managed_json, "localhost:7777/p/")
      && jsondecode(windotfiles_json_merge.claude_settings[0].managed_json).statusLine.command == "~/.claude/hooks/dotfiles-claude.exe claude-statusline"
    )
    error_message = "一部手順のみ指定時は対象トップレベルキーのみ含み、cc_pages_port 未指定時は footer-links=7777・statusline は引数なしになるはず"
  }
}

run "track_b1_agy_keybindings_and_claude_settings_respect_gates" {
  command = apply

  variables {
    group = "minimum"
    pilot_steps = [
      "agy-keybindings",
      "claude-env",
      "claude-model-settings",
      "claude-footer-links",
      "claude-statusline",
    ]
  }

  assert {
    condition = (
      length(windotfiles_json_merge.agy_keybindings) == 0
      && length(windotfiles_json_merge.claude_settings) == 0
    )
    error_message = "minimum で windowsAgy・windowsClaudeCode が false のとき agy_keybindings と claude_settings は 0 件のはず"
  }
}

run "track_b1_notion_state_file_and_gates" {
  command = apply

  variables {
    group = "minimum"
    tools = {
      windowsCodex = true
    }
    pilot_steps    = ["notion"]
    notion_profile = "personal"
    notion_routes = {
      "example-org/*" = "work"
    }
    notion_override = {
      personal = { workspace = "main" }
      work     = { devTracker = { linkFromRepo = true } }
    }
  }

  assert {
    condition = (
      length(windotfiles_managed_file.notion) == 1
      && windotfiles_managed_file.notion[0].path == "C:\\Users\\example\\.local\\state\\dotfiles\\notion.json"
      && windotfiles_managed_file.notion[0].remove_empty_parent == true
      && windotfiles_managed_file.notion[0].content == "{\"override\":{\"personal\":{\"workspace\":\"main\"},\"work\":{\"devTracker\":{\"linkFromRepo\":true}}},\"profile\":\"personal\",\"routes\":{\"example-org/*\":\"work\"}}\n"
    )
    error_message = "notion.json が NotionValues::json() とバイト列一致 (override/profile/routes 昇順・末尾 LF) で生成されるはず"
  }
}

run "track_b1_notion_default_null_and_gate_off" {
  command = apply

  variables {
    group = "minimum"
    tools = {
      windowsClaudeCode = true
    }
    pilot_steps = ["notion"]
  }

  assert {
    condition = (
      length(windotfiles_managed_file.notion) == 1
      && windotfiles_managed_file.notion[0].content == "{\"override\":{},\"profile\":null,\"routes\":{}}\n"
    )
    error_message = "notion 既定値は {\"override\":{},\"profile\":null,\"routes\":{}}\\n になるはず"
  }
}

run "track_b1_notion_inactive_when_all_agent_gates_off" {
  command = apply

  variables {
    group       = "minimum"
    pilot_steps = ["notion"]
  }

  assert {
    condition     = length(windotfiles_managed_file.notion) == 0
    error_message = "4 つのエージェント / privateSkills スイッチがすべて false のとき notion は 0 件のはず"
  }
}

run "track_b2_hc_core_at_logon_enabled_and_disabled" {
  command = apply

  variables {
    group            = "minimum"
    pilot_steps      = ["hc-core-at-logon"]
    hc_core_at_logon = true
  }

  assert {
    condition = (
      length(windotfiles_scheduled_task.hc_core_at_logon) == 1
      && windotfiles_scheduled_task.hc_core_at_logon[0].task_name == "hc-core-at-logon"
      && windotfiles_scheduled_task.hc_core_at_logon[0].append_user_sid == true
      && windotfiles_scheduled_task.hc_core_at_logon[0].task_path == "\\"
      && windotfiles_scheduled_task.hc_core_at_logon[0].execute == "C:\\Windows\\System32\\conhost.exe"
      && windotfiles_scheduled_task.hc_core_at_logon[0].arguments == "--headless \"C:\\Users\\example\\AppData\\Local\\Programs\\herdr-core\\herdr-core.exe\" server start"
      && windotfiles_scheduled_task.hc_core_at_logon[0].working_dir == "C:\\Users\\example"
      && windotfiles_scheduled_task.hc_core_at_logon[0].trigger_type == "logon"
      && windotfiles_scheduled_task.hc_core_at_logon[0].multiple_instances == "IgnoreNew"
      && windotfiles_scheduled_task.hc_core_at_logon[0].execution_time_limit == "PT0S"
      && windotfiles_scheduled_task.hc_core_at_logon[0].hidden == true
      && windotfiles_scheduled_task.hc_core_at_logon[0].priority == 4
      && windotfiles_scheduled_task.hc_core_at_logon[0].allow_start_if_on_batteries == true
      && windotfiles_scheduled_task.hc_core_at_logon[0].dont_stop_if_going_on_batteries == true
      && windotfiles_scheduled_task.hc_core_at_logon[0].description == "ログオンのときに hc の core を起こす (dotfiles の runner の手順 hc-core-at-logon が置く。win/README.md の「ログオンのときに hc の core を起こす」)"
      && windotfiles_scheduled_task.hc_core_at_logon[0].enabled == true
    )
    error_message = "hc-core-at-logon タスクが win/runner/src/steps/hc_core_at_logon.rs と完全一致する仕様で構成されるはず"
  }
}

run "track_b2_hc_core_at_logon_default_off" {
  command = apply

  variables {
    group       = "all"
    pilot_steps = ["hc-core-at-logon"]
  }

  assert {
    condition     = length(windotfiles_scheduled_task.hc_core_at_logon) == 0
    error_message = "hc_core_at_logon 既定 (false) ではタスクを 0 件にするはず"
  }
}

run "track_b2_mupdf_and_gcloud_from_pins_and_gates" {
  command = apply

  variables {
    group       = "almost"
    pilot_steps = ["mupdf", "gcloud"]
  }

  assert {
    condition = (
      length(windotfiles_release_binary.mupdf) == 1
      && windotfiles_release_binary.mupdf[0].name == "mupdf"
      && can(regex("^[0-9]+\\.[0-9]+(\\.[0-9]+)?$", windotfiles_release_binary.mupdf[0].version))
      && can(regex("^[0-9a-f]{64}$", windotfiles_release_binary.mupdf[0].sha256))
      && windotfiles_release_binary.mupdf[0].url == "https://mupdf.com/downloads/archive/mupdf-${windotfiles_release_binary.mupdf[0].version}-windows.zip"
      && windotfiles_release_binary.mupdf[0].strip_prefix == "mupdf-${windotfiles_release_binary.mupdf[0].version}-windows"
      && windotfiles_release_binary.mupdf[0].symlink_policy == "reject"
      && windotfiles_release_binary.mupdf[0].install_dir == "C:\\Users\\example\\AppData\\Local\\Programs\\mupdf"
      && windotfiles_release_binary.mupdf[0].archive_format == "zip"
      && windotfiles_release_binary.mupdf[0].expected_files == tolist(["mutool.exe"])
      && length(windotfiles_user_path.mupdf) == 1
      && windotfiles_user_path.mupdf[0].entry == "C:\\Users\\example\\AppData\\Local\\Programs\\mupdf"
      && windotfiles_user_path.mupdf[0].position == "append"
    )
    error_message = "mupdf が win/pins.json の版・SHA-256・strip_prefix・USER PATH で構成されるはず"
  }

  assert {
    condition = (
      length(windotfiles_release_binary.gcloud) == 1
      && windotfiles_release_binary.gcloud[0].name == "gcloud"
      && can(regex("^[0-9]+\\.[0-9]+\\.[0-9]+$", windotfiles_release_binary.gcloud[0].version))
      && can(regex("^[0-9a-f]{64}$", windotfiles_release_binary.gcloud[0].sha256))
      && windotfiles_release_binary.gcloud[0].url == "https://storage.googleapis.com/cloud-sdk-release/google-cloud-sdk-${windotfiles_release_binary.gcloud[0].version}-windows-x86_64-bundled-python.zip"
      && windotfiles_release_binary.gcloud[0].strip_prefix == "google-cloud-sdk"
      && windotfiles_release_binary.gcloud[0].symlink_policy == "skip"
      && windotfiles_release_binary.gcloud[0].install_dir == "C:\\Users\\example\\AppData\\Local\\Programs\\google-cloud-sdk"
      && windotfiles_release_binary.gcloud[0].archive_format == "zip"
      && windotfiles_release_binary.gcloud[0].expected_files == tolist([
        "VERSION",
        "properties",
        "bin/gcloud.cmd",
        "bin/gcloud.ps1",
        "bin/bq.cmd",
        "bin/gsutil.cmd",
        "platform/bundledpython/python.exe",
      ])
      && length(windotfiles_user_path.gcloud) == 1
      && windotfiles_user_path.gcloud[0].entry == "C:\\Users\\example\\AppData\\Local\\Programs\\google-cloud-sdk\\bin"
      && windotfiles_user_path.gcloud[0].position == "append"
    )
    error_message = "gcloud が win/pins.json の版・SHA-256・strip_prefix・symlink_policy=skip・expected_files・bin PATH で構成されるはず"
  }
}

run "track_b2_mupdf_and_gcloud_overrides_and_minimum_gate" {
  command = apply

  variables {
    group = "minimum"
    tools = {
      windowsMupdf = true
    }
    pilot_steps   = ["mupdf", "gcloud"]
    mupdf_version = "1.99.0"
    mupdf_sha256  = "0000000000000000000000000000000000000000000000000000000000000000"
    mupdf_url     = "file:///C:/Temp/mupdf-test.zip"
  }

  assert {
    condition = (
      length(windotfiles_release_binary.mupdf) == 1
      && windotfiles_release_binary.mupdf[0].version == "1.99.0"
      && windotfiles_release_binary.mupdf[0].strip_prefix == "mupdf-1.99.0-windows"
      && windotfiles_release_binary.mupdf[0].url == "file:///C:/Temp/mupdf-test.zip"
      && length(windotfiles_release_binary.gcloud) == 0
      && length(windotfiles_user_path.gcloud) == 0
    )
    error_message = "mupdf の version/sha256/url 上書きが効き、windowsGcloud=false の gcloud は 0 件になるはず"
  }
}

run "invalid_notion_profile_fails_validation" {
  command = plan

  variables {
    notion_profile = "InvalidProfile!"
  }

  expect_failures = [
    var.notion_profile,
  ]
}

run "invalid_notion_override_fails_validation" {
  command = plan

  variables {
    notion_override = ["not-an-object"]
  }

  expect_failures = [
    var.notion_override,
  ]
}
