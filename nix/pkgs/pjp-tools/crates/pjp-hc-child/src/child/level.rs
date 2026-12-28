//! `--level`: 性能レベルだけで、子の model と effort を決める (対応表は [`pjp_core::agent_level`])。

use pjp_core::agent_level::{AgentLevel, AgentLevels, Cell, Strength, origin};
use pjp_core::hub_config::HubCli;
use pjp_core::{Error, Result};

use super::Cli;
use crate::agent::parse_level;
use crate::args::Parsed;

/// `--level` のレベル (渡されていなければ None)。`--model`・`--effort` と一緒なら設定の誤り。
pub(crate) fn level_flag(p: &Parsed) -> Result<Option<AgentLevel>> {
    let Some(v) = p.value("--level")? else {
        return Ok(None);
    };
    for other in ["--model", "--effort"] {
        if p.value(other)?.is_some() {
            return Err(Error::config(format!(
                "--level と {other} は一緒に渡せません (--level は、対応表から model と effort の両方を引く)"
            )));
        }
    }
    parse_level(v, "--level").map(Some)
}

/// `--level` で引いた、対応表の 1 マス。
pub(crate) struct Picked<'a> {
    levels: &'a AgentLevels,
    level: AgentLevel,
    cli: HubCli,
}

impl<'a> Picked<'a> {
    pub(crate) fn new(levels: &'a AgentLevels, level: AgentLevel, cli: Cli) -> Self {
        Self {
            levels,
            level,
            cli: cli.into(),
        }
    }

    /// `L3 (deep)`
    pub(crate) fn label(&self) -> String {
        self.levels.label(self.level)
    }

    fn cell(&self) -> &'a Cell {
        self.levels.get(self.level, self.cli)
    }

    /// 上限を掛ける前の組。
    pub(crate) fn strength(&self) -> &'a Strength {
        &self.cell().strength
    }

    /// 値の由来 (この PC で上書きしたマスなら、書いてある所も)。
    pub(crate) fn why(&self) -> String {
        self.why_as("対応表で引いた")
    }

    fn why_as(&self, how: &str) -> String {
        match &self.cell().builtin {
            None => how.to_owned(),
            Some(_) => format!("{how}。{}", origin(self.level, self.cli)),
        }
    }

    /// 上限などで `effort` に決まったときの model と、その由来。
    pub(crate) fn model_for(&self, effort: &str) -> (String, String) {
        let fitted = self.levels.fit(self.cli, self.strength(), effort).model;
        let why = if fitted == self.strength().model {
            self.why()
        } else {
            self.why_as("対応表で引き、名前を effort に合わせた")
        };
        (fitted, why)
    }
}
