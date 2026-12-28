# How it differs from other crates

This crate decodes Peripheral Component Interconnect (PCI) and PCI Express configuration space. It
addresses a function in the enhanced configuration access mechanism (ECAM) window and walks a
machine's buses from a root bus the caller names. It sizes a function's base address registers and
decodes its capability lists, Message Signaled Interrupts (MSI) and MSI-X among them. It sizes a
base address register with the all-ones probe and restores the original value; it never programs
or assigns a base address. It also names the bridge window and expansion ROM base address register
constants read-only, and programming a bridge window or an expansion ROM address belongs to the
caller. It decodes a bridge's I/O, memory and prefetchable memory window base and limit registers
read-only. It sizes and decodes the expansion ROM base address register read-only; the probe
turns decoding off around the all-ones write and restores the command word, and programming an
expansion ROM address belongs to the caller. A device may share one address decoder between its
ROM and a base address register, so an all-ones write with decoding on could briefly decode at the
top of the memory space; this departs from FreeBSD's `pci_read_bar`, which leaves the command
register alone for the ROM, and follows Linux's `pci_read_bases`. A caller that relocates a window
on a machine whose firmware prepared nothing writes the assignment itself, owning the placement: a
free, properly aligned range inside every bridge window in front of the function. Assignment
belongs to a separate allocator crate,
[partsfoundry/pci_bus_resource_allocator](https://github.com/partsfoundry/pci_bus_resource_allocator),
which owns PCI bus resource allocation (windows, bus numbers and the bridge windows they sit
behind) and is not yet on crates.io; this crate is its register layer. The crates
below cover part of that ground, and a caller choosing between them needs to know where each one
stops.

Each claim below rests on that crate's source on crates.io, read at the version named, on the date
[`docs/compared-crates.toml`](https://github.com/partsfoundry/pci_configuration_space/blob/main/docs/compared-crates.toml)
records for it. Download counts here are all-time, then the last 90 days, on 2026-12-13 (UTC), and
they will drift. The timings against a fake bus come from a review on 2026-12-01 (UTC), three runs
each, and no run since. The timings against `SimulatedConfigurationSpace`, the harness this crate
ships, are measured from this repository by the command below its figure.

- [`pci_types`](https://crates.io/crates/pci_types) 0.10.1 holds the configuration-space headers,
  the base address registers and the capabilities, over a `ConfigRegionAccess` trait. It holds
  147,527 downloads in the last 90 days and 473,420 all-time, with 11 reverse dependencies, so a
  caller is most likely to know its trait first. Its capability iterator follows the next pointer
  in a loop with no bound, so a list that points at itself never ends. It walks no bus and no
  extended capability list, its access methods are `unsafe fn`, it depends on `bit_field` and
  `bitflags`, and its package carries no tests.
- [`virtio-drivers`](https://crates.io/crates/virtio-drivers) 0.14.0 gives one bus's functions,
  base address registers and capabilities inside a driver crate for virtual input and output
  devices. Its `enumerate_bus` scans one bus and follows no bridge, and it has no extended
  capability list. Its download count describes the whole driver crate, not this module.
- [`pcie`](https://crates.io/crates/pcie) 0.7.1 enumerates devices with bus-number assignment,
  allocates base address registers and sets up MSI-X over ECAM. It builds on `pci_types`, so it
  inherits the unbounded capability walk. It reaches memory through `mmio-api`, with `rdif-msi`,
  `rdif-pcie` and `thiserror` beneath it.
- [`pci-info`](https://crates.io/crates/pci-info) 0.5.3 lists devices through a host operating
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
the bus walk, the capability list and the extended capability list each have a ceiling, and a list
that points at itself follows its own pointers until the ceiling stops it; the capability list
stops after 64 entries and the extended capability list after 480. It carries no unsafe code, no
allocation and no dependency, and its access is one safe trait, which a test implements on an
array; `SimulatedConfigurationSpace` provides one for that. It refuses a base address register
whose writable bits have a hole or whose end overflows, and it decodes the extended capability
list, MSI and MSI-X with the high half of the Message Address register.

Against a fake bus of four functions that answers from an array, read on 2026-12-01 (UTC), listing
bus 0 took 244 to 340 nanoseconds, against 321 to 383 nanoseconds for `pci_types` with the loop
written by the caller and 749 to 807 nanoseconds for `virtio-drivers` 0.13.0. Against the same fake
bus of four functions, finding MSI-X as the third of three capabilities took 33 to 43 nanoseconds,
against 54 to 55 nanoseconds for `pci_types` and 15 to 23 nanoseconds for `virtio-drivers` 0.13.0,
which locates the capability and decodes none of its MSI-X fields. The fake bus's figures answer how
fast the walk is.

Against `SimulatedConfigurationSpace`, the harness this crate ships, in release mode, listing bus 0
took 2770 nanoseconds and finding MSI-X as the third of three capabilities took 452 nanoseconds.
Those figures come from the command below, which prints the fastest of 500 runs, on an x86-64
Ubuntu 24.04 host with 80 processors and 125 GiB of memory, on 2026-12-28 (UTC). An earlier run on
2026-12-16 printed 1209 and 231 nanoseconds on another host, so the figures depend on the
processor. `SimulatedConfigurationSpace`'s figures answer how fast the shipped harness is.

```sh
cargo test --release --features simulator --test simulator \
  the_two_operations_the_comparison_times_stay_under_their_ceilings -- --nocapture
```

The shipped harness answers every read through a `BTreeMap` where the fake answers from an array,
and `cargo test` builds a debug binary; `tests/simulator.rs` times the same two operations and
bounds them with ceilings.

## No adapter for `pci_types` or `acpi`

This crate ships no adapter for `pci_types` 0.10.1 or `acpi` 7.0.0-pre2. That is a choice, not an
omission. The crate holds no dependency, so a bridge to another crate's trait belongs to the caller
that owns both sides.

`acpi` reaches configuration space through the six PCI methods of its `Handler`. Each takes a
`PciAddress` and an offset and answers a value, so none can report an error. The example answers
all ones for a segment the handler does not serve, a function that is absent, or an offset outside
the 4 KiB. A caller that would rather log or panic chooses that there.

```rust
use pci_configuration_space::{BusDeviceFunction, ConfigurationAccess, Register, SegmentGroup};

/// The PCI half of an `acpi` handler, over a configuration space this crate reaches.
struct Handler<'a, A> {
    access: &'a A,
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
        BusDeviceFunction::with_segment_group(
            SegmentGroup::new(address.segment()),
            address.bus(),
            address.device(),
            address.function(),
        )
        .ok()
    }
}

impl<A: ConfigurationAccess> acpi::Handler for Handler<'_, A> {
    fn read_pci_u8(&self, address: acpi::PciAddress, offset: u16) -> u8 {
        let Some(function) = self.function(address) else { return u8::MAX };
        let Ok(register) = Register::<u8>::try_new(u32::from(offset)) else { return u8::MAX };
        self.access.read_u8(function, register)
    }

    fn read_pci_u16(&self, address: acpi::PciAddress, offset: u16) -> u16 {
        let Some(function) = self.function(address) else { return u16::MAX };
        let Ok(register) = Register::<u16>::try_new(u32::from(offset)) else { return u16::MAX };
        self.access.read_u16(function, register)
    }

    fn read_pci_u32(&self, address: acpi::PciAddress, offset: u16) -> u32 {
        let Some(function) = self.function(address) else { return u32::MAX };
        let Ok(register) = Register::<u32>::try_new(u32::from(offset)) else { return u32::MAX };
        self.access.read_u32(function, register)
    }

    fn write_pci_u8(&self, address: acpi::PciAddress, offset: u16, value: u8) {
        let Some(function) = self.function(address) else { return };
        let Ok(register) = Register::<u8>::try_new(u32::from(offset)) else { return };
        self.access.write_u8(function, register, value);
    }

    fn write_pci_u16(&self, address: acpi::PciAddress, offset: u16, value: u16) {
        let Some(function) = self.function(address) else { return };
        let Ok(register) = Register::<u16>::try_new(u32::from(offset)) else { return };
        self.access.write_u16(function, register, value);
    }

    fn write_pci_u32(&self, address: acpi::PciAddress, offset: u16, value: u32) {
        let Some(function) = self.function(address) else { return };
        let Ok(register) = Register::<u32>::try_new(u32::from(offset)) else { return };
        self.access.write_u32(function, register, value);
    }
}
#
# /// The two items of `acpi` 7.0.0-pre2 this example names, so it compiles without that dependency.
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
`acpi` 7.0.0-pre2 requires it unconditionally after 6.0.1 dropped the optional marker. A consuming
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
- `BusDeviceFunction` carries the segment group, so the glue converts `acpi`'s `PciAddress`
  through its named accessors with `BusDeviceFunction::with_segment_group`, and a walk refuses a
  segment group its access does not serve, naming both.

Each claim above describes the version it names. The versions and the dates read are in
[`docs/compared-crates.toml`](https://github.com/partsfoundry/pci_configuration_space/blob/main/docs/compared-crates.toml).
