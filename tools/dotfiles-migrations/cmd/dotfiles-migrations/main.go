package main

import (
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"os"

	"dotfiles-migrations/internal/migrations"
)

func main() {
	os.Exit(run(os.Args[1:], os.Stdin, os.Stdout, os.Stderr))
}

func run(args []string, stdin io.Reader, stdout, stderr io.Writer) int {
	if len(args) == 0 || args[0] == "-h" || args[0] == "--help" {
		printUsage(stdout)
		return 0
	}
	switch args[0] {
	case "lint":
		return runLint(args[1:], stdout, stderr)
	case "plan":
		return runPlan(args[1:], stdin, stdout, stderr)
	case "mark":
		return runMark(args[1:], stdin, stdout, stderr)
	default:
		_, _ = fmt.Fprintf(stderr, "dotfiles-migrations: 知らないサブコマンドです: %s\n\n", args[0])
		printUsage(stderr)
		return 2
	}
}

func printUsage(w io.Writer) {
	_, _ = io.WriteString(w, `使い方: dotfiles-migrations <subcommand> [options]

サブコマンド:
  lint [--repo <dir>] [--check-release-since <tag>]
      migrations/*.md の命名・YAML frontmatter・本文と、版上げ時の CHANGELOG.md 参照を検証する
  plan --repo <dir> --os <linux|wsl|macos|windows> [--state <path|->] [--before-version <ver>] [--before-commit <sha>] [--format json|text]
      未適用の migration と CHANGELOG.md「反映のときにすること」を抽出する
  mark --state <path|-> --id <id> --status <applied|skipped|manual-notified> [--note <text>] [--at <RFC3339>] [--version <ver>] [--commit <sha>] [--in-place]
      applied.json の applied_migrations に実施記録をマージして出力 (または原子的に上書き) する
`)
}

func runLint(args []string, stdout, stderr io.Writer) int {
	fs := flag.NewFlagSet("lint", flag.ContinueOnError)
	fs.SetOutput(stderr)
	repo := fs.String("repo", ".", "dotfiles リポジトリのルートディレクトリ")
	since := fs.String("check-release-since", "", "このタグ以降に追加された migrations/ の CHANGELOG.md 参照も検査する")
	if err := fs.Parse(args); err != nil {
		return 2
	}
	if fs.NArg() > 0 {
		_, _ = fmt.Fprintf(stderr, "dotfiles-migrations lint: 余分な引数があります: %v\n", fs.Args())
		return 2
	}

	migs, errs := migrations.LoadAll(*repo)
	if *since != "" && len(errs) == 0 {
		errs = append(errs, migrations.CheckReleaseSince(*repo, *since)...)
	}
	if len(errs) > 0 {
		for _, e := range errs {
			_, _ = fmt.Fprintf(stderr, "ERROR: %v\n", e)
		}
		return 1
	}
	_, _ = fmt.Fprintf(stdout, "OK: migrations %d 件\n", len(migs))
	return 0
}

func runPlan(args []string, stdin io.Reader, stdout, stderr io.Writer) int {
	fs := flag.NewFlagSet("plan", flag.ContinueOnError)
	fs.SetOutput(stderr)
	repo := fs.String("repo", ".", "dotfiles リポジトリのルートディレクトリ")
	targetOS := fs.String("os", "", "対象 OS (linux | wsl | macos | windows)")
	statePath := fs.String("state", "", "applied.json のパス (省略時は既定パス、- で標準入力)")
	beforeVer := fs.String("before-version", "", "pull 前の VERSION")
	beforeCommit := fs.String("before-commit", "", "pull 前の HEAD commit SHA")
	format := fs.String("format", "json", "出力形式 (json | text)")
	if err := fs.Parse(args); err != nil {
		return 2
	}
	if fs.NArg() > 0 {
		_, _ = fmt.Fprintf(stderr, "dotfiles-migrations plan: 余分な引数があります: %v\n", fs.Args())
		return 2
	}
	if *targetOS == "" {
		_, _ = fmt.Fprintln(stderr, "dotfiles-migrations plan: --os は必須です (linux | wsl | macos | windows)")
		return 2
	}
	if *format != "json" && *format != "text" {
		_, _ = fmt.Fprintf(stderr, "dotfiles-migrations plan: --format は json または text を指定してください: %q\n", *format)
		return 2
	}

	plan, err := migrations.BuildPlan(migrations.PlanOptions{
		RepoDir:       *repo,
		OS:            *targetOS,
		StatePath:     *statePath,
		BeforeVersion: *beforeVer,
		BeforeCommit:  *beforeCommit,
	}, stdin)
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "ERROR: %v\n", err)
		return 1
	}

	if *format == "text" {
		_, _ = io.WriteString(stdout, migrations.FormatPlanText(plan))
		return 0
	}
	b, err := json.MarshalIndent(plan, "", "  ")
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "ERROR: %v\n", err)
		return 1
	}
	_, _ = stdout.Write(append(b, '\n'))
	return 0
}

func runMark(args []string, stdin io.Reader, stdout, stderr io.Writer) int {
	fs := flag.NewFlagSet("mark", flag.ContinueOnError)
	fs.SetOutput(stderr)
	statePath := fs.String("state", "", "applied.json のパス (- で標準入力)")
	id := fs.String("id", "", "migration ID")
	status := fs.String("status", "", "記録する状態 (applied | skipped | manual-notified)")
	note := fs.String("note", "", "任意のメモ")
	at := fs.String("at", "", "記録日時 (RFC3339。省略時は現在 UTC)")
	version := fs.String("version", "", "任意の version 上書き")
	commit := fs.String("commit", "", "任意の commit 上書き")
	inPlace := fs.Bool("in-place", false, "--state のファイルへ原子的に上書き保存する")
	if err := fs.Parse(args); err != nil {
		return 2
	}
	if fs.NArg() > 0 {
		_, _ = fmt.Fprintf(stderr, "dotfiles-migrations mark: 余分な引数があります: %v\n", fs.Args())
		return 2
	}
	if *statePath == "" || *id == "" || *status == "" {
		_, _ = fmt.Fprintln(stderr, "dotfiles-migrations mark: --state・--id・--status は必須です")
		return 2
	}
	if *inPlace && *statePath == "-" {
		_, _ = fmt.Fprintln(stderr, "dotfiles-migrations mark: --in-place は --state - と併用できません")
		return 2
	}

	st, _, err := migrations.LoadState(*statePath, stdin)
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "ERROR: %v\n", err)
		return 1
	}
	if err := migrations.MarkState(st, *id, *status, *note, *at, *version, *commit); err != nil {
		_, _ = fmt.Fprintf(stderr, "ERROR: %v\n", err)
		return 1
	}
	b, err := migrations.FormatStateJSON(st)
	if err != nil {
		_, _ = fmt.Fprintf(stderr, "ERROR: %v\n", err)
		return 1
	}
	if *inPlace {
		if err := migrations.WriteAtomic(*statePath, b); err != nil {
			_, _ = fmt.Fprintf(stderr, "ERROR: %v\n", err)
			return 1
		}
		return 0
	}
	_, _ = stdout.Write(b)
	return 0
}
