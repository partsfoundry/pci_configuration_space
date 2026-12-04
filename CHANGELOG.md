# Changelog

Dates are UTC. One line per release, what changed and why, so a reader of the diff has the
sentence beside it.

## Unreleased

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

## BUGS

- The template's lag check guards the CI pin, not this file; a change that matters to a user of
  the crate belongs in a release line here.
