//! The extended capability list of a PCI Express function: the entries that start at byte `0x100`
//! of its 4 KiB of configuration space.

use core::fmt;

use crate::{
    BusDeviceFunction, ConfigurationAccess, Register, RegisterError, RegisterWidth,
    SegmentGroupError, capability_entries,
};

/// The PCI Express capability id in the conventional list (PCI Express Base Specification,
/// section 7.5.3): a function without it has no extended list.
const CAPABILITY_ID_PCI_EXPRESS: u8 = 0x10;

/// Where the extended list starts (PCI Express Base Specification, section 7.6).
const EXTENDED_LIST_START: u32 = 0x100;

/// The most entries one walk visits. An entry takes at least eight bytes of the `0xf00` the list
/// owns, so a list that is not a cycle has at most 480.
const EXTENDED_CAPABILITY_HOPS: usize = 480;

/// **One entry of a function's extended capability list** (PCI Express Base Specification, section
/// 7.6): where it sits, which capability it is, its version and its header.
/// [`extended_capability_entries`] yields one for every entry, whatever its identifier, so a
/// caller can find the advanced error reporting and single-root input and output virtualization
/// capabilities this crate does not decode.
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct ExtendedCapabilityEntry {
    offset: u32,
    header: u32,
}

impl ExtendedCapabilityEntry {
    /// The entry's byte offset in configuration space: at least `0x100`, a multiple of four.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn offset(self) -> u32 {
        self.offset
    }

    /// The extended capability identifier, the low 16 bits of the entry's first dword.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn id(self) -> u16 {
        self.header as u16
    }

    /// The capability's version, bits 16 to 19 of the entry's first dword.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn version(self) -> u8 {
        ((self.header >> 16) & 0xf) as u8
    }

    /// The extended capability header (PCI Express Base Specification, section 7.6): the double
    /// word holding the capability identifier in bits 15:0, the version in 19:16 and the next
    /// pointer in 31:20. The caller reads the rest of the entry through the access.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "first_dword")]
    #[doc(alias = "first dword")]
    #[doc(alias = "dword")]
    #[must_use]
    pub const fn header(self) -> u32 {
        self.header
    }

    /// **The register `relative_offset` bytes into this capability**, of width `T`, to pass to
    /// [`read`](crate::read) or [`write`](fn@crate::write).
    ///
    /// # Errors
    ///
    /// [`RegisterError::Misaligned`] when the capability's offset plus `relative_offset` is not a
    /// multiple of the width, and [`RegisterError::OutOfRange`] when it is past 4 KiB.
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

/// **Every entry of a function's extended capability list**, in list order: an iterator that holds
/// `access` and reads one entry per step.
///
/// The list exists only on a function with the PCI Express capability in its conventional list, as
/// OpenBSD's `pci_get_ext_capability` requires, so any other function yields nothing. The walk ends
/// at a first dword of zero or all ones (an empty list), at a next pointer below `0x100` (back into
/// the conventional space), at a next pointer of zero, and after 480 entries.
/// # Errors
///
/// [`SegmentGroupError::NotServed`] when the address is in a segment group the access does not
/// serve, before the conventional list is read to find the PCI Express capability.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, extended_capability_entries};
///
/// // A PCI Express function: 0x10 in the list at 0x40, and 0x0001 then 0x000b in the extended one.
/// struct Function;
/// impl ConfigurationAccess for Function {
///     fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         match register.offset() {
///             0x04 => 1 << (16 + 4), // status: a capability list exists
///             0x34 => 0x40,
///             0x40 => 0x0000_0010, // PCI Express, end of the conventional list
///             0x100 => 0x1501_0001,
///             0x150 => 0x0001_000b,
///             _ => 0,
///         }
///     }
///     fn write_u32(&self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
/// let access = Function; let function = BusDeviceFunction::new(0, 2, 0).unwrap();
/// let ids: Vec<u16> = extended_capability_entries(function, &access)
///     .unwrap()
///     .map(|entry| entry.id())
///     .collect();
/// assert_eq!(ids, [0x0001, 0x000b]);
/// ```
/// Name: ratified 2026-12-16 (UTC).
#[must_use = "the iterator reads nothing until it is iterated"]
pub fn extended_capability_entries<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &A,
) -> Result<ExtendedCapabilityEntries<'_, A>, SegmentGroupError> {
    crate::ensure_served(bus_device_function.segment_group(), access)?;
    Ok(ExtendedCapabilityEntries {
        access,
        bus_device_function,
        at: None,
        hops: 0,
    })
}

/// The walk in an arbitrary state, for the proof: the walk after `hops` entries with its next
/// entry at `at`. The proof shows one step keeps the walk's invariant, which with the hop count
/// that every step raises is termination for any list; unrolling 480 steps exceeds the model
/// checker's memory.
#[cfg(kani)]
pub(crate) fn walk_in_state<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &A,
    at: u32,
    hops: usize,
) -> ExtendedCapabilityEntries<'_, A> {
    ExtendedCapabilityEntries {
        access,
        bus_device_function,
        at: Some(at),
        hops,
    }
}

#[cfg(kani)]
impl<A: ConfigurationAccess + ?Sized> ExtendedCapabilityEntries<'_, A> {
    pub(crate) fn state(&self) -> (Option<u32>, usize) {
        (self.at, self.hops)
    }
}

/// **The iterator [`extended_capability_entries`] returns**. It holds the access for as long as it
/// lives.
/// Name: ratified 2026-12-16 (UTC).
pub struct ExtendedCapabilityEntries<'a, A: ConfigurationAccess + ?Sized> {
    access: &'a A,
    bus_device_function: BusDeviceFunction,
    /// The next entry's offset; `None` before the first step, `Some(0)` once the walk has ended.
    at: Option<u32>,
    hops: usize,
}

impl<A: ConfigurationAccess + ?Sized> Iterator for ExtendedCapabilityEntries<'_, A> {
    type Item = ExtendedCapabilityEntry;

    fn next(&mut self) -> Option<ExtendedCapabilityEntry> {
        let at = match self.at {
            Some(at) => at,
            None => {
                let is_pci_express = match capability_entries(self.bus_device_function, self.access)
                {
                    Ok(mut entries) => entries.any(|entry| entry.id() == CAPABILITY_ID_PCI_EXPRESS),
                    // This walk's own constructor refused a foreign segment group already, so
                    // this arm is unreachable; a list it cannot read yields no entry either way.
                    Err(_) => false,
                };
                if is_pci_express {
                    EXTENDED_LIST_START
                } else {
                    0
                }
            }
        };
        if at == 0 || self.hops >= EXTENDED_CAPABILITY_HOPS {
            self.at = Some(0);
            return None;
        }
        self.hops += 1;
        let head = self
            .access
            .read_u32(self.bus_device_function, Register::new(at));
        if head == 0 || head == u32::MAX {
            self.at = Some(0);
            return None;
        }
        let next = (head >> 20) & 0xffc;
        self.at = Some(if next < EXTENDED_LIST_START { 0 } else { next });
        Some(ExtendedCapabilityEntry {
            offset: at,
            header: head,
        })
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.at == Some(0) {
            (0, Some(0))
        } else {
            (0, Some(EXTENDED_CAPABILITY_HOPS - self.hops))
        }
    }
}

impl<A: ConfigurationAccess + ?Sized> core::iter::FusedIterator
    for ExtendedCapabilityEntries<'_, A>
{
}

impl<A: ConfigurationAccess + ?Sized> fmt::Debug for ExtendedCapabilityEntries<'_, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtendedCapabilityEntries")
            .field("bus_device_function", &self.bus_device_function)
            .field("at", &self.at)
            .field("hops", &self.hops)
            .finish_non_exhaustive()
    }
}
