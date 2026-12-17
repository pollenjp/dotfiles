//! 配り先のエージェント (`claude`・`agy`・`codex`)。

use std::fmt;

/// ビルド・配布先のエージェント。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Agent {
    Claude,
    Agy,
    Codex,
}

impl Agent {
    /// 全 3 エージェント (既定の並び。`metadata.pjp-targets` を省いた skill の対象もこれ)。
    pub const ALL: [Agent; 3] = [Agent::Claude, Agent::Agy, Agent::Codex];

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "claude" => Some(Agent::Claude),
            "agy" => Some(Agent::Agy),
            "codex" => Some(Agent::Codex),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Agy => "agy",
            Agent::Codex => "codex",
        }
    }
}

impl fmt::Display for Agent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
