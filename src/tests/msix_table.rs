use super::*;

/// A table that records every write, in order, so a test can assert the offsets and values.
#[derive(Default)]
struct RecordingTable {
    writes: Vec<(u32, u32)>,
}

impl MessageSignaledInterruptExtendedTableAccess for RecordingTable {
    fn write(&mut self, table_offset: u32, value: u32) {
        self.writes.push((table_offset, value));
    }
}

/// A `BaseAddressRegister` in the space and at the size a test needs.
fn base_address_register(space: BaseAddressRegisterSpace, size_bytes: u64) -> BaseAddressRegister {
    BaseAddressRegister {
        base_physical_address: 0,
        size_bytes,
        space,
        is_64_bit: false,
        is_prefetchable: false,
    }
}

/// A capability with the fake's offset and a table of `entries` entries at `table_offset`.
fn capability(entries: u16, table_offset: u32) -> MessageSignaledInterruptExtendedCapability {
    MessageSignaledInterruptExtendedCapability {
        capability_offset: 0x70,
        table_entry_count: entries,
        table_base_address_register_index: 1,
        table_offset,
        pending_bit_array_base_address_register_index: 1,
        pending_bit_array_offset: 0x2800,
    }
}

/// (`a_table_entry_is_written_with_the_address_the_data_and_a_mask`, PCI Local Bus Specification 3.0 section 6.8.2.7)
/// A table entry receives its message address, data and mask in the documented order.
#[doc(alias = "table entry writes its message address, data and mask")]
#[test]
fn a_table_entry_is_written_with_the_address_the_data_and_a_mask() {
    let capability =
        message_signaled_interrupt_extended_capability(at(0, 1, 0), &mut FakeCfg::new())
            .unwrap()
            .expect("the fake declares MSI-X");
    let register = memory_base_address_register(0x4000_0000, 0x10000, false);
    let mut table = RecordingTable::default();
    capability
        .program_entry(&register, &mut table, 0, 0xfee0_1000, 0x0040)
        .unwrap();
    assert_eq!(
        table.writes,
        [
            (12, MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED),
            (0, 0xfee0_1000),
            (4, 0),
            (8, 0x0040),
        ]
    );
}

#[test]
fn an_entry_at_the_end_of_the_table_is_refused() {
    let capability = capability(3, 0x2000);
    let register = memory_base_address_register(0x4000_0000, 0x10000, false);
    for index in [3, u16::MAX] {
        let mut table = RecordingTable::default();
        assert_eq!(
            capability.program_entry(&register, &mut table, index, 0, 0),
            Err(
                MessageSignaledInterruptExtendedProgrammingError::EntryOutOfRange {
                    offset: 0x70,
                    table_entry_count: 3,
                    index,
                }
            )
        );
        assert!(table.writes.is_empty());
        let mut table = RecordingTable::default();
        assert_eq!(
            capability.set_entry_masked(&register, &mut table, index, true),
            Err(
                MessageSignaledInterruptExtendedProgrammingError::EntryOutOfRange {
                    offset: 0x70,
                    table_entry_count: 3,
                    index,
                }
            )
        );
        assert!(table.writes.is_empty());
    }
}

/// (`a_table_in_an_io_base_address_register_is_refused`, PCI Local Bus Specification 3.0 section 6.8.2.7)
/// A table whose base address register is in I/O space is refused before any write.
#[doc(alias = "table in an I/O base address register is refused")]
#[test]
fn a_table_in_an_io_base_address_register_is_refused() {
    let capability = capability(3, 0x2000);
    let register = base_address_register(BaseAddressRegisterSpace::Io, 0x10000);
    let mut table = RecordingTable::default();
    assert_eq!(
        capability.program_entry(&register, &mut table, 0, 0, 0),
        Err(
            MessageSignaledInterruptExtendedProgrammingError::TableBaseAddressRegisterIsNotMemory {
                offset: 0x70,
                base_address_register_index: 1,
            }
        )
    );
    assert!(table.writes.is_empty());
    let mut table = RecordingTable::default();
    assert_eq!(
        capability.set_entry_masked(&register, &mut table, 0, true),
        Err(
            MessageSignaledInterruptExtendedProgrammingError::TableBaseAddressRegisterIsNotMemory {
                offset: 0x70,
                base_address_register_index: 1,
            }
        )
    );
    assert!(table.writes.is_empty());
}

#[test]
fn a_table_past_the_end_of_its_register_is_refused() {
    let capability = capability(2048, 0x1000);
    let last = 2047;
    let fits = memory_base_address_register(0x4000_0000, 0x10000, false);
    let mut table = RecordingTable::default();
    capability
        .program_entry(&fits, &mut table, last, 0xfee0_0000, 0x40)
        .unwrap();
    assert_eq!(table.writes.len(), 4);
    let mut table = RecordingTable::default();
    capability
        .set_entry_masked(&fits, &mut table, last, true)
        .unwrap();
    assert_eq!(table.writes.len(), 1);

    let short = memory_base_address_register(0x4000_0000, 0x8fff, false);
    let mut table = RecordingTable::default();
    assert_eq!(
        capability.program_entry(&short, &mut table, last, 0, 0),
        Err(
            MessageSignaledInterruptExtendedProgrammingError::EntryDoesNotFitBaseAddressRegister {
                offset: 0x70,
                base_address_register_index: 1,
                index: last,
                base_address_register_offset_bytes: 0x9000,
                size_bytes: 0x8fff,
            }
        )
    );
    assert!(table.writes.is_empty());
    let mut table = RecordingTable::default();
    assert_eq!(
        capability.set_entry_masked(&short, &mut table, last, true),
        Err(
            MessageSignaledInterruptExtendedProgrammingError::EntryDoesNotFitBaseAddressRegister {
                offset: 0x70,
                base_address_register_index: 1,
                index: last,
                base_address_register_offset_bytes: 0x9000,
                size_bytes: 0x8fff,
            }
        )
    );
    assert!(table.writes.is_empty());
}

#[test]
fn masking_and_unmasking_write_one_double_word() {
    let capability = capability(3, 0x2000);
    let register = memory_base_address_register(0x4000_0000, 0x10000, false);
    let mut table = RecordingTable::default();
    capability
        .set_entry_masked(&register, &mut table, 2, true)
        .unwrap();
    assert_eq!(
        table.writes,
        [(
            2 * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES as u32 + 12,
            1
        )]
    );
    table.writes.clear();
    capability
        .set_entry_masked(&register, &mut table, 2, false)
        .unwrap();
    assert_eq!(
        table.writes,
        [(
            2 * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES as u32 + 12,
            0
        )]
    );
}

#[test]
fn a_refused_call_writes_nothing_and_names_the_first_fault() {
    let capability = capability(3, 0x2000);
    let register = base_address_register(BaseAddressRegisterSpace::Io, 0x10000);
    let refused_for = |index, program: bool| {
        let mut table = RecordingTable::default();
        let answer = if program {
            capability.program_entry(&register, &mut table, index, 0, 0)
        } else {
            capability.set_entry_masked(&register, &mut table, index, true)
        };
        assert_eq!(
            answer,
            Err(
                MessageSignaledInterruptExtendedProgrammingError::TableBaseAddressRegisterIsNotMemory {
                    offset: 0x70,
                    base_address_register_index: 1,
                }
            )
        );
        assert!(table.writes.is_empty());
    };
    refused_for(3, true);
    refused_for(3, false);
}

#[test]
fn the_entry_offset_is_sixteen_bytes_per_index() {
    assert_eq!(MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES, 16);
    let capability = capability(2048, 0x1000);
    let register = memory_base_address_register(0x4000_0000, 0x10000, false);
    for index in [0, 1, 2047] {
        let mut table = RecordingTable::default();
        capability
            .set_entry_masked(&register, &mut table, index, true)
            .unwrap();
        assert_eq!(
            table.writes,
            [(
                index as u32 * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES as u32 + 12,
                MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED
            )]
        );
    }
    let end = u64::from(capability.table_offset())
        + 2047 * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES
        + MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES;
    assert_eq!(end, 0x9000);
    assert!(u64::from(u32::MAX).checked_add(end).is_some());
}

#[test]
fn a_programming_error_displays_the_documented_message() {
    let out_of_range = MessageSignaledInterruptExtendedProgrammingError::EntryOutOfRange {
        offset: 0x70,
        table_entry_count: 3,
        index: 5,
    };
    assert_eq!(
        out_of_range.to_string(),
        "MSI-X capability at 0x70 has 3 table entries, and entry 5 is past the last"
    );
    let not_memory =
        MessageSignaledInterruptExtendedProgrammingError::TableBaseAddressRegisterIsNotMemory {
            offset: 0x70,
            base_address_register_index: 1,
        };
    assert_eq!(
        not_memory.to_string(),
        "MSI-X capability at 0x70 puts its table in base address register 1, which is I/O space, and the table must be memory"
    );
    let does_not_fit =
        MessageSignaledInterruptExtendedProgrammingError::EntryDoesNotFitBaseAddressRegister {
            offset: 0x70,
            base_address_register_index: 1,
            index: 2047,
            base_address_register_offset_bytes: 0x9000,
            size_bytes: 0x8fff,
        };
    assert_eq!(
        does_not_fit.to_string(),
        "entry 2047 of the MSI-X capability at 0x70 ends 0x9000 bytes into base address register 1, past its 0x8fff bytes"
    );
}

#[test]
fn an_entry_ending_exactly_at_the_register_end_is_accepted() {
    let capability = capability(2048, 0x1000);
    let register = memory_base_address_register(0x4000_0000, 0x9000, false);
    let last = 2047;
    let mut table = RecordingTable::default();
    capability
        .program_entry(&register, &mut table, last, 0xfee0_0000, 0x40)
        .unwrap();
    assert_eq!(
        table.writes,
        [
            (
                last as u32 * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES as u32 + 12,
                MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED,
            ),
            (
                last as u32 * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES as u32,
                0xfee0_0000,
            ),
            (
                last as u32 * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES as u32 + 4,
                0,
            ),
            (
                last as u32 * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES as u32 + 8,
                0x40,
            ),
        ]
    );
    let mut table = RecordingTable::default();
    capability
        .set_entry_masked(&register, &mut table, last, true)
        .unwrap();
    assert_eq!(
        table.writes,
        [(
            last as u32 * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES as u32 + 12,
            MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED,
        )]
    );
}

#[test]
fn a_message_location_with_an_upper_double_word_is_written_whole() {
    let capability = capability(3, 0x2000);
    let register = memory_base_address_register(0x4000_0000, 0x10000, false);
    let message_physical_address = 0x0000_0001_fee0_1000;
    let mut table = RecordingTable::default();
    capability
        .program_entry(&register, &mut table, 0, message_physical_address, 0x0040)
        .unwrap();
    assert_eq!(
        table.writes,
        [
            (12, MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED),
            (0, 0xfee0_1000),
            (4, 1),
            (8, 0x0040),
        ]
    );
}
