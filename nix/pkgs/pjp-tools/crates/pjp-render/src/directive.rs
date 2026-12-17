//! 1 行のディレクティブ (`<!-- @agent: … -->` など) を読む。行の前後の空白を除いて `<!--` で始まり `-->` で終わる行だけを見る。

use crate::agent::Agent;
use crate::host::Host;

/// 読んだディレクティブ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Directive {
    /// `<!-- @agent: <list> -->`
    Agent(Vec<Agent>),
    /// `<!-- @elif-agent: <list> -->`
    ElifAgent(Vec<Agent>),
    /// `<!-- @host: [!]<条件> -->` (名前は [`Host::FEATURES`] のどれか)
    Host { name: &'static str, negate: bool },
    /// `<!-- @private -->`
    Private,
    /// `<!-- @else -->`
    Else,
    /// `<!-- @end -->`
    End,
    /// `<!-- @include: <相対パス> -->`
    Include(String),
}

/// ディレクティブの名前 (後ろに空白・`:`・行末が続けばディレクティブの書き損じとして誤りにする)。
const KEYWORDS: [&str; 7] = [
    "@agent",
    "@elif-agent",
    "@host",
    "@private",
    "@else",
    "@end",
    "@include",
];

/// 行がディレクティブなら読む。ディレクティブの名前で始まるのに形が違えば誤り (`<!-- @agent claude -->` など)。
pub(crate) fn parse(line: &str, line_no: usize) -> Result<Option<Directive>, String> {
    let trimmed = line.trim_matches([' ', '\t']);
    if trimmed.len() < 7 {
        return Ok(None);
    }
    let Some(body) = trimmed
        .strip_prefix("<!--")
        .and_then(|s| s.strip_suffix("-->"))
    else {
        return Ok(None);
    };
    let inner = body.trim_matches([' ', '\t']);
    if let Some(rest) = inner.strip_prefix("@agent:") {
        return parse_agent_list(rest, line_no).map(|l| Some(Directive::Agent(l)));
    }
    if let Some(rest) = inner.strip_prefix("@elif-agent:") {
        return parse_agent_list(rest, line_no).map(|l| Some(Directive::ElifAgent(l)));
    }
    if let Some(rest) = inner.strip_prefix("@host:") {
        let (name, negate) = parse_host_cond(rest, line_no)?;
        return Ok(Some(Directive::Host { name, negate }));
    }
    if let Some(rest) = inner.strip_prefix("@include:") {
        let path = rest.trim_matches([' ', '\t']);
        if path.is_empty() {
            return Err(format!(
                "{line_no} 行目: @include のパスが指定されていません"
            ));
        }
        return Ok(Some(Directive::Include(path.to_string())));
    }
    match inner {
        "@private" => return Ok(Some(Directive::Private)),
        "@else" => return Ok(Some(Directive::Else)),
        "@end" => return Ok(Some(Directive::End)),
        _ => {}
    }
    for kw in KEYWORDS {
        if let Some(rest) = inner.strip_prefix(kw)
            && (rest.is_empty()
                || rest.starts_with(' ')
                || rest.starts_with('\t')
                || rest.starts_with(':'))
        {
            return Err(format!(
                "{line_no} 行目: 不正な条件ディレクティブ構文です: {trimmed}"
            ));
        }
    }
    Ok(None)
}

/// `,`・空白・タブで区切ったエージェントの並び。空・知らない名前は誤り。
fn parse_agent_list(raw: &str, line_no: usize) -> Result<Vec<Agent>, String> {
    let mut out = Vec::new();
    for tok in raw.split([',', ' ', '\t']).filter(|t| !t.is_empty()) {
        let Some(agent) = Agent::parse(tok) else {
            return Err(format!(
                "{line_no} 行目: 未知のエージェント名 '{tok}' (claude / agy / codex のみ指定できます)"
            ));
        };
        out.push(agent);
    }
    if out.is_empty() {
        return Err(format!(
            "{line_no} 行目: エージェント名が指定されていません"
        ));
    }
    Ok(out)
}

/// `@host:` の条件を 1 つだけ読む (`!` で否定)。名前は [`Host::FEATURES`] のどれか。
fn parse_host_cond(raw: &str, line_no: usize) -> Result<(&'static str, bool), String> {
    let toks: Vec<&str> = raw
        .split([',', ' ', '\t'])
        .filter(|t| !t.is_empty())
        .collect();
    let tok = match toks.as_slice() {
        [] => return Err(format!("{line_no} 行目: ホストの条件が指定されていません")),
        [t] => *t,
        _ => return Err(format!("{line_no} 行目: ホストの条件は 1 つだけ書けます")),
    };
    let (negate, name) = match tok.strip_prefix('!') {
        Some(rest) => (true, rest),
        None => (false, tok),
    };
    let Some(known) = Host::FEATURES.iter().copied().find(|f| *f == name) else {
        return Err(format!(
            "{line_no} 行目: 未知のホストの条件 '{name}' ({} のどれかを指定できます)",
            Host::FEATURES.join("・")
        ));
    };
    Ok((known, negate))
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 7 種のディレクティブを読み、`,`・空白・タブの区切りと前後の空白を許す
    //! - ディレクティブの名前で始まる書き損じ (`:` が無い・余分な字・空のリスト・知らない名前・2 つの条件) は誤り
    //! - ふつうのコメントと、名前の続きが別の語 (`@endpoint` など) の行はディレクティブでない

    use super::*;

    #[test]
    fn parses_directives() {
        assert_eq!(
            parse("<!-- @agent: claude, agy -->", 1).unwrap(),
            Some(Directive::Agent(vec![Agent::Claude, Agent::Agy]))
        );
        assert_eq!(
            parse("  <!--@elif-agent:\tcodex-->  ", 1).unwrap(),
            Some(Directive::ElifAgent(vec![Agent::Codex]))
        );
        assert_eq!(
            parse("<!-- @host: !devTracker -->", 1).unwrap(),
            Some(Directive::Host {
                name: "devTracker",
                negate: true
            })
        );
        assert_eq!(
            parse("<!-- @host:\tprivateSkills, -->", 1).unwrap(),
            Some(Directive::Host {
                name: "privateSkills",
                negate: false
            })
        );
        assert_eq!(
            parse("<!-- @private -->", 1).unwrap(),
            Some(Directive::Private)
        );
        assert_eq!(parse("<!-- @else -->", 1).unwrap(), Some(Directive::Else));
        assert_eq!(parse("<!-- @end -->", 1).unwrap(), Some(Directive::End));
        assert_eq!(
            parse("<!-- @include: references/a b.md -->", 1).unwrap(),
            Some(Directive::Include("references/a b.md".to_string()))
        );
    }

    #[test]
    fn rejects_malformed_directives() {
        for bad in [
            "<!-- @agent: foo -->",
            "<!-- @agent: -->",
            "<!-- @agent claude -->",
            "<!-- @elif-agent -->",
            "<!-- @host: -->",
            "<!-- @host: ! -->",
            "<!-- @host: foo -->",
            "<!-- @host: onePassword devTracker -->",
            "<!-- @host onePassword -->",
            "<!-- @private: x -->",
            "<!-- @private x -->",
            "<!-- @else extra -->",
            "<!-- @end extra -->",
            "<!-- @include -->",
            "<!-- @include: -->",
            "<!-- @include x.md -->",
        ] {
            assert!(parse(bad, 3).is_err(), "誤りになるべき: {bad:?}");
        }
        let e = parse("<!-- @host: foo -->", 3).unwrap_err();
        assert!(e.starts_with("3 行目: "), "{e}");
    }

    #[test]
    fn ignores_plain_comments() {
        for ok in [
            "<!-- normal comment -->",
            "<!-- @endpoint -->",
            "<!-- @privately -->",
            "<!-- @agents: x -->",
            "text <!-- @end -->",
            "<!-- Generated by pjp render export-public; do not edit directly. -->",
            "<!---->",
        ] {
            assert_eq!(parse(ok, 1).unwrap(), None, "{ok:?}");
        }
    }
}
