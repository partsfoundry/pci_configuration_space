//! PCI configuration space: the decode logic, and none of the memory-mapped input and output. It
//! addresses a function in the enhanced configuration access mechanism (ECAM) window, walks a
//! machine's buses for functions, sizes a function's base address registers, and decodes its
//! capability lists, all through one [`ConfigurationAccess`] the caller implements. A host
//! operating system implements it over volatile accessors into the mapped ECAM window and a test
//! implements it over an array, which is why the crate tests on a host in milliseconds. Every
//! register is a [`Register`], whose type carries its width, so a byte register cannot be read as
//! a dword and no offset is misaligned or past the function's 4 KiB.
//!
//! A function is addressed by bus, device and function number and has 4 KiB of configuration space
//! at `(bus << 20) | (device << 15) | (function << 12)` in the flat ECAM window (PCI Express Base
//! Specification, "Enhanced Configuration Access Mechanism"). Its first 64 bytes are the standard
//! header (PCI Local Bus Specification 3.0, section 6.1): the ids, the command and status
//! registers, the class code, the base address registers (BAR) that say where its register blocks
//! live, and the pointer to its capability list. Message-signaled interrupts (MSI and MSI-X) and
//! the vendor capabilities hang off that list; the crate decodes the first two and walks the rest.
//!
//! What the crate refuses to decode: a header of any type but 0 (an endpoint) and 1 (a PCI-to-PCI
//! bridge) has no BAR registers it knows, a 64-bit BAR in a header's last slot is refused, and a
//! BAR whose writable address bits are not contiguous is refused rather than sized. Every function
//! here is total: a device that answers every read with arbitrary bytes leaves the caller with a
//! bounded, well-formed answer, `None` or a refusal.
//!
//! # Examples
//!
//! See [`walk`] for finding a function, [`read_bars`] for sizing its base address registers,
//! [`read`] for reading one register, and [`InterruptPin::swizzle`] for the legacy interrupt
//! swizzle.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

// Compile the README's example as a documentation test, so it cannot drift from the code.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

use core::fmt;

/// **How the crate reaches a function's configuration space**: one dword read and one dword
/// write, at a [`Register<u32>`] of the function's 4 KiB. The byte and word accesses are provided
/// on top of those two.
///
/// A host operating system implements it over volatile accessors into its mapped ECAM window, at
/// `ecam_base + function.ecam_offset() + register.offset()`; a test implements it over an array.
/// A [`Register`] is aligned to its width and inside the 4 KiB by construction, so an
/// implementation needs no alignment fix-up and no bounds check of its own.
///
/// **The narrow accesses.** [`read8`](Self::read8) and [`read16`](Self::read16) read the dword
/// that holds the register and shift the register's bytes out of it. [`write8`](Self::write8) and
/// [`write16`](Self::write16) read that dword, replace the register's bytes and write the whole
/// dword back. A host with native byte and word access (port input and output on x86, or an ECAM
/// window that accepts narrow loads and stores) overrides the four, and then each touches its own
/// bytes alone.
///
/// The derived write has one hazard, and it is the hardware's: the bytes beside the register are
/// written back as they were read. A bit that clears when a one is written to it (a
/// write-one-to-clear bit) and reads one at that moment is cleared by the write-back. The Status
/// register shares a dword with the Command register and holds such bits, so a derived 16-bit write
/// of [`COMMAND_REGISTER`] clears every error bit the status had set. [`write_command`] avoids it by
/// writing the whole dword with zeros in the status half. A caller who writes a narrow register
/// through the derived method checks its neighbors first. Linux's
/// `pci_generic_config_write32` (`drivers/pci/access.c`) warns of the same hazard on a host bridge
/// that has only dword access.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register};
///
/// /// One function's configuration space, and nothing anywhere else.
/// struct OneFunction([u32; 1024]);
///
/// impl ConfigurationAccess for OneFunction {
///     fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
///         let index = register.offset() as usize / 4;
///         if function.ecam_offset() == 0 { self.0[index] } else { u32::MAX }
///     }
///     fn write32(&mut self, function: BusDeviceFunction, register: Register<u32>, value: u32) {
///         let index = register.offset() as usize / 4;
///         if function.ecam_offset() == 0 { self.0[index] = value }
///     }
/// }
/// ```
///
/// A byte register is not a dword register, so a dword read of the Interrupt Pin byte does not
/// compile:
///
/// ```compile_fail,E0308
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, INTERRUPT_PIN_REGISTER};
///
/// fn pin<A: ConfigurationAccess>(access: &mut A, function: BusDeviceFunction) -> u32 {
///     access.read32(function, INTERRUPT_PIN_REGISTER)
/// }
/// ```
///
/// The byte read of the same register does:
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, INTERRUPT_PIN_REGISTER};
///
/// fn pin<A: ConfigurationAccess>(access: &mut A, function: BusDeviceFunction) -> u8 {
///     access.read8(function, INTERRUPT_PIN_REGISTER)
/// }
/// ```
#[doc(alias = "ConfigRegionAccess")]
#[doc(alias = "pci_read_config")]
pub trait ConfigurationAccess {
    /// Read the dword `register` of `function`'s configuration space. A function nobody occupies
    /// answers `0xffff_ffff`, as the hardware does.
    fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32;

    /// Write `value` to the dword `register` of `function`'s configuration space.
    fn write32(&mut self, function: BusDeviceFunction, register: Register<u32>, value: u32);

    /// Read the word `register`: by default, the two bytes of the dword that holds it, read with
    /// [`read32`](Self::read32).
    fn read16(&mut self, function: BusDeviceFunction, register: Register<u16>) -> u16 {
        (self.read32(function, register.dword()) >> register.shift()) as u16
    }

    /// Write `value` to the word `register`: by default, a read of the dword that holds it and a
    /// write of that dword with the two bytes replaced. The other two bytes are written back as
    /// they were read, with the hazard the trait's documentation names.
    fn write16(&mut self, function: BusDeviceFunction, register: Register<u16>, value: u16) {
        let dword = register.dword();
        let kept = self.read32(function, dword) & !(0xffff << register.shift());
        self.write32(
            function,
            dword,
            kept | (u32::from(value) << register.shift()),
        );
    }

    /// Read the byte `register`: by default, its byte of the dword that holds it, read with
    /// [`read32`](Self::read32).
    fn read8(&mut self, function: BusDeviceFunction, register: Register<u8>) -> u8 {
        (self.read32(function, register.dword()) >> register.shift()) as u8
    }

    /// Write `value` to the byte `register`: by default, a read of the dword that holds it and a
    /// write of that dword with the one byte replaced. The other three bytes are written back as
    /// they were read, with the hazard the trait's documentation names.
    fn write8(&mut self, function: BusDeviceFunction, register: Register<u8>, value: u8) {
        let dword = register.dword();
        let kept = self.read32(function, dword) & !(0xff << register.shift());
        self.write32(
            function,
            dword,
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
pub trait RegisterWidth: sealed::Sealed {}

impl RegisterWidth for u8 {}
impl RegisterWidth for u16 {}
impl RegisterWidth for u32 {}

mod sealed {
    use super::{BusDeviceFunction, ConfigurationAccess, Register, RegisterWidth};

    /// What [`read`](super::read) and [`write`](fn@write)(super::write) need of a width: its size, and the
    /// access method of [`ConfigurationAccess`] that reads and writes it.
    pub trait Sealed: Copy + Sized {
        /// The width in bytes, which is also the alignment a register of it needs.
        const BYTES: u32;
        /// Read `register` through the access method of this width.
        fn read<A: ConfigurationAccess + ?Sized>(
            access: &mut A,
            function: BusDeviceFunction,
            register: Register<Self>,
        ) -> Self
        where
            Self: RegisterWidth;
        /// Write `register` through the access method of this width.
        fn write<A: ConfigurationAccess + ?Sized>(
            access: &mut A,
            function: BusDeviceFunction,
            register: Register<Self>,
            value: Self,
        ) where
            Self: RegisterWidth;
    }

    impl Sealed for u8 {
        const BYTES: u32 = 1;
        fn read<A: ConfigurationAccess + ?Sized>(
            access: &mut A,
            function: BusDeviceFunction,
            register: Register<u8>,
        ) -> u8 {
            access.read8(function, register)
        }
        fn write<A: ConfigurationAccess + ?Sized>(
            access: &mut A,
            function: BusDeviceFunction,
            register: Register<u8>,
            value: u8,
        ) {
            access.write8(function, register, value);
        }
    }

    impl Sealed for u16 {
        const BYTES: u32 = 2;
        fn read<A: ConfigurationAccess + ?Sized>(
            access: &mut A,
            function: BusDeviceFunction,
            register: Register<u16>,
        ) -> u16 {
            access.read16(function, register)
        }
        fn write<A: ConfigurationAccess + ?Sized>(
            access: &mut A,
            function: BusDeviceFunction,
            register: Register<u16>,
            value: u16,
        ) {
            access.write16(function, register, value);
        }
    }

    impl Sealed for u32 {
        const BYTES: u32 = 4;
        fn read<A: ConfigurationAccess + ?Sized>(
            access: &mut A,
            function: BusDeviceFunction,
            register: Register<u32>,
        ) -> u32 {
            access.read32(function, register)
        }
        fn write<A: ConfigurationAccess + ?Sized>(
            access: &mut A,
            function: BusDeviceFunction,
            register: Register<u32>,
            value: u32,
        ) {
            access.write32(function, register, value);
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
/// through [`Register::try_new`] or [`CapabilityEntry::register`], which answer a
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
///
/// A misaligned constant does not compile:
///
/// ```compile_fail,E0080
/// use pci_configuration_space::Register;
///
/// const STRADDLES: Register<u32> = Register::new(0x0e);
/// let _ = STRADDLES;
/// ```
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
    #[must_use]
    pub const fn offset(self) -> u32 {
        self.offset
    }

    /// The dword that holds the register.
    const fn dword(self) -> Register<u32> {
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

/// **Why [`Register::try_new`] or [`CapabilityEntry::register`] refused an offset.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RegisterError {
    /// The offset is not a multiple of the register's width, so the access would not be aligned.
    #[non_exhaustive]
    Misaligned {
        /// The offset given.
        offset: u32,
        /// The register's width in bytes: 1, 2 or 4.
        width_bytes: u8,
    },
    /// The offset is 4096 or above, past the end of a function's configuration space.
    #[non_exhaustive]
    OutOfRange {
        /// The offset given; `u32::MAX` when a capability's offset plus the relative offset
        /// passes the top of a `u32`.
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
/// struct Words([u32; 1024]);
/// impl ConfigurationAccess for Words {
///     fn read32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         self.0[register.offset() as usize / 4]
///     }
///     fn write32(&mut self, _: BusDeviceFunction, register: Register<u32>, value: u32) {
///         self.0[register.offset() as usize / 4] = value;
///     }
/// }
///
/// let mut space = Words([0; 1024]);
/// space.0[0x0c / 4] = 0x0080_0010; // header type 0x80 at byte 0x0e, cache line 0x10 at 0x0c
/// let function = BusDeviceFunction::new(0, 1, 0).unwrap();
/// assert_eq!(read(function, &mut space, Register::<u8>::new(0x0e)), 0x80);
/// assert_eq!(read(function, &mut space, Register::<u16>::new(0x0c)), 0x0010);
/// ```
#[must_use]
pub fn read<T: RegisterWidth, A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
    register: Register<T>,
) -> T {
    T::read(access, function, register)
}

/// **Write `value` to `register` of `function`**, through the access method of the register's
/// width. A byte or word write that the host derives from dword access writes the register's
/// neighbors back as read; [`ConfigurationAccess`] names the hazard.
pub fn write<T: RegisterWidth, A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
    register: Register<T>,
    value: T,
) {
    T::write(access, function, register, value);
}

/// A function's address: bus, device and function number.
///
/// The ECAM window and the PCI Express requester id both pack these three fields as
/// `bus:8 | device:5 | function:3`. [`BusDeviceFunction::new`] refuses a device number above 31
/// and a function number above 7, so every value of the type names exactly one function.
#[doc(alias = "Bdf")]
#[doc(alias = "BDF")]
#[doc(alias = "bus device function")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BusDeviceFunction {
    bus: u8,
    device: u8,
    function: u8,
}

impl BusDeviceFunction {
    /// The function at `bus`, `device` and `function`.
    ///
    /// # Errors
    ///
    /// [`BusDeviceFunctionError::DeviceOutOfRange`] for a device above 31, and
    /// [`BusDeviceFunctionError::FunctionOutOfRange`] for a function above 7: the five and three
    /// bits of the ECAM layout hold no more.
    ///
    /// # Examples
    ///
    /// ```
    /// use pci_configuration_space::{BusDeviceFunction, BusDeviceFunctionError};
    ///
    /// let disk = BusDeviceFunction::new(0, 1, 0).unwrap();
    /// assert_eq!((disk.bus(), disk.device(), disk.function()), (0, 1, 0));
    ///
    /// // Device 33 is not device 1: a five-bit field has no room for it.
    /// assert!(matches!(
    ///     BusDeviceFunction::new(0, 33, 0),
    ///     Err(BusDeviceFunctionError::DeviceOutOfRange { device: 33, .. })
    /// ));
    /// ```
    pub const fn new(bus: u8, device: u8, function: u8) -> Result<Self, BusDeviceFunctionError> {
        if device > 31 {
            return Err(BusDeviceFunctionError::DeviceOutOfRange { device });
        }
        if function > 7 {
            return Err(BusDeviceFunctionError::FunctionOutOfRange { function });
        }
        Ok(BusDeviceFunction {
            bus,
            device,
            function,
        })
    }

    /// The bus number, 0 to 255.
    #[must_use]
    pub const fn bus(self) -> u8 {
        self.bus
    }

    /// The device number on the bus, 0 to 31.
    #[must_use]
    pub const fn device(self) -> u8 {
        self.device
    }

    /// The function number in the device, 0 to 7.
    #[must_use]
    pub const fn function(self) -> u8 {
        self.function
    }

    /// The function's byte offset inside the ECAM window: 4 KiB per function, laid out
    /// `bus:8 | device:5 | function:3 | offset:12`. This shift-and-or is the ECAM layout, and the
    /// result is below `0x1000_0000`, the size of a 256-bus window.
    #[doc(alias = "enhanced configuration access mechanism")]
    #[must_use]
    pub const fn ecam_offset(self) -> u32 {
        ((self.bus as u32) << 20) | ((self.device as u32) << 15) | ((self.function as u32) << 12)
    }

    /// The **PCI Express (PCIe) requester id**: the 16-bit `bus:8 | device:5 | function:3` a function stamps on
    /// every memory transaction it issues (PCI Express Base Specification, "Requester ID"), and
    /// the key an input and output memory management unit looks a device up by: the Arm System Memory Management Unit version 3 (SMMUv3)
    /// `StreamID` and the RISC-V input and output memory management unit (IOMMU) `device_id` are both this number when the machine's
    /// `iommu-map` is the identity.
    #[must_use]
    pub const fn requester_id(self) -> u16 {
        ((self.bus as u16) << 8) | ((self.device as u16) << 3) | (self.function as u16)
    }
}

/// Prints the function as `bus:device.function` in lowercase hexadecimal, `00:01.0`, the form
/// `lspci` and the kernels' logs use.
impl fmt::Display for BusDeviceFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:02x}:{:02x}.{:x}",
            self.bus, self.device, self.function
        )
    }
}

/// **Why [`BusDeviceFunction::new`] refused a number.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BusDeviceFunctionError {
    /// The device number is above 31, so the five bits of its field cannot hold it.
    #[non_exhaustive]
    DeviceOutOfRange {
        /// The device number given.
        device: u8,
    },
    /// The function number is above 7, so the three bits of its field cannot hold it.
    #[non_exhaustive]
    FunctionOutOfRange {
        /// The function number given.
        function: u8,
    },
}

impl fmt::Display for BusDeviceFunctionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            BusDeviceFunctionError::DeviceOutOfRange { device } => {
                write!(f, "device number {device} is above 31")
            }
            BusDeviceFunctionError::FunctionOutOfRange { function } => {
                write!(f, "function number {function} is above 7")
            }
        }
    }
}

impl core::error::Error for BusDeviceFunctionError {}

/// The Vendor ID and Device ID dword of the standard header (PCI Local Bus Specification 3.0,
/// section 6.2.1): the vendor in the low half, the device in the high half. A vendor of `0xffff`
/// means no function answers.
pub const VENDOR_ID_REGISTER: Register<u32> = Register::new(0x00);
/// The Command register (section 6.2.2), the low half of the dword it shares with the Status
/// register. [`command`] reads it and [`write_command`] writes it without disturbing the status.
pub const COMMAND_REGISTER: Register<u16> = Register::new(0x04);
/// The Status register (section 6.2.3), the high half of the Command dword. The capability walks
/// read its Capabilities List bit.
const STATUS_REGISTER: Register<u16> = Register::new(0x06);
/// The whole Command and Status dword, which [`write_command`] writes with zeros in the status
/// half.
const COMMAND_AND_STATUS_DWORD: Register<u32> = Register::new(0x04);
/// The Class Code and Revision ID dword (section 6.2.4): the 24-bit class code over the 8-bit
/// revision id. The dword read here, shifted right by 8, is the class code.
pub const CLASS_REVISION_REGISTER: Register<u32> = Register::new(0x08);
/// The Header Type byte (section 6.2.1): the layout code in bits 6:0 and the multifunction flag in
/// bit 7. [`header_type`] and [`is_multifunction`] read it.
pub const HEADER_TYPE_REGISTER: Register<u8> = Register::new(0x0e);
/// Base Address Register 0 (section 6.2.5.1); the six BAR registers of a type-0 header follow at
/// four-byte steps.
pub const BAR0_REGISTER: Register<u32> = Register::new(0x10);
/// The Capabilities Pointer byte (section 6.7): where the capability list starts. Its low two
/// bits are reserved.
pub const CAPABILITIES_POINTER_REGISTER: Register<u8> = Register::new(0x34);
/// The Interrupt Pin byte (section 6.2.4): 0 for no pin, 1 to 4 for interrupt A to D.
/// [`interrupt_pin`] reads it.
pub const INTERRUPT_PIN_REGISTER: Register<u8> = Register::new(0x3d);

/// **Header type 1: a PCI-to-PCI bridge**, which is what a PCI Express root port and every switch
/// port present themselves as (PCI-to-PCI Bridge Architecture Specification 1.2, section 3.2). The
/// low seven bits of the header type byte are the layout code (0 an endpoint, 1 a bridge, 2 the
/// long-dead `CardBus` shape), which [`header_type`] returns; bit 7 is the multifunction flag. A
/// bridge's header has two BAR slots where an endpoint has six, and where an endpoint's third BAR
/// sits it carries [`BUS_NUMBERS_REGISTER`] instead.
pub const HEADER_TYPE_BRIDGE: u8 = 1;

/// **Where a type-1 header states the buses behind it**: the primary, secondary and subordinate
/// bus numbers in the low three bytes of the dword at 0x18, then the secondary latency timer
/// (PCI-to-PCI Bridge Architecture Specification 1.2, section 3.2). Firmware writes these during
/// its own enumeration and they are the only record of the topology that exists; nothing derives
/// them, and software that does not read them cannot find a device behind a root port. See
/// [`bridge_buses`].
pub const BUS_NUMBERS_REGISTER: Register<u32> = Register::new(0x18);

/// Command register bit 1, Memory Space Enable (PCI Local Bus Specification 3.0, section 6.2.2):
/// the function responds to memory accesses that hit its BAR registers.
pub const COMMAND_MEMORY_SPACE_ENABLE: u16 = 1 << 1;
/// Command register bit 0, Input and Output Space Enable (section 6.2.2): the function responds to
/// port accesses that hit its I/O BAR registers.
pub const COMMAND_INPUT_OUTPUT_SPACE_ENABLE: u16 = 1 << 0;
/// Command register bit 2, Bus Master Enable (section 6.2.2). Bus mastering is direct memory access (DMA) permission at
/// the PCI level: without it the function cannot issue a single memory transaction. A caller that
/// polices where the DMA goes sets this bit last, after its own checks are in place.
pub const COMMAND_BUS_MASTER_ENABLE: u16 = 1 << 2;

/// Status register bit 4, Capabilities List (PCI Local Bus Specification 3.0, section 6.2.3): this
/// function has a capability list.
const STATUS_CAPABILITIES_LIST: u16 = 1 << 4;

/// **The header layout code of `function`**, with the multifunction bit masked off: 0 an
/// endpoint, [`HEADER_TYPE_BRIDGE`] a bridge (PCI Local Bus Specification 3.0, section 6.2.1).
/// Masked here rather than at every call site, because an unmasked comparison against 1 misses
/// every multifunction bridge, which is what a switch's upstream port is.
#[must_use]
pub fn header_type<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
) -> u8 {
    header_type_byte(function, access) & 0x7f
}

/// **Whether `function`'s device reports itself multifunction**: bit 7 of its header type byte,
/// which decides whether functions 1 to 7 of the device exist at all (PCI Local Bus Specification
/// 3.0, section 6.2.1). It is meaningful on function 0.
#[must_use]
pub fn is_multifunction<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
) -> bool {
    header_type_byte(function, access) & 0x80 != 0
}

/// The whole header type byte, multifunction bit included.
fn header_type_byte<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
) -> u8 {
    read(function, access, HEADER_TYPE_REGISTER)
}

/// **`function`'s command register** (PCI Local Bus Specification 3.0, section 6.2.2): the low
/// half of the dword at [`COMMAND_REGISTER`].
#[must_use]
pub fn command<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
) -> u16 {
    read(function, access, COMMAND_REGISTER)
}

/// **Write `function`'s command register.** The status register shares the dword, and its error
/// bits clear when a one is written to them, so the write carries zeros in the status half and
/// leaves every status bit as it was.
pub fn write_command<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
    command: u16,
) {
    access.write32(function, COMMAND_AND_STATUS_DWORD, u32::from(command));
}

/// **A legacy interrupt pin**, interrupt A to interrupt D (PCI Local Bus
/// Specification 3.0, section 6.2.4).
/// The discriminant is the Interrupt Pin register's own encoding, 1 to 4, so `pin as u8` is what
/// the register reads.
#[doc(alias = "INTx")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum InterruptPin {
    /// Interrupt A, register value 1.
    A = 1,
    /// Interrupt B, register value 2.
    B = 2,
    /// Interrupt C, register value 3.
    C = 3,
    /// Interrupt D, register value 4.
    D = 4,
}

impl InterruptPin {
    /// **The pin this one arrives on at the far side of a bridge**, for a function at device
    /// `function.device()` on the bridge's secondary bus: pin `p` of device `d` becomes pin
    /// `(p - 1 + d) % 4 + 1` (PCI-to-PCI Bridge Architecture Specification 1.2, section 9.1). The
    /// same rotation is what a host bridge applies on a flat bus, so a function directly on the
    /// root bus is swizzled once, and one behind bridges is swizzled at each bridge on the way up,
    /// with each bridge's own device number.
    ///
    /// Prior art: OpenBSD's `PPB_INTERRUPT_SWIZZLE(pin, device)` (`sys/dev/pci/ppbreg.h`,
    /// revision 1.6) is the same rotation, `((pin + device - 1) % 4) + 1`. Linux's
    /// `pci_swizzle_interrupt_pin` (`drivers/pci/irq.c`) agrees, and composes it bridge by bridge.
    /// Which interrupt input the final pin reaches is the host bridge's map, which the caller holds
    /// (on a device-tree machine, its `interrupt-map`).
    ///
    /// # Examples
    ///
    /// ```
    /// use pci_configuration_space::{BusDeviceFunction, InterruptPin};
    ///
    /// // Four devices on pin A land on four different pins, so they do not share one line.
    /// let pins: Vec<InterruptPin> = (0..4)
    ///     .map(|device| InterruptPin::A.swizzle(BusDeviceFunction::new(0, device, 0).unwrap()))
    ///     .collect();
    /// assert_eq!(pins, [InterruptPin::A, InterruptPin::B, InterruptPin::C, InterruptPin::D]);
    ///
    /// // The rotation wraps, which is what makes it a swizzle rather than an offset.
    /// let fifth = BusDeviceFunction::new(0, 4, 0).unwrap();
    /// assert_eq!(InterruptPin::A.swizzle(fifth), InterruptPin::A);
    /// ```
    #[doc(alias = "irq")]
    #[must_use]
    pub const fn swizzle(self, function: BusDeviceFunction) -> InterruptPin {
        match (self as u8 - 1 + function.device()) % 4 {
            0 => InterruptPin::A,
            1 => InterruptPin::B,
            2 => InterruptPin::C,
            _ => InterruptPin::D,
        }
    }
}

/// **`function`'s legacy interrupt pin**, from its Interrupt Pin register (PCI Local Bus
/// Specification 3.0, section 6.2.4): `None` when the register reads 0, the function's way of
/// saying it uses no pin.
///
/// # Errors
///
/// [`InterruptPinError::Reserved`] when the register reads above 4, a value the specification
/// reserves.
pub fn interrupt_pin<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
) -> Result<Option<InterruptPin>, InterruptPinError> {
    match read(function, access, INTERRUPT_PIN_REGISTER) {
        0 => Ok(None),
        1 => Ok(Some(InterruptPin::A)),
        2 => Ok(Some(InterruptPin::B)),
        3 => Ok(Some(InterruptPin::C)),
        4 => Ok(Some(InterruptPin::D)),
        value => Err(InterruptPinError::Reserved { value }),
    }
}

/// **Why [`interrupt_pin`] refused a function's Interrupt Pin register.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InterruptPinError {
    /// The register reads above 4, a value the specification reserves.
    #[non_exhaustive]
    Reserved {
        /// What the register read.
        value: u8,
    },
}

impl fmt::Display for InterruptPinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            InterruptPinError::Reserved { value } => {
                write!(f, "interrupt pin register reads {value}, a reserved value")
            }
        }
    }
}

impl core::error::Error for InterruptPinError {}

/// **The buses a type-1 header says lie behind it.** Firmware's own enumeration wrote these; a
/// caller that does not read them enumerates bus 0 and calls the rest of the machine absent (PCI-to-PCI
/// Bridge Architecture Specification 1.2, section 3.2).
///
/// `subordinate` is the *highest* bus number reachable through this bridge, so `secondary ..=
/// subordinate` is the whole subtree. A bridge that firmware configured but left empty states
/// `secondary == subordinate`; one firmware never configured at all reads back zeros, which
/// [`walk`] treats as "nothing behind it" rather than as a second route to bus 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BridgeBuses {
    primary: u8,
    secondary: u8,
    subordinate: u8,
}

impl BridgeBuses {
    /// The bus the bridge itself sits on.
    #[must_use]
    pub const fn primary(&self) -> u8 {
        self.primary
    }

    /// The bus directly behind the bridge.
    #[must_use]
    pub const fn secondary(&self) -> u8 {
        self.secondary
    }

    /// The highest bus number behind the bridge.
    #[must_use]
    pub const fn subordinate(&self) -> u8 {
        self.subordinate
    }
}

/// Decode the three bus numbers of a type-1 header. Total for any device response: it is three
/// byte fields of one dword and there is no arithmetic to overflow.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BUS_NUMBERS_REGISTER, BusDeviceFunction, ConfigurationAccess, Register, bridge_buses};
///
/// struct Words(&'static [(Register<u32>, u32)]);
/// impl ConfigurationAccess for Words {
///     fn read32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         self.0.iter().find(|(at, _)| *at == register).map_or(0, |(_, word)| *word)
///     }
///     fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// // Primary bus 0, secondary bus 1, subordinate bus 3.
/// let mut port = Words(&[(BUS_NUMBERS_REGISTER, 0x0003_0100)]);
/// let buses = bridge_buses(BusDeviceFunction::new(0, 1, 0).unwrap(), &mut port);
/// assert_eq!((buses.primary(), buses.secondary(), buses.subordinate()), (0, 1, 3));
/// ```
#[must_use]
pub fn bridge_buses<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
) -> BridgeBuses {
    let word = access.read32(bus_device_function, BUS_NUMBERS_REGISTER);
    BridgeBuses {
        primary: (word & 0xff) as u8,
        secondary: ((word >> 8) & 0xff) as u8,
        subordinate: ((word >> 16) & 0xff) as u8,
    }
}

/// **One function the walk met**, with everything a census needs to print and everything the
/// walk itself needs to decide where to go next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Function {
    bus_device_function: BusDeviceFunction,
    vendor_id: u16,
    device_id: u16,
    class: u32,
    header_type: u8,
    multifunction: bool,
    bridge: Option<BridgeBuses>,
}

impl Function {
    /// Where the function lives.
    #[must_use]
    pub const fn bus_device_function(&self) -> BusDeviceFunction {
        self.bus_device_function
    }

    /// The Vendor ID half of the first header dword (PCI Local Bus Specification 3.0, section 6.2.1).
    #[must_use]
    pub const fn vendor_id(&self) -> u16 {
        self.vendor_id
    }

    /// The Device ID half of the first header dword.
    #[must_use]
    pub const fn device_id(&self) -> u16 {
        self.device_id
    }

    /// Class over subclass over programming interface, 24 bits: the dword at
    /// [`CLASS_REVISION_REGISTER`] shifted right by 8. The one thing on the bus that says what a
    /// function *is* rather than who made it.
    #[must_use]
    pub const fn class(&self) -> u32 {
        self.class
    }

    /// The header layout code, **with the multifunction bit already masked off**: 0 an endpoint,
    /// [`HEADER_TYPE_BRIDGE`] a bridge, as [`header_type`] reads it.
    #[must_use]
    pub const fn header_type(&self) -> u8 {
        self.header_type
    }

    /// Whether this function's device reported itself multifunction, which is the bit that
    /// decides whether functions 1 to 7 were probed at all.
    #[must_use]
    pub const fn is_multifunction(&self) -> bool {
        self.multifunction
    }

    /// The buses behind it, for a bridge; `None` for an endpoint.
    #[must_use]
    pub const fn bridge(&self) -> Option<BridgeBuses> {
        self.bridge
    }
}

/// **The buses [`walk`] still has to scan, and the ones it has already queued.** Private, because
/// it is the walk's bookkeeping rather than anything a caller needs; separate from the walk
/// because it is the one part of a bridge walk that can be wrong in a way a test would not see.
///
/// Every bus number a bridge states comes from firmware, so the queue is fed arbitrary bytes. What
/// keeps `queue[tail]` in bounds is that a bus is enqueued only when its bit in `seen` is clear and
/// the bit is set in the same breath, so at most 256 pushes can ever happen; the crate's Kani proofs
/// prove exactly that against any sequence of arbitrary bus numbers, which is the property no
/// fixture test can establish.
struct BusQueue {
    /// Bus numbers waiting to be scanned, `head..tail`.
    queue: [u8; 256],
    /// One bit per bus number: has it ever been enqueued? 256 bits is every bus that exists.
    seen: [u64; 4],
    head: usize,
    tail: usize,
}

impl BusQueue {
    /// A queue holding `root` alone, marked seen so a bridge that names it (a firmware bug, or a
    /// cycle back to the top of the tree) cannot put it in twice.
    fn starting_at(root: u8) -> Self {
        let mut q = BusQueue {
            queue: [0; 256],
            seen: [0; 4],
            head: 0,
            tail: 1,
        };
        q.queue[0] = root;
        q.seen[root as usize >> 6] = 1 << (root & 63);
        q
    }

    /// A queue holding nothing, for a walk whose root bus is at or above its ceiling.
    fn empty() -> Self {
        BusQueue {
            queue: [0; 256],
            seen: [0; 4],
            head: 0,
            tail: 0,
        }
    }

    /// Add `bus` unless it has been queued before. Idempotent per bus number, which is what bounds
    /// the whole walk.
    fn enqueue(&mut self, bus: u8) {
        let (word, bit) = (bus as usize >> 6, 1u64 << (bus & 63));
        if self.seen[word] & bit != 0 {
            return;
        }
        self.seen[word] |= bit;
        self.queue[self.tail] = bus;
        self.tail += 1;
    }

    /// Whether `bus` has ever been queued.
    fn has_queued(&self, bus: u8) -> bool {
        self.seen[bus as usize >> 6] & (1u64 << (bus & 63)) != 0
    }

    fn next_bus(&mut self) -> Option<u8> {
        (self.head < self.tail).then(|| {
            let bus = self.queue[self.head];
            self.head += 1;
            bus
        })
    }
}

/// **Walk a PCI topology from `root_bus`, following bridges**: an iterator that yields each
/// function found and holds `access` while it lives. `ceiling` is the exclusive bus-number bound
/// the caller can actually *read*: a bridge naming a secondary bus at or above it is reported (its
/// [`Function`] carries the bus numbers) but not descended into, because reading an unmapped bus
/// is a fault rather than a finding. A `root_bus` at or above `ceiling` reads nothing, a `ceiling`
/// above 256 is treated as 256, and one of `root_bus + 1` scans the root bus alone.
///
/// Bridge bus numbers come from firmware and can name anything, so the walk is a breadth-first
/// queue over a 256-bit visited set: **each bus is scanned at most once**, a cycle terminates, and
/// nothing recurses or allocates. Bus numbers grow away from the root, so a bridge whose secondary
/// bus is not above its own is reported without being entered: secondary 0 is a bridge never
/// configured, and a lower bus belongs to another part of the tree. The walk covers one root bus
/// of one ECAM window; a machine with several host bridges needs one walk per root bus.
/// Behind a PCI Express downstream port it reads device 0 alone, as [`Walk`] says.
///
/// Prior art: OpenBSD's `pci_enumerate_bus` (`sys/dev/pci/pci.c`, revision 1.132) calls a `match`
/// callback per function and stops when it returns nonzero. Rust has [`Iterator`], so here the
/// caller stops by not asking for the next item, and nothing past it is read.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, VENDOR_ID_REGISTER, walk};
///
/// // A block device at 00:01.0; every other function reads all-ones, as an empty slot does.
/// struct OneDevice;
/// impl ConfigurationAccess for OneDevice {
///     fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
///         match (function == BusDeviceFunction::new(0, 1, 0).unwrap(), register) {
///             (true, VENDOR_ID_REGISTER) => 0x1042_1af4,
///             (false, VENDOR_ID_REGISTER) => 0xffff_ffff,
///             _ => 0,
///         }
///     }
///     fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// let first = walk(&mut OneDevice, 0, 1).next().unwrap();
/// assert_eq!((first.vendor_id(), first.device_id()), (0x1af4, 0x1042));
/// ```
#[must_use = "the walk reads nothing until it is iterated"]
pub fn walk<A: ConfigurationAccess + ?Sized>(
    access: &mut A,
    root_bus: u8,
    ceiling: u16,
) -> Walk<'_, A> {
    let ceiling = ceiling.min(256);
    let buses = if u16::from(root_bus) < ceiling {
        BusQueue::starting_at(root_bus)
    } else {
        BusQueue::empty()
    };
    Walk {
        access,
        ceiling,
        buses,
        buses_scanned: 0,
        bus: None,
        device: 0,
        one_device_buses: [0; 4],
        later_devices: 1..32,
        functions_left: 0..0,
        functions: 0,
        multifunction: false,
    }
}

/// **The iterator [`walk`] returns**: each function of a PCI topology, bus by bus in the order
/// the bridges name them. It holds the access for as long as it lives.
///
/// **A bus behind a PCI Express downstream port holds device 0 alone**, so the walk reads no other
/// device number there. The port is a root port, a downstream port of a switch, or a bridge from
/// PCI to PCI Express, as its PCI Express capability says. A conforming port rejects a request for
/// any other device number. Some ports forward it, and the device below answers to every number,
/// so it would be found 32 times. A port with Alternative Routing-ID Interpretation forwarding
/// enabled is scanned in full, because there the device number is part of a function number. The
/// root bus, the bus inside a switch, and a bus behind a conventional bridge are scanned in full.
/// OpenBSD's `pci_enumerate_bus` and NetBSD's `pci_enumerate_bus1` apply the rule to the same three
/// port types.
pub struct Walk<'a, A: ConfigurationAccess + ?Sized> {
    access: &'a mut A,
    /// The exclusive bus bound, already clamped to 256.
    ceiling: u16,
    buses: BusQueue,
    /// How many buses the walk has taken from the queue, at most 256.
    buses_scanned: u16,
    /// The bus being scanned, or `None` between buses.
    bus: Option<u8>,
    /// The device being scanned on `bus`, 0 to 32; 32 means the bus is finished.
    device: u8,
    /// One bit per bus number: is it the far side of a PCI Express link, which holds device 0 alone?
    one_device_buses: [u64; 4],
    /// The devices of `bus` after `device`. Advancing takes the next from this range rather than
    /// adding to `device`, so no arithmetic can leave the walk on one slot forever.
    later_devices: core::ops::Range<u8>,
    /// The functions of `device` not yet read, taken from the front like `later_devices`.
    functions_left: core::ops::Range<u8>,
    /// How many functions `device` has, 1 or 8; 0 until its function 0 has been read.
    functions: u8,
    /// Whether `device` sets the multifunction bit.
    multifunction: bool,
}

impl<A: ConfigurationAccess + ?Sized> Iterator for Walk<'_, A> {
    type Item = Function;

    fn next(&mut self) -> Option<Function> {
        loop {
            let bus = match self.bus {
                Some(bus) => bus,
                None => {
                    // At most 256 buses can ever be queued, so the queue runs dry within 256
                    // turns. The bound states that rather than trusting it: a queue that stopped
                    // advancing would scan the same bus again and again, and this makes such a
                    // fault a wrong answer instead of a hang.
                    if self.buses_scanned == 256 {
                        return None;
                    }
                    let bus = self.buses.next_bus()?;
                    self.buses_scanned += 1;
                    self.bus = Some(bus);
                    self.device = 0;
                    let one_device =
                        self.one_device_buses[bus as usize >> 6] & (1u64 << (bus & 63));
                    self.later_devices = 1..if one_device == 0 { 32 } else { 1 };
                    self.functions = 0;
                    bus
                }
            };
            if self.device == 32 {
                self.bus = None;
                continue;
            }
            if self.functions == 0 {
                let bus_device_function_zero = BusDeviceFunction {
                    bus,
                    device: self.device,
                    function: 0,
                };
                if self
                    .access
                    .read32(bus_device_function_zero, VENDOR_ID_REGISTER)
                    & 0xffff
                    == 0xffff
                {
                    // An empty slot: one config read, which is the whole point.
                    self.device = self.later_devices.next().unwrap_or(32);
                    continue;
                }
                self.multifunction = is_multifunction(bus_device_function_zero, self.access);
                self.functions = if self.multifunction { 8 } else { 1 };
                self.functions_left = 0..self.functions;
            }
            let Some(function) = self.functions_left.next() else {
                self.device = self.later_devices.next().unwrap_or(32);
                self.functions = 0;
                continue;
            };
            let bus_device_function = BusDeviceFunction {
                bus,
                device: self.device,
                function,
            };
            let id = self.access.read32(bus_device_function, VENDOR_ID_REGISTER);
            if id & 0xffff == 0xffff {
                continue;
            }
            let header_type = header_type(bus_device_function, self.access);
            let bridge = (header_type == HEADER_TYPE_BRIDGE).then(|| {
                let behind = bridge_buses(bus_device_function, self.access);
                // Bus numbers grow away from the root, so a secondary bus at or below the bridge's
                // own is a firmware error, not a subtree: secondary 0 is a bridge never
                // configured, and a lower bus belongs to another part of the tree.
                if behind.secondary > bus_device_function.bus()
                    && u16::from(behind.secondary) < self.ceiling
                {
                    let secondary = behind.secondary;
                    // A second bridge naming a queued bus is a firmware error, and must not narrow
                    // the scan the first one asked for.
                    if !self.buses.has_queued(secondary)
                        && leads_to_one_device(bus_device_function, self.access)
                    {
                        self.one_device_buses[secondary as usize >> 6] |= 1u64 << (secondary & 63);
                    }
                    self.buses.enqueue(secondary);
                }
                behind
            });
            return Some(Function {
                bus_device_function,
                vendor_id: (id & 0xffff) as u16,
                device_id: (id >> 16) as u16,
                class: self
                    .access
                    .read32(bus_device_function, CLASS_REVISION_REGISTER)
                    >> 8,
                header_type,
                multifunction: self.multifunction,
                bridge,
            });
        }
    }
}

impl<A: ConfigurationAccess + ?Sized> core::iter::FusedIterator for Walk<'_, A> {}

impl<A: ConfigurationAccess + ?Sized> fmt::Debug for Walk<'_, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Walk")
            .field("ceiling", &self.ceiling)
            .field("bus", &self.bus)
            .field("device", &self.device)
            .field("functions_left", &self.functions_left)
            .finish_non_exhaustive()
    }
}

/// Which address space a base address register decodes (PCI Local Bus Specification 3.0,
/// section 6.2.5.1): bit 0 of the register.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BarSpace {
    /// Memory space: bit 0 clear.
    Memory,
    /// I/O space, the port space of x86: bit 0 set.
    #[doc(alias = "io")]
    #[doc(alias = "I/O")]
    InputOutput,
}

/// One decoded Base Address Register: where the register block is, how big, which space it is
/// in, and how wide (PCI Local Bus Specification 3.0, section 6.2.5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bar {
    base_physical_address: u64,
    size_bytes: u64,
    space: BarSpace,
    is_64_bit: bool,
    is_prefetchable: bool,
}

impl Bar {
    /// The assigned base address (0 if firmware assigned nothing; the caller must then place it).
    /// It is the address a bus master puts on the bus; on a machine with no translation between the
    /// bus and the processor it is also the processor's physical address, which is what the name
    /// says. For an I/O BAR it is the port address.
    #[must_use]
    pub const fn base_physical_address(&self) -> u64 {
        self.base_physical_address
    }

    /// The region size in bytes, from the write-ones probe: a power of two of at least 16 for
    /// memory and at least 4 for I/O, and `base_physical_address + size_bytes` does not overflow.
    #[must_use]
    pub const fn size_bytes(&self) -> u64 {
        self.size_bytes
    }

    /// Whether the register decodes memory or I/O.
    #[must_use]
    pub const fn space(&self) -> BarSpace {
        self.space
    }

    /// A 64-bit BAR consumes two BAR slots; the caller's index bookkeeping needs to know. Always
    /// false for I/O.
    #[must_use]
    pub const fn is_64_bit(&self) -> bool {
        self.is_64_bit
    }

    /// Whether the region is prefetchable, bit 3 of a memory BAR: reads have no side effects, so
    /// a bridge may read ahead and a caller may map it write-combining. Always false for I/O.
    #[must_use]
    pub const fn is_prefetchable(&self) -> bool {
        self.is_prefetchable
    }
}

/// **Why [`read_bar`] or [`read_bars`] refused a BAR slot.** `offset` is the refused register's
/// place in configuration space, and `slot` the slot a caller asked for that the header does not
/// have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BarError {
    /// The register answered the probe, but no address bit read back as one after the all-ones
    /// write, so there is no size. A register that reads zero both before and after the write is
    /// not refused: it is an unimplemented slot, [`BarSlot::Unimplemented`].
    #[non_exhaustive]
    NoWritableBits {
        /// The register's byte offset in configuration space.
        offset: u32,
    },
    /// The writable address bits are not every bit from the lowest one up to the top of the
    /// BAR's width. A 64-bit BAR whose upper half reads back zero is this shape too.
    #[non_exhaustive]
    MaskNotContiguous {
        /// The register's byte offset in configuration space.
        offset: u32,
    },
    /// The assigned base plus the size passes the top of the 64-bit address space.
    #[non_exhaustive]
    EndOverflows {
        /// The register's byte offset in configuration space.
        offset: u32,
    },
    /// A 64-bit BAR in the header's last slot: its upper half would be the register after the
    /// BAR registers (the `CardBus` Card Information Structure (CIS) pointer on an endpoint), which is not a BAR.
    #[non_exhaustive]
    SixtyFourBitInLastSlot {
        /// The register's byte offset in configuration space.
        offset: u32,
    },
    /// The header has no such slot: six for an endpoint, two for a bridge, and none for a header
    /// layout this crate does not know.
    #[non_exhaustive]
    SlotOutOfRange {
        /// The slot the caller asked for.
        slot: usize,
    },
}

impl fmt::Display for BarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            BarError::NoWritableBits { offset } => write!(
                f,
                "base address register at {offset:#x} keeps no address bit after the size probe"
            ),
            BarError::MaskNotContiguous { offset } => write!(
                f,
                "base address register at {offset:#x} has writable address bits that are not contiguous"
            ),
            BarError::EndOverflows { offset } => write!(
                f,
                "base address register at {offset:#x} ends past the top of the address space"
            ),
            BarError::SixtyFourBitInLastSlot { offset } => write!(
                f,
                "base address register at {offset:#x} is 64-bit in the header's last slot"
            ),
            BarError::SlotOutOfRange { slot } => {
                write!(f, "the header has no base address register slot {slot}")
            }
        }
    }
}

impl core::error::Error for BarError {}

/// A probe's mask was not one [`size_from_mask`] can size; [`probe_bar`] adds the register's
/// offset to make it a [`BarError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MaskCause {
    NoWritableBits,
    NotContiguous,
}

/// The address bits of a 32-bit memory BAR: everything above the four type and prefetch bits.
const BAR_DECODE_BITS_32: u64 = 0xffff_fff0;
/// The address bits of a 64-bit memory BAR, both halves.
const BAR_DECODE_BITS_64: u64 = 0xffff_ffff_ffff_fff0;
/// The address bits of an I/O BAR: everything above the space bit and the reserved bit.
const BAR_DECODE_BITS_INPUT_OUTPUT: u64 = 0xffff_fffc;
/// The address bits of an I/O BAR that decodes 16 bits, as the specification lets one do: the
/// upper half reads back zero after the probe.
const BAR_DECODE_BITS_INPUT_OUTPUT_16: u64 = 0xfffc;

/// **A BAR's size from the address bits that stayed set after the all-ones probe.** The
/// size is the lowest set bit, as OpenBSD's `PCI_MAPREG_MEM_SIZE` (`mr & -mr`) and Linux's
/// `pci_size` compute it. `decode_bits` is the BAR's width, one of the `BAR_DECODE_BITS_`
/// constants, and `mask` must already be masked by it. The lowest set bit is taken as
/// `1 << trailing_zeros`, since `isolate_lowest_one` is not yet stable on the toolchain the Kani
/// proofs build with.
///
/// The probe can only describe a size if every address bit from that lowest one to the top of
/// the width is writable, so any other mask is refused rather than sized: `!mask + 1` gives a
/// size that is not a power of two for a mask with a hole, and one near `u64::MAX` for a 64-bit
/// BAR whose upper half reads zero.
fn size_from_mask(mask: u64, decode_bits: u64) -> Result<u64, MaskCause> {
    if mask == 0 {
        return Err(MaskCause::NoWritableBits);
    }
    let size = 1 << mask.trailing_zeros();
    if mask != decode_bits & !(size - 1) {
        return Err(MaskCause::NotContiguous);
    }
    Ok(size)
}

/// **What one BAR slot holds**, as [`read_bar`] and [`read_bars`] answer it when the slot is not
/// refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BarSlot {
    /// A register that decodes a region, sized.
    Bar(Bar),
    /// The upper half of the 64-bit BAR in the slot before, which [`Bar`] already covers.
    UpperHalf,
    /// A register wired to zero: it reads zero before the size probe and after it, type bits
    /// included, so the function has no region here.
    Unimplemented,
}

/// How many BAR slots a header layout has: six for an endpoint (type 0), two for a bridge (type
/// 1), and none for any other layout, whose BAR slots this crate does not know.
const fn bar_slots(header_type: u8) -> u8 {
    match header_type {
        0 => 6,
        HEADER_TYPE_BRIDGE => 2,
        _ => 0,
    }
}

/// The register of BAR slot `slot`, 0 to 5: [`BAR0_REGISTER`] and the dwords after it.
const fn bar_register(slot: u8) -> Register<u32> {
    Register::new(BAR0_REGISTER.offset() + slot as u32 * 4)
}

/// Whether a BAR register's value states a 64-bit memory BAR: bit 0 clear, type bits `0b10`.
const fn states_64_bit_memory(register: u32) -> bool {
    register & 1 == 0 && register & 0b110 == 0b100
}

/// **Read and size the BAR in `slot`** of a function: slot 0 is [`BAR0_REGISTER`], and the slots
/// a header has are six for an endpoint (type 0) and two for a bridge (type 1). A slot that is the
/// upper half of a 64-bit BAR is found by reading the registers before it, without a probe, and
/// answers [`BarSlot::UpperHalf`]. Sizing is the dance PCI Local Bus Specification 3.0, section
/// 6.2.5.1 prescribes: write all-ones, read back the mask of writable bits, restore the original.
/// Memory and input and output decoding are cleared in the command register for the probe of each
/// register and restored after it, as OpenBSD and Linux do, so a function that firmware left
/// enabled never decodes the all-ones value. The probe does not spare a host bridge or a device in
/// use: a caller sizes only functions nothing is using.
///
/// An unimplemented BAR reads zero before the probe and zero after the all-ones write, type bits
/// included: the hardware wires it to zero, and it answers [`BarSlot::Unimplemented`]. Any other
/// register that keeps no address bit set after the write is refused. One that ignores the write
/// and keeps a nonzero address is sized from what it reads back, so it is usually refused as
/// [`BarError::MaskNotContiguous`]. An I/O BAR whose upper half reads back zero decodes 16 bits
/// of port address, as the specification lets it, and is sized over those.
///
/// Prior art: OpenBSD's `pci_mapreg_info` (`sys/dev/pci/pci_map.c`, revision 1.33) sizes one
/// register; [`read_bars`] is the loop of `pci_probe_device` (`sys/dev/pci/pci.c`).
///
/// # Errors
///
/// [`BarError::SlotOutOfRange`] when the header lacks the slot, and any other [`BarError`] when
/// the register cannot be sized.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BarError, BarSlot, BusDeviceFunction, ConfigurationAccess, Register, read_bar};
///
/// struct Empty;
/// impl ConfigurationAccess for Empty {
///     fn read32(&mut self, _: BusDeviceFunction, _: Register<u32>) -> u32 { 0 }
///     fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// let function = BusDeviceFunction::new(0, 1, 0).unwrap();
/// assert_eq!(read_bar(function, &mut Empty, 0), Ok(BarSlot::Unimplemented));
/// assert!(matches!(read_bar(function, &mut Empty, 6), Err(BarError::SlotOutOfRange { .. })));
/// ```
pub fn read_bar<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
    slot: usize,
) -> Result<BarSlot, BarError> {
    let slots = bar_slots(header_type(bus_device_function, access));
    if slot >= usize::from(slots) {
        return Err(BarError::SlotOutOfRange { slot });
    }
    // The slot is an upper half when the slot before is the lower half of a 64-bit BAR, and the
    // slot before is a lower half only when it is not itself an upper half, so the registers are
    // read from slot 0. At most five reads, and no writes.
    let mut upper_half = false;
    for before in 0..slot {
        upper_half = !upper_half
            && states_64_bit_memory(access.read32(bus_device_function, bar_register(before as u8)));
    }
    if upper_half {
        return Ok(BarSlot::UpperHalf);
    }
    probe_bar(bus_device_function, access, slot as u8, slots).0
}

/// **Every BAR slot of a function, in slot order**: an iterator that holds `access` and yields one
/// item per slot of the header, six for an endpoint (type 0), two for a bridge (type 1) and none
/// for any other layout. Item `i` is what [`read_bar`] answers for slot `i`, so
/// [`Iterator::enumerate`] gives each item its slot. A refused slot is an `Err` in its place, and
/// the slots after it are still read. It reads the header type on its first step and probes one
/// slot per step, both registers of a 64-bit BAR, so a caller that stops early probes no further.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BAR0_REGISTER, BarSlot, BusDeviceFunction, ConfigurationAccess, Register, read_bars};
///
/// // BAR 0 is 4 KiB of memory at 0x4000_0000; the other slots are wired to zero.
/// struct OneRegion { probing: bool }
/// impl ConfigurationAccess for OneRegion {
///     fn read32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         match (register, self.probing) {
///             (BAR0_REGISTER, false) => 0x4000_0000,
///             (BAR0_REGISTER, true) => 0xffff_f000,
///             _ => 0,
///         }
///     }
///     fn write32(&mut self, _: BusDeviceFunction, register: Register<u32>, value: u32) {
///         if register == BAR0_REGISTER {
///             self.probing = value == u32::MAX;
///         }
///     }
/// }
///
/// let function = BusDeviceFunction::new(0, 1, 0).unwrap();
/// let slots: Vec<_> = read_bars(function, &mut OneRegion { probing: false }).collect();
/// let Ok(BarSlot::Bar(bar)) = slots[0] else { panic!("BAR 0 was not sized") };
/// assert_eq!((bar.base_physical_address(), bar.size_bytes()), (0x4000_0000, 0x1000));
/// assert!(slots[1..].iter().all(|slot| *slot == Ok(BarSlot::Unimplemented)));
/// ```
///
/// # Errors
///
/// An item is an `Err` for any [`BarError`] that [`read_bar`] answers for its slot, except
/// [`BarError::SlotOutOfRange`]: the iterator stops at the header's last slot.
#[must_use = "the iterator reads nothing until it is iterated"]
pub fn read_bars<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
) -> Bars<'_, A> {
    Bars {
        access,
        bus_device_function,
        slots: None,
        slot: 0,
        upper_half: false,
    }
}

/// **The iterator [`read_bars`] returns**: one `Result<BarSlot, BarError>` per BAR slot of the
/// header. It holds the access for as long as it lives.
pub struct Bars<'a, A: ConfigurationAccess + ?Sized> {
    access: &'a mut A,
    bus_device_function: BusDeviceFunction,
    /// How many slots the header has; `None` until the first step reads the header type.
    slots: Option<u8>,
    /// The next slot to answer.
    slot: u8,
    /// Whether `slot` is the upper half of the 64-bit BAR before it.
    upper_half: bool,
}

impl<A: ConfigurationAccess + ?Sized> Iterator for Bars<'_, A> {
    type Item = Result<BarSlot, BarError>;

    fn next(&mut self) -> Option<Self::Item> {
        let slots = *self
            .slots
            .get_or_insert_with(|| bar_slots(header_type(self.bus_device_function, self.access)));
        if self.slot >= slots {
            return None;
        }
        let slot = self.slot;
        self.slot += 1;
        if core::mem::take(&mut self.upper_half) {
            return Some(Ok(BarSlot::UpperHalf));
        }
        let (answer, is_64_bit) = probe_bar(self.bus_device_function, self.access, slot, slots);
        self.upper_half = is_64_bit;
        Some(answer)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self.slots {
            Some(slots) => {
                let left = usize::from(slots.saturating_sub(self.slot));
                (left, Some(left))
            }
            None => (0, Some(6)),
        }
    }
}

impl<A: ConfigurationAccess + ?Sized> core::iter::FusedIterator for Bars<'_, A> {}

impl<A: ConfigurationAccess + ?Sized> fmt::Debug for Bars<'_, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bars")
            .field("bus_device_function", &self.bus_device_function)
            .field("slots", &self.slots)
            .field("slot", &self.slot)
            .finish_non_exhaustive()
    }
}

/// **Probe and size the register in `slot`**, which the caller knows is not an upper half and is
/// below `slots`. Also answers whether the register states a 64-bit BAR, refused or not, since the
/// slot after one is its upper half either way.
fn probe_bar<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
    slot: u8,
    slots: u8,
) -> (Result<BarSlot, BarError>, bool) {
    let register = bar_register(slot);
    let offset = register.offset();
    let original = access.read32(bus_device_function, register);
    let space = if original & 1 != 0 {
        BarSpace::InputOutput
    } else {
        BarSpace::Memory
    };
    let is_64_bit = states_64_bit_memory(original);
    let is_prefetchable = space == BarSpace::Memory && original & 0b1000 != 0;
    if is_64_bit && slot + 1 == slots {
        // Refused before the probe, so the register after the last slot is never written.
        return (Err(BarError::SixtyFourBitInLastSlot { offset }), is_64_bit);
    }

    // Decoding is off while the register holds all ones: a register that reads all ones for a
    // moment would otherwise decode at the top of the address space while the function still
    // answers (OpenBSD `obsd_pci_mem_find` and Linux `__pci_read_base` do the same). The command
    // word is restored after the last write, and only when it changed.
    let command_before = command(bus_device_function, access);
    let command_decode_bits = COMMAND_MEMORY_SPACE_ENABLE | COMMAND_INPUT_OUTPUT_SPACE_ENABLE;
    let decoding = command_before & command_decode_bits != 0;
    if decoding {
        write_command(
            bus_device_function,
            access,
            command_before & !command_decode_bits,
        );
    }
    access.write32(bus_device_function, register, u32::MAX);
    let mask_lo = access.read32(bus_device_function, register);
    access.write32(bus_device_function, register, original);

    let (base, mask, decode_bits) = if is_64_bit {
        let high = bar_register(slot + 1);
        let original_high = access.read32(bus_device_function, high);
        access.write32(bus_device_function, high, u32::MAX);
        let mask_hi = access.read32(bus_device_function, high);
        access.write32(bus_device_function, high, original_high);
        (
            ((original_high as u64) << 32) | (original as u64 & BAR_DECODE_BITS_32),
            (((mask_hi as u64) << 32) | mask_lo as u64) & BAR_DECODE_BITS_64,
            BAR_DECODE_BITS_64,
        )
    } else if space == BarSpace::InputOutput {
        let decode_bits = if mask_lo & 0xffff_0000 == 0 {
            BAR_DECODE_BITS_INPUT_OUTPUT_16
        } else {
            BAR_DECODE_BITS_INPUT_OUTPUT
        };
        (
            original as u64 & decode_bits,
            mask_lo as u64 & decode_bits,
            decode_bits,
        )
    } else {
        (
            original as u64 & BAR_DECODE_BITS_32,
            mask_lo as u64 & BAR_DECODE_BITS_32,
            BAR_DECODE_BITS_32,
        )
    };

    if decoding {
        write_command(bus_device_function, access, command_before);
    }

    // An unimplemented BAR is hardwired to zero and reads back zero, type bits included.
    // That is an empty slot, not a malformed one.
    if original == 0 && mask_lo == 0 {
        return (Ok(BarSlot::Unimplemented), is_64_bit);
    }
    let sized = match size_from_mask(mask, decode_bits) {
        Ok(size) => base
            .checked_add(size)
            .map(|_| size)
            .ok_or(BarError::EndOverflows { offset }),
        Err(MaskCause::NoWritableBits) => Err(BarError::NoWritableBits { offset }),
        Err(MaskCause::NotContiguous) => Err(BarError::MaskNotContiguous { offset }),
    };
    let answer = sized.map(|size_bytes| {
        BarSlot::Bar(Bar {
            base_physical_address: base,
            size_bytes,
            space,
            is_64_bit,
            is_prefetchable,
        })
    });
    (answer, is_64_bit)
}

/// The most entries of a capability list any walk in this crate follows. A list is a linked list
/// the function supplies, so a cycle or a very long chain must end the walk rather than hang the
/// caller that is enumerating hardware nobody has vetted. A conforming list fits: capabilities are
/// at least four bytes and live in the 192 bytes above the standard header, so it has at most 48
/// entries.
const CAPABILITY_HOPS: usize = 64;

/// **The one walk of a function's capability list** (PCI Local Bus Specification 3.0, section 6.7),
/// which [`msi_capability`] and [`msix_capability`] share, and [`walk`] reads for the one
/// capability it needs, so a single bound covers them. [`capability_entries`] is the same walk as
/// an iterator, and its proof covers the bound.
///
/// Status bit 4 says a list exists, the pointer at [`CAPABILITIES_POINTER_REGISTER`] gives the first
/// entry, and each entry starts `{capability_id: u8, next: u8, ...}` with the pointer's low two bits
/// reserved. `visit` gets the entry's offset (nonzero, a multiple of four), its first dword and
/// the access for the rest of the entry; it returns `Some` to stop with that answer. At most
/// [`CAPABILITY_HOPS`] entries are visited, so a cycle ends the walk.
fn capabilities<A: ConfigurationAccess + ?Sized, T>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
    mut visit: impl FnMut(u32, u32, &mut A) -> Option<T>,
) -> Option<T> {
    if read(bus_device_function, access, STATUS_REGISTER) & STATUS_CAPABILITIES_LIST == 0 {
        return None;
    }
    let mut at = u32::from(read(bus_device_function, access, CAPABILITIES_POINTER_REGISTER) & 0xfc);
    for _ in 0..CAPABILITY_HOPS {
        if at == 0 {
            return None;
        }
        let head = access.read32(bus_device_function, Register::new(at));
        if let Some(answer) = visit(at, head, access) {
            return Some(answer);
        }
        at = (head >> 8) & 0xfc;
    }
    None
}

/// **One entry of a function's capability list** (PCI Local Bus Specification 3.0, section 6.7): where
/// it sits, which capability it is and its first dword. [`capability_entries`] yields one for every
/// entry, whatever its identifier, so a caller can find the capabilities this crate does not decode
/// (PCI Express, power management, another vendor's). The decoded capabilities are
/// [`msi_capability`] and [`msix_capability`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct CapabilityEntry {
    offset: u32,
    id: u8,
    first_dword: u32,
}

impl CapabilityEntry {
    /// The entry's byte offset in configuration space: nonzero and a multiple of four.
    #[must_use]
    pub const fn offset(self) -> u32 {
        self.offset
    }

    /// The capability identifier, the entry's first byte.
    #[must_use]
    pub const fn id(self) -> u8 {
        self.id
    }

    /// The entry's first dword: the identifier, the next pointer and the two bytes the capability
    /// defines for itself. The caller reads the rest of the entry through the access.
    #[must_use]
    pub const fn first_dword(self) -> u32 {
        self.first_dword
    }

    /// **The register `relative` bytes into this capability**, of width `T`: a capability's own
    /// layout gives offsets from its start, and this turns one into a [`Register`] to pass to
    /// [`read`] or [`write`](fn@write).
    ///
    /// # Errors
    ///
    /// [`RegisterError::Misaligned`] when the capability's offset plus `relative` is not a
    /// multiple of the width, and [`RegisterError::OutOfRange`] when it is past 4 KiB.
    ///
    /// # Examples
    ///
    /// ```
    /// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, capability_entries, read};
    ///
    /// // One power management capability (identifier 0x01) at 0x40, whose Power Management
    /// // Control and Status word, four bytes in, reads 0x0003: power state D3hot.
    /// struct Function;
    /// impl ConfigurationAccess for Function {
    ///     fn read32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
    ///         match register.offset() {
    ///             0x04 => 1 << (16 + 4), // status: a capability list exists
    ///             0x34 => 0x40,
    ///             0x40 => 0x0000_0001,
    ///             0x44 => 0x0000_0003,
    ///             _ => 0,
    ///         }
    ///     }
    ///     fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
    /// }
    ///
    /// let function = BusDeviceFunction::new(0, 2, 0).unwrap();
    /// let power = capability_entries(function, &mut Function).find(|entry| entry.id() == 0x01).unwrap();
    /// let control_and_status = power.register::<u16>(4).unwrap();
    /// assert_eq!(read(function, &mut Function, control_and_status) & 0b11, 3);
    ///
    /// // A word one byte in is not aligned, and is refused.
    /// assert!(power.register::<u16>(1).is_err());
    /// ```
    pub const fn register<T: RegisterWidth>(
        self,
        relative: u32,
    ) -> Result<Register<T>, RegisterError> {
        match self.offset.checked_add(relative) {
            Some(offset) => Register::try_new(offset),
            None => Err(RegisterError::OutOfRange { offset: u32::MAX }),
        }
    }
}

/// **Every entry of a function's capability list**, in list order: an iterator that holds `access`
/// and reads one entry per step. It ends at the end of the list, at a function that reports no
/// list, and after 64 entries, so a list that points at itself ends too.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, capability_entries};
///
/// // A function with two capabilities: identifier 0x01 at 0x40, identifier 0x10 at 0x50.
/// struct Function;
/// impl ConfigurationAccess for Function {
///     fn read32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         match register.offset() {
///             0x04 => 1 << (16 + 4), // status: a capability list exists
///             0x34 => 0x40,
///             0x40 => 0x0050_01, // identifier 0x01, next entry at 0x50
///             0x50 => 0x0000_10, // identifier 0x10, end of the list
///             _ => 0,
///         }
///     }
///     fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// let function = BusDeviceFunction::new(0, 2, 0).unwrap();
/// let mut access = Function;
/// let mut entries = capability_entries(function, &mut access);
/// assert_eq!(entries.next().map(|entry| entry.id()), Some(0x01));
/// assert_eq!(entries.next().map(|entry| entry.id()), Some(0x10));
/// assert!(entries.next().is_none());
/// ```
#[must_use = "the iterator reads nothing until it is iterated"]
pub fn capability_entries<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
) -> CapabilityEntries<'_, A> {
    CapabilityEntries {
        access,
        bus_device_function,
        at: None,
        hops: 0,
    }
}

/// **The iterator [`capability_entries`] returns**. It holds the access for as long as it lives.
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
            .read32(self.bus_device_function, Register::new(at));
        self.at = Some((head >> 8) & 0xfc);
        Some(CapabilityEntry {
            offset: at,
            id: head as u8,
            first_dword: head,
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

/// The PCI Express capability id (PCI Express Base Specification, section 7.5.3.1).
const CAPABILITY_ID_PCI_EXPRESS: u8 = 0x10;

/// The Device Control 2 register's offset in the PCI Express capability (PCI Express Base
/// Specification, section 7.5.3.16). A version 1 capability has no such register.
const PCI_EXPRESS_DEVICE_CONTROL_2: u32 = 0x28;

/// Device Control 2 bit 5, Alternative Routing-ID Interpretation Forwarding Enable.
const ARI_FORWARDING_ENABLE: u32 = 1 << 5;

/// Whether the bus behind `bridge` can hold device 0 alone: its PCI Express capability says it is a
/// root port (4), a switch's downstream port (6) or a PCI-to-PCI-Express bridge (8), and
/// Alternative Routing-ID Interpretation forwarding is off. A bridge with no such capability is a
/// conventional one, with 32 devices behind it.
fn leads_to_one_device<A: ConfigurationAccess + ?Sized>(
    bridge: BusDeviceFunction,
    access: &mut A,
) -> bool {
    capabilities(bridge, access, |at, head, access| {
        ((head & 0xff) as u8 == CAPABILITY_ID_PCI_EXPRESS).then(|| {
            let is_downstream_port = matches!((head >> 20) & 0xf, 4 | 6 | 8);
            let version = (head >> 16) & 0xf;
            let is_ari_forwarding = version >= 2
                && access.read32(bridge, Register::new(at + PCI_EXPRESS_DEVICE_CONTROL_2))
                    & ARI_FORWARDING_ENABLE
                    != 0;
            is_downstream_port && !is_ari_forwarding
        })
    })
    .unwrap_or(false)
}

/// A function has six base address registers, so an index read from a capability names one of
/// 0 to 5.
const BAR_SLOTS: u8 = 6;

/// A function's **MSI-X capability**, decoded (PCI Local Bus Specification 3.0, section 6.8.2).
/// Where its vector table lives, as a (BAR index, byte offset into that BAR) pair, how many
/// entries it has, and where the capability itself sits in config space so a caller can write its
/// Message Control word.
///
/// **Why this and not MSI.** MSI (capability 0x05) puts its address and data in config space and
/// gives a function one contiguous block of vectors; MSI-X puts them in a table in a BAR, one
/// independently maskable entry per vector. Neither consults a board-specific interrupt routing
/// table, because the *function* is told where to deliver, so a host without such a table can use
/// either. What sets MSI-X apart is the table: each vector has its own address, data and mask bit,
/// in memory a caller maps rather than in configuration space.
#[doc(alias = "message signaled interrupt extended")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MsixCapability {
    capability_offset: u32,
    table_entries: u16,
    table_bar: u8,
    table_offset: u32,
    pending_bit_array_bar: u8,
    pending_bit_array_offset: u32,
}

impl MsixCapability {
    /// Where the capability structure starts in config space: nonzero, a multiple of four.
    #[must_use]
    pub const fn capability_offset(&self) -> u32 {
        self.capability_offset
    }

    /// How many table entries the function has. At least 1, at most 2048, by the field's own
    /// encoding (it holds the count minus one in eleven bits).
    #[must_use]
    pub const fn table_entries(&self) -> u16 {
        self.table_entries
    }

    /// Which BAR the vector table lives in: the base address register index, 0 to 5.
    #[must_use]
    pub const fn table_bar(&self) -> u8 {
        self.table_bar
    }

    /// The table's byte offset into that BAR. Eight-byte aligned by the field's encoding.
    #[must_use]
    pub const fn table_offset(&self) -> u32 {
        self.table_offset
    }

    /// Which BAR the pending bit array lives in, 0 to 5. Often the table's, sometimes not.
    #[must_use]
    pub const fn pending_bit_array_bar(&self) -> u8 {
        self.pending_bit_array_bar
    }

    /// The pending bit array's byte offset into that BAR. A driver that maps the page this sits on
    /// cannot aim an interrupt, but a caller may still deny the page, because the rule "never the
    /// pages the interrupt message lives on" is easier to check whole.
    #[must_use]
    pub const fn pending_bit_array_offset(&self) -> u32 {
        self.pending_bit_array_offset
    }

    /// **The capability's Message Control register** (PCI Local Bus Specification 3.0, section
    /// 6.8.2.3): the word two bytes past the capability's start, the upper half of its first dword.
    #[must_use]
    pub const fn message_control_register(&self) -> Register<u16> {
        message_control_register(self.capability_offset)
    }

    /// **The capability's Message Control word**: [`MSIX_ENABLE`], [`MSIX_FUNCTION_MASK`] and the table size.
    #[must_use]
    pub fn message_control<A: ConfigurationAccess + ?Sized>(
        &self,
        function: BusDeviceFunction,
        access: &mut A,
    ) -> u16 {
        read(function, access, self.message_control_register())
    }

    /// **Write the capability's Message Control word.** A host that derives the word write from
    /// dword access writes the capability's identifier and next pointer back as it read them;
    /// both are read-only, so the write-back changes nothing.
    pub fn write_message_control<A: ConfigurationAccess + ?Sized>(
        &self,
        function: BusDeviceFunction,
        access: &mut A,
        control: u16,
    ) {
        write(function, access, self.message_control_register(), control);
    }
}

/// The Message Control word of the MSI or MSI-X capability at `capability_offset`: the upper half
/// of its first dword, two bytes past the capability's start.
const fn message_control_register(capability_offset: u32) -> Register<u16> {
    Register::new(capability_offset + 2)
}

/// **Why [`msix_capability`] refused the capability it found.** `offset` is where the capability
/// starts in configuration space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MsixCapabilityError {
    /// The table's BAR index is above 5, so it names no base address register.
    #[non_exhaustive]
    TableBarOutOfRange {
        /// Where the capability starts in configuration space.
        offset: u32,
        /// The index the capability states.
        bar: u8,
    },
    /// The pending bit array's BAR index is above 5, so it names no base address register.
    #[non_exhaustive]
    PendingBitArrayBarOutOfRange {
        /// Where the capability starts in configuration space.
        offset: u32,
        /// The index the capability states.
        bar: u8,
    },
}

impl fmt::Display for MsixCapabilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            MsixCapabilityError::TableBarOutOfRange { offset, bar } => write!(
                f,
                "MSI-X capability at {offset:#x} puts its table in base address register {bar}, which does not exist"
            ),
            MsixCapabilityError::PendingBitArrayBarOutOfRange { offset, bar } => write!(
                f,
                "MSI-X capability at {offset:#x} puts its pending bit array in base address register {bar}, which does not exist"
            ),
        }
    }
}

impl core::error::Error for MsixCapabilityError {}

/// The MSI-X capability id in a config-space capability list (PCI Local Bus Specification 3.0,
/// section 6.8.2).
pub const CAPABILITY_ID_MSIX: u8 = 0x11;

/// The MSI capability id in a config-space capability list (PCI Local Bus Specification 3.0,
/// section 6.8.1).
pub const CAPABILITY_ID_MSI: u8 = 0x05;

/// MSI Message Control bit 0: **MSI Enable** (PCI Local Bus Specification 3.0, section 6.8.1.3).
pub const MSI_ENABLE: u16 = 1 << 0;

/// MSI Message Control bit 7: the function takes a 64-bit message address, which moves the data
/// register from offset 8 to offset 12 (PCI Local Bus Specification 3.0, section 6.8.1.3).
pub const MSI_64_BIT: u16 = 1 << 7;

/// A function's **MSI capability** (PCI Local Bus Specification 3.0, section 6.8.1), decoded:
/// where it is, and where its message data register sits, which depends on whether the address is
/// 64-bit.
///
/// **Why this exists beside [`MsixCapability`]:** some functions have MSI and no MSI-X; one that
/// made it matter is the xHCI controller of an Intel chipset. MSI keeps its address and data in
/// config space rather than in a BAR, so a driver that maps every page of its BAR still cannot
/// reach them.
#[doc(alias = "message signaled interrupt")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MsiCapability {
    capability_offset: u32,
    is_64_bit: bool,
}

impl MsiCapability {
    /// Where the capability starts in config space: nonzero, a multiple of four.
    #[must_use]
    pub const fn capability_offset(&self) -> u32 {
        self.capability_offset
    }

    /// Whether the message address is 64 bits.
    #[must_use]
    pub const fn is_64_bit(&self) -> bool {
        self.is_64_bit
    }

    /// (`message_address_low`, PCI Local Bus Specification 3.0, section 6.8.1.4) The Message
    /// Address register's low dword, four bytes past the capability's start.
    #[doc(alias = "Message Address")]
    #[must_use]
    pub const fn message_address_low(&self) -> Register<u32> {
        Register::new(self.capability_offset + 4)
    }

    /// The Message Data register, a word: 8 past the capability for a 32-bit address, 12 for a
    /// 64-bit one (section 6.8.1.5). The register, not the data it holds. FreeBSD and Linux write
    /// it as a word; the word above it is the Extended Message Data of later revisions, which this
    /// crate does not decode.
    #[doc(alias = "Message Data")]
    #[must_use]
    pub const fn message_data_register(&self) -> Register<u16> {
        Register::new(self.capability_offset + if self.is_64_bit { 12 } else { 8 })
    }

    /// **The capability's Message Control register** (PCI Local Bus Specification 3.0, section
    /// 6.8.1.3): the word two bytes past the capability's start, the upper half of its first dword.
    #[must_use]
    pub const fn message_control_register(&self) -> Register<u16> {
        message_control_register(self.capability_offset)
    }

    /// **The capability's Message Control word**: [`MSI_ENABLE`], [`MSI_64_BIT`] and the vector counts.
    #[must_use]
    pub fn message_control<A: ConfigurationAccess + ?Sized>(
        &self,
        function: BusDeviceFunction,
        access: &mut A,
    ) -> u16 {
        read(function, access, self.message_control_register())
    }

    /// **Write the capability's Message Control word.** A host that derives the word write from
    /// dword access writes the capability's identifier and next pointer back as it read them;
    /// both are read-only, so the write-back changes nothing.
    pub fn write_message_control<A: ConfigurationAccess + ?Sized>(
        &self,
        function: BusDeviceFunction,
        access: &mut A,
        control: u16,
    ) {
        write(function, access, self.message_control_register(), control);
    }
}

/// Find the **MSI capability** of `bus_device_function`, or `None`. The same bounded walk as [`msix_capability`]
/// and [`capability_entries`]: at most 64 entries, so a cycle in the list ends the walk, and an
/// offset that is a multiple of four, since the list's pointers drop their low two bits.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, msi_capability};
///
/// struct Words(&'static [(u32, u32)]);
/// impl ConfigurationAccess for Words {
///     fn read32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         self.0.iter().find(|(at, _)| *at == register.offset()).map_or(0, |(_, word)| *word)
///     }
///     fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// // Status: a capability list exists. The list holds one entry at 0x40: identifier 0x05 (MSI)
/// // whose message control has the 64-bit address bit (bit 7) set.
/// let mut function = Words(&[(0x04, 1 << 20), (0x34, 0x40), (0x40, 0x0080_0005)]);
/// let msi = msi_capability(BusDeviceFunction::new(0, 2, 0).unwrap(), &mut function).unwrap();
/// assert_eq!(msi.capability_offset(), 0x40);
/// assert!(msi.is_64_bit());
/// ```
#[must_use]
pub fn msi_capability<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
) -> Option<MsiCapability> {
    capabilities(bus_device_function, access, |at, head, _| {
        ((head & 0xff) as u8 == CAPABILITY_ID_MSI).then(|| {
            let control = (head >> 16) as u16;
            MsiCapability {
                capability_offset: at,
                is_64_bit: control & MSI_64_BIT != 0,
            }
        })
    })
}

/// Message Control bit 15: **MSI-X Enable** (PCI Local Bus Specification 3.0, section 6.8.2.3).
/// Until it is set the function delivers its legacy interrupt pins.
pub const MSIX_ENABLE: u16 = 1 << 15;

/// Message Control bit 14: **Function Mask** (section 6.8.2.3). Set, every vector is masked
/// whatever its own per-entry control bit says. It is set at reset on some parts, so a driver
/// clears it explicitly.
pub const MSIX_FUNCTION_MASK: u16 = 1 << 14;

/// How many bytes one MSI-X table entry occupies: message address (64 bits), message data (32),
/// vector control (32) (PCI Local Bus Specification 3.0, section 6.8.2.7). Fixed by the
/// specification, not by the function.
pub const MSIX_ENTRY_BYTES: u64 = 16;

/// Vector control bit 0: this entry is masked (PCI Local Bus Specification 3.0, section 6.8.2.9).
/// An entry powers on masked, so unmasking is a deliberate act.
pub const MSIX_ENTRY_MASKED: u32 = 1;

/// Find the **MSI-X capability** of `bus_device_function`: `Ok(None)` if the function has none.
///
/// Same walk as [`capability_entries`], and bounded the same way (64 hops), for the same reason: the
/// list is a function-supplied linked list, so a broken or hostile function must terminate the walk
/// rather than hang the caller that is enumerating it.
///
/// # Errors
///
/// [`MsixCapabilityError`] when the first MSI-X capability on the list puts its table or its
/// pending bit array in a base address register above 5. The walk stops at that capability.
///
/// # Examples
///
/// ```
/// use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, msix_capability};
///
/// struct Words(&'static [(u32, u32)]);
/// impl ConfigurationAccess for Words {
///     fn read32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
///         self.0.iter().find(|(at, _)| *at == register.offset()).map_or(0, |(_, word)| *word)
///     }
///     fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
/// }
///
/// // One entry at 0x40: identifier 0x11 (MSI-X), a table of 4 entries (the field holds the count
/// // minus one) in BAR 1 at offset 0x2000, and the pending bit array in BAR 1 at offset 0x3000.
/// let mut function = Words(&[
///     (0x04, 1 << 20),
///     (0x34, 0x40),
///     (0x40, 0x0003_0011),
///     (0x44, 0x2001),
///     (0x48, 0x3001),
/// ]);
/// let msix = msix_capability(BusDeviceFunction::new(0, 2, 0).unwrap(), &mut function)
///     .unwrap()
///     .unwrap();
/// assert_eq!((msix.table_entries(), msix.table_bar(), msix.table_offset()), (4, 1, 0x2000));
/// ```
pub fn msix_capability<A: ConfigurationAccess + ?Sized>(
    bus_device_function: BusDeviceFunction,
    access: &mut A,
) -> Result<Option<MsixCapability>, MsixCapabilityError> {
    capabilities(bus_device_function, access, |at, head, access| {
        ((head & 0xff) as u8 == CAPABILITY_ID_MSIX).then(|| {
            let control = (head >> 16) as u16;
            let table = access.read32(bus_device_function, Register::new(at + 4));
            let pending = access.read32(bus_device_function, Register::new(at + 8));
            let (table_bar, pending_bit_array_bar) = ((table & 0x7) as u8, (pending & 0x7) as u8);
            if table_bar >= BAR_SLOTS {
                return Err(MsixCapabilityError::TableBarOutOfRange {
                    offset: at,
                    bar: table_bar,
                });
            }
            if pending_bit_array_bar >= BAR_SLOTS {
                return Err(MsixCapabilityError::PendingBitArrayBarOutOfRange {
                    offset: at,
                    bar: pending_bit_array_bar,
                });
            }
            Ok(MsixCapability {
                capability_offset: at,
                // Bits 10:0 hold the count MINUS ONE, so a one-entry table reads as zero and the
                // maximum 2048-entry table reads as 0x7ff. Reading it as the count itself gives a
                // table one short of the truth on every function, and zero entries on a function that
                // has one, which is the shape of failure that looks like "no MSI-X here".
                table_entries: (control & 0x7ff) + 1,
                table_bar,
                table_offset: table & !0x7,
                pending_bit_array_bar,
                pending_bit_array_offset: pending & !0x7,
            })
        })
    })
    .transpose()
}

#[cfg(kani)]
mod verification;

#[cfg(test)]
mod tests;
