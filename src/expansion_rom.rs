//! The expansion ROM base address registers: one in the type-0 endpoint header at 0x30 (PCI Local
//! Bus Specification 3.0, section 6.2.5.2), and one in the type-1 bridge header at 0x38 (PCI-to-PCI
//! Bridge Architecture Specification 1.2, section 3.2). Each holds a function's option ROM base in
//! bits 31:11, reserves bits 10:1, and enables decoding in bit 0.
//!
//! The reader, [`read_expansion_rom_base_address_register`], decodes and sizes the register
//! read-only with the all-ones probe, with decoding off around the write and the ROM register and
//! the command word restored afterwards.
//!
//! Programming an expansion ROM address belongs to the caller, through
//! [`ConfigurationAccess`](crate::ConfigurationAccess) and [`write()`](crate::write); the crate adds
//! no setter for one, keeping the read-only ruling of
//! [partsfoundry/pci_configuration_space#47](https://github.com/partsfoundry/pci_configuration_space/issues/47).
//! Name: provisional, minted 2026-12-21 (UTC) by lane/68-bridge-window-registers. Follows the crate's private module layout (one module per header feature) and the FreeBSD pcireg.h spellings in the aliases.

use crate::{
    BaseAddressRegisterError, BusDeviceFunction, COMMAND_IO_SPACE_ENABLE,
    COMMAND_MEMORY_SPACE_ENABLE, ConfigurationAccess, HEADER_TYPE_BRIDGE, MaskCause, Register,
    command, ensure_served, header_type, size_from_mask, write_command,
};

/// Bit 0 of an expansion ROM base address register: set means the register enables ROM decoding.
/// The function answers at the address only while the command register's Memory Space Enable is
/// also set (PCI Local Bus Specification 3.0, section 6.2.5.2).
const EXPANSION_ROM_BASE_ADDRESS_ENABLE: u32 = 1;
/// Bits 31:11 of an expansion ROM base address register: the ROM base address.
const EXPANSION_ROM_BASE_ADDRESS_DECODE_BITS: u32 = 0xffff_f800;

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

/// **One decoded expansion ROM base address register** (`ExpansionRomBaseAddressRegister`, PCI
/// Local Bus Specification 3.0, section 6.2.5.2): where the option ROM is assigned, how big it is,
/// and whether the function decodes it.
/// Name: provisional, minted 2026-12-21 (UTC) by lane/71-expansion-rom-reader. Follows `BaseAddressRegister` and the crate's Expansion ROM Base Address Register term.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpansionRomBaseAddressRegister {
    base_physical_address: u64,
    size_bytes: u64,
    is_enabled: bool,
}

impl ExpansionRomBaseAddressRegister {
    /// The assigned ROM base address, bits 31:11 of the register (0 if firmware assigned nothing).
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/71-expansion-rom-reader. Follows `BaseAddressRegister::base_physical_address`.
    #[must_use]
    pub const fn base_physical_address(&self) -> u64 {
        self.base_physical_address
    }

    /// The ROM size in bytes, from the all-ones probe: a power of two of at least 2048.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/71-expansion-rom-reader. Follows `BaseAddressRegister::size_bytes`.
    #[must_use]
    pub const fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    /// Whether bit 0 of the register is set, which enables ROM decoding in the register. The
    /// function answers at the address only while the command register's Memory Space Enable is also
    /// set (PCI Local Bus Specification 3.0, section 6.2.5.2), so this reports bit 0 alone.
    /// Name: provisional, minted 2026-12-21 (UTC) by lane/71-expansion-rom-reader. A yes-or-no question, following `BaseAddressRegister::is_64_bit` and `BaseAddressRegister::is_prefetchable`.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.is_enabled
    }
}

/// **Size and decode `function`'s expansion ROM base address register**
/// (`read_expansion_rom_base_address_register`), at 0x30 in a type-0 header and 0x38 in a type-1
/// header. The probe writes all ones with the enable bit clear (`0xffff_fffe`), reads back the
/// writable bits, then restores the ROM register and the command word and writes nothing else. It
/// does not program or enable a ROM.
/// Decoding is off around the write, as for [`read_base_address_register`](crate::read_base_address_register):
/// a device may share one address decoder between its ROM and a base address register, and Linux's
/// `pci_read_bases` does the same; FreeBSD's `pci_read_bar` leaves the command register alone.
/// Answers `Ok(None)` for an unimplemented register.
///
/// # Errors
///
/// [`BaseAddressRegisterError::NotServed`] for another segment group,
/// [`BaseAddressRegisterError::UnsupportedHeaderType`] for a header that is neither type 0 nor 1,
/// and [`BaseAddressRegisterError::NoWritableBits`] or [`BaseAddressRegisterError::MaskNotContiguous`]
/// when the probe's mask cannot be sized, after the registers are restored.
///
/// ```
/// use core::cell::Cell;
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, read_expansion_rom_base_address_register};
///
/// struct Rom { word: Cell<u32>, probing: Cell<bool> }
/// impl ConfigurationAccess for Rom {
///     fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         match register.offset() { 0x30 if self.probing.get() => 0xffff_f800, 0x30 => self.word.get(), _ => 0 }
///     }
///     fn write_u32(&self, _: BusDeviceFunction, register: Register<u32>, value: u32) {
///         if register.offset() == 0x30 { self.probing.set(value == 0xffff_fffe); self.word.set(value); }
///     }
/// }
/// let rom = Rom { word: Cell::new(0x4000_0001), probing: Cell::new(false) };
/// let function = BusDeviceFunction::new(0, 1, 0).unwrap();
/// let register = read_expansion_rom_base_address_register(function, &rom).unwrap().unwrap();
/// assert_eq!((register.base_physical_address(), register.size_bytes(), register.is_enabled()), (0x4000_0000, 0x800, true));
/// assert_eq!(rom.word.get(), 0x4000_0001);
/// ```
/// Name: provisional, minted 2026-12-21 (UTC) by lane/71-expansion-rom-reader. Follows `read_base_address_register`.
pub fn read_expansion_rom_base_address_register<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
) -> Result<Option<ExpansionRomBaseAddressRegister>, BaseAddressRegisterError> {
    ensure_served(function.segment_group(), access)
        .map_err(BaseAddressRegisterError::not_served)?;
    let header_type = header_type(function, access);
    let register = match header_type {
        0 => ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER,
        HEADER_TYPE_BRIDGE => BRIDGE_EXPANSION_ROM_BASE_ADDRESS_REGISTER,
        _ => return Err(BaseAddressRegisterError::UnsupportedHeaderType { header_type }),
    };
    let offset = register.offset();
    let original = access.read_u32(function, register);
    let is_enabled = original & EXPANSION_ROM_BASE_ADDRESS_ENABLE != 0;

    // Decoding is off around the all-ones write, and the command word is restored after the last
    // write, only when it changed, as `probe_base_address_register` does.
    let command_before = command(function, access);
    let decode_bits = COMMAND_MEMORY_SPACE_ENABLE | COMMAND_IO_SPACE_ENABLE;
    let decoding = command_before & decode_bits != 0;
    if decoding {
        write_command(function, access, command_before & !decode_bits);
    }
    access.write_u32(function, register, !EXPANSION_ROM_BASE_ADDRESS_ENABLE);
    let mask = access.read_u32(function, register);
    access.write_u32(function, register, original);
    if decoding {
        write_command(function, access, command_before);
    }

    let base_address_mask = mask & EXPANSION_ROM_BASE_ADDRESS_DECODE_BITS;
    let base = original & EXPANSION_ROM_BASE_ADDRESS_DECODE_BITS;
    if original == 0 && base_address_mask == 0 {
        return Ok(None);
    }
    let size = size_from_mask(
        u64::from(base_address_mask),
        u64::from(EXPANSION_ROM_BASE_ADDRESS_DECODE_BITS),
    )
    .map_err(|cause| match cause {
        MaskCause::NoWritableBits => BaseAddressRegisterError::NoWritableBits { offset },
        MaskCause::NotContiguous => BaseAddressRegisterError::MaskNotContiguous { offset },
    })?;
    Ok(Some(ExpansionRomBaseAddressRegister {
        base_physical_address: u64::from(base),
        size_bytes: size,
        is_enabled,
    }))
}
