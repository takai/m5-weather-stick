//! Tests for `scripts/release-preflight.sh`, which the release workflow runs
//! before building a tagged release.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CARGO_TOML: &str = r#"[package]
name = "weather-stick"
version = "1.2.3"

[dependencies]
toml = { version = "1" }
"#;

/// Temporary project directory, removed on drop.
struct Project(PathBuf);

impl Project {
    fn new(name: &str, cargo_toml: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "weather-stick-preflight-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Cargo.toml"), cargo_toml).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn preflight(tag: &str, project: &Project) -> Output {
    Command::new("bash")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/release-preflight.sh"))
        .arg(tag)
        .arg(project.path())
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn matching_tag_prints_version() {
    let project = Project::new("match", CARGO_TOML);
    let output = preflight("v1.2.3", &project);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "1.2.3\n");
}

#[test]
fn mismatched_tag_fails() {
    let project = Project::new("mismatch", CARGO_TOML);
    for tag in ["v1.2.4", "1.2.3", "v1.2.3-rc1"] {
        let output = preflight(tag, &project);
        assert!(!output.status.success(), "tag {tag} was accepted");
        assert!(
            stderr(&output).contains("does not match"),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn ignores_versions_outside_package_section() {
    let cargo_toml =
        "[workspace]\nversion = \"9.9.9\"\n\n[package]\nname = \"x\"\nversion = \"1.2.3\"\n";
    let project = Project::new("sections", cargo_toml);
    let output = preflight("v1.2.3", &project);
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn missing_package_version_fails() {
    let project = Project::new("noversion", "[package]\nname = \"x\"\n");
    let output = preflight("v1.2.3", &project);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("no [package] version"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn config_toml_fails() {
    let project = Project::new("config", CARGO_TOML);
    fs::write(project.path().join("config.toml"), "").unwrap();
    let output = preflight("v1.2.3", &project);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("config.toml exists"),
        "{}",
        stderr(&output)
    );
}
