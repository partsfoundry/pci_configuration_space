//! The registers of a function's configuration space, typed by their width, and the access trait
//! a host implements to reach them.

use core::fmt;

use crate::{BusDeviceFunction, SegmentGroup};

/// **How the crate reaches a function's configuration space**: one dword read and one dword
/// write, at a [`Register<u32>`] of the function's 4 KiB, with the byte and word accesses provided
/// on top. A host operating system implements it over volatile accessors at
/// `ecam_base + function.enhanced_configuration_access_mechanism_offset() + register.offset()`; a test implements it over an array.
/// A [`Register`] is aligned and inside the 4 KiB by construction, so neither checks either.
///
/// **The narrow accesses.** [`read_u8`](Self::read_u8) and [`read_u16`](Self::read_u16) shift the
/// register's bytes out of the dword that holds it; [`write_u8`](Self::write_u8) and
/// [`write_u16`](Self::write_u16) read that dword, replace those bytes and write it back. A host with
/// native narrow access (x86 ports, or an ECAM window that takes narrow loads) overrides the four.
///
/// The derived write writes the bytes beside the register back as it read them, so a
/// write-one-to-clear bit there that reads one is cleared. The Status register beside
/// [`COMMAND_REGISTER`](crate::COMMAND_REGISTER) holds such bits, which is why
/// [`write_command`](crate::write_command) writes zeros in the status half. Linux's
/// `pci_generic_config_write32` (`drivers/pci/access.c`) warns of the same hazard.
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register};
///
/// /// One function's configuration space, and nothing anywhere else.
/// struct OneFunction(core::cell::RefCell<[u32; 1024]>);
///
/// impl ConfigurationAccess for OneFunction {
///     fn read_u32(&self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
///         let index = register.offset() as usize / 4;
///         if function.enhanced_configuration_access_mechanism_offset() == 0 { self.0.borrow()[index] } else { u32::MAX }
///     }
///     fn write_u32(&self, function: BusDeviceFunction, register: Register<u32>, value: u32) {
///         let index = register.offset() as usize / 4;
///         if function.enhanced_configuration_access_mechanism_offset() == 0 { self.0.borrow_mut()[index] = value }
///     }
/// }
/// ```
///
/// **One access is one segment group's window.** [`segment_group`](Self::segment_group) says which
/// segment group it is a window into, so a walk can refuse an address meant for another, and the
/// methods below take no segment group: one window, one dword at a time. The methods take `&self`,
/// so a caller may share one window across contexts and keeps the ordering between them itself.
/// Name: ratified 2026-12-16 (UTC).
#[doc(alias = "ConfigRegionAccess")]
#[doc(alias = "pci_read_config")]
pub trait ConfigurationAccess {
    /// **The segment group this access is a window into**: the one whose ECAM base the host adds
    /// `function.enhanced_configuration_access_mechanism_offset()` to.
    ///
    /// A walk compares it with the segment group of the address it is about to read, and refuses
    /// the read with [`SegmentGroupError::NotServed`](crate::SegmentGroupError::NotServed) when
    /// the two disagree, naming both. The default is [`SegmentGroup::ZERO`], the single window of
    /// a single-segment machine, so an implementation for that machine says nothing and behaves as
    /// it did; an implementation that serves another segment group, or one of several, overrides
    /// this, and one that serves several gives each window an access of its own.
    /// Name: ratified 2026-12-16 (UTC).
    fn segment_group(&self) -> SegmentGroup {
        SegmentGroup::ZERO
    }

    /// Read the dword `register` of `function`'s configuration space. A function nobody occupies
    /// answers `0xffff_ffff`, as the hardware does.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "read32")]
    fn read_u32(&self, function: BusDeviceFunction, register: Register<u32>) -> u32;

    /// Write `value` to the dword `register` of `function`'s configuration space.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "write32")]
    fn write_u32(&self, function: BusDeviceFunction, register: Register<u32>, value: u32);

    /// Read the word `register`: by default, the two bytes of the dword that holds it, read with
    /// [`read_u32`](Self::read_u32).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "read16")]
    fn read_u16(&self, function: BusDeviceFunction, register: Register<u16>) -> u16 {
        (self.read_u32(function, register.double_word()) >> register.shift()) as u16
    }

    /// Write `value` to the word `register`: by default, a read of the dword that holds it and a
    /// write of that dword with the two bytes replaced. The other two bytes are written back as
    /// they were read, with the hazard the trait's documentation names.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "write16")]
    fn write_u16(&self, function: BusDeviceFunction, register: Register<u16>, value: u16) {
        let double_word = register.double_word();
        let kept = self.read_u32(function, double_word) & !(0xffff << register.shift());
        self.write_u32(
            function,
            double_word,
            kept | (u32::from(value) << register.shift()),
        );
    }

    /// Read the byte `register`: by default, its byte of the dword that holds it, read with
    /// [`read_u32`](Self::read_u32).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "read8")]
    fn read_u8(&self, function: BusDeviceFunction, register: Register<u8>) -> u8 {
        (self.read_u32(function, register.double_word()) >> register.shift()) as u8
    }

    /// Write `value` to the byte `register`: by default, a read of the dword that holds it and a
    /// write of that dword with the one byte replaced. The other three bytes are written back as
    /// they were read, with the hazard the trait's documentation names.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "write8")]
    fn write_u8(&self, function: BusDeviceFunction, register: Register<u8>, value: u8) {
        let double_word = register.double_word();
        let kept = self.read_u32(function, double_word) & !(0xff << register.shift());
        self.write_u32(
            function,
            double_word,
            kept | (u32::from(value) << register.shift()),
        );
    }
}

/// The size of one function's configuration space in bytes: 256 conventional bytes and the
/// extended space above them, as the ECAM window lays it out.
const CONFIGURATION_SPACE_BYTES: u32 = 4096;

/// **The widths a configuration register can have**: `u8`, `u16` and `u32`, the byte, word and
/// dword accesses that configuration space defines. Sealed: no other type implements it, so a
/// [`Register`] is always one of the three.
/// Name: ratified 2026-12-16 (UTC).
pub trait RegisterWidth: sealed::Sealed {}

impl RegisterWidth for u8 {}
impl RegisterWidth for u16 {}
impl RegisterWidth for u32 {}

mod sealed {
    use super::{BusDeviceFunction, ConfigurationAccess, Register, RegisterWidth};

    /// What [`read`](super::read) and [`write`](fn@super::write) need of a width: its size, and the
    /// access method of [`ConfigurationAccess`] that reads and writes it.
    pub trait Sealed: Copy + Sized {
        /// The width in bytes, which is also the alignment a register of it needs.
        const BYTES: u32;
        /// Read `register` through the access method of this width.
        fn read<A: ConfigurationAccess + ?Sized>(
            access: &A,
            function: BusDeviceFunction,
            register: Register<Self>,
        ) -> Self
        where
            Self: RegisterWidth;
        /// Write `register` through the access method of this width.
        fn write<A: ConfigurationAccess + ?Sized>(
            access: &A,
            function: BusDeviceFunction,
            register: Register<Self>,
            value: Self,
        ) where
            Self: RegisterWidth;
    }

    impl Sealed for u8 {
        const BYTES: u32 = 1;
        fn read<A: ConfigurationAccess + ?Sized>(
            access: &A,
            function: BusDeviceFunction,
            register: Register<u8>,
        ) -> u8 {
            access.read_u8(function, register)
        }
        fn write<A: ConfigurationAccess + ?Sized>(
            access: &A,
            function: BusDeviceFunction,
            register: Register<u8>,
            value: u8,
        ) {
            access.write_u8(function, register, value);
        }
    }

    impl Sealed for u16 {
        const BYTES: u32 = 2;
        fn read<A: ConfigurationAccess + ?Sized>(
            access: &A,
            function: BusDeviceFunction,
            register: Register<u16>,
        ) -> u16 {
            access.read_u16(function, register)
        }
        fn write<A: ConfigurationAccess + ?Sized>(
            access: &A,
            function: BusDeviceFunction,
            register: Register<u16>,
            value: u16,
        ) {
            access.write_u16(function, register, value);
        }
    }

    impl Sealed for u32 {
        const BYTES: u32 = 4;
        fn read<A: ConfigurationAccess + ?Sized>(
            access: &A,
            function: BusDeviceFunction,
            register: Register<u32>,
        ) -> u32 {
            access.read_u32(function, register)
        }
        fn write<A: ConfigurationAccess + ?Sized>(
            access: &A,
            function: BusDeviceFunction,
            register: Register<u32>,
            value: u32,
        ) {
            access.write_u32(function, register, value);
        }
    }
}

/// **A register of configuration space**: its byte offset in a function's 4 KiB, and its width
/// `T` (`u8`, `u16` or `u32`) as part of the type. Every value is aligned to its width and lies
/// whole inside the 4 KiB, so a byte register cannot be read as a dword, and no access straddles
/// two dwords or runs past the function's space.
///
/// The bound is the 4 KiB of PCI Express, which the ECAM window gives every function. A host that
/// reaches only the 256 conventional bytes (the port mechanism of x86) answers an offset above them
/// as it chooses, as a function without extended space does; all-ones is the usual answer.
///
/// A constant is built with [`Register::new`], which refuses a misaligned or out-of-range offset
/// at compile time. An offset known only at run time, such as one inside a capability, goes
/// through [`Register::try_new`] or [`CapabilityEntry::register`](crate::CapabilityEntry::register), which answer a
/// [`RegisterError`].
///
/// Prior art: FreeBSD's `pci_read_config(dev, reg, width)` passes the width as a run-time number,
/// OpenBSD's `pcireg.h` names each register's offset with a macro and leaves the width to the
/// caller, and `pci_types` reads dwords alone. Here the width is a type, as `tock-registers` and
/// `safe-mmio` type their memory-mapped registers.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{Register, RegisterError};
///
/// // The Cache Line Size byte, at 0x0c.
/// const CACHE_LINE_SIZE: Register<u8> = Register::new(0x0c);
/// assert_eq!(CACHE_LINE_SIZE.offset(), 0x0c);
///
/// // A word at an odd offset is refused.
/// assert!(matches!(
///     Register::<u16>::try_new(0x0d),
///     Err(RegisterError::Misaligned { offset: 0x0d, .. })
/// ));
/// ```
/// Name: ratified 2026-12-16 (UTC).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Register<T: RegisterWidth> {
    offset: u32,
    width: core::marker::PhantomData<T>,
}

impl<T: RegisterWidth> Register<T> {
    /// The register at byte `offset`, for a constant.
    ///
    /// # Panics
    ///
    /// When `offset` is not a multiple of the width, or the register would end past 4 KiB. In a
    /// `const` item the panic is a compile error, which is what this constructor is for; an offset
    /// computed at run time goes through [`Register::try_new`].
    ///
    /// # Examples
    ///
    /// A misaligned constant does not compile:
    ///
    /// ```compile_fail,E0080
    /// use pci_configuration_space::Register;
    ///
    /// const STRADDLES: Register<u32> = Register::new(0x0e);
    /// let _ = STRADDLES;
    /// ```
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn new(offset: u32) -> Self {
        match Self::try_new(offset) {
            Ok(register) => register,
            Err(RegisterError::Misaligned { .. }) => {
                panic!("a register offset must be a multiple of the register's width")
            }
            Err(_) => panic!("a register must end inside the 4 KiB of configuration space"),
        }
    }

    /// The register at byte `offset`, or the reason there is none.
    ///
    /// # Errors
    ///
    /// [`RegisterError::Misaligned`] when `offset` is not a multiple of the width, and
    /// [`RegisterError::OutOfRange`] when it is 4096 or above, past the function's space.
    /// Name: ratified 2026-12-16 (UTC).
    pub const fn try_new(offset: u32) -> Result<Self, RegisterError> {
        if !offset.is_multiple_of(T::BYTES) {
            return Err(RegisterError::Misaligned {
                offset,
                width_bytes: T::BYTES as u8,
            });
        }
        if offset >= CONFIGURATION_SPACE_BYTES {
            return Err(RegisterError::OutOfRange { offset });
        }
        Ok(Register {
            offset,
            width: core::marker::PhantomData,
        })
    }

    /// The register's byte offset in the function's configuration space.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn offset(self) -> u32 {
        self.offset
    }

    /// The double word that holds the register.
    const fn double_word(self) -> Register<u32> {
        Register {
            offset: self.offset & !3,
            width: core::marker::PhantomData,
        }
    }

    /// How far the register's bytes sit above bit 0 of the dword that holds them.
    const fn shift(self) -> u32 {
        (self.offset & 3) * 8
    }
}

/// Prints the width and the offset, `Register<u8>(0x3d)`.
impl<T: RegisterWidth> fmt::Debug for Register<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Register<u{}>({:#04x})", T::BYTES * 8, self.offset)
    }
}

/// **Why [`Register::try_new`] or [`CapabilityEntry::register`](crate::CapabilityEntry::register) refused an offset.**
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RegisterError {
    /// The offset is not a multiple of the register's width, so the access would not be aligned.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    Misaligned {
        /// The offset given.
        /// Name: ratified 2026-12-16 (UTC).
        offset: u32,
        /// The register's width in bytes: 1, 2 or 4.
        /// Name: ratified 2026-12-16 (UTC).
        width_bytes: u8,
    },
    /// The offset is 4096 or above, past the end of a function's configuration space.
    /// Name: ratified 2026-12-16 (UTC).
    #[non_exhaustive]
    OutOfRange {
        /// The offset given; `u32::MAX` when a capability's offset plus the relative offset
        /// passes the top of a `u32`.
        /// Name: ratified 2026-12-16 (UTC).
        offset: u32,
    },
}

impl fmt::Display for RegisterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            RegisterError::Misaligned {
                offset,
                width_bytes,
            } => write!(
                f,
                "register offset {offset:#x} is not a multiple of its width, {width_bytes} bytes"
            ),
            RegisterError::OutOfRange { offset } => write!(
                f,
                "register offset {offset:#x} is past the 4096 bytes of configuration space"
            ),
        }
    }
}

impl core::error::Error for RegisterError {}

/// **Read `register` of `function`**, through the access method of the register's width.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, read};
///
/// struct Words(core::cell::RefCell<[u32; 1024]>);
/// impl ConfigurationAccess for Words {
///     fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         self.0.borrow()[register.offset() as usize / 4]
///     }
///     fn write_u32(&self, _: BusDeviceFunction, register: Register<u32>, value: u32) {
///         self.0.borrow_mut()[register.offset() as usize / 4] = value;
///     }
/// }
///
/// let space = Words(core::cell::RefCell::new([0; 1024]));
/// space.0.borrow_mut()[0x0c / 4] = 0x0080_0010; // header type 0x80 at byte 0x0e, cache line 0x10 at 0x0c
/// let function = BusDeviceFunction::new(0, 1, 0).unwrap();
/// assert_eq!(read(function, &space, Register::<u8>::new(0x0e)), 0x80);
/// assert_eq!(read(function, &space, Register::<u16>::new(0x0c)), 0x0010);
/// ```
/// Name: ratified 2026-12-16 (UTC).
#[must_use]
pub fn read<T: RegisterWidth, A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
    register: Register<T>,
) -> T {
    T::read(access, function, register)
}

/// **Write `value` to `register` of `function`**, through the access method of the register's
/// width. A byte or word write that the host derives from dword access writes the register's
/// neighbors back as read; [`ConfigurationAccess`] names the hazard.
/// Name: ratified 2026-12-16 (UTC).
pub fn write<T: RegisterWidth, A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
    register: Register<T>,
    value: T,
) {
    T::write(access, function, register, value);
}

#[cfg(test)]
mod tests;
