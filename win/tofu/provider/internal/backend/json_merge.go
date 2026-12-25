package backend

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"math/big"
	"reflect"
	"sort"
	"strings"
)

// JSONLeaf represents a single leaf entry inside a JSON object tree.
// Primitives (string, bool, number, null), arrays, and empty objects ({}) are treated as leaves.
type JSONLeaf struct {
	Path  []string
	Value any
}

// JSONConflict describes a 3-way conflict on a single managed JSON leaf path.
type JSONConflict struct {
	Path        []string
	BaseDesc    string
	ActualDesc  string
	DesiredDesc string
}

// ParseJSONObject parses a JSON string and verifies that the root value is a JSON object
// with no trailing tokens. Leading UTF-8 BOM is tolerated for Windows config files.
func ParseJSONObject(raw string) (map[string]any, error) {
	cleaned := strings.TrimPrefix(raw, "\ufeff")
	cleaned = strings.TrimSpace(cleaned)
	if cleaned == "" {
		return nil, errors.New("JSON content is empty; expected a JSON object")
	}

	dec := json.NewDecoder(strings.NewReader(cleaned))
	dec.UseNumber()

	var v any
	if err := dec.Decode(&v); err != nil {
		return nil, fmt.Errorf("invalid JSON: %w", err)
	}
	var trailing any
	if err := dec.Decode(&trailing); err != io.EOF {
		return nil, errors.New("invalid JSON: unexpected trailing content after root object")
	}
	obj, ok := v.(map[string]any)
	if !ok || obj == nil {
		return nil, errors.New("JSON root must be an object ({...})")
	}
	return obj, nil
}

// CanonicalJSON returns a deterministic compact JSON representation with sorted keys
// and HTML characters unescaped.
func CanonicalJSON(v any) (string, error) {
	var buf bytes.Buffer
	enc := json.NewEncoder(&buf)
	enc.SetEscapeHTML(false)
	if err := enc.Encode(v); err != nil {
		return "", fmt.Errorf("encode canonical JSON: %w", err)
	}
	return strings.TrimSuffix(buf.String(), "\n"), nil
}

// FormatJSONFile formats a JSON object deterministically with 2-space indentation and trailing LF.
func FormatJSONFile(obj map[string]any) ([]byte, error) {
	if obj == nil {
		obj = map[string]any{}
	}
	var buf bytes.Buffer
	enc := json.NewEncoder(&buf)
	enc.SetEscapeHTML(false)
	enc.SetIndent("", "  ")
	if err := enc.Encode(obj); err != nil {
		return nil, fmt.Errorf("format JSON file: %w", err)
	}
	return buf.Bytes(), nil
}

// DeepCopyJSON creates a deep copy of decoded JSON values (maps, slices, primitives).
func DeepCopyJSON(v any) any {
	switch x := v.(type) {
	case map[string]any:
		out := make(map[string]any, len(x))
		for k, val := range x {
			out[k] = DeepCopyJSON(val)
		}
		return out
	case []any:
		out := make([]any, len(x))
		for i, val := range x {
			out[i] = DeepCopyJSON(val)
		}
		return out
	default:
		return v
	}
}

// DeepCopyJSONObject creates a deep copy of a JSON object map.
func DeepCopyJSONObject(obj map[string]any) map[string]any {
	if obj == nil {
		return map[string]any{}
	}
	return DeepCopyJSON(obj).(map[string]any)
}

// JSONValuesEqual compares two decoded JSON values for semantic equality,
// handling json.Number accurately (e.g. 1 == 1.0 and exact 64-bit integers).
func JSONValuesEqual(a, b any) bool {
	if a == nil && b == nil {
		return true
	}
	if a == nil || b == nil {
		return false
	}

	if na, okA := toJSONNumberString(a); okA {
		nb, okB := toJSONNumberString(b)
		if !okB {
			return false
		}
		if na == nb {
			return true
		}
		ra, okRA := new(big.Rat).SetString(na)
		rb, okRB := new(big.Rat).SetString(nb)
		if okRA && okRB {
			return ra.Cmp(rb) == 0
		}
		return false
	}

	switch av := a.(type) {
	case string:
		bv, ok := b.(string)
		return ok && av == bv
	case bool:
		bv, ok := b.(bool)
		return ok && av == bv
	case []any:
		bv, ok := b.([]any)
		if !ok || len(av) != len(bv) {
			return false
		}
		for i := range av {
			if !JSONValuesEqual(av[i], bv[i]) {
				return false
			}
		}
		return true
	case map[string]any:
		bv, ok := b.(map[string]any)
		if !ok || len(av) != len(bv) {
			return false
		}
		for k, aval := range av {
			bval, exists := bv[k]
			if !exists || !JSONValuesEqual(aval, bval) {
				return false
			}
		}
		return true
	default:
		return reflect.DeepEqual(a, b)
	}
}

func toJSONNumberString(v any) (string, bool) {
	switch n := v.(type) {
	case json.Number:
		return n.String(), true
	case int:
		return fmt.Sprintf("%d", n), true
	case int64:
		return fmt.Sprintf("%d", n), true
	case float64:
		return fmt.Sprintf("%g", n), true
	default:
		return "", false
	}
}

// CollectJSONLeaves walks a JSON object in deterministic sorted key order and returns all leaves.
// A non-empty nested object is traversed recursively; primitives, arrays, null, and empty objects
// are emitted as leaf values.
func CollectJSONLeaves(obj map[string]any) []JSONLeaf {
	var leaves []JSONLeaf
	collectLeavesRec(obj, nil, &leaves)
	return leaves
}

func collectLeavesRec(obj map[string]any, prefix []string, out *[]JSONLeaf) {
	keys := make([]string, 0, len(obj))
	for k := range obj {
		keys = append(keys, k)
	}
	sort.Strings(keys)

	for _, k := range keys {
		p := make([]string, len(prefix)+1)
		copy(p, prefix)
		p[len(prefix)] = k

		v := obj[k]
		if sub, isObj := v.(map[string]any); isObj && len(sub) > 0 {
			collectLeavesRec(sub, p, out)
			continue
		}
		*out = append(*out, JSONLeaf{
			Path:  p,
			Value: v,
		})
	}
}

// jsonPathKey encodes a path as an unambiguous RFC 6901 JSON Pointer for map keys.
func jsonPathKey(path []string) string {
	var b strings.Builder
	for _, seg := range path {
		b.WriteByte('/')
		seg = strings.ReplaceAll(seg, "~", "~0")
		seg = strings.ReplaceAll(seg, "/", "~1")
		b.WriteString(seg)
	}
	return b.String()
}

// FormatJSONPath formats a JSON leaf path for human-readable diagnostics.
func FormatJSONPath(path []string) string {
	var b strings.Builder
	for i, seg := range path {
		needsQuote := seg == "" || strings.ContainsAny(seg, ". \t\n[]\"")
		if needsQuote {
			fmt.Fprintf(&b, "[%q]", seg)
		} else {
			if i > 0 {
				b.WriteByte('.')
			}
			b.WriteString(seg)
		}
	}
	return b.String()
}

func formatValueBrief(v any) string {
	s, err := CanonicalJSON(v)
	if err != nil {
		return fmt.Sprintf("%v", v)
	}
	return s
}

func lookupJSONPath(obj map[string]any, path []string) (val any, exists bool, nonObjAncPath []string, nonObjAncVal any) {
	if obj == nil || len(path) == 0 {
		return nil, false, nil, nil
	}
	cur := obj
	for i := 0; i < len(path)-1; i++ {
		next, ok := cur[path[i]]
		if !ok {
			return nil, false, nil, nil
		}
		nextMap, isMap := next.(map[string]any)
		if !isMap {
			anc := make([]string, i+1)
			copy(anc, path[:i+1])
			return nil, false, anc, next
		}
		cur = nextMap
	}
	v, ok := cur[path[len(path)-1]]
	return v, ok, nil, nil
}

func setJSONPath(obj map[string]any, path []string, val any) {
	if len(path) == 0 {
		return
	}
	cur := obj
	for i := 0; i < len(path)-1; i++ {
		seg := path[i]
		next, ok := cur[seg]
		nextMap, isMap := next.(map[string]any)
		if !ok || !isMap {
			nextMap = map[string]any{}
			cur[seg] = nextMap
		}
		cur = nextMap
	}
	cur[path[len(path)-1]] = DeepCopyJSON(val)
}

func deleteJSONPath(obj map[string]any, path []string) bool {
	if obj == nil || len(path) == 0 {
		return false
	}
	cur := obj
	for i := 0; i < len(path)-1; i++ {
		next, ok := cur[path[i]]
		if !ok {
			return false
		}
		nextMap, isMap := next.(map[string]any)
		if !isMap {
			return false
		}
		cur = nextMap
	}
	last := path[len(path)-1]
	if _, ok := cur[last]; !ok {
		return false
	}
	delete(cur, last)
	return true
}

func deleteJSONPathAndPrune(obj map[string]any, path []string) bool {
	if !deleteJSONPath(obj, path) {
		return false
	}
	for depth := len(path) - 1; depth >= 1; depth-- {
		anc := path[:depth]
		v, ok, _, _ := lookupJSONPath(obj, anc)
		if !ok {
			break
		}
		m, isMap := v.(map[string]any)
		if !isMap || len(m) > 0 {
			break
		}
		deleteJSONPath(obj, anc)
	}
	return true
}

// ExtractManagedSubset extracts only the leaves referenced by template from doc.
// Unmanaged keys in doc are completely excluded.
func ExtractManagedSubset(doc, template map[string]any) map[string]any {
	out := map[string]any{}
	if doc == nil {
		return out
	}
	for _, leaf := range CollectJSONLeaves(template) {
		val, exists, nonObjPath, nonObjVal := lookupJSONPath(doc, leaf.Path)
		if nonObjPath != nil {
			setJSONPath(out, nonObjPath, nonObjVal)
			continue
		}
		if exists {
			setJSONPath(out, leaf.Path, val)
		}
	}
	return out
}

// ExtractPreviousValues captures the pre-existing values in doc for every managed leaf in desired.
// If an ancestor of a desired leaf exists in doc as a non-object or an explicit empty object ({}),
// that ancestor is recorded so it can be faithfully restored if all managed children are later removed.
func ExtractPreviousValues(doc, desired map[string]any) map[string]any {
	prev := map[string]any{}
	if doc == nil {
		return prev
	}
	for _, leaf := range CollectJSONLeaves(desired) {
		recordPreviousForLeaf(doc, leaf.Path, prev)
	}
	return prev
}

func recordPreviousForLeaf(doc map[string]any, path []string, prev map[string]any) {
	if doc == nil || len(path) == 0 {
		return
	}
	cur := doc
	for i := 0; i < len(path)-1; i++ {
		next, ok := cur[path[i]]
		if !ok {
			return
		}
		nextMap, isMap := next.(map[string]any)
		if !isMap {
			anc := path[:i+1]
			if _, already, _, _ := lookupJSONPath(prev, anc); !already {
				setJSONPath(prev, anc, next)
			}
			return
		}
		if len(nextMap) == 0 {
			anc := path[:i+1]
			if _, already, _, _ := lookupJSONPath(prev, anc); !already {
				setJSONPath(prev, anc, map[string]any{})
			}
			return
		}
		cur = nextMap
	}
	if val, ok := cur[path[len(path)-1]]; ok {
		if _, already, nonObj, _ := lookupJSONPath(prev, path); !already && nonObj == nil {
			setJSONPath(prev, path, val)
		}
	}
}

// AllManagedLeavesMatch reports whether every leaf in desired already exists in doc with an equal value.
func AllManagedLeavesMatch(doc, desired map[string]any) bool {
	if doc == nil {
		return false
	}
	for _, leaf := range CollectJSONLeaves(desired) {
		val, exists, nonObjPath, _ := lookupJSONPath(doc, leaf.Path)
		if nonObjPath != nil || !exists {
			return false
		}
		if !JSONValuesEqual(val, leaf.Value) {
			return false
		}
	}
	return true
}

func pathHasPrefix(path, prefix []string) bool {
	if len(prefix) > len(path) {
		return false
	}
	for i := range prefix {
		if path[i] != prefix[i] {
			return false
		}
	}
	return true
}

// DetectJSONUpdateConflicts checks all managed leaves in base (both retained/changed and removed)
// against the current disk document doc. Unmanaged keys in doc never produce conflicts.
func DetectJSONUpdateConflicts(doc, base, desired, prev map[string]any) []JSONConflict {
	baseLeaves := CollectJSONLeaves(base)
	desiredLeaves := CollectJSONLeaves(desired)
	desiredByKey := make(map[string]JSONLeaf, len(desiredLeaves))
	for _, dl := range desiredLeaves {
		desiredByKey[jsonPathKey(dl.Path)] = dl
	}

	var conflicts []JSONConflict
	for _, bl := range baseLeaves {
		key := jsonPathKey(bl.Path)
		baseDesc := formatValueBrief(bl.Value)

		// 1. Exact same leaf path exists in desired.
		if dl, inDesired := desiredByKey[key]; inDesired {
			actualVal, exists, nonObjPath, nonObjVal := lookupJSONPath(doc, bl.Path)
			if nonObjPath != nil {
				conflicts = append(conflicts, JSONConflict{
					Path:        bl.Path,
					BaseDesc:    baseDesc,
					ActualDesc:  fmt.Sprintf("(親 %s が非オブジェクト: %s)", FormatJSONPath(nonObjPath), formatValueBrief(nonObjVal)),
					DesiredDesc: formatValueBrief(dl.Value),
				})
				continue
			}
			if !exists {
				conflicts = append(conflicts, JSONConflict{
					Path:        bl.Path,
					BaseDesc:    baseDesc,
					ActualDesc:  "(削除済み)",
					DesiredDesc: formatValueBrief(dl.Value),
				})
				continue
			}
			if !JSONValuesEqual(actualVal, bl.Value) && !JSONValuesEqual(actualVal, dl.Value) {
				conflicts = append(conflicts, JSONConflict{
					Path:        bl.Path,
					BaseDesc:    baseDesc,
					ActualDesc:  formatValueBrief(actualVal),
					DesiredDesc: formatValueBrief(dl.Value),
				})
			}
			continue
		}

		// 2. Check if a structural change in desired covers this base leaf (ancestor or descendant).
		if coveringDesired, covered := findStructuralMatch(bl.Path, desiredLeaves); covered {
			actualVal, exists, nonObjPath, nonObjVal := lookupJSONPath(doc, bl.Path)
			// Check whether doc already matches the new desired structural target.
			desiredValOnDisk, dExists, dNonObj, _ := lookupJSONPath(doc, coveringDesired.Path)
			if dNonObj == nil && dExists && JSONValuesEqual(desiredValOnDisk, coveringDesired.Value) {
				continue
			}
			if nonObjPath != nil {
				conflicts = append(conflicts, JSONConflict{
					Path:        bl.Path,
					BaseDesc:    baseDesc,
					ActualDesc:  fmt.Sprintf("(親 %s が非オブジェクト: %s)", FormatJSONPath(nonObjPath), formatValueBrief(nonObjVal)),
					DesiredDesc: formatValueBrief(coveringDesired.Value),
				})
				continue
			}
			if !exists {
				conflicts = append(conflicts, JSONConflict{
					Path:        bl.Path,
					BaseDesc:    baseDesc,
					ActualDesc:  "(削除済み)",
					DesiredDesc: formatValueBrief(coveringDesired.Value),
				})
				continue
			}
			if !JSONValuesEqual(actualVal, bl.Value) {
				conflicts = append(conflicts, JSONConflict{
					Path:        bl.Path,
					BaseDesc:    baseDesc,
					ActualDesc:  formatValueBrief(actualVal),
					DesiredDesc: formatValueBrief(coveringDesired.Value),
				})
			}
			continue
		}

		// 3. Leaf was removed from managed_json -> will be restored from prev or deleted.
		if c, hasConflict := checkRemovalConflict(doc, bl, prev); hasConflict {
			conflicts = append(conflicts, c)
		}
	}
	return conflicts
}

func findStructuralMatch(basePath []string, desiredLeaves []JSONLeaf) (JSONLeaf, bool) {
	for _, dl := range desiredLeaves {
		if pathHasPrefix(basePath, dl.Path) || pathHasPrefix(dl.Path, basePath) {
			return dl, true
		}
	}
	return JSONLeaf{}, false
}

// DetectJSONDestroyConflicts checks all managed leaves in base against the current disk document doc.
func DetectJSONDestroyConflicts(doc, base, prev map[string]any) []JSONConflict {
	var conflicts []JSONConflict
	for _, bl := range CollectJSONLeaves(base) {
		if c, hasConflict := checkRemovalConflict(doc, bl, prev); hasConflict {
			conflicts = append(conflicts, c)
		}
	}
	return conflicts
}

func checkRemovalConflict(doc map[string]any, bl JSONLeaf, prev map[string]any) (JSONConflict, bool) {
	baseDesc := formatValueBrief(bl.Value)
	prevVal, hasPrev, prevNonObjPath, prevNonObjVal := lookupJSONPath(prev, bl.Path)

	desiredDesc := "(削除)"
	if hasPrev {
		desiredDesc = fmt.Sprintf("(復元: %s)", formatValueBrief(prevVal))
	} else if prevNonObjPath != nil {
		desiredDesc = fmt.Sprintf("(親 %s を復元: %s)", FormatJSONPath(prevNonObjPath), formatValueBrief(prevNonObjVal))
	}

	actualVal, exists, nonObjPath, nonObjVal := lookupJSONPath(doc, bl.Path)
	if nonObjPath != nil {
		// If the ancestor on disk already equals the recorded previous non-object value, no conflict.
		if prevNonObjPath != nil && jsonPathKey(nonObjPath) == jsonPathKey(prevNonObjPath) && JSONValuesEqual(nonObjVal, prevNonObjVal) {
			return JSONConflict{}, false
		}
		return JSONConflict{
			Path:        bl.Path,
			BaseDesc:    baseDesc,
			ActualDesc:  fmt.Sprintf("(親 %s が非オブジェクト: %s)", FormatJSONPath(nonObjPath), formatValueBrief(nonObjVal)),
			DesiredDesc: desiredDesc,
		}, true
	}

	if !exists {
		if !hasPrev && prevNonObjPath == nil {
			// Already absent and had no previous value -> no conflict.
			return JSONConflict{}, false
		}
		return JSONConflict{
			Path:        bl.Path,
			BaseDesc:    baseDesc,
			ActualDesc:  "(削除済み)",
			DesiredDesc: desiredDesc,
		}, true
	}

	if JSONValuesEqual(actualVal, bl.Value) {
		return JSONConflict{}, false
	}
	if hasPrev && JSONValuesEqual(actualVal, prevVal) {
		return JSONConflict{}, false
	}

	return JSONConflict{
		Path:        bl.Path,
		BaseDesc:    baseDesc,
		ActualDesc:  formatValueBrief(actualVal),
		DesiredDesc: desiredDesc,
	}, true
}

// ApplyJSONMerge merges desired into a copy of doc while preserving all unmanaged keys.
// Keys present in base but absent from desired are restored from prev (or deleted, pruning
// empty intermediate objects that did not exist previously). Newly added desired keys record
// any pre-existing disk values into the returned nextPrev map.
func ApplyJSONMerge(doc, base, desired, prev map[string]any) (merged map[string]any, nextPrev map[string]any) {
	merged = DeepCopyJSONObject(doc)
	nextPrev = DeepCopyJSONObject(prev)

	baseLeaves := CollectJSONLeaves(base)
	desiredLeaves := CollectJSONLeaves(desired)

	baseKeys := make(map[string]bool, len(baseLeaves))
	for _, bl := range baseLeaves {
		baseKeys[jsonPathKey(bl.Path)] = true
	}
	desiredKeys := make(map[string]bool, len(desiredLeaves))
	desiredAncestors := make(map[string]bool)
	for _, dl := range desiredLeaves {
		desiredKeys[jsonPathKey(dl.Path)] = true
		for depth := 1; depth < len(dl.Path); depth++ {
			desiredAncestors[jsonPathKey(dl.Path[:depth])] = true
		}
	}

	// Step 1: Revert leaves removed from desired.
	var removedLeaves []JSONLeaf
	for _, bl := range baseLeaves {
		if !desiredKeys[jsonPathKey(bl.Path)] {
			removedLeaves = append(removedLeaves, bl)
		}
	}
	revertLeavesInPlace(merged, removedLeaves, nextPrev, desiredAncestors)

	// Step 2: Capture previous values for newly added desired leaves.
	for _, dl := range desiredLeaves {
		if !baseKeys[jsonPathKey(dl.Path)] {
			recordPreviousForLeaf(merged, dl.Path, nextPrev)
		}
	}

	// Step 3: Write all desired leaves.
	for _, dl := range desiredLeaves {
		setJSONPath(merged, dl.Path, dl.Value)
	}

	return merged, nextPrev
}

// RevertJSONMerge removes all managed leaves in base from a copy of doc, restoring previous values
// from prev where present and pruning intermediate objects that became empty and did not exist before.
func RevertJSONMerge(doc, base, prev map[string]any) map[string]any {
	reverted := DeepCopyJSONObject(doc)
	prevCopy := DeepCopyJSONObject(prev)
	revertLeavesInPlace(reverted, CollectJSONLeaves(base), prevCopy, nil)
	return reverted
}

func revertLeavesInPlace(doc map[string]any, leaves []JSONLeaf, prev map[string]any, protectedAncestors map[string]bool) {
	candidateAncestors := make(map[string][]string)

	for _, leaf := range leaves {
		prevVal, hasPrev, _, _ := lookupJSONPath(prev, leaf.Path)
		if hasPrev {
			setJSONPath(doc, leaf.Path, prevVal)
			deleteJSONPathAndPrune(prev, leaf.Path)
		} else {
			deleteJSONPath(doc, leaf.Path)
			for depth := 1; depth < len(leaf.Path); depth++ {
				anc := make([]string, depth)
				copy(anc, leaf.Path[:depth])
				candidateAncestors[jsonPathKey(anc)] = anc
			}
		}
	}

	// Process candidate ancestors deepest-first so empty nested objects collapse bottom-up.
	ancList := make([][]string, 0, len(candidateAncestors))
	for _, anc := range candidateAncestors {
		ancList = append(ancList, anc)
	}
	sort.Slice(ancList, func(i, j int) bool {
		if len(ancList[i]) != len(ancList[j]) {
			return len(ancList[i]) > len(ancList[j])
		}
		return jsonPathKey(ancList[i]) < jsonPathKey(ancList[j])
	})

	for _, anc := range ancList {
		if protectedAncestors[jsonPathKey(anc)] {
			continue
		}
		curVal, exists, _, _ := lookupJSONPath(doc, anc)
		if !exists {
			continue
		}
		curMap, isMap := curVal.(map[string]any)
		if !isMap || len(curMap) > 0 {
			continue
		}
		if prevVal, hasPrev, _, _ := lookupJSONPath(prev, anc); hasPrev {
			// Restore previous non-object value or preserve pre-existing empty object ({}).
			setJSONPath(doc, anc, prevVal)
			deleteJSONPathAndPrune(prev, anc)
		} else {
			deleteJSONPath(doc, anc)
		}
	}
}

// FormatJSONConflicts formats one or more leaf-level 3-way conflicts with diffs and 3-choice guidance.
func FormatJSONConflicts(operation, filePath string, conflicts []JSONConflict) string {
	var diffBuf strings.Builder
	names := make([]string, 0, len(conflicts))
	for _, c := range conflicts {
		p := FormatJSONPath(c.Path)
		names = append(names, p)
		diffBuf.WriteString(SimpleLineDiff("actual ("+p+")", c.ActualDesc, "desired/base ("+p+")", c.DesiredDesc))
	}
	first := conflicts[0]
	target := fmt.Sprintf("%s (%d キー衝突: %s)", filePath, len(conflicts), strings.Join(names, ", "))
	return FormatConflictDetail(operation, target, first.BaseDesc, first.ActualDesc, first.DesiredDesc, diffBuf.String(), "")
}
