//! Tests for `scripts/check-image.sh`, which the release workflow runs on the
//! merged firmware image to make sure flashing it at 0x0 leaves NVS intact.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PARTITIONS: &str = "\
# Name,    Type, SubType, Offset,  Size
phy_init,  data, phy,     0x9000,  0x1000
factory,   app,  factory, 0x10000, 0x10000
nvs,       data, nvs,     0x20000, 0x6000
";
const NVS_OFFSET: usize = 0x20000;

/// Temporary directory, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "weather-stick-check-image-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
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

fn check(image: &Path, partitions: &Path) -> Output {
    Command::new("bash")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/check-image.sh"))
        .arg(image)
        .arg(partitions)
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn image_ending_before_nvs_passes() {
    let dir = TempDir::new("pass");
    let partitions = dir.write("partitions.csv", PARTITIONS);
    let image = dir.write("image.bin", vec![0xFF; NVS_OFFSET - 1]);
    let output = check(&image, &partitions);
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn image_reaching_nvs_fails() {
    let dir = TempDir::new("reach");
    let partitions = dir.write("partitions.csv", PARTITIONS);
    for size in [NVS_OFFSET, NVS_OFFSET + 1] {
        let image = dir.write("image.bin", vec![0xFF; size]);
        let output = check(&image, &partitions);
        assert!(!output.status.success(), "{size} bytes were accepted");
        assert!(stderr(&output).contains("NVS"), "{}", stderr(&output));
    }
}

#[test]
fn partition_table_without_nvs_fails() {
    let dir = TempDir::new("nonvs");
    let partitions = dir.write(
        "partitions.csv",
        "factory, app, factory, 0x10000, 0x10000\n",
    );
    let image = dir.write("image.bin", [0xFF; 16]);
    let output = check(&image, &partitions);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("no nvs partition"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn missing_image_fails() {
    let dir = TempDir::new("missing");
    let partitions = dir.write("partitions.csv", PARTITIONS);
    let output = check(&dir.0.join("absent.bin"), &partitions);
    assert!(!output.status.success());
}

#[test]
fn repository_partition_table_is_accepted() {
    let dir = TempDir::new("repo");
    let partitions = Path::new(env!("CARGO_MANIFEST_DIR")).join("partitions.csv");
    let image = dir.write("image.bin", [0xFF; 16]);
    let output = check(&image, &partitions);
    assert!(output.status.success(), "{}", stderr(&output));
}
