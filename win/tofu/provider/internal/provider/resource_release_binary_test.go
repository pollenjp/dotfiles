package provider_test

import (
	"archive/zip"
	"bytes"
	"context"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync/atomic"
	"testing"

	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/tfsdk"
	"github.com/hashicorp/terraform-plugin-go/tftypes"

	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/backend"
	"github.com/pollenjp/dotfiles/win/tofu/provider/internal/provider"
)

type customZipEntry struct {
	name          string
	body          string
	isDir         bool
	isSymlink     bool
	rawUnixSymBit bool // sets Unix symlink bit in ExternalAttrs without CreatorVersion=Unix
}

func makeCustomZipBytes(t *testing.T, entries []customZipEntry) []byte {
	t.Helper()
	var buf bytes.Buffer
	zw := zip.NewWriter(&buf)
	for _, e := range entries {
		hdr := &zip.FileHeader{
			Name:   e.name,
			Method: zip.Deflate,
		}
		switch {
		case e.isSymlink:
			hdr.SetMode(os.ModeSymlink | 0o777)
		case e.rawUnixSymBit:
			hdr.ExternalAttrs = uint32(0o120777) << 16
		case e.isDir:
			hdr.SetMode(os.ModeDir | 0o755)
		default:
			hdr.SetMode(0o644)
		}
		w, err := zw.CreateHeader(hdr)
		if err != nil {
			t.Fatal(err)
		}
		if !e.isDir {
			if _, err := w.Write([]byte(e.body)); err != nil {
				t.Fatal(err)
			}
		}
	}
	if err := zw.Close(); err != nil {
		t.Fatal(err)
	}
	return buf.Bytes()
}

func buildReleaseBinaryVal(
	ctx context.Context,
	schemaResp resource.SchemaResponse,
	name, version, urlStr, hash, installDir, format, stripPrefix, symlinkPolicy string,
	expected []string,
) tftypes.Value {
	expVals := make([]tftypes.Value, 0, len(expected))
	for _, f := range expected {
		expVals = append(expVals, tftypes.NewValue(tftypes.String, f))
	}
	return tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), map[string]tftypes.Value{
		"id":                    tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		"name":                  tftypes.NewValue(tftypes.String, name),
		"version":               tftypes.NewValue(tftypes.String, version),
		"url":                   tftypes.NewValue(tftypes.String, urlStr),
		"sha256":                tftypes.NewValue(tftypes.String, hash),
		"install_dir":           tftypes.NewValue(tftypes.String, installDir),
		"shared_dir":            tftypes.NewValue(tftypes.Bool, false),
		"archive_format":        tftypes.NewValue(tftypes.String, format),
		"strip_prefix":          tftypes.NewValue(tftypes.String, stripPrefix),
		"symlink_policy":        tftypes.NewValue(tftypes.String, symlinkPolicy),
		"expected_files":        tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, expVals),
		"shim_dir":              tftypes.NewValue(tftypes.String, nil),
		"shim_name":             tftypes.NewValue(tftypes.String, nil),
		"shim_target":           tftypes.NewValue(tftypes.String, nil),
		"force_destroy_adopted": tftypes.NewValue(tftypes.Bool, false),
		"origin":                tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		"installed_sha256":      tftypes.NewValue(tftypes.String, tftypes.UnknownValue),
		"deployed_files":        tftypes.NewValue(tftypes.List{ElementType: tftypes.String}, tftypes.UnknownValue),
	})
}

func TestReleaseBinaryStripPrefixCreateUpdateDelete(t *testing.T) {
	ctx := context.Background()

	v1Zip := makeCustomZipBytes(t, []customZipEntry{
		{name: "mupdf-1.28.5-windows/", isDir: true},
		{name: "mupdf-1.28.5-windows/mutool.exe", body: "mutool-v1"},
		{name: "mupdf-1.28.5-windows/docs/readme.txt", body: "docs-v1"},
	})
	v2Zip := makeCustomZipBytes(t, []customZipEntry{
		{name: "mupdf-1.29.0-windows/", isDir: true},
		{name: "mupdf-1.29.0-windows/mutool.exe", body: "mutool-v2"},
		{name: "mupdf-1.29.0-windows/extra.dll", body: "dll-v2"},
	})
	hashV1 := backend.SHA256Hex(v1Zip)
	hashV2 := backend.SHA256Hex(v2Zip)

	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/v1.zip":
			_, _ = w.Write(v1Zip)
		case "/v2.zip":
			_, _ = w.Write(v2Zip)
		default:
			http.NotFound(w, r)
		}
	}))
	defer srv.Close()

	b, _, _, _ := newTestBackend(nil, "", nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewReleaseBinaryResource()
	schemaResp := configureResource(t, r, cfg)

	installDir := filepath.Join(t.TempDir(), "Programs", "mupdf")

	// 1. Create with strip_prefix="mupdf-1.28.5-windows"
	var cr resource.CreateResponse
	cr.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{
			Schema: schemaResp.Schema,
			Raw:    buildReleaseBinaryVal(ctx, schemaResp, "mupdf", "1.28.5", srv.URL+"/v1.zip", hashV1, installDir, "zip", "mupdf-1.28.5-windows", "reject", []string{"mutool.exe"}),
		},
	}, &cr)
	if cr.Diagnostics.HasError() {
		t.Fatalf("Create failed: %v", cr.Diagnostics)
	}
	if got, err := os.ReadFile(filepath.Join(installDir, "mutool.exe")); err != nil || string(got) != "mutool-v1" {
		t.Fatalf("expected stripped mutool.exe=mutool-v1, got %q err=%v", string(got), err)
	}
	if got, err := os.ReadFile(filepath.Join(installDir, "docs", "readme.txt")); err != nil || string(got) != "docs-v1" {
		t.Fatalf("expected stripped docs/readme.txt=docs-v1, got %q err=%v", string(got), err)
	}
	if _, err := os.Stat(filepath.Join(installDir, "mupdf-1.28.5-windows")); !os.IsNotExist(err) {
		t.Fatal("strip_prefix directory itself must not exist inside install_dir")
	}

	// 2. Read is stable with zero drift
	var rd resource.ReadResponse
	rd.State = cr.State
	r.Read(ctx, resource.ReadRequest{State: cr.State}, &rd)
	if rd.Diagnostics.HasError() {
		t.Fatalf("Read failed: %v", rd.Diagnostics)
	}
	if !rd.State.Raw.Equal(cr.State.Raw) {
		t.Fatalf("expected zero state drift on Read:\nbefore=%v\nafter=%v", cr.State.Raw, rd.State.Raw)
	}

	// 3. Update to v2 with new strip_prefix="mupdf-1.29.0-windows"
	var upd resource.UpdateResponse
	upd.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Update(ctx, resource.UpdateRequest{
		Plan: tfsdk.Plan{
			Schema: schemaResp.Schema,
			Raw:    buildReleaseBinaryVal(ctx, schemaResp, "mupdf", "1.29.0", srv.URL+"/v2.zip", hashV2, installDir, "zip", "mupdf-1.29.0-windows", "reject", []string{"mutool.exe"}),
		},
		State: rd.State,
	}, &upd)
	if upd.Diagnostics.HasError() {
		t.Fatalf("Update failed: %v", upd.Diagnostics)
	}
	if got, err := os.ReadFile(filepath.Join(installDir, "mutool.exe")); err != nil || string(got) != "mutool-v2" {
		t.Fatalf("expected updated mutool.exe=mutool-v2, got %q err=%v", string(got), err)
	}
	if got, err := os.ReadFile(filepath.Join(installDir, "extra.dll")); err != nil || string(got) != "dll-v2" {
		t.Fatalf("expected extra.dll=dll-v2, got %q err=%v", string(got), err)
	}
	if _, err := os.Stat(filepath.Join(installDir, "docs", "readme.txt")); !os.IsNotExist(err) {
		t.Fatal("stale v1 file docs/readme.txt must be replaced on Update")
	}

	// 4. Delete removes install_dir cleanly
	var del resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: upd.State}, &del)
	if del.Diagnostics.HasError() {
		t.Fatalf("Delete failed: %v", del.Diagnostics)
	}
	if _, err := os.Stat(installDir); !os.IsNotExist(err) {
		t.Fatalf("expected install_dir removed on Delete, err=%v", err)
	}
}

func TestReleaseBinaryStripPrefixRejectsOutsideTraversalAndSymlinks(t *testing.T) {
	ctx := context.Background()

	cases := []struct {
		name          string
		stripPrefix   string
		symlinkPolicy string
		entries       []customZipEntry
		wantErrSubstr string
	}{
		{
			name:          "entry outside strip_prefix directory",
			stripPrefix:   "mupdf-1.28.5-windows",
			symlinkPolicy: "reject",
			entries: []customZipEntry{
				{name: "mupdf-1.28.5-windows/mutool.exe", body: "ok"},
				{name: "other-dir/evil.exe", body: "bad"},
			},
			wantErrSubstr: "outside strip_prefix",
		},
		{
			name:          "root file outside strip_prefix",
			stripPrefix:   "mupdf-1.28.5-windows",
			symlinkPolicy: "reject",
			entries: []customZipEntry{
				{name: "mupdf-1.28.5-windows/mutool.exe", body: "ok"},
				{name: "stray.txt", body: "bad"},
			},
			wantErrSubstr: "outside strip_prefix",
		},
		{
			name:          "file matching strip_prefix itself",
			stripPrefix:   "mupdf-1.28.5-windows",
			symlinkPolicy: "reject",
			entries: []customZipEntry{
				{name: "mupdf-1.28.5-windows", body: "not-a-dir"},
			},
			wantErrSubstr: "matches strip_prefix",
		},
		{
			name:          "path traversal inside strip_prefix",
			stripPrefix:   "mupdf-1.28.5-windows",
			symlinkPolicy: "reject",
			entries: []customZipEntry{
				{name: "mupdf-1.28.5-windows/../escape.exe", body: "bad"},
			},
			wantErrSubstr: "invalid path segment",
		},
		{
			name:          "dot segment inside strip_prefix",
			stripPrefix:   "mupdf-1.28.5-windows",
			symlinkPolicy: "reject",
			entries: []customZipEntry{
				{name: "mupdf-1.28.5-windows/./mutool.exe", body: "bad"},
			},
			wantErrSubstr: "invalid path segment",
		},
		{
			name:          "absolute path entry",
			stripPrefix:   "mupdf-1.28.5-windows",
			symlinkPolicy: "reject",
			entries: []customZipEntry{
				{name: "/etc/passwd", body: "bad"},
			},
			wantErrSubstr: "unsafe zip entry",
		},
		{
			name:          "drive letter entry",
			stripPrefix:   "mupdf-1.28.5-windows",
			symlinkPolicy: "reject",
			entries: []customZipEntry{
				{name: "C:/Windows/evil.exe", body: "bad"},
			},
			wantErrSubstr: "unsafe zip entry",
		},
		{
			name:          "path traversal with empty strip_prefix",
			stripPrefix:   "",
			symlinkPolicy: "reject",
			entries: []customZipEntry{
				{name: "../escape.exe", body: "bad"},
			},
			wantErrSubstr: "escapes destination directory",
		},
		{
			name:          "symlink rejected under default policy with strip_prefix",
			stripPrefix:   "mupdf-1.28.5-windows",
			symlinkPolicy: "reject",
			entries: []customZipEntry{
				{name: "mupdf-1.28.5-windows/mutool.exe", body: "ok"},
				{name: "mupdf-1.28.5-windows/link", body: "mutool.exe", isSymlink: true},
			},
			wantErrSubstr: "symbolic link",
		},
		{
			name:          "raw unix symlink bit rejected even without unix creator",
			stripPrefix:   "mupdf-1.28.5-windows",
			symlinkPolicy: "reject",
			entries: []customZipEntry{
				{name: "mupdf-1.28.5-windows/mutool.exe", body: "ok"},
				{name: "mupdf-1.28.5-windows/rawlink", body: "mutool.exe", rawUnixSymBit: true},
			},
			wantErrSubstr: "symbolic link",
		},
		{
			name:          "symlink rejected when strip_prefix is empty",
			stripPrefix:   "",
			symlinkPolicy: "reject",
			entries: []customZipEntry{
				{name: "demo.exe", body: "ok"},
				{name: "demo-link", body: "demo.exe", isSymlink: true},
			},
			wantErrSubstr: "symbolic link",
		},
		{
			name:          "symlink outside strip_prefix still rejected under symlink_policy=skip",
			stripPrefix:   "google-cloud-sdk",
			symlinkPolicy: "skip",
			entries: []customZipEntry{
				{name: "google-cloud-sdk/VERSION", body: "596.0.1"},
				{name: "outside/link", body: "target", isSymlink: true},
			},
			wantErrSubstr: "outside strip_prefix",
		},
		{
			name:          "traversal symlink still rejected under symlink_policy=skip",
			stripPrefix:   "google-cloud-sdk",
			symlinkPolicy: "skip",
			entries: []customZipEntry{
				{name: "google-cloud-sdk/VERSION", body: "596.0.1"},
				{name: "google-cloud-sdk/../evil-link", body: "target", isSymlink: true},
			},
			wantErrSubstr: "invalid path segment",
		},
	}

	b, _, _, _ := newTestBackend(nil, "", nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewReleaseBinaryResource()
	schemaResp := configureResource(t, r, cfg)

	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			zipBytes := makeCustomZipBytes(t, tc.entries)
			zipHash := backend.SHA256Hex(zipBytes)
			srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
				_, _ = w.Write(zipBytes)
			}))
			defer srv.Close()

			installDir := filepath.Join(t.TempDir(), "install")
			var cr resource.CreateResponse
			cr.State = tfsdk.State{Schema: schemaResp.Schema}
			r.Create(ctx, resource.CreateRequest{
				Plan: tfsdk.Plan{
					Schema: schemaResp.Schema,
					Raw:    buildReleaseBinaryVal(ctx, schemaResp, "tool", "1.0.0", srv.URL+"/a.zip", zipHash, installDir, "zip", tc.stripPrefix, tc.symlinkPolicy, nil),
				},
			}, &cr)
			if !cr.Diagnostics.HasError() {
				t.Fatalf("expected error containing %q, got success", tc.wantErrSubstr)
			}
			gotErr := cr.Diagnostics[0].Detail()
			if !strings.Contains(gotErr, tc.wantErrSubstr) {
				t.Fatalf("expected error containing %q, got %q", tc.wantErrSubstr, gotErr)
			}
			if _, err := os.Stat(installDir); !os.IsNotExist(err) {
				t.Fatalf("install_dir must not be created on rejected archive")
			}
		})
	}
}

func TestReleaseBinaryStripPrefixSymlinkSkipAndAdoptedProtection(t *testing.T) {
	ctx := context.Background()

	gcloudZip := makeCustomZipBytes(t, []customZipEntry{
		{name: "google-cloud-sdk/", isDir: true},
		{name: "google-cloud-sdk/VERSION", body: "596.0.1\n"},
		{name: "google-cloud-sdk/properties", body: "[core]\ndisable_usage_reporting = True\n"},
		{name: "google-cloud-sdk/bin/gcloud.cmd", body: "@echo off\n"},
		{name: "google-cloud-sdk/lib/skipped-symlink", body: "../VERSION", isSymlink: true},
		{name: "google-cloud-sdk/lib/skipped-raw-symlink", body: "../VERSION", rawUnixSymBit: true},
	})
	zipHash := backend.SHA256Hex(gcloudZip)

	var fetchCount atomic.Int32
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		fetchCount.Add(1)
		_, _ = w.Write(gcloudZip)
	}))
	defer srv.Close()

	b, _, _, _ := newTestBackend(nil, "", nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewReleaseBinaryResource()
	schemaResp := configureResource(t, r, cfg)

	// 1. Fresh install with strip_prefix="google-cloud-sdk" and symlink_policy="skip"
	freshDir := filepath.Join(t.TempDir(), "fresh-gcloud")
	expected := []string{"VERSION", "properties", "bin/gcloud.cmd"}
	var crFresh resource.CreateResponse
	crFresh.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{
			Schema: schemaResp.Schema,
			Raw:    buildReleaseBinaryVal(ctx, schemaResp, "gcloud", "596.0.1", srv.URL+"/gcloud.zip", zipHash, freshDir, "zip", "google-cloud-sdk", "skip", expected),
		},
	}, &crFresh)
	if crFresh.Diagnostics.HasError() {
		t.Fatalf("Create gcloud with symlink_policy=skip failed: %v", crFresh.Diagnostics)
	}
	if _, err := os.Stat(filepath.Join(freshDir, "bin", "gcloud.cmd")); err != nil {
		t.Fatalf("expected bin/gcloud.cmd extracted: %v", err)
	}
	for _, skipped := range []string{"lib/skipped-symlink", "lib/skipped-raw-symlink"} {
		if _, err := os.Lstat(filepath.Join(freshDir, filepath.FromSlash(skipped))); !os.IsNotExist(err) {
			t.Fatalf("expected symlink %s to be skipped, err=%v", skipped, err)
		}
	}

	// 2. Adopted pre-existing installation with strip_prefix -> zero fetch, origin=adopted, protected on Delete
	adoptedDir := filepath.Join(t.TempDir(), "adopted-gcloud")
	for _, rel := range expected {
		p := filepath.Join(adoptedDir, filepath.FromSlash(rel))
		if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(p, []byte("pre-existing"), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	fetchesBefore := fetchCount.Load()
	var crAdopted resource.CreateResponse
	crAdopted.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{
			Schema: schemaResp.Schema,
			Raw:    buildReleaseBinaryVal(ctx, schemaResp, "gcloud", "596.0.1", srv.URL+"/gcloud.zip", zipHash, adoptedDir, "zip", "google-cloud-sdk", "skip", expected),
		},
	}, &crAdopted)
	if crAdopted.Diagnostics.HasError() {
		t.Fatalf("Create adopted failed: %v", crAdopted.Diagnostics)
	}
	if fetchCount.Load() != fetchesBefore {
		t.Fatalf("adopted release_binary must not download archive, fetches increased by %d", fetchCount.Load()-fetchesBefore)
	}
	var stMap map[string]tftypes.Value
	_ = crAdopted.State.Raw.As(&stMap)
	var origin string
	_ = stMap["origin"].As(&origin)
	if origin != "adopted" {
		t.Fatalf("expected origin=adopted, got %q", origin)
	}

	var delAdopted resource.DeleteResponse
	r.Delete(ctx, resource.DeleteRequest{State: crAdopted.State}, &delAdopted)
	if delAdopted.Diagnostics.HasError() {
		t.Fatalf("Delete adopted failed: %v", delAdopted.Diagnostics)
	}
	if _, err := os.Stat(filepath.Join(adoptedDir, "VERSION")); err != nil {
		t.Fatalf("adopted install_dir must remain protected on Delete: %v", err)
	}
}

func TestReleaseBinaryModifyPlanValidationAndLargeArchiveCap(t *testing.T) {
	ctx := context.Background()
	b, _, _, _ := newTestBackend(nil, "", nil)
	cfg := &provider.ProviderConfig{Force: false, Backend: b}
	r := provider.NewReleaseBinaryResource()
	schemaResp := configureResource(t, r, cfg)
	mp := r.(resource.ResourceWithModifyPlan)

	nullState := tfsdk.State{Schema: schemaResp.Schema, Raw: tftypes.NewValue(schemaResp.Schema.Type().TerraformType(ctx), nil)}

	invalidCases := []struct {
		name          string
		format        string
		stripPrefix   string
		symlinkPolicy string
	}{
		{"traversal strip_prefix", "zip", "../evil", "reject"},
		{"absolute strip_prefix", "zip", "/abs", "reject"},
		{"drive strip_prefix", "zip", "C:foo", "reject"},
		{"dot segment strip_prefix", "zip", "a/./b", "reject"},
		{"strip_prefix on raw format", "raw", "prefix", "reject"},
		{"unknown symlink_policy", "zip", "", "allow"},
	}
	for _, tc := range invalidCases {
		t.Run(tc.name, func(t *testing.T) {
			var resp resource.ModifyPlanResponse
			resp.Plan = tfsdk.Plan{
				Schema: schemaResp.Schema,
				Raw:    buildReleaseBinaryVal(ctx, schemaResp, "tool", "1.0.0", "https://example.invalid/a.zip", strings.Repeat("a", 64), filepath.Join(t.TempDir(), "x"), tc.format, tc.stripPrefix, tc.symlinkPolicy, nil),
			}
			mp.ModifyPlan(ctx, resource.ModifyPlanRequest{State: nullState, Plan: resp.Plan}, &resp)
			if !resp.Diagnostics.HasError() {
				t.Fatalf("expected ModifyPlan error for %s, got none", tc.name)
			}
		})
	}

	// Large archive (> 500 files) caps deployed_files to expected_files so state stays compact
	// and runtime cache files (e.g. Python .pyc under gcloud) do not cause refresh drift.
	entries := make([]customZipEntry, 0, 520)
	entries = append(entries, customZipEntry{name: "pkg/VERSION", body: "1.0.0"})
	for i := 0; i < 510; i++ {
		entries = append(entries, customZipEntry{
			name: fmt.Sprintf("pkg/lib/file-%03d.txt", i),
			body: "x",
		})
	}
	bigZip := makeCustomZipBytes(t, entries)
	bigHash := backend.SHA256Hex(bigZip)
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) {
		_, _ = w.Write(bigZip)
	}))
	defer srv.Close()

	bigDir := filepath.Join(t.TempDir(), "big-pkg")
	var cr resource.CreateResponse
	cr.State = tfsdk.State{Schema: schemaResp.Schema}
	r.Create(ctx, resource.CreateRequest{
		Plan: tfsdk.Plan{
			Schema: schemaResp.Schema,
			Raw:    buildReleaseBinaryVal(ctx, schemaResp, "big", "1.0.0", srv.URL+"/big.zip", bigHash, bigDir, "zip", "pkg", "reject", []string{"VERSION"}),
		},
	}, &cr)
	if cr.Diagnostics.HasError() {
		t.Fatalf("Create large archive failed: %v", cr.Diagnostics)
	}
	var stMap map[string]tftypes.Value
	_ = cr.State.Raw.As(&stMap)
	var deployedVals []tftypes.Value
	_ = stMap["deployed_files"].As(&deployedVals)
	if len(deployedVals) != 1 {
		t.Fatalf("expected large archive deployed_files to fall back to expected_files (len 1), got len %d", len(deployedVals))
	}

	// Adding a runtime file (like __pycache__/a.pyc) must not cause Read drift
	if err := os.WriteFile(filepath.Join(bigDir, "runtime.pyc"), []byte("bytecode"), 0o644); err != nil {
		t.Fatal(err)
	}
	var rd resource.ReadResponse
	rd.State = cr.State
	r.Read(ctx, resource.ReadRequest{State: cr.State}, &rd)
	if rd.Diagnostics.HasError() {
		t.Fatalf("Read large archive failed: %v", rd.Diagnostics)
	}
	if !rd.State.Raw.Equal(cr.State.Raw) {
		t.Fatal("expected zero state drift on Read when runtime file is added to large archive")
	}
}
