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
    condition     = output.manage_orca_settings == false && output.manage_cua_driver == false
    error_message = "pilot_steps 空のときパイロットリソースは作成されないはず"
  }

  assert {
    condition     = length(windotfiles_env_var.orca_telemetry_disabled) == 0
    error_message = "orca_telemetry_disabled は 0 件のはず"
  }
}

run "pilot_orca_settings_creates_env_vars_when_enabled" {
  command = apply

  variables {
    group       = "minimum"
    tools       = { windowsOrca = true }
    pilot_steps = ["orca-settings"]
  }

  assert {
    condition     = output.manage_orca_settings == true
    error_message = "windowsOrca = true かつ pilot_steps に orca-settings があるため有効になるはず"
  }

  assert {
    condition     = length(windotfiles_env_var.orca_telemetry_disabled) == 1
    error_message = "ORCA_TELEMETRY_DISABLED が 1 件作成されるはず"
  }

  assert {
    condition     = length(windotfiles_env_var.do_not_track) == 1
    error_message = "DO_NOT_TRACK が 1 件作成されるはず"
  }

  assert {
    condition     = contains(tolist(output.managed_step_ids), "orca-settings")
    error_message = "managed_step_ids に orca-settings が含まれるはず"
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
    condition     = length(windotfiles_release_binary.cua_driver) == 1
    error_message = "cua_driver バイナリリソースが 1 件作成されるはず"
  }

  assert {
    condition     = length(windotfiles_user_path.cua_driver) == 1
    error_message = "cua_driver の user_path リソースが 1 件作成されるはず"
  }

  assert {
    condition     = length(windotfiles_managed_file.cua_driver_manifest) == 1
    error_message = "cua_driver の manifest ファイルリソースが 1 件作成されるはず"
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

run "invalid_group_fails_validation" {
  command = plan

  variables {
    group = "unknown-group"
  }

  expect_failures = [
    var.group,
  ]
}
