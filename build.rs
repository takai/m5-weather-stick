use std::path::Path;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rustc-check-cfg=cfg(weather_stick_seed)");
    // Only the device build links against ESP-IDF and embeds the seed; host
    // builds skip both.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("espidf") {
        embed_seed_config();
        embuild::espidf::sysenv::output();
    }
}

/// Enables `cfg(weather_stick_seed)` and exposes the path of the optional,
/// gitignored `config.toml` (ADR 0001) so the firmware can embed it. Builds
/// without the file are unaffected.
///
/// While the file is absent, Cargo reruns this script (and recompiles the
/// crate) on every build so that creating it is noticed.
fn embed_seed_config() {
    println!("cargo::rerun-if-changed=config.toml");

    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("set by Cargo");
    let path = Path::new(&manifest_dir).join("config.toml");
    if path.is_file() {
        println!("cargo::rustc-cfg=weather_stick_seed");
        println!(
            "cargo::rustc-env=WEATHER_STICK_SEED_PATH={}",
            path.display()
        );
        println!(
            "cargo::warning=config.toml is embedded in the firmware with its Wi-Fi credentials; \
             do not distribute this build"
        );
    }
}
