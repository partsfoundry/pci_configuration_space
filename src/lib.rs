//! PCI configuration space: the decode logic and the trait through which a caller writes an MSI-X table entry, while the memory-mapped input and output stay in the caller's implementation. It
//! addresses a function in the enhanced configuration access mechanism (ECAM) window, walks a
//! machine's buses for functions, sizes a function's base address registers, and decodes its
//! capability lists, all through one [`ConfigurationAccess`] the caller implements. A host
//! operating system implements it over volatile accessors into the mapped ECAM window and a test
//! implements it over an array, which is why the crate tests on a host in milliseconds. Every
//! register is a [`Register`], whose type carries its width, so a byte register cannot be read as
//! a dword and no offset is misaligned or past the function's 4 KiB.
//!
//! A function is addressed by bus, device and function number and has 4 KiB of configuration space
//! at `(bus << 20) | (device << 15) | (function << 12)` in the flat ECAM window (PCI Express Base
//! Specification, "Enhanced Configuration Access Mechanism"). Its first 64 bytes are the standard
//! header (PCI Local Bus Specification 3.0, section 6.1): the ids, the command and status
//! registers, the class code, the base address registers (BAR) that say where its register blocks
//! live, and the pointer to its capability list. Message-signaled interrupts (MSI and MSI-X) and
//! the vendor capabilities hang off that list; the crate decodes the first two and walks the rest.
//!
//! What the crate refuses to decode: a header of any type but 0 (an endpoint) and 1 (a PCI-to-PCI
//! bridge) has no BAR registers it knows, a 64-bit BAR in a header's last slot is refused, and a
//! BAR whose writable address bits are not contiguous is refused rather than sized. Every function
//! here is total: a device that answers every read with arbitrary bytes leaves the caller with a
//! bounded, well-formed answer, `None` or a refusal.
//!

//! **The crate sizes base address registers and does not program or assign them.** Sizing is the
//! all-ones probe: write all ones, read back the writable bits, restore the original value. A
//! caller that relocates a window on a machine whose firmware prepared nothing writes the
//! assignment itself, owning the placement: a free, properly aligned range inside every bridge
//! window in front of the function. That assignment belongs to a separate allocator crate, filed
//! as [partsfoundry/pci_configuration_space#61](https://github.com/partsfoundry/pci_configuration_space/issues/61),
//! that will own PCI bus resource allocation (windows, bus numbers and the bridge windows they sit
//! behind); this crate is its register layer.
//!
//! **The crate decodes the bridge windows, names their registers, and sizes and decodes the
//! expansion ROM base address register read-only with a probe that restores the ROM register and the
//! command word; it programs neither.** It decodes a type-1 header's I/O, memory and prefetchable
//! memory window base and limit registers read-only into [`BridgeIoWindow`], [`BridgeMemoryWindow`]
//! and [`BridgePrefetchableMemoryWindow`], and holds the ten window registers and the expansion ROM
//! base address register of each header layout as read-only constants. It adds no setter for a bridge window
//! or an expansion ROM address, and programming a bridge window or an expansion ROM address belongs to
//! the caller, through [`ConfigurationAccess`] and the register constants, keeping the ruling of
//! [partsfoundry/pci_configuration_space#47](https://github.com/partsfoundry/pci_configuration_space/issues/47).
//! The #61 allocator is a pure planner with no register access; whoever applies its plan writes the
//! registers through [`ConfigurationAccess`] and [`write()`](crate::write).
//!
//! **A machine may hold more than one segment group.** Each names its own ECAM window, and each
//! window numbers its buses from zero, so a function is its segment group together with its bus,
//! device and function, and [`BusDeviceFunction`] carries all four. One
//! [`ConfigurationAccess`] is a window into one segment group, which it states
//! ([`ConfigurationAccess::segment_group`]). A walk of a function in a segment group its access
//! does not serve is refused with [`SegmentGroupError`], which names both, before it reads
//! anything: a multi-segment machine hands a caller several windows that look alike, and a read
//! through the wrong one answers another function instead of failing.
//!
//! # Examples
//!
//! See [`walk`] for finding a function, [`read_base_address_registers`] for sizing its base address registers,
//! [`read`] for reading one register, and [`InterruptPin::swizzle`] for the legacy interrupt
//! swizzle.
//! Name: ratified 2026-12-16 (UTC).

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![doc = include_str!("../docs/address-conversion.md")]

// Compile the README's example as a documentation test, so it cannot drift from the code.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

// The same for the comparison page's example, which the README points at.
#[cfg(doctest)]
#[doc = include_str!("../docs/how-it-differs.md")]
struct HowItDiffersDoctests;

use core::fmt;

mod bridge;
mod capabilities;
mod capability_entries;
mod class_code;
mod expansion_rom;
mod extended;
mod msix_table;
mod register;
mod segment_group;
#[cfg(feature = "simulator")]
extern crate std;
#[cfg(feature = "simulator")]
mod simulator;

pub use bridge::{
    BRIDGE_IO_BASE_REGISTER, BRIDGE_IO_BASE_UPPER_16_BITS_REGISTER, BRIDGE_IO_LIMIT_REGISTER,
    BRIDGE_IO_LIMIT_UPPER_16_BITS_REGISTER, BRIDGE_MEMORY_BASE_REGISTER,
    BRIDGE_MEMORY_LIMIT_REGISTER, BRIDGE_PREFETCHABLE_MEMORY_BASE_REGISTER,
    BRIDGE_PREFETCHABLE_MEMORY_BASE_UPPER_32_BITS_REGISTER,
    BRIDGE_PREFETCHABLE_MEMORY_LIMIT_REGISTER,
    BRIDGE_PREFETCHABLE_MEMORY_LIMIT_UPPER_32_BITS_REGISTER, BridgeIoWindow, BridgeMemoryWindow,
    BridgePrefetchableMemoryWindow, bridge_io_window, bridge_memory_window,
    bridge_prefetchable_memory_window,
};
pub(crate) use capabilities::{CAPABILITY_HOPS, leads_to_one_device};
pub use capabilities::{
    CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT, CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT_EXTENDED,
    MESSAGE_SIGNALED_INTERRUPT_64_BIT, MESSAGE_SIGNALED_INTERRUPT_ENABLE,
    MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENABLE, MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES,
    MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED,
    MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK, MessageSignaledInterruptCapability,
    MessageSignaledInterruptExtendedCapability, MessageSignaledInterruptExtendedCapabilityError,
    message_signaled_interrupt_capability, message_signaled_interrupt_extended_capability,
};
pub use capability_entries::{CapabilityEntries, CapabilityEntry, capability_entries};
pub use class_code::{BaseClass, ClassCode};
pub use expansion_rom::{
    BRIDGE_EXPANSION_ROM_BASE_ADDRESS_REGISTER, ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER,
    ExpansionRomBaseAddressRegister, read_expansion_rom_base_address_register,
};
pub use extended::{
    ExtendedCapabilityEntries, ExtendedCapabilityEntry, extended_capability_entries,
};
pub use msix_table::{
    MessageSignaledInterruptExtendedProgrammingError, MessageSignaledInterruptExtendedTableAccess,
};
pub use register::{ConfigurationAccess, Register, RegisterError, RegisterWidth, read, write};
pub(crate) use segment_group::ensure_served;
pub use segment_group::{SegmentGroup, SegmentGroupError};
#[cfg(feature = "simulator")]
pub use simulator::SimulatedConfigurationSpace;

/// A function's address: its segment group, bus, device and function number.
///
/// The ECAM window and the PCI Express requester id both pack the last three fields as
/// `bus:8 | device:5 | function:3`; the segment group is not one of them, because it selects which
/// window the other three are read through. [`BusDeviceFunction::new`] refuses a device number
/// above 31 and a function number above 7, so every value of the type names exactly one function.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "Bdf")]
#[doc(alias = "BDF")]
#[doc(alias = "bus device function")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BusDeviceFunction {
    segment_group: SegmentGroup,
    bus: u8,
    device: u8,
    function: u8,
}

impl BusDeviceFunction {
    /// **The function at `bus`, `device` and `function` in segment group 0**, which is the only
    /// segment group a single-segment machine has.
    ///
    /// This is the constructor for that machine. A machine with several ECAM windows names the
    /// segment group through [`BusDeviceFunction::with_segment_group`], and a walk of an address in a
    /// segment group its access does not serve is refused with [`SegmentGroupError`].
    ///
    /// # Errors
    ///
    /// [`BusDeviceFunctionError::DeviceOutOfRange`] for a device above 31, and
    /// [`BusDeviceFunctionError::FunctionOutOfRange`] for a function above 7: the five and three
    /// bits of the ECAM layout hold no more.
    ///
    /// # Examples
    ///
    /// ```
    /// use pci_configuration_space::{BusDeviceFunction, BusDeviceFunctionError, SegmentGroup};
    ///
    /// let disk = BusDeviceFunction::new(0, 1, 0).unwrap();
    /// assert_eq!((disk.bus(), disk.device(), disk.function()), (0, 1, 0));
    /// assert_eq!(disk.segment_group(), SegmentGroup::ZERO);
    ///
    /// // Device 33 is not device 1: a five-bit field has no room for it.
    /// assert!(matches!(
    ///     BusDeviceFunction::new(0, 33, 0),
    ///     Err(BusDeviceFunctionError::DeviceOutOfRange { device: 33, .. })
    /// ));
    /// ```
    /// Name: ratified 2026-12-16 (UTC).
    pub const fn new(bus: u8, device: u8, function: u8) -> Result<Self, BusDeviceFunctionError> {
        Self::with_segment_group(SegmentGroup::ZERO, bus, device, function)
    }

    /// **The function at `bus`, `device` and `function` in `segment_group`**, for a machine whose ECAM
    /// window is not the first.
    ///
    /// # Errors
    ///
    /// The same two refusals as [`BusDeviceFunction::new`], and `segment_group` is not one of them: the
    /// ECAM range states it in sixteen bits, which every `u16` fits.
    ///
    /// # Examples
    ///
    /// ```
    /// use pci_configuration_space::{BusDeviceFunction, SegmentGroup};
    ///
    /// let nvme = BusDeviceFunction::with_segment_group(SegmentGroup::new(1), 0, 0x1d, 0).unwrap();
    /// assert_eq!(nvme.segment_group().get(), 1);
    /// assert_eq!(nvme.enhanced_configuration_access_mechanism_offset(), 0x1d << 15, "the offset is inside one window");
    /// ```
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "in_segment")]
    pub const fn with_segment_group(
        segment_group: SegmentGroup,
        bus: u8,
        device: u8,
        function: u8,
    ) -> Result<Self, BusDeviceFunctionError> {
        if device > 31 {
            return Err(BusDeviceFunctionError::DeviceOutOfRange { device });
        }
        if function > 7 {
            return Err(BusDeviceFunctionError::FunctionOutOfRange { function });
        }
        Ok(BusDeviceFunction {
            segment_group,
            bus,
            device,
            function,
        })
    }

    /// The segment group, which selects the ECAM window this function is read through.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "segment")]
    #[must_use]
    pub const fn segment_group(self) -> SegmentGroup {
        self.segment_group
    }

    /// The bus number, 0 to 255.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn bus(self) -> u8 {
        self.bus
    }

    /// The device number on the bus, 0 to 31.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn device(self) -> u8 {
        self.device
    }

    /// The function number in the device, 0 to 7.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn function(self) -> u8 {
        self.function
    }

    /// The function's byte offset inside the **enhanced configuration access mechanism** window:
    /// 4 KiB per function, laid out `bus:8 | device:5 | function:3 | offset:12`. This shift-and-or
    /// is the layout PCI Express Base Specification section 7.2.2 defines, and the window it
    /// addresses is the one the Advanced Configuration and Power Interface (ACPI) Memory Mapped
    /// Configuration (MCFG) table describes. The result is below `0x1000_0000`, the
    /// size of a 256-bus window.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "enhanced configuration access mechanism")]
    #[doc(alias = "ecam_offset")]
    #[doc(alias = "ECAM offset")]
    #[must_use]
    pub const fn enhanced_configuration_access_mechanism_offset(self) -> u32 {
        ((self.bus as u32) << 20) | ((self.device as u32) << 15) | ((self.function as u32) << 12)
    }

    /// The **PCI Express (PCIe) requester id**: the 16-bit `bus:8 | device:5 | function:3` a function stamps on
    /// every memory transaction it issues (PCI Express Base Specification, "Requester ID"), and
    /// the key an input and output memory management unit looks a device up by: the Arm System Memory Management Unit version 3 (SMMUv3)
    /// `StreamID` and the RISC-V input and output memory management unit (IOMMU) `device_id` are both this number when the machine's
    /// `iommu-map` is the identity.
    ///
    /// The segment group is **not** part of it: the requester id is sixteen bits over a window's
    /// own bus, device and function, so two functions in different segment groups whose buses,
    /// devices and functions agree share it. A machine that gives each segment group its own
    /// input and output memory management unit keeps them apart; one that does not has a
    /// collision, and the caller holds the segment group beside this value.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn requester_id(self) -> u16 {
        ((self.bus as u16) << 8) | ((self.device as u16) << 3) | (self.function as u16)
    }
}

/// Prints the function as `bus:device.function` in lowercase hexadecimal, `00:01.0`, the form
/// `lspci` and the kernels' logs use.
///
/// A function in a segment group other than 0 leads with the four-digit segment group,
/// `0001:00:01.0`, which is the domain `lspci -D` prints on a machine with more than one window.
/// Segment group 0 is left out, so the one-window machine's output is unchanged.
impl fmt::Display for BusDeviceFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.segment_group == SegmentGroup::ZERO {
            write!(
                f,
                "{:02x}:{:02x}.{:x}",
                self.bus, self.device, self.function
            )
        } else {
            write!(
                f,
                "{}:{:02x}:{:02x}.{:x}",
                self.segment_group, self.bus, self.device, self.function
            )
        }
    }
}

/// **Why [`BusDeviceFunction::new`] refused a number.**
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BusDeviceFunctionError {
    /// The device number is above 31, so the five bits of its field cannot hold it.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    DeviceOutOfRange {
        /// The device number given.
        /// Name: ratified 2026-12-16 (UTC).
        device: u8,
    },
    /// The function number is above 7, so the three bits of its field cannot hold it.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    FunctionOutOfRange {
        /// The function number given.
        /// Name: ratified 2026-12-16 (UTC).
        function: u8,
    },
}

impl fmt::Display for BusDeviceFunctionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            BusDeviceFunctionError::DeviceOutOfRange { device } => {
                write!(f, "device number {device} is above 31")
            }
            BusDeviceFunctionError::FunctionOutOfRange { function } => {
                write!(f, "function number {function} is above 7")
            }
        }
    }
}

impl core::error::Error for BusDeviceFunctionError {}

/// The Vendor ID and Device ID dword of the standard header (PCI Local Bus Specification 3.0,
/// section 6.2.1): the vendor in the low half, the device in the high half. A vendor of `0xffff`
/// means no function answers.
/// Name: ratified 2026-12-16 (UTC).
pub const VENDOR_ID_REGISTER: Register<u32> = Register::new(0x00);
/// The Command register (section 6.2.2), the low half of the dword it shares with the Status
/// register. [`command`] reads it and [`write_command`] writes it without disturbing the status.
/// Name: ratified 2026-12-16 (UTC).
pub const COMMAND_REGISTER: Register<u16> = Register::new(0x04);
/// The Status register (section 6.2.3), the high half of the Command dword. The capability walks
/// read its Capabilities List bit.
const STATUS_REGISTER: Register<u16> = Register::new(0x06);
/// The whole Command and Status dword, which [`write_command`] writes with zeros in the status
/// half.
const COMMAND_AND_STATUS_DOUBLE_WORD: Register<u32> = Register::new(0x04);
/// The Class Code and Revision ID dword (section 6.2.4): the 24-bit class code over the 8-bit
/// revision id. The dword read here, shifted right by 8, is the class code.
/// Name: ratified 2026-12-16 (UTC).
pub const CLASS_REVISION_REGISTER: Register<u32> = Register::new(0x08);
/// The Header Type byte (section 6.2.1): the layout code in bits 6:0 and the multifunction flag in
/// bit 7. [`header_type`] and [`is_multifunction`] read it.
/// Name: ratified 2026-12-16 (UTC).
pub const HEADER_TYPE_REGISTER: Register<u8> = Register::new(0x0e);
/// **Base Address Register 0** (`BASE_ADDRESS_REGISTER_0`, PCI Local Bus Specification 3.0,
/// section 6.2.5.1): the first of the six base address registers of a type-0 header, which follow
/// at four-byte steps.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "BAR0_REGISTER")]
#[doc(alias = "BAR0")]
pub const BASE_ADDRESS_REGISTER_0: Register<u32> = Register::new(0x10);
/// The Capabilities Pointer byte (section 6.7): where the capability list starts. Its low two
/// bits are reserved.
/// Name: ratified 2026-12-16 (UTC).
pub const CAPABILITIES_POINTER_REGISTER: Register<u8> = Register::new(0x34);
/// The Interrupt Pin byte (section 6.2.4): 0 for no pin, 1 to 4 for interrupt A to D.
/// [`interrupt_pin`] reads it.
///
/// A byte register is not a dword register, so a dword read of it does not compile:
///
/// ```compile_fail,E0308
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, INTERRUPT_PIN_REGISTER};
///
/// fn pin<A: ConfigurationAccess>(access: &A, function: BusDeviceFunction) -> u32 {
///     access.read_u32(function, INTERRUPT_PIN_REGISTER)
/// }
/// ```
///
/// The byte read of the same register does:
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, INTERRUPT_PIN_REGISTER};
///
/// fn pin<A: ConfigurationAccess>(access: &A, function: BusDeviceFunction) -> u8 {
///     access.read_u8(function, INTERRUPT_PIN_REGISTER)
/// }
/// ```
/// Name: ratified 2026-12-16 (UTC).
pub const INTERRUPT_PIN_REGISTER: Register<u8> = Register::new(0x3d);

/// **Header type 1: a PCI-to-PCI bridge**, which is what a PCI Express root port and every switch
/// port present themselves as (PCI-to-PCI Bridge Architecture Specification 1.2, section 3.2). The
/// low seven bits of the header type byte are the layout code (0 an endpoint, 1 a bridge, 2 the
/// long-dead `CardBus` shape), which [`header_type`] returns; bit 7 is the multifunction flag. A
/// bridge's header has two BAR slots where an endpoint has six, and where an endpoint's third BAR
/// sits it carries [`BUS_NUMBERS_REGISTER`] instead.
/// Name: ratified 2026-12-16 (UTC).
pub const HEADER_TYPE_BRIDGE: u8 = 1;

/// **Where a type-1 header states the buses behind it**: the primary, secondary and subordinate
/// bus numbers in the low three bytes of the dword at 0x18, then the secondary latency timer
/// (PCI-to-PCI Bridge Architecture Specification 1.2, section 3.2). Firmware writes these during
/// its own enumeration and they are the only record of the topology that exists; nothing derives
/// them, and software that does not read them cannot find a device behind a root port. See
/// [`bridge_buses`].
/// Name: ratified 2026-12-16 (UTC).
pub const BUS_NUMBERS_REGISTER: Register<u32> = Register::new(0x18);

/// Command register bit 1, Memory Space Enable (PCI Local Bus Specification 3.0, section 6.2.2):
/// the function responds to memory accesses that hit its BAR registers.
/// Name: ratified 2026-12-16 (UTC).
pub const COMMAND_MEMORY_SPACE_ENABLE: u16 = 1 << 1;
/// Command register bit 0, Input and Output Space Enable (section 6.2.2): the function responds to
/// port accesses that hit its I/O BAR registers.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "COMMAND_INPUT_OUTPUT_SPACE_ENABLE")]
#[doc(alias = "Input and Output Space Enable")]
pub const COMMAND_IO_SPACE_ENABLE: u16 = 1 << 0;
/// Command register bit 2, Bus Master Enable (section 6.2.2). Bus mastering is direct memory access (DMA) permission at
/// the PCI level: without it the function cannot issue a single memory transaction. A caller that
/// polices where the DMA goes sets this bit last, after its own checks are in place.
/// Name: ratified 2026-12-16 (UTC).
pub const COMMAND_BUS_MASTER_ENABLE: u16 = 1 << 2;

/// Status register bit 4, Capabilities List (PCI Local Bus Specification 3.0, section 6.2.3): this
/// function has a capability list.
const STATUS_CAPABILITIES_LIST: u16 = 1 << 4;

/// **The header layout code of `function`**, with the multifunction bit masked off: 0 an
/// endpoint, [`HEADER_TYPE_BRIDGE`] a bridge (PCI Local Bus Specification 3.0, section 6.2.1).
/// Masked here rather than at every call site, because an unmasked comparison against 1 misses
/// every multifunction bridge, which is what a switch's upstream port is.
/// Name: ratified 2026-12-16 (UTC).
#[must_use]
pub fn header_type<A: ConfigurationAccess + ?Sized>(function: BusDeviceFunction, access: &A) -> u8 {
    header_type_byte(function, access) & 0x7f
}

/// **Whether `function`'s device reports itself multifunction**: bit 7 of its header type byte,
/// which decides whether functions 1 to 7 of the device exist at all (PCI Local Bus Specification
/// 3.0, section 6.2.1). It is meaningful on function 0.
/// Name: ratified 2026-12-16 (UTC).
#[must_use]
pub fn is_multifunction<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
) -> bool {
    header_type_byte(function, access) & 0x80 != 0
}

/// The whole header type byte, multifunction bit included.
fn header_type_byte<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
) -> u8 {
    read(function, access, HEADER_TYPE_REGISTER)
}

/// **`function`'s command register** (PCI Local Bus Specification 3.0, section 6.2.2): the low
/// half of the dword at [`COMMAND_REGISTER`].
/// Name: ratified 2026-12-16 (UTC).
#[must_use]
pub fn command<A: ConfigurationAccess + ?Sized>(function: BusDeviceFunction, access: &A) -> u16 {
    read(function, access, COMMAND_REGISTER)
}

/// **Write `function`'s command register.** The status register shares the dword, and its error
/// bits clear when a one is written to them, so the write carries zeros in the status half and
/// leaves every status bit as it was.
/// Name: ratified 2026-12-16 (UTC).
pub fn write_command<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
    command: u16,
) {
    access.write_u32(function, COMMAND_AND_STATUS_DOUBLE_WORD, u32::from(command));
}

/// **A legacy interrupt pin**, interrupt A to interrupt D (PCI Local Bus
/// Specification 3.0, section 6.2.4).
/// The discriminant is the Interrupt Pin register's own encoding, 1 to 4, so `pin as u8` is what
/// the register reads.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "INTx")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum InterruptPin {
    /// Interrupt A, register value 1.
    /// Name: ratified 2026-12-16 (UTC).
    A = 1,
    /// Interrupt B, register value 2.
    /// Name: ratified 2026-12-16 (UTC).
    B = 2,
    /// Interrupt C, register value 3.
    /// Name: ratified 2026-12-16 (UTC).
    C = 3,
    /// Interrupt D, register value 4.
    /// Name: ratified 2026-12-16 (UTC).
    D = 4,
}

impl InterruptPin {
    /// **The pin this one arrives on at the far side of a bridge**, for a function at device
    /// `function.device()` on the bridge's secondary bus: pin `p` of device `d` becomes pin
    /// `(p - 1 + d) % 4 + 1` (PCI-to-PCI Bridge Architecture Specification 1.2, section 9.1). A
    /// function behind bridges is swizzled at each bridge on the way up, with the device number it
    /// has on that bridge's secondary bus; [`route_to_host_bridge`](Self::route_to_host_bridge)
    /// composes the whole route.
    ///
    /// Prior art: OpenBSD's `PPB_INTERRUPT_SWIZZLE(pin, device)` (`sys/dev/pci/ppbreg.h`,
    /// revision 1.6) is the same rotation, `((pin + device - 1) % 4) + 1`. Linux's
    /// `pci_swizzle_interrupt_pin` (`drivers/pci/irq.c`) agrees.
    ///
    /// # Examples
    ///
    /// ```
    /// use pci_configuration_space::{BusDeviceFunction, InterruptPin};
    ///
    /// // Four devices on pin A land on four different pins, so they do not share one line.
    /// let pins: Vec<InterruptPin> = (0..4)
    ///     .map(|device| InterruptPin::A.swizzle(BusDeviceFunction::new(0, device, 0).unwrap()))
    ///     .collect();
    /// assert_eq!(pins, [InterruptPin::A, InterruptPin::B, InterruptPin::C, InterruptPin::D]);
    ///
    /// // The rotation wraps, which is what makes it a swizzle rather than an offset.
    /// let fifth = BusDeviceFunction::new(0, 4, 0).unwrap();
    /// assert_eq!(InterruptPin::A.swizzle(fifth), InterruptPin::A);
    /// ```
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "irq")]
    #[must_use]
    pub const fn swizzle(self, function: BusDeviceFunction) -> InterruptPin {
        match (self as u8 - 1 + function.device()) % 4 {
            0 => InterruptPin::A,
            1 => InterruptPin::B,
            2 => InterruptPin::C,
            _ => InterruptPin::D,
        }
    }

    /// **The pin and the root-bus function this pin reaches the host bridge as**, for a function
    /// that asserts it. `path` is the function first, then each bridge above it in turn, ending at
    /// the function on the root bus: the function itself when it sits on the root bus, and the
    /// topmost bridge otherwise. Each step but the last swizzles the pin with that step's device
    /// number, and the last step is the slot the host bridge sees, as it is. `None` for an empty
    /// path.
    ///
    /// The crate reads and walks nothing here, and the caller allocates nothing for the chain.
    /// Which interrupt input the answer reaches is the host bridge's map, which the caller holds
    /// (on a device-tree machine, its `interrupt-map`, keyed by the slot and the pin).
    ///
    /// Prior art: OpenBSD's `pci_probe_device` (`sys/dev/pci/pci.c`, revision 1.132) sums the
    /// device numbers below the root bus into `pa_intrswiz` as `ppb.c` (revision 1.73) hands each
    /// bridge's sum down, and keeps the root-bus function as `pa_intrtag`; the pin is
    /// `((pin + pa_intrswiz - 1) % 4) + 1`. Linux's `pci_common_swizzle` (`drivers/pci/irq.c`)
    /// walks the same route upward and returns the slot on the root bus.
    ///
    /// # Examples
    ///
    /// ```
    /// use pci_configuration_space::{BusDeviceFunction, InterruptPin};
    ///
    /// // A device at 02:00.0 behind a switch port at 01:03.0, behind a root port at 00:1c.0.
    /// let device = BusDeviceFunction::new(2, 0, 0).unwrap();
    /// let switch_port = BusDeviceFunction::new(1, 3, 0).unwrap();
    /// let root_port = BusDeviceFunction::new(0, 0x1c, 0).unwrap();
    ///
    /// // Pin B is swizzled by device 0, then by device 3: it reaches the host bridge as pin A of
    /// // slot 0x1c, which the board's interrupt map turns into an interrupt number.
    /// let (pin, slot) = InterruptPin::B
    ///     .route_to_host_bridge([device, switch_port, root_port])
    ///     .unwrap();
    /// assert_eq!((pin, slot.device()), (InterruptPin::A, 0x1c));
    ///
    /// // A function on the root bus reaches the host bridge as itself.
    /// let on_root = BusDeviceFunction::new(0, 2, 0).unwrap();
    /// assert_eq!(InterruptPin::C.route_to_host_bridge([on_root]), Some((InterruptPin::C, on_root)));
    /// ```
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "pci_common_swizzle")]
    #[must_use]
    pub fn route_to_host_bridge<I: IntoIterator<Item = BusDeviceFunction>>(
        self,
        path: I,
    ) -> Option<(InterruptPin, BusDeviceFunction)> {
        let mut path = path.into_iter();
        let mut at = path.next()?;
        let mut pin = self;
        for above in path {
            pin = pin.swizzle(at);
            at = above;
        }
        Some((pin, at))
    }
}

/// **`function`'s legacy interrupt pin**, from its Interrupt Pin register (PCI Local Bus
/// Specification 3.0, section 6.2.4): `None` when the register reads 0, the function's way of
/// saying it uses no pin.
///
/// # Errors
///
/// [`InterruptPinError::Reserved`] when the register reads above 4, a value the specification
/// reserves.
/// Name: ratified 2026-12-16 (UTC).
pub fn interrupt_pin<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
) -> Result<Option<InterruptPin>, InterruptPinError> {
    match read(function, access, INTERRUPT_PIN_REGISTER) {
        0 => Ok(None),
        1 => Ok(Some(InterruptPin::A)),
        2 => Ok(Some(InterruptPin::B)),
        3 => Ok(Some(InterruptPin::C)),
        4 => Ok(Some(InterruptPin::D)),
        value => Err(InterruptPinError::Reserved { value }),
    }
}

/// **Why [`interrupt_pin`] refused a function's Interrupt Pin register.**
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InterruptPinError {
    /// The register reads above 4, a value the specification reserves.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    Reserved {
        /// The value the register read.
        /// Name: ratified 2026-12-16 (UTC).
        value: u8,
    },
}

impl fmt::Display for InterruptPinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            InterruptPinError::Reserved { value } => {
                write!(f, "interrupt pin register reads {value}, a reserved value")
            }
        }
    }
}

impl core::error::Error for InterruptPinError {}

/// **The buses a type-1 header says lie behind it.** Firmware's own enumeration wrote these; a
/// caller that does not read them enumerates bus 0 and calls the rest of the machine absent (PCI-to-PCI
/// Bridge Architecture Specification 1.2, section 3.2).
///
/// `subordinate` is the *highest* bus number reachable through this bridge, so `secondary ..=
/// subordinate` is the whole subtree. A bridge that firmware configured but left empty states
/// `secondary == subordinate`; one firmware never configured at all reads back zeros, which
/// [`walk`] treats as "nothing behind it" rather than as a second route to bus 0.
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BridgeBuses {
    primary: u8,
    secondary: u8,
    subordinate: u8,
}

impl BridgeBuses {
    /// The bus the bridge itself sits on.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn primary(&self) -> u8 {
        self.primary
    }

    /// The bus directly behind the bridge.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn secondary(&self) -> u8 {
        self.secondary
    }

    /// The highest bus number behind the bridge.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn subordinate(&self) -> u8 {
        self.subordinate
    }
}

/// Decode the three bus numbers of a type-1 header. Total for any device response: it is three
/// byte fields of one dword and there is no arithmetic to overflow.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BUS_NUMBERS_REGISTER, BusDeviceFunction, ConfigurationAccess, Register, bridge_buses};
///
/// struct Words(&'static [(Register<u32>, u32)]);
/// impl ConfigurationAccess for Words {
///     fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         self.0.iter().find(|(at, _)| *at == register).map_or(0, |(_, word)| *word)
///     }
///     fn write_u32(&self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// // Primary bus 0, secondary bus 1, subordinate bus 3.
/// let port = Words(&[(BUS_NUMBERS_REGISTER, 0x0003_0100)]);
/// let buses = bridge_buses(BusDeviceFunction::new(0, 1, 0).unwrap(), &port);
/// assert_eq!((buses.primary(), buses.secondary(), buses.subordinate()), (0, 1, 3));
/// ```
/// Name: ratified 2026-12-16 (UTC).
#[must_use]
pub fn bridge_buses<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &A,
) -> BridgeBuses {
    let word = access.read_u32(bus_device_function, BUS_NUMBERS_REGISTER);
    BridgeBuses {
        primary: (word & 0xff) as u8,
        secondary: ((word >> 8) & 0xff) as u8,
        subordinate: ((word >> 16) & 0xff) as u8,
    }
}

/// **One function the walk met**, with everything a census needs to print and everything the
/// walk itself needs to decide where to go next.
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Function {
    bus_device_function: BusDeviceFunction,
    vendor_id: u16,
    device_id: u16,
    class_code: u32,
    header_type: u8,
    multifunction: bool,
    bridge: Option<BridgeBuses>,
}

impl Function {
    /// Where the function lives.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn bus_device_function(&self) -> BusDeviceFunction {
        self.bus_device_function
    }

    /// The Vendor ID half of the first header dword (PCI Local Bus Specification 3.0, section 6.2.1).
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn vendor_id(&self) -> u16 {
        self.vendor_id
    }

    /// The Device ID half of the first header dword.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn device_id(&self) -> u16 {
        self.device_id
    }

    /// **The Class Code field** of the standard header (PCI Local Bus Specification 3.0, section
    /// 6.2.4): class over subclass over programming interface, the 24 bits of the dword at
    /// [`CLASS_REVISION_REGISTER`] shifted right by 8. The one thing on the bus that says what a
    /// function *is* rather than who made it.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "class")]
    #[must_use]
    pub const fn class_code(&self) -> u32 {
        self.class_code
    }

    /// The class and subclass [`class_code`](Function::class_code) names, read past its
    /// programming interface byte: [`ClassCode::NonVolatileMemoryController`] for a function whose
    /// class code is `0x01_08_02` or `0x01_08_03`, and `None` for a class and subclass the table
    /// does not name.
    ///
    /// [`class_code`](Function::class_code) keeps the raw double word, so a caller that wants the
    /// interface byte or the revision id still has it.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "class_code")]
    #[must_use]
    pub const fn class_and_subclass(&self) -> Option<ClassCode> {
        ClassCode::from_code(self.class_code)
    }

    /// The header layout code, **with the multifunction bit already masked off**: 0 an endpoint,
    /// [`HEADER_TYPE_BRIDGE`] a bridge, as [`header_type`] reads it.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn header_type(&self) -> u8 {
        self.header_type
    }

    /// Whether this function's device reported itself multifunction, which is the bit that
    /// decides whether functions 1 to 7 were probed at all.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn is_multifunction(&self) -> bool {
        self.multifunction
    }

    /// The buses behind it, for a bridge; `None` for an endpoint.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn bridge(&self) -> Option<BridgeBuses> {
        self.bridge
    }
}

/// **The buses [`walk`] still has to scan, and the ones it has already queued.** Private, because
/// it is the walk's bookkeeping rather than anything a caller needs; separate from the walk
/// because it is the one part of a bridge walk that can be wrong in a way a test would not see.
///
/// Every bus number a bridge states comes from firmware, so the queue is fed arbitrary bytes. What
/// keeps `queue[tail]` in bounds is that a bus is enqueued only when its bit in `seen` is clear and
/// the bit is set in the same breath, so at most 256 pushes can ever happen; the crate's Kani proofs
/// prove exactly that against any sequence of arbitrary bus numbers, which is the property no
/// fixture test can establish.
struct BusQueue {
    /// Bus numbers waiting to be scanned, `head..tail`.
    queue: [u8; 256],
    /// One bit per bus number: has it ever been enqueued? 256 bits is every bus that exists.
    seen: [u64; 4],
    head: usize,
    tail: usize,
}

impl BusQueue {
    /// A queue holding `root` alone, marked seen so a bridge that names it (a firmware bug, or a
    /// cycle back to the top of the tree) cannot put it in twice.
    fn starting_at(root: u8) -> Self {
        let mut q = BusQueue {
            queue: [0; 256],
            seen: [0; 4],
            head: 0,
            tail: 1,
        };
        q.queue[0] = root;
        q.seen[root as usize >> 6] = 1 << (root & 63);
        q
    }

    /// A queue holding nothing, for a walk whose root bus is at or above its ceiling.
    fn empty() -> Self {
        BusQueue {
            queue: [0; 256],
            seen: [0; 4],
            head: 0,
            tail: 0,
        }
    }

    /// Add `bus` unless it has been queued before. Idempotent per bus number, which is what bounds
    /// the whole walk.
    fn enqueue(&mut self, bus: u8) {
        let (word, bit) = (bus as usize >> 6, 1u64 << (bus & 63));
        if self.seen[word] & bit != 0 {
            return;
        }
        self.seen[word] |= bit;
        self.queue[self.tail] = bus;
        self.tail += 1;
    }

    /// Whether `bus` has ever been queued.
    fn has_queued(&self, bus: u8) -> bool {
        self.seen[bus as usize >> 6] & (1u64 << (bus & 63)) != 0
    }

    fn next_bus(&mut self) -> Option<u8> {
        (self.head < self.tail).then(|| {
            let bus = self.queue[self.head];
            self.head += 1;
            bus
        })
    }
}

/// **Walk a PCI topology in `segment_group` from `root_bus`, following bridges**: an iterator that
/// yields each function found and holds `access` while it lives. `ceiling` is the exclusive
/// bus-number bound the caller can read: a bridge naming a secondary bus at or above it is
/// reported, with its [`Function`], but not entered, since an unmapped bus is a fault. A
/// `root_bus` at or above `ceiling` reads nothing; one of `root_bus + 1` scans that bus alone.
///
/// Bridge bus numbers come from firmware, so the walk is a breadth-first queue over a 256-bit
/// visited set: **each bus is scanned at most once**, a cycle terminates, and nothing recurses or
/// allocates. A bridge whose secondary bus is not above its own is reported without being entered:
/// secondary 0 is a bridge never configured, and a lower bus belongs to another part of the tree.
/// One walk covers one root bus of one segment group's ECAM window; a machine with several windows
/// needs one walk for each. OpenBSD's `pci_enumerate_bus` (`sys/dev/pci/pci.c`, revision 1.132)
/// stops a scan through a callback's return value; Rust has [`Iterator`], so here the caller stops
/// by not asking for the next item, and nothing past it is read.
///
/// # Errors
///
/// [`SegmentGroupError::NotServed`] when `access` is a window into another segment group: the
/// caller passed one window's address to another look-alike, and an answer from the wrong one
/// reports another machine's functions. Nothing is read before the refusal.
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, SegmentGroup, walk};
///
/// // Every function but 00:01.0 reads all-ones, as an empty slot does.
/// struct OneDevice;
/// impl ConfigurationAccess for OneDevice {
///     fn read_u32(&self, function: BusDeviceFunction, _: Register<u32>) -> u32 {
///         if function.device() == 1 { 0x1042_1af4 } else { u32::MAX }
///     }
///     fn write_u32(&self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// let first = walk(&OneDevice, SegmentGroup::ZERO, 0, 1).unwrap().next().unwrap();
/// assert_eq!((first.vendor_id(), first.device_id()), (0x1af4, 0x1042));
/// // The access is a window into segment group 0, so segment group 1 is refused.
/// assert!(walk(&OneDevice, SegmentGroup::new(1), 0, 1).is_err());
/// ```
/// Name: ratified 2026-12-16 (UTC).
#[must_use = "the walk reads nothing until it is iterated"]
pub fn walk<A: ConfigurationAccess + ?Sized>(
    access: &A,
    segment_group: SegmentGroup,
    root_bus: u8,
    ceiling: u16,
) -> Result<Walk<'_, A>, SegmentGroupError> {
    ensure_served(segment_group, access)?;
    let ceiling = ceiling.min(256);
    let buses = if u16::from(root_bus) < ceiling {
        BusQueue::starting_at(root_bus)
    } else {
        BusQueue::empty()
    };
    Ok(Walk {
        access,
        segment_group,
        ceiling,
        buses,
        buses_scanned: 0,
        bus: None,
        device: 0,
        one_device_buses: [0; 4],
        later_devices: 1..32,
        functions_left: 0..0,
        functions: 0,
        multifunction: false,
    })
}

/// **The iterator [`walk`] returns**: each function of a PCI topology, bus by bus in the order
/// the bridges name them. It holds the access for as long as it lives.
///
/// **A bus behind a PCI Express downstream port holds device 0 alone**, so the walk reads no other
/// device number there. The port is a root port, a downstream port of a switch, or a bridge from
/// PCI to PCI Express, as its PCI Express capability says. A conforming port rejects a request for
/// any other device number. Some ports forward it, and the device below answers to every number,
/// so it would be found 32 times. A port with Alternative Routing-ID Interpretation forwarding
/// enabled is scanned in full, because there the device number is part of a function number. The
/// root bus, the bus inside a switch, and a bus behind a conventional bridge are scanned in full.
/// OpenBSD's `pci_enumerate_bus` and NetBSD's `pci_enumerate_bus1` apply the rule to the same three
/// port types.
/// Name: ratified 2026-12-16 (UTC).
pub struct Walk<'a, A: ConfigurationAccess + ?Sized> {
    access: &'a A,
    /// The segment group every address this walk builds is in, and the one `access` was checked
    /// against when the walk was made.
    segment_group: SegmentGroup,
    /// The exclusive bus bound, already clamped to 256.
    ceiling: u16,
    buses: BusQueue,
    /// How many buses the walk has taken from the queue, at most 256.
    buses_scanned: u16,
    /// The bus being scanned, or `None` between buses.
    bus: Option<u8>,
    /// The device being scanned on `bus`, 0 to 32; 32 means the bus is finished.
    device: u8,
    /// One bit per bus number: is it the far side of a PCI Express link, which holds device 0 alone?
    one_device_buses: [u64; 4],
    /// The devices of `bus` after `device`. Advancing takes the next from this range rather than
    /// adding to `device`, so no arithmetic can leave the walk on one slot forever.
    later_devices: core::ops::Range<u8>,
    /// The functions of `device` not yet read, taken from the front like `later_devices`.
    functions_left: core::ops::Range<u8>,
    /// How many functions `device` has, 1 or 8; 0 until its function 0 has been read.
    functions: u8,
    /// Whether `device` sets the multifunction bit.
    multifunction: bool,
}

impl<A: ConfigurationAccess + ?Sized> Iterator for Walk<'_, A> {
    type Item = Function;

    fn next(&mut self) -> Option<Function> {
        loop {
            let bus = match self.bus {
                Some(bus) => bus,
                None => {
                    // At most 256 buses can ever be queued, so the queue runs dry within 256
                    // turns. The bound states that rather than trusting it: a queue that stopped
                    // advancing would scan the same bus again and again, and this makes such a
                    // fault a wrong answer instead of a hang.
                    if self.buses_scanned == 256 {
                        return None;
                    }
                    let bus = self.buses.next_bus()?;
                    self.buses_scanned += 1;
                    self.bus = Some(bus);
                    self.device = 0;
                    let one_device =
                        self.one_device_buses[bus as usize >> 6] & (1u64 << (bus & 63));
                    self.later_devices = 1..if one_device == 0 { 32 } else { 1 };
                    self.functions = 0;
                    bus
                }
            };
            if self.device == 32 {
                self.bus = None;
                continue;
            }
            if self.functions == 0 {
                let bus_device_function_zero = BusDeviceFunction {
                    segment_group: self.segment_group,
                    bus,
                    device: self.device,
                    function: 0,
                };
                if self
                    .access
                    .read_u32(bus_device_function_zero, VENDOR_ID_REGISTER)
                    & 0xffff
                    == 0xffff
                {
                    // An empty slot: one config read, which is the whole point.
                    self.device = self.later_devices.next().unwrap_or(32);
                    continue;
                }
                self.multifunction = is_multifunction(bus_device_function_zero, self.access);
                self.functions = if self.multifunction { 8 } else { 1 };
                self.functions_left = 0..self.functions;
            }
            let Some(function) = self.functions_left.next() else {
                self.device = self.later_devices.next().unwrap_or(32);
                self.functions = 0;
                continue;
            };
            let bus_device_function = BusDeviceFunction {
                segment_group: self.segment_group,
                bus,
                device: self.device,
                function,
            };
            let id = self
                .access
                .read_u32(bus_device_function, VENDOR_ID_REGISTER);
            if id & 0xffff == 0xffff {
                continue;
            }
            let header_type = header_type(bus_device_function, self.access);
            let bridge = (header_type == HEADER_TYPE_BRIDGE).then(|| {
                let behind = bridge_buses(bus_device_function, self.access);
                // Bus numbers grow away from the root, so a secondary bus at or below the bridge's
                // own is a firmware error, not a subtree: secondary 0 is a bridge never
                // configured, and a lower bus belongs to another part of the tree.
                if behind.secondary > bus_device_function.bus()
                    && u16::from(behind.secondary) < self.ceiling
                {
                    let secondary = behind.secondary;
                    // A second bridge naming a queued bus is a firmware error, and must not narrow
                    // the scan the first one asked for.
                    if !self.buses.has_queued(secondary)
                        && leads_to_one_device(bus_device_function, self.access)
                    {
                        self.one_device_buses[secondary as usize >> 6] |= 1u64 << (secondary & 63);
                    }
                    self.buses.enqueue(secondary);
                }
                behind
            });
            return Some(Function {
                bus_device_function,
                vendor_id: (id & 0xffff) as u16,
                device_id: (id >> 16) as u16,
                class_code: self
                    .access
                    .read_u32(bus_device_function, CLASS_REVISION_REGISTER)
                    >> 8,
                header_type,
                multifunction: self.multifunction,
                bridge,
            });
        }
    }
}

impl<A: ConfigurationAccess + ?Sized> core::iter::FusedIterator for Walk<'_, A> {}

impl<A: ConfigurationAccess + ?Sized> fmt::Debug for Walk<'_, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Walk")
            .field("ceiling", &self.ceiling)
            .field("bus", &self.bus)
            .field("device", &self.device)
            .field("functions_left", &self.functions_left)
            .finish_non_exhaustive()
    }
}

/// **Which address space a base address register decodes** (`BaseAddressRegisterSpace`, PCI Local
/// Bus Specification 3.0, section 6.2.5.1): bit 0 of the register.
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[doc(alias = "BarSpace")]
pub enum BaseAddressRegisterSpace {
    /// Memory space: bit 0 clear.
    /// Name: ratified 2026-12-16 (UTC).
    Memory,
    /// I/O space, the port space of x86: bit 0 set.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "io")]
    #[doc(alias = "I/O")]
    #[doc(alias = "InputOutput")]
    Io,
}

/// **One decoded base address register** (`BaseAddressRegister`, PCI Local Bus Specification 3.0,
/// section 6.2.5.1): where the register block is, how big, which space it is in, and how wide.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "Bar")]
#[doc(alias = "BAR")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaseAddressRegister {
    base_bus_address: u64,
    size_bytes: u64,
    space: BaseAddressRegisterSpace,
    is_64_bit: bool,
    is_prefetchable: bool,
}

impl BaseAddressRegister {
    /// The assigned base address (0 if firmware assigned nothing; the caller must then place it).
    /// The crate sizes the register from this value and restores it after the all-ones probe; it
    /// does not program or assign a base address, so a caller that relocates the window writes the
    /// assignment itself.
    /// It is the address a bus master puts on the bus. A host bridge may translate between the bus
    /// and the processor, so a caller finds the processor's physical address for it before mapping
    /// the region. For an I/O BAR it is the port address.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "base_physical_address")]
    #[must_use]
    pub const fn base_bus_address(&self) -> u64 {
        self.base_bus_address
    }

    /// The region size in bytes, from the write-ones probe: a power of two of at least 16 for
    /// memory and at least 4 for I/O, and `base_bus_address + size_bytes` does not overflow.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    /// Whether the register decodes memory or I/O.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn space(&self) -> BaseAddressRegisterSpace {
        self.space
    }

    /// A 64-bit BAR consumes two BAR slots; the caller's index bookkeeping needs to know. Always
    /// false for I/O.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn is_64_bit(&self) -> bool {
        self.is_64_bit
    }

    /// Whether the region is prefetchable, bit 3 of a memory BAR: reads have no side effects, so
    /// a bridge may read ahead and a caller may map it write-combining. Always false for I/O.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn is_prefetchable(&self) -> bool {
        self.is_prefetchable
    }
}

/// **Why [`read_base_address_register`], [`read_base_address_registers`] or
/// [`read_expansion_rom_base_address_register`] refused a base
/// address register slot or the expansion ROM register** (`BaseAddressRegisterError`, PCI Local Bus Specification 3.0, section
/// 6.2.5.1): `offset` is the refused register's place in configuration space, and `slot` the slot
/// a caller asked for that the header does not have.
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
#[doc(alias = "BarError")]
#[doc(alias = "BAR error")]
pub enum BaseAddressRegisterError {
    /// The register answered the probe, but no address bit read back as one after the all-ones
    /// write, so there is no size. A register that reads zero both before and after the write is
    /// not refused: it is an unimplemented slot, [`BaseAddressRegisterSlot::Unimplemented`].
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    NoWritableBits {
        /// The register's byte offset in configuration space.
        /// Name: ratified 2026-12-16 (UTC).
        offset: u32,
    },
    /// The writable address bits are not every bit from the lowest one up to the top of the
    /// BAR's width. A 64-bit BAR whose upper half reads back zero is this shape too.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    MaskNotContiguous {
        /// The register's byte offset in configuration space.
        /// Name: ratified 2026-12-16 (UTC).
        offset: u32,
    },
    /// The assigned base plus the size passes the top of the 64-bit address space.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    EndOverflows {
        /// The register's byte offset in configuration space.
        /// Name: ratified 2026-12-16 (UTC).
        offset: u32,
    },
    /// A 64-bit BAR in the header's last slot: its upper half would be the register after the
    /// BAR registers (the `CardBus` Card Information Structure (CIS) pointer on an endpoint), which is not a BAR.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    SixtyFourBitInLastSlot {
        /// The register's byte offset in configuration space.
        /// Name: ratified 2026-12-16 (UTC).
        offset: u32,
    },
    /// The header has no such slot: six for an endpoint, two for a bridge, and none for a header
    /// layout this crate does not know.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    SlotOutOfRange {
        /// The slot the caller asked for.
        /// Name: ratified 2026-12-16 (UTC).
        slot: usize,
    },
    /// The header layout is neither an endpoint (type 0) nor a bridge (type 1), the two layouts
    /// whose expansion ROM base address register this crate decodes.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/71-expansion-rom-reader. Names the refused header layout, following `header_type`.
    #[non_exhaustive]
    UnsupportedHeaderType {
        /// The header layout code read, with the multifunction bit masked off.
        /// Name: provisional, minted 2026-12-21 (UTC) by lane/71-expansion-rom-reader. Follows the `header_type` function in the crate root.
        header_type: u8,
    },
    /// The address names one segment group and the access is a window into another, so no slot
    /// was read: [`SegmentGroupError::NotServed`] in these functions' vocabulary. A caller sees it
    /// when it built the address for one ECAM window and passed the access for another.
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

impl BaseAddressRegisterError {
    /// The same refusal, in this enum's vocabulary.
    fn not_served(refusal: SegmentGroupError) -> Self {
        let SegmentGroupError::NotServed { named, served } = refusal;
        BaseAddressRegisterError::NotServed { named, served }
    }
}

impl fmt::Display for BaseAddressRegisterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            BaseAddressRegisterError::NoWritableBits { offset } => write!(
                f,
                "base address register at {offset:#x} keeps no address bit after the size probe"
            ),
            BaseAddressRegisterError::MaskNotContiguous { offset } => write!(
                f,
                "base address register at {offset:#x} has writable address bits that are not contiguous"
            ),
            BaseAddressRegisterError::EndOverflows { offset } => write!(
                f,
                "base address register at {offset:#x} ends past the top of the address space"
            ),
            BaseAddressRegisterError::SixtyFourBitInLastSlot { offset } => write!(
                f,
                "base address register at {offset:#x} is 64-bit in the header's last slot"
            ),
            BaseAddressRegisterError::SlotOutOfRange { slot } => {
                write!(f, "the header has no base address register slot {slot}")
            }
            BaseAddressRegisterError::UnsupportedHeaderType { header_type } => write!(
                f,
                "header type {header_type:#04x} has no expansion ROM base address register this crate decodes"
            ),
            BaseAddressRegisterError::NotServed { named, served } => write!(
                f,
                "segment group {} is not the one this access serves, segment group {}",
                named.get(),
                served.get()
            ),
        }
    }
}

impl core::error::Error for BaseAddressRegisterError {}

/// A probe's mask was not one [`size_from_mask`] can size; [`probe_base_address_register`] adds the register's
/// offset to make it a [`BaseAddressRegisterError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MaskCause {
    NoWritableBits,
    NotContiguous,
}

/// The address bits of a 32-bit memory BAR: everything above the four type and prefetch bits.
const BASE_ADDRESS_REGISTER_DECODE_BITS_32: u64 = 0xffff_fff0;
/// The address bits of a 64-bit memory BAR, both halves.
const BASE_ADDRESS_REGISTER_DECODE_BITS_64: u64 = 0xffff_ffff_ffff_fff0;
/// The address bits of an I/O BAR: everything above the space bit and the reserved bit.
const BASE_ADDRESS_REGISTER_DECODE_BITS_INPUT_OUTPUT: u64 = 0xffff_fffc;
/// The address bits of an I/O BAR that decodes 16 bits, as the specification lets one do: the
/// upper half reads back zero after the probe.
const BASE_ADDRESS_REGISTER_DECODE_BITS_INPUT_OUTPUT_16: u64 = 0xfffc;

/// **A BAR's size from the address bits that stayed set after the all-ones probe.** The
/// size is the lowest set bit, as OpenBSD's `PCI_MAPREG_MEM_SIZE` (`mr & -mr`) and Linux's
/// `pci_size` compute it. `decode_bits` is the BAR's width, one of the `BASE_ADDRESS_REGISTER_DECODE_BITS_`
/// constants, and `mask` must already be masked by it. The lowest set bit is taken as
/// `1 << trailing_zeros`, since `isolate_lowest_one` is not yet stable on the toolchain the Kani
/// proofs build with.
///
/// The probe can only describe a size if every address bit from that lowest one to the top of
/// the width is writable, so any other mask is refused rather than sized: `!mask + 1` gives a
/// size that is not a power of two for a mask with a hole, and one near `u64::MAX` for a 64-bit
/// BAR whose upper half reads zero.
fn size_from_mask(mask: u64, decode_bits: u64) -> Result<u64, MaskCause> {
    if mask == 0 {
        return Err(MaskCause::NoWritableBits);
    }
    let size = 1 << mask.trailing_zeros();
    if mask != decode_bits & !(size - 1) {
        return Err(MaskCause::NotContiguous);
    }
    Ok(size)
}

/// **What one base address register slot holds** (`BaseAddressRegisterSlot`, PCI Local Bus
/// Specification 3.0, section 6.2.5.1), as [`read_base_address_register`] and
/// [`read_base_address_registers`] answer it when the slot is not refused.
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[doc(alias = "BarSlot")]
#[doc(alias = "BAR slot")]
pub enum BaseAddressRegisterSlot {
    /// A register that decodes a region, sized.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "Bar")]
    Sized(BaseAddressRegister),
    /// The upper half of the 64-bit BAR in the slot before, which [`BaseAddressRegister`] already covers.
    /// Name: ratified 2026-12-16 (UTC).
    UpperHalf,
    /// A register wired to zero: it reads zero before the size probe and after it, type bits
    /// included, so the function has no region here.
    /// Name: ratified 2026-12-16 (UTC).
    Unimplemented,
}

/// How many BAR slots a header layout has: six for an endpoint (type 0), two for a bridge (type
/// 1), and none for any other layout, whose BAR slots this crate does not know.
const fn base_address_register_slots(header_type: u8) -> u8 {
    match header_type {
        0 => 6,
        HEADER_TYPE_BRIDGE => 2,
        _ => 0,
    }
}

/// The register of BAR slot `slot`, 0 to 5: [`BASE_ADDRESS_REGISTER_0`] and the dwords after it.
const fn base_address_register_register(slot: u8) -> Register<u32> {
    Register::new(BASE_ADDRESS_REGISTER_0.offset() + slot as u32 * 4)
}

/// Whether a BAR register's value states a 64-bit memory BAR: bit 0 clear, type bits `0b10`.
const fn states_64_bit_memory(register: u32) -> bool {
    register & 1 == 0 && register & 0b110 == 0b100
}

/// **Read and size the base address register in `slot`** (`read_base_address_register`, PCI Local
/// Bus Specification 3.0, section 6.2.5.1): slot 0 is [`BASE_ADDRESS_REGISTER_0`], and a header
/// has six slots for an endpoint (type 0) and two for a bridge (type 1). A slot that is the
/// upper half of a 64-bit BAR is found by reading the registers before it, without a probe, and
/// answers [`BaseAddressRegisterSlot::UpperHalf`]. Sizing is the write-all-ones probe of section
/// 6.2.5.1: write all ones, read back the writable bits, restore the original. Memory and input
/// and output decoding are cleared in the command register for each probe and restored after it,
/// as OpenBSD and Linux do; a caller sizes only functions nothing is using.
///
/// An unimplemented BAR reads zero before the probe and zero after the all-ones write, type bits
/// included: the hardware wires it to zero, and it answers [`BaseAddressRegisterSlot::Unimplemented`]. Any other
/// register that keeps no address bit set after the write is refused. One that ignores the write
/// and keeps a nonzero address is sized from what it reads back, so it is usually refused as
/// [`BaseAddressRegisterError::MaskNotContiguous`]. An I/O BAR whose upper half reads back zero decodes 16 bits
/// of port address, as the specification lets it, and is sized over those.
///
/// Prior art: OpenBSD's `pci_mapreg_info` (`sys/dev/pci/pci_map.c`, revision 1.33) sizes one
/// register; [`read_base_address_registers`] is the loop of `pci_probe_device` (`sys/dev/pci/pci.c`).
///
/// Sizing is all it does; it never programs or assigns a base address, and a caller relocating a window writes the assignment itself.
/// # Errors
///
/// [`BaseAddressRegisterError::NotServed`] when the address is in a segment group the access does not serve,
/// before any register is read; [`BaseAddressRegisterError::SlotOutOfRange`] when the header lacks the slot; and
/// any other [`BaseAddressRegisterError`] when the register cannot be sized.
/// # Examples
///
/// ```
/// use pci_configuration_space::{BaseAddressRegisterError, BaseAddressRegisterSlot, BusDeviceFunction, ConfigurationAccess, Register, read_base_address_register};
///
/// struct Empty;
/// impl ConfigurationAccess for Empty {
///     fn read_u32(&self, _: BusDeviceFunction, _: Register<u32>) -> u32 { 0 }
///     fn write_u32(&self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
/// let function = BusDeviceFunction::new(0, 1, 0).unwrap();
/// assert_eq!(read_base_address_register(function, &Empty, 0), Ok(BaseAddressRegisterSlot::Unimplemented));
/// assert!(matches!(read_base_address_register(function, &Empty, 6), Err(BaseAddressRegisterError::SlotOutOfRange { .. })));
/// ```
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "read_bar")]
pub fn read_base_address_register<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &A,
    slot: usize,
) -> Result<BaseAddressRegisterSlot, BaseAddressRegisterError> {
    ensure_served(bus_device_function.segment_group(), access)
        .map_err(BaseAddressRegisterError::not_served)?;
    let slots = base_address_register_slots(header_type(bus_device_function, access));
    if slot >= usize::from(slots) {
        return Err(BaseAddressRegisterError::SlotOutOfRange { slot });
    }
    // The slot is an upper half when the slot before is the lower half of a 64-bit BAR, and the
    // slot before is a lower half only when it is not itself an upper half, so the registers are
    // read from slot 0. At most five reads, and no writes.
    let mut upper_half = false;
    for before in 0..slot {
        upper_half = !upper_half
            && states_64_bit_memory(access.read_u32(
                bus_device_function,
                base_address_register_register(before as u8),
            ));
    }
    if upper_half {
        return Ok(BaseAddressRegisterSlot::UpperHalf);
    }
    probe_base_address_register(bus_device_function, access, slot as u8, slots).0
}

/// **Every base address register slot of a function, in slot order**
/// (`read_base_address_registers`, PCI Local Bus Specification 3.0, section 6.2.5.1): an iterator
/// that holds `access` and yields one item per slot of the header, six for an endpoint (type 0),
/// two for a bridge (type 1) and none for any other layout. Item `i` is what [`read_base_address_register`] answers for slot `i`, so
/// [`Iterator::enumerate`] gives each item its slot. A refused slot is an `Err` in its place, and
/// the slots after it are still read. It reads the header type on its first step and probes one
/// slot per step, both registers of a 64-bit BAR, so a caller that stops early probes no further.
/// Sizing is all it does; the crate never programs or assigns a base address.
/// # Examples
///
/// ```
/// use pci_configuration_space::{BASE_ADDRESS_REGISTER_0, BaseAddressRegisterSlot, BusDeviceFunction, ConfigurationAccess, Register, read_base_address_registers};
///
/// // BAR 0 is 4 KiB of memory at 0x4000_0000; the other slots are wired to zero.
/// struct OneRegion { probing: core::cell::Cell<bool> }
/// impl ConfigurationAccess for OneRegion {
///     fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         match (register, self.probing.get()) {
///             (BASE_ADDRESS_REGISTER_0, false) => 0x4000_0000,
///             (BASE_ADDRESS_REGISTER_0, true) => 0xffff_f000,
///             _ => 0,
///         }
///     }
///     fn write_u32(&self, _: BusDeviceFunction, register: Register<u32>, value: u32) {
///         self.probing.set(register == BASE_ADDRESS_REGISTER_0 && value == u32::MAX);
///     }
/// }
///
/// let function = BusDeviceFunction::new(0, 1, 0).unwrap();
/// let slots: Vec<_> = read_base_address_registers(function, &OneRegion { probing: core::cell::Cell::new(false) }).unwrap().collect();
/// let Ok(BaseAddressRegisterSlot::Sized(base_address_register)) = slots[0] else { panic!("BAR 0 was not sized") };
/// assert_eq!((base_address_register.base_bus_address(), base_address_register.size_bytes()), (0x4000_0000, 0x1000));
/// assert!(slots[1..].iter().all(|slot| *slot == Ok(BaseAddressRegisterSlot::Unimplemented)));
/// ```
/// # Errors
///
/// [`BaseAddressRegisterError::NotServed`] when the address is in a segment group the access does not serve, and
/// no slot is read. An item is an `Err` for any [`BaseAddressRegisterError`] that [`read_base_address_register`] answers for its
/// slot, except [`BaseAddressRegisterError::SlotOutOfRange`]: the iterator stops at the header's last slot.
/// Name: ratified 2026-12-16 (UTC).
#[must_use = "the iterator reads nothing until it is iterated"]
#[doc(alias = "read_bars")]
pub fn read_base_address_registers<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &A,
) -> Result<BaseAddressRegisters<'_, A>, BaseAddressRegisterError> {
    ensure_served(bus_device_function.segment_group(), access)
        .map_err(BaseAddressRegisterError::not_served)?;
    Ok(BaseAddressRegisters {
        access,
        bus_device_function,
        slots: None,
        slot: 0,
        upper_half: false,
    })
}

/// **The iterator [`read_base_address_registers`] returns** (`BaseAddressRegisters`, PCI Local Bus
/// Specification 3.0, section 6.2.5.1): one `Result<BaseAddressRegisterSlot,
/// BaseAddressRegisterError>` per base address register slot of the header. It holds the access
/// for as long as it lives.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "Bars")]
pub struct BaseAddressRegisters<'a, A: ConfigurationAccess + ?Sized> {
    access: &'a A,
    bus_device_function: BusDeviceFunction,
    /// How many slots the header has; `None` until the first step reads the header type.
    slots: Option<u8>,
    /// The next slot to answer.
    slot: u8,
    /// Whether `slot` is the upper half of the 64-bit BAR before it.
    upper_half: bool,
}

impl<A: ConfigurationAccess + ?Sized> Iterator for BaseAddressRegisters<'_, A> {
    type Item = Result<BaseAddressRegisterSlot, BaseAddressRegisterError>;

    fn next(&mut self) -> Option<Self::Item> {
        let slots = *self.slots.get_or_insert_with(|| {
            base_address_register_slots(header_type(self.bus_device_function, self.access))
        });
        if self.slot >= slots {
            return None;
        }
        let slot = self.slot;
        self.slot += 1;
        if core::mem::take(&mut self.upper_half) {
            return Some(Ok(BaseAddressRegisterSlot::UpperHalf));
        }
        let (answer, is_64_bit) =
            probe_base_address_register(self.bus_device_function, self.access, slot, slots);
        self.upper_half = is_64_bit;
        Some(answer)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self.slots {
            Some(slots) => {
                let left = usize::from(slots.saturating_sub(self.slot));
                (left, Some(left))
            }
            None => (0, Some(6)),
        }
    }
}

impl<A: ConfigurationAccess + ?Sized> core::iter::FusedIterator for BaseAddressRegisters<'_, A> {}

impl<A: ConfigurationAccess + ?Sized> fmt::Debug for BaseAddressRegisters<'_, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BaseAddressRegisters")
            .field("bus_device_function", &self.bus_device_function)
            .field("slots", &self.slots)
            .field("slot", &self.slot)
            .finish_non_exhaustive()
    }
}

/// **Probe and size the register in `slot`**, which the caller knows is not an upper half and is
/// below `slots`. Also answers whether the register states a 64-bit BAR, refused or not, since the
/// slot after one is its upper half either way.
fn probe_base_address_register<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &A,
    slot: u8,
    slots: u8,
) -> (
    Result<BaseAddressRegisterSlot, BaseAddressRegisterError>,
    bool,
) {
    let register = base_address_register_register(slot);
    let offset = register.offset();
    let original = access.read_u32(bus_device_function, register);
    let space = if original & 1 != 0 {
        BaseAddressRegisterSpace::Io
    } else {
        BaseAddressRegisterSpace::Memory
    };
    let is_64_bit = states_64_bit_memory(original);
    let is_prefetchable = space == BaseAddressRegisterSpace::Memory && original & 0b1000 != 0;
    if is_64_bit && slot + 1 == slots {
        // Refused before the probe, so the register after the last slot is never written.
        return (
            Err(BaseAddressRegisterError::SixtyFourBitInLastSlot { offset }),
            is_64_bit,
        );
    }

    // Decoding is off while the register holds all ones: a register that reads all ones for a
    // moment would otherwise decode at the top of the address space while the function still
    // answers (OpenBSD `obsd_pci_mem_find` and Linux `__pci_read_base` do the same). The command
    // word is restored after the last write, and only when it changed.
    let command_before = command(bus_device_function, access);
    let command_decode_bits = COMMAND_MEMORY_SPACE_ENABLE | COMMAND_IO_SPACE_ENABLE;
    let decoding = command_before & command_decode_bits != 0;
    if decoding {
        write_command(
            bus_device_function,
            access,
            command_before & !command_decode_bits,
        );
    }
    access.write_u32(bus_device_function, register, u32::MAX);
    let mask_lo = access.read_u32(bus_device_function, register);
    access.write_u32(bus_device_function, register, original);

    let (base, mask, decode_bits) = if is_64_bit {
        let high = base_address_register_register(slot + 1);
        let original_high = access.read_u32(bus_device_function, high);
        access.write_u32(bus_device_function, high, u32::MAX);
        let mask_hi = access.read_u32(bus_device_function, high);
        access.write_u32(bus_device_function, high, original_high);
        (
            ((original_high as u64) << 32)
                | (original as u64 & BASE_ADDRESS_REGISTER_DECODE_BITS_32),
            (((mask_hi as u64) << 32) | mask_lo as u64) & BASE_ADDRESS_REGISTER_DECODE_BITS_64,
            BASE_ADDRESS_REGISTER_DECODE_BITS_64,
        )
    } else if space == BaseAddressRegisterSpace::Io {
        let decode_bits = if mask_lo & 0xffff_0000 == 0 {
            BASE_ADDRESS_REGISTER_DECODE_BITS_INPUT_OUTPUT_16
        } else {
            BASE_ADDRESS_REGISTER_DECODE_BITS_INPUT_OUTPUT
        };
        (
            original as u64 & decode_bits,
            mask_lo as u64 & decode_bits,
            decode_bits,
        )
    } else {
        (
            original as u64 & BASE_ADDRESS_REGISTER_DECODE_BITS_32,
            mask_lo as u64 & BASE_ADDRESS_REGISTER_DECODE_BITS_32,
            BASE_ADDRESS_REGISTER_DECODE_BITS_32,
        )
    };

    if decoding {
        write_command(bus_device_function, access, command_before);
    }

    // An unimplemented BAR is hardwired to zero and reads back zero, type bits included.
    // That is an empty slot, not a malformed one.
    if original == 0 && mask_lo == 0 {
        return (Ok(BaseAddressRegisterSlot::Unimplemented), is_64_bit);
    }
    let sized = match size_from_mask(mask, decode_bits) {
        Ok(size) => base
            .checked_add(size)
            .map(|_| size)
            .ok_or(BaseAddressRegisterError::EndOverflows { offset }),
        Err(MaskCause::NoWritableBits) => Err(BaseAddressRegisterError::NoWritableBits { offset }),
        Err(MaskCause::NotContiguous) => {
            Err(BaseAddressRegisterError::MaskNotContiguous { offset })
        }
    };
    let answer = sized.map(|size_bytes| {
        BaseAddressRegisterSlot::Sized(BaseAddressRegister {
            base_bus_address: base,
            size_bytes,
            space,
            is_64_bit,
            is_prefetchable,
        })
    });
    (answer, is_64_bit)
}

#[cfg(kani)]
mod verification;

#[cfg(test)]
mod tests;
