//! skill と共通指示の条件ブロックの render。中身は pjp-render の crate (`nix/pkgs/pjp-tools/crates/pjp-render`。render の 1 つの
//! 実装) で、ここは Windows のホストの値 (`HostValues`) から pjp-render の値を作る薄い口だけを持つ。書き方 (ディレクティブ) は
//! pjp-render の crate の頭と `nix/files/claude/skills/README.md`。

pub use pjp_render::agy;
pub use pjp_render::{
    Agent, Host, RenderOptions, Visibility, compose_instructions, compose_instructions_files,
    convert_rule_to_agy, normalize_skill_dir, public_export, render_file, render_markdown,
    skill_dir_str, skill_supports_target, skill_targets,
};

use crate::host::HostValues;

/// `<!-- @host: … -->` を決めるホストの値 (ホストの値の `[tools]` の同じ名前。書いていなければグループの既定)。解説動画を答えを待たずに
/// 作り始める設定 (Linux の `dotfiles.agents.videoOffer.autoStart.enable`) は Windows のホストの値に無いので、`videoAutoStart` はいつも off。
pub fn host_of(values: &HostValues) -> Host {
    Host {
        one_password: values.tool("onePassword"),
        private_skills: values.tool("privateSkills"),
        dev_tracker: values.tool("devTracker"),
        video_auto_start: false,
    }
}

/// dotfiles の共通指示 (`nix/files/agents/`) を render する値。dotfiles は public なので公開範囲は public。
pub fn instructions_options(agent: Agent, host: Host) -> RenderOptions<'static> {
    RenderOptions {
        host: Some(host),
        visibility: Some(Visibility::Public),
        ..RenderOptions::new(agent)
    }
}

#[cfg(test)]
mod tests {
    //! ## 確かめること
    //!
    //! - ホストの値の `[tools]` の 3 つの条件が、そのまま `Host` の値になる (書いていなければグループの既定)。`videoAutoStart` は off
    //! - 共通指示は public として render する (`@private` は出ない)

    use super::*;
    use crate::host::{Groups, parse};
    use std::path::Path;

    #[test]
    fn host_values_become_render_host() {
        let none = parse("", Path::new("h.toml"), Groups::embedded().unwrap()).unwrap();
        assert_eq!(host_of(&none), Host::default());
        let all = parse(
            "group = \"all\"\n[tools]\ndevTracker = false\n",
            Path::new("h.toml"),
            Groups::embedded().unwrap(),
        )
        .unwrap();
        let h = host_of(&all);
        assert!(
            h.one_password && h.private_skills && !h.dev_tracker && !h.video_auto_start,
            "{h:?}"
        );
    }

    #[test]
    fn instructions_are_public() {
        let opts = instructions_options(Agent::Claude, Host::default());
        assert_eq!(opts.visibility, Some(Visibility::Public));
        assert_eq!(opts.host, Some(Host::default()));
    }
}
