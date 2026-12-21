//! The expansion ROM base address registers: one in the type-0 endpoint header at 0x30 (PCI Local
//! Bus Specification 3.0, section 6.2.5.2), and one in the type-1 bridge header at 0x38 (PCI-to-PCI
//! Bridge Architecture Specification 1.2, section 3.2). Each holds a function's option ROM base in
//! bits 31:11, reserves bits 10:1, and enables decoding in bit 0.
//!
//! The reader filed as
//! [partsfoundry/pci_configuration_space#71](https://github.com/partsfoundry/pci_configuration_space/issues/71)
//! sizes the ROM through the same all-ones probe as a base address register.
//!
//! Programming an expansion ROM address belongs to the caller, through
//! [`ConfigurationAccess`](crate::ConfigurationAccess) and [`write()`](crate::write); the crate adds
//! no setter for one, keeping the read-only ruling of
//! [partsfoundry/pci_configuration_space#47](https://github.com/partsfoundry/pci_configuration_space/issues/47).
//! Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the crate's private module layout (one module per header feature) and the FreeBSD pcireg.h spellings in the aliases.

use crate::Register;

/// **Expansion ROM Base Address Register (type 0)** (`ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER`,
/// PCI Local Bus Specification 3.0, section 6.2.5.2): the expansion ROM base address register in a
/// type-0 endpoint header, where bits 31:11 are the ROM base address, bits 10:1 are reserved, and
/// bit 0 enables decoding.
///
/// ```
/// use pci_configuration_space::{ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER, Register};
///
/// assert_eq!(ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER, Register::<u32>::new(0x30));
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the FreeBSD pcireg.h spelling in the alias and the crate's `*_REGISTER` constants.
#[doc(alias = "PCIR_BIOS")]
#[doc(alias = "PCI_EXROMADDR_0")]
#[doc(alias = "PCI_ROM_ADDRESS")]
pub const ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER: Register<u32> = Register::new(0x30);

/// **Expansion ROM Base Address Register (type 1)** (`BRIDGE_EXPANSION_ROM_BASE_ADDRESS_REGISTER`,
/// PCI-to-PCI Bridge Architecture Specification 1.2, section 3.2): the expansion ROM base address
/// register in a type-1 bridge header, where bits 31:11 are the ROM base address, bits 10:1 are
/// reserved, and bit 0 enables decoding.
///
/// ```
/// use pci_configuration_space::{BRIDGE_EXPANSION_ROM_BASE_ADDRESS_REGISTER, Register};
///
/// assert_eq!(BRIDGE_EXPANSION_ROM_BASE_ADDRESS_REGISTER, Register::<u32>::new(0x38));
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the FreeBSD pcireg.h spelling in the alias and the crate's `*_REGISTER` constants.
#[doc(alias = "PCIR_BIOS_1")]
#[doc(alias = "PCI_EXROMADDR_1")]
#[doc(alias = "PCI_ROM_ADDRESS1")]
pub const BRIDGE_EXPANSION_ROM_BASE_ADDRESS_REGISTER: Register<u32> = Register::new(0x38);
