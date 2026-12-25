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
    condition     = length(output.supported_pilot_steps) == 21
    error_message = "supported_pilot_steps は 21 件のはず"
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
      && length(windotfiles_user_path.mise_shims_path) == 0
      && length(windotfiles_user_path.orca_cli_path) == 0
      && length(windotfiles_managed_file.pr_assignee) == 0
      && length(windotfiles_managed_file.claude_tokens) == 0
      && length(windotfiles_managed_file.github_tokens) == 0
      && length(windotfiles_managed_file.claude_t3) == 0
      && length(windotfiles_release_binary.cua_driver) == 0
      && length(windotfiles_user_path.cua_driver) == 0
      && length(windotfiles_managed_file.cua_driver_manifest) == 0
      && length(windotfiles_winget_package.packages) == 0
    )
    error_message = "pilot_steps 空のときは全リソースが 0 件のはず"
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
    condition = (
      length(windotfiles_release_binary.cua_driver) == 1
      && can(regex("^[0-9]+\\.[0-9]+\\.[0-9]+$", windotfiles_release_binary.cua_driver[0].version))
      && can(regex("^[0-9a-f]{64}$", windotfiles_release_binary.cua_driver[0].sha256))
    )
    error_message = "cua_driver バイナリの version と sha256 が Install-CuaDriver.ps1 から自動解決されるはず"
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
    )
    error_message = "cua_driver の Capability Manifest が全 9 アプリを含む LF YAML として生成されるはず"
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
      "slack",
      "starship",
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
      && can(regex("^[0-9]+\\.[0-9]+", windotfiles_winget_package.packages["fzf"].version))
    )
    error_message = "fzf の package_id / scope / source / Install-Fzf.ps1 由来の version が設定されるはず"
  }
}

run "tier2_winget_packages_in_all_group_activate_all_13_packages" {
  command = apply

  variables {
    group = "all"
    pilot_steps = [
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
      "slack",
      "starship",
      "treesize",
    ]
  }

  assert {
    condition     = length(windotfiles_winget_package.packages) == 13
    error_message = "all グループでは 13 個すべての winget パッケージが有効になるはず"
  }

  assert {
    condition = alltrue([
      for k in ["aws-cli", "fzf", "ghq", "glab", "mise", "ntn", "starship"] : (
        windotfiles_winget_package.packages[k].scope == "user"
        && windotfiles_winget_package.packages[k].source == "winget"
        && can(regex("^[0-9]+\\.[0-9]+", windotfiles_winget_package.packages[k].version))
      )
    ])
    error_message = "版固定 CLI 7 種はすべて scope=\"user\", source=\"winget\", Install-*.ps1 由来の version を持つはず"
  }

  assert {
    condition = alltrue([
      for k in ["discord", "gemini-desktop", "notion-app", "slack", "treesize"] : (
        windotfiles_winget_package.packages[k].version == null
        && windotfiles_winget_package.packages[k].scope == ""
        && windotfiles_winget_package.packages[k].source == "winget"
      )
    ])
    error_message = "非固定 winget アプリ 5 種は version=null, scope=\"\", source=\"winget\" のはず"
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
