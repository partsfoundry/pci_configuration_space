# pci_configuration_space

[![crates.io](https://img.shields.io/crates/v/pci_configuration_space.svg)](https://crates.io/crates/pci_configuration_space)
[![docs.rs](https://img.shields.io/docsrs/pci_configuration_space)](https://docs.rs/pci_configuration_space)
[![check](https://github.com/partsfoundry/pci_configuration_space/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/partsfoundry/pci_configuration_space/actions/workflows/ci.yml?query=branch%3Amain)
[![proofs](https://github.com/partsfoundry/pci_configuration_space/actions/workflows/proofs.yml/badge.svg?branch=main)](https://github.com/partsfoundry/pci_configuration_space/actions/workflows/proofs.yml?query=branch%3Amain)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/partsfoundry/pci_configuration_space#license)
[![minimum Rust version](https://img.shields.io/badge/rust-1.88%2B-blue.svg)](https://github.com/partsfoundry/pci_configuration_space/blob/main/Cargo.toml)

Decoding for Peripheral Component Interconnect (PCI) and PCI Express configuration space. The crate addresses a function by its segment group, bus,
device and function, in the enhanced configuration access mechanism (ECAM) window. It defines the trait through which a caller writes a Message Signaled Interrupts (MSI) extended (MSI-X) table entry. The memory-mapped input and output stay in the caller's implementation. It walks a machine's buses for functions (following PCI-to-PCI
bridges), sizes a function's base address registers (BAR), and decodes its capability lists. Those
lists hold MSI, MSI-X and other capabilities through `capability_entries`. The
crate reads and writes through the `ConfigurationAccess` trait, whose two required methods read
and write one dword of a function, so a kernel implements it over volatile accessors into the
mapped window and a test over an array. Every register is a `Register<T>`, whose type carries its
width (`u8`, `u16` or `u32`). A dword read of a byte register does not compile, and the offset
always sits aligned inside the function's 4 KiB. `no_std`, no dependencies, no allocation,
`forbid(unsafe_code)`.

Treat a device as untrusted input. Every function is total: a device that answers every read with
arbitrary bytes leaves the caller with a bounded, well-formed answer, `None` or an error that names
the cause. A capability list
is a linked list the device supplies, so each walk stops after 64 entries; the bus walk visits
each bus at most once, so a bridge that names its own bus or a loop terminates.

## EXAMPLES

```rust
use pci_configuration_space::{walk, BusDeviceFunction, ConfigurationAccess, Register, SegmentGroup, VENDOR_ID_REGISTER};

/// A configuration space with exactly one function: a modern virtio block device at 00:01.0.
/// Every other slot reads 0xffff, the bus's way of saying nobody is home.
struct OneDevice;

impl ConfigurationAccess for OneDevice {
    fn read_u32(&self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
        let present = function == BusDeviceFunction::new(0, 1, 0).unwrap();
        match register {
            VENDOR_ID_REGISTER if present => (0x1042 << 16) | 0x1af4,
            VENDOR_ID_REGISTER => 0xffff_ffff,
            _ => 0,
        }
    }
    fn write_u32(&self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
}

// Walk segment group 0 from root bus 0, through a window that maps bus 0 alone.
let found: Vec<_> = walk(&OneDevice, SegmentGroup::ZERO, 0, 1)
    .unwrap()
    .collect();
assert_eq!(found.len(), 1);
assert_eq!((found[0].vendor_id(), found[0].device_id()), (0x1af4, 0x1042));
assert_eq!(found[0].bus_device_function().enhanced_configuration_access_mechanism_offset(), 1 << 15);
```

An address from a crate that shapes one like `pci_types` converts through its named accessors.
`BusDeviceFunction` is the address type here, and the crate adds no tuple conversion or dependency
on the other crate:

```rust
use pci_configuration_space::{BusDeviceFunction, SegmentGroup};

/// A pci_types-shaped address: four fields behind named accessors.
struct Address {
    segment: u16,
    bus: u8,
    device: u8,
    function: u8,
}

impl Address {
    fn segment(&self) -> u16 { self.segment }
    fn bus(&self) -> u8 { self.bus }
    fn device(&self) -> u8 { self.device }
    fn function(&self) -> u8 { self.function }
}

let address = Address { segment: 1, bus: 2, device: 3, function: 4 };
let function = BusDeviceFunction::with_segment_group(
    SegmentGroup::new(address.segment()),
    address.bus(),
    address.device(),
    address.function(),
)
.unwrap();
assert_eq!(function.segment_group(), SegmentGroup::new(1));
assert_eq!((function.bus(), function.device(), function.function()), (2, 3, 4));
```

### Programming an MSI-X table entry

A driver reaches a function's vector table through the decoded `MessageSignaledInterruptExtendedCapability`, then programs it
in six steps:

1. Call `message_signaled_interrupt_extended_capability` for the function's `MessageSignaledInterruptExtendedCapability`.
2. Read the `BaseAddressRegister` that `table_base_address_register_index()` names with `read_base_address_register`, indexing the caller's own six slots.
3. Call `message_control`, then `write_message_control` with `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK` set.
4. Call `program_entry` for each entry the driver uses, through a caller implementation of
   `MessageSignaledInterruptExtendedTableAccess` that maps the table at `base_address_register.base_physical_address() + table_offset()` and
   writes with volatile access.
5. Call `write_message_control` with `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENABLE` set and `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK` clear.
6. Call `set_entry_masked(false)` for each entry, last.

`program_entry` writes the control dword with `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED` at offset 12 first, then message
address low, address high and data, so the entry stays masked from the first write onward. An
entry armed before the call can deliver on its old contents until that write, so step 3's function
mask stays the caller's guard. Both methods run all three refusals before their first write: an I/O
bar, an index past the table count and an entry past the bar's size each answer a
`MessageSignaledInterruptExtendedProgrammingError` and write nothing.

## What is proven

Twenty-two Kani harnesses cover every input; [`docs/what-is-proven.md`](https://github.com/partsfoundry/pci_configuration_space/blob/main/docs/what-is-proven.md) says what they prove.

## What it decodes

- `Register<T>`: a register's offset with its width in the type. `Register::new` builds a constant
  and refuses a misaligned or out-of-range offset at compile time; `Register::try_new` answers a
  `RegisterError` for an offset computed at run time. `read` and `write` access any register
  through the method of its width. `ConfigurationAccess` requires `read_u32` and `write_u32`, and
  derives `read_u16`, `write_u16`, `read_u8` and `write_u8` from them; a host with native narrow access
  overrides those. Its methods take `&self`, so one shared window serves several readers. A derived
  narrow write writes the rest of the dword back as it read it. That
  clears a write-one-to-clear bit that reads one, so `write_command` writes the Command register
  without touching the Status register beside it.
- The header registers as constants of their own widths: `VENDOR_ID_REGISTER`,
  `COMMAND_REGISTER`, `CLASS_REVISION_REGISTER`, `HEADER_TYPE_REGISTER`, `BASE_ADDRESS_REGISTER_0`,
  `BUS_NUMBERS_REGISTER`, `CAPABILITIES_POINTER_REGISTER` and `INTERRUPT_PIN_REGISTER`.
- `BusDeviceFunction`: the address type, a segment group, bus, device and function, with `segment_group` and `enhanced_configuration_access_mechanism_offset`
  (4 KiB per function, `bus:8 | device:5 | function:3 | offset:12`) and `requester_id`. The ECAM
  offset is inside one window, so two functions that differ only in segment group share it, and
  they share the requester identifier too. The requester
  identifier is 16 bits wide, a function stamps it on its memory transactions, and an input and
  output memory management unit keys a device by it. `BusDeviceFunction::new`
  names segment group 0 and refuses a device or
  function number wider than its field, so a value never names another page; `with_segment_group` names
  another segment group and `SegmentGroup` is that number, sixteen bits with nothing to refuse.
- `ConfigurationAccess::segment_group`: which ECAM window an access is, defaulting to segment group
  0. The crate refuses a walk of a function in a segment group the access does not serve, with
  `SegmentGroupError`, which names both, before any read. A multi-segment machine gives each
  window an access of its own.
- `walk`: an iterator over every function reachable from a root bus, with its ids, class code,
  header type, and for a bridge the bus numbers behind it. A caller states the segment group, the
  root bus and the first bus number it cannot read, and it refuses an access that serves another
  segment group rather than walking it. The walk reports without entering a bridge naming a bus at or
  above that ceiling, or one not above the bridge's own bus. Behind a PCI Express downstream port it
  reads device 0 alone, since such a link holds one device. It reads configuration space only as it is iterated, so a caller
  that stops at the function it wants reads nothing past it.
- `bridge_buses`: the primary, secondary and subordinate bus numbers of one bridge's header.
- `header_type`, `is_multifunction`, `command`, `write_command` and `interrupt_pin`: the header
  registers a driver reads or sets before it uses a function.
- `ClassCode`: the specification's class code table. It has a variant for every class and
  subclass the PCI Code and ID Assignment Specification publishes, 121 of them, and each variant
  carries the specification's own words in its documentation and `#[doc(alias)]`. The
  `BaseClass` enum and `ClassCode::base_class` answer the base class in one comparison, so a
  driver writes `class.base_class() == BaseClass::MassStorageController` instead of shifting the
  code. `Function::class_and_subclass()` reads a function's code as a `ClassCode`, and
  `Function::class_code()` still answers the raw double word. The table comes from `pci.ids` in
  `class_codes.tsv`, with its version and the date it was read, and a test compares the two in
  both directions.
- `InterruptPin::swizzle`: the rotation each bridge applies to a pin, so a caller maps a function's
  pin to its slot's pin on the bus above. `InterruptPin::route_to_host_bridge` composes it over
  the chain of functions from the device up to the root bus, which the caller supplies, and
  answers the pin and the slot at the host bridge. The board's map from those two to an
  interrupt number stays with the caller.
- `read_base_address_register` and `read_base_address_registers`: the memory and I/O base address registers of a header, one slot or
  an iterator over every slot, sized by the write-all-ones probe and restored afterwards, never assigned. Each slot
  answers a sized `BaseAddressRegister`, the upper half of the 64-bit BAR before it, or an unimplemented register.
  A register whose writable bits are not contiguous, whose base plus size overflows, or whose
  64-bit upper half would fall outside the header yields a `BaseAddressRegisterError` rather than a size.
- The type-1 bridge header's window registers, read-only: `BRIDGE_IO_BASE_REGISTER`,
  `BRIDGE_IO_LIMIT_REGISTER`, `BRIDGE_MEMORY_BASE_REGISTER`, `BRIDGE_MEMORY_LIMIT_REGISTER`,
  `BRIDGE_PREFETCHABLE_MEMORY_BASE_REGISTER`, `BRIDGE_PREFETCHABLE_MEMORY_LIMIT_REGISTER`,
  `BRIDGE_PREFETCHABLE_MEMORY_BASE_UPPER_32_BITS_REGISTER`,
  `BRIDGE_PREFETCHABLE_MEMORY_LIMIT_UPPER_32_BITS_REGISTER`,
  `BRIDGE_IO_BASE_UPPER_16_BITS_REGISTER` and `BRIDGE_IO_LIMIT_UPPER_16_BITS_REGISTER`. Each is a
  `Register<T>` at the offset the PCI-to-PCI Bridge Architecture Specification 1.2, section 3.2,
  gives it, and a base register states the window's width in its low nibble.
- Expansion ROM base address register constants, read-only:
  `ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER` (`0x30`, type 0) and
  `BRIDGE_EXPANSION_ROM_BASE_ADDRESS_REGISTER` (`0x38`, type 1). Bits 31:11 hold the ROM base
  address, bits 10:1 are reserved, and bit 0 enables decoding.
- `read_expansion_rom_base_address_register`: typed `ExpansionRomBaseAddressRegister` for type-0
  and type-1 headers with base address, size and enable bit, sized by the all-ones probe with
  decoding off and restored afterwards.
- `bridge_io_window`, `bridge_memory_window` and `bridge_prefetchable_memory_window`: the type-1
  bridge header's I/O, memory and prefetchable memory windows, decoded read-only into
  `BridgeIoWindow`, `BridgeMemoryWindow` and `BridgePrefetchableMemoryWindow`. Each answers a base
  and inclusive limit physical address, a closed flag, and the 32-bit I/O or 64-bit prefetchable
  memory width flag.
- `capability_entries`: every entry of the capability list, whatever its identifier. Each entry's
  `register` turns an offset relative to the capability into a checked `Register`.
- `extended_capability_entries`: every entry of the extended capability list of a PCI Express function,
  which starts at `0x100`: its offset, identifier, version and first dword. A function without the
  PCI Express capability yields nothing. The walk stops after 480 entries.
- `SimulatedConfigurationSpace`, behind the `simulator` feature: a configuration space that answers
  as hardware does, built from endpoints, bridges, sized base address registers and capability lists,
  so a program that drives this crate can test against it. The feature links `std` and builds for a
  host only.
- `message_signaled_interrupt_capability`, `message_signaled_interrupt_extended_capability`: the message-signaled interrupt capabilities, decoded, with
  their Message Control, Message Address (both halves of a 64-bit one) and Message Data registers.
  `MessageSignaledInterruptExtendedCapability::program_entry` and `MessageSignaledInterruptExtendedCapability::set_entry_masked` write a vector table entry
  through `MessageSignaledInterruptExtendedTableAccess`, a caller-implemented window whose method is `write`. It writes four
  entry dwords in order and answers `MessageSignaledInterruptExtendedProgrammingError` for an I/O-space register, an index past the table
  count or an entry past the register's size, before writing.

## Before a walk or a relocation: the bus numbers and base addresses are the platform's

The crate reads bus numbers and never assigns them. Firmware assigns bus numbers in each bridge's
header; `walk` takes the root bus from the caller and each secondary bus number from the bridge it
reads. On a machine whose firmware configured its bridges, call `walk` with the root bus and the
window's exclusive ceiling; it follows the topology. On a bare window the caller first writes
`BUS_NUMBERS_REGISTER` at each bridge through its `ConfigurationAccess`, in the PCI firmware
specification's order.

A walk meeting a bridge whose secondary bus is not above its own yields the bridge as a function
without entering it. An unconfigured bridge reads secondary bus 0, never above its primary bus, so
a bare window yields the bridge alone and nothing behind it; that is the window's state, not a
fault. The walk finds the endpoint once the caller or firmware assigns the numbers.

```rust
# #[cfg(feature = "simulator")]
# {
use pci_configuration_space::{
    BUS_NUMBERS_REGISTER, BusDeviceFunction, ConfigurationAccess, SegmentGroup,
    SimulatedConfigurationSpace, VENDOR_ID_REGISTER, walk,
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
assert_eq!(window.read_u32(endpoint, VENDOR_ID_REGISTER) & 0xffff, 0x1af4);

// The walk yields the bridge and stops at its secondary bus, 0.
let found: Vec<_> = walk(&window, SegmentGroup::ZERO, 0, 2)
    .unwrap()
    .collect();
assert_eq!(found.len(), 1);
assert_eq!(found[0].bus_device_function(), bridge);
assert_eq!(found[0].bridge().unwrap().secondary(), 0);

// The caller assigns the numbers the platform would: primary 0, secondary and
// subordinate 1.
window.write_u32(bridge, BUS_NUMBERS_REGISTER, 0 | (1 << 8) | (1 << 16));

// Now the walk crosses the bridge and finds the endpoint.
let found: Vec<_> = walk(&window, SegmentGroup::ZERO, 0, 2)
    .unwrap()
    .collect();
assert_eq!(found.len(), 2);
assert!(found.iter().any(|f| f.bus_device_function() == endpoint));
# }
```

The crate sizes base address registers by the all-ones probe, restores the original, and never
programs or assigns a base address. It decodes a bridge's I/O, memory and prefetchable memory
windows, and sizes and decodes the expansion ROM base address register, read-only. No setter exists
for a bridge window or expansion ROM address; the caller programs either. A caller relocating a
window on a machine whose firmware prepared nothing writes the assignment: a free, properly aligned
range in every bridge window in front of the function. The planned allocator crate,
[partsfoundry/pci_configuration_space#61](https://github.com/partsfoundry/pci_configuration_space/issues/61),
will own PCI bus resource allocation (windows, bus numbers, bridge windows); this crate is its
register layer.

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

`cargo kani` runs the twenty-two harnesses one after another in about two minutes; the slowest takes about
one of them. The harnesses are all in the `verification` module, and `cargo kani list` shows them:

- `enhanced_configuration_access_mechanism_offset_stays_inside_the_window`
- `the_constructor_admits_exactly_the_numbers_that_fit`
- `a_walk_of_another_segment_group_is_refused`
- `the_interrupt_pin_register_is_read_as_a_pin_or_refused`
- `the_swizzle_is_a_rotation_of_the_four_pins`
- `read_base_address_registers_is_total_for_any_device`
- `one_slot_reads_as_the_iterator_reads_it`
- `a_base_address_register_size_is_where_the_writable_bits_begin`
- `the_capability_walk_terminates_on_any_device`
- `one_extended_capability_step_keeps_the_walk_inside_its_space`
- `the_message_signaled_interrupt_extended_walk_terminates_and_bounds_its_table_size`
- `a_decoded_message_signaled_interrupt_extended_capability_names_one_of_the_six_base_address_registers`
- `the_message_signaled_interrupt_walk_terminates_on_any_device`
- `the_bus_queue_stays_inside_its_array_on_any_firmware`
- `a_fresh_bus_queue_holds_the_root_and_nothing_else`
- `a_narrow_read_is_its_bytes_of_the_double_word`
- `a_narrow_write_changes_its_own_bytes_alone`
- `a_route_is_the_composed_swizzles_below_the_root_bus`
- `the_register_constructor_admits_exactly_the_aligned_offsets_inside_the_space`
- `programming_one_table_entry_writes_four_dwords_and_leaves_it_masked`
- `a_refused_table_entry_writes_nothing`
- `masking_one_table_entry_writes_only_its_control_double_word`

Name one as `verification::<name>` with `--harness`. To run harnesses in parallel, Kani wants both flags,
`cargo kani -j 3 --output-format=terse`, and refuses `-j` alone. A passing run ends:

```text
Complete - 22 successfully verified harnesses, 0 failures, 22 total.
```

Above that line it also prints two warnings, `use of an unstable feature` and `Found the following unsupported
constructs`, and a few checks counted as unreachable. None of those is a failure; each harness's
own verdict is its `VERIFICATION:- SUCCESSFUL` line.

To watch a proof fail, apply its falsification patch, run that harness alone, then undo the patch:

```sh
git apply falsifications/verification.enhanced_configuration_access_mechanism_offset_stays_inside_the_window.patch
cargo kani --harness verification::enhanced_configuration_access_mechanism_offset_stays_inside_the_window --exact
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

- `ClassCode` names the class and subclass only. The programming interface byte below the
  subclass picks the interface the function speaks, and no type here reads it: the variant keeps
  the class and subclass, and `Function::class_code()` carries the whole dword.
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
- The crate decodes bridge windows and sizes the expansion ROM base address register read-only;
  it programs or assigns neither a bridge window nor an expansion ROM address.
- A bridge that lacks the optional I/O or prefetchable memory window reads zeros in that window's
  base and limit registers. `bridge_io_window` answers an open window at 0 with limit `0xfff`, and
  `bridge_prefetchable_memory_window` one at 0 with limit `0xf_ffff`. Reads cannot tell a missing
  window from one programmed at 0; FreeBSD's `pcib_probe_windows` and Linux's
  `pci_read_bridge_windows` use a write probe, which this read-only crate leaves to the caller.
- The one-register helpers, `header_type`, `is_multifunction`, `command`, `write_command`,
  `interrupt_pin`, `bridge_buses`, `bridge_io_window`, `bridge_memory_window` and
  `bridge_prefetchable_memory_window`, do not compare the segment group of the address they are
  given with the one the access serves. They answer a value or their own refusal rather than
  `SegmentGroupError`. The walks refuse, and a caller that keeps an address beside a window of its
  own compares `BusDeviceFunction::segment_group` with `ConfigurationAccess::segment_group`.
- `walk` scans the buses behind one root bus through one ECAM window. A machine whose firmware
  describes several host bridges, each with its own root bus or its own window, needs one walk per
  root bus, each through its own window's access and ceiling, and one walk per segment group.
  `walk` refuses a segment group its access does not serve, so a caller that walks several
  segment groups gives each one an access of its own.
- The crate does not decode the Mask Bits and Pending Bits registers of a Message Signaled
  Interrupt (MSI) capability; it programs MSI-X table entries, not MSI vector masks.
- The caller owns the sequence around table programming. An entry that arrives armed before
  `program_entry` can deliver on its old contents until the first write masks it, so the caller sets
  `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK` before programming the table and clears it only after programming every
  entry.
- `ConfigurationAccess`'s methods take `&self`, so a caller shares one window across contexts and
  keeps the ordering between them itself. The crate cannot prove two reads never overlap.

## How it differs from other crates

`pci_types` 0.10.1, `virtio-drivers` 0.14.0, `pcie` 0.7.1, `pci-info` 0.5.3, `pcics` 0.3.2,
`pci-driver` 0.1.4, `axdriver_pci` 0.2.0, `ez_pci` 1.2.0, `polished_pci` 0.2.2, `tinypci` 0.1.0,
`pci` 0.0.1 and `acpi` 7.0.0-pre2 are the crates this one differs from, each read at the version
named.
[`docs/how-it-differs.md`](https://github.com/partsfoundry/pci_configuration_space/blob/main/docs/how-it-differs.md)
says where each one stops.

The versions named here are the ones read, on the dates in
[`docs/compared-crates.toml`](https://github.com/partsfoundry/pci_configuration_space/blob/main/docs/compared-crates.toml).

## Minimum Rust version

Rust 1.88.

## License

Licensed under either of MIT (LICENSE-MIT) or Apache-2.0 (LICENSE-APACHE), at your option.
