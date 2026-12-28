//! `pjp agent`: 性能レベルと CLI から、起動する model と effort を引く。中身は lib の `agent`。

use std::process::ExitCode;

use pjp_hc_child::hc::SystemRunner;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let code = pjp_hc_child::agent::main(
        &SystemRunner,
        &args,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
    ExitCode::from(code)
}
