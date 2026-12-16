# Changelog

Dates are UTC. One line per release, what changed and why, so a reader of the diff has the
sentence beside it.

## Unreleased

- `MsixCapability::program_entry` and `MsixCapability::set_entry_masked` let a caller write and mask
  a Message Signaled Interrupts (MSI) extended (MSI-X) vector table entry without writing the four
  dwords by hand. `program_entry` writes the
  entry control dword with `MSIX_ENTRY_MASKED` at offset 12 first, then the message address low and
  high dwords and the message data; `set_entry_masked` writes the control dword alone. Both take a
  `Bar` and a caller-implemented `MsixTableAccess` window, refuse an I/O-space register, an index
  past the table count or an entry past the register's size with `MsixProgrammingError`, and run
  all three checks before any write. `MsixTableAccess` takes `&mut self` for a write-only table
  window; `ConfigurationAccess` keeps `&mut self` until issue #48's `&self` receiver lands in
  0.3.0. Provisional names: `MsixTableAccess`, `MsixProgrammingError` and its three variants,
  `MsixCapability::program_entry` and `MsixCapability::set_entry_masked`.
- `ClassCode` is the specification's class code table: a variant for each class and subclass that
  the Peripheral Component Interconnect (PCI) Code and ID Assignment Specification publishes, 121
  in all, named in its own words. Each variant carries the specification's words in its
  documentation and `#[doc(alias)]`. The `BaseClass` enum and `ClassCode::base_class` answer the
  base class in one comparison, so a driver asks
  `class.base_class() == BaseClass::MassStorageController` for storage.
- The table comes from `pci.ids` (version 2026.12.14, read 2026-12-16 UTC) in `class_codes.tsv`,
  and `cargo test` compares the two in both directions and names the entry that differs.
  `Function::class_code` reads a function's class as a `ClassCode`, and `Function::class` keeps
  its raw dword. Provisional names: `ClassCode`, `BaseClass`, `class_code`, `base_class`,
  `specification_name`, and the 121 variants.

## 0.2.0 - 2026-12-15

- **Breaking:** `BusDeviceFunction` carries a segment group, so an address names the enhanced
  configuration access mechanism (ECAM) window it belongs to. A machine with more than one window numbers each window's buses from zero. Two
  functions that agree on the other three fields then share an ECAM offset and a requester
  identifier, so the segment group is the only thing that tells them apart. `BusDeviceFunction::new`
  keeps its three arguments and answers segment group 0, the single-window machine's constructor;
  `BusDeviceFunction::in_segment` names another segment group and `BusDeviceFunction::segment`
  answers it. A function in segment group 0 prints as before, `00:01.0`, and one in another leads
  with the four-digit domain, `0001:00:01.0`, as `lspci -D` prints it.
- **Breaking:** the crate refuses a read of an address in a segment group its access does not
  serve, rather than forwarding it, and the refusal names both segment groups.
  `ConfigurationAccess` says which
  window it is through `segment_group`, defaulted to segment group 0, so an implementation for a
  single-window machine compiles and behaves as it did. Every walk refuses before it reads: `walk`,
  `read_bars`, `read_bar`, `capability_entries`, `extended_capability_entries` and `msi_capability`
  answer a `Result` for it, and `BarError` and `MsixCapabilityError` gain a `NotServed` variant.
  `read_bars`, `capability_entries`, `extended_capability_entries` and `msi_capability` now answer
  the refusal instead of an iterator or an `Option`, so a single-window caller adds one `unwrap`.
- The one-register helpers, `header_type`, `is_multifunction`, `command`, `write_command`,
  `interrupt_pin` and `bridge_buses`, still answer a value and do not compare the segment group,
  because they have no error to answer with. The refusal sits at the walks, and a caller that needs
  it on one register compares `BusDeviceFunction::segment` with
  `ConfigurationAccess::segment_group`. The README's BUGS section says so.
- A Kani harness proves the refusal, its own falsification patch removes the comparison to show the
  harness fails, and the tests gain a multi-segment case for each of the three walks.
- Names new in this release, provisional until this crate's names round rules on them:
  `SegmentGroup` with `ZERO`, `new` and `get`, `BusDeviceFunction::in_segment`,
  `BusDeviceFunction::segment`, `ConfigurationAccess::segment_group`, `SegmentGroupError` with its
  `NotServed` variant, `BarError::NotServed`, `MsixCapabilityError::NotServed`, and
  `SimulatedConfigurationSpace::set_segment_group`.

### To migrate from 0.1

Nothing here renames or removes an item. Every item keeps its name, and these keep their shape:

- `BusDeviceFunction::new(bus, device, function)` compiles unchanged and means segment group 0.
  Its answer is still a `Result`, and `Display` still prints `00:01.0` for segment group 0.
- `ConfigurationAccess` implementations compile unchanged. An implementation whose window is a
  segment group other than 0 overrides `segment_group`; one that serves several windows gives each
  window an access of its own.
- `read_bar`, `msix_capability` and `interrupt_pin` keep their signatures, and `BarError` and
  `MsixCapabilityError` gain a variant, which their `#[non_exhaustive]` already allowed.

These calls grow one argument or one `?`, and the compiler names each site:

- `walk(&mut access, root_bus, ceiling)` becomes
  `walk(&mut access, segment, root_bus, ceiling)?`. The single-window caller passes
  `SegmentGroup::ZERO`, and `.unwrap()` stands where the call is not already fallible.
- `read_bars(function, &mut access)` becomes `read_bars(function, &mut access)?`.
- `capability_entries(function, &mut access)` and `extended_capability_entries(function, &mut
  access)` become the same call with `?`.
- `msi_capability(function, &mut access)` answers `Result<Option<MsiCapability>, SegmentGroupError>`
  where it answered `Option<MsiCapability>`, so `.unwrap()` gives back the old answer on a
  single-window machine and `.unwrap().unwrap()` gives the capability.

## 0.1.0

- First release. Decoding for Peripheral Component Interconnect (PCI) and PCI Express configuration
  space: the enhanced configuration access mechanism (ECAM) address of a function, bus walks that
  follow bridges, and base address register (BAR) sizing. It also decodes capability lists,
  message-signaled interrupts and the interrupt pin route to the host bridge. `no_std`, no
  dependency, no allocation, and `#![forbid(unsafe_code)]`.
- Every walk is bounded: 64 capability entries, 480 extended capability entries, and a bus visited
  at most once, so a device that answers arbitrary bytes gets a total answer and never a loop. The
  Kani harnesses prove those bounds, and each carries a falsification patch under
  `falsifications/`.
- The `simulator` feature, off by default, exports `SimulatedConfigurationSpace` for a caller's
  tests, with a builder for endpoints, bridges, base address registers and both capability lists.
- The two sections below record the pre-release work of `0.1.0-pre.2` and `0.1.0-pre.1`, neither of
  which was published.

## 0.1.0-pre.2

- `MsiCapability::message_address_high` names the Message Upper Address register of a 64-bit
  Message Signaled Interrupt (MSI) capability, and answers `None` for a 32-bit one. A caller that
  writes a message address no longer computes the offset between the low address and the data.
  FreeBSD's `PCIR_MSI_ADDR_HIGH` and OpenBSD's `PCI_MSI_MAU32` (`pcireg.h`) name it. The
  name is provisional.
- `extended_capability_entries` walks the extended capability list that starts at `0x100` of a Peripheral Component Interconnect (PCI)
  Express function, and yields an `ExtendedCapabilityEntry` (offset, identifier, version, first dword)
  for every entry, the way `capability_entries` does for the conventional list. A function without
  the PCI Express capability yields nothing, as in OpenBSD's `pci_get_ext_capability`
  (`sys/dev/pci/pci.c`). The walk adds a bound OpenBSD's lacks: 480 entries, and a next pointer
  below `0x100` ends it. Provisional names: `extended_capability_entries`,
  `ExtendedCapabilityEntries` and `ExtendedCapabilityEntry`.
- The `simulator` feature, off by default, exports `SimulatedConfigurationSpace`, a configuration
  space for a caller's tests, with a builder for endpoints, bridges, memory base address registers
  and both capability lists. It links `std`. Provisional names: the feature, the type and its
  methods.

## 0.1.0-pre.1

- First version.
- `walk` returns an iterator that holds the access and starts at a root bus the caller names, so a
  caller that stops at the function it wants reads nothing past it, and a second host bridge is
  one more walk. `enumerate` is gone: `walk(...).map(...)` answers the ids. OpenBSD's
  `pci_enumerate_bus` (`sys/dev/pci/pci.c`) stops a scan through a callback's return value; Rust
  has iterators, so the caller stops by not asking for the next function.
- `walk` enters a bridge only when its secondary bus is above the bridge's own, so a misnumbered
  bridge cannot lead a walk from one root bus into another part of the tree.
- `walk` reads device 0 alone on a bus behind a Peripheral Component Interconnect (PCI) Express root
  port, switch downstream port or PCI-to-PCI-Express bridge, unless Alternative Routing-ID
  Interpretation forwarding is on at the port. A port that forwards every device
  number made one device appear 32 times. OpenBSD's `pci_enumerate_bus` and NetBSD's
  `pci_enumerate_bus1` (`sys/dev/pci/pci.c`) have the same rule.
- `read_bar` reads and sizes one base address register (BAR) slot, and `read_bars` returns an iterator
  over a header's slots. Each answers a `Result<BarSlot, BarError>`, so a refusal sits in its own
  slot instead of going to a closure, and a slot says whether it is a sized `Bar`, the upper half
  of the BAR before it, or unimplemented. `BarError::SlotOutOfRange` refuses a slot the header
  lacks. OpenBSD's `pci_mapreg_info` (`sys/dev/pci/pci_map.c`) sizes one register, and
  `pci_probe_device` (`sys/dev/pci/pci.c`) loops over all of them.
- `Function::vendor` and `Function::device` are `vendor_id` and `device_id`, and
  `MsiCapability::data` is `message_data_register`, so each name says what it answers: an
  identifier, and the offset of a register rather than the data it holds.
- Sizing a base address register clears the command register's memory and input and output
  decoding bits for the probe and restores the word after it, and writes nothing to the command
  register when decoding is already off. OpenBSD's `obsd_pci_mem_find` and Linux's
  `__pci_read_base` do the same, so a function that firmware left enabled never decodes the
  all-ones value. `COMMAND_INPUT_OUTPUT_SPACE_ENABLE` names bit 0.
- `capability_entries` yields every entry of a function's capability list, with its offset,
  identifier and first dword, under the same 64-entry bound as the decoded walks. The name is
  provisional.
- `BusDeviceFunction` implements `Display` (`00:01.0`), `Hash`, `PartialOrd` and `Ord`, and the
  functions that answer a value are `#[must_use]`.
- The package lists its files (`include`) and names its documentation, so it no longer ships the
  repository's own configuration, and the capability, base address register and bridge functions
  have examples.
- Every configuration register is a `Register<T>`, whose type carries its width: `u8`, `u16` or
  `u32`, and no other. Its offset sits aligned inside the 4 KiB that the enhanced configuration
  access mechanism (ECAM) gives a function. So `read32(function, INTERRUPT_PIN_REGISTER)` does
  not compile, and neither does a constant with a misaligned offset.
- `Register::try_new` and `CapabilityEntry::register` answer a `RegisterError` for an offset
  computed at run time. `read` and `write` access any register through the method of its width.
- `ConfigurationAccess` requires `read32` and `write32` over `Register<u32>`. It derives
  `read16`, `write16`, `read8` and `write8` from them by shifting and by read-modify-write, and a
  host with native narrow access overrides them.
- FreeBSD's `pci_read_config(dev, reg, width)` takes the width at run time. OpenBSD's `pcireg.h`
  leaves it to the caller. Here it is a type, as `tock-registers` and `safe-mmio` type
  memory-mapped registers.
- `HEADER_TYPE_REGISTER` and `INTERRUPT_PIN_REGISTER` name the two header bytes.
  `COMMAND_REGISTER` is a word and `CAPABILITIES_POINTER_REGISTER` a byte.
- `MsiCapability` and `MsixCapability` gain `message_control_register`. `message_address_low` and
  `message_data_register` return registers, the data register a word as FreeBSD and Linux write
  it.
- `InterruptPin::route_to_host_bridge` composes the swizzle over the chain of functions from a
  device up to the root bus, which the caller supplies as an iterator, and answers the pin and
  the slot at the host bridge. The board's map from those to an interrupt number stays with the
  caller. OpenBSD's `pci_probe_device` (`sys/dev/pci/pci.c`) sums the device numbers below the
  root bus into `pa_intrswiz`; Linux's `pci_common_swizzle` walks the same route.
- The new names are provisional, for a later names round: `Register`, `RegisterWidth`,
  `RegisterError` and its variants, `Register::new`, `Register::try_new`, `Register::offset`,
  `read`, `write`, `read32`, `write32`, `read16`, `write16`, `read8`, `write8`,
  `CapabilityEntry::register`, `message_control_register`, `HEADER_TYPE_REGISTER`,
  `INTERRUPT_PIN_REGISTER` and `InterruptPin::route_to_host_bridge`.
- Every virtio item leaves: `virtual_io_capabilities`, `VirtualIoCapability` and the four
  `VIRTUAL_IO_CAPABILITY_` constants. A caller that decodes the virtio vendor capabilities reads
  them from `capability_entries`, which yields each entry's offset, identifier and first dword,
  and reads the rest through the access. The virtio specification defines the structures, and
  the virtio drivers are where they belong.

## BUGS

- The template's lag check guards the CI pin, not this file; a change that matters to a user of
  the crate belongs in a release line here.
