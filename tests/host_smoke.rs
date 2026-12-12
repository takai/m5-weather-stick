//! Placeholder host test proving the platform-independent library builds and
//! runs off-device.

#[test]
fn library_is_usable_on_host() {
    assert_eq!(weather_stick::app::NAME, "Weather Stick");
}
