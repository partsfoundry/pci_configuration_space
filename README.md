# pci_configuration_space

[![crates.io](https://img.shields.io/crates/v/pci_configuration_space.svg)](https://crates.io/crates/pci_configuration_space)
[![docs.rs](https://img.shields.io/docsrs/pci_configuration_space)](https://docs.rs/pci_configuration_space)
[![check](https://github.com/partsfoundry/pci_configuration_space/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/partsfoundry/pci_configuration_space/actions/workflows/ci.yml?query=branch%3Amain)
[![proofs](https://github.com/partsfoundry/pci_configuration_space/actions/workflows/proofs.yml/badge.svg?branch=main)](https://github.com/partsfoundry/pci_configuration_space/actions/workflows/proofs.yml?query=branch%3Amain)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/partsfoundry/pci_configuration_space#license)
[![minimum Rust version](https://img.shields.io/badge/rust-1.88%2B-blue.svg)](https://github.com/partsfoundry/pci_configuration_space/blob/main/Cargo.toml)

Decoding for Peripheral Component Interconnect (PCI) and PCI Express configuration space. The crate addresses a function in the enhanced configuration
access mechanism (ECAM) window. It does no memory-mapped input or output. It walks a machine's buses for functions (following PCI-to-PCI
bridges), sizes a function's base address registers (BAR), and decodes its capability lists. Those
lists hold Message Signaled Interrupts (MSI), MSI-X and, through `capability_entries`, any other capability. The
crate reads and writes through the `ConfigurationAccess` trait, whose two required methods read
and write one dword of a function, so a kernel implements it over volatile accessors into the
mapped window and a test over an array. Every register is a `Register<T>`, whose type carries its
width (`u8`, `u16` or `u32`). A dword read of a byte register does not compile, and the offset
always sits aligned inside the function's 4 KiB. `no_std`, no dependencies,
`forbid(unsafe_code)`.

Treat a device as untrusted input. Every function here is total: a device that answers every read with
arbitrary bytes leaves the caller with a bounded, well-formed answer, `None` or an error that names
the cause. A capability list
is a linked list the device supplies, so each walk stops after 64 entries; the bus walk visits
each bus at most once, so a bridge that names its own bus or a loop terminates.

## EXAMPLES

```rust
use pci_configuration_space::{walk, BusDeviceFunction, ConfigurationAccess, Register, VENDOR_ID_REGISTER};

/// A configuration space with exactly one function: a modern virtio block device at 00:01.0.
/// Every other slot reads 0xffff, the bus's way of saying nobody is home.
struct OneDevice;

impl ConfigurationAccess for OneDevice {
    fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
        let present = function == BusDeviceFunction::new(0, 1, 0).unwrap();
        match register {
            VENDOR_ID_REGISTER if present => (0x1042 << 16) | 0x1af4,
            VENDOR_ID_REGISTER => 0xffff_ffff,
            _ => 0,
        }
    }
    fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
}

// Walk from root bus 0 through a window that maps bus 0 alone.
let found: Vec<_> = walk(&mut OneDevice, 0, 1).collect();
assert_eq!(found.len(), 1);
assert_eq!((found[0].vendor_id(), found[0].device_id()), (0x1af4, 0x1042));
assert_eq!(found[0].bus_device_function().ecam_offset(), 1 << 15);
```

## What is proven

Eighteen Kani harnesses (`cargo kani`) cover every input.

- The ECAM offset stays inside the 256-bus window, and `BusDeviceFunction::new` admits exactly the
  device and function numbers that fit their fields.
- The interrupt pin register reads as a pin, as no pin, or as a refusal, and the swizzle is a
  rotation of the four pins. The route to the host bridge is that swizzle composed at every step
  below the root bus.
- `read_bars` is total, yields at most six slots, and every register it returns has a power-of-two
  size and an end that does not overflow. `read_bar` answers each slot as `read_bars` does.
- A size is exactly the boundary between the bits a device ignores and the bits it decodes.
- The three capability walks terminate on any device, and the shared walk visits at most 64
  entries. One step of the extended capability walk stays inside that space, at a dword-aligned
  offset from `0x100` to `0xffc`, and spends one of its 480 hops, so the walk ends any list, a
  cycle included. An MSI-X table size is in `1..=2048`, and a decoded MSI-X capability names one of
  the six BAR slots for its table and its pending bit array.
- The bus queue never runs past its array on any sequence of bridges.
- A byte or word read derived from dword access is the register's own bytes of the dword, and a
  derived write changes those bytes alone. `Register::try_new` admits exactly the offsets aligned
  to the width whose register ends inside the 4 KiB.

Each harness has a patch under `falsifications/` that makes it fail. Literals bound the scan loops
of `walk` over 256 buses, and the proofs do not cover them. A harness of `walk` on a two-bus machine
ran over twelve CPU-minutes without finishing, so the crate does not keep it.

## What it decodes

- `Register<T>`: a register's offset with its width in the type. `Register::new` builds a constant
  and refuses a misaligned or out-of-range offset at compile time; `Register::try_new` answers a
  `RegisterError` for an offset computed at run time. `read` and `write` access any register
  through the method of its width. `ConfigurationAccess` requires `read32` and `write32`, and
  derives `read16`, `write16`, `read8` and `write8` from them; a host with native narrow access
  overrides those. A derived narrow write writes the rest of the dword back as it read it. That
  clears a write-one-to-clear bit that reads one, so `write_command` writes the Command register
  without touching the Status register beside it.
- The header registers as constants of their own widths: `VENDOR_ID_REGISTER`,
  `COMMAND_REGISTER`, `CLASS_REVISION_REGISTER`, `HEADER_TYPE_REGISTER`, `BAR0_REGISTER`,
  `BUS_NUMBERS_REGISTER`, `CAPABILITIES_POINTER_REGISTER` and `INTERRUPT_PIN_REGISTER`.
- `BusDeviceFunction`: bus, device and function, with `ecam_offset` (4 KiB per function, `bus:8 | device:5 |
  function:3 | offset:12`) and `requester_id`. The requester
  identifier is 16 bits wide, a function stamps it on its memory transactions, and an input and
  output memory management unit keys a device by it. `BusDeviceFunction::new` refuses a device or
  function number wider than its field, so a value never names another page.
- `walk`: an iterator over every function reachable from a root bus, with its ids, class code,
  header type, and for a bridge the bus numbers behind it. A caller states the root bus and the
  first bus number it cannot read. The walk reports without entering a bridge naming a bus at or
  above that ceiling, or one not above the bridge's own bus. Behind a PCI Express downstream port it
  reads device 0 alone, since such a link holds one device. It reads configuration space only as it is iterated, so a caller
  that stops at the function it wants reads nothing past it.
- `bridge_buses`: the primary, secondary and subordinate bus numbers of one bridge's header.
- `header_type`, `is_multifunction`, `command`, `write_command` and `interrupt_pin`: the header
  registers a driver reads or sets before it uses a function.
- `InterruptPin::swizzle`: the rotation each bridge applies to a pin, so a caller maps a function's
  pin to its slot's pin on the bus above. `InterruptPin::route_to_host_bridge` composes it over
  the chain of functions from the device up to the root bus, which the caller supplies, and
  answers the pin and the slot at the host bridge. The board's map from those two to an
  interrupt number stays with the caller.
- `read_bar` and `read_bars`: the memory and I/O base address registers of a header, one slot or
  an iterator over every slot, sized by the write-all-ones probe and restored afterwards. Each slot
  answers a sized `Bar`, the upper half of the 64-bit BAR before it, or an unimplemented register.
  A register whose writable bits are not contiguous, whose base plus size overflows, or whose
  64-bit upper half would fall outside the header yields a `BarError` rather than a size.
- `capability_entries`: every entry of the capability list, whatever its identifier. Each entry's
  `register` turns an offset relative to the capability into a checked `Register`.
- `extended_capability_entries`: every entry of the extended capability list of a PCI Express function,
  which starts at `0x100`: its offset, identifier, version and first dword. A function without the
  PCI Express capability yields nothing. The walk stops after 480 entries.
- `SimulatedConfigurationSpace`, behind the `simulator` feature: a configuration space that answers
  as hardware does, built from endpoints, bridges, sized base address registers and capability lists,
  so a program that drives this crate can test against it. The feature links `std` and builds for a
  host only.
- `msi_capability`, `msix_capability`: the message-signaled interrupt capabilities, decoded, with
  their Message Control, Message Address (both halves of a 64-bit one) and Message Data registers.

## Before a walk: the bus numbers are the platform's

The crate reads bus numbers and never assigns them. Firmware assigns the bus numbers in a
bridge's header, and `walk` takes the root bus from the caller and each secondary bus number from
the bridge it reads. On a machine whose firmware configured its bridges, call `walk` with the root
bus and the exclusive ceiling of the window and the walk follows the topology. On a bare window
the caller supplies the numbers first, through its own `ConfigurationAccess` and a write to
`BUS_NUMBERS_REGISTER` at each bridge, in the order the PCI firmware specification gives. The
crate offers no assignment pass.

When a walk meets a bridge whose secondary bus number is not above the bridge's own bus, it yields
the bridge as a function and does not enter it. A bridge that nothing configured reads a secondary
bus number of 0, which is never above its primary bus, so the walk over a bare window yields the
bridge alone and nothing behind it. That empty result is the window's state, not a fault in the
crate. The same walk finds the endpoint once the caller or firmware assigns the numbers.

```rust
# #[cfg(feature = "simulator")]
# {
use pci_configuration_space::{
    BUS_NUMBERS_REGISTER, BusDeviceFunction, ConfigurationAccess, SimulatedConfigurationSpace,
    VENDOR_ID_REGISTER, walk,
};

// A bridge at 00:01.0 whose secondary bus firmware never configured, and the
// endpoint a platform would place behind it at 01:00.0.
let bridge = BusDeviceFunction::new(0, 1, 0).unwrap();
let endpoint = BusDeviceFunction::new(1, 0, 0).unwrap();
let mut window = SimulatedConfigurationSpace::new();
window.add_bridge(bridge, 0x1014, 0x03b9, 0, 0, 0);
window.add_function(endpoint, 0x1af4, 0x1042);

// A read needs no walk: the address is the three numbers and the offset, so the
// endpoint answers even though no bus number points at it.
assert_eq!(window.read32(endpoint, VENDOR_ID_REGISTER) & 0xffff, 0x1af4);

// The walk yields the bridge and stops at its secondary bus, 0.
let found: Vec<_> = walk(&mut window, 0, 2).collect();
assert_eq!(found.len(), 1);
assert_eq!(found[0].bus_device_function(), bridge);
assert_eq!(found[0].bridge().unwrap().secondary(), 0);

// The caller assigns the numbers the platform would: primary 0, secondary and
// subordinate 1.
window.write32(bridge, BUS_NUMBERS_REGISTER, 0 | (1 << 8) | (1 << 16));

// Now the walk crosses the bridge and finds the endpoint.
let found: Vec<_> = walk(&mut window, 0, 2).collect();
assert_eq!(found.len(), 2);
assert!(found.iter().any(|f| f.bus_device_function() == endpoint));
# }
```

## Building, testing and proving

From the crate's directory, with a Rust toolchain from `rustup`:

```sh
cargo build
cargo test
```

`cargo test` runs the unit tests and the documentation tests, this README's example among them.

The crate builds for bare-metal targets, which `rustup` installs once:

```sh
rustup target add x86_64-unknown-none aarch64-unknown-none-softfloat riscv64imac-unknown-none-elf
cargo build --lib --target x86_64-unknown-none
cargo build --lib --target aarch64-unknown-none-softfloat
cargo build --lib --target riscv64imac-unknown-none-elf
```

The proofs need Kani, which `rustup` does not install. CI uses version 0.68.0, and another version
may verify differently. The setup step downloads a model checker, so it needs network access.

```sh
cargo install --locked kani-verifier --version 0.68.0
cargo kani setup
cargo kani
```

`cargo kani` runs the eighteen harnesses one after another in about two minutes; the slowest takes about
one of them. The harnesses are all in the `verification` module, and `cargo kani list` shows them:

- `ecam_offset_stays_inside_the_window`
- `the_constructor_admits_exactly_the_numbers_that_fit`
- `the_interrupt_pin_register_is_read_as_a_pin_or_refused`
- `the_swizzle_is_a_rotation_of_the_four_pins`
- `read_bars_is_total_for_any_device`
- `one_slot_reads_as_the_iterator_reads_it`
- `a_bar_size_is_where_the_writable_bits_begin`
- `the_capability_walk_terminates_on_any_device`
- `one_extended_capability_step_keeps_the_walk_inside_its_space`
- `the_msix_walk_terminates_and_bounds_its_table_size`
- `a_decoded_msix_capability_names_one_of_the_six_bars`
- `the_message_signaled_interrupt_walk_terminates_on_any_device`
- `the_bus_queue_stays_inside_its_array_on_any_firmware`
- `a_fresh_bus_queue_holds_the_root_and_nothing_else`
- `a_narrow_read_is_its_bytes_of_the_dword`
- `a_narrow_write_changes_its_own_bytes_alone`
- `a_route_is_the_composed_swizzles_below_the_root_bus`
- `the_register_constructor_admits_exactly_the_aligned_offsets_inside_the_space`

Name one as `verification::<name>` with `--harness`. To run harnesses in parallel, Kani wants both flags,
`cargo kani -j 3 --output-format=terse`, and refuses `-j` alone. A passing run ends:

```text
Complete - 18 successfully verified harnesses, 0 failures, 18 total.
```

Above that line it also prints two warnings, `use of an unstable feature` and `Found the following unsupported
constructs`, and a few checks counted as unreachable. None of those is a failure; each harness's
own verdict is its `VERIFICATION:- SUCCESSFUL` line.

To watch a proof fail, apply its falsification patch, run that harness alone, then undo the patch:

```sh
git apply falsifications/verification.ecam_offset_stays_inside_the_window.patch
cargo kani --harness verification::ecam_offset_stays_inside_the_window --exact
git checkout -- src
```

The middle command ends with `0 successfully verified harnesses, 1 failures, 1 total.`, and the
lines above it name the assertion that failed. Each patch's file name is its harness's name. CI
replays every patch this way on each pull request.

The minimum Rust version is held by the weekly `msrv` job, which builds and tests at it; locally,
`rustup toolchain install 1.88` and then `cargo +1.88 test` do the same.

One fuzz target lives in `fuzz/`, a workspace of its own run with `cargo-fuzz` on the `nightly`
toolchain. The crate pins no date: CI installs the latest `nightly` with
`rustup toolchain install nightly --profile minimal`, and so should you. `pci_configuration_space_walks` drives the walks and the BAR probe with arbitrary
device answers.

```sh
cargo install cargo-fuzz
cd fuzz && cargo +nightly fuzz run pci_configuration_space_walks -- -max_total_time=60
```

## BUGS

- `InterruptPin::swizzle` is the standard rotation across one bridge. A board with its own routing
  needs the device tree's `interrupt-map`, which this crate does not read.
- `InterruptPin::swizzle` and `route_to_host_bridge` turn a pin by the device number on every
  bus. Behind a port with Alternative Routing-ID Interpretation forwarding enabled, Linux's
  `pci_swizzle_interrupt_pin` turns it by 0, since the device number there is part of a function
  number; this crate does not know which buses those are.
- `walk` scans the bus behind a port with Alternative Routing-ID Interpretation forwarding enabled
  as 32 devices of 8 functions, so it misses functions above 7 in any group of eight whose first
  function is absent.
- The rule that `walk` reads device 0 alone behind a PCI Express downstream port has run on no
  hardware. A port with no PCI Express capability, or with the wrong port type in it, gets the full
  scan, so a device that answers to every device number there still appears 32 times.
- The crate does not size or assign a bridge's own windows.
- `walk` scans the buses behind one root bus through one ECAM window. A machine whose firmware
  describes several host bridges, each with its own root bus or its own window, needs one walk per
  root bus, each through its own window's access and ceiling.

## How it differs from other crates

Read from each crate's source on crates.io, at the version named, on 2026-12-13 (UTC). Download
counts here are all-time, then the last 90 days, on that date, and they will drift. The timings
come from a review on 2026-12-01 (UTC), three runs each, and no run since. They were taken against
a fake bus of four functions that answers from an array, not against `SimulatedConfigurationSpace`,
the harness this crate ships.

- [`pci_types`](https://crates.io/crates/pci_types) 0.10.1 holds the configuration-space headers,
  the base address registers and the capabilities, over a `ConfigRegionAccess` trait. It holds
  147,527 downloads in the last 90 days and 473,420 all-time, with 11 reverse dependencies, so a
  caller is most likely to know its trait first. Its capability iterator follows the next pointer
  in a loop with no bound, so a list that points at itself never ends. It walks no bus and no
  extended capability list, its access methods are `unsafe fn`, it depends on `bit_field` and
  `bitflags`, and its package carries no tests.
- [`virtio-drivers`](https://crates.io/crates/virtio-drivers) 0.13.0 gives one bus's functions,
  base address registers and capabilities inside a driver crate for virtual input and output
  devices. Its `enumerate_bus` scans one bus and follows no bridge, and it has no extended
  capability list. Its download count describes the whole driver crate, not this module.
- [`pcie`](https://crates.io/crates/pcie) 0.7.1 enumerates devices with bus-number assignment,
  allocates base address registers and sets up MSI-X over ECAM. It builds on `pci_types`, so it
  inherits the unbounded capability walk. It reaches memory through `mmio-api`, with `rdif-msi`,
  `rdif-pcie` and `thiserror` beneath it.
- [`pci-info`](https://crates.io/crates/pci-info) 0.5.2 lists devices through a host operating
  system and parses headers captured beforehand. It reads no live configuration space of its own
  and sizes no base address register, so a kernel cannot use it.
- [`pcics`](https://crates.io/crates/pcics) 0.3.2 decodes a configuration space that a program
  captured earlier. It walks no bus and sizes no base address register.
- [`pci-driver`](https://crates.io/crates/pci-driver) 0.1.4 serves user-space drivers on Linux,
  which is another layer: a process driving a device.
- [`axdriver_pci`](https://crates.io/crates/axdriver_pci) 0.2.0 is the PCI layer of ArceOS. It
  passes the `virtio-drivers` bus module through and adds a bump allocator for base address
  register ranges, so it keeps that module's single bus and no extended capability list.
- Four small crates, `ez_pci` 1.2.0, `polished_pci` 0.2.2, `tinypci` 0.1.0 and `pci` 0.0.1, read
  41, 19, 8 and 160 downloads in the last 90 days, each with no reverse dependency. They offer x86
  port input and output access and scans, or they are dormant. `ez_pci` carries the Affero General
  Public License, version 3.0, alone, and `pci` holds the short name and last released in 2015.

This crate walks a bus from a root bus the caller names and follows its bridges. Every walk stops:
the bus walk, the capability list and the extended capability list each have a ceiling, and the
crate refuses a list that points at itself rather than following it. It carries no unsafe code, no
allocation and no dependency, and its access is one safe trait, which a test implements on an
array; `SimulatedConfigurationSpace` provides one for that. It refuses a base address register
whose writable bits have a hole or whose end overflows, and it decodes the extended capability
list, MSI and MSI-X with the high half of the Message Address register. Listing bus 0 took 244 to
340 nanoseconds, against 321 to 383 nanoseconds for `pci_types` with the loop written by the
caller and 749 to 807 nanoseconds for `virtio-drivers`. Finding MSI-X as the third of three
capabilities took 33 to 43 nanoseconds, against 54 to 55 nanoseconds for `pci_types` and 15 to 23
nanoseconds for `virtio-drivers`, which returns the identifier alone. The same two operations
against `SimulatedConfigurationSpace`, measured on 2026-12-15 (UTC), three runs each, took 1.1 to
2.6 microseconds for bus 0 in the release build. MSI-X as the third capability took 200 to 511
nanoseconds there, and the build that plain `cargo test` produces measured 8.6 to 25.7 microseconds
for bus 0 and 1.3 to 2.3 microseconds for MSI-X. The shipped harness answers every read through a
`BTreeMap` where a fake of four functions answers from an array, and `cargo test` builds a debug
binary; `tests/simulator.rs` times the same two operations and bounds them.

### No adapter for `pci_types` or `acpi`

This crate ships no adapter for `pci_types` 0.10.1 or `acpi` 6.1.1. That is a choice, not an
omission. The crate holds no dependency, so a bridge to another crate's trait belongs to the caller
that owns both sides.

`acpi` reaches configuration space through the six PCI methods of its `Handler`. Each takes a
`PciAddress` and an offset and answers a value, so none can report an error. The example answers
all ones for a segment the handler does not serve, a function that is absent, or an offset outside
the 4 KiB. A caller that would rather log or panic chooses that there.

```rust
use core::cell::RefCell;

use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register};

/// The PCI half of an `acpi` handler, over a configuration space this crate reaches.
struct Handler<'a, A> {
    access: &'a RefCell<A>,
    segment: u16,
}

impl<A> Clone for Handler<'_, A> {
    fn clone(&self) -> Self {
        Self { access: self.access, segment: self.segment }
    }
}

impl<A> Copy for Handler<'_, A> {}

impl<A: ConfigurationAccess> Handler<'_, A> {
    /// The function `address` names, if it sits in the segment this handler serves.
    fn function(&self, address: acpi::PciAddress) -> Option<BusDeviceFunction> {
        if address.segment() != self.segment {
            return None;
        }
        BusDeviceFunction::new(address.bus(), address.device(), address.function()).ok()
    }
}

impl<A: ConfigurationAccess> acpi::Handler for Handler<'_, A> {
    fn read_pci_u8(&self, address: acpi::PciAddress, offset: u16) -> u8 {
        let Some(function) = self.function(address) else { return u8::MAX };
        let Ok(register) = Register::<u8>::try_new(u32::from(offset)) else { return u8::MAX };
        self.access.borrow_mut().read8(function, register)
    }

    fn read_pci_u16(&self, address: acpi::PciAddress, offset: u16) -> u16 {
        let Some(function) = self.function(address) else { return u16::MAX };
        let Ok(register) = Register::<u16>::try_new(u32::from(offset)) else { return u16::MAX };
        self.access.borrow_mut().read16(function, register)
    }

    fn read_pci_u32(&self, address: acpi::PciAddress, offset: u16) -> u32 {
        let Some(function) = self.function(address) else { return u32::MAX };
        let Ok(register) = Register::<u32>::try_new(u32::from(offset)) else { return u32::MAX };
        self.access.borrow_mut().read32(function, register)
    }

    fn write_pci_u8(&self, address: acpi::PciAddress, offset: u16, value: u8) {
        let Some(function) = self.function(address) else { return };
        let Ok(register) = Register::<u8>::try_new(u32::from(offset)) else { return };
        self.access.borrow_mut().write8(function, register, value);
    }

    fn write_pci_u16(&self, address: acpi::PciAddress, offset: u16, value: u16) {
        let Some(function) = self.function(address) else { return };
        let Ok(register) = Register::<u16>::try_new(u32::from(offset)) else { return };
        self.access.borrow_mut().write16(function, register, value);
    }

    fn write_pci_u32(&self, address: acpi::PciAddress, offset: u16, value: u32) {
        let Some(function) = self.function(address) else { return };
        let Ok(register) = Register::<u32>::try_new(u32::from(offset)) else { return };
        self.access.borrow_mut().write32(function, register, value);
    }
}
#
# /// The two items of `acpi` 6.1.1 this example names, so it compiles without that dependency.
# mod acpi {
#     #[derive(Clone, Copy)]
#     pub struct PciAddress {
#         segment: u16,
#         bus: u8,
#         device: u8,
#         function: u8,
#     }
#
#     impl PciAddress {
#         pub fn segment(self) -> u16 { self.segment }
#         pub fn bus(self) -> u8 { self.bus }
#         pub fn device(self) -> u8 { self.device }
#         pub fn function(self) -> u8 { self.function }
#     }
#
#     pub trait Handler: Clone {
#         fn read_pci_u8(&self, address: PciAddress, offset: u16) -> u8;
#         fn read_pci_u16(&self, address: PciAddress, offset: u16) -> u16;
#         fn read_pci_u32(&self, address: PciAddress, offset: u16) -> u32;
#         fn write_pci_u8(&self, address: PciAddress, offset: u16, value: u8);
#         fn write_pci_u16(&self, address: PciAddress, offset: u16, value: u16);
#         fn write_pci_u32(&self, address: PciAddress, offset: u16, value: u32);
#     }
# }
```

The example is the caller's, and this crate exports no part of it. The dependency would be this
crate's first: `acpi` arrives with `pci_types` behind it, for four fields and six forwards. The
other methods of `Handler` stay as the caller wrote them.

We did not ship the adapter because it sits on the far side of a migration. A kernel that
implements `Handler` reads configuration space today, so a second trait in front of that access
buys it nothing. The gain falls to a kernel that has adopted this crate for its walks and its
checks, and there is none. Nor is `rust-osdev/acpi` a road: its maintainer owns `pci_types`, and
`acpi` 6.1.1 requires it unconditionally after 6.0.1 dropped the optional marker. A consuming
change would put a second PCI crate in a tree that has one.

A caller that writes the glue against `pci_types` directly gets none of these checks. A caller
that adopts this crate gains:

- A register is a `Register<T>`. Its offset passes an alignment check and an end-of-window check
  when it is built, and its width is in the type, so a read at the wrong width does not compile.
- A function is a `BusDeviceFunction`. Its constructor refuses a device above 31 and a function
  above 7, so a wider number from firmware cannot name another page.
- A device that answers every read with arbitrary bytes leaves a bounded value, `None` or an error
  that names the cause. A capability list stops after 64 entries, and the bus walk visits each bus
  once.
- The segment group is absent from `BusDeviceFunction` today, so the glue names the one segment it
  serves and answers all ones for the rest; #32 tracks carrying it in the type.

Each claim above describes the version it names. The versions and the dates read are in
[`docs/compared-crates.toml`](https://github.com/partsfoundry/pci_configuration_space/blob/main/docs/compared-crates.toml).

## Minimum Rust version

Rust 1.88.

## License

Licensed under either of MIT (LICENSE-MIT) or Apache-2.0 (LICENSE-APACHE), at your option.
