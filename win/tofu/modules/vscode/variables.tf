variable "user_profile" {
  type        = string
  description = "Windows USERPROFILE directory path."

  validation {
    condition     = trimspace(var.user_profile) != ""
    error_message = "user_profile must not be empty."
  }
}

variable "app_data" {
  type        = string
  default     = null
  nullable    = true
  description = "Optional Windows APPDATA (Roaming) directory path. Defaults to <user_profile>\\AppData\\Roaming."

  validation {
    condition     = var.app_data == null ? true : trimspace(var.app_data) != ""
    error_message = "app_data must not be empty when set."
  }
}

variable "settings_source" {
  type        = string
  description = "Path to the canonical VS Code settings.json file (Single Source of Truth for settings and extensions.allowed)."

  validation {
    condition     = trimspace(var.settings_source) != ""
    error_message = "settings_source must not be empty."
  }
}

variable "keybindings_source" {
  type        = string
  default     = null
  nullable    = true
  description = "Optional path to the canonical VS Code keybindings.json file. Managed only when non-null."

  validation {
    condition     = var.keybindings_source == null ? true : trimspace(var.keybindings_source) != ""
    error_message = "keybindings_source must not be empty when set."
  }
}

variable "prune_unmanaged" {
  type        = bool
  default     = true
  nullable    = false
  description = "Whether to automatically uninstall VS Code extensions not declared in settings.json extensions.allowed on apply."
}

variable "code_command" {
  type        = string
  default     = null
  nullable    = true
  description = "Optional explicit path or command name for the VS Code CLI (code.cmd / code)."

  validation {
    condition     = var.code_command == null ? true : trimspace(var.code_command) != ""
    error_message = "code_command must not be empty when set."
  }
}

variable "manage_package" {
  type        = bool
  default     = true
  nullable    = false
  description = "Whether to manage the VS Code application package installation via winget (Microsoft.VisualStudioCode)."
}

variable "enabled" {
  type        = bool
  default     = true
  nullable    = false
  description = "Whether to enable VS Code package, settings, and extensions management."
}
