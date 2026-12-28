package backend

import (
	"context"
	"os/exec"
	"runtime"
	"strings"
	"testing"
	"time"
)

func TestParseAndFormatJSONObject(t *testing.T) {
	// Valid object with UTF-8 BOM and HTML characters
	raw := "\ufeff" + `{"z": 1, "a": "x < y & z > 0", "nested": {"k": true}}`
	obj, err := ParseJSONObject(raw)
	if err != nil {
		t.Fatalf("ParseJSONObject failed: %v", err)
	}
	formatted, err := FormatJSONFile(obj)
	if err != nil {
		t.Fatalf("FormatJSONFile failed: %v", err)
	}
	want := "{\n  \"a\": \"x < y & z > 0\",\n  \"nested\": {\n    \"k\": true\n  },\n  \"z\": 1\n}\n"
	if string(formatted) != want {
		t.Fatalf("FormatJSONFile mismatch:\ngot:\n%s\nwant:\n%s", string(formatted), want)
	}

	// Reject non-objects and malformed inputs
	for _, bad := range []string{
		"",
		"   ",
		"null",
		"[]",
		`[1, 2]`,
		`"hello"`,
		"123",
		"true",
		`{"a": 1} trailing`,
		`{"a": }`,
	} {
		if _, err := ParseJSONObject(bad); err == nil {
			t.Fatalf("expected error for invalid JSON object %q", bad)
		}
	}
}

func TestJSONValuesEqualNumbersArraysAndObjects(t *testing.T) {
	a, _ := ParseJSONObject(`{"n": 1, "big": 9007199254740993, "arr": [1, "x"], "empty": {}, "nil": null}`)
	b, _ := ParseJSONObject(`{"n": 1.0, "big": 9007199254740993, "arr": [1.0, "x"], "empty": {}, "nil": null}`)
	if !JSONValuesEqual(a, b) {
		t.Fatal("expected semantically equal JSON objects to compare equal")
	}

	c, _ := ParseJSONObject(`{"big": 9007199254740992}`)
	if JSONValuesEqual(a["big"], c["big"]) {
		t.Fatal("expected distinct 64-bit integers not to lose precision")
	}

	d, _ := ParseJSONObject(`{"arr": ["x", 1]}`)
	if JSONValuesEqual(a["arr"], d["arr"]) {
		t.Fatal("expected array comparison to be order-sensitive")
	}
}

func TestJSONMergeRevertNestedKeysSpecialCharsAndEmptyAncestors(t *testing.T) {
	initial, err := ParseJSONObject(`{
		"userKey": "keep-me",
		"editor.fontSize": 12,
		"a/b~c": "orig-special",
		"nested": {
			"unmanaged": 42,
			"existingLeaf": "orig",
			"nullLeaf": null
		},
		"wasEmpty": {},
		"wasScalar": "scalar-orig",
		"arr": [1, 2]
	}`)
	if err != nil {
		t.Fatal(err)
	}
	desired1, err := ParseJSONObject(`{
		"editor.fontSize": 14,
		"a/b~c": "managed-special",
		"nested": {
			"existingLeaf": "managed",
			"nullLeaf": "non-null",
			"newLeaf": true
		},
		"brandNew": {
			"deep": {
				"flag": "on"
			}
		},
		"wasEmpty": {
			"added": 1
		},
		"wasScalar": {
			"child": "v1"
		},
		"arr": [3, 4, 5],
		"explicitEmpty": {}
	}`)
	if err != nil {
		t.Fatal(err)
	}

	prev1 := ExtractPreviousValues(initial, desired1)
	merged1, _ := ApplyJSONMerge(initial, map[string]any{}, desired1, map[string]any{})

	// Unmanaged keys preserved
	if merged1["userKey"] != "keep-me" {
		t.Fatalf("userKey lost: %#v", merged1["userKey"])
	}
	nestedMap := merged1["nested"].(map[string]any)
	if !JSONValuesEqual(nestedMap["unmanaged"], 42) {
		t.Fatalf("nested.unmanaged lost: %#v", nestedMap["unmanaged"])
	}
	if !AllManagedLeavesMatch(merged1, desired1) {
		t.Fatal("expected AllManagedLeavesMatch after ApplyJSONMerge")
	}

	// Simulate user editing unmanaged keys on disk -> zero update conflicts
	merged1["userKey"] = "user-edited"
	nestedMap["userAdded"] = "hello"

	// Update: remove editor.fontSize, brandNew.deep.flag, nested.nullLeaf; change arr
	desired2, err := ParseJSONObject(`{
		"a/b~c": "managed-special-v2",
		"nested": {
			"existingLeaf": "managed",
			"newLeaf": false
		},
		"wasEmpty": {
			"added": 1
		},
		"wasScalar": {
			"child": "v1"
		},
		"arr": [9],
		"explicitEmpty": {}
	}`)
	if err != nil {
		t.Fatal(err)
	}

	if conflicts := DetectJSONUpdateConflicts(merged1, desired1, desired2, prev1); len(conflicts) != 0 {
		t.Fatalf("expected 0 conflicts when only unmanaged keys changed, got %+v", conflicts)
	}

	merged2, prev2 := ApplyJSONMerge(merged1, desired1, desired2, prev1)
	if !JSONValuesEqual(merged2["editor.fontSize"], 12) {
		t.Fatalf("expected editor.fontSize restored to 12, got %#v", merged2["editor.fontSize"])
	}
	if _, exists := merged2["brandNew"]; exists {
		t.Fatalf("expected empty intermediate object brandNew pruned, got %#v", merged2["brandNew"])
	}
	nested2 := merged2["nested"].(map[string]any)
	if val, exists := nested2["nullLeaf"]; !exists || val != nil {
		t.Fatalf("expected nested.nullLeaf restored to null, got exists=%v val=%#v", exists, val)
	}
	if merged2["userKey"] != "user-edited" || nested2["userAdded"] != "hello" {
		t.Fatal("expected user unmanaged edits preserved across update")
	}

	// Full revert (Destroy)
	if conflicts := DetectJSONDestroyConflicts(merged2, desired2, prev2); len(conflicts) != 0 {
		t.Fatalf("expected 0 destroy conflicts, got %+v", conflicts)
	}
	reverted := RevertJSONMerge(merged2, desired2, prev2)

	if reverted["a/b~c"] != "orig-special" {
		t.Fatalf("expected a/b~c restored, got %#v", reverted["a/b~c"])
	}
	if reverted["wasScalar"] != "scalar-orig" {
		t.Fatalf("expected wasScalar restored from nested object back to scalar, got %#v", reverted["wasScalar"])
	}
	wasEmpty, ok := reverted["wasEmpty"].(map[string]any)
	if !ok || len(wasEmpty) != 0 {
		t.Fatalf("expected pre-existing empty object wasEmpty preserved as {}, got %#v", reverted["wasEmpty"])
	}
	if _, exists := reverted["explicitEmpty"]; exists {
		t.Fatalf("expected newly created explicitEmpty deleted, got %#v", reverted["explicitEmpty"])
	}
	wantArr, _ := ParseJSONObject(`{"arr":[1,2]}`)
	if !JSONValuesEqual(reverted["arr"], wantArr["arr"]) {
		t.Fatalf("expected arr restored to [1,2], got %#v", reverted["arr"])
	}
	if reverted["userKey"] != "user-edited" {
		t.Fatalf("expected userKey preserved after destroy, got %#v", reverted["userKey"])
	}
}

func TestJSONConflictDetectionScenarios(t *testing.T) {
	base, _ := ParseJSONObject(`{"theme": "dark", "nested": {"font": "Cascadia", "size": 12}}`)
	desired, _ := ParseJSONObject(`{"theme": "dark", "nested": {"font": "JetBrains"}}`)
	prev, _ := ParseJSONObject(`{"theme": "system"}`)

	// 1. User manually changed nested.font on disk -> conflict on update & destroy
	doc1, _ := ParseJSONObject(`{"theme": "dark", "nested": {"font": "ManualFont", "size": 12}, "unmanaged": 1}`)
	updConflicts := DetectJSONUpdateConflicts(doc1, base, desired, prev)
	if len(updConflicts) != 1 || FormatJSONPath(updConflicts[0].Path) != "nested.font" {
		t.Fatalf("expected conflict on nested.font, got %+v", updConflicts)
	}
	detail := FormatJSONConflicts("更新 (update)", "settings.json", updConflicts)
	if !strings.Contains(detail, "nested.font") || !strings.Contains(detail, "解決方法") {
		t.Fatalf("unexpected conflict detail:\n%s", detail)
	}

	// 2. User manually changed nested.font to ALREADY equal desired -> no conflict on font
	doc2, _ := ParseJSONObject(`{"theme": "dark", "nested": {"font": "JetBrains", "size": 12}}`)
	if c := DetectJSONUpdateConflicts(doc2, base, desired, prev); len(c) != 0 {
		t.Fatalf("expected no conflict when actual == desired, got %+v", c)
	}

	// 3. User manually edited removed key nested.size -> conflict because update wants to delete it
	doc3, _ := ParseJSONObject(`{"theme": "dark", "nested": {"font": "Cascadia", "size": 18}}`)
	upd3 := DetectJSONUpdateConflicts(doc3, base, desired, prev)
	if len(upd3) != 1 || FormatJSONPath(upd3[0].Path) != "nested.size" {
		t.Fatalf("expected conflict on removed key nested.size, got %+v", upd3)
	}

	// 4. User manually deleted managed key theme (which had prev="system") -> conflict on destroy
	doc4, _ := ParseJSONObject(`{"nested": {"font": "Cascadia", "size": 12}}`)
	del4 := DetectJSONDestroyConflicts(doc4, base, prev)
	if len(del4) != 1 || FormatJSONPath(del4[0].Path) != "theme" {
		t.Fatalf("expected destroy conflict on deleted key with prev, got %+v", del4)
	}
}

func TestCompareVersionAndPolicyValidation(t *testing.T) {
	if err := ValidateVersionPolicy("exact"); err != nil {
		t.Fatalf("exact should be valid: %v", err)
	}
	if err := ValidateVersionPolicy("at_least"); err != nil {
		t.Fatalf("at_least should be valid: %v", err)
	}
	for _, bad := range []string{"", "latest", "gte", "AT_LEAST"} {
		if err := ValidateVersionPolicy(bad); err == nil {
			t.Fatalf("expected ValidateVersionPolicy(%q) to fail", bad)
		}
	}

	cases := []struct {
		a, b string
		want int
	}{
		// Basic SemVer
		{"1.2.3", "1.2.3", 0},
		{"1.2.3", "1.2.4", -1},
		{"1.2.4", "1.2.3", 1},
		{"1.10.0", "1.2.0", 1},
		{"2.0.0", "1.99.99", 1},

		// 4-part Windows versions and trailing zeros
		{"1.2.3.4", "1.2.3.4", 0},
		{"1.2.3.4", "1.2.3.5", -1},
		{"10.0.22621.1", "10.0.19045.9999", 1},
		{"1.2.3", "1.2.3.0", 0},
		{"1.2", "1.2.0.0", 0},
		{"1.2.3", "1.2.3.1", -1},
		{"1.2.3.0", "1.2.3", 0},

		// Leading v / V and whitespace
		{"v1.2.3", "1.2.3", 0},
		{"V2.0.0", "v1.9.9", 1},
		{"  v1.2.3.4  ", "1.2.3.4", 0},

		// Build metadata ignored
		{"1.2.3+build.1", "1.2.3+build.999", 0},
		{"1.2.3+abc", "1.2.3", 0},
		{"1.2.3-rc.1+sha.111", "1.2.3-rc.1+sha.222", 0},

		// Pre-release ordering (SemVer 2.0.0)
		{"1.0.0-alpha", "1.0.0-alpha.1", -1},
		{"1.0.0-alpha.1", "1.0.0-alpha.beta", -1},
		{"1.0.0-alpha.beta", "1.0.0-beta", -1},
		{"1.0.0-beta", "1.0.0-beta.2", -1},
		{"1.0.0-beta.2", "1.0.0-beta.11", -1},
		{"1.0.0-beta.11", "1.0.0-rc.1", -1},
		{"1.0.0-rc.1", "1.0.0", -1},
		{"1.0.0", "1.0.0-rc.1", 1},
		{"1.0.0-1", "1.0.0-alpha", -1},
		{"1.0.0-alpha", "1.0.0-1", 1},
		{"1.0.0-01", "1.0.0-1", 0},

		// Large numeric components (no overflow)
		{"2026122501.0.0", "2026122502.0.0", -1},
		{"99999999999999999999.0.0", "99999999999999999998.0.0", 1},
	}

	for _, tc := range cases {
		got, err := CompareVersion(tc.a, tc.b)
		if err != nil {
			t.Fatalf("CompareVersion(%q, %q) unexpected error: %v", tc.a, tc.b, err)
		}
		if got != tc.want {
			t.Errorf("CompareVersion(%q, %q) = %d, want %d", tc.a, tc.b, got, tc.want)
		}
		ok, err := VersionAtLeast(tc.a, tc.b)
		if err != nil {
			t.Fatalf("VersionAtLeast(%q, %q) unexpected error: %v", tc.a, tc.b, err)
		}
		if ok != (tc.want >= 0) {
			t.Errorf("VersionAtLeast(%q, %q) = %v, want %v", tc.a, tc.b, ok, tc.want >= 0)
		}
	}

	for _, invalid := range []string{
		"",
		"   ",
		"Unknown",
		"v",
		"ver1.2.3",
		"1.2.",
		".1.2",
		"1..2",
		"1.2.3-",
		"1.2.3+",
		"1.2.3-alpha..1",
		"1.2.3-bad space",
		"abc.1.2",
	} {
		if _, err := ParseVersion(invalid); err == nil {
			t.Errorf("expected ParseVersion(%q) to fail", invalid)
		}
	}
}

func TestExtractVersionFromOutputAndDefaultCommandRunner(t *testing.T) {
	cases := []struct {
		name   string
		raw    string
		want   string
		wantOK bool
	}{
		{name: "plain_semver", raw: "1.6.4\r\n", want: "1.6.4", wantOK: true},
		{name: "leading_v", raw: "v1.6.4\n", want: "1.6.4", wantOK: true},
		{name: "tool_prefix", raw: "agy 1.6.4 (abc123)\n", want: "1.6.4", wantOK: true},
		{name: "banner_with_standalone_line", raw: "Antigravity CLI\n1.6.4\n", want: "1.6.4", wantOK: true},
		{name: "four_part_version", raw: "version=10.4.0.0\n", want: "10.4.0.0", wantOK: true},
		{name: "prerelease_version", raw: "cli version v2.0.0-rc.1+build.42\n", want: "2.0.0-rc.1+build.42", wantOK: true},
		{name: "skip_invalid_token_take_next", raw: "bad 1.2.3- good 1.6.4\n", want: "1.6.4", wantOK: true},
		{name: "reject_date_only", raw: "2026-12-28\n", want: "", wantOK: false},
		{name: "reject_integer_only", raw: "42\n", want: "", wantOK: false},
		{name: "reject_empty", raw: "   \n", want: "", wantOK: false},
		{name: "reject_glued_identifier", raw: "foo1.2.3\n", want: "", wantOK: false},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			got, ok := ExtractVersionFromOutput(tc.raw)
			if ok != tc.wantOK || got != tc.want {
				t.Fatalf("ExtractVersionFromOutput(%q) = (%q, %v), want (%q, %v)", tc.raw, got, ok, tc.want, tc.wantOK)
			}
		})
	}

	// DefaultCommandRunner validation and context cancellation
	if _, err := DefaultCommandRunner(context.Background(), nil); err == nil {
		t.Fatal("expected error for empty argv")
	}
	if _, err := DefaultCommandRunner(context.Background(), []string{"   "}); err == nil {
		t.Fatal("expected error for blank executable")
	}

	// Verify direct execution without shell interpretation (metacharacters passed literally)
	if runtime.GOOS != "windows" {
		if echoPath, err := exec.LookPath("echo"); err == nil {
			out, err := DefaultCommandRunner(context.Background(), []string{echoPath, "1.6.4;echo_injected"})
			if err != nil {
				t.Fatalf("DefaultCommandRunner(echo) failed: %v", err)
			}
			if strings.TrimSpace(out) != "1.6.4;echo_injected" {
				t.Fatalf("expected literal argument without shell expansion, got %q", out)
			}
		}

		// Verify canceled context aborts immediately
		canceledCtx, cancel := context.WithCancel(context.Background())
		cancel()
		if _, err := DefaultCommandRunner(canceledCtx, []string{"sleep", "10"}); err == nil {
			t.Fatal("expected error on canceled context")
		}
		// Verify short timeout aborts promptly
		timeoutCtx, timeoutCancel := context.WithTimeout(context.Background(), 50*time.Millisecond)
		defer timeoutCancel()
		if _, err := DefaultCommandRunner(timeoutCtx, []string{"sleep", "5"}); err == nil {
			t.Fatal("expected timeout error")
		}
	}
}
