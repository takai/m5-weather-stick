//! Checks `partitions.csv`, the flash layout used by `mise run flash` and the
//! release image. NVS must sit after the app so the merged release image
//! (which ends at the end of the app) never overwrites stored settings.

use std::path::Path;

const FLASH_SIZE: u32 = 8 * 1024 * 1024;
/// The partition table itself occupies 0x8000..0x9000.
const FIRST_PARTITION_OFFSET: u32 = 0x9000;

#[derive(Debug)]
struct Partition {
    name: String,
    kind: String,
    subtype: String,
    offset: u32,
    size: u32,
}

impl Partition {
    fn end(&self) -> u32 {
        self.offset + self.size
    }
}

fn parse_number(value: &str) -> u32 {
    let value = value.trim();
    match value.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).unwrap(),
        None => value.parse().unwrap(),
    }
}

fn partitions() -> Vec<Partition> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("partitions.csv");
    let csv = std::fs::read_to_string(path).unwrap();
    csv.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split(',').map(str::trim).collect();
            assert!(fields.len() >= 5, "incomplete row: {line}");
            assert!(
                !fields[3].is_empty() && !fields[4].is_empty(),
                "offset and size must be explicit: {line}"
            );
            Partition {
                name: fields[0].to_owned(),
                kind: fields[1].to_owned(),
                subtype: fields[2].to_owned(),
                offset: parse_number(fields[3]),
                size: parse_number(fields[4]),
            }
        })
        .collect()
}

fn find<'a>(partitions: &'a [Partition], kind: &str, subtype: &str) -> &'a Partition {
    partitions
        .iter()
        .find(|p| p.kind == kind && p.subtype == subtype)
        .unwrap_or_else(|| panic!("no {kind}/{subtype} partition"))
}

#[test]
fn nvs_starts_after_the_end_of_the_app() {
    let partitions = partitions();
    let factory = find(&partitions, "app", "factory");
    let nvs = find(&partitions, "data", "nvs");
    assert_eq!(nvs.name, "nvs", "firmware opens the default NVS partition");
    assert!(
        nvs.offset >= factory.end(),
        "nvs at {:#x} starts before the end of factory at {:#x}",
        nvs.offset,
        factory.end()
    );
}

#[test]
fn nvs_is_the_last_partition() {
    let partitions = partitions();
    let nvs = find(&partitions, "data", "nvs");
    for p in partitions.iter().filter(|p| p.name != nvs.name) {
        assert!(p.end() <= nvs.offset, "{} lies after nvs", p.name);
    }
}

#[test]
fn partitions_do_not_overlap() {
    let mut partitions = partitions();
    partitions.sort_by_key(|p| p.offset);
    assert!(partitions[0].offset >= FIRST_PARTITION_OFFSET);
    for pair in partitions.windows(2) {
        assert!(
            pair[0].end() <= pair[1].offset,
            "{} overlaps {}",
            pair[0].name,
            pair[1].name
        );
    }
}

#[test]
fn partitions_fit_in_8mb_flash() {
    for p in partitions() {
        assert!(p.size > 0, "{} is empty", p.name);
        assert!(p.end() <= FLASH_SIZE, "{} ends past 8 MB", p.name);
    }
}

#[test]
fn partitions_are_aligned() {
    for p in partitions() {
        let alignment = if p.kind == "app" { 0x10000 } else { 0x1000 };
        assert_eq!(p.offset % alignment, 0, "{} offset is misaligned", p.name);
        assert_eq!(p.size % 0x1000, 0, "{} size is misaligned", p.name);
    }
}

#[test]
fn sizes_leave_room_for_the_app_and_settings() {
    let partitions = partitions();
    // The app is about 1.5 MB today.
    assert!(find(&partitions, "app", "factory").size >= 0x400000);
    // At least as large as espflash's default table (0x6000).
    assert!(find(&partitions, "data", "nvs").size >= 0x6000);
}
