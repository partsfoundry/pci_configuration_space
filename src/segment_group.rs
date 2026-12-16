//! A machine's segment groups, and the refusal for an address outside the one its access serves.

use core::fmt;

use crate::ConfigurationAccess;

/// **A PCI segment group**: which of a machine's ECAM windows a function's bus lives under.
///
/// A machine states each of its segment groups as an ECAM range, a segment group number with a
/// bus range beneath it (PCI Express Base Specification, "Enhanced Configuration Access
/// Mechanism"), and every window numbers its buses from zero. The number is the sixteen-bit field
/// that range carries, so a `u16` is its whole domain and the constructor refuses nothing: the
/// type is here so a segment group cannot be handed to a parameter that wants a bus number, and so
/// an address states which window it means. A machine with one window has segment group 0 alone,
/// which [`SegmentGroup::ZERO`] names.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::SegmentGroup;
///
/// let second = SegmentGroup::new(1);
/// assert_eq!(second.get(), 1);
/// assert_ne!(second, SegmentGroup::ZERO);
/// ```
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct SegmentGroup(u16);

impl SegmentGroup {
    /// **Segment group 0**: the one window of a single-segment machine, and the segment group
    /// every access serves unless it says otherwise.
    /// Name: ratified 2026-12-16 (UTC).
    pub const ZERO: SegmentGroup = SegmentGroup(0);

    /// The segment group the ECAM range numbers `group`.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn new(group: u16) -> Self {
        SegmentGroup(group)
    }

    /// The segment group number, 0 to `0xffff`.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// Prints the segment group number as the four hexadecimal digits an ECAM range states, `0001`.
impl fmt::Display for SegmentGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04x}", self.0)
    }
}

/// **Why a walk refused an address: the segment group it names is not the one its access serves.**
///
/// A caller sees this when it built an address in one segment group and handed it to a window into
/// another: a walk of segment group 1, through the access for segment group 0, because the two
/// windows look alike and the second address was meant for the first window. An access that serves
/// several segment groups says so through [`ConfigurationAccess::segment_group`] or gives each
/// window an access of its own; the default is [`SegmentGroup::ZERO`], so an implementation that
/// serves another segment group and does not override that method sees this refusal too.
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SegmentGroupError {
    /// The address names one segment group and the access is a window into another.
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

impl fmt::Display for SegmentGroupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            SegmentGroupError::NotServed { named, served } => write!(
                f,
                "segment group {} is not the one this access serves, segment group {}",
                named.get(),
                served.get()
            ),
        }
    }
}

impl core::error::Error for SegmentGroupError {}

/// **Refuse `address` unless `access` serves it**: the one comparison every walk makes before it
/// reads, so an address of another segment group is refused rather than answered by the wrong
/// window. `Ok(())` when the two agree.
pub(crate) fn ensure_served<A: ConfigurationAccess + ?Sized>(
    named: SegmentGroup,
    access: &A,
) -> Result<(), SegmentGroupError> {
    let served = access.segment_group();
    if named == served {
        Ok(())
    } else {
        Err(SegmentGroupError::NotServed { named, served })
    }
}
