//! The registers and the derived narrow accesses, against two hosts: one with dword access alone
//! and one with native byte and word access.

use core::cell::{Cell, RefCell};

use crate::*;

/// One function's 4 KiB as dwords, with dword access alone, so every narrow access goes through
/// the trait's derived methods.
struct DoubleWordSpace(RefCell<[u32; 1024]>);

impl ConfigurationAccess for DoubleWordSpace {
    fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
        self.0.borrow()[register.offset() as usize / 4]
    }
    fn write_u32(&self, _: BusDeviceFunction, register: Register<u32>, value: u32) {
        self.0.borrow_mut()[register.offset() as usize / 4] = value;
    }
}

/// The same space with native byte and word access, which records the narrow calls it takes.
struct NativeSpace {
    bytes: RefCell<[u8; 4096]>,
    narrow_calls: Cell<u32>,
}

impl ConfigurationAccess for NativeSpace {
    fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
        let at = register.offset() as usize;
        u32::from_le_bytes(self.bytes.borrow()[at..at + 4].try_into().unwrap())
    }
    fn write_u32(&self, _: BusDeviceFunction, register: Register<u32>, value: u32) {
        let at = register.offset() as usize;
        self.bytes.borrow_mut()[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }
    fn read_u16(&self, _: BusDeviceFunction, register: Register<u16>) -> u16 {
        self.narrow_calls.set(self.narrow_calls.get() + 1);
        let at = register.offset() as usize;
        let bytes = self.bytes.borrow();
        u16::from_le_bytes([bytes[at], bytes[at + 1]])
    }
    fn write_u16(&self, _: BusDeviceFunction, register: Register<u16>, value: u16) {
        self.narrow_calls.set(self.narrow_calls.get() + 1);
        let at = register.offset() as usize;
        self.bytes.borrow_mut()[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    fn read_u8(&self, _: BusDeviceFunction, register: Register<u8>) -> u8 {
        self.narrow_calls.set(self.narrow_calls.get() + 1);
        self.bytes.borrow()[register.offset() as usize]
    }
    fn write_u8(&self, _: BusDeviceFunction, register: Register<u8>, value: u8) {
        self.narrow_calls.set(self.narrow_calls.get() + 1);
        self.bytes.borrow_mut()[register.offset() as usize] = value;
    }
}

#[test]
fn a_register_offset_is_refused_when_misaligned_or_past_the_space() {
    assert_eq!(
        Register::<u8>::try_new(0xfff).map(Register::offset),
        Ok(0xfff)
    );
    assert_eq!(
        Register::<u16>::try_new(0xffe).map(Register::offset),
        Ok(0xffe)
    );
    assert_eq!(
        Register::<u32>::try_new(0xffc).map(Register::offset),
        Ok(0xffc)
    );
    assert_eq!(
        Register::<u8>::try_new(0x1000),
        Err(RegisterError::OutOfRange { offset: 0x1000 })
    );
    assert_eq!(
        Register::<u32>::try_new(0x1000),
        Err(RegisterError::OutOfRange { offset: 0x1000 })
    );
    assert_eq!(
        Register::<u16>::try_new(0x3d),
        Err(RegisterError::Misaligned {
            offset: 0x3d,
            width_bytes: 2
        })
    );
    for offset in [0x0d, 0x0e, 0x0f] {
        assert_eq!(
            Register::<u32>::try_new(offset),
            Err(RegisterError::Misaligned {
                offset,
                width_bytes: 4
            })
        );
    }
}

#[test]
#[should_panic(expected = "multiple of the register's width")]
fn the_constant_constructor_panics_on_a_misaligned_offset() {
    let _ = Register::<u16>::new(core::hint::black_box(0x0f));
}

#[test]
#[should_panic(expected = "inside the 4 KiB")]
fn the_constant_constructor_panics_past_the_space() {
    let _ = Register::<u8>::new(core::hint::black_box(0x1000));
}

#[test]
fn a_register_and_its_refusals_print_what_they_are() {
    assert_eq!(
        format!("{:?}", INTERRUPT_PIN_REGISTER),
        "Register<u8>(0x3d)"
    );
    assert_eq!(format!("{:?}", COMMAND_REGISTER), "Register<u16>(0x04)");
    assert_eq!(
        format!("{:?}", BASE_ADDRESS_REGISTER_0),
        "Register<u32>(0x10)"
    );
    assert_eq!(
        RegisterError::Misaligned {
            offset: 0x3d,
            width_bytes: 2
        }
        .to_string(),
        "register offset 0x3d is not a multiple of its width, 2 bytes"
    );
    assert_eq!(
        RegisterError::OutOfRange { offset: 0x1000 }.to_string(),
        "register offset 0x1000 is past the 4096 bytes of configuration space"
    );
}

#[test]
fn narrow_reads_take_their_bytes_from_the_double_word() {
    let space = DoubleWordSpace(RefCell::new([0; 1024]));
    space.0.borrow_mut()[0x3c / 4] = 0x4433_2211;
    let function = BusDeviceFunction::new(0, 1, 0).unwrap();
    for (offset, byte) in [(0x3c, 0x11), (0x3d, 0x22), (0x3e, 0x33), (0x3f, 0x44)] {
        assert_eq!(read(function, &space, Register::<u8>::new(offset)), byte);
    }
    assert_eq!(read(function, &space, Register::<u16>::new(0x3c)), 0x2211);
    assert_eq!(read(function, &space, Register::<u16>::new(0x3e)), 0x4433);
    assert_eq!(
        read(function, &space, Register::<u32>::new(0x3c)),
        0x4433_2211
    );
}

#[test]
fn narrow_writes_change_their_own_bytes_alone() {
    let space = DoubleWordSpace(RefCell::new([0x4433_2211; 1024]));
    let function = BusDeviceFunction::new(0, 1, 0).unwrap();
    write(function, &space, Register::<u8>::new(0x3e), 0xaa);
    assert_eq!(space.0.borrow()[0x3c / 4], 0x44aa_2211);
    write(function, &space, Register::<u16>::new(0x3c), 0xbbcc);
    assert_eq!(space.0.borrow()[0x3c / 4], 0x44aa_bbcc);
    write(function, &space, Register::<u16>::new(0x3e), 0x1234);
    assert_eq!(space.0.borrow()[0x3c / 4], 0x1234_bbcc);
    write(function, &space, Register::<u32>::new(0x3c), 0x0102_0304);
    assert_eq!(space.0.borrow()[0x3c / 4], 0x0102_0304);
    assert!(
        space
            .0
            .borrow()
            .iter()
            .enumerate()
            .all(|(i, d)| i == 0x3c / 4 || *d == 0x4433_2211)
    );
}

#[test]
fn a_host_with_native_narrow_access_is_called_for_narrow_registers() {
    let space = NativeSpace {
        bytes: RefCell::new([0; 4096]),
        narrow_calls: Cell::new(0),
    };
    space.bytes.borrow_mut()[0x0e] = 0x81;
    space.bytes.borrow_mut()[0x3d] = 2;
    let function = BusDeviceFunction::new(0, 1, 0).unwrap();
    assert_eq!(header_type(function, &space), HEADER_TYPE_BRIDGE);
    assert!(is_multifunction(function, &space));
    assert_eq!(interrupt_pin(function, &space), Ok(Some(InterruptPin::B)));
    write(function, &space, COMMAND_REGISTER, 0x0006);
    assert_eq!(command(function, &space), 0x0006);
    assert_eq!(space.narrow_calls.get(), 5);
    assert_eq!(&space.bytes.borrow()[0x04..0x08], &[0x06, 0, 0, 0]);
}

#[test]
fn write_command_never_writes_a_one_into_the_status_half() {
    // Status bits 15:11 are write-one-to-clear and read set. The derived word write of the
    // command would write them back as ones; write_command writes zeros there.
    let space = DoubleWordSpace(RefCell::new([0; 1024]));
    space.0.borrow_mut()[1] = 0xf810_0000;
    let function = BusDeviceFunction::new(0, 1, 0).unwrap();
    write_command(function, &space, COMMAND_MEMORY_SPACE_ENABLE);
    assert_eq!(space.0.borrow()[1], 0x0000_0002);
    space.0.borrow_mut()[1] = 0xf810_0000;
    write(
        function,
        &space,
        COMMAND_REGISTER,
        COMMAND_MEMORY_SPACE_ENABLE,
    );
    assert_eq!(
        space.0.borrow()[1],
        0xf810_0002,
        "the derived write keeps what it read"
    );
}

#[test]
fn a_capability_register_is_its_offset_plus_the_relative_one_checked() {
    let entry = CapabilityEntry {
        offset: 0x40,
        id: 0x01,
        header: 0x0000_0001,
    };
    assert_eq!(entry.register::<u16>(2).map(Register::offset), Ok(0x42));
    assert_eq!(entry.register::<u8>(3).map(Register::offset), Ok(0x43));
    assert_eq!(entry.register::<u32>(4).map(Register::offset), Ok(0x44));
    assert_eq!(
        entry.register::<u32>(2),
        Err(RegisterError::Misaligned {
            offset: 0x42,
            width_bytes: 4
        })
    );
    assert_eq!(
        entry.register::<u8>(0x0fc0),
        Err(RegisterError::OutOfRange { offset: 0x1000 })
    );
    assert_eq!(
        entry.register::<u8>(u32::MAX),
        Err(RegisterError::OutOfRange { offset: u32::MAX })
    );
}

#[test]
fn the_message_signaled_interrupt_registers_are_typed_by_their_width() {
    let msi = MessageSignaledInterruptCapability {
        capability_offset: 0x50,
        is_64_bit: true,
    };
    assert_eq!(msi.message_control_register(), Register::<u16>::new(0x52));
    assert_eq!(msi.message_address_low(), Register::<u32>::new(0x54));
    assert_eq!(msi.message_data_register(), Register::<u16>::new(0x5c));
    let msix = MessageSignaledInterruptExtendedCapability {
        capability_offset: 0x70,
        table_entry_count: 1,
        table_base_address_register_index: 0,
        table_offset: 0,
        pending_bit_array_base_address_register_index: 0,
        pending_bit_array_offset: 0,
    };
    assert_eq!(msix.message_control_register(), Register::<u16>::new(0x72));
}
