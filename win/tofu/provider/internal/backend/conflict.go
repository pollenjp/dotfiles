package backend

import (
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"os"
	"strings"
	"time"
)

// ConflictMarker is a machine-readable prefix emitted in ModifyPlan Diagnostic summaries
// when a 3-way conflict blocks an update or destroy.
// dotfiles-ref.LINT.IfChange(windotfiles-conflict-marker)
const ConflictMarker = "[DOTFILES_CONFLICT_3WAY]"

// dotfiles-ref.LINT.ThenChange(win/runner/src/steps/tofu.rs:windotfiles-conflict-marker)

// SHA256Hex computes the lowercase hex SHA-256 digest of b.
func SHA256Hex(b []byte) string {
	sum := sha256.Sum256(b)
	return hex.EncodeToString(sum[:])
}

// HasUpdateConflict reports whether a 3-way conflict exists on update:
// the actual value on disk/system exists, differs from the last applied base,
// and also differs from the newly desired value.
func HasUpdateConflict(baseHash, actualHash, desiredHash string) bool {
	if actualHash == "" || baseHash == "" {
		return false
	}
	return actualHash != baseHash && actualHash != desiredHash
}

// HasDestroyConflict reports whether a 3-way conflict exists on destroy:
// the actual value on disk/system still exists and differs from the last applied base.
func HasDestroyConflict(baseHash, actualHash string) bool {
	if actualHash == "" || baseHash == "" {
		return false
	}
	return actualHash != baseHash
}

// FormatConflictDetail builds a human-readable conflict explanation with a compact diff
// and the three safe resolution paths.
func FormatConflictDetail(operation, target, baseDesc, actualDesc, desiredDesc, diffText, resourceHint string) string {
	var b strings.Builder
	fmt.Fprintf(&b, "3-way 衝突を検知したため %s を停止しました。\n", operation)
	fmt.Fprintf(&b, "対象: %s\n", target)
	fmt.Fprintf(&b, "  Base (前回適用): %s\n", baseDesc)
	fmt.Fprintf(&b, "  Actual (現地値): %s\n", actualDesc)
	if desiredDesc != "" {
		fmt.Fprintf(&b, "  Desired (期待値): %s\n", desiredDesc)
	}
	if strings.TrimSpace(diffText) != "" {
		b.WriteString("\n差分 (Actual vs Desired/Base):\n")
		b.WriteString(diffText)
		if !strings.HasSuffix(diffText, "\n") {
			b.WriteString("\n")
		}
	}
	b.WriteString("\n解決方法 (3 択):\n")
	if resourceHint != "" {
		fmt.Fprintf(&b, "  1. 現地変更を取り込む: dotfiles import tofu %s\n", resourceHint)
	} else {
		b.WriteString("  1. 現地変更を取り込む: dotfiles import tofu <resource_address>\n")
	}
	b.WriteString("  2. 退避バックアップを作って強制適用/撤去する: dotfiles apply --force (または DOTFILES_FORCE=1)\n")
	b.WriteString("  3. 実物を残して管理外へ外す: main.tf に removed { from = <address>; lifecycle { destroy = false } } を書く (または tofu state rm)\n")
	return b.String()
}

// SimpleLineDiff produces a concise line-oriented diff between actual and expected texts.
func SimpleLineDiff(actualLabel, actualText, expectedLabel, expectedText string) string {
	if actualText == expectedText {
		return ""
	}
	aLines := splitLines(actualText)
	eLines := splitLines(expectedText)

	var b strings.Builder
	fmt.Fprintf(&b, "--- %s\n", actualLabel)
	fmt.Fprintf(&b, "+++ %s\n", expectedLabel)

	maxLines := len(aLines)
	if len(eLines) > maxLines {
		maxLines = len(eLines)
	}
	const limit = 40
	emitted := 0
	for i := 0; i < maxLines; i++ {
		var al, el string
		hasA := i < len(aLines)
		hasE := i < len(eLines)
		if hasA {
			al = aLines[i]
		}
		if hasE {
			el = eLines[i]
		}
		if hasA && hasE && al == el {
			continue
		}
		if emitted >= limit {
			fmt.Fprintf(&b, "... (以下省略: 差分行数が %d 行を超えました)\n", limit)
			break
		}
		if hasA {
			fmt.Fprintf(&b, "-%s\n", al)
			emitted++
		}
		if hasE {
			fmt.Fprintf(&b, "+%s\n", el)
			emitted++
		}
	}
	return b.String()
}

func splitLines(s string) []string {
	if s == "" {
		return nil
	}
	normalized := strings.ReplaceAll(s, "\r\n", "\n")
	normalized = strings.TrimSuffix(normalized, "\n")
	return strings.Split(normalized, "\n")
}

// BackupFile copies srcPath to `<srcPath>.dotfiles-bak-<YYYYMMDDHHMMSS>` and returns the backup path.
func BackupFile(srcPath string, now time.Time) (string, error) {
	data, err := os.ReadFile(srcPath)
	if err != nil {
		return "", fmt.Errorf("backup read %s: %w", srcPath, err)
	}
	stamp := now.Format("20060102150405")
	backupPath := fmt.Sprintf("%s.dotfiles-bak-%s", srcPath, stamp)
	for i := 1; i < 100; i++ {
		if _, statErr := os.Stat(backupPath); os.IsNotExist(statErr) {
			break
		}
		backupPath = fmt.Sprintf("%s.dotfiles-bak-%s-%d", srcPath, stamp, i)
	}
	if err := os.WriteFile(backupPath, data, 0o600); err != nil {
		return "", fmt.Errorf("backup write %s: %w", backupPath, err)
	}
	return backupPath, nil
}
