use std::process::Command;

fn imgup() -> Command {
    Command::new(env!("CARGO_BIN_EXE_imgup"))
}

#[test]
fn test_help() {
    let output = imgup().arg("--help").output().expect("failed to run");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Upload images via APIs"), "{stdout}");
    assert!(stdout.contains("--hosting"), "{stdout}");
    assert!(stdout.contains("--format"), "{stdout}");
    assert!(stdout.contains("--thumbnail"), "{stdout}");
}

#[test]
fn test_version() {
    let output = imgup().arg("--version").output().expect("failed to run");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("imgup"), "{stdout}");
}

#[test]
fn test_no_args_fails() {
    let output = imgup().output().expect("failed to run");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("required"), "{stderr}");
}

#[test]
fn test_nonexistent_file_fails() {
    let output = imgup()
        .arg("/tmp/nonexistent_image_12345.png")
        .output()
        .expect("failed to run");
    assert!(!output.status.success());
}

#[test]
fn test_missing_env_file_fails() {
    let output = imgup()
        .args(["--env-file", "/tmp/nonexistent_env_12345", "dummy.png"])
        .output()
        .expect("failed to run");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("load env file"), "{stderr}");
    assert_eq!(stderr.matches("os error").count(), 1, "{stderr}");
}

#[test]
fn test_empty_key_treated_as_unset() {
    let output = imgup()
        .args(["--hosting", "vgy", "tests/fixtures/image.png"])
        .env("VGY_KEY", "")
        .output()
        .expect("failed to run");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("please set VGY_KEY"), "{stderr}");
}

#[test]
fn test_invalid_hosting_rejected() {
    let output = imgup()
        .args(["--hosting", "invalid", "dummy.png"])
        .output()
        .expect("failed to run");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("invalid"), "{stderr}");
}

#[test]
fn test_invalid_format_rejected() {
    let output = imgup()
        .args(["--format", "invalid", "dummy.png"])
        .output()
        .expect("failed to run");
    assert!(!output.status.success());
}
