package pwshguard

import (
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"strings"
)

const (
	// EnvEnabled activates PowerShell guard interception when this binary is invoked as pwsh.exe / powershell.exe.
	EnvEnabled = "DOTFILES_E2E_PWSH_GUARD_MODE"
	// EnvHTTP sets the simulated HTTP UserChoice ProgId (e.g. "LinkPickerURL" or "ChromeHTML").
	EnvHTTP = "DOTFILES_E2E_DEFAULT_BROWSER_HTTP"
	// EnvHTTPS sets the simulated HTTPS UserChoice ProgId.
	EnvHTTPS = "DOTFILES_E2E_DEFAULT_BROWSER_HTTPS"
	// EnvError, when non-empty, simulates a registry read error (fail-closed verification).
	EnvError = "DOTFILES_E2E_DEFAULT_BROWSER_ERROR"
	// EnvRealShell points to the real pwsh.exe or powershell.exe for forwarding non-guard commands.
	EnvRealShell = "DOTFILES_E2E_REAL_SHELL"
)

// IsDefaultBrowserQuery reports whether argv represents win/runner's READ_DEFAULT_BROWSER_SCRIPT invocation.
func IsDefaultBrowserQuery(args []string) bool {
	for i := 0; i < len(args); i++ {
		if strings.EqualFold(args[i], "-Command") && i+1 < len(args) {
			script := args[i+1]
			return strings.Contains(script, "UrlAssociations") && strings.Contains(script, "UserChoice")
		}
	}
	return false
}

// Run intercepts LinkPickerDefaultBrowserGuard PowerShell queries and forwards all other commands
// transparently to EnvRealShell.
func Run(args []string, stdout, stderr io.Writer) int {
	if IsDefaultBrowserQuery(args) {
		if simErr := strings.TrimSpace(os.Getenv(EnvError)); simErr != "" {
			_, _ = fmt.Fprintf(stdout, "error: %s\n", simErr)
			return 1
		}
		httpProgID := strings.TrimSpace(os.Getenv(EnvHTTP))
		httpsProgID := strings.TrimSpace(os.Getenv(EnvHTTPS))
		_, _ = fmt.Fprintf(stdout, "http=%s\nhttps=%s\n", httpProgID, httpsProgID)
		return 0
	}

	realShell := strings.TrimSpace(os.Getenv(EnvRealShell))
	if realShell == "" {
		_, _ = fmt.Fprintf(stderr, "pwsh guard stub error: %s is not set for non-guard command\n", EnvRealShell)
		return 2
	}
	cmd := exec.Command(realShell, args...)
	cmd.Stdin = os.Stdin
	cmd.Stdout = stdout
	cmd.Stderr = stderr
	if err := cmd.Run(); err != nil {
		var exitErr *exec.ExitError
		if errors.As(err, &exitErr) {
			return exitErr.ExitCode()
		}
		_, _ = fmt.Fprintf(stderr, "pwsh guard stub forward error: %v\n", err)
		return 1
	}
	return 0
}
