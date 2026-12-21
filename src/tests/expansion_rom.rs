//! The expansion ROM base address register reader: which register each header layout selects, the
//! probe's write sequence, the restore, and the refusals.

use super::*;

use std::cell::RefCell;

/// A configuration space with one expansion ROM register whose writable bits are a mask. It
/// records every dword read and every `(offset, value)` written.
struct Rom {
    header_type_byte: u8,
    writable_mask: u32,
    rom: Cell<u32>,
    command: Cell<u16>,
    segment_group: SegmentGroup,
    reads: RefCell<Vec<u32>>,
    writes: RefCell<Vec<(u32, u32)>>,
}

impl Rom {
    /// The access whose ROM register holds `original`, with `writable_mask` the bits a write
    /// changes, under header type byte `header_type_byte` and command word `command`.
    fn new(header_type_byte: u8, original: u32, writable_mask: u32, command: u16) -> Self {
        Rom {
            header_type_byte,
            writable_mask,
            rom: Cell::new(original),
            command: Cell::new(command),
            segment_group: SegmentGroup::ZERO,
            reads: RefCell::new(Vec::new()),
            writes: RefCell::new(Vec::new()),
        }
    }

    /// The offset of the ROM register this header type byte selects.
    fn rom_offset(&self) -> u32 {
        if self.header_type_byte & 0x7f == 1 {
            0x38
        } else {
            0x30
        }
    }
}

impl ConfigurationAccess for Rom {
    fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
        let offset = register.offset();
        self.reads.borrow_mut().push(offset);
        if offset == 0x0c {
            u32::from(self.header_type_byte) << 16
        } else if offset == 0x04 {
            u32::from(self.command.get())
        } else if offset == self.rom_offset() {
            self.rom.get()
        } else {
            0
        }
    }

    fn write_u32(&self, _: BusDeviceFunction, register: Register<u32>, value: u32) {
        let offset = register.offset();
        self.writes.borrow_mut().push((offset, value));
        if offset == 0x04 {
            self.command.set(value as u16);
        } else if offset == self.rom_offset() {
            self.rom
                .set((self.rom.get() & !self.writable_mask) | (value & self.writable_mask));
        }
    }

    fn segment_group(&self) -> SegmentGroup {
        self.segment_group
    }
}

/// Run the reader over a fresh [`Rom`].
fn read_rom(
    header_type_byte: u8,
    original: u32,
    writable_mask: u32,
    command: u16,
) -> (
    Rom,
    Result<Option<ExpansionRomBaseAddressRegister>, BaseAddressRegisterError>,
) {
    let rom = Rom::new(header_type_byte, original, writable_mask, command);
    let answer = read_expansion_rom_base_address_register(at(0, 1, 0), &rom);
    (rom, answer)
}

/// **The header layout selects the register**, type 0 at 0x30 and type 1, with or without the
/// multifunction bit, at 0x38, and the reserved bits 10:1 stay out of the base. Bit 0 is the enable.
#[test]
fn a_rom_register_is_selected_by_header_type_and_excludes_reserved_bits() {
    for (header_type_byte, offset) in [(0x00, 0x30), (0x01, 0x38), (0x81, 0x38)] {
        for (original, enabled) in [(0x4000_07ff, true), (0x4000_07fe, false)] {
            let (rom, answer) = read_rom(header_type_byte, original, 0xffff_e7fe, 0);
            let register = answer.unwrap().unwrap();
            assert_eq!(register.base_physical_address(), 0x4000_0000);
            assert_eq!(register.size_bytes(), 0x2000);
            assert_eq!(register.is_enabled(), enabled);
            assert_eq!(*rom.reads.borrow(), [0x0c, offset, 0x04, offset]);
            assert_eq!(
                *rom.writes.borrow(),
                [(offset, 0xffff_fffe), (offset, original)]
            );
        }
    }
}

/// **With decoding on, the probe turns it off around the all-ones write**, in order, reads and
/// writes no other offset, and leaves the register and the command word as they were.
#[test]
fn the_probe_with_decoding_on_writes_and_reads_in_order_and_restores() {
    for (header_type_byte, offset) in [(0x00, 0x30), (0x01, 0x38)] {
        let (rom, answer) = read_rom(header_type_byte, 0x4000_0001, 0xffff_f800, 0b111);
        assert!(answer.unwrap().is_some());
        assert_eq!(
            *rom.writes.borrow(),
            [
                (0x04, 0b100),
                (offset, 0xffff_fffe),
                (offset, 0x4000_0001),
                (0x04, 0b111)
            ]
        );
        assert_eq!(*rom.reads.borrow(), [0x0c, offset, 0x04, offset]);
        assert_eq!(rom.rom.get(), 0x4000_0001);
        assert_eq!(rom.command.get(), 0b111);
    }
}

/// **With decoding already off, the probe writes only the ROM register**, twice, and never the
/// command word.
#[test]
fn the_probe_leaves_the_command_word_alone_when_decoding_is_off() {
    let (rom, answer) = read_rom(0, 0x4000_0001, 0xffff_f800, 0b100);
    assert!(answer.unwrap().is_some());
    assert_eq!(
        *rom.writes.borrow(),
        [(0x30, 0xffff_fffe), (0x30, 0x4000_0001)]
    );
    assert_eq!(rom.command.get(), 0b100);
    assert_eq!(rom.rom.get(), 0x4000_0001);
}

/// **A register that reads zero before and after is no ROM**, while one that is zero but takes
/// address bits is an implemented ROM nobody assigned.
#[test]
fn an_unimplemented_rom_reads_none_and_an_unassigned_one_reads_some() {
    let (rom, answer) = read_rom(0, 0, 0, 0b111);
    assert_eq!(answer, Ok(None));
    assert_eq!((rom.rom.get(), rom.command.get()), (0, 0b111));
    let (_, answer) = read_rom(0, 0, 0x0000_07fe, 0);
    assert_eq!(answer, Ok(None), "reserved bits alone are no address bit");
    let (rom, answer) = read_rom(0, 0, 0xffff_f800, 0b111);
    let register = answer.unwrap().unwrap();
    assert_eq!(register.base_physical_address(), 0);
    assert_eq!(register.size_bytes(), 0x800);
    assert!(!register.is_enabled());
    assert_eq!((rom.rom.get(), rom.command.get()), (0, 0b111));
}

/// **A refusal still restores** the ROM register and the command word, and names the register.
#[test]
fn refusals_restore_the_rom_register_and_the_command_word() {
    let cases = [
        (0x00, 0x0000_0001, 0, 0x30, true),
        (0x01, 0x0000_0001, 0, 0x38, true),
        (0x00, 0x4000_0001, 0xffff_d800, 0x30, false),
    ];
    for (header_type_byte, original, writable_mask, offset, no_writable_bits) in cases {
        let (rom, answer) = read_rom(header_type_byte, original, writable_mask, 0b111);
        let expected = if no_writable_bits {
            BaseAddressRegisterError::NoWritableBits { offset }
        } else {
            BaseAddressRegisterError::MaskNotContiguous { offset }
        };
        assert_eq!(answer, Err(expected));
        assert_eq!(rom.rom.get(), original);
        assert_eq!(rom.command.get(), 0b111);
    }
}

/// **Another segment group is refused before any access.**
#[test]
fn another_segment_group_is_refused_before_any_access() {
    let mut rom = Rom::new(0, 0x4000_0001, 0xffff_f800, 0b111);
    rom.segment_group = SegmentGroup::new(1);
    assert_eq!(
        read_expansion_rom_base_address_register(at(0, 1, 0), &rom),
        Err(BaseAddressRegisterError::NotServed {
            named: SegmentGroup::ZERO,
            served: SegmentGroup::new(1)
        })
    );
    assert!(rom.reads.borrow().is_empty() && rom.writes.borrow().is_empty());
}

/// **An unknown header layout is refused** after the header type dword and before any ROM or
/// command access, whatever its multifunction bit.
#[test]
fn an_unknown_header_layout_is_refused_before_any_rom_or_command_access() {
    for (header_type_byte, header_type) in [(0x02, 2), (0x82, 2)] {
        let (rom, answer) = read_rom(header_type_byte, 0x4000_0001, 0xffff_f800, 0b111);
        let refusal = answer.unwrap_err();
        assert_eq!(
            refusal,
            BaseAddressRegisterError::UnsupportedHeaderType { header_type }
        );
        assert_eq!(
            refusal.to_string(),
            "header type 0x02 has no expansion ROM base address register this crate decodes"
        );
        assert_eq!(*rom.reads.borrow(), [0x0c]);
        assert!(rom.writes.borrow().is_empty());
    }
}

/// **A ROM at the top of the 32-bit space sizes without an overflow error.**
#[test]
fn a_rom_at_the_top_of_the_32_bit_address_space_sizes_without_error() {
    let (_, answer) = read_rom(0, 0xffff_f800, 0xffff_f800, 0);
    let register = answer.unwrap().unwrap();
    assert_eq!(register.base_physical_address(), 0xffff_f800);
    assert_eq!(register.size_bytes(), 0x800);
}
