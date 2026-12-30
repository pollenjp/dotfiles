terraform {
  required_version = ">= 1.13.0"

  required_providers {
    windotfiles = {
      source = "registry.opentofu.org/pollenjp/windotfiles"
      # dotfiles-ref.LINT.IfChange(windotfiles-provider-version)
      version = "0.1.0"
      # dotfiles-ref.LINT.ThenChange(win/runner/src/steps/tofu.rs:windotfiles-provider-version, win/tofu/modules/vscode/versions.tf:windotfiles-provider-version, win/tofu/templates/minimum/main.tf.tmpl:windotfiles-provider-version, .github/workflows/win-tofu.yml:windotfiles-provider-version)
    }
  }
}
