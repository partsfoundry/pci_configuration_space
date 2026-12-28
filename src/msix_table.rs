//! Programming an MSI-X vector table entry.
//!
//! The crate decodes a function's [`MessageSignaledInterruptExtendedCapability`], which names the base address register and
//! byte offset of its table, but the table lives in memory the caller maps, not in configuration
//! space. [`MessageSignaledInterruptExtendedTableAccess`] is the window through which a caller's implementation writes that
//! memory with volatile access; [`MessageSignaledInterruptExtendedCapability::program_entry`] and
//! [`MessageSignaledInterruptExtendedCapability::set_entry_masked`] define the writes.
//!
//! Offsets the trait passes are bytes from the first byte of the table, not from the base address
//! register: the table starts at bus address `base_address_register.base_bus_address() + capability.table_offset()`,
//! and the caller maps the processor's physical address for it.
//! Error fields name the capability's configuration-space offset and the entry's end within the
//! base address register, so no coordinate system shares a name with another.
//!
//! **Why the control dword is written first.** One table entry holds a 64-bit message address, a
//! 32-bit message data field and the vector control dword at offset 12. `program_entry` writes the
//! control dword with [`MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED`] first, then address low, address high and data.
//! Whatever the entry held before the call, it is masked from that first write onward, and no
//! prefix of the sequence after it leaves the entry armed. An entry that was armed before the call
//! can deliver on its old contents until that first write, so the caller still sets the
//! capability's function mask ([`MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK`](crate::MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK)) before
//! programming the table, as the driver
//! sequence in `docs/msix-table.md` shows; the method does not replace that guard. `program_entry` leaves
//! the entry masked, and `set_entry_masked` sets the mask bit to what the caller asks.
//!
//! **What the `&mut self` receiver gives up.** A caller that shares a table between contexts orders
//! its own writes under a lock. The receiver keeps two writers distinguishable and saves an
//! exclusive mapping from interior mutability.

use super::{
    BaseAddressRegister, BaseAddressRegisterSpace, MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES,
    MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED, MessageSignaledInterruptExtendedCapability,
};
use core::fmt;

/// How the crate reaches an MSI-X vector table: the memory a function's table occupies, as a
/// window the caller maps.
///
/// The offsets are bytes from the first byte of the table, not from the base address register: the
/// table starts at bus address `base_address_register.base_bus_address() + capability.table_offset()`, and the
/// caller maps the processor's physical address for it. An
/// implementation must reach the memory with volatile access, because the function reads the entry
/// when it delivers an interrupt, and it takes `&mut self` so two writers stay distinguishable
/// without interior mutability.
/// Name: ratified 2026-12-16 (UTC).
pub trait MessageSignaledInterruptExtendedTableAccess {
    /// Write the 32-bit `value` at `table_offset` bytes from the first byte of the table, with
    /// volatile access.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "write32")]
    fn write(&mut self, table_offset: u32, value: u32);
}

/// **Why a table entry was refused.** `offset` is the capability's byte offset in configuration
/// space.
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MessageSignaledInterruptExtendedProgrammingError {
    /// Entry `index` is past the last entry of a table of `table_entry_count` entries.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    EntryOutOfRange {
        /// Where the MSI-X capability starts in configuration space.
        /// Name: ratified 2026-12-16 (UTC).
        offset: u32,
        /// The table's entry count the capability states.
        /// Name: ratified 2026-12-16 (UTC).
        #[doc(alias = "entries")]
        table_entry_count: u16,
        /// The entry index the caller asked for.
        /// Name: ratified 2026-12-16 (UTC).
        index: u16,
    },
    /// The table's base address register is in I/O space, and the table must be memory.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    #[doc(alias = "TableBarIsNotMemory")]
    TableBaseAddressRegisterIsNotMemory {
        /// Where the MSI-X capability starts in configuration space.
        /// Name: ratified 2026-12-16 (UTC).
        offset: u32,
        /// The base address register index the capability states.
        /// Name: ratified 2026-12-16 (UTC).
        #[doc(alias = "bar")]
        base_address_register_index: u8,
    },
    /// (`EntryDoesNotFitBaseAddressRegister`, PCI Local Bus Specification 3.0 section 6.8.2.7)
    /// Entry `index` ends past the base address register's size.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "table entry does not fit its base address register")]
    #[non_exhaustive]
    EntryDoesNotFitBaseAddressRegister {
        /// Where the MSI-X capability starts in configuration space.
        /// Name: ratified 2026-12-16 (UTC).
        offset: u32,
        /// The base address register index the capability states.
        /// Name: ratified 2026-12-16 (UTC).
        #[doc(alias = "bar")]
        base_address_register_index: u8,
        /// The entry index the caller asked for.
        /// Name: ratified 2026-12-16 (UTC).
        index: u16,
        /// How many bytes into the base address register the entry ends.
        /// Name: ratified 2026-12-16 (UTC).
        #[doc(alias = "bar_offset_bytes")]
        base_address_register_offset_bytes: u64,
        /// The base address register's size in bytes.
        /// Name: ratified 2026-12-16 (UTC).
        size_bytes: u64,
    },
}

impl fmt::Display for MessageSignaledInterruptExtendedProgrammingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            MessageSignaledInterruptExtendedProgrammingError::EntryOutOfRange {
                offset,
                table_entry_count,
                index,
            } => write!(
                f,
                "MSI-X capability at {offset:#x} has {table_entry_count} table entries, and entry {index} is past the last"
            ),
            MessageSignaledInterruptExtendedProgrammingError::TableBaseAddressRegisterIsNotMemory { offset, base_address_register_index } => write!(
                f,
                "MSI-X capability at {offset:#x} puts its table in base address register {base_address_register_index}, which is I/O space, and the table must be memory"
            ),
            MessageSignaledInterruptExtendedProgrammingError::EntryDoesNotFitBaseAddressRegister {
                offset,
                base_address_register_index,
                index,
                base_address_register_offset_bytes,
                size_bytes,
            } => write!(
                f,
                "entry {index} of the MSI-X capability at {offset:#x} ends {base_address_register_offset_bytes:#x} bytes into base address register {base_address_register_index}, past its {size_bytes:#x} bytes"
            ),
        }
    }
}

impl core::error::Error for MessageSignaledInterruptExtendedProgrammingError {}

impl MessageSignaledInterruptExtendedCapability {
    /// Check `base_address_register` and `index` in the documented refusal order, and answer `index`'s byte offset
    /// from the first byte of the table.
    fn entry_base_offset(
        &self,
        base_address_register: &BaseAddressRegister,
        index: u16,
    ) -> Result<u32, MessageSignaledInterruptExtendedProgrammingError> {
        if base_address_register.space() != BaseAddressRegisterSpace::Memory {
            return Err(
                MessageSignaledInterruptExtendedProgrammingError::TableBaseAddressRegisterIsNotMemory {
                    offset: self.capability_offset,
                    base_address_register_index: self.table_base_address_register_index,
                },
            );
        }
        if index >= self.table_entry_count {
            return Err(
                MessageSignaledInterruptExtendedProgrammingError::EntryOutOfRange {
                    offset: self.capability_offset,
                    table_entry_count: self.table_entry_count,
                    index,
                },
            );
        }
        let base_address_register_offset_bytes = u64::from(self.table_offset)
            + u64::from(index) * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES
            + MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES;
        if base_address_register_offset_bytes > base_address_register.size_bytes() {
            return Err(MessageSignaledInterruptExtendedProgrammingError::EntryDoesNotFitBaseAddressRegister {
                offset: self.capability_offset,
                base_address_register_index: self.table_base_address_register_index,
                index,
                base_address_register_offset_bytes,
                size_bytes: base_address_register.size_bytes(),
            });
        }
        Ok(u32::from(index) * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES as u32)
    }

    /// Write entry `index` with `message_physical_address` and `message_data`, and leave it masked.
    ///
    /// The four dwords go in this order: vector control at entry offset 12 with
    /// [`MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED`], message address low at offset 0, message address high at offset 4,
    /// and message data at offset 8. The first write masks the entry whatever it held on entry, so
    /// no prefix of the writes after it leaves the entry armed. An entry that was armed before the
    /// call can deliver on its old contents until that first write: set the capability's function
    /// mask ([`MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK`](crate::MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK)) before programming the table, and
    /// clear it only after every
    /// entry is programmed. The entry stays masked on return;
    /// [`MessageSignaledInterruptExtendedCapability::set_entry_masked`] unmasks it when the caller chooses.
    ///
    /// The `base_address_register` is the [`BaseAddressRegister`] for the slot [`MessageSignaledInterruptExtendedCapability::table_base_address_register_index`] names, read with
    /// [`read_base_address_register`](crate::read_base_address_register). `BaseAddressRegister` carries no slot number, so a caller that passes another
    /// slot's register is not refused.
    ///
    /// # Errors
    ///
    /// All three checks run in this order before the first write, and a refused call writes
    /// nothing: [`MessageSignaledInterruptExtendedProgrammingError::TableBaseAddressRegisterIsNotMemory`] when `base_address_register` is I/O space,
    /// [`MessageSignaledInterruptExtendedProgrammingError::EntryOutOfRange`] when `index` is at or above the entry count, and
    /// [`MessageSignaledInterruptExtendedProgrammingError::EntryDoesNotFitBaseAddressRegister`] when the entry ends past
    /// `base_address_register.size_bytes()`.
    /// Name: ratified 2026-12-16 (UTC).
    ///
    //
    /// # Examples
    ///
    /// ```
    /// use pci_configuration_space::{
    ///     BaseAddressRegisterSlot, BusDeviceFunction, ConfigurationAccess, MessageSignaledInterruptExtendedTableAccess, Register,
    ///     message_signaled_interrupt_extended_capability, read_base_address_register,
    /// };
    ///
    /// struct Function {
    ///     base_address_register_1: core::cell::Cell<u32>,
    ///     probing: core::cell::Cell<bool>,
    /// }
    ///
    /// impl ConfigurationAccess for Function {
    ///     fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
    ///         match register.offset() {
    ///             0x04 => 1 << 20,
    ///             0x14 if self.probing.get() => 0xffff_f000,
    ///             0x14 => self.base_address_register_1.get(),
    ///             0x34 => 0x40,
    ///             0x40 => 0x0002_0011,
    ///             0x44 => 1,
    ///             _ => 0,
    ///         }
    ///     }
    ///     fn write_u32(&self, _: BusDeviceFunction, register: Register<u32>, value: u32) {
    ///         if register.offset() == 0x14 {
    ///             self.probing.set(value == u32::MAX);
    ///             if !self.probing.get() {
    ///                 self.base_address_register_1.set(value);
    ///             }
    ///         }
    ///     }
    /// }
    ///
    //
    /// struct Table(Vec<(u32, u32)>);
    ///
    /// impl MessageSignaledInterruptExtendedTableAccess for Table {
    ///     fn write(&mut self, table_offset: u32, value: u32) {
    ///         self.0.push((table_offset, value));
    ///     }
    /// }
    ///
    /// let function = BusDeviceFunction::new(0, 1, 0).unwrap();
    /// let window = Function {
    ///     base_address_register_1: core::cell::Cell::new(0x4000_0000),
    ///     probing: core::cell::Cell::new(false),
    /// };
    /// let msix = message_signaled_interrupt_extended_capability(function, &window).unwrap().unwrap();
    /// let Ok(BaseAddressRegisterSlot::Sized(base_address_register)) = read_base_address_register(function, &window, usize::from(msix.table_base_address_register_index()))
    /// else {
    ///     panic!("BAR 1 was not sized");
    /// };
    /// let mut table = Table(Vec::new());
    /// msix.program_entry(&base_address_register, &mut table, 0, 0xfee0_1000, 0x0040).unwrap();
    /// assert_eq!(
    ///     table.0,
    ///     [(12, 1), (0, 0xfee0_1000), (4, 0), (8, 0x0040)]
    /// );
    /// ```
    pub fn program_entry<T: MessageSignaledInterruptExtendedTableAccess + ?Sized>(
        &self,
        base_address_register: &BaseAddressRegister,
        table: &mut T,
        index: u16,
        message_physical_address: u64,
        message_data: u32,
    ) -> Result<(), MessageSignaledInterruptExtendedProgrammingError> {
        let entry_offset = self.entry_base_offset(base_address_register, index)?;
        table.write(
            entry_offset + 12,
            MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED,
        );
        table.write(entry_offset, message_physical_address as u32);
        table.write(entry_offset + 4, (message_physical_address >> 32) as u32);
        table.write(entry_offset + 8, message_data);
        Ok(())
    }

    /// Mask or unmask entry `index`, changing nothing else.
    ///
    /// One dword is written at entry offset 12: [`MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED`] for `true` and `0` for
    /// `false`. The method does not read the current value, because vector control has one
    /// writable bit and bits 31:1 are reserved and written as zero.
    ///
    /// # Errors
    ///
    /// The three checks run in the same order as [`MessageSignaledInterruptExtendedCapability::program_entry`], before the
    /// write, and a refused call writes nothing.
    /// Name: ratified 2026-12-16 (UTC).
    pub fn set_entry_masked<T: MessageSignaledInterruptExtendedTableAccess + ?Sized>(
        &self,
        base_address_register: &BaseAddressRegister,
        table: &mut T,
        index: u16,
        masked: bool,
    ) -> Result<(), MessageSignaledInterruptExtendedProgrammingError> {
        let entry_offset = self.entry_base_offset(base_address_register, index)?;
        let value = if masked {
            MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED
        } else {
            0
        };
        table.write(entry_offset + 12, value);
        Ok(())
    }
}
