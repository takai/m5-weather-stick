//! Placeholder host test proving the platform-independent library builds and
//! runs off-device.

#[test]
fn library_is_usable_on_host() {
    assert_eq!(weather_stick::app::NAME, "Weather Stick");
}

#[test]
fn boot_message_includes_package_version() {
    assert_eq!(weather_stick::app::VERSION, env!("CARGO_PKG_VERSION"));
    assert_eq!(
        weather_stick::app::boot_message(),
        format!("Weather Stick {} started", env!("CARGO_PKG_VERSION"))
    );
}
