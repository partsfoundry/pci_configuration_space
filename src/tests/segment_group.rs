//! The segment group in the address, and the refusal of a walk of another one.

use super::*;

/// The function at `bus`, `device` and `function` in segment group `segment_group`, which this file
/// names in range.
fn at_segment(segment_group: u16, bus: u8, device: u8, function: u8) -> BusDeviceFunction {
    BusDeviceFunction::with_segment_group(SegmentGroup::new(segment_group), bus, device, function)
        .unwrap()
}

/// **A segment group is part of the address.** Two functions that agree on bus, device and
/// function and sit in different segment groups are different values: each has the same ECAM
/// offset inside its own window, and the print of the second one leads with the segment group, as
/// `lspci -D` prints the domain. A read through the wrong window answers the other function, which
/// is what the refusal below exists for.
#[test]
fn a_segment_group_tells_two_alike_functions_apart() {
    let first = at(0, 1, 0);
    let other_segment_group = at_segment(1, 0, 1, 0);
    assert_eq!(first.segment_group(), SegmentGroup::ZERO);
    assert_eq!(other_segment_group.segment_group(), SegmentGroup::new(1));
    assert_ne!(
        first, other_segment_group,
        "a segment group is part of the address"
    );
    assert_eq!(
        first.enhanced_configuration_access_mechanism_offset(),
        other_segment_group.enhanced_configuration_access_mechanism_offset(),
        "each offset is inside its own window"
    );
    assert_eq!(first.to_string(), "00:01.0");
    assert_eq!(other_segment_group.to_string(), "0001:00:01.0");
    assert!(first < other_segment_group, "segment group 0 orders first");
    assert_eq!(
        BusDeviceFunction::with_segment_group(SegmentGroup::new(1), 3, 32, 2),
        Err(BusDeviceFunctionError::DeviceOutOfRange { device: 32 }),
        "the segment group changes no bound on the other fields"
    );
}

/// **A bus walk of a segment group its access does not serve is refused before it reads**, and the
/// refusal names both segment groups. Nothing is read: a multi-segment machine hands out windows
/// that look alike, so a read through the wrong one answers another function rather than failing.
#[test]
fn a_bus_walk_of_another_segment_group_is_refused() {
    let cfg = Watched::new(FakeCfg::new());
    let refusal = walk(&cfg, SegmentGroup::new(1), 0, 256).unwrap_err();
    assert_eq!(
        refusal,
        SegmentGroupError::NotServed {
            named: SegmentGroup::new(1),
            served: SegmentGroup::ZERO,
        }
    );
    assert_eq!(cfg.reads.get(), 0, "the walk read before it refused");
    assert_eq!(
        refusal.to_string(),
        "segment group 1 is not the one this access serves, segment group 0"
    );
}

/// **A base address register walk of a segment group its access does not serve is refused**, by
/// the one-slot read and by the iterator alike, and no register is probed or written.
#[test]
fn a_base_address_register_walk_of_another_segment_group_is_refused() {
    let cfg = Watched::new(FakeCfg::new());
    let refused = at_segment(1, 0, 1, 0);
    let not_served = BaseAddressRegisterError::NotServed {
        named: SegmentGroup::new(1),
        served: SegmentGroup::ZERO,
    };
    assert_eq!(
        read_base_address_register(refused, &cfg, 0),
        Err(not_served)
    );
    let Err(refusal) = read_base_address_registers(refused, &cfg) else {
        panic!("the iterator walked a foreign segment group");
    };
    assert_eq!(refusal, not_served);
    assert_eq!(
        cfg.reads.get(),
        0,
        "a register was read for a foreign address"
    );
    assert_eq!(
        cfg.highest.get(),
        0,
        "a register was touched for a foreign address"
    );
    assert_eq!(
        refusal.to_string(),
        "segment group 1 is not the one this access serves, segment group 0"
    );
}

/// **A capability walk of a segment group its access does not serve is refused**, before the
/// status register says whether a list exists: the conventional list, the extended list, MSI and
/// MSI-X each answer the refusal rather than an empty walk.
#[test]
fn a_capability_walk_of_another_segment_group_is_refused() {
    let cfg = Watched::new(FakeCfg::new());
    let refused = at_segment(1, 0, 1, 0);
    let not_served = SegmentGroupError::NotServed {
        named: SegmentGroup::new(1),
        served: SegmentGroup::ZERO,
    };
    assert_eq!(capability_entries(refused, &cfg).err(), Some(not_served));
    assert_eq!(
        extended_capability_entries(refused, &cfg).err(),
        Some(not_served)
    );
    assert_eq!(
        message_signaled_interrupt_capability(refused, &cfg).err(),
        Some(not_served)
    );
    assert_eq!(
        message_signaled_interrupt_extended_capability(refused, &cfg).err(),
        Some(MessageSignaledInterruptExtendedCapabilityError::NotServed {
            named: SegmentGroup::new(1),
            served: SegmentGroup::ZERO,
        })
    );
    assert_eq!(
        cfg.reads.get(),
        0,
        "a capability walk read a foreign address"
    );
}

/// A machine with two ECAM windows, seen through the access for the second: the fixture's own
/// functions, with every address the walk builds in segment group 1.
struct OtherSegmentGroupWindow {
    inner: FakeCfg,
}

impl ConfigurationAccess for OtherSegmentGroupWindow {
    fn segment_group(&self) -> SegmentGroup {
        SegmentGroup::new(1)
    }

    fn read_u32(&self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
        self.inner.read_u32(function, register)
    }

    fn write_u32(&self, function: BusDeviceFunction, register: Register<u32>, value: u32) {
        self.inner.write_u32(function, register, value);
    }
}

/// **The window into segment group 1 walks segment group 1**, so the refusal above is not a
/// blanket one: every address the walk yields carries the segment group the caller named, and
/// segment group 0 through the same window is the refusal.
#[test]
fn a_walk_of_the_segment_group_its_access_serves_reads_it() {
    let window = OtherSegmentGroupWindow {
        inner: FakeCfg::new(),
    };
    let found: Vec<_> = walk(&window, SegmentGroup::new(1), 0, 256)
        .unwrap()
        .map(|f| f.bus_device_function())
        .collect();
    assert_eq!(found.len(), 4, "the window's own four functions");
    assert!(
        found
            .iter()
            .all(|f| f.segment_group() == SegmentGroup::new(1)),
        "an address left the segment group the walk named: {found:?}"
    );
    assert_eq!(found[0].to_string(), "0001:00:01.0");
    assert!(
        walk(&window, SegmentGroup::ZERO, 0, 256).is_err(),
        "the same window serves no other segment group"
    );
}
