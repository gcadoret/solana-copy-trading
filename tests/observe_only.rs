use std::process::Command;

#[test]
fn binary_refuses_to_start_outside_observation_mode() {
    let output = Command::new(env!("CARGO_BIN_EXE_copy-trade"))
        .env("OBSERVE_ONLY", "false")
        .env("RUST_LOG", "off")
        .output()
        .expect("failed to start application binary");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("only supports OBSERVE_ONLY=true"),
        "{stderr}"
    );
}
