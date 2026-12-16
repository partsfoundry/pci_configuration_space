//! Programming an MSI-X vector table entry.
//!
//! The crate decodes a function's [`MsixCapability`], which names the base address register and
//! byte offset of its table, but the table lives in memory the caller maps, not in configuration
//! space. [`MsixTableAccess`] is the window through which a caller's implementation writes that
//! memory with volatile access; [`MsixCapability::program_entry`] and
//! [`MsixCapability::set_entry_masked`] define the writes.
//!
//! Offsets the trait passes are bytes from the first byte of the table, not from the base address
//! register: the caller maps the table at `bar.base_physical_address() + capability.table_offset()`.
//! Error fields name the capability's configuration-space offset and the entry's end within the
//! base address register, so no coordinate system shares a name with another.
//!
//! **Why the control dword is written first.** One table entry holds a 64-bit message address, a
//! 32-bit message data field and the vector control dword at offset 12. `program_entry` writes the
//! control dword with [`MSIX_ENTRY_MASKED`] first, then address low, address high and data.
//! Whatever the entry held before the call, it is masked from that first write onward, and no
//! prefix of the sequence after it leaves the entry armed. An entry that was armed before the call
//! can deliver on its old contents until that first write, so the caller still sets the
//! capability's function mask ([`MSIX_FUNCTION_MASK`](crate::MSIX_FUNCTION_MASK)) before
//! programming the table, as the driver
//! sequence in the README shows; the method does not replace that guard. `program_entry` leaves
//! the entry masked, and `set_entry_masked` sets the mask bit to what the caller asks.
//!
//! **What the `&mut self` receiver gives up.** A caller that shares a table between contexts orders
//! its own writes under a lock. The receiver keeps two writers distinguishable and saves an
//! exclusive mapping from interior mutability.

use super::{Bar, BarSpace, MSIX_ENTRY_BYTES, MSIX_ENTRY_MASKED, MsixCapability};
use core::fmt;

/// How the crate reaches an MSI-X vector table: the memory a function's table occupies, as a
/// window the caller maps.
///
/// The offsets are bytes from the first byte of the table, not from the base address register: a
/// caller maps the table at `bar.base_physical_address() + capability.table_offset()`. An
/// implementation must reach the memory with volatile access, because the function reads the entry
/// when it delivers an interrupt, and it takes `&mut self` so two writers stay distinguishable
/// without interior mutability.
pub trait MsixTableAccess {
    /// Write `value` at `table_offset` bytes from the first byte of the table, with volatile
    /// access.
    fn write32(&mut self, table_offset: u32, value: u32);
}

/// **Why a table entry was refused.** `offset` is the capability's byte offset in configuration
/// space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MsixProgrammingError {
    /// Entry `index` is past the last entry of a table of `entries` entries.
    #[non_exhaustive]
    EntryOutOfRange {
        /// Where the MSI-X capability starts in configuration space.
        offset: u32,
        /// The table's entry count the capability states.
        entries: u16,
        /// The entry index the caller asked for.
        index: u16,
    },
    /// The table's base address register is in I/O space, and the table must be memory.
    #[non_exhaustive]
    TableBarIsNotMemory {
        /// Where the MSI-X capability starts in configuration space.
        offset: u32,
        /// The base address register index the capability states.
        bar: u8,
    },
    /// (`EntryDoesNotFitBaseAddressRegister`, PCI Local Bus Specification 3.0 section 6.8.2.7)
    /// Entry `index` ends past the base address register's size.
    #[doc(alias = "table entry does not fit its base address register")]
    #[non_exhaustive]
    EntryDoesNotFitBaseAddressRegister {
        /// Where the MSI-X capability starts in configuration space.
        offset: u32,
        /// The base address register index the capability states.
        bar: u8,
        /// The entry index the caller asked for.
        index: u16,
        /// How many bytes into the base address register the entry ends.
        bar_offset_bytes: u64,
        /// The base address register's size in bytes.
        size_bytes: u64,
    },
}

impl fmt::Display for MsixProgrammingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            MsixProgrammingError::EntryOutOfRange {
                offset,
                entries,
                index,
            } => write!(
                f,
                "MSI-X capability at {offset:#x} has {entries} table entries, and entry {index} is past the last"
            ),
            MsixProgrammingError::TableBarIsNotMemory { offset, bar } => write!(
                f,
                "MSI-X capability at {offset:#x} puts its table in base address register {bar}, which is I/O space, and the table must be memory"
            ),
            MsixProgrammingError::EntryDoesNotFitBaseAddressRegister {
                offset,
                bar,
                index,
                bar_offset_bytes,
                size_bytes,
            } => write!(
                f,
                "entry {index} of the MSI-X capability at {offset:#x} ends {bar_offset_bytes:#x} bytes into base address register {bar}, past its {size_bytes:#x} bytes"
            ),
        }
    }
}

impl core::error::Error for MsixProgrammingError {}

impl MsixCapability {
    /// Check `bar` and `index` in the documented refusal order, and answer `index`'s byte offset
    /// from the first byte of the table.
    fn entry_base_offset(&self, bar: &Bar, index: u16) -> Result<u32, MsixProgrammingError> {
        if bar.space() != BarSpace::Memory {
            return Err(MsixProgrammingError::TableBarIsNotMemory {
                offset: self.capability_offset,
                bar: self.table_bar,
            });
        }
        if index >= self.table_entries {
            return Err(MsixProgrammingError::EntryOutOfRange {
                offset: self.capability_offset,
                entries: self.table_entries,
                index,
            });
        }
        let bar_offset_bytes =
            u64::from(self.table_offset) + u64::from(index) * MSIX_ENTRY_BYTES + MSIX_ENTRY_BYTES;
        if bar_offset_bytes > bar.size_bytes() {
            return Err(MsixProgrammingError::EntryDoesNotFitBaseAddressRegister {
                offset: self.capability_offset,
                bar: self.table_bar,
                index,
                bar_offset_bytes,
                size_bytes: bar.size_bytes(),
            });
        }
        Ok(u32::from(index) * MSIX_ENTRY_BYTES as u32)
    }

    /// Write entry `index` with `message_physical_address` and `message_data`, and leave it masked.
    ///
    /// The four dwords go in this order: vector control at entry offset 12 with
    /// [`MSIX_ENTRY_MASKED`], message address low at offset 0, message address high at offset 4,
    /// and message data at offset 8. The first write masks the entry whatever it held on entry, so
    /// no prefix of the writes after it leaves the entry armed. An entry that was armed before the
    /// call can deliver on its old contents until that first write: set the capability's function
    /// mask ([`MSIX_FUNCTION_MASK`](crate::MSIX_FUNCTION_MASK)) before programming the table, and
    /// clear it only after every
    /// entry is programmed. The entry stays masked on return;
    /// [`MsixCapability::set_entry_masked`] unmasks it when the caller chooses.
    ///
    /// The `bar` is the [`Bar`] for the slot [`MsixCapability::table_bar`] names, read with
    /// [`read_bar`](crate::read_bar). `Bar` carries no slot number, so a caller that passes another
    /// slot's register is not refused.
    ///
    /// # Errors
    ///
    /// All three checks run in this order before the first write, and a refused call writes
    /// nothing: [`MsixProgrammingError::TableBarIsNotMemory`] when `bar` is I/O space,
    /// [`MsixProgrammingError::EntryOutOfRange`] when `index` is at or above the entry count, and
    /// [`MsixProgrammingError::EntryDoesNotFitBaseAddressRegister`] when the entry ends past
    /// `bar.size_bytes()`.
    ///
    //
    /// # Examples
    ///
    /// ```
    /// use pci_configuration_space::{
    ///     BarSlot, BusDeviceFunction, ConfigurationAccess, MsixTableAccess, Register,
    ///     msix_capability, read_bar,
    /// };
    ///
    /// struct Function {
    ///     bar1: u32,
    ///     probing: bool,
    /// }
    ///
    /// impl ConfigurationAccess for Function {
    ///     fn read32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
    ///         match register.offset() {
    ///             0x04 => 1 << 20,
    ///             0x14 if self.probing => 0xffff_f000,
    ///             0x14 => self.bar1,
    ///             0x34 => 0x40,
    ///             0x40 => 0x0002_0011,
    ///             0x44 => 1,
    ///             _ => 0,
    ///         }
    ///     }
    ///     fn write32(&mut self, _: BusDeviceFunction, register: Register<u32>, value: u32) {
    ///         if register.offset() == 0x14 {
    ///             self.probing = value == u32::MAX;
    ///             if !self.probing {
    ///                 self.bar1 = value;
    ///             }
    ///         }
    ///     }
    /// }
    ///
    //
    /// struct Table(Vec<(u32, u32)>);
    ///
    /// impl MsixTableAccess for Table {
    ///     fn write32(&mut self, table_offset: u32, value: u32) {
    ///         self.0.push((table_offset, value));
    ///     }
    /// }
    ///
    /// let function = BusDeviceFunction::new(0, 1, 0).unwrap();
    /// let mut window = Function {
    ///     bar1: 0x4000_0000,
    ///     probing: false,
    /// };
    /// let msix = msix_capability(function, &mut window).unwrap().unwrap();
    /// let Ok(BarSlot::Bar(bar)) = read_bar(function, &mut window, usize::from(msix.table_bar()))
    /// else {
    ///     panic!("BAR 1 was not sized");
    /// };
    /// let mut table = Table(Vec::new());
    /// msix.program_entry(&bar, &mut table, 0, 0xfee0_1000, 0x0040).unwrap();
    /// assert_eq!(
    ///     table.0,
    ///     [(12, 1), (0, 0xfee0_1000), (4, 0), (8, 0x0040)]
    /// );
    /// ```
    pub fn program_entry<T: MsixTableAccess + ?Sized>(
        &self,
        bar: &Bar,
        table: &mut T,
        index: u16,
        message_physical_address: u64,
        message_data: u32,
    ) -> Result<(), MsixProgrammingError> {
        let entry_offset = self.entry_base_offset(bar, index)?;
        table.write32(entry_offset + 12, MSIX_ENTRY_MASKED);
        table.write32(entry_offset, message_physical_address as u32);
        table.write32(entry_offset + 4, (message_physical_address >> 32) as u32);
        table.write32(entry_offset + 8, message_data);
        Ok(())
    }

    /// Mask or unmask entry `index`, changing nothing else.
    ///
    /// One dword is written at entry offset 12: [`MSIX_ENTRY_MASKED`] for `true` and `0` for
    /// `false`. The method does not read the current value, because vector control has one
    /// writable bit and bits 31:1 are reserved and written as zero.
    ///
    /// # Errors
    ///
    /// The three checks run in the same order as [`MsixCapability::program_entry`], before the
    /// write, and a refused call writes nothing.
    pub fn set_entry_masked<T: MsixTableAccess + ?Sized>(
        &self,
        bar: &Bar,
        table: &mut T,
        index: u16,
        masked: bool,
    ) -> Result<(), MsixProgrammingError> {
        let entry_offset = self.entry_base_offset(bar, index)?;
        let value = if masked { MSIX_ENTRY_MASKED } else { 0 };
        table.write32(entry_offset + 12, value);
        Ok(())
    }
}
