# pci_configuration_space

[![check](https://github.com/partsfoundry/pci_configuration_space/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/partsfoundry/pci_configuration_space/actions/workflows/ci.yml?query=branch%3Amain)
[![proofs](https://github.com/partsfoundry/pci_configuration_space/actions/workflows/proofs.yml/badge.svg?branch=main)](https://github.com/partsfoundry/pci_configuration_space/actions/workflows/proofs.yml?query=branch%3Amain)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/partsfoundry/pci_configuration_space#license)
[![minimum Rust version](https://img.shields.io/badge/rust-1.88%2B-blue.svg)](https://github.com/partsfoundry/pci_configuration_space/blob/main/Cargo.toml)

Decoding for Peripheral Component Interconnect (PCI) and PCI Express configuration space. The crate addresses a function in the enhanced configuration
access mechanism (ECAM) window. It does no memory-mapped input or output. It walks a machine's buses for functions (following PCI-to-PCI
bridges), sizes a function's base address registers (BAR), and decodes its capability lists. Those
lists hold Message Signaled Interrupts (MSI), MSI-X and the virtio PCI vendor capabilities. The
crate reads and writes through closures on `(BusDeviceFunction, offset)`, so a kernel passes
volatile accessors into the mapped window and a test passes an array. `no_std`, no dependencies,
`forbid(unsafe_code)`.

Treat a device as untrusted input. Every function here is total: a device that answers every read with
arbitrary bytes leaves the caller with a bounded, well-formed answer or `None`. A capability list
is a linked list the device supplies, so each walk stops after 64 entries; the bus walk visits
each bus at most once, so a bridge that names its own bus or a loop terminates.

## EXAMPLES

```rust
use pci_configuration_space::{BusDeviceFunction, VENDOR_ID_REGISTER, VIRTUAL_IO_VENDOR, enumerate};

// A configuration space with exactly one function: a modern virtio block device at 00:01.0.
// Every other slot reads 0xffff, the bus's way of saying nobody is home.
let mut read32 = |bus_device_function: BusDeviceFunction, offset: u64| -> u32 {
    if bus_device_function == (BusDeviceFunction { bus: 0, device: 1, function: 0 }) && offset == VENDOR_ID_REGISTER {
        (0x1042 << 16) | VIRTUAL_IO_VENDOR as u32
    } else if offset == VENDOR_ID_REGISTER {
        0xffff_ffff
    } else {
        0
    }
};

let mut found = Vec::new();
enumerate(1, &mut read32, &mut |bus_device_function, vendor, device| found.push((bus_device_function, vendor, device)));
assert_eq!(found.len(), 1);
assert_eq!(found[0].0.ecam_offset(), 1 << 15);
```

## What is proven

Ten Kani harnesses (`cargo kani`) cover every input.

- The ECAM offset stays inside the 256-bus window.
- `intx_interrupt_number` is total.
- `read_bars` is total, and every register it returns has a power-of-two size and an end that does
  not overflow.
- A size is exactly the boundary between the bits a device ignores and the bits it decodes.
- The three capability walks terminate on any device, and the shared walk visits at most 64
  entries. An MSI-X table size is in `1..=2048`.
- The bus queue never runs past its array on any sequence of bridges.
- The ranges parse is total.

Each harness has a patch under `falsifications/` that makes it fail. Literals bound the scan loops
of `walk` over 256 buses, and the proofs do not cover them. A harness of `walk` on a two-bus machine
ran over twelve CPU-minutes without finishing, so the crate does not keep it.

## What it decodes

- `BusDeviceFunction`: bus, device and function, with `ecam_offset` (4 KiB per function, `bus:8 | device:5 |
  function:3 | offset:12`) and `requester_id`. The requester
  identifier is 16 bits wide, a function stamps it on its memory transactions, and an input and
  output memory management unit keys a device by it. The
  crate masks a device or function number wider than its field, so it never names another page.
- `walk` and `enumerate`: every function reachable from bus 0, with its ids, class code, header
  type, and for a bridge the bus numbers behind it. A caller states the bus number it can read, and
  `walk` reports a bridge naming a bus at or above it without entering it.
- `bridge_buses`: the primary, secondary and subordinate bus numbers of one bridge's header.
- `read_bars`: the memory base address registers of a header, sized by the write-all-ones probe and
  restored afterwards. A register whose writable bits are not contiguous, whose base plus size
  overflows, or whose 64-bit upper half would fall outside the header yields a
  `BarRefusal` rather than a size.
- `virtual_io_capabilities`, `msi_capability`, `msix_capability`: the capability list, decoded.
- `intx_interrupt_number`: the legacy interrupt swizzle of QEMU's `virt` boards.
- `memory_window_32_bit`: the 32-bit non-prefetchable window from a PCI host bridge's `ranges`
  property.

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

`cargo kani` runs the ten harnesses one after another in about two minutes; the slowest takes about
one of them. The harnesses are all in the `verification` module, and `cargo kani list` shows them:

- `ecam_offset_stays_inside_the_window`
- `intx_interrupt_number_is_total_and_bounded`
- `read_bars_is_total_for_any_device`
- `a_bar_size_is_where_the_writable_bits_begin`
- `the_capability_walk_terminates_on_any_device`
- `the_msix_walk_terminates_and_bounds_its_table_size`
- `the_message_signaled_interrupt_walk_terminates_on_any_device`
- `the_bus_queue_stays_inside_its_array_on_any_firmware`
- `a_fresh_bus_queue_holds_the_root_and_nothing_else`
- `the_ranges_parse_is_total`

Name one as `verification::<name>` with `--harness`. To run harnesses in parallel, Kani wants both flags,
`cargo kani -j 3 --output-format=terse`, and refuses `-j` alone. A passing run ends:

```text
Complete - 10 successfully verified harnesses, 0 failures, 10 total.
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

Two fuzz targets live in `fuzz/`, a workspace of its own run with `cargo-fuzz` on the `nightly`
toolchain. The crate pins no date: CI installs the latest `nightly` with
`rustup toolchain install nightly --profile minimal`, and so should you. `pci_configuration_space_walks` drives the walks and the BAR probe with arbitrary
device answers, and `pci_configuration_space_memory_window` parses arbitrary `ranges` bytes.

```sh
cargo install cargo-fuzz
cd fuzz && cargo +nightly fuzz run pci_configuration_space_walks -- -max_total_time=60
```

## BUGS

- The crate decodes only memory base address registers. It skips an input and output BAR, which
  x86 legacy devices carry.
- `intx_interrupt_number` is the swizzle of a function directly on bus 0. A function behind a
  bridge has its pin rotated by each bridge first, which this crate does not do; a board with
  its own routing needs the device tree's `interrupt-map`.
- The crate does not size or assign a bridge's own windows.

## Minimum Rust version

Rust 1.88.

## License

Licensed under either of MIT (LICENSE-MIT) or Apache-2.0 (LICENSE-APACHE), at your option.
