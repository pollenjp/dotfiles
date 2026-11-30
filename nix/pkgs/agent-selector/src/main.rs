//! agent-selector の入口 (流れは `agent_selector::app`)。unix では選んだコマンドに exec で置き換わり、ここへは戻らない。

fn main() {
    std::process::exit(agent_selector::app::main());
}
