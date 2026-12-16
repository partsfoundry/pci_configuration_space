//! A simulated configuration space, for a program that drives this crate to test against.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::{vec, vec::Vec};

use crate::{
    BASE_ADDRESS_REGISTER_0, BUS_NUMBERS_REGISTER, BusDeviceFunction,
    CAPABILITIES_POINTER_REGISTER, COMMAND_REGISTER, ConfigurationAccess, HEADER_TYPE_BRIDGE,
    Register, SegmentGroup, VENDOR_ID_REGISTER,
};

const DOUBLE_WORDS: usize = 1024;

/// The Status register's capability list bit, bit 4 of its half of the command dword.
const STATUS_CAPABILITIES_LIST_DOUBLE_WORD_BIT: u32 = 1 << (16 + 4);

/// The first byte after the standard header, where the conventional capability list starts.
const CAPABILITY_LIST_START: u32 = 0x40;

/// Where the conventional list ends and the extended list starts.
const EXTENDED_LIST_START: u32 = 0x100;

/// The Command register bits a simulated function lets software write: bits 0 to 10.
const COMMAND_WRITABLE_MASK: u32 = 0x0000_07ff;

/// One function's 4 KiB, as dwords, with the bits software may write.
struct Page {
    value: [u32; DOUBLE_WORDS],
    writable: [u32; DOUBLE_WORDS],
    /// The offset of the last conventional capability, or 0 for none.
    last_capability: u32,
    /// The offset of the last extended capability, or 0 for none.
    last_extended_capability: u32,
    /// The next free byte of each list.
    next_capability: u32,
    next_extended_capability: u32,
}

impl Page {
    fn new() -> Page {
        Page {
            value: [0; DOUBLE_WORDS],
            writable: [0; DOUBLE_WORDS],
            last_capability: 0,
            last_extended_capability: 0,
            next_capability: CAPABILITY_LIST_START,
            next_extended_capability: EXTENDED_LIST_START,
        }
    }

    fn set(&mut self, register: Register<u32>, value: u32, writable_mask: u32) {
        let index = register.offset() as usize / 4;
        self.value[index] = value;
        self.writable[index] = writable_mask;
    }
}

/// **A configuration space that answers as hardware does**, for a test of a program that uses this
/// crate: a bus walk, a base address register probe, a capability list. Build one function at a
/// time, then hand it to the crate's functions as the [`ConfigurationAccess`].
///
/// A function nobody added reads `0xffff_ffff` and ignores writes, as an empty slot does. A
/// function that was added reads what the builder set and keeps a write only in the bits its
/// writable mask names, so a base address register added with [`add_memory_base_address_register_32`] reads back its
/// size mask after a write of all ones, which is how [`read_base_address_registers`](crate::read_base_address_registers) sizes it.
/// Status bits that clear on a write of one are not simulated.
///
/// The builder's methods that take a slot or a list position panic on a value no function can hold,
/// since a test that builds one has a mistake to fix and no input to refuse.
///
/// [`add_memory_base_address_register_32`]: SimulatedConfigurationSpace::add_memory_base_address_register_32
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, SegmentGroup, SimulatedConfigurationSpace, walk};
///
/// let mut space = SimulatedConfigurationSpace::new();
/// let function = BusDeviceFunction::new(0, 1, 0).unwrap();
/// space.add_function(function, 0x1af4, 0x1042);
///
/// let found: Vec<_> = walk(&space, SegmentGroup::ZERO, 0, 256)
///     .unwrap()
///     .collect();
/// assert_eq!(found.len(), 1);
/// ```
/// Name: ratified 2026-12-16 (UTC).
#[derive(Default)]
pub struct SimulatedConfigurationSpace {
    pages: Mutex<BTreeMap<BusDeviceFunction, Page>>,
    /// The segment group this space is a window into, which the walks compare an address with.
    segment_group: SegmentGroup,
}

impl SimulatedConfigurationSpace {
    /// A space with no function in it, and a window into segment group 0: every read is
    /// `0xffff_ffff`.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub fn new() -> SimulatedConfigurationSpace {
        SimulatedConfigurationSpace::default()
    }

    /// **Make this the window into `segment_group`**, so a test can drive a multi-segment machine: with
    /// segment group 1 the space refuses an address in any other, as hardware does, and its
    /// functions are the ones added at segment group 1.
    /// Name: ratified 2026-12-16 (UTC).
    pub fn set_segment_group(&mut self, segment_group: SegmentGroup) -> &mut Self {
        self.segment_group = segment_group;
        self
    }

    fn page(&mut self, function: BusDeviceFunction) -> &mut Page {
        self.pages
            .get_mut()
            .unwrap()
            .entry(function)
            .or_insert_with(Page::new)
    }

    /// **Add an endpoint**: header type 0, the vendor and device identifiers read-only, and the
    /// Command register's low eleven bits writable. Replaces a function already at that address.
    /// Name: ratified 2026-12-16 (UTC).
    pub fn add_function(
        &mut self,
        function: BusDeviceFunction,
        vendor_id: u16,
        device_id: u16,
    ) -> &mut Self {
        let mut page = Page::new();
        page.set(
            VENDOR_ID_REGISTER,
            (u32::from(device_id) << 16) | u32::from(vendor_id),
            0,
        );
        page.set(
            Register::new(COMMAND_REGISTER.offset()),
            0,
            COMMAND_WRITABLE_MASK,
        );
        self.pages.get_mut().unwrap().insert(function, page);
        self
    }

    /// **Add a PCI-to-PCI bridge** with the three bus numbers of its secondary side. Header type
    /// 1; the bus numbers are writable, as firmware writes them.
    /// Name: ratified 2026-12-16 (UTC).
    pub fn add_bridge(
        &mut self,
        function: BusDeviceFunction,
        vendor_id: u16,
        device_id: u16,
        primary_bus: u8,
        secondary_bus: u8,
        subordinate_bus: u8,
    ) -> &mut Self {
        self.add_function(function, vendor_id, device_id);
        let page = self.page(function);
        page.set(Register::new(0x0c), u32::from(HEADER_TYPE_BRIDGE) << 16, 0);
        page.set(
            BUS_NUMBERS_REGISTER,
            u32::from(primary_bus)
                | (u32::from(secondary_bus) << 8)
                | (u32::from(subordinate_bus) << 16),
            0x00ff_ffff,
        );
        self
    }

    /// **Set the header-type byte** at offset `0x0e`: bit 7 marks a multifunction device and the
    /// low bits pick the header layout. Creates the function when none was added.
    /// Name: ratified 2026-12-16 (UTC).
    pub fn set_header_type(&mut self, function: BusDeviceFunction, header_type: u8) -> &mut Self {
        let page = self.page(function);
        let index = 0x0c / 4;
        page.value[index] = (page.value[index] & !(0xff << 16)) | (u32::from(header_type) << 16);
        self
    }

    /// **Set one dword and the bits software may write in it.** Creates the function, with zeros
    /// everywhere else, when none was added at that address.
    /// Name: ratified 2026-12-16 (UTC).
    pub fn set_register(
        &mut self,
        function: BusDeviceFunction,
        register: Register<u32>,
        value: u32,
        writable_mask: u32,
    ) -> &mut Self {
        self.page(function).set(register, value, writable_mask);
        self
    }

    /// **Add a 32-bit memory base address register** (`add_memory_base_address_register_32`, PCI
    /// Local Bus Specification 3.0, section 6.2.5.1) in slot `slot` (0 to 5), assigned at
    /// `base_physical_address`, decoding `size_bytes`. The bits below the size are read-only, so a
    /// write of all ones reads back as the size mask.
    ///
    /// # Panics
    ///
    /// When `slot` is above 5, or `size_bytes` is not a power of two of at least 16 that fits 32
    /// bits.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "add_memory_bar_32")]
    pub fn add_memory_base_address_register_32(
        &mut self,
        function: BusDeviceFunction,
        slot: u8,
        base_physical_address: u32,
        size_bytes: u32,
    ) -> &mut Self {
        assert!(slot < 6, "a function has six base address registers");
        assert!(
            size_bytes.is_power_of_two() && size_bytes >= 16,
            "a memory base address register decodes a power of two of at least 16 bytes"
        );
        let register = Register::new(BASE_ADDRESS_REGISTER_0.offset() + 4 * u32::from(slot));
        let mask = !(size_bytes - 1);
        self.page(function)
            .set(register, base_physical_address & mask, mask);
        self
    }

    /// **Add a 64-bit memory base address register** (`add_memory_base_address_register_64`, PCI
    /// Local Bus Specification 3.0, section 6.2.5.1) in slots `slot` and `slot + 1`.
    ///
    /// # Panics
    ///
    /// When `slot` is above 4, or `size_bytes` is not a power of two of at least 16.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "add_memory_bar_64")]
    pub fn add_memory_base_address_register_64(
        &mut self,
        function: BusDeviceFunction,
        slot: u8,
        base_physical_address: u64,
        size_bytes: u64,
    ) -> &mut Self {
        assert!(slot < 5, "a 64-bit register takes two of the six slots");
        assert!(
            size_bytes.is_power_of_two() && size_bytes >= 16,
            "a memory base address register decodes a power of two of at least 16 bytes"
        );
        let low = Register::new(BASE_ADDRESS_REGISTER_0.offset() + 4 * u32::from(slot));
        let high = Register::new(low.offset() + 4);
        let mask = !(size_bytes - 1);
        let base = base_physical_address & mask;
        let page = self.page(function);
        page.set(low, (base as u32) | 0b100, mask as u32 & !0xf);
        page.set(high, (base >> 32) as u32, (mask >> 32) as u32);
        self
    }

    /// **Append a capability to the conventional list** and return its offset. `body` is the
    /// capability's bytes after its identifier and next pointer, so its first byte is at offset 2.
    /// The capability's bytes are read-only; change one with
    /// [`set_register`](Self::set_register).
    ///
    /// # Panics
    ///
    /// When the capability would end past `0xff`.
    /// Name: ratified 2026-12-16 (UTC).
    pub fn add_capability(&mut self, function: BusDeviceFunction, id: u8, body: &[u8]) -> u32 {
        let page = self.page(function);
        let at = page.next_capability;
        let length = (2 + body.len() as u32).next_multiple_of(4);
        assert!(
            at + length <= EXTENDED_LIST_START,
            "the capability list ends at 0xff"
        );
        let mut bytes = vec![0u8; length as usize];
        bytes[0] = id;
        bytes[2..2 + body.len()].copy_from_slice(body);
        store_bytes(page, at, &bytes);
        if page.last_capability == 0 {
            page.value[COMMAND_REGISTER.offset() as usize / 4] |=
                STATUS_CAPABILITIES_LIST_DOUBLE_WORD_BIT;
            let pointer = CAPABILITIES_POINTER_REGISTER.offset() as usize / 4;
            page.value[pointer] = (page.value[pointer] & !0xff) | at;
        } else {
            let previous = page.last_capability as usize / 4;
            page.value[previous] = (page.value[previous] & !0xff00) | (at << 8);
        }
        page.last_capability = at;
        page.next_capability = at + length;
        at
    }

    /// **Append a capability to the extended list** and return its offset. `body` is the
    /// capability's bytes after its first dword. The entry's bytes are read-only.
    ///
    /// # Panics
    ///
    /// When the capability would end past `0xfff`.
    /// Name: ratified 2026-12-16 (UTC).
    pub fn add_extended_capability(
        &mut self,
        function: BusDeviceFunction,
        id: u16,
        version: u8,
        body: &[u8],
    ) -> u32 {
        let page = self.page(function);
        let at = page.next_extended_capability;
        let length = (4 + body.len() as u32).next_multiple_of(4);
        assert!(at + length <= 4096, "the extended list ends at 0xfff");
        let mut bytes = vec![0u8; length as usize];
        bytes[4..4 + body.len()].copy_from_slice(body);
        store_bytes(page, at, &bytes);
        let head = u32::from(id) | (u32::from(version & 0xf) << 16);
        page.value[at as usize / 4] = head;
        if page.last_extended_capability != 0 {
            let previous = page.last_extended_capability as usize / 4;
            page.value[previous] = (page.value[previous] & 0x000f_ffff) | (at << 20);
        }
        page.last_extended_capability = at;
        page.next_extended_capability = at + length;
        at
    }
}

/// Store `bytes` (a multiple of four) at the dword-aligned `at`, read-only.
fn store_bytes(page: &mut Page, at: u32, bytes: &[u8]) {
    for (index, chunk) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let double_word = at as usize / 4 + index;
        page.value[double_word] = u32::from_le_bytes(*chunk);
        page.writable[double_word] = 0;
    }
}

impl ConfigurationAccess for SimulatedConfigurationSpace {
    fn segment_group(&self) -> SegmentGroup {
        self.segment_group
    }

    fn read_u32(&self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
        let pages = self.pages.lock().unwrap();
        match pages.get(&function) {
            Some(page) => page.value[register.offset() as usize / 4],
            None => u32::MAX,
        }
    }

    fn write_u32(&self, function: BusDeviceFunction, register: Register<u32>, value: u32) {
        let mut pages = self.pages.lock().unwrap();
        if let Some(page) = pages.get_mut(&function) {
            let index = register.offset() as usize / 4;
            let mask = page.writable[index];
            page.value[index] = (page.value[index] & !mask) | (value & mask);
        }
    }
}

impl core::fmt::Debug for SimulatedConfigurationSpace {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let pages = self.pages.lock().unwrap();
        f.debug_struct("SimulatedConfigurationSpace")
            .field("functions", &pages.keys().collect::<Vec<_>>())
            .finish()
    }
}
