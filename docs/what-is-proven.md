# What is proven

Twenty-two Kani harnesses (`cargo kani`) prove the properties in this list, not every input.

- The enhanced configuration access mechanism (ECAM) offset stays inside the 256-bus window, and
  `BusDeviceFunction::new` admits exactly the device and function numbers that fit their fields.
- The crate refuses a walk of a segment group its access does not serve, names both segment
  groups in the refusal, and answers no read first. A walk of the segment group the access serves
  goes ahead, and it too reads nothing until the caller iterates it.
- The interrupt pin register reads as a pin, as no pin, or as a refusal, and the swizzle is a
  rotation of the four pins. The route to the host bridge is that swizzle composed at every step
  below the root bus.
- `read_base_address_registers` is total, yields at most six slots, and every register it returns
  has a power-of-two size and an end that does not overflow. `read_base_address_register` answers
  each slot as `read_base_address_registers` does.
- A size is exactly the boundary between the bits a device ignores and the bits it decodes.
- The three capability walks terminate on any device, and the shared walk visits at most 64
  entries. One step of the extended capability walk stays inside that space, at a dword-aligned
  offset from `0x100` to `0xffc`, and spends one of its 480 hops, so the walk ends any list, a
  cycle included. A Message Signaled Interrupt (MSI) capability's extended (MSI-X) table size is in `1..=2048`, and
  a decoded MSI-X capability names one of the six base address register slots for its table and
  its pending bit array.
- Programming one accepted MSI-X table entry writes four dwords in order, the control dword with
  the entry mask first and then the message address low, address high and data, and leaves the
  entry masked. Masking one entry writes only its control dword. Either entry point refuses an I/O
  space base address register, an index past the table count and an entry past the register's
  size, in that order, and a refused call writes nothing.
- The bus queue never runs past its array on any sequence of bridges.
- A byte or word read derived from dword access is the register's own bytes of the dword, and a
  derived write changes those bytes alone. `Register::try_new` admits exactly the offsets aligned
  to the width whose register ends inside the 4 KiB.

Each harness has a patch under `falsifications/` that makes it fail. Literals bound the scan loops
of `walk` over 256 buses, and the proofs do not cover them. A harness of `walk` on a two-bus machine
ran over twelve CPU-minutes without finishing, so the crate does not keep it.
