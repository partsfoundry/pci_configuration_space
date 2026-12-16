//! The message-signaled interrupt capabilities: MSI and MSI-X decoded from the capability list.

use core::fmt;

use crate::{
    BusDeviceFunction, CAPABILITIES_POINTER_REGISTER, ConfigurationAccess, Register,
    STATUS_CAPABILITIES_LIST, STATUS_REGISTER, SegmentGroup, SegmentGroupError, ensure_served,
    read, write,
};

/// The most entries of a capability list any walk in this crate follows. A list is a linked list
/// the function supplies, so a cycle or a very long chain must end the walk rather than hang the
/// caller that is enumerating hardware nobody has vetted. A conforming list fits: capabilities are
/// at least four bytes and live in the 192 bytes above the standard header, so it has at most 48
/// entries.
pub(crate) const CAPABILITY_HOPS: usize = 64;

/// **The one walk of a function's capability list** (PCI Local Bus Specification 3.0, section 6.7),
/// which [`message_signaled_interrupt_capability`] and [`message_signaled_interrupt_extended_capability`] share, and [`walk`] reads for the one
/// capability it needs, so a single bound covers them. [`capability_entries`](crate::capability_entries) is the same walk as
/// an iterator, and its proof covers the bound.
///
/// Status bit 4 says a list exists, the pointer at [`CAPABILITIES_POINTER_REGISTER`] gives the first
/// entry, and each entry starts `{capability_id: u8, next: u8, ...}` with the pointer's low two bits
/// reserved. `visit` gets the entry's offset (nonzero, a multiple of four), its first dword and
/// the access for the rest of the entry; it returns `Some` to stop with that answer. At most
/// [`CAPABILITY_HOPS`] entries are visited, so a cycle ends the walk.
fn capabilities<A: ConfigurationAccess + ?Sized, T>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
    mut visit: impl FnMut(u32, u32, &mut A) -> Option<T>,
) -> Option<T> {
    if read(bus_device_function, access, STATUS_REGISTER) & STATUS_CAPABILITIES_LIST == 0 {
        return None;
    }
    let mut at = u32::from(read(bus_device_function, access, CAPABILITIES_POINTER_REGISTER) & 0xfc);
    for _ in 0..CAPABILITY_HOPS {
        if at == 0 {
            return None;
        }
        let head = access.read_u32(bus_device_function, Register::new(at));
        if let Some(answer) = visit(at, head, access) {
            return Some(answer);
        }
        at = (head >> 8) & 0xfc;
    }
    None
}

/// The PCI Express capability id (PCI Express Base Specification, section 7.5.3.1).
const CAPABILITY_ID_PCI_EXPRESS: u8 = 0x10;

/// The Device Control 2 register's offset in the PCI Express capability (PCI Express Base
/// Specification, section 7.5.3.16). A version 1 capability has no such register.
const PCI_EXPRESS_DEVICE_CONTROL_2: u32 = 0x28;

/// Device Control 2 bit 5, Alternative Routing-ID Interpretation Forwarding Enable.
const ARI_FORWARDING_ENABLE: u32 = 1 << 5;

/// Whether the bus behind `bridge` can hold device 0 alone: its PCI Express capability says it is a
/// root port (4), a switch's downstream port (6) or a PCI-to-PCI-Express bridge (8), and
/// Alternative Routing-ID Interpretation forwarding is off. A bridge with no such capability is a
/// conventional one, with 32 devices behind it.
pub(crate) fn leads_to_one_device<A: ConfigurationAccess + ?Sized>(
    bridge: BusDeviceFunction,
    access: &mut A,
) -> bool {
    capabilities(bridge, access, |at, head, access| {
        ((head & 0xff) as u8 == CAPABILITY_ID_PCI_EXPRESS).then(|| {
            let is_downstream_port = matches!((head >> 20) & 0xf, 4 | 6 | 8);
            let version = (head >> 16) & 0xf;
            let is_ari_forwarding = version >= 2
                && access.read_u32(bridge, Register::new(at + PCI_EXPRESS_DEVICE_CONTROL_2))
                    & ARI_FORWARDING_ENABLE
                    != 0;
            is_downstream_port && !is_ari_forwarding
        })
    })
    .unwrap_or(false)
}

/// A function has six base address registers, so an index read from a capability names one of
/// 0 to 5.
const BASE_ADDRESS_REGISTER_SLOTS: u8 = 6;

/// A function's **MSI-X capability**, decoded (PCI Local Bus Specification 3.0, section 6.8.2).
/// Where its vector table lives, as a (BAR index, byte offset into that BAR) pair, how many
/// entries it has, and where the capability itself sits in config space so a caller can write its
/// Message Control word.
///
/// **Why this and not MSI.** MSI (capability 0x05) puts its address and data in config space and
/// gives a function one contiguous block of vectors; MSI-X puts them in a table in a BAR, one
/// independently maskable entry per vector. Neither consults a board-specific interrupt routing
/// table, because the *function* is told where to deliver, so a host without such a table can use
/// either. What sets MSI-X apart is the table: each vector has its own address, data and mask bit,
/// in memory a caller maps rather than in configuration space.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "message signaled interrupt extended")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(alias = "MsixCapability")]
#[doc(alias = "MSI-X")]
pub struct MessageSignaledInterruptExtendedCapability {
    pub(crate) capability_offset: u32,
    pub(crate) table_entry_count: u16,
    /// The base address register index the vector table lives in
    /// (`table_base_address_register_index`, PCI Local Bus Specification 3.0, section 6.8.2.1).
    #[doc(alias = "table_bar")]
    pub(crate) table_base_address_register_index: u8,
    pub(crate) table_offset: u32,
    /// The base address register index the pending bit array lives in
    /// (`pending_bit_array_base_address_register_index`, PCI Local Bus Specification 3.0, section
    /// 6.8.2.1).
    #[doc(alias = "pending_bit_array_bar")]
    pub(crate) pending_bit_array_base_address_register_index: u8,
    pub(crate) pending_bit_array_offset: u32,
}

impl MessageSignaledInterruptExtendedCapability {
    /// Where the capability structure starts in config space: nonzero, a multiple of four.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn capability_offset(&self) -> u32 {
        self.capability_offset
    }

    /// How many table entries the function has. At least 1, at most 2048, by the field's own
    /// encoding (it holds the count minus one in eleven bits).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "table_entries")]
    #[must_use]
    pub const fn table_entry_count(&self) -> u16 {
        self.table_entry_count
    }

    /// **Which base address register the vector table lives in** (`table_base_address_register_index`,
    /// PCI Local Bus Specification 3.0, section 6.8.2.1): the index, 0 to 5.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "table_bar")]
    #[must_use]
    pub const fn table_base_address_register_index(&self) -> u8 {
        self.table_base_address_register_index
    }

    /// The table's byte offset into that BAR. Eight-byte aligned by the field's encoding.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn table_offset(&self) -> u32 {
        self.table_offset
    }

    /// **Which base address register the pending bit array lives in**
    /// (`pending_bit_array_base_address_register_index`, PCI Local Bus Specification 3.0, section
    /// 6.8.2.1): the index, 0 to 5. Often the table's, sometimes not.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "pending_bit_array_bar")]
    #[must_use]
    pub const fn pending_bit_array_base_address_register_index(&self) -> u8 {
        self.pending_bit_array_base_address_register_index
    }

    /// The pending bit array's byte offset into that BAR. A driver that maps the page this sits on
    /// cannot aim an interrupt, but a caller may still deny the page, because the rule "never the
    /// pages the interrupt message lives on" is easier to check whole.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn pending_bit_array_offset(&self) -> u32 {
        self.pending_bit_array_offset
    }

    /// **The capability's Message Control register** (PCI Local Bus Specification 3.0, section
    /// 6.8.2.3): the word two bytes past the capability's start, the upper half of its first dword.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn message_control_register(&self) -> Register<u16> {
        message_control_register(self.capability_offset)
    }

    /// **The capability's Message Control word**: [`MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENABLE`], [`MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK`] and the table size.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub fn message_control<A: ConfigurationAccess + ?Sized>(
        &self,
        function: BusDeviceFunction,
        access: &mut A,
    ) -> u16 {
        read(function, access, self.message_control_register())
    }

    /// **Write the capability's Message Control word.** A host that derives the word write from
    /// dword access writes the capability's identifier and next pointer back as it read them;
    /// both are read-only, so the write-back changes nothing.
    /// Name: ratified 2026-12-16 (UTC).
    pub fn write_message_control<A: ConfigurationAccess + ?Sized>(
        &self,
        function: BusDeviceFunction,
        access: &mut A,
        control: u16,
    ) {
        write(function, access, self.message_control_register(), control);
    }
}

/// The Message Control word of the MSI or MSI-X capability at `capability_offset`: the upper half
/// of its first dword, two bytes past the capability's start.
const fn message_control_register(capability_offset: u32) -> Register<u16> {
    Register::new(capability_offset + 2)
}

/// **Why [`message_signaled_interrupt_extended_capability`] refused the capability it found.** `offset` is where the capability
/// starts in configuration space.
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[doc(alias = "MsixCapabilityError")]
pub enum MessageSignaledInterruptExtendedCapabilityError {
    /// **The table's base address register index is above 5** (`TableBaseAddressRegisterOutOfRange`,
    /// PCI Local Bus Specification 3.0, section 6.8.2.1), so it names no base address register.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    #[doc(alias = "TableBarOutOfRange")]
    TableBaseAddressRegisterOutOfRange {
        /// Where the capability starts in configuration space.
        /// Name: ratified 2026-12-16 (UTC).
        offset: u32,
        /// The index the capability states.
        /// Name: ratified 2026-12-16 (UTC).
        #[doc(alias = "bar")]
        index: u8,
    },
    /// **The pending bit array's base address register index is above 5**
    /// (`PendingBitArrayBaseAddressRegisterOutOfRange`, PCI Local Bus Specification 3.0, section
    /// 6.8.2.1), so it names no base address register.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    #[doc(alias = "PendingBitArrayBarOutOfRange")]
    PendingBitArrayBaseAddressRegisterOutOfRange {
        /// Where the capability starts in configuration space.
        /// Name: ratified 2026-12-16 (UTC).
        offset: u32,
        /// The index the capability states.
        /// Name: ratified 2026-12-16 (UTC).
        #[doc(alias = "bar")]
        index: u8,
    },
    /// The address names one segment group and the access is a window into another, so the list
    /// was not walked: [`SegmentGroupError::NotServed`] in this function's vocabulary. A caller
    /// sees it when it built the address for one ECAM window and passed the access for another.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    NotServed {
        /// The segment group the address named.
        /// Name: ratified 2026-12-16 (UTC).
        named: SegmentGroup,
        /// The segment group the access is a window into.
        /// Name: ratified 2026-12-16 (UTC).
        served: SegmentGroup,
    },
}

impl MessageSignaledInterruptExtendedCapabilityError {
    /// The same refusal, in this enum's vocabulary.
    fn not_served(refusal: SegmentGroupError) -> Self {
        let SegmentGroupError::NotServed { named, served } = refusal;
        MessageSignaledInterruptExtendedCapabilityError::NotServed { named, served }
    }
}

impl fmt::Display for MessageSignaledInterruptExtendedCapabilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            MessageSignaledInterruptExtendedCapabilityError::TableBaseAddressRegisterOutOfRange { offset, index } => write!(
                f,
                "MSI-X capability at {offset:#x} puts its table in base address register {index}, which does not exist"
            ),
            MessageSignaledInterruptExtendedCapabilityError::PendingBitArrayBaseAddressRegisterOutOfRange { offset, index } => write!(
                f,
                "MSI-X capability at {offset:#x} puts its pending bit array in base address register {index}, which does not exist"
            ),
            MessageSignaledInterruptExtendedCapabilityError::NotServed { named, served } => write!(
                f,
                "segment group {} is not the one this access serves, segment group {}",
                named.get(),
                served.get()
            ),
        }
    }
}

impl core::error::Error for MessageSignaledInterruptExtendedCapabilityError {}

/// The MSI-X capability id in a config-space capability list (PCI Local Bus Specification 3.0,
/// section 6.8.2).
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "CAPABILITY_ID_MSIX")]
pub const CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT_EXTENDED: u8 = 0x11;

/// The MSI capability id in a config-space capability list (PCI Local Bus Specification 3.0,
/// section 6.8.1).
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "CAPABILITY_ID_MSI")]
pub const CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT: u8 = 0x05;

/// MSI Message Control bit 0: **MSI Enable** (PCI Local Bus Specification 3.0, section 6.8.1.3).
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "MSI_ENABLE")]
pub const MESSAGE_SIGNALED_INTERRUPT_ENABLE: u16 = 1 << 0;

/// MSI Message Control bit 7: the function takes a 64-bit message address, which moves the data
/// register from offset 8 to offset 12 (PCI Local Bus Specification 3.0, section 6.8.1.3).
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "MSI_64_BIT")]
pub const MESSAGE_SIGNALED_INTERRUPT_64_BIT: u16 = 1 << 7;

/// A function's **MSI capability** (PCI Local Bus Specification 3.0, section 6.8.1), decoded:
/// where it is, and where its message data register sits, which depends on whether the address is
/// 64-bit.
///
/// **Why this exists beside [`MessageSignaledInterruptExtendedCapability`]:** some functions have MSI and no MSI-X; one that
/// made it matter is the xHCI controller of an Intel chipset. MSI keeps its address and data in
/// config space rather than in a BAR, so a driver that maps every page of its BAR still cannot
/// reach them.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "message signaled interrupt")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(alias = "MsiCapability")]
#[doc(alias = "MSI")]
pub struct MessageSignaledInterruptCapability {
    pub(crate) capability_offset: u32,
    pub(crate) is_64_bit: bool,
}

impl MessageSignaledInterruptCapability {
    /// Where the capability starts in config space: nonzero, a multiple of four.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn capability_offset(&self) -> u32 {
        self.capability_offset
    }

    /// Whether the message address is 64 bits.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn is_64_bit(&self) -> bool {
        self.is_64_bit
    }

    /// (`message_address_low`, PCI Local Bus Specification 3.0, section 6.8.1.4) The Message
    /// Address register's low dword, four bytes past the capability's start.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "Message Address")]
    #[must_use]
    pub const fn message_address_low(&self) -> Register<u32> {
        Register::new(self.capability_offset + 4)
    }

    /// **The Message Upper Address register** (`message_address_high`, PCI Local Bus Specification
    /// 3.0, section 6.8.1.5), which this crate titles so to keep the low/high pair legible
    /// together: eight bytes past the capability's start, or `None` for a capability whose address
    /// is 32 bits and so has no such register. FreeBSD's `PCIR_MSI_ADDR_HIGH` and OpenBSD's
    /// `PCI_MSI_MAU32` name the same offset.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "Message Upper Address")]
    #[must_use]
    pub const fn message_address_high(&self) -> Option<Register<u32>> {
        if self.is_64_bit {
            Some(Register::new(self.capability_offset + 8))
        } else {
            None
        }
    }

    /// The Message Data register, a word: 8 past the capability for a 32-bit address, 12 for a
    /// 64-bit one (section 6.8.1.6). The register, not the data it holds. FreeBSD and Linux write
    /// it as a word; the word above it is the Extended Message Data of later revisions, which this
    /// crate does not decode.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "Message Data")]
    #[must_use]
    pub const fn message_data_register(&self) -> Register<u16> {
        Register::new(self.capability_offset + if self.is_64_bit { 12 } else { 8 })
    }

    /// **The capability's Message Control register** (PCI Local Bus Specification 3.0, section
    /// 6.8.1.3): the word two bytes past the capability's start, the upper half of its first dword.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn message_control_register(&self) -> Register<u16> {
        message_control_register(self.capability_offset)
    }

    /// **The capability's Message Control word**: [`MESSAGE_SIGNALED_INTERRUPT_ENABLE`], [`MESSAGE_SIGNALED_INTERRUPT_64_BIT`] and the vector counts.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub fn message_control<A: ConfigurationAccess + ?Sized>(
        &self,
        function: BusDeviceFunction,
        access: &mut A,
    ) -> u16 {
        read(function, access, self.message_control_register())
    }

    /// **Write the capability's Message Control word.** A host that derives the word write from
    /// dword access writes the capability's identifier and next pointer back as it read them;
    /// both are read-only, so the write-back changes nothing.
    /// Name: ratified 2026-12-16 (UTC).
    pub fn write_message_control<A: ConfigurationAccess + ?Sized>(
        &self,
        function: BusDeviceFunction,
        access: &mut A,
        control: u16,
    ) {
        write(function, access, self.message_control_register(), control);
    }
}

/// Find the **MSI capability** of `bus_device_function`: `Ok(None)` when the function has none.
/// The same bounded walk as [`message_signaled_interrupt_extended_capability`] and [`capability_entries`](crate::capability_entries): at most 64 entries, so
/// a cycle in the list ends the walk, and an offset that is a multiple of four, since the list's
/// pointers drop their low two bits.
///
/// # Errors
///
/// [`SegmentGroupError::NotServed`] when the address is in a segment group the access does not
/// serve, before the list is walked.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, message_signaled_interrupt_capability};
///
/// struct Words(&'static [(u32, u32)]);
/// impl ConfigurationAccess for Words {
///     fn read_u32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         self.0.iter().find(|(at, _)| *at == register.offset()).map_or(0, |(_, word)| *word)
///     }
///     fn write_u32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// // Status: a capability list exists. The list holds one entry at 0x40: identifier 0x05 (MSI)
/// // whose message control has the 64-bit address bit (bit 7) set.
/// let mut function = Words(&[(0x04, 1 << 20), (0x34, 0x40), (0x40, 0x0080_0005)]);
/// let msi = message_signaled_interrupt_capability(BusDeviceFunction::new(0, 2, 0).unwrap(), &mut function)
///     .unwrap()
///     .unwrap();
/// assert_eq!(msi.capability_offset(), 0x40);
/// assert!(msi.is_64_bit());
/// assert_eq!(msi.message_address_high().map(Register::offset), Some(0x48));
/// ```
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "msi_capability")]
pub fn message_signaled_interrupt_capability<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
) -> Result<Option<MessageSignaledInterruptCapability>, SegmentGroupError> {
    ensure_served(bus_device_function.segment_group(), access)?;
    Ok(capabilities(bus_device_function, access, |at, head, _| {
        ((head & 0xff) as u8 == CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT).then(|| {
            let control = (head >> 16) as u16;
            MessageSignaledInterruptCapability {
                capability_offset: at,
                is_64_bit: control & MESSAGE_SIGNALED_INTERRUPT_64_BIT != 0,
            }
        })
    }))
}

/// Message Control bit 15: **MSI-X Enable** (PCI Local Bus Specification 3.0, section 6.8.2.3).
/// Until it is set the function delivers its legacy interrupt pins.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "MSIX_ENABLE")]
pub const MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENABLE: u16 = 1 << 15;

/// Message Control bit 14: **Function Mask** (section 6.8.2.3). Set, every vector is masked
/// whatever its own per-entry control bit says. It is set at reset on some parts, so a driver
/// clears it explicitly.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "MSIX_FUNCTION_MASK")]
pub const MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK: u16 = 1 << 14;

/// How many bytes one MSI-X table entry occupies: message address (64 bits), message data (32),
/// vector control (32) (PCI Local Bus Specification 3.0, section 6.8.2.7). Fixed by the
/// specification, not by the function.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "MSIX_ENTRY_BYTES")]
pub const MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES: u64 = 16;

/// Vector control bit 0: this entry is masked (PCI Local Bus Specification 3.0, section 6.8.2.9).
/// An entry powers on masked, so unmasking is a deliberate act.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "MSIX_ENTRY_MASKED")]
pub const MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED: u32 = 1;

/// Find the **MSI-X capability** of `bus_device_function`: `Ok(None)` if the function has none.
/// Same walk as [`capability_entries`](crate::capability_entries), and bounded the same way (64 hops), for the same reason: the
/// list is a function-supplied linked list, so a broken or hostile function must terminate the walk
/// rather than hang the caller that is enumerating it.
///
/// # Errors
///
/// [`MessageSignaledInterruptExtendedCapabilityError::NotServed`] when the address is in a segment group the access does not
/// serve, before the list is walked; [`MessageSignaledInterruptExtendedCapabilityError`] when the first MSI-X capability on
/// the list puts its table or its pending bit array in a base address register above 5. The walk
/// stops at that capability.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, message_signaled_interrupt_extended_capability};
///
/// struct Words(&'static [(u32, u32)]);
/// impl ConfigurationAccess for Words {
///     fn read_u32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         self.0.iter().find(|(at, _)| *at == register.offset()).map_or(0, |(_, word)| *word)
///     }
///     fn write_u32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// // One entry at 0x40: identifier 0x11 (MSI-X), a table of 4 entries (the field holds the count
/// // minus one) in BAR 1 at offset 0x2000, and the pending bit array in BAR 1 at offset 0x3000.
/// let mut function = Words(&[
///     (0x04, 1 << 20),
///     (0x34, 0x40),
///     (0x40, 0x0003_0011),
///     (0x44, 0x2001),
///     (0x48, 0x3001),
/// ]);
/// let msix = message_signaled_interrupt_extended_capability(BusDeviceFunction::new(0, 2, 0).unwrap(), &mut function)
///     .unwrap()
///     .unwrap();
/// assert_eq!((msix.table_entry_count(), msix.table_base_address_register_index(), msix.table_offset()), (4, 1, 0x2000));
/// ```
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "msix_capability")]
pub fn message_signaled_interrupt_extended_capability<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
) -> Result<
    Option<MessageSignaledInterruptExtendedCapability>,
    MessageSignaledInterruptExtendedCapabilityError,
> {
    ensure_served(bus_device_function.segment_group(), access)
        .map_err(MessageSignaledInterruptExtendedCapabilityError::not_served)?;
    capabilities(bus_device_function, access, |at, head, access| {
        ((head & 0xff) as u8 == CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT_EXTENDED).then(|| {
            let control = (head >> 16) as u16;
            let table = access.read_u32(bus_device_function, Register::new(at + 4));
            let pending = access.read_u32(bus_device_function, Register::new(at + 8));
            let (table_index, pending_index) = ((table & 0x7) as u8, (pending & 0x7) as u8);
            if table_index >= BASE_ADDRESS_REGISTER_SLOTS {
                return Err(MessageSignaledInterruptExtendedCapabilityError::TableBaseAddressRegisterOutOfRange {
                    offset: at,
                    index: table_index,
                });
            }
            if pending_index >= BASE_ADDRESS_REGISTER_SLOTS {
                return Err(MessageSignaledInterruptExtendedCapabilityError::PendingBitArrayBaseAddressRegisterOutOfRange {
                    offset: at,
                    index: pending_index,
                });
            }
            Ok(MessageSignaledInterruptExtendedCapability {
                capability_offset: at,
                // Bits 10:0 hold the count MINUS ONE, so a one-entry table reads as zero and the
                // maximum 2048-entry table reads as 0x7ff. Reading it as the count itself gives a
                // table one short of the truth on every function, and zero entries on a function that
                // has one, which is the shape of failure that looks like "no MSI-X here".
                table_entry_count: (control & 0x7ff) + 1,
                table_base_address_register_index: table_index,
                table_offset: table & !0x7,
                pending_bit_array_base_address_register_index: pending_index,
                pending_bit_array_offset: pending & !0x7,
            })
        })
    })
    .transpose()
}
