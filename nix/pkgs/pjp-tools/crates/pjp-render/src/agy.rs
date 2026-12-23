//! Antigravity (`agy`) の skill の一覧を小さく保つ。
//!
//! agy は skill の置き場 (`~/.gemini/config/skills`) の直下の `<名前>/SKILL.md` を見つけ、名前・場所・説明をどの会話の一覧にも入れる。
//! 話題ごとの skill (`metadata.pjp-pack`) は、入口 (`pjp-pack-<pack>`) を配るホストでは frontmatter に `disable-model-invocation: true` を
//! 足して配り、一覧から外す ([`topic`])。置く所は変えないので、ユーザーは `/<名前>` で打て、agy は入口の目録で選んだ skill の
//! `SKILL.md` をファイルとして読める。この鍵は agy の公式の文書には無いが、agy の同梱の skill (`/swarm` など) が使っていて、1.6.3 で
//! 一覧に出ないことと `/<名前>` で打てることを確かめた。
//!
//! 一部の pack の skill を一覧に戻して起こす会話 (`pjp child new --cli agy --pack <pack>`) のために、説明だけの小さな `SKILL.md` を入口の
//! dir の中 ([`PACK_SKILLS_DIR`]) に置く。`agy --add-dir <入口の dir>` で起こすと、agy は足した dir の `.agents/skills/` も見つけ、同じ名前では
//! そちらを使う (入口の dir の中は、足さない限り見つけない)。

use std::collections::BTreeSet;
use std::path::Path;

use crate::frontmatter::{self, block, disables_model_invocation, packs};

/// pack の入口の skill の名前の頭 (`pjp-pack-<pack>`)。
pub const ENTRY_PREFIX: &str = "pjp-pack-";
/// 入口の dir の中の、一覧に戻すための `SKILL.md` の置き場 (`/` 区切り)。
pub const PACK_SKILLS_DIR: &str = ".agents/skills";
/// 一覧の上限 (token)。超えると、大きい skill から場所と説明が落ちて、選ばれなくなる。
pub const LIST_LIMIT: usize = 20_000;
/// この大きさ (上限の 8 割) から知らせる。
pub const LIST_WARN: usize = 16_000;

/// agy に配る skill の `SKILL.md`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Topic {
    /// skill の `SKILL.md` の中身
    pub skill_md: String,
    /// 一覧に戻すための `SKILL.md` (skill の置き場からの相対パス・中身)
    pub listed: Vec<(String, String)>,
}

/// agy 向けに render した `SKILL.md` の字 `rendered` を、配る形にする。`skills_dir` は skill の置き場、`entries` はこのホストの agy に入口を
/// 配る pack の名前。話題ごとの skill でないもの・書いた pack のどれにも入口が無いもの (辿る口が無くなる) は、そのまま一覧に出す。元から
/// `disable-model-invocation: true` の skill (ユーザーが打つだけのもの) は、一覧に戻すものも作らない。
pub fn topic(name: &str, rendered: &str, skills_dir: &Path, entries: &BTreeSet<String>) -> Topic {
    let found: Vec<String> = packs(rendered)
        .into_iter()
        .filter(|p| entries.contains(p))
        .map(|p| format!("{ENTRY_PREFIX}{p}"))
        .collect();
    if name.starts_with(ENTRY_PREFIX) || found.is_empty() || disables_model_invocation(rendered) {
        return Topic {
            skill_md: rendered.to_string(),
            listed: Vec::new(),
        };
    }
    let mut lines: Vec<&str> = rendered.split('\n').collect();
    let mark = format!(
        "disable-model-invocation: true # 一覧に出さないための印。{} の目録で選んだら、読んで使う",
        found.join("・")
    );
    let end = block(&lines).map_or(0, |(_, end)| end);
    lines.insert(end, &mark);
    let stub = format!(
        "---\nname: {name}\ndescription: >-\n  {}\n---\n\n本文はここに無い。`{}` を読んで従う。\n",
        frontmatter::description(rendered),
        skills_dir.join(name).join("SKILL.md").display()
    );
    Topic {
        skill_md: lines.join("\n"),
        listed: found
            .iter()
            .map(|entry| {
                (
                    format!("{entry}/{PACK_SKILLS_DIR}/{name}/SKILL.md"),
                    stub.clone(),
                )
            })
            .collect(),
    }
}

/// skill の置き場 `skills_dir` の入口の dir の中から、skill `name` の、一覧に戻すための `SKILL.md` を消す。
pub fn remove_listed(skills_dir: &Path, name: &str) -> Result<(), String> {
    let Ok(entries) = std::fs::read_dir(skills_dir) else {
        return Ok(());
    };
    for entry in entries.filter_map(|e| e.ok()) {
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with(ENTRY_PREFIX)
        {
            continue;
        }
        let dir = entry.path().join(PACK_SKILLS_DIR).join(name);
        if dir.is_dir() {
            std::fs::remove_dir_all(&dir)
                .map_err(|e| format!("{} を消せません ({e})", dir.display()))?;
        }
    }
    Ok(())
}

/// 一覧の大きさ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListSize {
    /// 一覧に出る skill ごとの token (大きい順)
    pub skills: Vec<(String, usize)>,
}

impl ListSize {
    pub fn tokens(&self) -> usize {
        self.skills.iter().map(|(_, n)| n).sum()
    }

    /// 大きさの 1 行。
    pub fn summary(&self) -> String {
        format!(
            "agy の skill の一覧: {} 本・{} token (上限 {LIST_LIMIT} の {}%)",
            self.skills.len(),
            self.tokens(),
            self.tokens() * 100 / LIST_LIMIT
        )
    }

    /// 上限に近ければ ([`LIST_WARN`])、知らせる文。
    pub fn warning(&self) -> Option<String> {
        if self.tokens() < LIST_WARN {
            return None;
        }
        let largest: Vec<String> = self
            .skills
            .iter()
            .take(5)
            .map(|(name, n)| format!("{name} {n}"))
            .collect();
        Some(format!(
            "agy の skill の一覧が {} token で、上限 {LIST_LIMIT} に近い。超えると、大きい skill から説明が落ちて選ばれなくなる → 話題ごとの skill は metadata の pjp-pack で pack に入れ、説明を短くする (大きい順: {})",
            self.tokens(),
            largest.join("・")
        ))
    }
}

/// skill の置き場 `dir` の直下の skill の、agy の一覧での大きさ (`disable-model-invocation: true` の skill は一覧に出ない)。1 本ごとに、
/// 名前・`SKILL.md` のパス・説明のバイト数の和を 3 で割って切り上げる (agy 1.6.3 が上限と比べるときの数え方。会話の控えに残る一覧で
/// 確かめた)。同梱の skill (1.6.3 で 6 本・約 900 token)・ワークスペースの skill・MCP の tool・subagent も同じ上限を分け合うが、ここでは
/// 数えない ([`LIST_WARN`] までの余りに入る)。
pub fn list_size(dir: &Path) -> Result<ListSize, String> {
    let unreadable = |e: std::io::Error| format!("{} を読めません ({e})", dir.display());
    let mut skills = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(unreadable)? {
        let entry = entry.map_err(unreadable)?;
        let md = entry.path().join("SKILL.md");
        if !md.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&md)
            .map_err(|e| format!("{} を読めません ({e})", md.display()))?;
        if disables_model_invocation(&text) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let bytes =
            name.len() + md.display().to_string().len() + frontmatter::description(&text).len();
        skills.push((name, bytes.div_ceil(3)));
    }
    skills.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(ListSize { skills })
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - 話題ごとの skill は、frontmatter の最後に印を足して一覧から外し、入口のある pack すべての中に、説明だけの SKILL.md を作る
    //! - 入口がどれも無い・pack を書かない・入口そのもの・元から `disable-model-invocation: true` の skill は、字を変えず、何も足さない
    //! - 大きさは、直下の一覧に出る skill だけを (名前 + パス + 説明) のバイト数 ÷ 3 の切り上げで足す。上限の 8 割から知らせる

    use super::*;
    use crate::testutil::TempDir;
    use crate::yaml::check_frontmatter;

    fn doc(front: &str) -> String {
        format!("---\nname: pjp-x\ndescription: \"図を描く: #1\"\n{front}---\n\n# 本文\n---\n")
    }

    #[test]
    fn hides_topic_skills_and_leaves_a_listed_copy_in_each_entry() {
        let entries: BTreeSet<String> = ["notion", "docs"].map(str::to_string).into();
        let md = doc("metadata:\n  pjp-pack: notion lang docs\n");
        let dir = Path::new("/h/skills");
        let t = topic("pjp-x", &md, dir, &entries);
        assert!(disables_model_invocation(&t.skill_md), "{}", t.skill_md);
        check_frontmatter(&t.skill_md).unwrap();
        let mark = "disable-model-invocation: true # 一覧に出さないための印。pjp-pack-notion・pjp-pack-docs の目録で選んだら、読んで使う\n";
        assert_eq!(t.skill_md.replace(mark, ""), md);
        let rels: Vec<&str> = t.listed.iter().map(|(rel, _)| rel.as_str()).collect();
        assert_eq!(
            rels,
            [
                "pjp-pack-notion/.agents/skills/pjp-x/SKILL.md",
                "pjp-pack-docs/.agents/skills/pjp-x/SKILL.md"
            ]
        );
        let stub = &t.listed[0].1;
        check_frontmatter(stub).unwrap();
        assert_eq!(frontmatter::description(stub), "図を描く: #1");
        let body = dir.join("pjp-x").join("SKILL.md");
        assert!(stub.contains(&format!("`{}`", body.display())), "{stub}");
    }

    #[test]
    fn keeps_the_other_skills_as_they_are() {
        let entries: BTreeSet<String> = ["notion".to_string()].into();
        for (name, front) in [
            ("pjp-x", "metadata:\n  pjp-pack: lang\n"),
            ("pjp-x", ""),
            ("pjp-pack-notion", "metadata:\n  pjp-pack: notion\n"),
            (
                "pjp-x",
                "disable-model-invocation: true\nmetadata:\n  pjp-pack: notion\n",
            ),
        ] {
            let md = doc(front);
            let t = topic(name, &md, Path::new("/h/skills"), &entries);
            assert_eq!((t.skill_md, t.listed), (md, Vec::new()), "{front:?}");
        }
    }

    #[test]
    fn measures_the_list_as_agy_counts_it() {
        let t = TempDir::new("agy-list");
        let skill = |rel: &str, description: &str, front: &str| {
            t.write(
                rel,
                format!("---\nname: x\ndescription: >-\n  {description}\n{front}---\nbody\n"),
            )
        };
        let small = skill("s/pjp-a/SKILL.md", "あいう", "");
        skill("s/pjp-pack-x/SKILL.md", &"字".repeat(100), "");
        skill(
            "s/pjp-in/SKILL.md",
            "数えない",
            "disable-model-invocation: true # 印\n",
        );
        skill(
            "s/pjp-pack-x/.agents/skills/pjp-in/SKILL.md",
            "数えない",
            "",
        );
        t.write("s/README.md", "x\n");
        let dir = t.path().join("s");
        let size = list_size(&dir).unwrap();
        let names: Vec<&str> = size.skills.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["pjp-pack-x", "pjp-a"]);
        assert_eq!(
            size.skills[1].1,
            ("pjp-a".len() + small.display().to_string().len() + 9).div_ceil(3)
        );
        assert!(size.summary().contains("2 本"), "{}", size.summary());
        assert_eq!(size.warning(), None);

        skill("s/pjp-big/SKILL.md", &"字".repeat(LIST_WARN), "");
        let warning = list_size(&dir).unwrap().warning().unwrap();
        assert!(warning.contains("大きい順: pjp-big 16"), "{warning}");
        assert!(list_size(&t.path().join("none")).is_err());
    }
}
