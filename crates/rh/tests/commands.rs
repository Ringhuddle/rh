//! `rh` as a binary: it runs, and its help and exit codes are as documented.
//! That its commands match the server's list of operations is checked on the
//! server's side, against the version of `rh` it pins.

#[test]
fn the_binary_runs_and_lists_its_exit_codes() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rh"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(out.status.success());
    let help = String::from_utf8(out.stdout).unwrap();
    assert!(help.contains("Exit codes:"), "{help}");

    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rh"))
        .arg("no-such-command")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}
