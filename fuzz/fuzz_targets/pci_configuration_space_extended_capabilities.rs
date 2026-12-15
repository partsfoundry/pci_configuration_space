//! Fuzz the extended capability walk over an arbitrary 4 KiB configuration space.
//!
//! The input is the bytes of one function's configuration space from offset 0, padded with zeros
//! to 4096. The walk must not panic, must yield at most 480 entries, and every entry must sit at a
//! dword-aligned offset from `0x100` to `0xffc`, whose first dword the entry reports as read.

#![no_main]

use libfuzzer_sys::fuzz_target;
use pci_configuration_space::{
    BusDeviceFunction, ConfigurationAccess, Register, extended_capability_entries,
};

struct Space(Vec<u8>);

impl ConfigurationAccess for Space {
    fn read32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
        let at = register.offset() as usize;
        u32::from_le_bytes(self.0[at..at + 4].try_into().unwrap())
    }
    fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
}

fuzz_target!(|data: &[u8]| {
    let mut bytes = data.to_vec();
    bytes.resize(4096, 0);
    let mut space = Space(bytes);
    let function = BusDeviceFunction::new(0, 0, 0).unwrap();
    let entries: Vec<_> = extended_capability_entries(function, &mut space)
        .unwrap()
        .collect();
    assert!(entries.len() <= 480);
    for entry in entries {
        assert!(entry.offset() >= 0x100 && entry.offset() <= 0xffc && entry.offset() % 4 == 0);
        let at = entry.offset() as usize;
        let head = u32::from_le_bytes(space.0[at..at + 4].try_into().unwrap());
        assert_eq!(entry.first_dword(), head);
    }
});
