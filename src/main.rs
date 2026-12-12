//! Firmware entry point for the M5StickS3.

#[cfg(target_os = "espidf")]
fn main() -> anyhow::Result<()> {
    use weather_stick::board::backlight::Brightness;
    use weather_stick::board::button::{Button, ButtonEvent};
    use weather_stick::board::Board;
    use weather_stick::display::test_pattern::draw_test_pattern;

    /// Brightness levels cycled by a short press of button A.
    const LEVELS: [u8; 4] = [100, 50, 10, 0];
    const POLL_INTERVAL_MS: u32 = 10;

    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let mut board = Board::take()?;
    println!("{} started", weather_stick::app::NAME);

    // Hardware check until the application is wired up: show the test
    // pattern, log every button event, and cycle brightness with button A.
    draw_test_pattern(&mut board.display).map_err(|e| anyhow::anyhow!("draw: {e:?}"))?;
    let mut level = 0;
    board
        .backlight
        .set(Brightness::from_percent(LEVELS[level]))?;

    loop {
        for (button, event) in board.buttons.poll() {
            println!("button {button:?}: {event:?}");
            if (button, event) == (Button::A, ButtonEvent::ShortPress) {
                level = (level + 1) % LEVELS.len();
                let brightness = Brightness::from_percent(LEVELS[level]);
                board.backlight.set(brightness)?;
                println!("brightness {}%", brightness.percent());
            }
        }
        esp_idf_hal::delay::FreeRtos::delay_ms(POLL_INTERVAL_MS);
    }
}

#[cfg(not(target_os = "espidf"))]
fn main() {
    eprintln!(
        "{} firmware only runs on ESP-IDF; use `mise run test` for host tests.",
        weather_stick::app::NAME
    );
    std::process::exit(1);
}
