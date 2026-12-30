package pwshguard

import (
	"bytes"
	"strings"
	"testing"
)

func TestGuardInterceptsDefaultBrowserQuery(t *testing.T) {
	guardArgs := []string{
		"-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command",
		`[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice', $false)`,
	}
	if !IsDefaultBrowserQuery(guardArgs) {
		t.Fatal("expected IsDefaultBrowserQuery to match")
	}
	if IsDefaultBrowserQuery([]string{"-Command", "Write-Output 'hello'"}) {
		t.Fatal("non-guard command should not match")
	}

	t.Setenv(EnvHTTP, "LinkPickerURL")
	t.Setenv(EnvHTTPS, "ChromeHTML")
	t.Setenv(EnvError, "")
	var out, errBuf bytes.Buffer
	code := Run(guardArgs, &out, &errBuf)
	if code != 0 {
		t.Fatalf("expected exit 0, got %d (stderr=%s)", code, errBuf.String())
	}
	if got := strings.TrimSpace(out.String()); got != "http=LinkPickerURL\nhttps=ChromeHTML" {
		t.Fatalf("unexpected stdout: %q", got)
	}

	t.Setenv(EnvError, "simulated-ucpd-error")
	out.Reset()
	code = Run(guardArgs, &out, &errBuf)
	if code != 1 || !strings.Contains(out.String(), "error: simulated-ucpd-error") {
		t.Fatalf("expected error exit 1, got code=%d out=%q", code, out.String())
	}
}
