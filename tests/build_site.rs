//! Tests for `scripts/build-site.sh`, which the release workflow runs to build
//! the web installer published on GitHub Pages.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

/// Temporary directory, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "weather-stick-build-site-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, name: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn build_site(version: &str, image: &Path, output: &Path) -> Output {
    Command::new("bash")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/build-site.sh"))
        .arg(version)
        .arg(image)
        .arg(output)
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn builds_installer_site() {
    let dir = TempDir::new("ok");
    let image = dir.write("weather-stick-1.2.3.bin", [0xE9, 0x01, 0x02, 0x03]);
    let site = dir.path().join("site");

    let output = build_site("1.2.3", &image, &site);
    assert!(output.status.success(), "{}", stderr(&output));

    assert_eq!(
        fs::read(site.join("weather-stick.bin")).unwrap(),
        [0xE9, 0x01, 0x02, 0x03]
    );
    assert!(site.join("screen-daily.png").is_file());

    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(site.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["name"], "Weather Stick");
    assert_eq!(manifest["version"], "1.2.3");
    // ESP Web Tools erases the whole flash, NVS included, on devices without
    // Improv Serial unless this is true; then the user gets an "Erase device"
    // checkbox that is unchecked by default, and settings are kept.
    assert_eq!(manifest["new_install_prompt_erase"], true);
    let builds = manifest["builds"].as_array().unwrap();
    assert_eq!(builds.len(), 1);
    assert_eq!(builds[0]["chipFamily"], "ESP32-S3");
    assert_eq!(
        builds[0]["parts"],
        serde_json::json!([{ "path": "weather-stick.bin", "offset": 0 }])
    );

    let html = fs::read_to_string(site.join("index.html")).unwrap();
    assert!(!html.contains("{{"), "unreplaced placeholder in index.html");
    assert!(html.contains("Version 1.2.3"), "version missing");
    assert!(html.contains("https://github.com/takai/m5-weather-stick/releases/tag/v1.2.3"));
    assert!(html.contains(r#"manifest="manifest.json""#));
    assert!(html.contains(r#"src="screen-daily.png""#));
    assert!(html.contains("Erase device"), "erase warning missing");
}

#[test]
fn rejects_invalid_versions() {
    let dir = TempDir::new("bad-version");
    let image = dir.write("image.bin", [0xE9]);
    for version in ["", "v1.2.3", "1.2", "1.2.3/x", "1.2.3\"", "1.2.3|x"] {
        let site = dir.path().join("site");
        let output = build_site(version, &image, &site);
        assert!(!output.status.success(), "version {version:?} was accepted");
        assert!(
            stderr(&output).contains("invalid version"),
            "{}",
            stderr(&output)
        );
        assert!(!site.exists(), "site written for version {version:?}");
    }
}

#[test]
fn accepts_prerelease_versions() {
    let dir = TempDir::new("prerelease");
    let image = dir.write("image.bin", [0xE9]);
    let site = dir.path().join("site");
    let output = build_site("0.2.0-rc.1", &image, &site);
    assert!(output.status.success(), "{}", stderr(&output));
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(site.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["version"], "0.2.0-rc.1");
}

#[test]
fn missing_image_fails() {
    let dir = TempDir::new("missing-image");
    let site = dir.path().join("site");
    let output = build_site("1.2.3", &dir.path().join("nope.bin"), &site);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("not found"), "{}", stderr(&output));
}

#[test]
fn existing_output_directory_fails() {
    let dir = TempDir::new("existing-output");
    let image = dir.write("image.bin", [0xE9]);
    let output = build_site("1.2.3", &image, dir.path());
    assert!(!output.status.success());
    assert!(stderr(&output).contains("exists"), "{}", stderr(&output));
}
