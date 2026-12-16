//! Fuzz the walks over an arbitrary configuration space: `walk`, `read_base_address_registers`, `read_base_address_register`,
//! `capability_entries`, `message_signaled_interrupt_capability` and `message_signaled_interrupt_extended_capability`.
//!
//! The input is a small machine. Its first byte picks the bus ceiling (1 to 4); the rest fills the
//! 256-byte configuration header of each of 32 functions (buses 0 to 3, devices 0 to 3, functions 0
//! and 1), in that order, padded with zeros. Every other function, and every offset past 255, reads
//! `0xffff_ffff`, the answer of a slot nobody occupies. A write stores the value over the dword's
//! writable bits, and the writable bits of a dword are the bits of the same dword of the next
//! function's header, so the write-ones probe reads back whatever mask the input chose. The
//! Status half of the command dword is the exception: a one written to a writable bit there clears
//! it, and a zero keeps it, as the specification's write-one-to-clear bits do.
//!
//! The walks must not panic, and each answer must keep the rules the crate states: the walk reports
//! each function once and never reads a bus at or above the ceiling; `read_base_address_registers` writes nothing but
//! the BAR slots of the header it sizes and the command dword, whose decode bits it clears for the
//! probe, restores every one, yields at most six slots, and returns
//! only power-of-two sizes of at least 16 for memory and 4 for I/O whose end does not overflow;
//! `read_base_address_register` answers each slot as `read_base_address_registers` does and refuses the slot past the last; the capability walks stop within their bound and return
//! offsets inside the header that are multiples of four.

#![no_main]

use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use libfuzzer_sys::fuzz_target;
use pci_configuration_space::{
    BASE_ADDRESS_REGISTER_0, BaseAddressRegisterError, BaseAddressRegisterSlot,
    BaseAddressRegisterSpace, BusDeviceFunction, COMMAND_REGISTER, ConfigurationAccess, Register,
    SegmentGroup, capability_entries, message_signaled_interrupt_capability,
    message_signaled_interrupt_extended_capability, read_base_address_register,
    read_base_address_registers, walk,
};

const BUSES: usize = 4;
const DEVICES: usize = 4;
const FUNCTIONS: usize = 2;
const PAGE_BYTES: usize = 256;
const PAGES: usize = BUSES * DEVICES * FUNCTIONS;

/// Where a function's header sits among the input's pages, or `None` for a function the input does
/// not describe.
fn page(bus_device_function: BusDeviceFunction) -> Option<usize> {
    let (bus, device, function) = (
        usize::from(bus_device_function.bus()),
        usize::from(bus_device_function.device()),
        usize::from(bus_device_function.function()),
    );
    (bus < BUSES && device < DEVICES && function < FUNCTIONS)
        .then_some((bus * DEVICES + device) * FUNCTIONS + function)
}

/// A configuration space over the input's bytes, with a record of every read and write.
struct Space {
    bytes: RefCell<Vec<u8>>,
    reads: Cell<usize>,
    buses_read: RefCell<HashSet<u8>>,
    writes: RefCell<Vec<(BusDeviceFunction, u32)>>,
}

impl Space {
    fn double_word(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.bytes.borrow()[at..at + 4].try_into().unwrap())
    }
}

impl ConfigurationAccess for Space {
    fn read_u32(&self, bus_device_function: BusDeviceFunction, register: Register<u32>) -> u32 {
        let offset = register.offset();
        self.reads.set(self.reads.get() + 1);
        self.buses_read
            .borrow_mut()
            .insert(bus_device_function.bus());
        match page(bus_device_function) {
            Some(page) if offset < PAGE_BYTES as u32 => {
                self.double_word(page * PAGE_BYTES + (offset as usize & !3))
            }
            _ => u32::MAX,
        }
    }

    fn write_u32(
        &self,
        bus_device_function: BusDeviceFunction,
        register: Register<u32>,
        value: u32,
    ) {
        let offset = register.offset();
        self.writes.borrow_mut().push((bus_device_function, offset));
        let Some(page) = page(bus_device_function) else {
            return;
        };
        if offset >= PAGE_BYTES as u32 {
            return;
        }
        let at = page * PAGE_BYTES + (offset as usize & !3);
        let writable = self.double_word(((page + 1) % PAGES) * PAGE_BYTES + (offset as usize & !3));
        let old = self.double_word(at);
        let mut stored = (old & !writable) | (value & writable);
        if offset & !3 == COMMAND_REGISTER.offset() {
            // The Status half clears a bit where a one is written, and keeps it where a zero is.
            stored = (stored & 0xffff) | (old & !(value & writable) & 0xffff_0000);
        }
        self.bytes.borrow_mut()[at..at + 4].copy_from_slice(&stored.to_le_bytes());
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((&first, data)) = data.split_first() else {
        return;
    };
    let ceiling = u16::from(first % BUSES as u8) + 1;
    let mut bytes = vec![0u8; PAGES * PAGE_BYTES];
    let length = data.len().min(bytes.len());
    bytes[..length].copy_from_slice(&data[..length]);
    let space = Space {
        bytes: RefCell::new(bytes),
        reads: Cell::new(0),
        buses_read: RefCell::new(HashSet::new()),
        writes: RefCell::new(Vec::new()),
    };

    let found: Vec<_> = walk(&space, SegmentGroup::ZERO, 0, ceiling)
        .unwrap()
        .collect();
    let mut seen = HashSet::new();
    for function in &found {
        let bus_device_function = function.bus_device_function();
        assert!(u16::from(bus_device_function.bus()) < ceiling);
        assert!(
            seen.insert(bus_device_function.enhanced_configuration_access_mechanism_offset()),
            "a function was reported twice"
        );
    }
    assert!(
        space
            .buses_read
            .borrow()
            .iter()
            .all(|&bus| u16::from(bus) < ceiling),
        "the walk read a bus at or above the ceiling"
    );

    for function in found {
        let bus_device_function = function.bus_device_function();
        let before = space.bytes.borrow().clone();
        space.writes.borrow_mut().clear();
        let slots: Vec<_> = read_base_address_registers(bus_device_function, &space)
            .unwrap()
            .collect();
        assert!(slots.len() <= 6);
        for (slot, answer) in slots.iter().enumerate() {
            assert_eq!(
                read_base_address_register(bus_device_function, &space, slot),
                *answer
            );
        }
        assert!(matches!(
            read_base_address_register(bus_device_function, &space, slots.len()),
            Err(BaseAddressRegisterError::SlotOutOfRange { slot, .. }) if slot == slots.len()
        ));
        for (b, o) in space.writes.borrow().iter() {
            assert_eq!(*b, bus_device_function);
            assert!(
                *o == COMMAND_REGISTER.offset()
                    || (BASE_ADDRESS_REGISTER_0.offset()..BASE_ADDRESS_REGISTER_0.offset() + 24)
                        .contains(o),
                "read_base_address_registers or read_base_address_register wrote outside the command dword and the BAR slots"
            );
        }
        assert!(
            *space.bytes.borrow() == before,
            "read_base_address_registers or read_base_address_register left a BAR changed"
        );
        for answer in &slots {
            let Ok(BaseAddressRegisterSlot::Sized(base_address_register)) = answer else {
                continue;
            };
            let least = match base_address_register.space() {
                BaseAddressRegisterSpace::Io => 4,
                _ => 16,
            };
            assert!(
                base_address_register.size_bytes().is_power_of_two()
                    && base_address_register.size_bytes() >= least
            );
            assert!(
                base_address_register
                    .base_physical_address()
                    .checked_add(base_address_register.size_bytes())
                    .is_some()
            );
        }

        space.reads.set(0);
        let capabilities = capability_entries(bus_device_function, &space)
            .unwrap()
            .count();
        assert!(capabilities <= 64);
        if let Some(capability) =
            message_signaled_interrupt_capability(bus_device_function, &space).unwrap()
        {
            let offset = capability.capability_offset();
            assert!(offset != 0 && offset % 4 == 0 && offset < PAGE_BYTES as u32);
        }
        if let Ok(Some(capability)) =
            message_signaled_interrupt_extended_capability(bus_device_function, &space)
        {
            let offset = capability.capability_offset();
            assert!(offset != 0 && offset % 4 == 0 && offset < PAGE_BYTES as u32);
            assert!((1..=2048).contains(&capability.table_entry_count()));
            assert!(
                capability.table_base_address_register_index() < 6
                    && capability.pending_bit_array_base_address_register_index() < 6
            );
        }
        // Each walk reads the status and the pointer, then at most 64 entries of at most five
        // dwords each.
        assert!(space.reads.get() <= 3 * (2 + 64 * 5));
    }
});
