//! 条件ブロックの render。全部の条件を決める render (配るとき) と、export-public の部分 render (決まる条件だけを畳み、ほかは
//! ディレクティブのまま残す) を同じ読み方で行う。
//!
//! - ブロック (`@agent`・`@host`・`@private`) は stack で持ち、自由に入れ子にできる。`@elif-agent` は一番内側が `@agent` のときだけ、
//!   `@else` は各ブロックに 1 回だけ。閉じていない・対応の無い `@else`・`@end` は誤り
//! - fenced code block の中の行はディレクティブとして読まない (`@SKILL_DIR@` だけは中も置き換える)
//! - `@include` はファイルごとに別の stack で読む (ブロックも fenced code block もファイルの中で閉じる)。出ない枝の `@include` は読まない
//! - 出力の行は、最後に頭と末尾の空行を除き、続く空行を 1 行に詰め、非空なら末尾に改行を 1 つ付ける

use std::path::{Component, Path, PathBuf};

use crate::agent::Agent;
use crate::directive::{self, Directive};
use crate::fence::{self, Fence};
use crate::host::{Host, Visibility};

/// `@include` の入れ子の上限 (一番上のファイルから数えて、この段まで読む)。
pub const MAX_INCLUDE_DEPTH: usize = 8;

/// 配るときの render の値。
#[derive(Clone, Copy, Debug)]
pub struct RenderOptions<'a> {
    /// 対象のエージェント
    pub agent: Agent,
    /// ホストの値。None で `@host` があれば誤り (ホストの値を知らない呼び手が、黙ってどちらかに倒さない)
    pub host: Option<Host>,
    /// 公開範囲。None で `@private` があれば誤り
    pub visibility: Option<Visibility>,
    /// `@SKILL_DIR@` に入れるパス (None なら置き換えない)
    pub skill_dir: Option<&'a str>,
    /// `@include` の先が収まっていなければならない dir。None なら [`default_include_root`]
    pub include_root: Option<&'a Path>,
}

impl<'a> RenderOptions<'a> {
    /// `agent` 向けで、ほかの値は全部無しの値。
    pub fn new(agent: Agent) -> Self {
        RenderOptions {
            agent,
            host: None,
            visibility: None,
            skill_dir: None,
            include_root: None,
        }
    }
}

/// render のしかた。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Mode {
    /// 全部の条件を決める (配るとき)
    Full {
        agent: Agent,
        host: Option<Host>,
        visibility: Option<Visibility>,
    },
    /// export-public の部分 render。`@private` と `@host: privateSkills`・`@host: devTracker` を off として畳み、`@agent` 系と
    /// `@host: onePassword` はディレクティブのまま残す
    Export,
}

/// `@SKILL_DIR@` に埋め込むパスを `/` 区切り・末尾 `/` なしへ正規化する。Windows の verbatim prefix (`\\?\`・`\\?\UNC\`) も外す。
pub fn normalize_skill_dir(raw: &str) -> String {
    let stripped = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!("//{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw.to_string()
    };
    let mut slashed = stripped.replace('\\', "/");
    while slashed.len() > 1 && slashed.ends_with('/') {
        slashed.pop();
    }
    slashed
}

/// `Path` を `@SKILL_DIR@` 用の正規化した字にする。
pub fn skill_dir_str(path: &Path) -> String {
    normalize_skill_dir(&path.to_string_lossy())
}

/// `@include` の既定の root: `path` の dir から上へたどって最初に `SKILL.md` のある dir (skill の dir)。git の work tree の頭 (`.git`
/// のある dir) より上へはたどらない (repo の外の `SKILL.md` を skill の dir と取り違えて、root を広げない)。見つからなければ `path` の dir。
pub fn default_include_root(path: &Path) -> PathBuf {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let start = std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    let mut dir = Some(start.as_path());
    while let Some(d) = dir {
        if d.join("SKILL.md").is_file() {
            return d.to_path_buf();
        }
        if d.join(".git").exists() {
            break;
        }
        dir = d.parent();
    }
    start
}

/// 文字列を render する (`@include` は読めない)。前の口 (Windows の runner の `agent_render::render_markdown`) と同じ形。
pub fn render_markdown(
    input: &str,
    target: Agent,
    skill_dir: Option<&str>,
    host: Option<Host>,
) -> Result<String, String> {
    let opts = RenderOptions {
        host,
        skill_dir,
        ..RenderOptions::new(target)
    };
    render_str(input, &opts, None)
}

/// 文字列を render する。`base_dir` を渡せば `@include` をそこからの相対パスで読む (root は `include_root` か `base_dir`)。
pub fn render_str(
    input: &str,
    opts: &RenderOptions,
    base_dir: Option<&Path>,
) -> Result<String, String> {
    let mut engine = Engine::new(mode_of(opts), None);
    let base = match base_dir {
        Some(b) => {
            let root = opts.include_root.unwrap_or(b);
            engine.set_root(root)?;
            Some(absolute(b)?)
        }
        None => None,
    };
    let lines = engine.render_text(input, base.as_deref(), None, 0)?;
    Ok(finish(lines, opts.skill_dir))
}

/// ファイルを render する。`@include` の root は `include_root` か [`default_include_root`]。
pub fn render_file(path: &Path, opts: &RenderOptions) -> Result<String, String> {
    let root = match opts.include_root {
        Some(r) => r.to_path_buf(),
        None => default_include_root(path),
    };
    let mut engine = Engine::new(mode_of(opts), None);
    engine.set_root(&root)?;
    let lines = engine.render_path(path)?;
    Ok(finish(lines, opts.skill_dir))
}

fn mode_of(opts: &RenderOptions) -> Mode {
    Mode::Full {
        agent: opts.agent,
        host: opts.host,
        visibility: opts.visibility,
    }
}

/// 出力の行を仕上げる: `@SKILL_DIR@` を置き換え、頭と末尾の空行を除き、続く空行を 1 行に詰め、非空なら末尾に改行を付ける。
pub(crate) fn finish(mut lines: Vec<String>, skill_dir: Option<&str>) -> String {
    if let Some(sd) = skill_dir.map(normalize_skill_dir) {
        for line in &mut lines {
            if line.contains("@SKILL_DIR@") {
                *line = line.replace("@SKILL_DIR@", &sd);
            }
        }
    }
    let start = lines
        .iter()
        .position(|l| !l.is_empty())
        .unwrap_or(lines.len());
    let end = lines
        .iter()
        .rposition(|l| !l.is_empty())
        .map_or(start, |i| i + 1);
    if start >= end {
        return String::new();
    }
    let mut out = String::new();
    let mut prev_blank = false;
    for line in &lines[start..end] {
        let blank = line.is_empty();
        if blank && prev_blank {
            continue;
        }
        out.push_str(line);
        out.push('\n');
        prev_blank = blank;
    }
    out
}

/// パスを実体のパスにする (読めなければ誤り)。Windows では `\\?\` の付いた形になるので、比べるとき (root・循環) だけに使い、
/// ファイルを読む・パスをつなぐのには [`absolute`] の形を使う。
pub(crate) fn canonical(p: &Path) -> Result<PathBuf, String> {
    std::fs::canonicalize(p).map_err(|e| format!("{} を読めません ({e})", p.display()))
}

/// 絶対パスにする (symlink は解かない。Windows でも `\\?\` を付けない)。
pub(crate) fn absolute(p: &Path) -> Result<PathBuf, String> {
    std::path::absolute(p).map_err(|e| format!("{} の場所が分かりません ({e})", p.display()))
}

/// `base` に `/` (か `\`) 区切りの相対パス `rel` を 1 段ずつつなぐ。`.` と空の段は飛ばし、`..` は字の上で 1 段上がる
/// (Windows の `\\?\` の付いたパスに `/` を含む字を直につなぐと、`/` が区切りとして読まれないため)。
pub(crate) fn join_rel(base: &Path, rel: &str) -> PathBuf {
    let mut p = base.to_path_buf();
    for seg in rel.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                p.pop();
            }
            s => p.push(s),
        }
    }
    p
}

/// ファイルを UTF-8 の字として読む。
pub(crate) fn read_text(p: &Path) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(|e| format!("{} を読めません ({e})", p.display()))
}

/// ブロックの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Agent,
    Host,
    Private,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Agent => "@agent",
            Kind::Host => "@host",
            Kind::Private => "@private",
        }
    }
}

/// ブロックの状態。
#[derive(Clone, Copy, Debug)]
enum State {
    /// 条件が決まった (ディレクティブの行は出さない)。`matched` はどれかの枝が当たったか、`active` は今の枝を出すか
    Known { matched: bool, active: bool },
    /// 条件を決めずに残す (export-public。ディレクティブの行も中の枝も全部出す)
    Keep,
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    kind: Kind,
    state: State,
    seen_else: bool,
    /// このブロックの外が出ているか (残すブロックのディレクティブの行を出すか)
    outer: bool,
}

impl Frame {
    fn emitting(&self) -> bool {
        match self.state {
            State::Known { active, .. } => active,
            State::Keep => true,
        }
    }
}

fn known(hit: bool) -> State {
    State::Known {
        matched: hit,
        active: hit,
    }
}

/// render の本体。`@include` の root と、読んでいる途中のファイルの並び (循環を見る) を持つ。
pub(crate) struct Engine {
    mode: Mode,
    /// `@include` の先が収まる dir (実体のパス)。None なら `@include` は読めない
    root: Option<PathBuf>,
    /// 読んでいる途中のファイル (実体のパス。一番上のファイルから順に)
    chain: Vec<PathBuf>,
    /// `@include` で読んだファイル (実体のパス。重ねない)
    pub(crate) included: Vec<PathBuf>,
}

impl Engine {
    pub(crate) fn new(mode: Mode, root: Option<PathBuf>) -> Self {
        Engine {
            mode,
            root,
            chain: Vec::new(),
            included: Vec::new(),
        }
    }

    pub(crate) fn set_root(&mut self, root: &Path) -> Result<(), String> {
        let canon = std::fs::canonicalize(root)
            .map_err(|e| format!("include-root ({}) を読めません ({e})", root.display()))?;
        if !canon.is_dir() {
            return Err(format!(
                "include-root ({}) がディレクトリではありません",
                root.display()
            ));
        }
        self.root = Some(canon);
        Ok(())
    }

    /// ファイルを読んで render した行 (仕上げの前)。
    pub(crate) fn render_path(&mut self, path: &Path) -> Result<Vec<String>, String> {
        if !path.is_file() {
            return Err(format!("ファイルが見つかりません: {}", path.display()));
        }
        let abs = absolute(path)?;
        let canon = canonical(path)?;
        let text = read_text(path)?;
        self.chain.push(canon);
        let res = self.render_text(&text, abs.parent(), None, 0);
        self.chain.pop();
        res
    }

    /// 字を render した行 (仕上げの前)。`base_dir` は `@include` の相対パスの基点、`label` は誤りの頭に付けるファイルの名前
    /// (一番上のファイルは None)、`depth` は `@include` の段。
    pub(crate) fn render_text(
        &mut self,
        text: &str,
        base_dir: Option<&Path>,
        label: Option<&str>,
        depth: usize,
    ) -> Result<Vec<String>, String> {
        let wrap = |e: String| match label {
            Some(l) => format!("{l}: {e}"),
            None => e,
        };
        let normalized = text.replace("\r\n", "\n");
        let mut out: Vec<String> = Vec::new();
        let mut fence: Option<Fence> = None;
        let mut stack: Vec<Frame> = Vec::new();

        for (idx, line) in normalized.lines().enumerate() {
            let line_no = idx + 1;
            let emitting = stack.iter().all(Frame::emitting);

            if let Some(f) = fence {
                if fence::closes(line, f) {
                    fence = None;
                }
                if emitting {
                    out.push(line.to_string());
                }
                continue;
            }
            if let Some(f) = fence::open(line) {
                fence = Some(f);
                if emitting {
                    out.push(line.to_string());
                }
                continue;
            }

            let Some(dir) = directive::parse(line, line_no).map_err(wrap)? else {
                if emitting {
                    out.push(line.to_string());
                }
                continue;
            };
            match dir {
                Directive::Agent(list) => {
                    let state = match self.mode {
                        Mode::Full { agent, .. } => known(list.contains(&agent)),
                        Mode::Export => State::Keep,
                    };
                    open_block(&mut stack, &mut out, Kind::Agent, state, emitting, line);
                }
                Directive::Host { name, negate } => {
                    let state = match self.mode {
                        Mode::Full { host, .. } => {
                            let Some(h) = host else {
                                return Err(wrap(format!(
                                    "{line_no} 行目: @host ブロックを展開するホストの値が渡されていません (--host)"
                                )));
                            };
                            known(h.get(name).unwrap_or(false) != negate)
                        }
                        // onePassword は配るホストで決めるので残す。privateSkills・devTracker は public な写しでは off
                        Mode::Export if name == "onePassword" => State::Keep,
                        Mode::Export => known(negate),
                    };
                    open_block(&mut stack, &mut out, Kind::Host, state, emitting, line);
                }
                Directive::Private => {
                    let state = match self.mode {
                        Mode::Full { visibility, .. } => {
                            let Some(v) = visibility else {
                                return Err(wrap(format!(
                                    "{line_no} 行目: @private ブロックを展開する公開範囲が渡されていません (--visibility)"
                                )));
                            };
                            known(v == Visibility::Private)
                        }
                        Mode::Export => known(false),
                    };
                    open_block(&mut stack, &mut out, Kind::Private, state, emitting, line);
                }
                Directive::ElifAgent(list) => {
                    let Some(top) = stack.last_mut() else {
                        return Err(wrap(format!(
                            "{line_no} 行目: 対応する @agent が無い @elif-agent です"
                        )));
                    };
                    if top.kind != Kind::Agent {
                        return Err(wrap(format!(
                            "{line_no} 行目: {} ブロックに @elif-agent は書けません",
                            top.kind.name()
                        )));
                    }
                    if top.seen_else {
                        return Err(wrap(format!(
                            "{line_no} 行目: @else の後に @elif-agent は書けません"
                        )));
                    }
                    match &mut top.state {
                        State::Known { matched, active } => {
                            if *matched {
                                *active = false;
                            } else {
                                let hit = match self.mode {
                                    Mode::Full { agent, .. } => list.contains(&agent),
                                    Mode::Export => false,
                                };
                                *matched = hit;
                                *active = hit;
                            }
                        }
                        State::Keep => {
                            if top.outer {
                                out.push(line.to_string());
                            }
                        }
                    }
                }
                Directive::Else => {
                    let Some(top) = stack.last_mut() else {
                        return Err(wrap(format!(
                            "{line_no} 行目: 対応する @agent・@host・@private が無い @else です"
                        )));
                    };
                    if top.seen_else {
                        return Err(wrap(format!("{line_no} 行目: @else が重複しています")));
                    }
                    top.seen_else = true;
                    match &mut top.state {
                        State::Known { matched, active } => {
                            *active = !*matched;
                            *matched = true;
                        }
                        State::Keep => {
                            if top.outer {
                                out.push(line.to_string());
                            }
                        }
                    }
                }
                Directive::End => {
                    let Some(top) = stack.pop() else {
                        return Err(wrap(format!(
                            "{line_no} 行目: 対応する @agent・@host・@private が無い @end です"
                        )));
                    };
                    if matches!(top.state, State::Keep) && top.outer {
                        out.push(line.to_string());
                    }
                }
                Directive::Include(raw) => {
                    // 出ない枝の @include は読まない (ファイルが無くても誤りにしない)
                    if emitting {
                        let lines = self.include(&raw, base_dir, line_no, depth).map_err(wrap)?;
                        out.extend(lines);
                    }
                }
            }
        }

        if let Some(top) = stack.last() {
            return Err(wrap(format!(
                "EOF: {} ブロックが @end で閉じられていません",
                top.kind.name()
            )));
        }
        // @include で読んだファイルの fence が開いたままだと、入れた所の後ろの行が、render の読み方 (ファイルごとに fence を閉じる)
        // と出力の Markdown (fence が続く) とでずれる (export-public の写しを render した結果も変わる)
        if depth > 0 && fence.is_some() {
            return Err(wrap(
                "EOF: fenced code block が閉じられていません (@include で読むファイルは、開いた fence を閉じて終えます)"
                    .to_string(),
            ));
        }
        Ok(out)
    }

    /// `@include: <raw>` を読み、中身を render した行。
    fn include(
        &mut self,
        raw: &str,
        base_dir: Option<&Path>,
        line_no: usize,
        depth: usize,
    ) -> Result<Vec<String>, String> {
        let (Some(root), Some(base)) = (self.root.clone(), base_dir) else {
            return Err(format!(
                "{line_no} 行目: @include はファイルから render するときだけ使えます (相対パスの基点が無い): {raw}"
            ));
        };
        if depth + 1 > MAX_INCLUDE_DEPTH {
            return Err(format!(
                "{line_no} 行目: @include の入れ子が深すぎます ({MAX_INCLUDE_DEPTH} 段まで): {raw}"
            ));
        }
        let rel = Path::new(raw);
        if matches!(
            rel.components().next(),
            Some(Component::Prefix(_) | Component::RootDir)
        ) {
            return Err(format!(
                "{line_no} 行目: @include のパスは、今のファイルのディレクトリからの相対パスで書きます: {raw}"
            ));
        }
        let target = join_rel(base, raw);
        let canon = std::fs::canonicalize(&target)
            .map_err(|e| format!("{line_no} 行目: @include の先が見つかりません: {raw} ({e})"))?;
        if !canon.starts_with(&root) {
            return Err(format!(
                "{line_no} 行目: @include の先が include-root ({}) の外です: {raw}",
                root.display()
            ));
        }
        if !canon.is_file() {
            return Err(format!(
                "{line_no} 行目: @include の先がファイルではありません: {raw}"
            ));
        }
        if self.chain.contains(&canon) {
            let mut names: Vec<String> = self.chain.iter().map(|p| self.display(p)).collect();
            names.push(self.display(&canon));
            return Err(format!(
                "{line_no} 行目: @include が循環しています ({})",
                names.join(" → ")
            ));
        }
        let text = read_text(&canon)?;
        if !self.included.contains(&canon) {
            self.included.push(canon.clone());
        }
        let label = self.display(&canon);
        self.chain.push(canon);
        let res = self.render_text(&text, target.parent(), Some(&label), depth + 1);
        self.chain.pop();
        res
    }

    /// 誤りに出すパス (root からの相対。外なら全体)。
    fn display(&self, p: &Path) -> String {
        match self.root.as_deref().and_then(|r| p.strip_prefix(r).ok()) {
            Some(rel) if !rel.as_os_str().is_empty() => rel.to_string_lossy().replace('\\', "/"),
            _ => p.display().to_string(),
        }
    }
}

/// ブロックを開く。残すブロックは、外が出ていればディレクティブの行も出す。
fn open_block(
    stack: &mut Vec<Frame>,
    out: &mut Vec<String>,
    kind: Kind,
    state: State,
    outer: bool,
    line: &str,
) {
    if matches!(state, State::Keep) && outer {
        out.push(line.to_string());
    }
    stack.push(Frame {
        kind,
        state,
        seen_else: false,
        outer,
    });
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - `@agent:`・`@elif-agent:`・`@else`・`@end` が 3 agent それぞれに正しく展開され、3 行以上の連続空行が 1 行の空行に正規化される
    //!   (前の 3 実装と同じバイト列)
    //! - fenced code block (```` ``` ```` と `~~~`) の内側のディレクティブはリテラルとして素通しされ、`@SKILL_DIR@` は中も置き換わる
    //! - `@host:` の 3 条件 (onePassword・privateSkills・devTracker) と `!` の否定、`@private` が値で出し分けられる。値を渡さずに
    //!   `@host`・`@private` があれば誤り
    //! - `@agent`・`@host`・`@private` を自由に入れ子にでき、出ない外側の中の内側は出ない。`@elif-agent` は一番内側が `@agent` の
    //!   ときだけ。`@else` の重複・対応の無い `@else`/`@end`/`@elif-agent`・EOF の閉じ忘れは誤り
    //! - `@include` は今のファイルの dir からの相対パスで読み、中にも全ディレクティブを当てる。出ない枝の `@include` は読まない
    //!   (無いファイルでも誤りにしない)。root の外 (`..`・symlink・絶対パス)・無いファイル・循環・9 段目・fence を開いたまま終わる
    //!   ファイルは誤り (一番上のファイルの閉じない fence は Markdown と同じく文末まで)
    //! - 既定の root は上へたどった skill の dir で、git の work tree の頭より上の `SKILL.md` はたどらない
    //! - 相対パスは `/`・`\\` の段ごとにつなぎ、`..` は字の上で上がる (Windows の `\\?\` の付いたパスでも)
    //! - export の部分 render は `@private` と `@host: privateSkills`・`@host: devTracker` だけを畳み (否定は残す)、`@agent` 系と
    //!   `@host: onePassword` はディレクティブのまま、入れ子の内側だけを畳む。`@SKILL_DIR@` は残す

    use super::*;
    use crate::testutil::TempDir;

    const SAMPLE_DOC: &str = "\
<!-- @agent: claude -->
claude-only-head
<!-- @end -->

# 共通見出し

<!-- @agent: claude -->
Claude 固有の説明
<!-- @elif-agent: agy, codex -->
agy と codex 共通の説明
<!-- @else -->
ここには来ない
<!-- @end -->

```md
<!-- @agent: claude -->
これはリテラル: @SKILL_DIR@/scripts/run.sh
<!-- @end -->
```

~~~text
<!-- @agent: unknown -->
チルダ fence 内も素通し
~~~

本文での参照: `@SKILL_DIR@/scripts/tool.sh`



<!-- @agent: codex -->
Codex だけ
<!-- @end -->

おわり
";

    #[test]
    fn renders_for_all_three_agents() {
        let c = render_markdown(
            SAMPLE_DOC,
            Agent::Claude,
            Some(r"C:\repo\skills\pjp-x\"),
            None,
        )
        .unwrap();
        assert_eq!(
            c,
            "claude-only-head\n\n# 共通見出し\n\nClaude 固有の説明\n\n```md\n<!-- @agent: claude -->\nこれはリテラル: C:/repo/skills/pjp-x/scripts/run.sh\n<!-- @end -->\n```\n\n~~~text\n<!-- @agent: unknown -->\nチルダ fence 内も素通し\n~~~\n\n本文での参照: `C:/repo/skills/pjp-x/scripts/tool.sh`\n\nおわり\n"
        );
        let a =
            render_markdown(SAMPLE_DOC, Agent::Agy, Some("/nix/store/abc-pjp-x/"), None).unwrap();
        assert_eq!(
            a,
            "# 共通見出し\n\nagy と codex 共通の説明\n\n```md\n<!-- @agent: claude -->\nこれはリテラル: /nix/store/abc-pjp-x/scripts/run.sh\n<!-- @end -->\n```\n\n~~~text\n<!-- @agent: unknown -->\nチルダ fence 内も素通し\n~~~\n\n本文での参照: `/nix/store/abc-pjp-x/scripts/tool.sh`\n\nおわり\n"
        );
        let x =
            render_markdown(SAMPLE_DOC, Agent::Codex, Some("/home/u/skills/pjp-x"), None).unwrap();
        assert_eq!(
            x,
            "# 共通見出し\n\nagy と codex 共通の説明\n\n```md\n<!-- @agent: claude -->\nこれはリテラル: /home/u/skills/pjp-x/scripts/run.sh\n<!-- @end -->\n```\n\n~~~text\n<!-- @agent: unknown -->\nチルダ fence 内も素通し\n~~~\n\n本文での参照: `/home/u/skills/pjp-x/scripts/tool.sh`\n\nCodex だけ\n\nおわり\n"
        );
        // CRLF と空の文書
        assert_eq!(
            render_markdown(
                "plain text\r\n\r\n\r\nline 2\r\n",
                Agent::Claude,
                None,
                None
            )
            .unwrap(),
            "plain text\n\nline 2\n"
        );
        assert_eq!(
            render_markdown("\n\n", Agent::Claude, None, None).unwrap(),
            ""
        );
    }

    fn full(
        agent: Agent,
        host: Option<Host>,
        visibility: Option<Visibility>,
    ) -> RenderOptions<'static> {
        RenderOptions {
            host,
            visibility,
            ..RenderOptions::new(agent)
        }
    }

    fn host(list: &str) -> Option<Host> {
        Some(Host::parse_list(list).unwrap())
    }

    #[test]
    fn renders_host_and_private_blocks() {
        let doc = "\
---
name: pjp-x
description: >-
  <!-- @host: onePassword -->
  1Password で
  <!-- @else -->
  1Password なしで
  <!-- @end -->
---

<!-- @host: privateSkills -->
private skill あり
<!-- @end -->
<!-- @host: !devTracker -->
Dev Tracker なし
<!-- @else -->
Dev Tracker あり
<!-- @end -->
<!-- @private -->
private の文
<!-- @else -->
public の文
<!-- @end -->
";
        let on = render_str(
            doc,
            &full(
                Agent::Claude,
                host("onePassword privateSkills devTracker"),
                Some(Visibility::Private),
            ),
            None,
        )
        .unwrap();
        assert_eq!(
            on,
            "---\nname: pjp-x\ndescription: >-\n  1Password で\n---\n\nprivate skill あり\nDev Tracker あり\nprivate の文\n"
        );
        let off = render_str(
            doc,
            &full(Agent::Agy, host(""), Some(Visibility::Public)),
            None,
        )
        .unwrap();
        assert_eq!(
            off,
            "---\nname: pjp-x\ndescription: >-\n  1Password なしで\n---\n\nDev Tracker なし\npublic の文\n"
        );
        // 値を渡さなければ誤り
        let e = render_str(
            doc,
            &full(Agent::Claude, None, Some(Visibility::Public)),
            None,
        )
        .unwrap_err();
        assert!(e.contains("ホストの値"), "{e}");
        let e = render_str(doc, &full(Agent::Claude, host(""), None), None).unwrap_err();
        assert!(e.contains("公開範囲"), "{e}");
        // @host・@private の無い文書は値が無くてもよい
        assert!(render_markdown(SAMPLE_DOC, Agent::Claude, None, None).is_ok());
    }

    #[test]
    fn nests_blocks_freely() {
        let doc = "\
<!-- @agent: claude, agy -->
A
<!-- @host: onePassword -->
A-op
<!-- @private -->
A-op-private
<!-- @agent: agy -->
A-op-private-agy
<!-- @end -->
<!-- @end -->
<!-- @else -->
A-noop
<!-- @end -->
<!-- @elif-agent: codex -->
C
<!-- @private -->
C-private
<!-- @end -->
<!-- @end -->
";
        let r = |a, h: &str, v| render_str(doc, &full(a, host(h), Some(v)), None).unwrap();
        assert_eq!(
            r(Agent::Claude, "onePassword", Visibility::Private),
            "A\nA-op\nA-op-private\n"
        );
        assert_eq!(
            r(Agent::Agy, "onePassword", Visibility::Private),
            "A\nA-op\nA-op-private\nA-op-private-agy\n"
        );
        assert_eq!(r(Agent::Agy, "", Visibility::Private), "A\nA-noop\n");
        assert_eq!(
            r(Agent::Codex, "onePassword", Visibility::Private),
            "C\nC-private\n"
        );
        assert_eq!(r(Agent::Codex, "onePassword", Visibility::Public), "C\n");
        // 出ない外側の中の @elif-agent・@else は、外側の中だけで効く
        let doc2 = "<!-- @private -->\n<!-- @agent: agy -->\nX\n<!-- @else -->\nY\n<!-- @end -->\n<!-- @end -->\nZ\n";
        assert_eq!(
            render_str(
                doc2,
                &full(Agent::Claude, None, Some(Visibility::Public)),
                None
            )
            .unwrap(),
            "Z\n"
        );
        assert_eq!(
            render_str(
                doc2,
                &full(Agent::Claude, None, Some(Visibility::Private)),
                None
            )
            .unwrap(),
            "Y\nZ\n"
        );
    }

    #[test]
    fn rejects_invalid_structures() {
        let bad = [
            "<!-- @elif-agent: agy -->\nx\n<!-- @end -->\n",
            "<!-- @else -->\nx\n<!-- @end -->\n",
            "<!-- @end -->\n",
            "<!-- @agent: claude -->\na\n<!-- @else -->\nb\n<!-- @elif-agent: agy -->\nc\n<!-- @end -->\n",
            "<!-- @agent: claude -->\na\n<!-- @else -->\nb\n<!-- @else -->\nc\n<!-- @end -->\n",
            "<!-- @agent: claude -->\nunclosed\n",
            "<!-- @host: onePassword -->\na\n<!-- @elif-agent: agy -->\nb\n<!-- @end -->\n",
            "<!-- @private -->\na\n<!-- @elif-agent: agy -->\nb\n<!-- @end -->\n",
            "<!-- @agent: claude -->\n<!-- @host: onePassword -->\nx\n<!-- @elif-agent: agy -->\n<!-- @end -->\n<!-- @end -->\n",
            "<!-- @private -->\n<!-- @else -->\n<!-- @else -->\n<!-- @end -->\n",
            "<!-- @host: !onePassword -->\nunclosed\n",
            "<!-- @agent: claude -->\n<!-- @private -->\nx\n<!-- @end -->\n",
        ];
        for src in bad {
            assert!(
                render_str(
                    src,
                    &full(Agent::Claude, host(""), Some(Visibility::Public)),
                    None
                )
                .is_err(),
                "誤りになるべき: {src:?}"
            );
        }
        let e = render_str(
            "<!-- @agent: claude -->\n<!-- @host: onePassword -->\n",
            &full(Agent::Claude, host(""), None),
            None,
        )
        .unwrap_err();
        assert!(
            e.contains("@host ブロックが @end で閉じられていません"),
            "{e}"
        );
    }

    #[test]
    fn includes_files_relative_to_the_current_file() {
        let t = TempDir::new("include");
        t.write("skill/SKILL.md", "head\n<!-- @include: references/part.md -->\n<!-- @private -->\n<!-- @include: missing.md -->\n<!-- @end -->\ntail @SKILL_DIR@\n");
        t.write("skill/references/part.md", "\n<!-- @agent: agy -->\nagy part\n<!-- @else -->\nother part\n<!-- @end -->\n<!-- @include: ../shared/deep.md -->\n");
        t.write(
            "skill/shared/deep.md",
            "deep @SKILL_DIR@\n```\n<!-- @include: nope.md -->\n```\n",
        );
        let skill = t.path().join("skill");
        let opts = RenderOptions {
            skill_dir: Some("/s"),
            visibility: Some(Visibility::Public),
            ..RenderOptions::new(Agent::Agy)
        };
        assert_eq!(
            render_file(&skill.join("SKILL.md"), &opts).unwrap(),
            "head\n\nagy part\ndeep /s\n```\n<!-- @include: nope.md -->\n```\ntail /s\n"
        );
        // 出る枝の @include の先が無ければ誤り
        let opts_private = RenderOptions {
            visibility: Some(Visibility::Private),
            ..opts
        };
        let e = render_file(&skill.join("SKILL.md"), &opts_private).unwrap_err();
        assert!(
            e.contains("@include の先が見つかりません: missing.md"),
            "{e}"
        );
        // references の中のファイルを直に render しても、root は skill の dir
        assert_eq!(
            render_file(
                &skill.join("references/part.md"),
                &RenderOptions::new(Agent::Claude)
            )
            .unwrap(),
            "other part\ndeep @SKILL_DIR@\n```\n<!-- @include: nope.md -->\n```\n"
        );
    }

    #[test]
    fn rejects_unsafe_and_cyclic_includes() {
        let t = TempDir::new("include-bad");
        t.write("outside.md", "secret\n");
        t.write("skill/SKILL.md", "x\n");
        t.write("skill/up.md", "<!-- @include: ../outside.md -->\n");
        t.write(
            "skill/abs.md",
            format!(
                "<!-- @include: {} -->\n",
                t.path().join("outside.md").display()
            ),
        );
        t.write("skill/a.md", "<!-- @include: b.md -->\n");
        t.write("skill/b.md", "<!-- @include: a.md -->\n");
        t.write("skill/self.md", "<!-- @include: self.md -->\n");
        t.write("skill/dir.md", "<!-- @include: refs -->\n");
        std::fs::create_dir_all(t.path().join("skill/refs")).unwrap();
        for i in 0..=MAX_INCLUDE_DEPTH {
            t.write(
                &format!("skill/d{i}.md"),
                format!("<!-- @include: d{}.md -->\n", i + 1),
            );
        }
        t.write(&format!("skill/d{}.md", MAX_INCLUDE_DEPTH + 1), "bottom\n");
        let skill = t.path().join("skill");
        let opts = RenderOptions::new(Agent::Claude);
        let err = |name: &str| render_file(&skill.join(name), &opts).unwrap_err();
        assert!(err("up.md").contains("include-root"), "{}", err("up.md"));
        assert!(err("abs.md").contains("相対パス"), "{}", err("abs.md"));
        assert!(err("a.md").contains("循環"), "{}", err("a.md"));
        assert!(err("self.md").contains("循環"), "{}", err("self.md"));
        assert!(
            err("dir.md").contains("ファイルではありません"),
            "{}",
            err("dir.md")
        );
        assert!(err("d0.md").contains("深すぎます"), "{}", err("d0.md"));
        // 8 段までは読める
        assert_eq!(
            render_file(&skill.join("d1.md"), &opts).unwrap(),
            "bottom\n"
        );
        // 文字列からは @include を読めない
        assert!(render_markdown("<!-- @include: x.md -->\n", Agent::Claude, None, None).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(t.path().join("outside.md"), skill.join("link.md")).unwrap();
            t.write("skill/via-link.md", "<!-- @include: link.md -->\n");
            assert!(
                err("via-link.md").contains("include-root"),
                "{}",
                err("via-link.md")
            );
        }
    }

    #[test]
    fn rejects_an_included_file_that_leaves_a_fence_open() {
        let t = TempDir::new("include-fence");
        t.write(
            "s/SKILL.md",
            "<!-- @include: part.md -->\n<!-- @agent: claude -->\nclaude\n<!-- @end -->\n",
        );
        t.write("s/part.md", "```sh\necho open\n");
        let opts = RenderOptions::new(Agent::Claude);
        let e = render_file(&t.path().join("s/SKILL.md"), &opts).unwrap_err();
        assert!(e.contains("part.md: EOF: fenced code block"), "{e}");
        // 一番上のファイルの閉じない fence は、Markdown と同じく文末まで code block
        let top = t.write("s/top.md", "x\n```\n<!-- @agent: agy -->\n");
        assert_eq!(
            render_file(&top, &opts).unwrap(),
            "x\n```\n<!-- @agent: agy -->\n"
        );
    }

    #[test]
    fn stops_the_default_root_at_the_git_work_tree() {
        let t = TempDir::new("include-root-git");
        // repo の外 (上) の SKILL.md と、その隣の秘密
        t.write("SKILL.md", "unrelated\n");
        t.write("secret.md", "secret\n");
        t.write("repo/.git/HEAD", "ref: refs/heads/main\n");
        let rule = t.write("repo/rules/r.md", "<!-- @include: ../../secret.md -->\n");
        let canon = |rel: &str| std::fs::canonicalize(t.path().join(rel)).unwrap();
        assert_eq!(default_include_root(&rule), canon("repo/rules"));
        let e = render_file(&rule, &RenderOptions::new(Agent::Claude)).unwrap_err();
        assert!(e.contains("include-root"), "{e}");
        // work tree の中の skill の dir へはたどる
        t.write("repo/skills/s/SKILL.md", "x\n");
        let reference = t.write("repo/skills/s/references/a.md", "y\n");
        assert_eq!(default_include_root(&reference), canon("repo/skills/s"));
    }

    #[test]
    fn joins_relative_paths_segment_by_segment() {
        let base = Path::new("/a/b");
        assert_eq!(join_rel(base, "x/y.md"), Path::new("/a/b/x/y.md"));
        assert_eq!(join_rel(base, "./x/../y.md"), Path::new("/a/b/y.md"));
        assert_eq!(join_rel(base, "../c\\d.md"), Path::new("/a/c/d.md"));
        // Windows の `\\?\` の付いたパスでも、`/` で区切ってつなぐ
        #[cfg(windows)]
        assert_eq!(
            join_rel(Path::new(r"\\?\C:\s"), "references/x.md"),
            Path::new(r"\\?\C:\s\references\x.md")
        );
    }

    fn export(doc: &str) -> String {
        let t = TempDir::new("export-lines");
        let p = t.write("SKILL.md", doc);
        let mut engine = Engine::new(Mode::Export, None);
        engine.set_root(t.path()).unwrap();
        finish(engine.render_path(&p).unwrap(), None)
    }

    #[test]
    fn export_mode_folds_only_private_conditions() {
        let doc = "\
<!-- @agent: claude -->
claude
<!-- @private -->
claude-private
<!-- @else -->
claude-public
<!-- @end -->
<!-- @elif-agent: agy -->
agy @SKILL_DIR@
<!-- @else -->
other
<!-- @end -->
<!-- @host: onePassword -->
op
<!-- @host: devTracker -->
op-dt
<!-- @end -->
<!-- @else -->
no-op
<!-- @end -->
<!-- @host: !privateSkills -->
no-private-skills
<!-- @else -->
private-skills
<!-- @end -->
<!-- @private -->
<!-- @agent: codex -->
gone
<!-- @end -->
<!-- @end -->
";
        assert_eq!(
            export(doc),
            "<!-- @agent: claude -->\nclaude\nclaude-public\n<!-- @elif-agent: agy -->\nagy @SKILL_DIR@\n<!-- @else -->\nother\n<!-- @end -->\n<!-- @host: onePassword -->\nop\n<!-- @else -->\nno-op\n<!-- @end -->\nno-private-skills\n"
        );
    }
}
