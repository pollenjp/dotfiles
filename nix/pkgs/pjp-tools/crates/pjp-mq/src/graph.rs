//! `pjp mq graph` サブコマンド: 監査ログ (`log/YYYY-MM-DD.jsonl`) を読み、
//! 4 形式 (`html`・`mermaid`・`ascii`・`json`) で意思決定グラフを出力する。

pub mod build;
pub mod model;
pub mod render_ascii;
pub mod render_html;
pub mod render_mermaid;

#[cfg(test)]
mod tests;

use std::io::Write;
use std::path::{Path, PathBuf};

use pjp_core::process::Cmd;
use pjp_core::time::parse_time;
use pjp_core::{Error, Result, exit};
use pjp_hc_child::args::{self, Spec};
use pjp_hc_child::hc::Runner;
use pjp_hc_child::mqbox::read_jsonl;
use serde_json::Value;

use crate::graph::build::{BuildOptions, build_graph};
use crate::graph::model::DecisionGraph;
use crate::graph::render_ascii::render_ascii;
use crate::graph::render_html::render_html;
use crate::graph::render_mermaid::render_mermaid;
use crate::model::{RepoKey, jst_date};
use crate::store::Store;
use crate::who;

/// `--days` の最大日数 (1 年)。
const MAX_DAYS: u32 = 365;

// dotfiles-ref.LINT.IfChange(mq-graph-cli)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphFormat {
    Html,
    Mermaid,
    Ascii,
    Json,
}

impl GraphFormat {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "html" => Some(Self::Html),
            "mermaid" => Some(Self::Mermaid),
            "ascii" => Some(Self::Ascii),
            "json" => Some(Self::Json),
            _ => None,
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Mermaid => "mmd",
            Self::Ascii => "txt",
            Self::Json => "json",
        }
    }
}

/// `pjp mq graph [<R>] [--date YYYY-MM-DD | --days N] [--pr N] [--format html|mermaid|ascii|json] [--out <path>] [--open]`
pub fn run(r: &dyn Runner, rest: &[String], out: &mut dyn Write) -> Result<u8> {
    let p = args::parse(
        rest,
        &Spec {
            flags: &["--open"],
            values: &["--repo", "--date", "--days", "--pr", "--format", "--out"],
        },
    )?;
    // dotfiles-ref.LINT.ThenChange(nix/README.md:mq-graph-cli)
    let mut repo = p.value("--repo")?.map(RepoKey::parse).transpose()?;
    let mut extra = Vec::new();
    for a in &p.positionals {
        if a.contains('/') && !a.contains("://") && !a.contains('#') {
            let k = RepoKey::parse(a)?;
            if repo.as_ref().is_some_and(|existing| *existing != k) {
                return Err(Error::config(format!(
                    "repo を 2 つ渡している ({k} と {})",
                    repo.as_ref().map_or_else(String::new, ToString::to_string)
                )));
            }
            repo = Some(k);
        } else {
            extra.push(a.clone());
        }
    }
    if !extra.is_empty() {
        return Err(Error::config(format!(
            "余分な引数です: {}",
            extra.join(" ")
        )));
    }

    let date = p.value("--date")?;
    let days = p.value("--days")?;
    if date.is_some() && days.is_some() {
        return Err(Error::config("--date と --days は同時に指定できない"));
    }
    if let Some(d) = date {
        validate_date(d)?;
    }
    let days_num = match days {
        Some(raw) => {
            let n: u32 = raw
                .parse()
                .ok()
                .filter(|&n| (1..=MAX_DAYS).contains(&n))
                .ok_or_else(|| {
                    Error::config(format!("--days は 1〜{MAX_DAYS} の整数にする ({raw})"))
                })?;
            Some(n)
        }
        None => None,
    };

    let pr_filter = match p.value("--pr")? {
        Some(raw) => {
            let (pr_repo, num) = who::pr_ref(raw)?;
            if let Some(k) = pr_repo {
                if let Some(existing) = &repo
                    && existing != &k
                {
                    return Err(Error::config(format!(
                        "--pr の repo ({k}) と指定 repo ({existing}) が一致しない"
                    )));
                }
                repo = Some(k);
            }
            Some(num)
        }
        None => None,
    };

    let format = match p.value("--format")? {
        None => GraphFormat::Html,
        Some(f) => GraphFormat::from_name(f).ok_or_else(|| {
            Error::config(format!(
                "--format は html・mermaid・ascii・json のどれか ({f})"
            ))
        })?,
    };
    let out_opt = p.value("--out")?;
    let want_open = p.flag("--open");
    if want_open && (out_opt == Some("-") || (format != GraphFormat::Html && out_opt.is_none())) {
        return Err(Error::config(
            "--open はファイル出力 (--format html または --out <path>) と一緒に使う",
        ));
    }

    let store = Store::open(r)?;
    let now = r.now()?;
    let (dates, records) = load_log_records(&store, now, date, days_num)?;

    let graph = build_graph(
        &records,
        &BuildOptions {
            repo_slug: repo.as_ref().map(RepoKey::slug),
            pr: pr_filter,
            dates: dates.clone(),
        },
    );

    let rendered = match format {
        GraphFormat::Html => render_html(&graph),
        GraphFormat::Mermaid => render_mermaid(&graph),
        GraphFormat::Ascii => render_ascii(&graph),
        GraphFormat::Json => format!("{}\n", graph.to_json()),
    };

    // ファイルへ書き出すか、標準出力へ出すかを決める
    let target_path: Option<PathBuf> = match out_opt {
        Some("-") => None,
        Some(path) => Some(PathBuf::from(path)),
        None if format == GraphFormat::Html => {
            if graph.nodes.is_empty() && records.is_empty() {
                let _ = writeln!(out, "対象の意思決定ログはまだ無い");
                return Ok(exit::OK);
            }
            let file_name = default_graph_filename(
                repo.as_ref(),
                &dates,
                pr_filter,
                jst_date(now),
                format.ext(),
            );
            Some(store.graphs_dir().join(file_name))
        }
        None => None,
    };

    if let Some(path) = target_path {
        write_output_file(&path, &rendered)?;
        let _ = writeln!(
            out,
            "{}\n({} ノード・{} エッジ・{} レーン)",
            path.display(),
            graph.nodes.len(),
            graph.edges.len(),
            graph.lanes.len()
        );
        if want_open {
            open_in_browser(r, &path)?;
        }
    } else {
        let _ = write!(out, "{rendered}");
    }
    Ok(exit::OK)
}

fn validate_date(d: &str) -> Result<()> {
    let shape_ok = d.len() == 10
        && d.as_bytes()[4] == b'-'
        && d.as_bytes()[7] == b'-'
        && d.bytes()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit());
    if !shape_ok || parse_time(d).is_err() {
        return Err(Error::config(format!(
            "--date は有効な YYYY-MM-DD の形にする ({d})"
        )));
    }
    Ok(())
}

/// 対象期間の `log/YYYY-MM-DD.jsonl` を古い順に読む。
fn load_log_records(
    store: &Store,
    now: pjp_core::time::Timestamp,
    date: Option<&str>,
    days: Option<u32>,
) -> Result<(Vec<String>, Vec<Value>)> {
    let targets: Vec<(String, PathBuf)> = if let Some(d) = date {
        vec![(d.to_owned(), store.log_dir().join(format!("{d}.jsonl")))]
    } else if let Some(n) = days {
        store.log_files_for_days(now, n)
    } else if let Some(path) = store.log_file(None) {
        let date_str = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| jst_date(now));
        vec![(date_str, path)]
    } else {
        Vec::new()
    };

    let mut dates = Vec::new();
    let mut records = Vec::new();
    for (d, path) in targets {
        if path.exists() {
            let (lines, _) = read_jsonl(&path, None)?;
            records.extend(lines);
            dates.push(d);
        } else if date.is_some() {
            dates.push(d);
        }
    }
    Ok((dates, records))
}

fn default_graph_filename(
    repo: Option<&RepoKey>,
    dates: &[String],
    pr: Option<u64>,
    today: String,
    ext: &str,
) -> String {
    let repo_part = match repo {
        Some(k) => sanitize_filename_part(&format!("{}-{}", k.owner(), k.name())),
        None => "all".to_owned(),
    };
    let date_part = match dates {
        [] => today,
        [d] => d.clone(),
        [first, .., last] => format!("{first}_to_{last}"),
    };
    let pr_part = pr.map_or_else(String::new, |n| format!("-pr{n}"));
    format!("mq-graph-{repo_part}-{date_part}{pr_part}.{ext}")
}

fn sanitize_filename_part(s: &str) -> String {
    let out: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    if out.is_empty() {
        "repo".to_owned()
    } else {
        out
    }
}

fn write_output_file(path: &Path, body: &str) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|e| Error::io(format!("{} を作れません", parent.display()), &e))?;
    }
    std::fs::write(path, body)
        .map_err(|e| Error::io(format!("{} に書けません", path.display()), &e))
}

/// 生成したグラフファイルを OS の既定ブラウザで開く (シェルを経由せず argv のまま渡す)。
fn open_in_browser(r: &dyn Runner, path: &Path) -> Result<()> {
    let cmd = if r.windows() {
        Cmd::new("rundll32")
            .arg("url.dll,FileProtocolHandler")
            .arg(path)
    } else if cfg!(target_os = "macos") {
        Cmd::new("open").arg(path)
    } else if r.env("WSL_DISTRO_NAME").is_some() && r.which("wslview").is_some() {
        Cmd::new("wslview").arg(path)
    } else if r.which("xdg-open").is_some() {
        Cmd::new("xdg-open").arg(path)
    } else if r.which("open").is_some() {
        Cmd::new("open").arg(path)
    } else {
        return Err(Error::config(format!(
            "ブラウザを開くコマンド (xdg-open / wslview / open) が見つかりません。直接開いてください: {}",
            path.display()
        )));
    };
    let out = r.run(&cmd)?;
    if !out.success() {
        return Err(Error::failure(format!(
            "ブラウザで {} を開けませんでした: {}",
            path.display(),
            out.stderr.trim()
        )));
    }
    Ok(())
}

/// グラフが空のときでも呼び出し元がメトリクスを読めるようにする公開補助 (テスト・外部利用向け)。
pub fn graph_from_jsonl(records: &[Value], opts: &BuildOptions) -> DecisionGraph {
    build_graph(records, opts)
}
