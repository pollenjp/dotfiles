variable "repo_root" {
  type        = string
  description = "Path to the dotfiles repository clone root (contains win/runner/groups.json)."
}

variable "group" {
  type        = string
  default     = "minimum"
  description = "Host setting group: minimum, almost, or all."

  validation {
    condition     = contains(["minimum", "almost", "all"], var.group)
    error_message = "group must be one of: minimum, almost, all."
  }
}

variable "tools" {
  type        = map(bool)
  default     = {}
  description = "Per-host tool switch overrides merged on top of the selected group defaults from win/runner/groups.json."
}

variable "user_profile" {
  type        = string
  description = "Windows USERPROFILE directory path."
}

variable "local_app_data" {
  type        = string
  description = "Windows LOCALAPPDATA directory path."
}

variable "pilot_steps" {
  type        = set(string)
  default     = []
  description = "Existing win/runner step IDs delegated to OpenTofu in Phase 1 (strangler migration). Supported: orca-settings, cua-driver."

  validation {
    condition     = length(setsubtract(var.pilot_steps, toset(["orca-settings", "cua-driver"]))) == 0
    error_message = "Phase 1 pilot_steps supports only: orca-settings, cua-driver."
  }
}

variable "cua_driver_version" {
  type        = string
  default     = "0.73.7"
  description = "Pinned Cua Driver version when pilot_steps includes cua-driver."
}

variable "cua_driver_sha256" {
  type        = string
  default     = "6c631eabe1504c613d16567a2df245c441a7f37f11ca7818416e5085f9b2d8c3"
  description = "Pinned Cua Driver zip SHA-256."
}

variable "cua_driver_url" {
  type        = string
  default     = ""
  description = "Optional override URL for Cua Driver binary zip (defaults to upstream release URL)."
}
