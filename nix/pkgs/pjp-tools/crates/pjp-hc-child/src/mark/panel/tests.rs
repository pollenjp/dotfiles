//! panel の木の漏れの検査の部品のテスト (hook を通した場面は mark/hook/tests.rs)。

use serde_json::json;

use super::*;

fn pr(owner: &str, repo: &str, number: u64) -> Pr {
    Pr {
        owner: owner.to_owned(),
        repo: repo.to_owned(),
        number,
    }
}

#[test]
fn pr_urls_reads_github_pull_urls_in_order() {
    let text = "PR: https://github.com/example-org/dot.files/pull/393 と \
                <https://github.com/Example-Org/Dot.Files/pull/393/files>、\
                (https://github.com/o/r/pull/7)。issue https://github.com/o/r/issues/8・\
                https://github.com/o/r/pull/ は数えない";
    assert_eq!(
        pr_urls(text),
        [pr("example-org", "dot.files", 393), pr("o", "r", 7)]
    );
    assert_eq!(pr("o", "r", 7).url(), "https://github.com/o/r/pull/7");
    assert_eq!(pr("o", "r", 7).short(), "r#7");
    assert!(pr_urls("api.github.com/repos/o/r/pulls/1").is_empty());
}

#[test]
fn hc_report_takes_sender_and_body() {
    let (from, body) = hc_report("<hc from=\"host-a/t13\">X-1: PR を出した</hc>").unwrap();
    assert_eq!(from, "host-a/t13");
    assert_eq!(body, "X-1: PR を出した</hc>");
    // 札に名前が付く形・包まれた形
    let (from, _) = hc_report("<pasted_content id=\"1\">\n<hc from=\"t5 worker\">x</hc>").unwrap();
    assert_eq!(from, "t5");
    let (from, _) = hc_report("<hc>x</hc>").unwrap();
    assert_eq!(from, "");
    // ユーザーの発言・Notion のコメント・裏の作業の知らせは札でない
    for p in [
        "ふつうの文 https://github.com/o/r/pull/1",
        "<hc from=\"t5 pjp-hubd\">[Notion のコメント] X-1 · x</hc>",
        "<task-notification>x</task-notification>",
        "<hcx>a</hcx>",
    ] {
        assert!(hc_report(p).is_none(), "{p:?}");
    }
}

fn panel(sections: serde_json::Value) -> Tree {
    Tree::parse(&json!({"version": 1, "sections": sections}).to_string()).unwrap()
}

#[test]
fn tree_finds_children_tickets_and_prs_in_the_work_section() {
    let t = panel(json!([
        {"type": "markdown", "id": "now", "text": "子 Z が dotfiles#900 を出した TKT-77"},
        {"type": "work", "id": "work", "title": "チケット・進み具合・PR", "rows": [
            {"title": "ハブ", "who": "ハブ", "children": [
                {"id": "TKT-12", "title": "子の題", "who": "子 E · host-a/t13", "children": [
                    {"kind": "pr", "id": "dotfiles#12", "url": "https://github.com/o/dotfiles/pull/12", "state": "open"}
                ]},
                {"id": "F", "title": "チケットの無い子", "who": "子 F · host-b/t2"}
            ]},
            {"kind": "pr", "id": "other#3", "related": true, "url": "https://github.com/O/Other/pull/3"}
        ]}
    ]));
    assert!(t.has_child("E"));
    assert!(t.has_child("F"));
    assert!(!t.has_child("Z"), "markdown の節は見ない");
    assert!(!t.has_child("EF"));
    assert!(t.has_ticket("TKT-12"));
    assert!(!t.has_ticket("TKT-1"));
    assert!(!t.has_ticket("TKT-77"));
    assert!(t.has_pr(&pr("o", "dotfiles", 12)));
    assert!(
        t.has_pr(&pr("o", "other", 3)),
        "URL の大文字小文字は問わない"
    );
    assert!(!t.has_pr(&pr("o", "dotfiles", 1)));
    assert!(!t.has_pr(&pr("o", "dotfiles", 900)));
}

#[test]
fn tree_reads_the_old_three_sections() {
    let t = panel(json!([
        {"type": "flow", "id": "kids", "rows": [
            {"label": "子 G hook を足す", "sub": "TKT-5 · dotfiles #44", "steps": [{"label": "PR", "state": "done"}]}
        ]},
        {"type": "prs", "id": "prs", "rows": [
            {"id": "infra#2", "title": "x", "url": "https://github.com/o/infra/pull/2"}
        ]}
    ]));
    assert!(t.has_child("G"));
    assert!(t.has_ticket("TKT-5"));
    assert!(t.has_pr(&pr("o", "dotfiles", 44)));
    assert!(t.has_pr(&pr("o", "infra", 2)));
    // 名前の一部だけ同じ repo は別
    assert!(!t.has_pr(&pr("o", "fra", 2)));
}

#[test]
fn tree_rejects_broken_json() {
    assert!(Tree::parse("{\"sections\": [\n").is_err());
    assert!(Tree::parse("{}").is_err());
    assert!(Tree::parse("{\"sections\": []}").is_ok());
}
