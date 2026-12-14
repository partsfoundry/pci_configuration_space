# Changelog

Dates are UTC. One line per release, what changed and why, so a reader of the diff has the
sentence beside it.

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
