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
            code.specification_name(),
            *words,
            "class {pair:04x}h: the table's words are {:?}",
            code.specification_name()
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
            let pair = (class << 8) | subclass;
            assert_eq!(
                ClassCode::from_code(u32::from(pair) << 8).is_some(),
                listed.contains(&pair),
                "class {pair:04x}h: the table and class_codes.tsv disagree"
            );
        }
    }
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
