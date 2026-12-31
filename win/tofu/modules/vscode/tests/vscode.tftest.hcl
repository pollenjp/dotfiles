mock_provider "windotfiles" {}

variables {
  user_profile    = "C:\\Users\\example"
  settings_source = "./tests/fixtures/valid-settings.json"
}

run "enabled_defaults_deploy_settings_and_extensions_without_keybindings" {
  command = apply

  assert {
    condition     = output.vscode_user_dir == "C:\\Users\\example\\AppData\\Roaming\\Code\\User"
    error_message = "app_data 省略時は <user_profile>\\AppData\\Roaming\\Code\\User になるはず"
  }

  assert {
    condition     = output.settings_path == "C:\\Users\\example\\AppData\\Roaming\\Code\\User\\settings.json"
    error_message = "settings_path が期待どおりのはず"
  }

  assert {
    condition     = output.keybindings_path == null
    error_message = "keybindings_source 省略時は keybindings_path が null のはず"
  }

  assert {
    condition = (
      length(windotfiles_winget_package.vscode) == 1
      && windotfiles_winget_package.vscode[0].package_id == "Microsoft.VisualStudioCode"
      && windotfiles_winget_package.vscode[0].version == null
      && windotfiles_winget_package.vscode[0].version_policy == "exact"
      && windotfiles_winget_package.vscode[0].version_command == null
      && windotfiles_winget_package.vscode[0].source == "winget"
      && windotfiles_winget_package.vscode[0].scope == ""
      && output.package_id == "Microsoft.VisualStudioCode"
    )
    error_message = "既定 (enabled=true, manage_package=true) では Microsoft.VisualStudioCode の winget パッケージが modules/base 互換属性で構成されるはず"
  }

  assert {
    condition = (
      length(windotfiles_managed_file.settings) == 1
      && windotfiles_managed_file.settings[0].path == "C:\\Users\\example\\AppData\\Roaming\\Code\\User\\settings.json"
      && windotfiles_managed_file.settings[0].source == "./tests/fixtures/valid-settings.json"
      && length(windotfiles_managed_file.keybindings) == 0
    )
    error_message = "settings.json のみ配置され keybindings.json は 0 件のはず"
  }

  assert {
    condition = (
      output.declared_extensions == tomap({
        "example.demo-ext"    = "1.0.0"
        "golang.go"           = "0.46.1"
        "hashicorp.terraform" = "2.34.3"
      })
    )
    error_message = "extensions.allowed から '*' を除外し、小文字正規化＋配列先頭要素で declared_extensions を組み立てるはず"
  }

  assert {
    condition = (
      length(windotfiles_vscode_extensions.managed) == 1
      && windotfiles_vscode_extensions.managed[0].extensions == tomap({
        "example.demo-ext"    = "1.0.0"
        "golang.go"           = "0.46.1"
        "hashicorp.terraform" = "2.34.3"
      })
      && windotfiles_vscode_extensions.managed[0].prune_unmanaged == true
      && windotfiles_vscode_extensions.managed[0].code_command == null
    )
    error_message = "windotfiles_vscode_extensions が既定 prune_unmanaged=true, code_command=null で構成されるはず"
  }
}

run "custom_app_data_keybindings_prune_false_and_code_command" {
  command = apply

  variables {
    user_profile       = "C:\\Users\\example\\"
    app_data           = "D:\\Profiles\\example\\Roaming\\"
    keybindings_source = "./tests/fixtures/valid-keybindings.json"
    prune_unmanaged    = false
    code_command       = "C:\\Tools\\VSCode\\bin\\code.cmd"
  }

  assert {
    condition = (
      output.vscode_user_dir == "D:\\Profiles\\example\\Roaming\\Code\\User"
      && output.settings_path == "D:\\Profiles\\example\\Roaming\\Code\\User\\settings.json"
      && output.keybindings_path == "D:\\Profiles\\example\\Roaming\\Code\\User\\keybindings.json"
    )
    error_message = "app_data 上書きと末尾スラッシュ除去が反映されるはず"
  }

  assert {
    condition = (
      length(windotfiles_winget_package.vscode) == 1
      && windotfiles_winget_package.vscode[0].package_id == "Microsoft.VisualStudioCode"
      && windotfiles_winget_package.vscode[0].version == null
      && windotfiles_winget_package.vscode[0].version_policy == "exact"
      && windotfiles_winget_package.vscode[0].version_command == null
      && windotfiles_winget_package.vscode[0].source == "winget"
      && windotfiles_winget_package.vscode[0].scope == ""
      && output.package_id == "Microsoft.VisualStudioCode"
    )
    error_message = "既定 (enabled=true, manage_package=true) では Microsoft.VisualStudioCode の winget パッケージが modules/base 互換属性で構成されるはず"
  }

  assert {
    condition = (
      length(windotfiles_managed_file.settings) == 1
      && length(windotfiles_managed_file.keybindings) == 1
      && windotfiles_managed_file.keybindings[0].path == "D:\\Profiles\\example\\Roaming\\Code\\User\\keybindings.json"
      && windotfiles_managed_file.keybindings[0].source == "./tests/fixtures/valid-keybindings.json"
      && length(windotfiles_vscode_extensions.managed) == 1
      && windotfiles_vscode_extensions.managed[0].prune_unmanaged == false
      && windotfiles_vscode_extensions.managed[0].code_command == "C:\\Tools\\VSCode\\bin\\code.cmd"
    )
    error_message = "keybindings_source・prune_unmanaged=false・code_command が反映されるはず"
  }
}

run "manage_package_false_skips_winget_package_but_manages_settings_and_extensions" {
  command = apply

  variables {
    manage_package = false
  }

  assert {
    condition = (
      length(windotfiles_winget_package.vscode) == 0
      && output.package_id == null
      && output.package_origin == null
      && output.package_installed_version == null
    )
    error_message = "manage_package = false のときは windotfiles_winget_package.vscode が 0 件でパッケージ関連 output は null のはず"
  }

  assert {
    condition = (
      length(windotfiles_managed_file.settings) == 1
      && length(windotfiles_vscode_extensions.managed) == 1
    )
    error_message = "manage_package = false でも settings.json と拡張機能管理は有効なまま構成されるはず"
  }
}

run "enabled_false_creates_zero_resources" {
  command = apply

  variables {
    enabled            = false
    settings_source    = "./tests/fixtures/does-not-exist.json"
    keybindings_source = "./tests/fixtures/valid-keybindings.json"
  }

  assert {
    condition = (
      length(windotfiles_winget_package.vscode) == 0
      && length(windotfiles_managed_file.settings) == 0
      && length(windotfiles_managed_file.keybindings) == 0
      && length(windotfiles_vscode_extensions.managed) == 0
      && length(output.declared_extensions) == 0
      && length(output.installed_extensions) == 0
      && length(output.unmanaged_extensions) == 0
      && output.package_id == null
      && output.package_origin == null
      && output.package_installed_version == null
    )
    error_message = "enabled = false のときは全リソース 0 件かつ空マップ・null 出力になるはず"
  }
}

run "empty_extensions_allowed_is_valid" {
  command = apply

  variables {
    settings_source = "./tests/fixtures/empty-allowed-settings.json"
  }

  assert {
    condition = (
      length(output.declared_extensions) == 0
      && length(windotfiles_vscode_extensions.managed) == 1
      && length(windotfiles_vscode_extensions.managed[0].extensions) == 0
    )
    error_message = "'*': false のみの空許可リストでも有効な構成になるはず"
  }
}

run "invalid_bool_in_extensions_allowed_fails" {
  command = plan

  variables {
    settings_source = "./tests/fixtures/invalid-bool-entry.json"
  }

  expect_failures = [
    windotfiles_vscode_extensions.managed,
  ]
}

run "invalid_string_in_extensions_allowed_fails" {
  command = plan

  variables {
    settings_source = "./tests/fixtures/invalid-string-entry.json"
  }

  expect_failures = [
    windotfiles_vscode_extensions.managed,
  ]
}

run "invalid_empty_array_in_extensions_allowed_fails" {
  command = plan

  variables {
    settings_source = "./tests/fixtures/invalid-empty-array.json"
  }

  expect_failures = [
    windotfiles_vscode_extensions.managed,
  ]
}

run "missing_extensions_allowed_fails" {
  command = plan

  variables {
    settings_source = "./tests/fixtures/invalid-missing-allowed.json"
  }

  expect_failures = [
    windotfiles_vscode_extensions.managed,
  ]
}

run "duplicate_case_extension_id_fails" {
  command = plan

  variables {
    settings_source = "./tests/fixtures/invalid-duplicate-case.json"
  }

  expect_failures = [
    windotfiles_vscode_extensions.managed,
  ]
}

run "invalid_extension_id_fails" {
  command = plan

  variables {
    settings_source = "./tests/fixtures/invalid-extension-id.json"
  }

  expect_failures = [
    windotfiles_vscode_extensions.managed,
  ]
}

run "unreadable_settings_source_fails" {
  command = plan

  variables {
    settings_source = "./tests/fixtures/nonexistent.json"
  }

  expect_failures = [
    windotfiles_vscode_extensions.managed,
  ]
}

run "blank_user_profile_fails_validation" {
  command = plan

  variables {
    user_profile = "   "
  }

  expect_failures = [
    var.user_profile,
  ]
}

run "blank_code_command_fails_validation" {
  command = plan

  variables {
    code_command = "   "
  }

  expect_failures = [
    var.code_command,
  ]
}
