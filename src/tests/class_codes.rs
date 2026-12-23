//! The class code table against its vendored source: every class and subclass, both directions.

use crate::{BaseClass, ClassCode};

use super::CLASS_NON_VOLATILE_MEMORY_EXPRESS;

/// The vendored class table, byte for byte: one entry a line, the class byte, the subclass byte
/// (`--` when the class publishes no subclass) and the specification's own words.
const VENDORED_CLASS_CODES: &str = include_str!("../../class_codes.tsv");

/// The vendored entries as `(class, subclass, words)`. `None` subclasses are a class with no
/// subclass, which is its own entry.
fn vendored_class_codes() -> Vec<(u8, Option<u8>, &'static str)> {
    let mut entries = Vec::new();
    for line in VENDORED_CLASS_CODES.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(
            fields.len(),
            3,
            "class_codes.tsv: {line:?} is not three fields"
        );
        let class = u8::from_str_radix(fields[0], 16)
            .unwrap_or_else(|_| panic!("class_codes.tsv: {line:?} has no class byte"));
        let subclass = match fields[1] {
            "--" => None,
            byte => Some(
                u8::from_str_radix(byte, 16)
                    .unwrap_or_else(|_| panic!("class_codes.tsv: {line:?} has no subclass byte")),
            ),
        };
        assert!(
            !fields[2].is_empty(),
            "class_codes.tsv: {line:?} has no words"
        );
        entries.push((class, subclass, fields[2]));
    }
    entries
}

/// **The table is the vendored list, entry for entry.** A class or subclass the file gained and
/// the enum lacks, or the enum gained and the file lacks, fails here and names the code.
#[test]
fn the_class_table_is_the_vendored_list() {
    let vendored = vendored_class_codes();
    let mut listed = Vec::new();
    for (class, subclass, words) in &vendored {
        let pair = (u16::from(*class) << 8) | u16::from(subclass.unwrap_or(0));
        let code = ClassCode::from_code(u32::from(pair) << 8)
            .unwrap_or_else(|| panic!("class {pair:04x}h ({words}): the table has no variant"));
        assert_eq!(
            code.code(),
            u32::from(pair) << 8,
            "class {pair:04x}h ({words}): the variant's code is {:#08x}",
            code.code()
        );
        assert_eq!(
            ClassCode::from_code(u32::from(pair) << 8),
            Some(code),
            "class {pair:04x}h ({words}): the variant does not round trip"
        );
        assert_eq!(
            code.specification_name(),
            *words,
            "class {pair:04x}h: the table's words are {:?}",
            code.specification_name()
        );
        assert_eq!(
            code.to_string(),
            *words,
            "class {pair:04x}h: the display's words are {:?}",
            code.to_string()
        );
        assert_eq!(
            code.base_class().code(),
            *class,
            "class {pair:04x}h ({words}): the base class is {}",
            code.base_class()
        );
        assert!(
            !listed.contains(&pair),
            "class {pair:04x}h ({words}) is listed twice"
        );
        listed.push(pair);
    }
    for class in 0..=0xffu16 {
        for subclass in 0..=0xffu16 {
            // Under Miri each `ClassCode::from_code` walks the whole NAMES table, so the full
            // 65,536-pair sweep exceeds the weekly job's 60-minute budget. `cargo test` runs it in
            // full on every pull request; Miri checks both ends of every class byte's subclass
            // field.
            if cfg!(miri) && subclass != 0x00 && subclass != 0xff {
                continue;
            }
            let pair = (class << 8) | subclass;
            assert_eq!(
                ClassCode::from_code(u32::from(pair) << 8).is_some(),
                listed.contains(&pair),
                "class {pair:04x}h: the table and class_codes.tsv disagree"
            );
        }
    }
}

/// **The 22 base classes, with the byte each carries and the words the specification prints.**
const SPECIFICATION_BASE_CLASSES: [(BaseClass, u8, &str); 22] = [
    (BaseClass::UnclassifiedDevice, 0x00, "Unclassified device"),
    (
        BaseClass::MassStorageController,
        0x01,
        "Mass storage controller",
    ),
    (BaseClass::NetworkController, 0x02, "Network controller"),
    (BaseClass::DisplayController, 0x03, "Display controller"),
    (
        BaseClass::MultimediaController,
        0x04,
        "Multimedia controller",
    ),
    (BaseClass::MemoryController, 0x05, "Memory controller"),
    (BaseClass::Bridge, 0x06, "Bridge"),
    (
        BaseClass::CommunicationController,
        0x07,
        "Communication controller",
    ),
    (
        BaseClass::GenericSystemPeripheral,
        0x08,
        "Generic system peripheral",
    ),
    (
        BaseClass::InputDeviceController,
        0x09,
        "Input device controller",
    ),
    (BaseClass::DockingStation, 0x0a, "Docking station"),
    (BaseClass::Processor, 0x0b, "Processor"),
    (
        BaseClass::SerialBusController,
        0x0c,
        "Serial bus controller",
    ),
    (BaseClass::WirelessController, 0x0d, "Wireless controller"),
    (
        BaseClass::IntelligentController,
        0x0e,
        "Intelligent controller",
    ),
    (
        BaseClass::SatelliteCommunicationsController,
        0x0f,
        "Satellite communications controller",
    ),
    (
        BaseClass::EncryptionController,
        0x10,
        "Encryption controller",
    ),
    (
        BaseClass::SignalProcessingController,
        0x11,
        "Signal processing controller",
    ),
    (
        BaseClass::ProcessingAccelerators,
        0x12,
        "Processing accelerators",
    ),
    (
        BaseClass::NonEssentialInstrumentation,
        0x13,
        "Non-Essential Instrumentation",
    ),
    (BaseClass::Coprocessor, 0x40, "Coprocessor"),
    (BaseClass::UnassignedClass, 0xff, "Unassigned class"),
];

/// **Every base class answers its own byte, in both directions, and prints the specification's
/// words.** The bytes the table does not name answer `None`, which is the arm that tells an
/// unassigned class from a read that failed.
#[test]
fn every_base_class_round_trips_and_prints_its_words() {
    for (class, byte, words) in SPECIFICATION_BASE_CLASSES {
        assert_eq!(class.code(), byte, "{class:?} carries the wrong byte");
        assert_eq!(
            BaseClass::from_code(byte),
            Some(class),
            "class {byte:02x}h does not decode to {class:?}"
        );
        assert_eq!(class.to_string(), words, "{class:?} prints the wrong words");
    }
    for byte in 0..=0xffu8 {
        if SPECIFICATION_BASE_CLASSES
            .iter()
            .any(|(_, listed, _)| *listed == byte)
        {
            continue;
        }
        assert_eq!(
            BaseClass::from_code(byte),
            None,
            "class {byte:02x}h is not in the specification's table"
        );
    }
}

/// **A function answers the class its class code names, and `None` for a pair the table does not
/// name.** The Some case matters as much as the refusal: an accessor that always answers `None`
/// would pass a test that checks only the refusal.
#[test]
fn the_function_names_its_class_and_refuses_a_pair_the_table_lacks() {
    let function = super::at(0, 2, 0);
    let named = crate::Function {
        bus_device_function: function,
        vendor_id: 0x1234,
        device_id: 0x5678,
        class_code: CLASS_NON_VOLATILE_MEMORY_EXPRESS,
        header_type: 0,
        multifunction: false,
        bridge: None,
    };
    assert_eq!(
        named.class_and_subclass(),
        Some(ClassCode::NonVolatileMemoryController)
    );
    assert_eq!(named.class_code(), CLASS_NON_VOLATILE_MEMORY_EXPRESS);

    let unnamed = crate::Function {
        class_code: 0x13_01_00,
        ..named
    };
    assert_eq!(unnamed.class_and_subclass(), None);
    assert_eq!(unnamed.class_code(), 0x13_01_00);
}

/// **The programming interface byte is not part of the class.** The crate's own NVMe fixtures
/// carry interfaces 2 and 3 of class 01h subclass 08h, and both answer the one storage variant.
#[test]
fn the_programming_interface_byte_does_not_change_the_class() {
    for interface in [0x00, 0x02, 0x03] {
        let class = ClassCode::from_code(0x01_08_00 | interface).unwrap();
        assert_eq!(class, ClassCode::NonVolatileMemoryController);
        assert_eq!(class.code(), CLASS_NON_VOLATILE_MEMORY_EXPRESS & !0xff);
        assert_eq!(class.base_class(), BaseClass::MassStorageController);
        assert_eq!(class.to_string(), "Non-Volatile memory controller");
    }
    assert_eq!(
        ClassCode::from_code(0x00_00_00),
        Some(ClassCode::NonVgaUnclassifiedDevice)
    );
    assert_eq!(ClassCode::from_code(0x13_01_00), None);
    assert_eq!(ClassCode::from_code(0x00_02_00), None);
}
