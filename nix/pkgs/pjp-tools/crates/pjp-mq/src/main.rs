//! bin `pjp-mq` (入口から `pjp mq …` で打つ)。中身は lib の `cli`。

use std::process::ExitCode;

use pjp_hc_child::hc::SystemRunner;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    ExitCode::from(pjp_mq::cli::main(
        &SystemRunner,
        &args,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    ))
}
