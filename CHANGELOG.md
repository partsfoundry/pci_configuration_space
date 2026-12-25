# Changelog

Dates are UTC. One line per release, what changed and why, so a reader of the diff has the
sentence beside it.

## 0.2.0-pre.1

This section is the whole change from 0.1.0 to 0.2.0. The release is breaking: it renames much of
the public interface, takes `&self` in the access trait and gives an address its segment group. No
renamed item leaves a deprecated alias behind. Each renamed type, function, method, variant and
constant carries its 0.1.0 name as a `#[doc(alias)]`, so a documentation search for the old name
finds the new one.

### Breaking changes

- `ConfigurationAccess`'s six accessors take `&self`, and every function, iterator and method
  generic over `A: ConfigurationAccess` takes `&A`. One shared window can serve several readers, and
  each implementation carries the interior mutability its writes need. The crate gives up the proof
  that two reads never overlap: a caller may hold one window from two contexts, and keeps the
  ordering between them. A call site still needs no `unsafe`.
- `BusDeviceFunction` carries a segment group, so an address names the enhanced configuration access
  mechanism (ECAM) window it belongs to. `BusDeviceFunction::new` keeps its three arguments and
  answers segment group 0. A function in another group prints its four-digit domain first,
  `0001:00:01.0`, as `lspci -D` does.
- `ConfigurationAccess::segment_group` says which window an access is, and its default is segment
  group 0. Every walk refuses an address in a group its access does not serve, before it reads.
  `walk` takes the segment group as its second argument. `walk`, `read_base_address_registers`,
  `capability_entries`, `extended_capability_entries` and `message_signaled_interrupt_capability`
  answer a `Result` where 0.1.0 answered the value itself. `BaseAddressRegisterError` and
  `MessageSignaledInterruptExtendedCapabilityError` gain a `NotServed` variant.
- The one-register helpers, such as `header_type`, `command` and `interrupt_pin`, do not compare the
  segment group. The README's BUGS section lists them.
- The base address register (BAR) accessor for the assigned address says bus address. A host bridge
  may translate that address to a different processor physical address.
- The names below change. An acronym that only a driver author meets is spelled out, and an accessor
  names its width as the Rust type it moves.

| 0.1.0 | 0.2.0 |
|---|---|
| `ConfigurationAccess::read32`, `read16`, `read8` | `read_u32`, `read_u16`, `read_u8` |
| `ConfigurationAccess::write32`, `write16`, `write8` | `write_u32`, `write_u16`, `write_u8` |
| `BusDeviceFunction::ecam_offset` | `enhanced_configuration_access_mechanism_offset` |
| `Function::class` | `class_code` |
| `CapabilityEntry::first_dword`, `ExtendedCapabilityEntry::first_dword` | `header` |
| `BAR0_REGISTER` | `BASE_ADDRESS_REGISTER_0` |
| `COMMAND_INPUT_OUTPUT_SPACE_ENABLE` | `COMMAND_IO_SPACE_ENABLE` |
| `read_bar`, `read_bars` | `read_base_address_register`, `read_base_address_registers` |
| `Bar`, `Bars` | `BaseAddressRegister`, `BaseAddressRegisters` |
| `Bar::base_physical_address` | `BaseAddressRegister::base_bus_address` |
| `BarSlot`, `BarSlot::Bar` | `BaseAddressRegisterSlot`, `BaseAddressRegisterSlot::Sized` |
| `BarSpace`, `BarSpace::InputOutput` | `BaseAddressRegisterSpace`, `BaseAddressRegisterSpace::Io` |
| `BarError` | `BaseAddressRegisterError` |
| `msi_capability`, `MsiCapability` | `message_signaled_interrupt_capability`, `MessageSignaledInterruptCapability` |
| `CAPABILITY_ID_MSI` | `CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT` |
| `MSI_ENABLE`, `MSI_64_BIT` | `MESSAGE_SIGNALED_INTERRUPT_ENABLE`, `MESSAGE_SIGNALED_INTERRUPT_64_BIT` |
| `msix_capability`, `MsixCapability` | `message_signaled_interrupt_extended_capability`, `MessageSignaledInterruptExtendedCapability` |
| `CAPABILITY_ID_MSIX` | `CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT_EXTENDED` |
| `MSIX_ENABLE` | `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENABLE` |
| `MSIX_FUNCTION_MASK` | `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK` |
| `MSIX_ENTRY_BYTES` | `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES` |
| `MSIX_ENTRY_MASKED` | `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED` |
| `MsixCapability::table_entries` | `table_entry_count` |
| `MsixCapability::table_bar` | `table_base_address_register_index` |
| `MsixCapability::pending_bit_array_bar` | `pending_bit_array_base_address_register_index` |
| `MsixCapabilityError` | `MessageSignaledInterruptExtendedCapabilityError` |
| `MsixCapabilityError::TableBarOutOfRange { bar }` | `TableBaseAddressRegisterOutOfRange { index }` |
| `MsixCapabilityError::PendingBitArrayBarOutOfRange { bar }` | `PendingBitArrayBaseAddressRegisterOutOfRange { index }` |
| `SimulatedConfigurationSpace::add_memory_bar_32`, `_64` | `add_memory_base_address_register_32`, `_64` |

### Added

- `ClassCode` is the class code table that the Peripheral Component Interconnect (PCI) Code and ID
  Assignment Specification publishes: a variant for each class and subclass, 121 in all, named in
  the specification's words. `Function::class_and_subclass` answers it, `BaseClass` and
  `ClassCode::base_class` answer the base class in one comparison, and `Function::class_code` keeps
  the raw 24-bit value. The table comes from `pci.ids` version 2026.12.14, in `class_codes.tsv`, and
  `cargo test` compares the two in both directions.
- `MessageSignaledInterruptExtendedCapability::program_entry` and `set_entry_masked` write and mask
  an entry of the vector table of extended Message Signaled Interrupt (MSI) support, MSI-X, through
  a table window the caller implements as `MessageSignaledInterruptExtendedTableAccess`. `program_entry` masks the
  entry before it writes the address and data, and leaves it masked. Both check the register's space, the entry index and
  the register's size before any write, and refuse with
  `MessageSignaledInterruptExtendedProgrammingError`.
- `bridge_io_window`, `bridge_memory_window` and `bridge_prefetchable_memory_window` decode a type-1
  bridge header's windows. Each answer carries a base and an inclusive limit bus address and says
  whether the window is closed. Constants name the registers behind them.
- `read_expansion_rom_base_address_register` sizes and decodes the expansion ROM base address
  register of a type-0 or type-1 header, and refuses any other layout with
  `BaseAddressRegisterError::UnsupportedHeaderType`. The probe restores the register and the command
  word.
- The crate assigns no bridge window and no expansion ROM address, and adds no setter for either. A
  caller that does writes the named registers through `write`.
- `SegmentGroup`, `SegmentGroupError`, `BusDeviceFunction::with_segment_group` and
  `SimulatedConfigurationSpace::set_segment_group` serve a machine with more than one window. A Kani
  harness proves the refusal, and its falsification patch shows that the harness can fail.

### To migrate from 0.1

1. Rename by the table above. The compiler names each site.
2. Change each `ConfigurationAccess` implementation's six methods to `&self`, and hold its state in a
   `Cell`, a `RefCell` or a lock where a write needs one. An implementation whose window is not
   segment group 0 overrides `segment_group`.
3. Change `&mut access` to `&access` at each call.
4. Change `walk(&mut access, root_bus, ceiling)` to
   `walk(&access, SegmentGroup::ZERO, root_bus, ceiling)?` on a machine with one window.
5. Add a `?` or a `match` to `read_base_address_registers`, `capability_entries`,
   `extended_capability_entries` and `message_signaled_interrupt_capability`. The refusal arises only
   when the address and the access name different segment groups.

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

- `MessageSignaledInterruptCapability::message_address_high` names the Message Upper Address register of a 64-bit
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
- `read_base_address_register` reads and sizes one base address register (BAR) slot, and `read_base_address_registers` returns an iterator
  over a header's slots. Each answers a `Result<BaseAddressRegisterSlot, BaseAddressRegisterError>`, so a refusal sits in its own
  slot instead of going to a closure, and a slot says whether it is a sized `BaseAddressRegister`, the upper half
  of the BAR before it, or unimplemented. `BaseAddressRegisterError::SlotOutOfRange` refuses a slot the header
  lacks. OpenBSD's `pci_mapreg_info` (`sys/dev/pci/pci_map.c`) sizes one register, and
  `pci_probe_device` (`sys/dev/pci/pci.c`) loops over all of them.
- `Function::vendor` and `Function::device` are `vendor_id` and `device_id`, and
  `MessageSignaledInterruptCapability::data` is `message_data_register`, so each name says what it answers: an
  identifier, and the offset of a register rather than the data it holds.
- Sizing a base address register clears the command register's memory and input and output
  decoding bits for the probe and restores the word after it, and writes nothing to the command
  register when decoding is already off. OpenBSD's `obsd_pci_mem_find` and Linux's
  `__pci_read_base` do the same, so a function that firmware left enabled never decodes the
  all-ones value. `COMMAND_IO_SPACE_ENABLE` names bit 0.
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
  access mechanism (ECAM) gives a function. So `read_u32(function, INTERRUPT_PIN_REGISTER)` does
  not compile, and neither does a constant with a misaligned offset.
- `Register::try_new` and `CapabilityEntry::register` answer a `RegisterError` for an offset
  computed at run time. `read` and `write` access any register through the method of its width.
- `ConfigurationAccess` requires `read_u32` and `write_u32` over `Register<u32>`. It derives
  `read_u16`, `write_u16`, `read_u8` and `write_u8` from them by shifting and by read-modify-write, and a
  host with native narrow access overrides them.
- FreeBSD's `pci_read_config(dev, reg, width)` takes the width at run time. OpenBSD's `pcireg.h`
  leaves it to the caller. Here it is a type, as `tock-registers` and `safe-mmio` type
  memory-mapped registers.
- `HEADER_TYPE_REGISTER` and `INTERRUPT_PIN_REGISTER` name the two header bytes.
  `COMMAND_REGISTER` is a word and `CAPABILITIES_POINTER_REGISTER` a byte.
- `MessageSignaledInterruptCapability` and `MessageSignaledInterruptExtendedCapability` gain `message_control_register`. `message_address_low` and
  `message_data_register` return registers, the data register a word as FreeBSD and Linux write
  it.
- `InterruptPin::route_to_host_bridge` composes the swizzle over the chain of functions from a
  device up to the root bus, which the caller supplies as an iterator, and answers the pin and
  the slot at the host bridge. The board's map from those to an interrupt number stays with the
  caller. OpenBSD's `pci_probe_device` (`sys/dev/pci/pci.c`) sums the device numbers below the
  root bus into `pa_intrswiz`; Linux's `pci_common_swizzle` walks the same route.
- The new names are provisional, for a later names round: `Register`, `RegisterWidth`,
  `RegisterError` and its variants, `Register::new`, `Register::try_new`, `Register::offset`,
  `read`, `write`, `read_u32`, `write_u32`, `read_u16`, `write_u16`, `read_u8`, `write_u8`,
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