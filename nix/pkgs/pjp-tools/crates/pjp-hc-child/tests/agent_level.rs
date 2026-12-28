//! `pjp-agent level` を、本物の exe で打つ (絞り方・誤りの細部は `src/agent.rs`)。

use std::path::Path;
use std::process::Command;

fn level(home: &Path, args: &[&str]) -> (Option<i32>, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_pjp-agent"))
        .arg("level")
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .output()
        .unwrap();
    assert!(
        o.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    (o.status.code(), String::from_utf8(o.stdout).unwrap())
}

#[test]
fn the_exe_reads_the_table_and_this_machines_override() {
    let home = std::env::temp_dir().join(format!("pjp-agent-it-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let config = home.join("config").join("pjp");
    std::fs::create_dir_all(&config).unwrap();

    // hub.toml が無ければ、埋め込みの表
    let (code, out) = level(&home, &["L2", "--cli", "agy"]);
    assert_eq!(code, Some(0));
    assert!(out.contains("gemini-4-neon-high"), "{out}");

    // 上書きは、道具を作り直さずに次の 1 回から効く
    std::fs::write(
        config.join("hub.toml"),
        "[levels.L2]\nagy = { model = \"gemini-4-hydrogen-high\", effort = \"high\" }\n",
    )
    .unwrap();
    let (code, out) = level(&home, &["L2", "--cli", "agy"]);
    assert_eq!(code, Some(0));
    assert!(
        out.contains("gemini-4-hydrogen-high") && out.contains("[levels.L2].agy"),
        "{out}"
    );
    std::fs::remove_dir_all(&home).unwrap();
}
