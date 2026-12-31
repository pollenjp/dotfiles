variable "repo_root" {
  type        = string
  description = "Path to the dotfiles repository clone root (contains win/runner/groups.json and win/pins.json)."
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

variable "system_root" {
  type        = string
  default     = "C:\\Windows"
  description = "Windows SystemRoot directory path (used for System32\\conhost.exe in scheduled tasks)."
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
  description = "Default GitHub PR assignee ('@me' or GitHub username, or null) written to pr-assignee.json and claude-env (PJP_PR_ASSIGNEE)."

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

variable "herdr_app_home" {
  type        = string
  default     = ""
  description = "Optional override for herdr-app home directory (defaults to <user_profile>\\.config\\herdr-app)."
}

variable "t3_clear_claude_entrypoint" {
  type        = bool
  default     = false
  description = "Whether to set CLAUDE_CODE_ENTRYPOINT='' in T3 Code settings.json ([t3Code] clearClaudeEntrypoint)."
}

variable "link_picker_desktop_shortcut" {
  type        = bool
  default     = false
  description = "Whether to include the DesktopShortcut MSI feature for link-picker ([linkPicker] desktopShortcut)."
}

variable "link_picker_user_path" {
  type        = bool
  default     = false
  description = "Whether to include the UserPath MSI feature for link-picker ([linkPicker] userPath)."
}

variable "pjpd_json_dispatcher" {
  type        = bool
  default     = true
  description = "Whether to include the JsonDispatcher MSI feature for pJPD ([pjpd] jsonDispatcher)."
}

variable "cua_driver_version" {
  type        = string
  default     = ""
  description = "Optional override Cua Driver version when pilot_steps includes cua-driver (defaults to pinned version in win/pins.json)."
}

variable "cua_driver_sha256" {
  type        = string
  default     = ""
  description = "Optional override Cua Driver zip SHA-256 (defaults to pinned SHA-256 in win/pins.json)."
}

variable "cua_driver_url" {
  type        = string
  default     = ""
  description = "Optional override URL for Cua Driver binary zip (defaults to upstream release URL)."
}

variable "cc_pages_version" {
  type        = string
  default     = ""
  description = "Optional override cc-pages version when pilot_steps includes cc-pages (defaults to pinned version in win/pins.json)."
}

variable "cc_pages_arch" {
  type        = string
  default     = "amd64"
  description = "Target CPU architecture for cc-pages release zip: amd64 or arm64."

  validation {
    condition     = contains(["amd64", "arm64"], var.cc_pages_arch)
    error_message = "cc_pages_arch must be one of: amd64, arm64."
  }
}

variable "cc_pages_sha256" {
  type        = string
  default     = ""
  description = "Optional override cc-pages zip SHA-256 (defaults to pinned SHA-256 in win/pins.json)."
}

variable "cc_pages_url" {
  type        = string
  default     = ""
  description = "Optional override URL for cc-pages release zip (defaults to upstream GitHub Release URL)."
}

variable "cc_pages_port" {
  type        = number
  default     = null
  nullable    = true
  description = "Optional TCP port for cc-pages serve written to ~/.config/cc-pages/config.toml ([ccPages] port)."

  validation {
    condition = (
      var.cc_pages_port == null
      ? true
      : (
        floor(var.cc_pages_port) == var.cc_pages_port
        && var.cc_pages_port >= 1
        && var.cc_pages_port <= 65535
      )
    )
    error_message = "cc_pages_port must be null or an integer between 1 and 65535."
  }
}

variable "cc_pages_task_name" {
  type        = string
  default     = "cc-pages-serve"
  description = "Scheduled task name prefix for cc-pages serve under root folder '\\' (current user SID is appended as '<name>-<SID>')."
}

variable "notion_profile" {
  type        = string
  default     = null
  nullable    = true
  description = "Default Notion profile name ([notion] profile) written to notion.json when pilot_steps includes notion."

  validation {
    condition = (
      var.notion_profile == null
      ? true
      : can(regex("^[a-z0-9][a-z0-9_-]*$", var.notion_profile))
    )
    error_message = "notion_profile must be null or match ^[a-z0-9][a-z0-9_-]*$ (profile name in profiles.toml)."
  }
}

variable "notion_routes" {
  type        = map(string)
  default     = {}
  description = "Per-host Notion routing overrides ([notion.routes], e.g. { \"owner/*\" = \"profile\" }) written to notion.json."
}

variable "notion_override" {
  type        = any
  default     = {}
  description = "Per-profile Notion setting overrides ([notion.override.<profile>]) written to notion.json (must be a map/object)."

  validation {
    condition     = var.notion_override != null && can(keys(var.notion_override))
    error_message = "notion_override must be an object/map (e.g. {} or { work = { devTracker = { linkFromRepo = true } } })."
  }
}

variable "hc_core_at_logon" {
  type        = bool
  default     = false
  description = "Whether to register the hc-core-at-logon scheduled task ([herdr] coreAtLogon) when pilot_steps includes hc-core-at-logon."
}

variable "hc_core_at_logon_task_name" {
  type        = string
  default     = "hc-core-at-logon"
  description = "Scheduled task name prefix for hc-core-at-logon under root folder '\\' (current user SID is appended as '<name>-<SID>')."
}

variable "mupdf_version" {
  type        = string
  default     = ""
  description = "Optional override MuPDF version when pilot_steps includes mupdf (defaults to pinned version in win/pins.json)."
}

variable "mupdf_sha256" {
  type        = string
  default     = ""
  description = "Optional override MuPDF zip SHA-256 (defaults to pinned SHA-256 in win/pins.json)."
}

variable "mupdf_url" {
  type        = string
  default     = ""
  description = "Optional override URL for MuPDF release zip (defaults to upstream release URL)."
}

variable "gcloud_version" {
  type        = string
  default     = ""
  description = "Optional override Google Cloud CLI version when pilot_steps includes gcloud (defaults to pinned version in win/pins.json)."
}

variable "gcloud_sha256" {
  type        = string
  default     = ""
  description = "Optional override Google Cloud CLI zip SHA-256 (defaults to pinned SHA-256 in win/pins.json)."
}

variable "gcloud_url" {
  type        = string
  default     = ""
  description = "Optional override URL for Google Cloud CLI bundled-python zip (defaults to upstream GCS URL)."
}
