# Stranger run, 2026-12-01

The first run of this repository's stranger test, on version 0.1.0 before any tag. This page
records what the stranger did and what it found. The same pull request makes the README and
rustdoc fixes it calls for.

## How it was run

- A fresh agent session, model Opus. Its instructions said that any project-instruction or memory
  text in its context concerned other projects and that it should ignore that text.
- Its working directory held one entry, a fresh clone of `main` from GitHub at `2eb2a64`. Its
  instructions confined it to that directory, and forbade reading anything outside it or looking
  through git history.
- The operator withheld the answer key by deleting `docs/stranger-test.md` and committing the
  deletion in the clone.
- Its guides were the README and the rustdoc (from `cargo doc`), and it had to report as a finding
  every other file it read.
- Task text, in short: get the crate building and its tests and proofs passing from the README,
  try one falsification patch and the minimum Rust version; then, in a separate crate with a path
  dependency on the clone, write a program that uses the crate as its documentation suggests and
  tries the refusals it describes; then write up what the crate is. The task asked it to say
  whenever it guessed and to write down every question it would have asked a person.
- Every cargo command ran under a 12 GiB memory cap, 16 GiB for Kani. The session ran for about
  four minutes.

## Result

| Measure | Outcome |
|---|---|
| Build | passed, `cargo build`, no warnings |
| Bare-metal builds | passed, `cargo build --lib` for `x86_64-unknown-none`, `aarch64-unknown-none-softfloat` and `riscv64imac-unknown-none-elf`; the targets were already installed |
| Tests | passed: 41 unit tests and 2 documentation tests |
| Documentation | `cargo doc --no-deps` passed, no warnings |
| Proofs | passed: `Complete - 10 successfully verified harnesses, 0 failures, 10 total.`, 59 seconds at `cargo kani -j 3 --output-format=terse`; the slowest harness took 56.5 seconds |
| A falsification patch | `ecam_offset_stays_inside_the_window`, applied with `git apply`, failed its harness at `bus_device_function.ecam_offset() + 0xfff < 0x1000_0000`; reverted |
| Minimum Rust version | 1.88 builds and passes the tests; 1.87 refuses with `requires rustc 1.88`, and with `--ignore-rust-version` fails on the unstable `slice_as_chunks` |
| Its own program | compiled and ran against a simulated configuration space: a walk over two buses through a bridge, a bridge naming a bus past the ceiling and one naming its own bus, every `BarRefusal` variant, 32-bit and 64-bit base address register (BAR) sizing with the registers restored, the message-signaled interrupt (MSI), MSI-X and virtio capabilities, a self-pointing capability list, Enhanced Configuration Access Mechanism (ECAM) offsets at the edges and the `ranges` parse |
| Files read beyond README and rustdoc | one falsification patch, read to find its harness's name |
| Installed by the stranger | nothing: Kani 0.68.0 with its model checker, the C Bounded Model Checker (CBMC) 6.11.0, and the bare-metal targets were already present, so the run did not test the Kani install path |

## Verdict

The test passes. The stranger reached a passing build, tests, documentation, all ten proofs and a
falsification without opening a source file, and its own program behaved as the documentation
says. It found no false claim in the README.

## Findings, and what this pull request does with each

README omissions, each fixed in the new "Building, testing and proving" section:

1. No command applies a falsification patch, runs one harness or reverts the patch.
2. No proof time, and no word that Kani refuses `cargo kani -j N` without
   `--output-format=terse`.
3. The bare-metal build line does not say `rustup target add` comes first.
4. `fuzz/` exists and the README never mentions it.
5. "What it decodes" leaves out `bridge_buses`. Added.
6. The README gives no Kani install command and no way to check the minimum Rust version. Both
   added. The stranger also noted that `no dependencies` and `forbid(unsafe_code)` cannot be
   checked from the README and rustdoc alone; that stays as written, since `Cargo.toml` and the
   source show both.

Rustdoc gaps, each fixed in `src/lib.rs`:

7. `intx_interrupt_number` documented the formula only for pins 1 to 4. Its doc now states what
   pin 0, a pin above 4 and a `base` near `u32::MAX` return.
8. The doc of `requester_id` describes 16 bits, and it returns `u32`. The doc now says the value always
   fits in 16 bits.
9. `MsiTarget` is public, and no function takes or returns it. Its doc now says so and how a
   caller uses it.
10. `BarRefusal::NoWritableBits` said "no address bit is writable" without saying what an
    unimplemented slot is. It and `read_bars` now say which register reads give `None`, which give
    `NoWritableBits` and which give `MaskNotContiguous`.
11. The MSI-X paragraph "The deciding property ... is not the count" never named the deciding
    property. It now does.
12. `VIRTUAL_IO_TYPE_NETWORK` carried the description of the whole group and the words "Network
    device." It now says which type it is.
13. `walk` did not say what a `ceiling` of 0 or above 256 does. It now does.

Open, for the maintainers, since each changes the interface:

14. `BusDeviceFunction` derives neither `Hash` nor `Ord`, so the stranger could not key a map or
    sort a census by it.
15. `requester_id` returns `u32` for a 16-bit value.
16. `MsiTarget` is public with no function that takes or returns it.
17. `intx_interrupt_number` answers pin 0, which means "no interrupt", with `base` rather than
    refusing it.

## Questions, from its write-up

1. How do I apply a falsification patch and run only its harness: `git apply` and
   `cargo kani --harness verification::<name>`?
2. What should `intx_interrupt_number` return for pin 0 (no interrupt) or a pin above 4, and is
   saturating at `u32::MAX` intended?
3. Who is meant to construct `MsiTarget`, and is there a function that writes it into an MSI-X
   entry?
4. Could `BusDeviceFunction` derive `Hash`, `PartialOrd` and `Ord`, so callers can key maps and sort
   a census by it?
5. What does `walk` do with `ceiling` 0 or a ceiling above 256?
6. Is the `fuzz/` directory supported, and how is it run?

## What the stranger said the crate is

A small `no_std` library with no dependencies and no `unsafe` that holds the decoding logic for Peripheral Component Interconnect (PCI)
and PCI Express configuration space and never touches hardware itself: every access goes through
caller-supplied `read32` and `write32` closures. It computes ECAM offsets and requester ids, walks
the buses from bus 0 through PCI-to-PCI bridges, sizes memory base address registers and refuses malformed ones,
finds the MSI, MSI-X and virtio capabilities, computes QEMU `virt`'s interrupt-pin swizzle and
reads the 32-bit memory window from a host bridge's `ranges`. It treats a device as untrusted
input, and ten Kani proofs, each paired with a patch that breaks it, back the main claims. It is
for someone writing a kernel, a hypervisor or firmware who needs to find and set up PCI devices,
especially virtio, Non-Volatile Memory Express (NVMe) and xHCI on QEMU's `virt` boards, and wants that logic testable on a host.
