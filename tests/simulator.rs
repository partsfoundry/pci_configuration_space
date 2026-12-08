//! The simulated configuration space, used from outside the crate as a caller would.

use pci_configuration_space::{
    BarSlot, BusDeviceFunction, ConfigurationAccess, SimulatedConfigurationSpace,
    capability_entries, extended_capability_entries, read_bars, walk,
};

fn at(bus: u8, device: u8, function: u8) -> BusDeviceFunction {
    BusDeviceFunction::new(bus, device, function).unwrap()
}

#[test]
fn an_empty_space_has_no_function() {
    let mut space = SimulatedConfigurationSpace::new();
    assert_eq!(walk(&mut space, 0, 256).count(), 0);
}

#[test]
fn a_bridge_leads_the_walk_to_the_bus_behind_it() {
    let mut space = SimulatedConfigurationSpace::new();
    space
        .add_bridge(at(0, 1, 0), 0x1b36, 0x000c, 0, 1, 1)
        .add_function(at(1, 0, 0), 0x1af4, 0x1042);
    let found: Vec<_> = walk(&mut space, 0, 256)
        .map(|f| f.bus_device_function())
        .collect();
    assert_eq!(found, [at(0, 1, 0), at(1, 0, 0)]);
}

#[test]
fn a_base_address_register_sizes_as_added() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 3, 0);
    space
        .add_function(function, 0x1af4, 0x1042)
        .add_memory_bar_32(function, 0, 0x4000_0000, 0x1000)
        .add_memory_bar_64(function, 2, 0x1_c000_0000, 0x2_0000);
    let slots: Vec<_> = read_bars(function, &mut space)
        .map(Result::unwrap)
        .collect();
    let BarSlot::Bar(first) = slots[0] else {
        panic!("slot 0: {:?}", slots[0])
    };
    assert_eq!(
        (first.base_physical_address(), first.size_bytes()),
        (0x4000_0000, 0x1000)
    );
    let BarSlot::Bar(second) = slots[2] else {
        panic!("slot 2: {:?}", slots[2])
    };
    assert_eq!(
        (second.base_physical_address(), second.size_bytes()),
        (0x1_c000_0000, 0x2_0000)
    );
    assert!(second.is_64_bit());
}

#[test]
fn capabilities_link_in_the_order_they_were_added() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 2, 0);
    space.add_function(function, 0x1af4, 0x1041);
    let first = space.add_capability(function, 0x01, &[0; 6]);
    let express = space.add_capability(function, 0x10, &[0; 6]);
    let aer = space.add_extended_capability(function, 0x0001, 2, &[0; 4]);
    let vendor = space.add_extended_capability(function, 0x000b, 1, &[]);
    let ids: Vec<_> = capability_entries(function, &mut space)
        .map(|e| (e.offset(), e.id()))
        .collect();
    assert_eq!(ids, [(first, 0x01), (express, 0x10)]);
    let extended: Vec<_> = extended_capability_entries(function, &mut space)
        .map(|e| (e.offset(), e.id(), e.version()))
        .collect();
    assert_eq!(extended, [(aer, 0x0001, 2), (vendor, 0x000b, 1)]);
}

#[test]
fn a_write_changes_only_the_writable_bits() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 1, 0);
    space.add_function(function, 0x1af4, 0x1042);
    let vendor = pci_configuration_space::VENDOR_ID_REGISTER;
    space.write32(function, vendor, 0);
    assert_eq!(space.read32(function, vendor), 0x1042_1af4);
}
