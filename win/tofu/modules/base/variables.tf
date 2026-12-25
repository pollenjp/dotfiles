variable "repo_root" {
  type        = string
  description = "Path to the dotfiles repository clone root (contains win/runner/groups.json and win/*/Install-*.ps1)."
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
  description = "Existing win/runner step IDs (1:1 with StepInfo::id) delegated to OpenTofu via strangler migration. Validated against local.supported_pilot_steps in check.pilot_steps_known."
}

variable "pr_assignee" {
  type        = string
  default     = null
  nullable    = true
  description = "Default GitHub PR assignee ('@me' or GitHub username, or null) written to pr-assignee.json when pilot_steps includes pr-assignee."

  validation {
    condition = (
      var.pr_assignee == null
      ? true
      : (
        var.pr_assignee == "@me"
        || can(regex("^[A-Za-z0-9]([A-Za-z0-9-]{0,37}[A-Za-z0-9])?$", var.pr_assignee))
      )
    )
    error_message = "pr_assignee must be null, '@me', or a valid GitHub username."
  }
}

variable "claude_tokens" {
  type = map(object({
    label = optional(string)
    item  = optional(string)
  }))
  default     = {}
  description = "Claude token placement metadata declarations ([claude.tokens.<name>]) written to claude-tokens.json when pilot_steps includes claude-tokens."

  validation {
    condition = alltrue([
      for name, t in var.claude_tokens : (
        !contains(["default", "account", "selector"], name)
        && !startswith(name, "sk-ant-")
        && can(regex("^[a-z0-9][a-z0-9_-]{0,31}$", name))
        && (
          t.label == null
          ? true
          : (!startswith(t.label, "sk-ant-") && can(regex("^[a-z0-9][a-z0-9._-]{0,63}$", t.label)))
        )
        && (
          t.item == null
          ? true
          : can(regex("^op://[^/\\x00-\\x1f\\x7f]+/[^/\\x00-\\x1f\\x7f]+/[^/\\x00-\\x1f\\x7f]+(/[^/\\x00-\\x1f\\x7f]+)?$", t.item))
        )
      )
    ])
    error_message = "claude_tokens keys and fields must match dotfiles [claude.tokens] schema (no raw secrets or reserved names)."
  }
}

variable "github_tokens" {
  type = map(object({
    account = string
    label   = optional(string)
    item    = optional(string)
  }))
  default     = {}
  description = "GitHub token placement metadata declarations ([github.tokens.<host>]) written to github-tokens.json when pilot_steps includes github-tokens."

  validation {
    condition = alltrue([
      for host, t in var.github_tokens : (
        !can(regex("^(ghp_|gho_|ghu_|ghs_|ghr_|github_pat_)", host))
        && can(regex("^[a-z0-9]([a-z0-9.-]{0,62}[a-z0-9])?$", host))
        && !can(regex("^(ghp_|gho_|ghu_|ghs_|ghr_|github_pat_)", t.account))
        && can(regex("^[A-Za-z0-9]([A-Za-z0-9-]{0,37}[A-Za-z0-9])?$", t.account))
        && (
          t.label == null
          ? true
          : (
            !can(regex("^(ghp_|gho_|ghu_|ghs_|ghr_|github_pat_)", t.label))
            && can(regex("^[a-z0-9][a-z0-9._-]{0,63}$", t.label))
          )
        )
        && (
          t.item == null
          ? true
          : can(regex("^op://[^/\\x00-\\x1f\\x7f]+/[^/\\x00-\\x1f\\x7f]+/[^/\\x00-\\x1f\\x7f]+(/[^/\\x00-\\x1f\\x7f]+)?$", t.item))
        )
      )
    ])
    error_message = "github_tokens keys and fields must match dotfiles [github.tokens] schema (no raw token prefixes)."
  }
}

variable "mise_shims_dir" {
  type        = string
  default     = ""
  description = "Optional override directory for mise shims when pilot_steps includes mise-shims-path (defaults to <local_app_data>\\mise\\shims)."
}

variable "cua_driver_version" {
  type        = string
  default     = ""
  description = "Optional override Cua Driver version when pilot_steps includes cua-driver (defaults to pinned version in win/cua-driver/Install-CuaDriver.ps1)."
}

variable "cua_driver_sha256" {
  type        = string
  default     = ""
  description = "Optional override Cua Driver zip SHA-256 (defaults to pinned SHA-256 in win/cua-driver/Install-CuaDriver.ps1)."
}

variable "cua_driver_url" {
  type        = string
  default     = ""
  description = "Optional override URL for Cua Driver binary zip (defaults to upstream release URL)."
}
