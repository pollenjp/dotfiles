//! GitHub の GraphQL (`gh api graphql`) で、pin-updates が読むものを 1 回の問い合わせにまとめて引く: winget-pkgs の manifest のディレクトリの
//! 今の版の一覧と、猶予の境目 (今から `GRACE_DAYS` 日前) の commit の版の一覧・GitHub の release の一覧 (winget の名前の出た日と、codex の版と
//! 出た日)・herdr-app と herdr-core の tag。
//!
//! - 名前ごとに別名 (今の版は `w_<名前>`・境目の版は `o_<名前>`・release は `r_<名前>`・tag は `t_<名前>`。名前の `-` は `_`) を付けて並べる。
//!   gh は、一部の別名が落ちると終了コード 1 で、stdout に落ちた別名を null にした data と、path の頭が別名の errors を出す。落ちた別名の
//!   名前だけを確かめられないとし、ほかの名前は読む。data の無い応答 (問い合わせの誤り・HTTP の失敗・待つ上限) は、全部の名前を確かめられない
//! - 木に無いパスの `file(path:)` も、null と、その別名の path の `type: NOT_FOUND` の errors になる (gh は終了コード 1)。winget-pkgs の
//!   ディレクトリの別名は、NOT_FOUND だけなら「ディレクトリが無い」と読む (今の木ならパッケージが無い、境目の木なら載ってから猶予の日数が
//!   たっていない)。ほかの type の errors は確かめられない
//! - 1 回にまとめるのは、gh を起こすたびに Windows で 2.5〜5 秒かかるため (名前ごとに REST を打つ前の形は、Windows の PC で 37 秒)。木の中の
//!   パスを読む `file(path:)` は軽く、17 の名前の今と境目を足し、release と tag も入れて、応答は 1 回 3 秒ほど (2026-12-11 に Linux から測った)。
//!   版ごとに `history(path:, until:)` を打つ形は 1 本 1 秒ほどかかり、24 本まとめると 502 になったので採らない (dotfiles-private の
//!   docs/adr/157_win_pin_updates_grace_*)
//! - 境目の commit は、winget-pkgs の master の history を until で切った最初の commit。winget-pkgs は squash の merge だけの 1 本の history
//!   なので、その木は境目の時刻の master の木。そこに版のディレクトリがあれば、載ってから猶予の日数以上たった (Linux の
//!   `check-winget-version.sh --dates` が、版のディレクトリを足した commit の日から数えた日数と同じ判定)
//! - 問い合わせは改行の無い 1 行で、`-f query=<文>` で渡す (Windows のコマンドラインの上限 (約 32,767 字) に載る長さ。19 の名前で 3.3 KB)

use super::{Trouble, cannot_check, remaining, run_split, timed_out};
use crate::context::Ctx;
use crate::process::{CommandSpec, Exit};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::Instant;

/// 問い合わせる winget の名前。`old` なら境目の commit の版の一覧も読む (winget-pkgs に載った日から数える名前)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WingetAsk {
    pub name: &'static str,
    /// manifest のディレクトリ (`manifests/n/Notion/ntn`)
    pub dir: String,
    pub old: bool,
}

/// 問い合わせる GitHub の release の一覧 (新しく作った順に `first` 件)。`assets` なら asset の名前も読む
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsk {
    pub name: &'static str,
    /// `owner/name`
    pub repo: &'static str,
    pub first: u32,
    pub assets: bool,
}

/// 問い合わせる tag の一覧 (100 件ずつ。続きは `more_tags`)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagAsk {
    pub name: &'static str,
    /// `owner/name`
    pub repo: &'static str,
}

/// 1 回の問い合わせで引くもの。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ask {
    pub winget: Vec<WingetAsk>,
    pub releases: Vec<ReleaseAsk>,
    pub tags: Vec<TagAsk>,
}

impl Ask {
    pub fn is_empty(&self) -> bool {
        self.winget.is_empty() && self.releases.is_empty() && self.tags.is_empty()
    }
}

/// release の 1 つ (draft と出た時刻の無いものも、そのまま返す)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    /// publishedAt (ISO 8601。draft は null)
    pub published: Option<String>,
    pub draft: bool,
    /// asset の名前 (問い合わせで読んだときだけ)
    pub assets: Vec<String>,
}

/// tag の一覧の 1 回ぶん (続きがあれば、続きを読む cursor)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub names: Vec<String>,
    pub next: Option<String>,
}

/// 名前の別名 (`w_<名前>` など。GraphQL の名前に使えない `-` を `_` にする)
pub fn alias(kind: char, name: &str) -> String {
    format!("{kind}_{}", name.replace('-', "_"))
}

/// GraphQL の文字列の中に置ける形にする
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// `owner/name` の repo の頭 (`repository(owner: …, name: …)`)
fn repository(repo: &str) -> String {
    let (owner, name) = repo.split_once('/').unwrap_or((repo, ""));
    format!(
        "repository(owner: {}, name: {})",
        quoted(owner),
        quoted(name)
    )
}

/// tag の一覧の 1 回ぶんの欄 (`after` は続きを読む cursor)
fn refs(after: Option<&str>) -> String {
    let after = after
        .map(|a| format!(", after: {}", quoted(a)))
        .unwrap_or_default();
    format!(
        "refs(refPrefix: \"refs/tags/\", first: 100{after}) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ name }} }}"
    )
}

/// 問い合わせの文 (1 行)。`until` は境目の時刻 (UTC の ISO 8601)。
pub fn query(ask: &Ask, until: &str) -> String {
    let mut q = String::from("query {");
    if !ask.winget.is_empty() {
        let file = |kind: char, w: &WingetAsk| {
            format!(
                " {}: file(path: {}) {{ ...dir }}",
                alias(kind, w.name),
                quoted(&w.dir)
            )
        };
        q.push_str(" winget: repository(owner: \"microsoft\", name: \"winget-pkgs\") { object(expression: \"master\") { ... on Commit {");
        for w in &ask.winget {
            q.push_str(&file('w', w));
        }
        if ask.winget.iter().any(|w| w.old) {
            q.push_str(&format!(
                " history(until: {}, first: 1) {{ nodes {{",
                quoted(until)
            ));
            for w in ask.winget.iter().filter(|w| w.old) {
                q.push_str(&file('o', w));
            }
            q.push_str(" } }");
        }
        q.push_str(" } } }");
    }
    for r in &ask.releases {
        let assets = if r.assets {
            " releaseAssets(first: 100) { nodes { name } }"
        } else {
            ""
        };
        q.push_str(&format!(
            " {}: {} {{ releases(first: {}, orderBy: {{field: CREATED_AT, direction: DESC}}) {{ nodes {{ tagName publishedAt isDraft{assets} }} }} }}",
            alias('r', r.name),
            repository(r.repo),
            r.first
        ));
    }
    for t in &ask.tags {
        q.push_str(&format!(
            " {}: {} {{ {} }}",
            alias('t', t.name),
            repository(t.repo),
            refs(None)
        ));
    }
    q.push_str(" }");
    if !ask.winget.is_empty() {
        q.push_str(
            " fragment dir on TreeEntry { object { ... on Tree { entries { name type } } } }",
        );
    }
    q
}

/// 応答。data が読めなければ `whole` に、全部の名前に返すわけを持つ。
#[derive(Clone, Debug)]
pub struct Reply {
    data: Option<Value>,
    whole: Option<Trouble>,
    /// errors の (path、type、文)
    errors: Vec<(Vec<String>, Option<String>, String)>,
    /// gh の stderr (落ちた別名に合う errors が無いときのわけ)
    stderr: Vec<String>,
}

/// data が読めなかったときの見出し
const READ_FAILED: &str = "GitHub を読めませんでした (gh api graphql):";

impl Reply {
    /// 何も問い合わせなかったとき (どの名前も repo のファイルで確かめられなかった)
    pub fn empty() -> Reply {
        Reply::failed(cannot_check(READ_FAILED, &["問い合わせていない"]))
    }

    fn failed(t: Trouble) -> Reply {
        Reply {
            data: None,
            whole: Some(t),
            errors: Vec::new(),
            stderr: Vec::new(),
        }
    }

    /// stdout (応答の本文) と stderr から読む。`ok` は gh の終了コードが 0 か
    pub fn parse(body: &str, stderr: &[String], ok: bool) -> Reply {
        let v: Option<Value> = serde_json::from_str(body).ok();
        let errors: Vec<(Vec<String>, Option<String>, String)> = v
            .as_ref()
            .and_then(|v| v.get("errors"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|e| {
                        let path = e
                            .get("path")
                            .and_then(Value::as_array)
                            .map(|p| {
                                p.iter()
                                    .map(|s| match s {
                                        Value::String(s) => s.clone(),
                                        other => other.to_string(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        let kind = e.get("type").and_then(Value::as_str).map(str::to_string);
                        let message = e
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("(文の無い誤り)")
                            .to_string();
                        (path, kind, message)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let data = v
            .as_ref()
            .and_then(|v| v.get("data"))
            .filter(|d| d.is_object())
            .cloned();
        if data.is_some() {
            return Reply {
                data,
                whole: None,
                errors,
                stderr: stderr.to_vec(),
            };
        }
        let whole = if !stderr.is_empty() {
            cannot_check(READ_FAILED, &[&stderr.join("\n")])
        } else if !errors.is_empty() {
            let msgs: Vec<&str> = errors.iter().map(|(_, _, m)| m.as_str()).collect();
            cannot_check(READ_FAILED, &[&msgs.join("\n")])
        } else if ok {
            // WSL の口と同じく、応答の頭の 300 バイトを添える
            let bytes = body.as_bytes();
            let head = String::from_utf8_lossy(&bytes[..bytes.len().min(300)]);
            cannot_check(
                "GitHub の応答が読めませんでした (data が無い):",
                &[head.trim_end_matches('\n')],
            )
        } else {
            cannot_check(READ_FAILED, &[])
        };
        Reply::failed(whole)
    }

    /// data の中の値 (object の鍵と、配列の番号の字で辿る)。無ければ None
    fn at(&self, path: &[&str]) -> Option<&Value> {
        let mut v = self.data.as_ref()?;
        for k in path {
            v = match v {
                Value::Object(o) => o.get(*k)?,
                Value::Array(a) => a.get(k.parse::<usize>().ok()?)?,
                _ => return None,
            };
        }
        Some(v)
    }

    /// path が `prefix` で始まる errors (type と文)
    fn errors_under(&self, prefix: &[&str]) -> Vec<(Option<&str>, &str)> {
        self.errors
            .iter()
            .filter(|(p, _, _)| {
                p.len() >= prefix.len() && p.iter().zip(prefix).all(|(a, b)| a == b)
            })
            .map(|(_, k, m)| (k.as_deref(), m.as_str()))
            .collect()
    }

    /// null の木の項目 (`path`) を「ディレクトリが無い」と読めるか: その下に errors が無いか、どれも NOT_FOUND
    fn absent(&self, path: &[&str]) -> bool {
        self.errors_under(path)
            .iter()
            .all(|(k, _)| *k == Some("NOT_FOUND"))
    }

    /// 読めなかったわけ (`what` は読もうとしたもの)。data が無ければそのわけ。あれば、path が `prefix` (別名) で始まる errors の文、
    /// 無ければ gh の stderr
    fn trouble(&self, what: &str, prefix: &[&str]) -> Trouble {
        if let Some(w) = &self.whole {
            return w.clone();
        }
        let msgs: Vec<&str> = self
            .errors_under(prefix)
            .into_iter()
            .map(|(_, m)| m)
            .collect();
        let why = if !msgs.is_empty() {
            msgs.join("\n")
        } else if !self.stderr.is_empty() {
            self.stderr.join("\n")
        } else {
            "応答に無い".to_string()
        };
        // 英数字の後ろだけ空白で区切る (「… の tag を」・「… の一覧を」)
        let sep = if what.ends_with(|c: char| c.is_ascii()) {
            " "
        } else {
            ""
        };
        cannot_check(
            &format!("GitHub の {what}{sep}を読めませんでした (gh api graphql):"),
            &[&why],
        )
    }

    /// 木の項目 (`file(path:)` の値) のうち、ディレクトリ (tree) の名前。項目がディレクトリでなければ空
    fn tree_names(entry: &Value) -> Vec<String> {
        entry
            .get("object")
            .and_then(|o| o.get("entries"))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter(|e| e.get("type").and_then(Value::as_str) == Some("tree"))
                    .filter_map(|e| e.get("name").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// winget の名前の、今の manifest のディレクトリの中のディレクトリの名前。ディレクトリが無ければ Ok(None)
    pub fn winget_now(&self, name: &str, dir: &str) -> Result<Option<Vec<String>>, Trouble> {
        let a = alias('w', name);
        let what = format!("winget-pkgs の {dir}");
        let Some(commit) = self.at(&["winget", "object"]).filter(|v| v.is_object()) else {
            return Err(self.trouble(&what, &["winget"]));
        };
        let path = ["winget", "object", &a];
        match commit.get(&a) {
            Some(Value::Null) if self.absent(&path) => Ok(None),
            Some(Value::Null) | None => Err(self.trouble(&what, &path)),
            Some(entry) => Ok(Some(Reply::tree_names(entry))),
        }
    }

    /// winget の名前の、境目の commit の manifest のディレクトリの中のディレクトリの名前 (ディレクトリが無い・境目より前の commit が
    /// 無ければ空)
    pub fn winget_old(&self, name: &str, dir: &str) -> Result<BTreeSet<String>, Trouble> {
        let a = alias('o', name);
        let what = format!("winget-pkgs の {dir} (猶予の境目の commit)");
        let Some(nodes) = self
            .at(&["winget", "object", "history", "nodes"])
            .and_then(Value::as_array)
        else {
            // commit ごと読めなければその errors、history だけなら history の errors (ほかの名前の NOT_FOUND を混ぜない)
            let prefix: &[&str] = if self.at(&["winget", "object"]).is_some_and(Value::is_object) {
                &["winget", "object", "history"]
            } else {
                &["winget"]
            };
            return Err(self.trouble(&what, prefix));
        };
        let Some(node) = nodes.first() else {
            return Ok(BTreeSet::new());
        };
        let path = ["winget", "object", "history", "nodes", "0", &a];
        match node.get(&a) {
            Some(Value::Null) if self.absent(&path) => Ok(BTreeSet::new()),
            Some(Value::Null) | None => Err(self.trouble(&what, &path)),
            Some(entry) => Ok(Reply::tree_names(entry).into_iter().collect()),
        }
    }

    /// GitHub の release の一覧 (新しく作った順)
    pub fn releases(&self, name: &str, repo: &str) -> Result<Vec<Release>, Trouble> {
        let a = alias('r', name);
        let what = format!("{repo} の release の一覧");
        let Some(nodes) = self
            .at(&[&a, "releases", "nodes"])
            .and_then(Value::as_array)
        else {
            return Err(self.trouble(&what, &[&a]));
        };
        Ok(nodes
            .iter()
            .map(|n| Release {
                tag: n
                    .get("tagName")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                published: n
                    .get("publishedAt")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                draft: n.get("isDraft").and_then(Value::as_bool).unwrap_or(false),
                assets: n
                    .get("releaseAssets")
                    .and_then(|r| r.get("nodes"))
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.get("name").and_then(Value::as_str))
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default(),
            })
            .collect())
    }

    /// tag の一覧の 1 回ぶん
    pub fn tags(&self, name: &str, repo: &str) -> Result<Page, Trouble> {
        let a = alias('t', name);
        let what = format!("{repo} の tag");
        let Some(refs) = self.at(&[&a, "refs"]).filter(|v| v.is_object()) else {
            return Err(self.trouble(&what, &[&a]));
        };
        let Some(nodes) = refs.get("nodes").and_then(Value::as_array) else {
            return Err(self.trouble(&what, &[&a]));
        };
        let info = refs.get("pageInfo");
        let has_next = info
            .and_then(|i| i.get("hasNextPage"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let next = info
            .and_then(|i| i.get("endCursor"))
            .and_then(Value::as_str)
            .filter(|_| has_next)
            .map(str::to_string);
        if has_next && next.is_none() {
            return Err(cannot_check(
                &format!("GitHub の {what} を読めませんでした (gh api graphql):"),
                &["続きがあるのに endCursor が無い"],
            ));
        }
        Ok(Page {
            names: nodes
                .iter()
                .filter_map(|n| n.get("name").and_then(Value::as_str))
                .map(str::to_string)
                .collect(),
            next,
        })
    }
}

/// 問い合わせを 1 回打って応答を読む。待つ上限を過ぎていれば打たない。
pub fn fetch(ctx: &Ctx, gh: &Path, query: &str, deadline: Instant) -> Reply {
    let Some(limit) = remaining(deadline) else {
        return Reply::failed(timed_out(&[]));
    };
    let r = run_split(
        ctx,
        CommandSpec::new(gh)
            .arg("api")
            .arg("graphql")
            .arg("-f")
            .arg(format!("query={query}"))
            .timeout(limit),
    );
    match &r.exit {
        Exit::TimedOut => Reply::failed(timed_out(&r.err)),
        Exit::SpawnFailed(e) => Reply::failed(cannot_check(
            READ_FAILED,
            &[&format!("gh を起こせなかった: {e}")],
        )),
        exit => Reply::parse(&r.out.join("\n"), &r.err, *exit == Exit::Code(0)),
    }
}

/// tag の一覧の続き (100 件を超える repo。`after` は前の回の cursor)
pub fn more_tags(
    ctx: &Ctx,
    gh: &Path,
    ask: &TagAsk,
    after: &str,
    deadline: Instant,
) -> Result<Page, Trouble> {
    let q = format!(
        "query {{ {}: {} {{ {} }} }}",
        alias('t', ask.name),
        repository(ask.repo),
        refs(Some(after))
    );
    fetch(ctx, gh, &q, deadline).tags(ask.name, ask.repo)
}
