//! ハブの種類 (`pjp hub init --flavor`)。種類ごとに、ハブの skill (`git config pjp.hub.skill` の値)・既定の場所 (ホームの下の名前)・
//! 雛形 ([`crate::templates`]) が決まる。
//!
//! - `hc`: herdr-app と hc (と T3 Code) の集約ハブ `~/h`。skill は `pjp-hc-hub`
//! - `orca`: Orca の集約ハブ `~/o`。skill は `pjp-orca-hub` (土台の pjp-hc-hub を読み替えて使う)
//!
//! skill の値は作り済みのハブの `pjp.hub.skill` に残るので、変えるなら作り済みのハブの設定も移す。Orca のハブの `--flavor` の値と既定の
//! 場所は外から字で渡されるので、変えるなら印 (塊 `orca-flavor`) の相手も直す。

// dotfiles-ref.LINT.IfChange(orca-flavor)
/// Orca のハブの `--flavor` の値。
const ORCA_NAME: &str = "orca";
/// Orca のハブの既定の場所 (ホームの下の名前)。
const ORCA_DIR: &str = "o";
// dotfiles-ref.LINT.ThenChange(win/runner/src/steps/orca_hub.rs:orca-flavor)

/// ハブの種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Flavor {
    /// herdr-app と hc のハブ (`~/h`・`pjp-hc-hub`)。
    #[default]
    Hc,
    /// Orca のハブ (`~/o`・`pjp-orca-hub`)。
    Orca,
}

impl Flavor {
    /// 全部の種類 (`--flavor` の値を並べる順)。
    pub const ALL: [Flavor; 2] = [Flavor::Hc, Flavor::Orca];

    /// `--flavor` の値。
    pub fn name(self) -> &'static str {
        match self {
            Flavor::Hc => "hc",
            Flavor::Orca => ORCA_NAME,
        }
    }

    /// `--flavor` の値から。
    pub fn from_name(name: &str) -> Option<Flavor> {
        Flavor::ALL.into_iter().find(|f| f.name() == name)
    }

    /// ハブの skill (`git config pjp.hub.skill` の値)。
    pub fn skill(self) -> &'static str {
        match self {
            Flavor::Hc => "pjp-hc-hub",
            Flavor::Orca => "pjp-orca-hub",
        }
    }

    /// `pjp.hub.skill` の値から (知らない skill は None)。
    pub fn from_skill(skill: &str) -> Option<Flavor> {
        Flavor::ALL.into_iter().find(|f| f.skill() == skill)
    }

    /// 既定の場所 (ホームの下の名前。`~/h`・`~/o`)。
    pub fn dir_name(self) -> &'static str {
        match self {
            Flavor::Hc => "h",
            Flavor::Orca => ORCA_DIR,
        }
    }

    /// 既定の場所を `~` で書いたもの (文に出す)。
    pub fn tilde_dir(self) -> String {
        format!("~/{}", self.dir_name())
    }

    /// 人に見せる呼び名。
    pub fn label(self) -> &'static str {
        match self {
            Flavor::Hc => "herdr-app と hc のハブ",
            Flavor::Orca => "Orca のハブ",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_skills_and_dirs_round_trip() {
        for f in Flavor::ALL {
            assert_eq!(Flavor::from_name(f.name()), Some(f));
            assert_eq!(Flavor::from_skill(f.skill()), Some(f));
        }
        assert_eq!(Flavor::default(), Flavor::Hc);
        assert_eq!(
            (
                Flavor::Orca.name(),
                Flavor::Orca.skill(),
                Flavor::Orca.tilde_dir()
            ),
            ("orca", "pjp-orca-hub", "~/o".to_owned())
        );
        assert_eq!(
            (
                Flavor::Hc.name(),
                Flavor::Hc.skill(),
                Flavor::Hc.tilde_dir()
            ),
            ("hc", "pjp-hc-hub", "~/h".to_owned())
        );
        assert_eq!(Flavor::from_name("t3"), None);
        assert_eq!(Flavor::from_skill("pjp-t3-hub"), None);
    }
}
