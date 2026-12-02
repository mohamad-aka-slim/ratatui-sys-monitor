use std::process::Command;

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_ratatui-sys-monitor")
}

#[test]
fn help_prints_usage_and_exits_successfully() {
    let output = Command::new(binary())
        .arg("--help")
        .output()
        .expect("binary should run");
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("stdout should be UTF-8");
    assert!(stdout.contains("USAGE"));
    assert!(stdout.contains("--tick-ms"));
    assert!(stdout.contains("--theme"));
}

#[test]
fn version_prints_package_version() {
    let output = Command::new(binary())
        .arg("--version")
        .output()
        .expect("binary should run");
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("stdout should be UTF-8");
    assert!(stdout.contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn invalid_arguments_fail_with_a_helpful_message() {
    let output = Command::new(binary())
        .arg("--nope")
        .output()
        .expect("binary should run");
    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).expect("stderr should be UTF-8");
    assert!(stderr.contains("unrecognized argument"));
    assert!(stderr.contains("--help"));
}
