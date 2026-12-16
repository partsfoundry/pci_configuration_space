**The address type is [`BusDeviceFunction`].** An address from a crate that shapes one like
`pci_types` converts through its named accessors into
[`BusDeviceFunction::with_segment_group`]. The crate needs no dependency on the other crate,
and there is no tuple conversion.

```
use pci_configuration_space::{BusDeviceFunction, SegmentGroup};

/// A stand-in for another crate's address: four fields with named accessors.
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
