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
//! The decoders filed as
//! [partsfoundry/pci_configuration_space#70](https://github.com/partsfoundry/pci_configuration_space/issues/70)
//! read a base, a limit and the width nibble out of these constants.
//!
//! Programming a window belongs to the caller, through [`ConfigurationAccess`](crate::ConfigurationAccess)
//! and [`write()`](crate::write); the crate adds no setter for one, keeping the read-only ruling of
//! [partsfoundry/pci_configuration_space#47](https://github.com/partsfoundry/pci_configuration_space/issues/47).
//! Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the crate's private module layout (one module per header feature) and the FreeBSD pcireg.h spellings in the aliases.

use crate::Register;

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
