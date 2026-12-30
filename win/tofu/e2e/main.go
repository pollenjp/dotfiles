package main

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/config"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/pwshguard"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/runner"
	"github.com/pollenjp/dotfiles/win/tofu/e2e/internal/wingetstub"
)

func main() {
	// Multi-call stub dispatch: when copied as winget.exe, agy.exe, or (with guard env set)
	// pwsh.exe / powershell.exe into an isolated per-case PATH directory, act as that stub
	// without requiring a Go toolchain at E2E runtime.
	base := strings.ToLower(filepath.Base(os.Args[0]))
	switch {
	case base == "winget" || base == "winget.exe":
		os.Exit(wingetstub.RunWinget(os.Args[1:], os.Stdout, os.Stderr))
	case base == "agy" || base == "agy.exe":
		os.Exit(wingetstub.RunAgy(os.Args[1:], os.Stdout, os.Stderr))
	case (base == "pwsh" || base == "pwsh.exe" || base == "powershell" || base == "powershell.exe") &&
		os.Getenv(pwshguard.EnvEnabled) == "1":
		os.Exit(pwshguard.Run(os.Args[1:], os.Stdout, os.Stderr))
	}

	opts, err := config.ParseArgs(os.Args[1:], os.Stderr)
	if err != nil {
		_, _ = fmt.Fprintf(os.Stderr, "win-tofu-e2e: %v\n", err)
		os.Exit(2)
	}

	suite, err := runner.NewSuite(opts, os.Stdout)
	if err != nil {
		_, _ = fmt.Fprintf(os.Stderr, "win-tofu-e2e: %v\n", err)
		os.Exit(2)
	}

	rep, err := suite.Run(context.Background())
	if err != nil {
		_, _ = fmt.Fprintf(os.Stderr, "win-tofu-e2e: %v\n", err)
		os.Exit(1)
	}

	_, _ = fmt.Fprintf(os.Stdout, "\nSummary: %d passed, %d failed, %d skipped (total %d, %.1fs)\nReport: %s\n",
		rep.Summary.Passed, rep.Summary.Failed, rep.Summary.Skipped, rep.Summary.Total,
		float64(rep.DurationMS)/1000.0,
		filepath.Join(suite.OutDir, "e2e-report.json"),
	)
	if rep.HasFailures() {
		os.Exit(1)
	}
}
