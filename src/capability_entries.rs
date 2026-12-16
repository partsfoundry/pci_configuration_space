//! The conventional capability list of a function: the entries the header's capabilities pointer
//! starts, in the first 256 bytes of its configuration space.

use core::fmt;

// Named by the documentation's links alone.
#[cfg(doc)]
use crate::{
    message_signaled_interrupt_capability, message_signaled_interrupt_extended_capability, write,
};

use crate::{
    BusDeviceFunction, CAPABILITIES_POINTER_REGISTER, CAPABILITY_HOPS, ConfigurationAccess,
    Register, RegisterError, RegisterWidth, STATUS_CAPABILITIES_LIST, STATUS_REGISTER,
    SegmentGroupError, read,
};

/// **One entry of a function's capability list** (PCI Local Bus Specification 3.0, section 6.7): where
/// it sits, which capability it is and its first dword. [`capability_entries`] yields one for every
/// entry, whatever its identifier, so a caller can find the capabilities this crate does not decode
/// (PCI Express, power management, another vendor's). The decoded capabilities are
/// [`message_signaled_interrupt_capability`] and [`message_signaled_interrupt_extended_capability`].
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct CapabilityEntry {
    pub(crate) offset: u32,
    pub(crate) id: u8,
    pub(crate) header: u32,
}

impl CapabilityEntry {
    /// The entry's byte offset in configuration space: nonzero and a multiple of four.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn offset(self) -> u32 {
        self.offset
    }

    /// The capability identifier, the entry's first byte.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn id(self) -> u8 {
        self.id
    }

    /// The entry's header: the double word holding the capability identifier, the next pointer
    /// and the two bytes the capability defines for itself. The caller reads the rest of the entry
    /// through the access.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "first dword")]
    #[doc(alias = "dword")]
    #[must_use]
    pub const fn header(self) -> u32 {
        self.header
    }

    /// **The register `relative_offset` bytes into this capability**, of width `T`, to pass to [`read`]
    /// or [`write`](fn@write): a capability's own layout gives offsets from its start.
    /// # Errors
    ///
    /// [`RegisterError::Misaligned`] when the capability's offset plus `relative_offset` is not a
    /// multiple of the width, and [`RegisterError::OutOfRange`] when it is past 4 KiB.
    ///
    /// # Examples
    ///
    /// ```
    /// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, capability_entries, read};
    ///
    /// // One power management capability (identifier 0x01) at 0x40, whose Control and Status
    /// // word at 0x44 reads 0x0003.
    /// struct Function;
    /// impl ConfigurationAccess for Function {
    ///     fn read_u32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
    ///         match register.offset() {
    ///             0x04 => 1 << (16 + 4), // status: a capability list exists
    ///             0x34 => 0x40,
    ///             0x40 => 0x0000_0001,
    ///             0x44 => 0x0000_0003,
    ///             _ => 0,
    ///         }
    ///     }
    ///     fn write_u32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
    /// }
    ///
    /// let function = BusDeviceFunction::new(0, 2, 0).unwrap();
    /// let power = capability_entries(function, &mut Function)
    ///     .unwrap()
    ///     .find(|entry| entry.id() == 0x01)
    ///     .unwrap();
    /// let control_and_status = power.register::<u16>(4).unwrap();
    /// assert_eq!(read(function, &mut Function, control_and_status) & 0b11, 3);
    ///
    /// // A word one byte in is not aligned, and is refused.
    /// assert!(power.register::<u16>(1).is_err());
    /// ```
    /// Name: ratified 2026-12-16 (UTC).
    pub const fn register<T: RegisterWidth>(
        self,
        relative_offset: u32,
    ) -> Result<Register<T>, RegisterError> {
        match self.offset.checked_add(relative_offset) {
            Some(offset) => Register::try_new(offset),
            None => Err(RegisterError::OutOfRange { offset: u32::MAX }),
        }
    }
}

/// **Every entry of a function's capability list**, in list order: an iterator that holds `access`
/// and reads one entry per step. It ends at the end of the list, at a function that reports no
/// list, and after 64 entries, so a list that points at itself ends too.
///
/// # Errors
///
/// [`SegmentGroupError::NotServed`] when the address is in a segment group the access does not
/// serve, before any entry is read.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, capability_entries};
///
/// // A function with two capabilities: identifier 0x01 at 0x40, identifier 0x10 at 0x50.
/// struct Function;
/// impl ConfigurationAccess for Function {
///     fn read_u32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         match register.offset() {
///             0x04 => 1 << (16 + 4), // status: a capability list exists
///             0x34 => 0x40,
///             0x40 => 0x0050_01, // identifier 0x01, next entry at 0x50
///             0x50 => 0x0000_10, // identifier 0x10, end of the list
///             _ => 0,
///         }
///     }
///     fn write_u32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// let function = BusDeviceFunction::new(0, 2, 0).unwrap();
/// let mut access = Function;
/// let mut entries = capability_entries(function, &mut access).unwrap();
/// assert_eq!(entries.next().map(|entry| entry.id()), Some(0x01));
/// assert_eq!(entries.next().map(|entry| entry.id()), Some(0x10));
/// assert!(entries.next().is_none());
/// ```
/// Name: ratified 2026-12-16 (UTC).
#[must_use = "the iterator reads nothing until it is iterated"]
pub fn capability_entries<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
) -> Result<CapabilityEntries<'_, A>, SegmentGroupError> {
    crate::ensure_served(bus_device_function.segment_group(), access)?;
    Ok(CapabilityEntries {
        access,
        bus_device_function,
        at: None,
        hops: 0,
    })
}

/// **The iterator [`capability_entries`] returns**. It holds the access for as long as it lives.
/// Name: ratified 2026-12-16 (UTC).
pub struct CapabilityEntries<'a, A: ConfigurationAccess + ?Sized> {
    access: &'a mut A,
    bus_device_function: BusDeviceFunction,
    /// The next entry's offset; `None` before the first step.
    at: Option<u32>,
    hops: usize,
}

impl<A: ConfigurationAccess + ?Sized> Iterator for CapabilityEntries<'_, A> {
    type Item = CapabilityEntry;

    fn next(&mut self) -> Option<CapabilityEntry> {
        let at = match self.at {
            Some(at) => at,
            None => {
                let status = read(self.bus_device_function, self.access, STATUS_REGISTER);
                if status & STATUS_CAPABILITIES_LIST == 0 {
                    self.at = Some(0);
                    return None;
                }
                u32::from(
                    read(
                        self.bus_device_function,
                        self.access,
                        CAPABILITIES_POINTER_REGISTER,
                    ) & 0xfc,
                )
            }
        };
        if at == 0 || self.hops >= CAPABILITY_HOPS {
            self.at = Some(0);
            return None;
        }
        self.hops += 1;
        let head = self
            .access
            .read_u32(self.bus_device_function, Register::new(at));
        self.at = Some((head >> 8) & 0xfc);
        Some(CapabilityEntry {
            offset: at,
            id: head as u8,
            header: head,
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.at == Some(0) {
            (0, Some(0))
        } else {
            (0, Some(CAPABILITY_HOPS - self.hops))
        }
    }
}

impl<A: ConfigurationAccess + ?Sized> core::iter::FusedIterator for CapabilityEntries<'_, A> {}

impl<A: ConfigurationAccess + ?Sized> fmt::Debug for CapabilityEntries<'_, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CapabilityEntries")
            .field("bus_device_function", &self.bus_device_function)
            .field("at", &self.at)
            .field("hops", &self.hops)
            .finish_non_exhaustive()
    }
}
