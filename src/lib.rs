//! PCI configuration space: the decode logic, and none of the memory-mapped input and output. It
//! addresses a function in the enhanced configuration access mechanism (ECAM) window, walks a
//! machine's buses for functions, sizes a function's base address registers, and decodes its
//! capability lists, all through one [`ConfigurationAccess`] the caller implements. A host
//! operating system implements it over volatile accessors into the mapped ECAM window and a test
//! implements it over an array, which is why the crate tests on a host in milliseconds.
//!
//! A function is addressed by bus, device and function number and has 4 KiB of configuration space
//! at `(bus << 20) | (device << 15) | (function << 12)` in the flat ECAM window (PCI Express Base
//! Specification, "Enhanced Configuration Access Mechanism"). Its first 64 bytes are the standard
//! header (PCI Local Bus Specification 3.0, section 6.1): the ids, the command and status
//! registers, the class code, the base address registers (BAR) that say where its register blocks
//! live, and the pointer to its capability list. Message-signaled interrupts (MSI and MSI-X) and
//! the virtio vendor capabilities hang off that list.
//!
//! What the crate refuses to decode: a header of any type but 0 (an endpoint) and 1 (a PCI-to-PCI
//! bridge) has no BAR registers it knows, a 64-bit BAR in a header's last slot is refused, and a
//! BAR whose writable address bits are not contiguous is refused rather than sized. Every function
//! here is total: a device that answers every read with arbitrary bytes leaves the caller with a
//! bounded, well-formed answer, `None` or a refusal.
//!
//! # Examples
//!
//! See [`enumerate`] for finding a function, and [`InterruptPin::swizzle`] for the legacy
//! interrupt swizzle.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

// Compile the README's example as a documentation test, so it cannot drift from the code.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

use core::fmt;

/// **How the crate reaches a function's configuration space**: one dword read and one dword
/// write, at a byte offset into the function's 4 KiB.
///
/// A host operating system implements it over volatile accessors into its mapped ECAM window, at
/// `ecam_base + function.ecam_offset() + offset`; a test implements it over an array. The crate
/// only passes offsets that are multiples of four and below 4096, so an implementation needs no
/// alignment fix-up of its own.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess};
///
/// /// One function's configuration space, and nothing anywhere else.
/// struct OneFunction([u32; 1024]);
///
/// impl ConfigurationAccess for OneFunction {
///     fn read(&mut self, function: BusDeviceFunction, offset: u32) -> u32 {
///         if function.ecam_offset() == 0 { self.0[offset as usize / 4] } else { u32::MAX }
///     }
///     fn write(&mut self, function: BusDeviceFunction, offset: u32, value: u32) {
///         if function.ecam_offset() == 0 { self.0[offset as usize / 4] = value }
///     }
/// }
/// ```
#[doc(alias = "ConfigRegionAccess")]
pub trait ConfigurationAccess {
    /// Read the dword at byte `offset` of `function`'s configuration space. A function nobody
    /// occupies answers `0xffff_ffff`, as the hardware does.
    fn read(&mut self, function: BusDeviceFunction, offset: u32) -> u32;
    /// Write `value` to the dword at byte `offset` of `function`'s configuration space.
    fn write(&mut self, function: BusDeviceFunction, offset: u32, value: u32);
}

/// A function's address: bus, device and function number.
///
/// The ECAM window and the PCI Express requester id both pack these three fields as
/// `bus:8 | device:5 | function:3`. [`BusDeviceFunction::new`] refuses a device number above 31
/// and a function number above 7, so every value of the type names exactly one function.
#[doc(alias = "Bdf")]
#[doc(alias = "BDF")]
#[doc(alias = "bus device function")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusDeviceFunction {
    bus: u8,
    device: u8,
    function: u8,
}

impl BusDeviceFunction {
    /// The function at `bus`, `device` and `function`.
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
    /// use pci_configuration_space::{BusDeviceFunction, BusDeviceFunctionError};
    ///
    /// let disk = BusDeviceFunction::new(0, 1, 0).unwrap();
    /// assert_eq!((disk.bus(), disk.device(), disk.function()), (0, 1, 0));
    ///
    /// // Device 33 is not device 1: a five-bit field has no room for it.
    /// assert!(matches!(
    ///     BusDeviceFunction::new(0, 33, 0),
    ///     Err(BusDeviceFunctionError::DeviceOutOfRange { device: 33, .. })
    /// ));
    /// ```
    pub const fn new(bus: u8, device: u8, function: u8) -> Result<Self, BusDeviceFunctionError> {
        if device > 31 {
            return Err(BusDeviceFunctionError::DeviceOutOfRange { device });
        }
        if function > 7 {
            return Err(BusDeviceFunctionError::FunctionOutOfRange { function });
        }
        Ok(BusDeviceFunction {
            bus,
            device,
            function,
        })
    }

    /// The bus number, 0 to 255.
    #[must_use]
    pub const fn bus(self) -> u8 {
        self.bus
    }

    /// The device number on the bus, 0 to 31.
    #[must_use]
    pub const fn device(self) -> u8 {
        self.device
    }

    /// The function number in the device, 0 to 7.
    #[must_use]
    pub const fn function(self) -> u8 {
        self.function
    }

    /// The function's byte offset inside the ECAM window: 4 KiB per function, laid out
    /// `bus:8 | device:5 | function:3 | offset:12`. This shift-and-or is the ECAM layout, and the
    /// result is below `0x1000_0000`, the size of a 256-bus window.
    #[doc(alias = "enhanced configuration access mechanism")]
    pub const fn ecam_offset(self) -> u32 {
        ((self.bus as u32) << 20) | ((self.device as u32) << 15) | ((self.function as u32) << 12)
    }

    /// The **PCI Express (PCIe) requester id**: the 16-bit `bus:8 | device:5 | function:3` a function stamps on
    /// every memory transaction it issues (PCI Express Base Specification, "Requester ID"), and
    /// the key an input and output memory management unit looks a device up by: the Arm System Memory Management Unit version 3 (SMMUv3)
    /// `StreamID` and the RISC-V input and output memory management unit (IOMMU) `device_id` are both this number when the machine's
    /// `iommu-map` is the identity.
    pub const fn requester_id(self) -> u16 {
        ((self.bus as u16) << 8) | ((self.device as u16) << 3) | (self.function as u16)
    }
}

/// **Why [`BusDeviceFunction::new`] refused a number.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BusDeviceFunctionError {
    /// The device number is above 31, so the five bits of its field cannot hold it.
    #[non_exhaustive]
    DeviceOutOfRange {
        /// The device number given.
        device: u8,
    },
    /// The function number is above 7, so the three bits of its field cannot hold it.
    #[non_exhaustive]
    FunctionOutOfRange {
        /// The function number given.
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

/// Byte offset of the Vendor ID and Device ID dword in the standard header (PCI Local Bus
/// Specification 3.0, section 6.2.1): the vendor in the low half, the device in the high half. A
/// vendor of `0xffff` means no function answers.
pub const VENDOR_ID_REGISTER: u32 = 0x00;
/// Byte offset of the Command and Status dword (section 6.2.2 and 6.2.3): the command register in
/// the low half and the status register in the high half. [`command`] and [`write_command`] read
/// and write the command half; the capability walks read the status half.
pub const COMMAND_REGISTER: u32 = 0x04;
/// Byte offset of the Class Code and Revision ID dword (section 6.2.4): the 24-bit class code over
/// the 8-bit revision id. The dword read at this offset, shifted right by 8, is the class code.
pub const CLASS_REVISION_REGISTER: u32 = 0x08;
/// Byte offset of the dword that holds the Header Type byte (section 6.2.5) in its third byte:
/// cache line size, latency timer, header type, built-in self test. [`header_type`] reads it.
const HEADER_TYPE_DWORD: u32 = 0x0c;
/// Byte offset of Base Address Register 0 (section 6.2.5.1); the six BAR registers of a type-0 header follow
/// at four-byte steps.
pub const BAR0_REGISTER: u32 = 0x10;
/// Byte offset of the Capabilities Pointer byte (section 6.7): where the capability list starts.
pub const CAPABILITIES_POINTER_REGISTER: u32 = 0x34;
/// Byte offset of the dword that holds the Interrupt Pin byte (section 6.2.4) in its second byte:
/// interrupt line, interrupt pin, minimum grant, maximum latency. [`interrupt_pin`] reads it.
const INTERRUPT_DWORD: u32 = 0x3c;

/// **Header type 1: a PCI-to-PCI bridge**, which is what a PCI Express root port and every switch
/// port present themselves as (PCI-to-PCI Bridge Architecture Specification 1.2, section 3.2). The
/// low seven bits of the header type byte are the layout code (0 an endpoint, 1 a bridge, 2 the
/// long-dead `CardBus` shape), which [`header_type`] returns; bit 7 is the multifunction flag. A
/// bridge's header has two BAR slots where an endpoint has six, and where an endpoint's third BAR
/// sits it carries [`BUS_NUMBERS_REGISTER`] instead.
pub const HEADER_TYPE_BRIDGE: u8 = 1;

/// **Where a type-1 header states the buses behind it**: the primary, secondary and subordinate
/// bus numbers in the low three bytes of the dword at 0x18, then the secondary latency timer
/// (PCI-to-PCI Bridge Architecture Specification 1.2, section 3.2). Firmware writes these during
/// its own enumeration and they are the only record of the topology that exists; nothing derives
/// them, and software that does not read them cannot find a device behind a root port. See
/// [`bridge_buses`].
pub const BUS_NUMBERS_REGISTER: u32 = 0x18;

/// Command register bit 1, Memory Space Enable (PCI Local Bus Specification 3.0, section 6.2.2):
/// the function responds to memory accesses that hit its BAR registers.
pub const COMMAND_MEMORY_SPACE_ENABLE: u16 = 1 << 1;
/// Command register bit 2, Bus Master Enable (section 6.2.2). Bus mastering is direct memory access (DMA) permission at
/// the PCI level: without it the function cannot issue a single memory transaction. A caller that
/// polices where the DMA goes sets this bit last, after its own checks are in place.
pub const COMMAND_BUS_MASTER_ENABLE: u16 = 1 << 2;

/// Status register bit 4, Capabilities List (PCI Local Bus Specification 3.0, section 6.2.3): this
/// function has a capability list.
const STATUS_CAPABILITIES_LIST: u16 = 1 << 4;

/// **The header layout code of `function`**, with the multifunction bit masked off: 0 an
/// endpoint, [`HEADER_TYPE_BRIDGE`] a bridge (PCI Local Bus Specification 3.0, section 6.2.1).
/// Masked here rather than at every call site, because an unmasked comparison against 1 misses
/// every multifunction bridge, which is what a switch's upstream port is.
pub fn header_type<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
) -> u8 {
    header_type_byte(function, access) & 0x7f
}

/// **Whether `function`'s device reports itself multifunction**: bit 7 of its header type byte,
/// which decides whether functions 1 to 7 of the device exist at all (PCI Local Bus Specification
/// 3.0, section 6.2.1). It is meaningful on function 0.
pub fn is_multifunction<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
) -> bool {
    header_type_byte(function, access) & 0x80 != 0
}

/// The whole header type byte, multifunction bit included.
fn header_type_byte<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
) -> u8 {
    (access.read(function, HEADER_TYPE_DWORD) >> 16) as u8
}

/// **`function`'s command register** (PCI Local Bus Specification 3.0, section 6.2.2): the low
/// half of the dword at [`COMMAND_REGISTER`].
pub fn command<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
) -> u16 {
    access.read(function, COMMAND_REGISTER) as u16
}

/// **Write `function`'s command register.** The status register shares the dword, and its error
/// bits clear when a one is written to them, so the write carries zeros in the status half and
/// leaves every status bit as it was.
pub fn write_command<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
    command: u16,
) {
    access.write(function, COMMAND_REGISTER, u32::from(command));
}

/// **A legacy interrupt pin**, interrupt A to interrupt D (PCI Local Bus
/// Specification 3.0, section 6.2.4).
/// The discriminant is the Interrupt Pin register's own encoding, 1 to 4, so `pin as u8` is what
/// the register reads.
#[doc(alias = "INTx")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum InterruptPin {
    /// Interrupt A, register value 1.
    A = 1,
    /// Interrupt B, register value 2.
    B = 2,
    /// Interrupt C, register value 3.
    C = 3,
    /// Interrupt D, register value 4.
    D = 4,
}

impl InterruptPin {
    /// **The pin this one arrives on at the far side of a bridge**, for a function at device
    /// `function.device()` on the bridge's secondary bus: pin `p` of device `d` becomes pin
    /// `(p - 1 + d) % 4 + 1` (PCI-to-PCI Bridge Architecture Specification 1.2, section 9.1). The
    /// same rotation is what a host bridge applies on a flat bus, so a function directly on the
    /// root bus is swizzled once, and one behind bridges is swizzled at each bridge on the way up,
    /// with each bridge's own device number, as Linux's `pci_swizzle_interrupt_pin` composes it.
    /// Which interrupt input the final pin reaches is the host bridge's map, which the caller holds
    /// (on a device-tree machine, its `interrupt-map`).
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
    #[doc(alias = "irq")]
    #[must_use]
    pub const fn swizzle(self, function: BusDeviceFunction) -> InterruptPin {
        match (self as u8 - 1 + function.device() % 4) % 4 {
            0 => InterruptPin::A,
            1 => InterruptPin::B,
            2 => InterruptPin::C,
            _ => InterruptPin::D,
        }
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
pub fn interrupt_pin<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
) -> Result<Option<InterruptPin>, InterruptPinError> {
    match (access.read(function, INTERRUPT_DWORD) >> 8) as u8 {
        0 => Ok(None),
        1 => Ok(Some(InterruptPin::A)),
        2 => Ok(Some(InterruptPin::B)),
        3 => Ok(Some(InterruptPin::C)),
        4 => Ok(Some(InterruptPin::D)),
        value => Err(InterruptPinError::Reserved { value }),
    }
}

/// **Why [`interrupt_pin`] refused a function's Interrupt Pin register.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InterruptPinError {
    /// The register reads above 4, a value the specification reserves.
    #[non_exhaustive]
    Reserved {
        /// What the register read.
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BridgeBuses {
    primary: u8,
    secondary: u8,
    subordinate: u8,
}

impl BridgeBuses {
    /// The bus the bridge itself sits on.
    #[must_use]
    pub const fn primary(&self) -> u8 {
        self.primary
    }

    /// The bus directly behind the bridge.
    #[must_use]
    pub const fn secondary(&self) -> u8 {
        self.secondary
    }

    /// The highest bus number behind the bridge.
    #[must_use]
    pub const fn subordinate(&self) -> u8 {
        self.subordinate
    }
}

/// Decode the three bus numbers of a type-1 header. Total for any device response: it is three
/// byte fields of one dword and there is no arithmetic to overflow.
pub fn bridge_buses<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
) -> BridgeBuses {
    let word = access.read(bus_device_function, BUS_NUMBERS_REGISTER);
    BridgeBuses {
        primary: (word & 0xff) as u8,
        secondary: ((word >> 8) & 0xff) as u8,
        subordinate: ((word >> 16) & 0xff) as u8,
    }
}

/// **One function the walk met**, with everything a census needs to print and everything the
/// walk itself needs to decide where to go next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Function {
    bus_device_function: BusDeviceFunction,
    vendor: u16,
    device: u16,
    class: u32,
    header_type: u8,
    multifunction: bool,
    bridge: Option<BridgeBuses>,
}

impl Function {
    /// Where the function lives.
    #[must_use]
    pub const fn bus_device_function(&self) -> BusDeviceFunction {
        self.bus_device_function
    }

    /// The Vendor ID half of the first header dword (PCI Local Bus Specification 3.0, section 6.2.1).
    #[must_use]
    pub const fn vendor(&self) -> u16 {
        self.vendor
    }

    /// The Device ID half of the first header dword.
    #[must_use]
    pub const fn device(&self) -> u16 {
        self.device
    }

    /// Class over subclass over programming interface, 24 bits: the dword at
    /// [`CLASS_REVISION_REGISTER`] shifted right by 8. The one thing on the bus that says what a
    /// function *is* rather than who made it.
    #[must_use]
    pub const fn class(&self) -> u32 {
        self.class
    }

    /// The header layout code, **with the multifunction bit already masked off**: 0 an endpoint,
    /// [`HEADER_TYPE_BRIDGE`] a bridge, as [`header_type`] reads it.
    #[must_use]
    pub const fn header_type(&self) -> u8 {
        self.header_type
    }

    /// Whether this function's device reported itself multifunction, which is the bit that
    /// decides whether functions 1 to 7 were probed at all.
    #[must_use]
    pub const fn is_multifunction(&self) -> bool {
        self.multifunction
    }

    /// The buses behind it, for a bridge; `None` for an endpoint.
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
    /// A queue holding bus 0 alone. Bus 0 is the root complex and is where every PCI topology
    /// starts; it is marked seen so a bridge that names it (a firmware bug, or an unconfigured
    /// header) cannot put it in twice.
    fn from_the_root() -> Self {
        let mut q = BusQueue {
            queue: [0; 256],
            seen: [0; 4],
            head: 0,
            tail: 1,
        };
        q.seen[0] = 1;
        q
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

    fn next_bus(&mut self) -> Option<u8> {
        (self.head < self.tail).then(|| {
            let bus = self.queue[self.head];
            self.head += 1;
            bus
        })
    }
}

/// **Walk the machine's PCI topology from bus 0, following bridges**, and call `f` once per
/// function found. `ceiling` is the exclusive bus-number bound the caller can actually *read*:
/// a bridge naming a secondary bus at or above it is reported (its [`Function`] carries the bus
/// numbers) but not descended into, because reading an unmapped bus is a fault rather than a
/// finding.
///
/// A bridge's bus numbers come from firmware and can name anything, a visited bus or its own
/// included, so the walk is a breadth-first queue over a 256-bit visited set: **each bus is scanned
/// at most once**, a cycle terminates, and nothing recurses or allocates (the queue is a 256-byte
/// array). Walking the bridges, rather than assuming bus 0 is the whole machine, is what finds a
/// device behind a PCI Express root port.
///
/// A `ceiling` of 0 reads nothing and never calls `f`. A `ceiling` above 256 is treated as 256,
/// since a bus number is eight bits. A `ceiling` of 1 scans bus 0 alone and reports each bridge on
/// it without entering it, which is what [`enumerate`] does.
pub fn walk<A: ConfigurationAccess + ?Sized>(
    ceiling: u16,
    access: &mut A,
    f: &mut dyn FnMut(Function),
) {
    let ceiling = ceiling.min(256);
    if ceiling == 0 {
        return;
    }
    let mut buses = BusQueue::from_the_root();

    // At most 256 buses can ever be queued, so the queue runs dry within 256 turns. The bound
    // states that rather than trusting it: a queue that stopped advancing would scan the same bus
    // again and again, and this makes such a fault a wrong answer instead of a hang.
    for _ in 0..256 {
        let Some(bus) = buses.next_bus() else {
            break;
        };
        for device in 0..32 {
            let bus_device_function_zero = BusDeviceFunction {
                bus,
                device,
                function: 0,
            };
            if access.read(bus_device_function_zero, VENDOR_ID_REGISTER) & 0xffff == 0xffff {
                continue; // empty slot: one config read, which is the whole point of this guard
            }
            let multifunction = is_multifunction(bus_device_function_zero, access);
            let functions = if multifunction { 8 } else { 1 };
            for function in 0..functions {
                let bus_device_function = BusDeviceFunction {
                    bus,
                    device,
                    function,
                };
                let id = access.read(bus_device_function, VENDOR_ID_REGISTER);
                if id & 0xffff == 0xffff {
                    continue;
                }
                let header_type = header_type(bus_device_function, access);
                let bridge = (header_type == HEADER_TYPE_BRIDGE).then(|| {
                    let behind = bridge_buses(bus_device_function, access);
                    // Bus 0 is the root complex and is already the walk's starting point, so a
                    // bridge reporting secondary 0 is one firmware never configured rather than a
                    // second route to the top of the tree. Descending on it would be harmless
                    // (bus 0 is in `seen`) and reporting it as a subtree would not be.
                    if behind.secondary != 0 && (behind.secondary as u16) < ceiling {
                        buses.enqueue(behind.secondary);
                    }
                    behind
                });
                f(Function {
                    bus_device_function,
                    vendor: (id & 0xffff) as u16,
                    device: (id >> 16) as u16,
                    class: access.read(bus_device_function, CLASS_REVISION_REGISTER) >> 8,
                    header_type,
                    multifunction,
                    bridge,
                });
            }
        }
    }
}

/// Every function the machine has, as (`BusDeviceFunction`, vendor, device): [`walk`] with the topology detail
/// dropped, which is all most callers want. `ceiling` is the exclusive bus bound the caller can
/// read; see [`walk`] for what happens at it.
///
/// # Examples
///
/// Enumerating a bus with no bus: a test's array stands in for the ECAM window.
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, VENDOR_ID_REGISTER, enumerate};
///
/// // A config space with exactly one function, a virtio block device at 00:01.0. Everything
/// // else reads 0xffff, which is the bus's way of saying nobody is home.
/// struct OneDisk;
///
/// impl ConfigurationAccess for OneDisk {
///     fn read(&mut self, function: BusDeviceFunction, offset: u32) -> u32 {
///         let disk = BusDeviceFunction::new(0, 1, 0).unwrap();
///         match (function == disk, offset) {
///             (true, VENDOR_ID_REGISTER) => 0x1042_1af4, // device 0x1042 in the high half
///             (false, VENDOR_ID_REGISTER) => 0xffff_ffff,
///             _ => 0, // header type 0: single function, so functions 1 to 7 are skipped
///         }
///     }
///     fn write(&mut self, _: BusDeviceFunction, _: u32, _: u32) {}
/// }
///
/// let mut found = Vec::new();
/// enumerate(1, &mut OneDisk, &mut |bus_device_function, vendor, device| {
///     found.push((bus_device_function, vendor, device));
/// });
///
/// assert_eq!(found.len(), 1);
/// let (bus_device_function, vendor, device) = found[0];
/// assert_eq!((vendor, device), (0x1af4, 0x1042));
///
/// // ECAM addressing: 4 KiB per function, `bus:8 | device:5 | function:3 | offset:12`.
/// assert_eq!(bus_device_function.ecam_offset(), 1 << 15);
/// ```
pub fn enumerate<A: ConfigurationAccess + ?Sized>(
    ceiling: u16,
    access: &mut A,
    f: &mut dyn FnMut(BusDeviceFunction, u16, u16),
) {
    walk(ceiling, access, &mut |function| {
        f(
            function.bus_device_function,
            function.vendor,
            function.device,
        );
    });
}

/// Which address space a base address register decodes (PCI Local Bus Specification 3.0,
/// section 6.2.5.1): bit 0 of the register.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BarSpace {
    /// Memory space: bit 0 clear.
    Memory,
    /// I/O space, the port space of x86: bit 0 set.
    #[doc(alias = "io")]
    #[doc(alias = "I/O")]
    InputOutput,
}

/// One decoded Base Address Register: where the register block is, how big, which space it is
/// in, and how wide (PCI Local Bus Specification 3.0, section 6.2.5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bar {
    base_physical_address: u64,
    size_bytes: u64,
    space: BarSpace,
    is_64_bit: bool,
    is_prefetchable: bool,
}

impl Bar {
    /// The assigned base address (0 if firmware assigned nothing; the caller must then place it).
    /// It is the address a bus master puts on the bus; on a machine with no translation between the
    /// bus and the processor it is also the processor's physical address, which is what the name
    /// says. For an I/O BAR it is the port address.
    #[must_use]
    pub const fn base_physical_address(&self) -> u64 {
        self.base_physical_address
    }

    /// The region size in bytes, from the write-ones probe: a power of two of at least 16 for
    /// memory and at least 4 for I/O, and `base_physical_address + size_bytes` does not overflow.
    #[must_use]
    pub const fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    /// Whether the register decodes memory or I/O.
    #[must_use]
    pub const fn space(&self) -> BarSpace {
        self.space
    }

    /// A 64-bit BAR consumes two BAR slots; the caller's index bookkeeping needs to know. Always
    /// false for I/O.
    #[must_use]
    pub const fn is_64_bit(&self) -> bool {
        self.is_64_bit
    }

    /// Whether the region is prefetchable, bit 3 of a memory BAR: reads have no side effects, so
    /// a bridge may read ahead and a caller may map it write-combining. Always false for I/O.
    #[must_use]
    pub const fn is_prefetchable(&self) -> bool {
        self.is_prefetchable
    }
}

/// **Why [`read_bars`] refused a BAR.** A refused BAR is left out of the result, as if the slot
/// were empty, and the reason goes to the caller's `refused` closure so it can say why a function
/// came up without one. `offset` is the refused register's place in configuration space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BarError {
    /// The register answered the probe, but no address bit read back as one after the all-ones
    /// write, so there is no size. A register that reads zero both before and after the write is
    /// not refused: it is an unimplemented slot, and [`read_bars`] returns `None` for it silently.
    #[non_exhaustive]
    NoWritableBits {
        /// The register's byte offset in configuration space.
        offset: u32,
    },
    /// The writable address bits are not every bit from the lowest one up to the top of the
    /// BAR's width. A 64-bit BAR whose upper half reads back zero is this shape too.
    #[non_exhaustive]
    MaskNotContiguous {
        /// The register's byte offset in configuration space.
        offset: u32,
    },
    /// The assigned base plus the size passes the top of the 64-bit address space.
    #[non_exhaustive]
    EndOverflows {
        /// The register's byte offset in configuration space.
        offset: u32,
    },
    /// A 64-bit BAR in the header's last slot: its upper half would be the register after the
    /// BAR registers (the `CardBus` Card Information Structure (CIS) pointer on an endpoint), which is not a BAR.
    #[non_exhaustive]
    SixtyFourBitInLastSlot {
        /// The register's byte offset in configuration space.
        offset: u32,
    },
}

impl fmt::Display for BarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            BarError::NoWritableBits { offset } => write!(
                f,
                "base address register at {offset:#x} keeps no address bit after the size probe"
            ),
            BarError::MaskNotContiguous { offset } => write!(
                f,
                "base address register at {offset:#x} has writable address bits that are not contiguous"
            ),
            BarError::EndOverflows { offset } => write!(
                f,
                "base address register at {offset:#x} ends past the top of the address space"
            ),
            BarError::SixtyFourBitInLastSlot { offset } => write!(
                f,
                "base address register at {offset:#x} is 64-bit in the header's last slot"
            ),
        }
    }
}

impl core::error::Error for BarError {}

/// A probe's mask was not one [`size_from_mask`] can size; [`read_bars`] adds the register's
/// offset to make it a [`BarError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MaskCause {
    NoWritableBits,
    NotContiguous,
}

/// The address bits of a 32-bit memory BAR: everything above the four type and prefetch bits.
const BAR_DECODE_BITS_32: u64 = 0xffff_fff0;
/// The address bits of a 64-bit memory BAR, both halves.
const BAR_DECODE_BITS_64: u64 = 0xffff_ffff_ffff_fff0;
/// The address bits of an I/O BAR: everything above the space bit and the reserved bit.
const BAR_DECODE_BITS_INPUT_OUTPUT: u64 = 0xffff_fffc;
/// The address bits of an I/O BAR that decodes 16 bits, as the specification lets one do: the
/// upper half reads back zero after the probe.
const BAR_DECODE_BITS_INPUT_OUTPUT_16: u64 = 0xfffc;

/// **A BAR's size from the address bits that stayed set after the all-ones probe.** The
/// size is the lowest set bit, as OpenBSD's `PCI_MAPREG_MEM_SIZE` (`mr & -mr`) and Linux's
/// `pci_size` compute it. `decode_bits` is the BAR's width, one of the `BAR_DECODE_BITS_`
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

/// Read and size the BAR registers of a header: six slots for an endpoint (type 0), two for a bridge
/// (type 1), and none for any other layout, whose BAR slots this crate does not know. Returns one
/// entry per **slot** (six), `None` for the upper half of a 64-bit BAR, for an unimplemented BAR,
/// for a slot past the header's last, and for a BAR it refused. A refusal also calls `refused`
/// with the slot and the reason.
///
/// An unimplemented BAR is one that reads zero before the probe and zero after the all-ones write,
/// type bits included: the hardware wires it to zero. Any other register that keeps no address
/// bit set after the write is refused as [`BarError::NoWritableBits`]. One that ignores the
/// write and keeps a nonzero address is sized from what it reads back, so it is usually refused as
/// [`BarError::MaskNotContiguous`]. An I/O BAR whose upper half reads back zero decodes 16 bits
/// of port address, as the specification lets it, and is sized over those.
///
/// Sizing is the dance PCI Local Bus Specification 3.0, section 6.2.5.1 prescribes: write all-ones,
/// read back the mask of writable bits (the low bits that stay zero encode the alignment and size),
/// restore the original. The function must be quiescent during this (memory decoding is off until
/// the command register enables it), which is why a caller sizes BAR registers before it enables the
/// function.
pub fn read_bars<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
    refused: &mut dyn FnMut(usize, BarError),
) -> [Option<Bar>; 6] {
    let mut out = [None; 6];
    let slots = match header_type(bus_device_function, access) {
        0 => 6,
        HEADER_TYPE_BRIDGE => 2,
        _ => 0,
    };
    // Set when the slot before was the lower half of a 64-bit BAR, whose upper half this slot is.
    // A flag rather than a two-slot step, so the loop is bounded by the six slots alone.
    let mut upper_half = false;
    for (i, slot) in out.iter_mut().enumerate().take(slots) {
        if core::mem::take(&mut upper_half) {
            continue;
        }
        let offset = BAR0_REGISTER + i as u32 * 4;
        let original = access.read(bus_device_function, offset);
        let space = if original & 1 != 0 {
            BarSpace::InputOutput
        } else {
            BarSpace::Memory
        };
        let is_64_bit = space == BarSpace::Memory && original & 0b110 == 0b100;
        let is_prefetchable = space == BarSpace::Memory && original & 0b1000 != 0;
        if is_64_bit && i + 1 == slots {
            // Refused before the probe, so the register after the last slot is never written.
            refused(i, BarError::SixtyFourBitInLastSlot { offset });
            continue;
        }

        access.write(bus_device_function, offset, u32::MAX);
        let mask_lo = access.read(bus_device_function, offset);
        access.write(bus_device_function, offset, original);

        let (base, mask, decode_bits) = if is_64_bit {
            let offset_high = offset + 4;
            let original_high = access.read(bus_device_function, offset_high);
            access.write(bus_device_function, offset_high, u32::MAX);
            let mask_hi = access.read(bus_device_function, offset_high);
            access.write(bus_device_function, offset_high, original_high);
            (
                ((original_high as u64) << 32) | (original as u64 & BAR_DECODE_BITS_32),
                (((mask_hi as u64) << 32) | mask_lo as u64) & BAR_DECODE_BITS_64,
                BAR_DECODE_BITS_64,
            )
        } else if space == BarSpace::InputOutput {
            let decode_bits = if mask_lo & 0xffff_0000 == 0 {
                BAR_DECODE_BITS_INPUT_OUTPUT_16
            } else {
                BAR_DECODE_BITS_INPUT_OUTPUT
            };
            (
                original as u64 & decode_bits,
                mask_lo as u64 & decode_bits,
                decode_bits,
            )
        } else {
            (
                original as u64 & BAR_DECODE_BITS_32,
                mask_lo as u64 & BAR_DECODE_BITS_32,
                BAR_DECODE_BITS_32,
            )
        };

        // An unimplemented BAR is hardwired to zero and reads back zero, type bits included.
        // That is an empty slot, not a malformed one.
        if !(original == 0 && mask_lo == 0) {
            let sized = match size_from_mask(mask, decode_bits) {
                Ok(size) => base
                    .checked_add(size)
                    .map(|_| size)
                    .ok_or(BarError::EndOverflows { offset }),
                Err(MaskCause::NoWritableBits) => Err(BarError::NoWritableBits { offset }),
                Err(MaskCause::NotContiguous) => Err(BarError::MaskNotContiguous { offset }),
            };
            match sized {
                Ok(size) => {
                    *slot = Some(Bar {
                        base_physical_address: base,
                        size_bytes: size,
                        space,
                        is_64_bit,
                        is_prefetchable,
                    });
                }
                Err(reason) => refused(i, reason),
            }
        }
        upper_half = is_64_bit;
    }
    out
}

/// The most entries of a capability list any walk in this crate follows. A list is a linked list
/// the function supplies, so a cycle or a very long chain must end the walk rather than hang the
/// caller that is enumerating hardware nobody has vetted. A conforming list fits: capabilities are
/// at least four bytes and live in the 192 bytes above the standard header, so it has at most 48
/// entries.
const CAPABILITY_HOPS: usize = 64;

/// **The one walk of a function's capability list** (PCI Local Bus Specification 3.0, section 6.7),
/// which [`virtual_io_capabilities`], [`msi_capability`] and [`msix_capability`] share so a single bound
/// and a single proof cover all three.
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
    let status = (access.read(bus_device_function, COMMAND_REGISTER) >> 16) as u16;
    if status & STATUS_CAPABILITIES_LIST == 0 {
        return None;
    }
    let mut at = access.read(bus_device_function, CAPABILITIES_POINTER_REGISTER) & 0xfc;
    for _ in 0..CAPABILITY_HOPS {
        if at == 0 {
            return None;
        }
        let head = access.read(bus_device_function, at);
        if let Some(answer) = visit(at, head, access) {
            return Some(answer);
        }
        at = (head >> 8) & 0xfc;
    }
    None
}

/// The virtio vendor capability id in a function's capability list (virtio 1.2, section 4.1.4).
const CAPABILITY_ID_VENDOR: u8 = 0x09;

/// The virtio vendor capability's `cfg_type` for the common configuration structure (virtio 1.2,
/// section 4.1.4).
#[doc(alias = "virtio")]
pub const VIRTUAL_IO_CAPABILITY_COMMON: u8 = 1;
/// The `cfg_type` for the notification structure: the doorbells (virtio 1.2, section 4.1.4.4).
#[doc(alias = "virtio")]
pub const VIRTUAL_IO_CAPABILITY_NOTIFY: u8 = 2;
/// The `cfg_type` for the interrupt status structure (virtio 1.2, section 4.1.4.5): one byte whose
/// read acknowledges a legacy interrupt.
#[doc(alias = "ISR")]
#[doc(alias = "virtio")]
pub const VIRTUAL_IO_CAPABILITY_INTERRUPT_STATUS: u8 = 3;
/// The `cfg_type` for the device-specific configuration structure (virtio 1.2, section 4.1.4.6).
#[doc(alias = "virtio")]
pub const VIRTUAL_IO_CAPABILITY_DEVICE: u8 = 4;

/// A virtio vendor capability, decoded (virtio 1.2, section 4.1.4, `struct virtio_pci_cap`): which
/// register block it names, and where that block lives as (BAR index, offset into the BAR,
/// length). `notify_offset_multiplier` is meaningful only for the notify capability: the doorbell
/// for queue N is at `offset + queue_notify_off * notify_offset_multiplier`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(alias = "virtio")]
pub struct VirtualIoCapability {
    /// Which structure this capability describes: one of the `VIRTUAL_IO_CAPABILITY_` constants, or a
    /// value a later specification adds.
    #[doc(alias = "cfg_type")]
    pub configuration_type: u8,
    /// The BAR index (0 to 5) that holds the structure.
    pub bar: u8,
    /// The structure's byte offset into that BAR.
    pub offset: u32,
    /// The structure's length in bytes. Mirrors the specification's `length` field.
    #[doc(alias = "length")]
    pub length_bytes: u32,
    /// The notify capability's `notify_off_multiplier`; 0 for every other capability.
    #[doc(alias = "notify_off_multiplier")]
    pub notify_offset_multiplier: u32,
}

/// Walk the capability list and call `f` for each **virtio vendor capability** (capability id
/// 0x09, virtio 1.2, section 4.1.4). The list walk and its 64-entry bound are the crate's one
/// capability walk, so a cycle in a hostile or broken function terminates instead of hanging.
///
/// A vendor capability states its own length in byte 2 (`cap_len`): the specification fixes 16
/// bytes as the least a vendor capability holds (20 for the notify one, which carries a
/// multiplier). One that states less is bad data, and the fields past its end belong to the next
/// entry, so it is skipped.
#[doc(alias = "virtio")]
pub fn virtual_io_capabilities<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
    f: &mut dyn FnMut(VirtualIoCapability),
) {
    capabilities(bus_device_function, access, |at, head, access| {
        let capability_id = (head & 0xff) as u8;
        let capability_length = (head >> 16) & 0xff;
        let configuration_type = ((head >> 24) & 0xff) as u8;
        let least_length = if configuration_type == VIRTUAL_IO_CAPABILITY_NOTIFY {
            20
        } else {
            16
        };
        if capability_id == CAPABILITY_ID_VENDOR && capability_length >= least_length {
            // struct virtio_pci_cap: u8 id, next, cap_len, cfg_type; u8 bar; 3 pad; u32 offset,
            // length; the notify capability carries one extra u32 after that.
            f(VirtualIoCapability {
                configuration_type,
                bar: (access.read(bus_device_function, at + 4) & 0xff) as u8,
                offset: access.read(bus_device_function, at + 8),
                length_bytes: access.read(bus_device_function, at + 12),
                notify_offset_multiplier: if configuration_type == VIRTUAL_IO_CAPABILITY_NOTIFY {
                    access.read(bus_device_function, at + 16)
                } else {
                    0
                },
            });
        }
        None::<()>
    });
}

/// A function has six base address registers, so an index read from a capability names one of
/// 0 to 5.
const BAR_SLOTS: u8 = 6;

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
#[doc(alias = "message signaled interrupt extended")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MsixCapability {
    capability_offset: u32,
    table_entries: u16,
    table_bar: u8,
    table_offset: u32,
    pending_bit_array_bar: u8,
    pending_bit_array_offset: u32,
}

impl MsixCapability {
    /// Where the capability structure starts in config space: nonzero, a multiple of four.
    #[must_use]
    pub const fn capability_offset(&self) -> u32 {
        self.capability_offset
    }

    /// How many table entries the function has. At least 1, at most 2048, by the field's own
    /// encoding (it holds the count minus one in eleven bits).
    #[must_use]
    pub const fn table_entries(&self) -> u16 {
        self.table_entries
    }

    /// Which BAR the vector table lives in: the base address register index, 0 to 5.
    #[must_use]
    pub const fn table_bar(&self) -> u8 {
        self.table_bar
    }

    /// The table's byte offset into that BAR. Eight-byte aligned by the field's encoding.
    #[must_use]
    pub const fn table_offset(&self) -> u32 {
        self.table_offset
    }

    /// Which BAR the pending bit array lives in, 0 to 5. Often the table's, sometimes not.
    #[must_use]
    pub const fn pending_bit_array_bar(&self) -> u8 {
        self.pending_bit_array_bar
    }

    /// The pending bit array's byte offset into that BAR. A driver that maps the page this sits on
    /// cannot aim an interrupt, but a caller may still deny the page, because the rule "never the
    /// pages the interrupt message lives on" is easier to check whole.
    #[must_use]
    pub const fn pending_bit_array_offset(&self) -> u32 {
        self.pending_bit_array_offset
    }

    /// **The capability's Message Control word** (PCI Local Bus Specification 3.0, section
    /// 6.8.2.3): [`MSIX_ENABLE`], [`MSIX_FUNCTION_MASK`] and the table size.
    pub fn message_control<A: ConfigurationAccess + ?Sized>(
        &self,
        function: BusDeviceFunction,
        access: &mut A,
    ) -> u16 {
        message_control(function, access, self.capability_offset)
    }

    /// **Write the capability's Message Control word.** It is the upper half of the capability's
    /// first dword, so the write rewrites the read-only id and next-pointer bytes with what they
    /// hold, which is what the hardware expects.
    pub fn write_message_control<A: ConfigurationAccess + ?Sized>(
        &self,
        function: BusDeviceFunction,
        access: &mut A,
        control: u16,
    ) {
        write_message_control(function, access, self.capability_offset, control);
    }
}

/// The Message Control word of the MSI or MSI-X capability at `capability_offset`: the upper half
/// of its first dword.
fn message_control<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
    capability_offset: u32,
) -> u16 {
    (access.read(function, capability_offset) >> 16) as u16
}

/// Write the Message Control word of the MSI or MSI-X capability at `capability_offset`, with the
/// id and next-pointer bytes rewritten as they read.
fn write_message_control<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
    capability_offset: u32,
    control: u16,
) {
    let head = access.read(function, capability_offset);
    access.write(
        function,
        capability_offset,
        (u32::from(control) << 16) | (head & 0xffff),
    );
}

/// **Why [`msix_capability`] refused the capability it found.** `offset` is where the capability
/// starts in configuration space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MsixCapabilityError {
    /// The table's BAR index is above 5, so it names no base address register.
    #[non_exhaustive]
    TableBarOutOfRange {
        /// Where the capability starts in configuration space.
        offset: u32,
        /// The index the capability states.
        bar: u8,
    },
    /// The pending bit array's BAR index is above 5, so it names no base address register.
    #[non_exhaustive]
    PendingBitArrayBarOutOfRange {
        /// Where the capability starts in configuration space.
        offset: u32,
        /// The index the capability states.
        bar: u8,
    },
}

impl fmt::Display for MsixCapabilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            MsixCapabilityError::TableBarOutOfRange { offset, bar } => write!(
                f,
                "MSI-X capability at {offset:#x} puts its table in base address register {bar}, which does not exist"
            ),
            MsixCapabilityError::PendingBitArrayBarOutOfRange { offset, bar } => write!(
                f,
                "MSI-X capability at {offset:#x} puts its pending bit array in base address register {bar}, which does not exist"
            ),
        }
    }
}

impl core::error::Error for MsixCapabilityError {}

/// The MSI-X capability id in a config-space capability list (PCI Local Bus Specification 3.0,
/// section 6.8.2).
pub const CAPABILITY_ID_MSIX: u8 = 0x11;

/// The MSI capability id in a config-space capability list (PCI Local Bus Specification 3.0,
/// section 6.8.1).
pub const CAPABILITY_ID_MSI: u8 = 0x05;

/// MSI Message Control bit 0: **MSI Enable** (PCI Local Bus Specification 3.0, section 6.8.1.3).
pub const MSI_ENABLE: u16 = 1 << 0;

/// MSI Message Control bit 7: the function takes a 64-bit message address, which moves the data
/// register from offset 8 to offset 12 (PCI Local Bus Specification 3.0, section 6.8.1.3).
pub const MSI_64_BIT: u16 = 1 << 7;

/// A function's **MSI capability** (PCI Local Bus Specification 3.0, section 6.8.1), decoded:
/// where it is, and where its message data register sits, which depends on whether the address is
/// 64-bit.
///
/// **Why this exists beside [`MsixCapability`]:** some functions have MSI and no MSI-X; one that
/// made it matter is the xHCI controller of an Intel chipset. MSI keeps its address and data in
/// config space rather than in a BAR, so a driver that maps every page of its BAR still cannot
/// reach them.
#[doc(alias = "message signaled interrupt")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MsiCapability {
    capability_offset: u32,
    is_64_bit: bool,
}

impl MsiCapability {
    /// Where the capability starts in config space: nonzero, a multiple of four.
    #[must_use]
    pub const fn capability_offset(&self) -> u32 {
        self.capability_offset
    }

    /// Whether the message address is 64 bits.
    #[must_use]
    pub const fn is_64_bit(&self) -> bool {
        self.is_64_bit
    }

    /// (`message_address_low`, PCI Local Bus Specification 3.0, section 6.8.1.4) Config-space offset
    /// of the Message Address register's low dword.
    #[doc(alias = "Message Address")]
    pub const fn message_address_low(&self) -> u32 {
        self.capability_offset + 4
    }

    /// Config-space offset of the Message Data register: 8 past the capability for a 32-bit
    /// address, 12 for a 64-bit one (section 6.8.1.5).
    pub const fn data(&self) -> u32 {
        self.capability_offset + if self.is_64_bit { 12 } else { 8 }
    }

    /// **The capability's Message Control word** (PCI Local Bus Specification 3.0, section
    /// 6.8.1.3): [`MSI_ENABLE`], [`MSI_64_BIT`] and the vector counts.
    pub fn message_control<A: ConfigurationAccess + ?Sized>(
        &self,
        function: BusDeviceFunction,
        access: &mut A,
    ) -> u16 {
        message_control(function, access, self.capability_offset)
    }

    /// **Write the capability's Message Control word.** It is the upper half of the capability's
    /// first dword, so the write rewrites the read-only id and next-pointer bytes with what they
    /// hold, which is what the hardware expects.
    pub fn write_message_control<A: ConfigurationAccess + ?Sized>(
        &self,
        function: BusDeviceFunction,
        access: &mut A,
        control: u16,
    ) {
        write_message_control(function, access, self.capability_offset, control);
    }
}

/// Find the **MSI capability** of `bus_device_function`, or `None`. The same bounded walk as [`msix_capability`]
/// and [`virtual_io_capabilities`]: at most 64 entries, so a cycle in the list ends the walk, and an
/// offset that is a multiple of four, since the list's pointers drop their low two bits.
pub fn msi_capability<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
) -> Option<MsiCapability> {
    capabilities(bus_device_function, access, |at, head, _| {
        ((head & 0xff) as u8 == CAPABILITY_ID_MSI).then(|| {
            let control = (head >> 16) as u16;
            MsiCapability {
                capability_offset: at,
                is_64_bit: control & MSI_64_BIT != 0,
            }
        })
    })
}

/// Message Control bit 15: **MSI-X Enable** (PCI Local Bus Specification 3.0, section 6.8.2.3).
/// Until it is set the function delivers its legacy interrupt pins.
pub const MSIX_ENABLE: u16 = 1 << 15;

/// Message Control bit 14: **Function Mask** (section 6.8.2.3). Set, every vector is masked
/// whatever its own per-entry control bit says. It is set at reset on some parts, so a driver
/// clears it explicitly.
pub const MSIX_FUNCTION_MASK: u16 = 1 << 14;

/// How many bytes one MSI-X table entry occupies: message address (64 bits), message data (32),
/// vector control (32) (PCI Local Bus Specification 3.0, section 6.8.2.7). Fixed by the
/// specification, not by the function.
pub const MSIX_ENTRY_BYTES: u64 = 16;

/// Vector control bit 0: this entry is masked (PCI Local Bus Specification 3.0, section 6.8.2.9).
/// An entry powers on masked, so unmasking is a deliberate act.
pub const MSIX_ENTRY_MASKED: u32 = 1;

/// Find the **MSI-X capability** of `bus_device_function`: `Ok(None)` if the function has none.
///
/// Same walk as [`virtual_io_capabilities`], and bounded the same way (64 hops), for the same reason: the
/// list is a function-supplied linked list, so a broken or hostile function must terminate the walk
/// rather than hang the caller that is enumerating it.
///
/// # Errors
///
/// [`MsixCapabilityError`] when the first MSI-X capability on the list puts its table or its
/// pending bit array in a base address register above 5. The walk stops at that capability.
pub fn msix_capability<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
) -> Result<Option<MsixCapability>, MsixCapabilityError> {
    capabilities(bus_device_function, access, |at, head, access| {
        ((head & 0xff) as u8 == CAPABILITY_ID_MSIX).then(|| {
            let control = (head >> 16) as u16;
            let table = access.read(bus_device_function, at + 4);
            let pending = access.read(bus_device_function, at + 8);
            let (table_bar, pending_bit_array_bar) = ((table & 0x7) as u8, (pending & 0x7) as u8);
            if table_bar >= BAR_SLOTS {
                return Err(MsixCapabilityError::TableBarOutOfRange {
                    offset: at,
                    bar: table_bar,
                });
            }
            if pending_bit_array_bar >= BAR_SLOTS {
                return Err(MsixCapabilityError::PendingBitArrayBarOutOfRange {
                    offset: at,
                    bar: pending_bit_array_bar,
                });
            }
            Ok(MsixCapability {
                capability_offset: at,
                // Bits 10:0 hold the count MINUS ONE, so a one-entry table reads as zero and the
                // maximum 2048-entry table reads as 0x7ff. Reading it as the count itself gives a
                // table one short of the truth on every function, and zero entries on a function that
                // has one, which is the shape of failure that looks like "no MSI-X here".
                table_entries: (control & 0x7ff) + 1,
                table_bar,
                table_offset: table & !0x7,
                pending_bit_array_bar,
                pending_bit_array_offset: pending & !0x7,
            })
        })
    })
    .transpose()
}

/// Machine-checked proofs, run with `cargo kani`.
///
/// A hostile or broken PCI function can return any bytes through the configuration access, and
/// the decode runs in the kernel, so the properties proved are the hostile-input ones: the walks
/// are total and a cycle in a capability list terminates. [`BusQueue`], which [`walk`] indexes by
/// what a device said, is proved for every sequence firmware could write, which no fixture can
/// show. The scan loops are bounded by literals and not proved: a bounded model checker does not
/// finish unrolling 256 buses of 32 devices, and the queue's bound settles the only part a device
/// controls. A harness of [`walk`] itself on a two-bus machine was tried and stopped after more
/// than twelve CPU-minutes without a result, so it is not kept. `enumerate` is [`walk`] with a
/// field dropped, so it has no proof of its own.
#[cfg(kani)]
mod verification {
    use super::*;

    /// A device that answers every read with arbitrary bytes and ignores every write.
    struct AnyDevice;

    impl ConfigurationAccess for AnyDevice {
        fn read(&mut self, _: BusDeviceFunction, _: u32) -> u32 {
            kani::any()
        }
        fn write(&mut self, _: BusDeviceFunction, _: u32, _: u32) {}
    }

    /// Any function the type admits.
    fn any_function() -> BusDeviceFunction {
        let made = BusDeviceFunction::new(kani::any(), kani::any(), kani::any());
        kani::assume(made.is_ok());
        made.unwrap()
    }

    /// Falsification: replayable `falsifications/verification.ecam_offset_stays_inside_the_window.patch`
    /// **ECAM addressing stays inside the window, and every value the constructor accepts names
    /// its own page.** Any bus, device and function the constructor accepts has its config page
    /// below the 256-bus window size (`0x1000_0000`), so `ecam_base + ecam_offset() + off` for
    /// off < 4096 cannot escape a correctly-sized mapping; and two different functions never share
    /// a page. This is the arithmetic the kernel's volatile accessors trust.
    #[kani::proof]
    fn ecam_offset_stays_inside_the_window() {
        let (bus, device, function) = (kani::any(), kani::any(), kani::any());
        match BusDeviceFunction::new(bus, device, function) {
            Ok(made) => {
                assert!(device < 32 && function < 8);
                assert!(made.ecam_offset() + 0xfff < 0x1000_0000);
                let other = any_function();
                assert!((made.ecam_offset() == other.ecam_offset()) == (made == other));
                assert!((made.requester_id() == other.requester_id()) == (made == other));
            }
            Err(_) => assert!(device >= 32 || function >= 8),
        }
    }

    /// Falsification: replayable `falsifications/verification.the_constructor_admits_exactly_the_numbers_that_fit.patch`
    /// **The constructor admits exactly the numbers that fit their fields**, and hands them back
    /// unchanged. A device number above 31 or a function number above 7 is refused with the
    /// variant that names it, so no value of the type is a second name for another function.
    #[kani::proof]
    fn the_constructor_admits_exactly_the_numbers_that_fit() {
        let (bus, device, function) = (kani::any(), kani::any(), kani::any());
        match BusDeviceFunction::new(bus, device, function) {
            Ok(made) => {
                assert!(device < 32 && function < 8);
                assert!((made.bus(), made.device(), made.function()) == (bus, device, function));
            }
            Err(BusDeviceFunctionError::DeviceOutOfRange { device: refused }) => {
                assert!(device >= 32 && refused == device);
            }
            Err(BusDeviceFunctionError::FunctionOutOfRange { function: refused }) => {
                assert!(device < 32 && function >= 8 && refused == function);
            }
        }
    }

    /// Falsification: replayable `falsifications/verification.the_interrupt_pin_register_is_read_as_a_pin_or_refused.patch`
    /// **The Interrupt Pin register reads as the pin it encodes, none, or a refusal**, for any
    /// value at all: 0 is no pin, 1 to 4 are the pin whose discriminant is that value, and every
    /// value above 4 is refused as reserved and carries the value read.
    #[kani::proof]
    fn the_interrupt_pin_register_is_read_as_a_pin_or_refused() {
        let register: u32 = kani::any();
        let value = (register >> 8) as u8;
        match interrupt_pin(any_function(), &mut Reads(register)) {
            Ok(None) => assert!(value == 0),
            Ok(Some(pin)) => assert!(pin as u8 == value),
            Err(InterruptPinError::Reserved { value: refused }) => {
                assert!(value > 4 && refused == value);
            }
        }
    }

    /// A device that answers every read with the same dword.
    struct Reads(u32);

    impl ConfigurationAccess for Reads {
        fn read(&mut self, _: BusDeviceFunction, _: u32) -> u32 {
            self.0
        }
        fn write(&mut self, _: BusDeviceFunction, _: u32, _: u32) {}
    }

    /// Falsification: replayable `falsifications/verification.the_swizzle_is_a_rotation_of_the_four_pins.patch`
    /// **The swizzle is a rotation of the four pins.** For any function, the four pins land on
    /// four different pins, so no two pins of one device share a line, and the rotation is by the
    /// device number modulo 4: pin A of device `d` lands `d % 4` pins on.
    #[kani::proof]
    #[doc(alias = "irq")]
    fn the_swizzle_is_a_rotation_of_the_four_pins() {
        let function = any_function();
        let pins = [
            InterruptPin::A,
            InterruptPin::B,
            InterruptPin::C,
            InterruptPin::D,
        ];
        let i: usize = kani::any();
        let j: usize = kani::any();
        kani::assume(i < 4 && j < 4 && i != j);
        assert!(pins[i].swizzle(function) != pins[j].swizzle(function));
        assert!(InterruptPin::A.swizzle(function) as u8 == function.device() % 4 + 1);
    }

    /// Falsification: replayable `falsifications/verification.read_bars_is_total_for_any_device.patch`
    /// **`read_bars` is total for any device responses, and every BAR it returns can be used.**
    /// The access returns arbitrary values on every call, standing in for a device that answers
    /// the size probe with garbage; the decode must never panic, and each BAR it keeps has a
    /// power-of-two size and an end that does not overflow, which is what the kernel's placement
    /// and bounds arithmetic rely on.
    #[kani::proof]
    #[kani::unwind(8)]
    fn read_bars_is_total_for_any_device() {
        let bars = read_bars(any_function(), &mut AnyDevice, &mut |_, _| {});
        for bar in bars.iter().flatten() {
            let least = match bar.space {
                BarSpace::Memory => 16,
                BarSpace::InputOutput => 4,
            };
            assert!(bar.size_bytes.is_power_of_two() && bar.size_bytes >= least);
            assert!(
                bar.base_physical_address
                    .checked_add(bar.size_bytes)
                    .is_some()
            );
        }
    }

    /// Falsification: replayable `falsifications/verification.a_bar_size_is_where_the_writable_bits_begin.patch`
    /// **A BAR size is the boundary between the bits a device ignores and the bits it decodes.**
    /// For any mask of any width: when a size comes back, every address bit at or above it is
    /// writable and every one below it is not, so the size is exactly the region the mask
    /// describes. And every mask that does describe a region, the width's address bits from some
    /// power of two up, gets that size back rather than a refusal.
    #[kani::proof]
    fn a_bar_size_is_where_the_writable_bits_begin() {
        let decode_bits = match kani::any::<u8>() % 4 {
            0 => BAR_DECODE_BITS_64,
            1 => BAR_DECODE_BITS_32,
            2 => BAR_DECODE_BITS_INPUT_OUTPUT,
            _ => BAR_DECODE_BITS_INPUT_OUTPUT_16,
        };
        let mask = kani::any::<u64>() & decode_bits;
        if let Ok(size) = size_from_mask(mask, decode_bits) {
            let bit: u32 = kani::any();
            kani::assume(bit < 64 && decode_bits & (1 << bit) != 0);
            assert_eq!(mask & (1 << bit) != 0, (1u64 << bit) >= size);
        }

        let shift: u32 = kani::any();
        kani::assume((2..64).contains(&shift) && decode_bits & (1 << shift) != 0);
        let region = 1u64 << shift;
        assert_eq!(
            size_from_mask(decode_bits & !(region - 1), decode_bits),
            Ok(region)
        );
    }

    /// Falsification: replayable `falsifications/verification.the_capability_walk_terminates_on_any_device.patch`
    /// **The capability walk terminates and never panics, even on a cyclic list.** The
    /// access returns arbitrary values, standing in for a device whose capability pointers
    /// form any graph at all; the walk visits at most 64 entries and the callback fires at
    /// most that often. This is the bounded-walk discipline (the virtqueue chain walk's twin)
    /// proved rather than argued.
    #[kani::proof]
    #[kani::unwind(66)]
    fn the_capability_walk_terminates_on_any_device() {
        let mut calls = 0u32;
        virtual_io_capabilities(any_function(), &mut AnyDevice, &mut |_| {
            calls += 1;
        });
        assert!(calls <= 64);
    }

    /// Falsification: replayable `falsifications/verification.the_msix_walk_terminates_and_bounds_its_table_size.patch`
    /// **The MSI-X capability walk terminates and its decoded capability is in range**, on any
    /// device response at all. The size field is eleven bits plus one, so the result is
    /// `1..=2048` and the `+ 1` cannot overflow a `u16`. A device that answers every config read with garbage must still leave the
    /// kernel with a bounded, non-panicking answer, because this walk runs during enumeration of
    /// hardware nobody has vetted.
    #[kani::proof]
    #[kani::unwind(66)]
    fn the_msix_walk_terminates_and_bounds_its_table_size() {
        if let Ok(Some(capability)) = msix_capability(any_function(), &mut AnyDevice) {
            assert!(capability.table_entries >= 1 && capability.table_entries <= 2048);
            assert!(capability.table_offset % 8 == 0);
        }
    }

    /// Falsification: replayable `falsifications/verification.a_decoded_msix_capability_names_one_of_the_six_bars.patch`
    /// **An MSI-X capability the walk returns names two of the six base address registers.** The
    /// BAR index fields are three bits wide, so a function can state 6 or 7; a caller indexes its
    /// six BAR slots with what comes back, and an index past them panics or maps the wrong register.
    /// Every capability that comes back has both indexes below 6, and a refusal names the index
    /// that was out of range.
    #[kani::proof]
    #[kani::unwind(66)]
    fn a_decoded_msix_capability_names_one_of_the_six_bars() {
        match msix_capability(any_function(), &mut AnyDevice) {
            Ok(Some(capability)) => {
                assert!(capability.table_bar < 6 && capability.pending_bit_array_bar < 6);
            }
            Ok(None) => {}
            Err(MsixCapabilityError::TableBarOutOfRange { bar, .. }) => assert!(bar >= 6),
            Err(MsixCapabilityError::PendingBitArrayBarOutOfRange { bar, .. }) => {
                assert!(bar >= 6);
            }
        }
    }

    /// A device that answers every read with arbitrary bytes and counts the reads.
    struct CountingDevice {
        reads: u32,
    }

    impl ConfigurationAccess for CountingDevice {
        fn read(&mut self, _: BusDeviceFunction, _: u32) -> u32 {
            self.reads += 1;
            kani::any()
        }
        fn write(&mut self, _: BusDeviceFunction, _: u32, _: u32) {}
    }

    /// Falsification: replayable `falsifications/verification.the_message_signaled_interrupt_walk_terminates_on_any_device.patch`
    /// **The MSI capability walk terminates and never panics**, on any device response at all,
    /// like the virtio capability walk and the MSI-X walk. It reads the
    /// status and the list pointer once and one head per hop, at most 64 hops, so 66 reads; and a
    /// capability it finds sits at a nonzero offset that is a multiple of four.
    #[kani::proof]
    #[kani::unwind(66)]
    fn the_message_signaled_interrupt_walk_terminates_on_any_device() {
        let mut device = CountingDevice { reads: 0 };
        let found = msi_capability(any_function(), &mut device);
        assert!(device.reads <= 66);
        if let Some(capability) = found {
            assert!(capability.capability_offset != 0 && capability.capability_offset % 4 == 0);
        }
    }

    /// Falsification: replayable `falsifications/verification.the_bus_queue_stays_inside_its_array_on_any_firmware.patch`
    /// **The bus queue never runs off the end of its array, whatever firmware wrote in the
    /// bridges.** The bound is not local: `enqueue` writes `queue[tail]` and nothing there checks
    /// `tail` against 256.
    ///
    /// Proved as the invariant `tail == the number of set bits in seen`, which bounds `tail` at
    /// 256: [`BusQueue::from_the_root`] establishes it and this proves `enqueue` preserves it from
    /// any reachable state. A harness pushing 256 times needed an unwind past three hundred and
    /// did not finish in twenty minutes.
    #[kani::proof]
    fn the_bus_queue_stays_inside_its_array_on_any_firmware() {
        fn queued(seen: &[u64; 4]) -> usize {
            seen.iter().map(|w| w.count_ones() as usize).sum()
        }

        // Any state the invariant admits, not merely the ones a walk happens to reach.
        let mut q = BusQueue::from_the_root();
        q.seen = kani::any();
        q.head = kani::any();
        q.tail = queued(&q.seen);
        kani::assume(q.head <= q.tail);

        let before = q.tail;
        q.enqueue(kani::any());

        assert!(
            q.tail == queued(&q.seen),
            "the count and the bitmap disagree, so nothing bounds the index"
        );
        assert!(q.tail <= 256, "the queue pushed past the last bus number");
        assert!(q.tail <= before + 1, "one enqueue queued more than one bus");
    }

    /// Falsification: replayable `falsifications/verification.a_fresh_bus_queue_holds_the_root_and_nothing_else.patch`
    /// **And the initial state satisfies the invariant the proof above preserves.** Written
    /// separately because an induction with no base case proves nothing, and the base case here is
    /// exactly the kind of one-line fact that gets changed by someone adjusting
    /// [`BusQueue::from_the_root`] without reading the harness next to it.
    #[kani::proof]
    fn a_fresh_bus_queue_holds_the_root_and_nothing_else() {
        let q = BusQueue::from_the_root();
        let queued: usize = q.seen.iter().map(|w| w.count_ones() as usize).sum();
        assert!(q.tail == queued && q.tail == 1);
        assert!(q.head == 0 && q.queue[0] == 0);
    }
}

#[cfg(test)]
mod tests;
