# Changelog

Dates are UTC. One line per release, what changed and why, so a reader of the diff has the
sentence beside it.

## Unreleased

- `MessageSignaledInterruptExtendedCapability::program_entry` and
  `MessageSignaledInterruptExtendedCapability::set_entry_masked` let a caller write and mask an
  extended Message Signaled Interrupt (MSI) vector table entry without writing the four dwords by
  hand. `program_entry` writes the entry control dword with
  `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED` at offset 12 first, then the message address
  low and high dwords and the message data; `set_entry_masked` writes the control dword alone. Both
  take a `BaseAddressRegister` and a caller-implemented
  `MessageSignaledInterruptExtendedTableAccess` window, refuse an I/O-space register, an index past
  the table count or an entry past the register's size with
  `MessageSignaledInterruptExtendedProgrammingError`, and run all three checks before any write.
  `MessageSignaledInterruptExtendedTableAccess` takes `&mut self` for a write-only table window and
  has one `write` method that writes a 32-bit value at a table offset. The
  trait, its error and variants, `program_entry` and `set_entry_masked` are ratified 2026-12-16
  (UTC) by the names round of #41.
- The crate names the type-1 bridge header's I/O, memory and prefetchable memory window registers and
  the expansion ROM base address register of both header layouts as read-only constants. A caller
  that assigns a window or a ROM address writes the register it reads here. Programming a bridge
  window or an expansion ROM address belongs to the caller, through `ConfigurationAccess` and
  `write`, and the crate adds no setter for either, keeping the ruling of #47.
- The crate decodes the type-1 bridge header's I/O, memory and prefetchable memory windows read-only
  with `bridge_io_window`, `bridge_memory_window` and `bridge_prefetchable_memory_window`, which
  answer `BridgeIoWindow`, `BridgeMemoryWindow` and `BridgePrefetchableMemoryWindow`. Each window
  carries a base and inclusive limit bus address, a closed flag and a width flag for the I/O
  and prefetchable memory forms.
- The crate sizes and decodes the expansion ROM base address register of a type-0 or type-1 header
  read-only with `read_expansion_rom_base_address_register`, which answers
  `ExpansionRomBaseAddressRegister` and refuses any other header layout with the new
  `UnsupportedHeaderType` variant of `BaseAddressRegisterError`. The probe restores the ROM register
  and the command word, and the crate adds no setter for an expansion ROM address.
### Breaking changes

- `base_physical_address` becomes `base_bus_address` on `BaseAddressRegister` (`Bar` in 0.1.0),
  `ExpansionRomBaseAddressRegister` and the three bridge windows, and `limit_physical_address`
  becomes `limit_bus_address` on the windows. The value is an address on the bus, which a host
  bridge may translate to a different processor physical address. The names round of #80 ratified the
  eight names on 2026-12-24 (UTC), with the other 31 from the bridge window and expansion ROM work.
- `ConfigurationAccess`'s six accessors (`read_u32`, `write_u32`, `read_u16`, `write_u16`,
  `read_u8` and `write_u8`) take `&self`, and every function, iterator and method generic over
  `A: ConfigurationAccess` takes `&A`. `segment_group(&self)` is unchanged. One shared window can
  serve several readers, and each `ConfigurationAccess` implementation carries the interior
  mutability its writes need. The crate can no longer prove that two reads never overlap: a caller
  may hold one window from two contexts, and the ordering between them is the caller's to keep. A
  call site still needs no `unsafe`; the crate gives up its exclusivity guarantee.
- To migrate, every `ConfigurationAccess` implementation changes its six methods to `&self` and
  carries whatever interior mutability its writes need. The crate's own
  `SimulatedConfigurationSpace` holds its pages in a `Mutex` and stays `Send + Sync`, and its
  tests, proofs and fuzz targets hold their state in `Cell` and `RefCell`. Every call site changes
  `&mut access` to `&access`.
- `MessageSignaledInterruptExtendedTableAccess::write32` becomes `write`, because a trait that
  serves one width names the width in its doc, and
  `MessageSignaledInterruptExtendedProgrammingError::EntryOutOfRange::entries` becomes
  `table_entry_count`, the same name the capability's count method uses. Both are in the
  unreleased MSI-X table addition.
- The remaining base address register identifiers spell the acronym out, as the acronym rule
  requires: `BAR_DECODE_BITS_32`, `BAR_DECODE_BITS_64`, `BAR_DECODE_BITS_INPUT_OUTPUT`,
  `BAR_DECODE_BITS_INPUT_OUTPUT_16` and `BAR_SLOTS` become
  `BASE_ADDRESS_REGISTER_DECODE_BITS_32`, `BASE_ADDRESS_REGISTER_DECODE_BITS_64`,
  `BASE_ADDRESS_REGISTER_DECODE_BITS_INPUT_OUTPUT`,
  `BASE_ADDRESS_REGISTER_DECODE_BITS_INPUT_OUTPUT_16` and `BASE_ADDRESS_REGISTER_SLOTS`.
  `MessageSignaledInterruptExtendedProgrammingError::TableBarIsNotMemory` becomes
  `TableBaseAddressRegisterIsNotMemory`; its `bar` field and the `bar` field of
  `EntryDoesNotFitBaseAddressRegister` become `base_address_register_index`;
  `bar_offset_bytes` becomes `base_address_register_offset_bytes`; and the `bar` parameters of
  `program_entry`, `set_entry_masked` and the private `entry_base_offset` become
  `base_address_register`. Private helpers `bar_slots`, `bar_register`, `probe_bar`,
  `memory_bar`, `bar_offset`, the test constant `BAR0_DOUBLE_WORD` and the test locals and names
  follow the same rule, as does the doctest local `bar1`. The #57 ruling ratified the changed
  public names on 2026-12-16 UTC.
- The base address register family spells `bar` out. `bar` is met only by a driver author, and a
  stranger should read the crate without asking. `Bar` becomes `BaseAddressRegister`, `Bars`
  becomes `BaseAddressRegisters`, and `BarSlot` becomes `BaseAddressRegisterSlot` with `Sized`
  for its `Bar` case. `BarError` becomes `BaseAddressRegisterError`, and `BarSpace` becomes
  `BaseAddressRegisterSpace` with `Io` for its `InputOutput` case. `read_bar` and `read_bars`
  become `read_base_address_register` and `read_base_address_registers`. `BAR0_REGISTER` becomes
  `BASE_ADDRESS_REGISTER_0`.
- `COMMAND_INPUT_OUTPUT_SPACE_ENABLE` becomes `COMMAND_IO_SPACE_ENABLE`, because nobody says
  input output aloud.
- The Message Signaled Interrupt (MSI) and extended Message Signaled Interrupt (MSI-X)
  capabilities spell their names out on the same accessibility ground. `msi_capability`, `MsiCapability`, `CAPABILITY_ID_MSI`, `MSI_ENABLE` and `MSI_64_BIT`
  take `MessageSignaledInterrupt`. `msix_capability`, `MsixCapability`, `MsixCapabilityError`
  and the four MSI-X constants take `MessageSignaledInterruptExtended`.
- Thirty-four `ClassCode` acronym cases expand, because an acronym expands while a standards
  body's own name stays. `CoProcessor` stays because renaming it would duplicate the existing
  `Coprocessor` variant for class 40h.
- `first_dword` becomes `header` on `CapabilityEntry` and `ExtendedCapabilityEntry`, because the
  naming rules refuse an ordinal in an identifier. `dword` becomes `double_word` in every name
  this crate authors, because it is a contraction of double word.
- `BusDeviceFunction::segment` becomes `segment_group`, and `in_segment` becomes
  `with_segment_group`, because Peripheral Component Interconnect (PCI) defines only a segment
  group. `ecam_offset` becomes `enhanced_configuration_access_mechanism_offset`, because the
  enhanced configuration access mechanism (ECAM) is a technical phrase that expands. Both
  `register` methods take `relative_offset` in place of the bare `relative`.
- `Function::class` becomes `class_code`, and `class_code` becomes `class_and_subclass`, so each
  getter names the field or table columns it reads.
- `ConfigurationAccess`'s six accessors name their width as the type they move. `read32`,
  `write32`, `read16`, `write16`, `read8` and `write8` become `read_u32`, `write_u32`,
  `read_u16`, `write_u16`, `read_u8` and `write_u8`.
- `table_entries`, `table_bar` and `pending_bit_array_bar` become `table_entry_count`,
  `table_base_address_register_index` and `pending_bit_array_base_address_register_index`.
  The first counts entries, and the others name a base address register index. The two
  out-of-range error fields become `index`.
- `SimulatedConfigurationSpace::add_memory_bar_32` and `_64` become
  `add_memory_base_address_register_32` and `_64` on the same `bar` ground. `set_segment_group`
  takes `segment_group`.

- `ClassCode` is the specification's class code table: a variant for each class and subclass that
  the Peripheral Component Interconnect (PCI) Code and ID Assignment Specification publishes, 121
  in all, named in its own words. Each variant carries the specification's words in its
  documentation and `#[doc(alias)]`. The `BaseClass` enum and `ClassCode::base_class` answer the
  base class in one comparison, so a driver asks
  `class.base_class() == BaseClass::MassStorageController` for storage.
- The table comes from `pci.ids` (version 2026.12.14, read 2026-12-16 UTC) in `class_codes.tsv`,
  and `cargo test` compares the two in both directions and names the entry that differs.
  `Function::class_and_subclass` reads a function's class as a `ClassCode`, and `Function::class_code`
  keeps its raw double word. The names and the 121 variants are ratified by the names round of
  2026-12-16.

## 0.2.0 - 2026-12-15

- **Breaking:** `BusDeviceFunction` carries a segment group, so an address names the enhanced
  configuration access mechanism (ECAM) window it belongs to. A machine with more than one window numbers each window's buses from zero. Two
  functions that agree on the other three fields then share an ECAM offset and a requester
  identifier, so the segment group is the only thing that tells them apart. `BusDeviceFunction::new`
  keeps its three arguments and answers segment group 0, the single-window machine's constructor;
  `BusDeviceFunction::with_segment_group` names another segment group and `BusDeviceFunction::segment_group`
  answers it. A function in segment group 0 prints as before, `00:01.0`, and one in another leads
  with the four-digit domain, `0001:00:01.0`, as `lspci -D` prints it.
- **Breaking:** the crate refuses a read of an address in a segment group its access does not
  serve, rather than forwarding it, and the refusal names both segment groups.
  `ConfigurationAccess` says which
  window it is through `segment_group`, defaulted to segment group 0, so an implementation for a
  single-window machine compiles and behaves as it did. Every walk refuses before it reads: `walk`,
  `read_base_address_registers`, `read_base_address_register`, `capability_entries`, `extended_capability_entries` and `message_signaled_interrupt_capability`
  answer a `Result` for it, and `BaseAddressRegisterError` and `MessageSignaledInterruptExtendedCapabilityError` gain a `NotServed` variant.
  `read_base_address_registers`, `capability_entries`, `extended_capability_entries` and `message_signaled_interrupt_capability` now answer
  the refusal instead of an iterator or an `Option`, so a single-window caller adds one `unwrap`.
- The one-register helpers, `header_type`, `is_multifunction`, `command`, `write_command`,
  `interrupt_pin` and `bridge_buses`, still answer a value and do not compare the segment group,
  because they have no error to answer with. The refusal sits at the walks, and a caller that needs
  it on one register compares `BusDeviceFunction::segment_group` with
  `ConfigurationAccess::segment_group`. The README's BUGS section says so.
- A Kani harness proves the refusal, its own falsification patch removes the comparison to show the
  harness fails, and the tests gain a multi-segment case for each of the three walks.
- Names new in this release, provisional until this crate's names round rules on them:
  `SegmentGroup` with `ZERO`, `new` and `get`, `BusDeviceFunction::with_segment_group`,
  `BusDeviceFunction::segment_group`, `ConfigurationAccess::segment_group`, `SegmentGroupError` with its
  `NotServed` variant, `BaseAddressRegisterError::NotServed`, `MessageSignaledInterruptExtendedCapabilityError::NotServed`, and
  `SimulatedConfigurationSpace::set_segment_group`.

### To migrate from 0.1

Nothing here renames or removes an item. Every item keeps its name, and these keep their shape:

- `BusDeviceFunction::new(bus, device, function)` compiles unchanged and means segment group 0.
  Its answer is still a `Result`, and `Display` still prints `00:01.0` for segment group 0.
- `ConfigurationAccess` implementations compile unchanged. An implementation whose window is a
  segment group other than 0 overrides `segment_group`; one that serves several windows gives each
  window an access of its own.
- `read_base_address_register`, `message_signaled_interrupt_extended_capability` and `interrupt_pin` keep their signatures, and `BaseAddressRegisterError` and
  `MessageSignaledInterruptExtendedCapabilityError` gain a variant, which their `#[non_exhaustive]` already allowed.

These calls grow one argument or one `?`, and the compiler names each site:

- `walk(&mut access, root_bus, ceiling)` becomes
  `walk(&mut access, segment, root_bus, ceiling)?`. The single-window caller passes
  `SegmentGroup::ZERO`, and `.unwrap()` stands where the call is not already fallible.
- `read_base_address_registers(function, &mut access)` becomes `read_base_address_registers(function, &mut access)?`.
- `capability_entries(function, &mut access)` and `extended_capability_entries(function, &mut
  access)` become the same call with `?`.
- `message_signaled_interrupt_capability(function, &mut access)` answers `Result<Option<MessageSignaledInterruptCapability>, SegmentGroupError>`
  where it answered `Option<MessageSignaledInterruptCapability>`, so `.unwrap()` gives back the old answer on a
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