//! `<!-- @host: … -->` を決めるホストの値と、`<!-- @private -->` を決める公開範囲。

use crate::json;

/// `<!-- @host: … -->` を決めるホストの値。Linux は home-manager が `~/.local/state/dotfiles/` に書く状態のファイル
/// ([`Host::from_state`])、Windows はホストの値から作る。`Default` は全部 off (値を知らないときの既定は [`Host::FALLBACK`])。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Host {
    /// 1Password を使うホストか (`onePassword`)
    pub one_password: bool,
    /// private な skill (agent-skills-private) を配るホストか (`privateSkills`)
    pub private_skills: bool,
    /// Notion の Dev Tracker を使うホストか (`devTracker`)
    pub dev_tracker: bool,
    /// 解説動画の短尺を、答えを待たずに作り始めるホストか (`videoAutoStart`)
    pub video_auto_start: bool,
}

impl Host {
    /// `@host:` に書ける条件の名前 (並びは `--host` の字・`host-features` の出力の並び)。
    pub const FEATURES: [&'static str; 4] = [
        "onePassword",
        "privateSkills",
        "devTracker",
        "videoAutoStart",
    ];

    /// 値が読めない・書いていないときの既定。onePassword は on (厳しい側の文を出す)、ほかは off (無い道具の手順や、頼んでいない
    /// 動きを出さない)。
    pub const FALLBACK: Host = Host {
        one_password: true,
        private_skills: false,
        dev_tracker: false,
        video_auto_start: false,
    };

    /// 条件の名前の値。知らない名前なら None。
    pub fn get(self, name: &str) -> Option<bool> {
        match name {
            "onePassword" => Some(self.one_password),
            "privateSkills" => Some(self.private_skills),
            "devTracker" => Some(self.dev_tracker),
            "videoAutoStart" => Some(self.video_auto_start),
            _ => None,
        }
    }

    fn set(&mut self, name: &str, value: bool) -> bool {
        match name {
            "onePassword" => self.one_password = value,
            "privateSkills" => self.private_skills = value,
            "devTracker" => self.dev_tracker = value,
            "videoAutoStart" => self.video_auto_start = value,
            _ => return false,
        }
        true
    }

    /// `--host` の字 (on の条件の名前を空白か `,` で並べたもの。全部 off なら空) を読む。知らない名前は誤り。
    pub fn parse_list(raw: &str) -> Result<Host, String> {
        let mut host = Host::default();
        for tok in raw.split([',', ' ', '\t']).filter(|t| !t.is_empty()) {
            if !host.set(tok, true) {
                return Err(format!(
                    "--host に未知の条件があります: {tok} ({})",
                    Host::FEATURES.join("・")
                ));
            }
        }
        Ok(host)
    }

    /// `--host` に渡す字 (on の条件の名前を空白 1 つで並べる。全部 off なら空)。
    pub fn to_list(self) -> String {
        Host::FEATURES
            .iter()
            .copied()
            .filter(|n| self.get(n) == Some(true))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// 条件の on・off の組み合わせ全部 (check が全部で展開する。全部 off から始めて、`FEATURES` の並びの 2 進の順)。
    pub fn combinations() -> Vec<Host> {
        (0..(1u32 << Host::FEATURES.len()))
            .map(|bits| {
                let mut h = Host::default();
                for (i, name) in Host::FEATURES.iter().enumerate() {
                    h.set(name, bits & (1 << i) != 0);
                }
                h
            })
            .collect()
    }

    /// 名前ごとの値を `lookup` で引いて作る。引けない (None) 名前は [`Host::FALLBACK`] の値。
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<bool>) -> Host {
        let mut host = Host::FALLBACK;
        for name in Host::FEATURES {
            if let Some(v) = lookup(name) {
                host.set(name, v);
            }
        }
        host
    }

    /// home-manager が書く状態のファイルの字から作る: `group.json` (`{"tools":{"onePassword":true,…},…}`) と、`videoAutoStart` の
    /// `video-offer.json` (`{"autoStart":true}`。解説動画の hook も読む)。読めない文書 (無いファイルは空の字で渡す)・無い名前・真偽値で
    /// ない値は [`Host::FALLBACK`] の値。
    pub fn from_state(group: &str, video_offer: &str) -> Host {
        let group = json::parse(group).ok();
        let tools = group.as_ref().and_then(|d| d.get("tools"));
        let video = json::parse(video_offer).ok();
        Host::from_lookup(|name| {
            match name {
                "videoAutoStart" => video.as_ref().and_then(|d| d.get("autoStart")),
                _ => tools.and_then(|t| t.get(name)),
            }
            .and_then(json::Value::as_bool)
        })
    }
}

/// `<!-- @private -->` を決める公開範囲。private な正本から配るときは `Private`、public な写し (agent-skills・dotfiles の skill と
/// 共通指示・export-public の出力) は `Public`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Visibility {
    Private,
    Public,
}

impl Visibility {
    pub const ALL: [Visibility; 2] = [Visibility::Private, Visibility::Public];

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "private" => Some(Visibility::Private),
            "public" => Some(Visibility::Public),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Visibility::Private => "private",
            Visibility::Public => "public",
        }
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - `--host` の字を空白・`,` で読み、知らない名前は誤り。空の字は全部 off。`to_list` は `FEATURES` の並びで戻す
    //! - 組み合わせは 16 通りで重ならない
    //! - `group.json` と `video-offer.json` から条件を読み、無い名前・読めない文書は既定 (onePassword だけ on) に倒す

    use super::*;

    #[test]
    fn parses_and_prints_host_lists() {
        assert_eq!(Host::parse_list("").unwrap(), Host::default());
        let h = Host::parse_list("devTracker, onePassword").unwrap();
        assert_eq!(
            h,
            Host {
                one_password: true,
                private_skills: false,
                dev_tracker: true,
                video_auto_start: false,
            }
        );
        assert_eq!(h.to_list(), "onePassword devTracker");
        assert!(Host::parse_list("onePassword foo").is_err());
        assert!(Host::parse_list("!onePassword").is_err());
    }

    #[test]
    fn enumerates_all_combinations() {
        let all = Host::combinations();
        assert_eq!(all.len(), 16);
        let mut uniq = all.clone();
        uniq.sort_by_key(|h| h.to_list());
        uniq.dedup();
        assert_eq!(uniq.len(), 16);
        assert_eq!(all[0], Host::default());
    }

    #[test]
    fn reads_state_files_with_fallback() {
        let group = r#"{"group":"all","tools":{"onePassword":false,"privateSkills":true,"devTracker":true},"version":2}"#;
        let on = "{\"autoStart\":true}\n";
        assert_eq!(
            Host::from_state(group, on).to_list(),
            "privateSkills devTracker videoAutoStart"
        );
        // video-offer.json が無い・壊れている・真偽値でない・false なら off
        for video in [
            "",
            "{broken",
            r#"{"autoStart":"true"}"#,
            "{\"autoStart\":false}\n",
        ] {
            assert_eq!(
                Host::from_state(group, video).to_list(),
                "privateSkills devTracker",
                "{video}"
            );
        }
        // 無い名前は既定。group.json が読めなくても video-offer.json は読む
        assert_eq!(
            Host::from_state(r#"{"tools":{"claude":true}}"#, ""),
            Host::FALLBACK
        );
        assert_eq!(
            Host::from_state("{broken", on).to_list(),
            "onePassword videoAutoStart"
        );
        assert_eq!(Host::FALLBACK.to_list(), "onePassword");
    }
}
