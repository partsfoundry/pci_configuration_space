//! The type-1 header's window registers: what a PCI-to-PCI bridge forwards, at 0x1c to 0x33
//! (PCI-to-PCI Bridge Architecture Specification 1.2, section 3.2). A bridge holds an I/O window,
//! a memory window and a prefetchable memory window, each as a base register and a limit register,
//! and the wide forms carry an upper half.
//!
//! The window registers pack the same two fields: the address's upper bits above the low nibble, and
//! the low nibble itself, which is read-only. In the I/O and prefetchable memory base and limit
//! registers the nibble states the window's width, and a limit repeats its base's code. In the
//! memory base and limit registers it reads zero. A limit names the last byte of the window, so the
//! low address bits it does not hold (11:0 for I/O, 19:0 for memory) are taken as all ones.
//!
//! The decoders `bridge_io_window`, `bridge_memory_window` and `bridge_prefetchable_memory_window` read
//! a base, a limit, the closed flag and the width nibble out of these constants. They read the type-1
//! header registers without checking the function's header type, as `bridge_buses` does; the caller
//! reads `header_type` first. Each returns its base and limit as decoded even when the window is
//! closed, and `is_closed()` is the only closed-window marker.
//!
//! Programming a window belongs to the caller, through [`ConfigurationAccess`](crate::ConfigurationAccess)
//! and [`write()`](crate::write); the crate adds no setter for one, keeping the read-only ruling of
//! [partsfoundry/pci_configuration_space#47](https://github.com/partsfoundry/pci_configuration_space/issues/47).
//! Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the crate's private module layout (one module per header feature) and the FreeBSD pcireg.h spellings in the aliases.

use crate::{BusDeviceFunction, ConfigurationAccess, Register, read};

/// **I/O Base** (`BRIDGE_IO_BASE_REGISTER`, PCI-to-PCI Bridge Architecture Specification 1.2,
/// section 3.2): the base of the I/O window the bridge forwards, where bits 7:4 are I/O base bits
/// 15:12 and bits 3:0 state the window width (`0x1` is the 32-bit form, `0x0` the 16-bit form).
///
/// ```
/// use pci_configuration_space::{BRIDGE_IO_BASE_REGISTER, Register};
///
/// assert_eq!(BRIDGE_IO_BASE_REGISTER, Register::<u8>::new(0x1c));
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the FreeBSD pcireg.h spelling in the alias and the crate's `*_REGISTER` constants.
#[doc(alias = "PCIR_IOBASEL_1")]
pub const BRIDGE_IO_BASE_REGISTER: Register<u8> = Register::new(0x1c);

/// **I/O Limit** (`BRIDGE_IO_LIMIT_REGISTER`, PCI-to-PCI Bridge Architecture Specification 1.2,
/// section 3.2): the limit of the I/O window the bridge forwards, where bits 7:4 are I/O limit bits
/// 15:12 and bits 3:0 are read-only and repeat the base register's width code.
///
/// ```
/// use pci_configuration_space::{BRIDGE_IO_LIMIT_REGISTER, Register};
///
/// assert_eq!(BRIDGE_IO_LIMIT_REGISTER, Register::<u8>::new(0x1d));
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the FreeBSD pcireg.h spelling in the alias and the crate's `*_REGISTER` constants.
#[doc(alias = "PCIR_IOLIMITL_1")]
pub const BRIDGE_IO_LIMIT_REGISTER: Register<u8> = Register::new(0x1d);

/// **Memory Base** (`BRIDGE_MEMORY_BASE_REGISTER`, PCI-to-PCI Bridge Architecture Specification
/// 1.2, section 3.2): the base of the memory window the bridge forwards, where bits 15:4 are
/// memory base bits 31:20 and bits 3:0 are read-only zero.
///
/// ```
/// use pci_configuration_space::{BRIDGE_MEMORY_BASE_REGISTER, Register};
///
/// assert_eq!(BRIDGE_MEMORY_BASE_REGISTER, Register::<u16>::new(0x20));
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the FreeBSD pcireg.h spelling in the alias and the crate's `*_REGISTER` constants.
#[doc(alias = "PCIR_MEMBASE_1")]
pub const BRIDGE_MEMORY_BASE_REGISTER: Register<u16> = Register::new(0x20);

/// **Memory Limit** (`BRIDGE_MEMORY_LIMIT_REGISTER`, PCI-to-PCI Bridge Architecture Specification
/// 1.2, section 3.2): the limit of the memory window the bridge forwards, where bits 15:4 are
/// memory limit bits 31:20 and bits 3:0 are read-only zero.
///
/// ```
/// use pci_configuration_space::{BRIDGE_MEMORY_LIMIT_REGISTER, Register};
///
/// assert_eq!(BRIDGE_MEMORY_LIMIT_REGISTER, Register::<u16>::new(0x22));
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the FreeBSD pcireg.h spelling in the alias and the crate's `*_REGISTER` constants.
#[doc(alias = "PCIR_MEMLIMIT_1")]
pub const BRIDGE_MEMORY_LIMIT_REGISTER: Register<u16> = Register::new(0x22);

/// **Prefetchable Memory Base** (`BRIDGE_PREFETCHABLE_MEMORY_BASE_REGISTER`, PCI-to-PCI Bridge
/// Architecture Specification 1.2, section 3.2): the base of the prefetchable memory window the
/// bridge forwards, where bits 15:4 are prefetchable memory base bits 31:20 and bits 3:0 state the
/// width (`0x1` is 64-bit, `0x0` is 32-bit).
///
/// ```
/// use pci_configuration_space::{BRIDGE_PREFETCHABLE_MEMORY_BASE_REGISTER, Register};
///
/// assert_eq!(BRIDGE_PREFETCHABLE_MEMORY_BASE_REGISTER, Register::<u16>::new(0x24));
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the FreeBSD pcireg.h spelling in the alias and the crate's `*_REGISTER` constants.
#[doc(alias = "PCIR_PMBASEL_1")]
pub const BRIDGE_PREFETCHABLE_MEMORY_BASE_REGISTER: Register<u16> = Register::new(0x24);

/// **Prefetchable Memory Limit** (`BRIDGE_PREFETCHABLE_MEMORY_LIMIT_REGISTER`, PCI-to-PCI Bridge
/// Architecture Specification 1.2, section 3.2): the limit of the prefetchable memory window the
/// bridge forwards, where bits 15:4 are prefetchable memory limit bits 31:20 and bits 3:0 are
/// read-only and repeat the base register's width code.
///
/// ```
/// use pci_configuration_space::{BRIDGE_PREFETCHABLE_MEMORY_LIMIT_REGISTER, Register};
///
/// assert_eq!(BRIDGE_PREFETCHABLE_MEMORY_LIMIT_REGISTER, Register::<u16>::new(0x26));
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the FreeBSD pcireg.h spelling in the alias and the crate's `*_REGISTER` constants.
#[doc(alias = "PCIR_PMLIMITL_1")]
pub const BRIDGE_PREFETCHABLE_MEMORY_LIMIT_REGISTER: Register<u16> = Register::new(0x26);

/// **Prefetchable Memory Base Upper 32 Bits** (`BRIDGE_PREFETCHABLE_MEMORY_BASE_UPPER_32_BITS_REGISTER`,
/// PCI-to-PCI Bridge Architecture Specification 1.2, section 3.2): the upper 32 bits (63:32) of a
/// 64-bit prefetchable memory base.
///
/// ```
/// use pci_configuration_space::{BRIDGE_PREFETCHABLE_MEMORY_BASE_UPPER_32_BITS_REGISTER, Register};
///
/// assert_eq!(BRIDGE_PREFETCHABLE_MEMORY_BASE_UPPER_32_BITS_REGISTER, Register::<u32>::new(0x28));
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the FreeBSD pcireg.h spelling in the alias and the crate's `*_REGISTER` constants.
#[doc(alias = "PCIR_PMBASEH_1")]
pub const BRIDGE_PREFETCHABLE_MEMORY_BASE_UPPER_32_BITS_REGISTER: Register<u32> =
    Register::new(0x28);

/// **Prefetchable Memory Limit Upper 32 Bits** (`BRIDGE_PREFETCHABLE_MEMORY_LIMIT_UPPER_32_BITS_REGISTER`,
/// PCI-to-PCI Bridge Architecture Specification 1.2, section 3.2): the upper 32 bits (63:32) of a
/// 64-bit prefetchable memory limit.
///
/// ```
/// use pci_configuration_space::{BRIDGE_PREFETCHABLE_MEMORY_LIMIT_UPPER_32_BITS_REGISTER, Register};
///
/// assert_eq!(BRIDGE_PREFETCHABLE_MEMORY_LIMIT_UPPER_32_BITS_REGISTER, Register::<u32>::new(0x2c));
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the FreeBSD pcireg.h spelling in the alias and the crate's `*_REGISTER` constants.
#[doc(alias = "PCIR_PMLIMITH_1")]
pub const BRIDGE_PREFETCHABLE_MEMORY_LIMIT_UPPER_32_BITS_REGISTER: Register<u32> =
    Register::new(0x2c);

/// **I/O Base Upper 16 Bits** (`BRIDGE_IO_BASE_UPPER_16_BITS_REGISTER`, PCI-to-PCI Bridge
/// Architecture Specification 1.2, section 3.2): the upper 16 bits (31:16) of a 32-bit I/O base.
///
/// ```
/// use pci_configuration_space::{BRIDGE_IO_BASE_UPPER_16_BITS_REGISTER, Register};
///
/// assert_eq!(BRIDGE_IO_BASE_UPPER_16_BITS_REGISTER, Register::<u16>::new(0x30));
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the FreeBSD pcireg.h spelling in the alias and the crate's `*_REGISTER` constants.
#[doc(alias = "PCIR_IOBASEH_1")]
pub const BRIDGE_IO_BASE_UPPER_16_BITS_REGISTER: Register<u16> = Register::new(0x30);

/// **I/O Limit Upper 16 Bits** (`BRIDGE_IO_LIMIT_UPPER_16_BITS_REGISTER`, PCI-to-PCI Bridge
/// Architecture Specification 1.2, section 3.2): the upper 16 bits (31:16) of a 32-bit I/O limit.
///
/// ```
/// use pci_configuration_space::{BRIDGE_IO_LIMIT_UPPER_16_BITS_REGISTER, Register};
///
/// assert_eq!(BRIDGE_IO_LIMIT_UPPER_16_BITS_REGISTER, Register::<u16>::new(0x32));
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the FreeBSD pcireg.h spelling in the alias and the crate's `*_REGISTER` constants.
#[doc(alias = "PCIR_IOLIMITH_1")]
pub const BRIDGE_IO_LIMIT_UPPER_16_BITS_REGISTER: Register<u16> = Register::new(0x32);

/// **The I/O window a type-1 header forwards**: the base physical address and the inclusive limit
/// physical address the window covers (PCI-to-PCI Bridge Architecture Specification 1.2, section
/// 3.2). A caller placing an input and output base address register behind the bridge keeps it
/// inside `base_physical_address ..= limit_physical_address`.
///
/// The base and limit are decoded as they read even when the window is closed, and `is_closed()` is
/// the only closed-window marker. `is_32_bit()` says whether the base register stated the 32-bit
/// form, whose upper 16 bits sit in [`BRIDGE_IO_BASE_UPPER_16_BITS_REGISTER`] and
/// [`BRIDGE_IO_LIMIT_UPPER_16_BITS_REGISTER`], or the 16-bit form.
/// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. Follows the crate's decoded-struct pattern and the `BaseAddressRegister::base_physical_address` vocabulary; window is the PCI-to-PCI Bridge Architecture Specification's word for the range a bridge forwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BridgeIoWindow {
    base_physical_address: u64,
    limit_physical_address: u64,
    is_closed: bool,
    is_32_bit: bool,
}

impl BridgeIoWindow {
    /// The lowest address the window forwards: bits 7:4 of the base register as address bits 15:12,
    /// and in the 32-bit form the upper 16 bits register as bits 31:16.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. Follows `BaseAddressRegister::base_physical_address`.
    #[must_use]
    pub const fn base_physical_address(&self) -> u64 {
        self.base_physical_address
    }

    /// The inclusive last address the window forwards, with the bits its limit register leaves out
    /// taken as all ones.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. Follows `BaseAddressRegister::base_physical_address` and names the inclusive last address of the window.
    #[must_use]
    pub const fn limit_physical_address(&self) -> u64 {
        self.limit_physical_address
    }

    /// Whether the window is closed, that is, whether its base lies above its limit.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. A yes-or-no question; the window is closed when its base lies above its limit.
    #[must_use]
    pub const fn is_closed(&self) -> bool {
        self.is_closed
    }

    /// Whether the header stated the 32-bit form of the I/O base register rather than the 16-bit.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. A yes-or-no question naming the 32-bit form the I/O base register's low nibble selects.
    #[must_use]
    pub const fn is_32_bit(&self) -> bool {
        self.is_32_bit
    }
}

/// **Decode a type-1 header's I/O window** from [`BRIDGE_IO_BASE_REGISTER`],
/// [`BRIDGE_IO_LIMIT_REGISTER`] and, for the 32-bit form, [`BRIDGE_IO_BASE_UPPER_16_BITS_REGISTER`]
/// and [`BRIDGE_IO_LIMIT_UPPER_16_BITS_REGISTER`]. The base's low nibble selects the form: `0x1`
/// reads both upper registers and combines them, and every other value reads neither.
///
/// It reads the type-1 header registers without checking the function's header type, as
/// [`bridge_buses`](crate::bridge_buses) does; the caller reads [`header_type`](crate::header_type)
/// first. The base and limit come back as decoded even when the window is closed, and
/// [`BridgeIoWindow::is_closed`] is the only closed-window marker.
///
/// The window is optional, and a bridge that lacks it reads zero in its base and limit registers:
/// the answer is then an open window at 0 with limit `0xfff`, which a read cannot tell apart from a
/// window programmed at 0. FreeBSD's `pcib_probe_windows` and Linux's `pci_read_bridge_windows`
/// tell the two apart with a write probe, which this read-only crate leaves to the caller.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, bridge_io_window};
///
/// struct Words<'a>(&'a [(Register<u32>, u32)]);
/// impl ConfigurationAccess for Words<'_> {
///     fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         self.0.iter().find(|(at, _)| *at == register).map_or(0, |(_, word)| *word)
///     }
///     fn write_u32(&self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// // Base byte 0x41 and limit byte 0x51 select the 32-bit form; the upper halves are 1 and 2.
/// let words = [(Register::new(0x1c), 0x5141), (Register::new(0x30), 0x0002_0001)];
/// let port = Words(&words);
/// let window = bridge_io_window(BusDeviceFunction::new(0, 1, 0).unwrap(), &port);
/// assert_eq!(window.base_physical_address(), 0x0001_4000);
/// assert_eq!(window.limit_physical_address(), 0x0002_5fff);
/// assert!(!window.is_closed());
/// assert!(window.is_32_bit());
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. Follows `bridge_buses`, which decodes a bridge's bus numbers; bridge names the type-1 header and `io_window` the I/O window it forwards.
#[must_use]
pub fn bridge_io_window<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
) -> BridgeIoWindow {
    let base_low = read(function, access, BRIDGE_IO_BASE_REGISTER);
    let limit_low = read(function, access, BRIDGE_IO_LIMIT_REGISTER);
    let is_32_bit = base_low & 0x0f == 0x01;
    let mut base = u64::from(u32::from(base_low & 0xf0) << 8);
    let mut limit = u64::from((u32::from(limit_low & 0xf0) << 8) | 0x0fff);
    if is_32_bit {
        let base_upper = read(function, access, BRIDGE_IO_BASE_UPPER_16_BITS_REGISTER);
        let limit_upper = read(function, access, BRIDGE_IO_LIMIT_UPPER_16_BITS_REGISTER);
        base |= u64::from(base_upper) << 16;
        limit |= u64::from(limit_upper) << 16;
    }
    BridgeIoWindow {
        base_physical_address: base,
        limit_physical_address: limit,
        is_closed: base > limit,
        is_32_bit,
    }
}

/// **The memory window a type-1 header forwards**: the base physical address and the inclusive
/// limit physical address the window covers (PCI-to-PCI Bridge Architecture Specification 1.2,
/// section 3.2). The registers hold bits 31:20 of each, so the window moves in 1 MiB blocks, and a
/// caller placing a memory base address register behind the bridge keeps it inside
/// `base_physical_address ..= limit_physical_address`.
///
/// The base and limit are decoded as they read even when the window is closed, and `is_closed()` is
/// the only closed-window marker.
/// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. Follows the crate's decoded-struct pattern and the `BaseAddressRegister::base_physical_address` vocabulary; window is the PCI-to-PCI Bridge Architecture Specification's word for the range a bridge forwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BridgeMemoryWindow {
    base_physical_address: u64,
    limit_physical_address: u64,
    is_closed: bool,
}

impl BridgeMemoryWindow {
    /// The lowest address the window forwards, from bits 15:4 of the base register.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. Follows `BaseAddressRegister::base_physical_address`.
    #[must_use]
    pub const fn base_physical_address(&self) -> u64 {
        self.base_physical_address
    }

    /// The inclusive last address the window forwards, with the bits its limit register leaves out
    /// taken as all ones.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. Follows `BaseAddressRegister::base_physical_address` and names the inclusive last address of the window.
    #[must_use]
    pub const fn limit_physical_address(&self) -> u64 {
        self.limit_physical_address
    }

    /// Whether the window is closed, that is, whether its base lies above its limit.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. A yes-or-no question; the window is closed when its base lies above its limit.
    #[must_use]
    pub const fn is_closed(&self) -> bool {
        self.is_closed
    }
}

/// **Decode a type-1 header's memory window** from [`BRIDGE_MEMORY_BASE_REGISTER`] and
/// [`BRIDGE_MEMORY_LIMIT_REGISTER`]: the two words hold bits 31:20 of each address, so the base
/// moves in 1 MiB blocks and the limit's 20 low bits are all ones.
///
/// It reads the type-1 header registers without checking the function's header type, as
/// [`bridge_buses`](crate::bridge_buses) does; the caller reads [`header_type`](crate::header_type)
/// first. The base and limit come back as decoded even when the window is closed, and
/// [`BridgeMemoryWindow::is_closed`] is the only closed-window marker.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, bridge_memory_window};
///
/// struct Words<'a>(&'a [(Register<u32>, u32)]);
/// impl ConfigurationAccess for Words<'_> {
///     fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         self.0.iter().find(|(at, _)| *at == register).map_or(0, |(_, word)| *word)
///     }
///     fn write_u32(&self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// // Base word 0x0020 and limit word 0x0030 cover 0x0020_0000 ..= 0x003f_ffff.
/// let words = [(Register::new(0x20), 0x0030_0020)];
/// let port = Words(&words);
/// let window = bridge_memory_window(BusDeviceFunction::new(0, 1, 0).unwrap(), &port);
/// assert_eq!(window.base_physical_address(), 0x0020_0000);
/// assert_eq!(window.limit_physical_address(), 0x003f_ffff);
/// assert!(!window.is_closed());
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. Follows `bridge_buses`; bridge names the type-1 header and `memory_window` the memory window it forwards.
#[must_use]
pub fn bridge_memory_window<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
) -> BridgeMemoryWindow {
    let memory_base = read(function, access, BRIDGE_MEMORY_BASE_REGISTER);
    let memory_limit = read(function, access, BRIDGE_MEMORY_LIMIT_REGISTER);
    let base = u64::from((u32::from(memory_base) & 0xfff0) << 16);
    let limit = u64::from(((u32::from(memory_limit) & 0xfff0) << 16) | 0x000f_ffff);
    BridgeMemoryWindow {
        base_physical_address: base,
        limit_physical_address: limit,
        is_closed: base > limit,
    }
}

/// **The prefetchable memory window a type-1 header forwards**: the base physical address and the
/// inclusive limit physical address the window covers (PCI-to-PCI Bridge Architecture
/// Specification 1.2, section 3.2). A caller placing a prefetchable memory base address register
/// behind the bridge keeps it inside `base_physical_address ..= limit_physical_address`.
///
/// The base and limit are decoded as they read even when the window is closed, and `is_closed()` is
/// the only closed-window marker. `is_64_bit()` says whether the base register stated the 64-bit
/// form, whose upper 32 bits sit in [`BRIDGE_PREFETCHABLE_MEMORY_BASE_UPPER_32_BITS_REGISTER`] and
/// [`BRIDGE_PREFETCHABLE_MEMORY_LIMIT_UPPER_32_BITS_REGISTER`], or the 32-bit form.
/// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. Follows the crate's decoded-struct pattern and the `BaseAddressRegister::base_physical_address` vocabulary; window is the PCI-to-PCI Bridge Architecture Specification's word for the range a bridge forwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BridgePrefetchableMemoryWindow {
    base_physical_address: u64,
    limit_physical_address: u64,
    is_closed: bool,
    is_64_bit: bool,
}

impl BridgePrefetchableMemoryWindow {
    /// The lowest address the window forwards, from bits 15:4 of the base register, and in the
    /// 64-bit form bits 63:32 from the upper 32 bits register.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. Follows `BaseAddressRegister::base_physical_address`.
    #[must_use]
    pub const fn base_physical_address(&self) -> u64 {
        self.base_physical_address
    }

    /// The inclusive last address the window forwards, with the bits its limit register leaves out
    /// taken as all ones.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. Follows `BaseAddressRegister::base_physical_address` and names the inclusive last address of the window.
    #[must_use]
    pub const fn limit_physical_address(&self) -> u64 {
        self.limit_physical_address
    }

    /// Whether the window is closed, that is, whether its base lies above its limit.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. A yes-or-no question; the window is closed when its base lies above its limit.
    #[must_use]
    pub const fn is_closed(&self) -> bool {
        self.is_closed
    }

    /// Whether the header stated the 64-bit form of the prefetchable memory base register rather
    /// than the 32-bit form.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. A yes-or-no question naming the 64-bit form the prefetchable memory base register's low nibble selects.
    #[must_use]
    pub const fn is_64_bit(&self) -> bool {
        self.is_64_bit
    }
}

/// **Decode a type-1 header's prefetchable memory window** from
/// [`BRIDGE_PREFETCHABLE_MEMORY_BASE_REGISTER`] and [`BRIDGE_PREFETCHABLE_MEMORY_LIMIT_REGISTER`],
/// and for the 64-bit form from their upper halves as well. The base's low nibble selects the form:
/// `0x1` reads both upper registers and combines them, and every other value reads neither.
///
/// It reads the type-1 header registers without checking the function's header type, as
/// [`bridge_buses`](crate::bridge_buses) does; the caller reads [`header_type`](crate::header_type)
/// first. The base and limit come back as decoded even when the window is closed, and
/// [`BridgePrefetchableMemoryWindow::is_closed`] is the only closed-window marker.
///
/// The window is optional, and a bridge that lacks it reads zero in its base and limit registers:
/// the answer is then an open window at 0 with limit `0xf_ffff`, which a read cannot tell apart
/// from a window programmed at 0. FreeBSD's `pcib_probe_windows` and Linux's
/// `pci_read_bridge_windows` tell the two apart with a write probe, which this read-only crate
/// leaves to the caller.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, bridge_prefetchable_memory_window};
///
/// struct Words<'a>(&'a [(Register<u32>, u32)]);
/// impl ConfigurationAccess for Words<'_> {
///     fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         self.0.iter().find(|(at, _)| *at == register).map_or(0, |(_, word)| *word)
///     }
///     fn write_u32(&self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// // Base word 0x0031 selects the 64-bit form; the upper halves are both 1.
/// let words =
///     [(Register::new(0x24), 0x0041_0031), (Register::new(0x28), 1), (Register::new(0x2c), 1)];
/// let port = Words(&words);
/// let window = bridge_prefetchable_memory_window(BusDeviceFunction::new(0, 1, 0).unwrap(), &port);
/// assert_eq!(window.base_physical_address(), 0x0000_0001_0030_0000);
/// assert_eq!(window.limit_physical_address(), 0x0000_0001_004f_ffff);
/// assert!(!window.is_closed());
/// assert!(window.is_64_bit());
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/70-bridge-window-decoders. Follows `bridge_buses`; bridge names the type-1 header and `prefetchable_memory_window` the prefetchable memory window it forwards.
#[must_use]
pub fn bridge_prefetchable_memory_window<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
) -> BridgePrefetchableMemoryWindow {
    let prefetchable_base = read(function, access, BRIDGE_PREFETCHABLE_MEMORY_BASE_REGISTER);
    let prefetchable_limit = read(function, access, BRIDGE_PREFETCHABLE_MEMORY_LIMIT_REGISTER);
    let is_64_bit = prefetchable_base & 0x0f == 0x01;
    let mut base = u64::from((u32::from(prefetchable_base) & 0xfff0) << 16);
    let mut limit = u64::from(((u32::from(prefetchable_limit) & 0xfff0) << 16) | 0x000f_ffff);
    if is_64_bit {
        let base_upper = read(
            function,
            access,
            BRIDGE_PREFETCHABLE_MEMORY_BASE_UPPER_32_BITS_REGISTER,
        );
        let limit_upper = read(
            function,
            access,
            BRIDGE_PREFETCHABLE_MEMORY_LIMIT_UPPER_32_BITS_REGISTER,
        );
        base |= u64::from(base_upper) << 32;
        limit |= u64::from(limit_upper) << 32;
    }
    BridgePrefetchableMemoryWindow {
        base_physical_address: base,
        limit_physical_address: limit,
        is_closed: base > limit,
        is_64_bit,
    }
}
