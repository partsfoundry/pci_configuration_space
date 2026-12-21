//! The simulated configuration space, used from outside the crate as a caller would.

use pci_configuration_space::{
    BRIDGE_EXPANSION_ROM_BASE_ADDRESS_REGISTER, BRIDGE_IO_BASE_REGISTER,
    BRIDGE_IO_BASE_UPPER_16_BITS_REGISTER, BRIDGE_IO_LIMIT_REGISTER,
    BRIDGE_IO_LIMIT_UPPER_16_BITS_REGISTER, BRIDGE_MEMORY_BASE_REGISTER,
    BRIDGE_MEMORY_LIMIT_REGISTER, BRIDGE_PREFETCHABLE_MEMORY_BASE_REGISTER,
    BRIDGE_PREFETCHABLE_MEMORY_BASE_UPPER_32_BITS_REGISTER,
    BRIDGE_PREFETCHABLE_MEMORY_LIMIT_REGISTER,
    BRIDGE_PREFETCHABLE_MEMORY_LIMIT_UPPER_32_BITS_REGISTER, BaseAddressRegisterSlot,
    BridgeIoWindow, BridgeMemoryWindow, BridgePrefetchableMemoryWindow, BusDeviceFunction,
    CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT, CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT_EXTENDED,
    ConfigurationAccess, ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER, Register, SegmentGroup,
    SegmentGroupError, SimulatedConfigurationSpace, bridge_io_window, bridge_memory_window,
    bridge_prefetchable_memory_window, capability_entries, extended_capability_entries, read,
    read_base_address_registers, read_expansion_rom_base_address_register, walk,
};
use std::collections::BTreeMap;
use std::hint::black_box;
use std::sync::Mutex;
use std::time::Instant;

/// How many times each timed operation runs. The figure printed is the fastest run, because the
/// fastest run is the one least contaminated by whatever else the machine was doing: `cargo test`
/// runs the tests in parallel and a runner is shared. The figure is not a benchmark.
const TIMED_RUNS: u32 = 500;

// How many lookups one host-reference sample performs. The reference is a small standard-library
// map behind a mutex, shaped like the simulated space's pages, so a regression in this crate cannot
// slow it while a loaded host slows the reference and the timed operations together.
const REFERENCE_LOOKUPS_PER_SAMPLE: u8 = 64;

// The ceilings for the timing check, in nanoseconds, each about three times the slowest figure this
// harness printed on an unloaded host: 8.4 to 10.4 microseconds for the bus walk and 1.2 to 1.6
// microseconds for the capability lookup, seven runs on 2026-12-15 in the unoptimized profile
// `cargo test` builds.
//
// The figures the README's comparison records are smaller, bus 0's functions in 244 to 340 ns and
// MSI-X as the third of three capabilities in 33 to 43 ns, read on 2026-12-01. They are not these
// ceilings, because they come from another harness: this one measures about 2.6 and 0.5
// microseconds for the same two operations even with optimization on, since the simulated space
// answers every read through a map. What this test is for is a regression in this crate, caught on
// every pull request, so its ceiling is set from what it measures here.
//
// Ten times the cost breaks both ceilings: the same loop run with each operation repeated ten times
// inside it printed 43.4 microseconds and 4.2 microseconds, against these 30 and 3.6. This is a
// timing check, not a benchmark.
const BUS_0_CEILING_NANOSECONDS: u128 = 30_000;
const MSIX_CEILING_NANOSECONDS: u128 = 3_600;

// The ceilings above hold on an unloaded host. A host running other work, such as a mutation run,
// slows both the timed operations and the reference workload, so each ceiling is scaled in
// proportion to the measured host load: the fastest host-reference run over the reference figure
// below, never below the unloaded ceiling. On 2026-12-21 a mutation run slowed the fastest of 500
// bus walks to 30,454 ns, over the unloaded 30,000 ns ceiling; the reference raises the ceiling in
// the same proportion while a regression in this crate leaves the reference unchanged and still
// breaks the ceiling. The value below is the slowest host-reference figure printed by seven
// unloaded runs of this test on 2026-12-21, in the unoptimized profile `cargo test` builds.
const REFERENCE_QUIET_NANOSECONDS: u128 = 18_657;

// One sample of the host-reference workload: `REFERENCE_LOOKUPS_PER_SAMPLE` lookups in a three-entry
// standard-library map behind a mutex. It never calls this crate, so a regression here cannot move
// it. The key and the returned total are passed through `black_box` so neither build inlines the
// lookups away.
fn host_reference_sample(reference_map: &Mutex<BTreeMap<u8, u32>>) -> u32 {
    let mut total = 0u32;
    for lookup in 0..REFERENCE_LOOKUPS_PER_SAMPLE {
        let key = black_box(lookup % 3);
        let value = reference_map
            .lock()
            .unwrap()
            .get(&key)
            .copied()
            .unwrap_or(0);
        total = total.wrapping_add(value);
    }
    total
}

fn at(bus: u8, device: u8, function: u8) -> BusDeviceFunction {
    BusDeviceFunction::new(bus, device, function).unwrap()
}

#[test]
fn an_empty_space_has_no_function() {
    let space = SimulatedConfigurationSpace::new();
    assert_eq!(walk(&space, SegmentGroup::ZERO, 0, 256).unwrap().count(), 0);
}

#[test]
fn a_bridge_leads_the_walk_to_the_bus_behind_it() {
    let mut space = SimulatedConfigurationSpace::new();
    space
        .add_bridge(at(0, 1, 0), 0x1b36, 0x000c, 0, 1, 1)
        .add_function(at(1, 0, 0), 0x1af4, 0x1042);
    let found: Vec<_> = walk(&space, SegmentGroup::ZERO, 0, 256)
        .unwrap()
        .map(|f| f.bus_device_function())
        .collect();
    assert_eq!(found, [at(0, 1, 0), at(1, 0, 0)]);
}

#[test]
fn a_memory_register_sizes_as_added() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 3, 0);
    space
        .add_function(function, 0x1af4, 0x1042)
        .add_memory_base_address_register_32(function, 0, 0x4000_0000, 0x1000)
        .add_memory_base_address_register_64(function, 2, 0x1_c000_0000, 0x2_0000);
    let slots: Vec<_> = read_base_address_registers(function, &space)
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let BaseAddressRegisterSlot::Sized(first) = slots[0] else {
        panic!("slot 0: {:?}", slots[0])
    };
    assert_eq!(
        (first.base_physical_address(), first.size_bytes()),
        (0x4000_0000, 0x1000)
    );
    let BaseAddressRegisterSlot::Sized(base_address_register_64) = slots[2] else {
        panic!("slot 2: {:?}", slots[2])
    };
    assert_eq!(
        (
            base_address_register_64.base_physical_address(),
            base_address_register_64.size_bytes()
        ),
        (0x1_c000_0000, 0x2_0000)
    );
    assert!(base_address_register_64.is_64_bit());
}

#[test]
fn capabilities_link_in_the_order_they_were_added() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 2, 0);
    space.add_function(function, 0x1af4, 0x1041);
    let first = space.add_capability(function, 0x01, &[0; 6]);
    let express = space.add_capability(function, 0x10, &[0; 6]);
    let error_reporting = space.add_extended_capability(function, 0x0001, 2, &[0; 4]);
    let vendor = space.add_extended_capability(function, 0x000b, 1, &[]);
    let ids: Vec<_> = capability_entries(function, &space)
        .unwrap()
        .map(|e| (e.offset(), e.id()))
        .collect();
    assert_eq!(ids, [(first, 0x01), (express, 0x10)]);
    let extended: Vec<_> = extended_capability_entries(function, &space)
        .unwrap()
        .map(|e| (e.offset(), e.id(), e.version()))
        .collect();
    assert_eq!(
        extended,
        [(error_reporting, 0x0001, 2), (vendor, 0x000b, 1)]
    );
}

#[test]
fn a_write_changes_only_the_writable_bits() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 1, 0);
    space.add_function(function, 0x1af4, 0x1042);
    let vendor = pci_configuration_space::VENDOR_ID_REGISTER;
    space.write_u32(function, vendor, 0);
    assert_eq!(space.read_u32(function, vendor), 0x1042_1af4);
}

fn double_word(
    space: &SimulatedConfigurationSpace,
    function: BusDeviceFunction,
    offset: u32,
) -> u32 {
    space.read_u32(function, Register::new(offset))
}

#[test]
fn an_endpoint_reads_its_ids_and_writes_only_the_command_bits() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 1, 0);
    space.add_function(function, 0x1af4, 0x1042);
    assert_eq!(double_word(&space, function, 0x00), 0x1042_1af4);
    space.write_u32(function, Register::new(0x04), u32::MAX);
    assert_eq!(double_word(&space, function, 0x04), 0x0000_07ff);
}

#[test]
fn a_bridge_reads_its_bus_numbers_and_header_type() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 1, 0);
    space.add_bridge(function, 0x1b36, 0x000c, 1, 2, 3);
    assert_eq!(double_word(&space, function, 0x00), 0x000c_1b36);
    assert_eq!(double_word(&space, function, 0x18), 0x0003_0201);
    assert_eq!(double_word(&space, function, 0x0c), 0x0001_0000);
    space.write_u32(function, Register::new(0x18), u32::MAX);
    assert_eq!(double_word(&space, function, 0x18), 0x00ff_ffff);
}

#[test]
fn the_header_type_changes_its_own_byte_alone() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 1, 0);
    space.set_register(function, Register::new(0x0c), 0xaabb_ccdd, 0);
    space.set_header_type(function, 0x81);
    assert_eq!(double_word(&space, function, 0x0c), 0xaa81_ccdd);
}

#[test]
fn set_register_creates_the_function_and_a_write_to_an_absent_one_changes_nothing() {
    let mut space = SimulatedConfigurationSpace::new();
    let (absent, made) = (at(0, 1, 0), at(0, 2, 0));
    space.write_u32(absent, Register::new(0x10), 5);
    assert_eq!(double_word(&space, absent, 0x10), u32::MAX);
    space.set_register(made, Register::new(0x10), 7, 0xf);
    assert_eq!(double_word(&space, made, 0x10), 7);
    assert_eq!(double_word(&space, made, 0x14), 0);
    space.write_u32(made, Register::new(0x10), 0xff);
    assert_eq!(double_word(&space, made, 0x10), 0xf);
}

#[test]
fn a_32_bit_register_keeps_its_slot_base_and_size_mask() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 1, 0);
    space.add_memory_base_address_register_32(function, 2, 0x4000_1234, 0x1000);
    assert_eq!(double_word(&space, function, 0x18), 0x4000_1000);
    assert_eq!(double_word(&space, function, 0x14), 0);
    space.write_u32(function, Register::new(0x18), u32::MAX);
    assert_eq!(double_word(&space, function, 0x18), 0xffff_f000);
    space.add_memory_base_address_register_32(function, 5, 0, 16);
    space.write_u32(function, Register::new(0x24), u32::MAX);
    assert_eq!(double_word(&space, function, 0x24), 0xffff_fff0);
}

#[test]
fn a_64_bit_register_spans_two_slots() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 1, 0);
    space.add_memory_base_address_register_64(function, 1, 0x1_c000_0000, 0x2_0000);
    assert_eq!(double_word(&space, function, 0x14), 0xc000_0004);
    assert_eq!(double_word(&space, function, 0x18), 1);
    space.write_u32(function, Register::new(0x14), u32::MAX);
    space.write_u32(function, Register::new(0x18), u32::MAX);
    assert_eq!(double_word(&space, function, 0x14), 0xfffe_0004);
    assert_eq!(double_word(&space, function, 0x18), u32::MAX);
    space.add_memory_base_address_register_64(function, 4, 0, 16);
}

#[test]
#[should_panic(expected = "six base address registers")]
fn a_slot_past_the_last_is_refused() {
    SimulatedConfigurationSpace::new().add_memory_base_address_register_32(at(0, 1, 0), 6, 0, 16);
}

#[test]
#[should_panic(expected = "two of the six slots")]
fn a_64_bit_register_in_the_last_slot_is_refused() {
    SimulatedConfigurationSpace::new().add_memory_base_address_register_64(at(0, 1, 0), 5, 0, 16);
}

#[test]
#[should_panic(expected = "power of two")]
fn a_32_bit_size_below_sixteen_is_refused() {
    SimulatedConfigurationSpace::new().add_memory_base_address_register_32(at(0, 1, 0), 0, 0, 8);
}

#[test]
#[should_panic(expected = "power of two")]
fn a_64_bit_size_that_is_not_a_power_of_two_is_refused() {
    SimulatedConfigurationSpace::new().add_memory_base_address_register_64(at(0, 1, 0), 0, 0, 0x30);
}

#[test]
fn conventional_capabilities_link_with_their_bytes() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 1, 0);
    let first = space.add_capability(function, 0x01, &[0xaa, 0xbb, 0xcc, 0xdd]);
    assert_eq!(first, 0x40);
    assert_eq!(double_word(&space, function, 0x34), 0x40);
    assert_eq!(double_word(&space, function, 0x04), 0x0010_0000);
    assert_eq!(double_word(&space, function, 0x40), 0xbbaa_0001);
    assert_eq!(double_word(&space, function, 0x44), 0x0000_ddcc);
    let express = space.add_capability(function, 0x10, &[]);
    assert_eq!(express, 0x48);
    assert_eq!(double_word(&space, function, 0x34), 0x40);
    assert_eq!(double_word(&space, function, 0x40), 0xbbaa_4801);
    assert_eq!(double_word(&space, function, 0x48), 0x10);
    space.write_u32(function, Register::new(0x40), u32::MAX);
    assert_eq!(double_word(&space, function, 0x40), 0xbbaa_4801);
}

#[test]
fn the_conventional_list_fills_to_its_last_byte() {
    let mut space = SimulatedConfigurationSpace::new();
    space.add_capability(at(0, 1, 0), 0x09, &[0; 190]);
}

#[test]
#[should_panic(expected = "the capability list ends")]
fn the_conventional_list_refuses_a_byte_more() {
    SimulatedConfigurationSpace::new().add_capability(at(0, 1, 0), 0x09, &[0; 191]);
}

#[test]
fn extended_capabilities_link_with_their_bytes() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 1, 0);
    let first = space.add_extended_capability(function, 0x0001, 2, &[1, 2, 3, 4, 5]);
    assert_eq!(first, 0x100);
    assert_eq!(double_word(&space, function, 0x100), 0x0002_0001);
    assert_eq!(double_word(&space, function, 0x104), 0x0403_0201);
    assert_eq!(double_word(&space, function, 0x108), 0x05);
    let vendor = space.add_extended_capability(function, 0x000b, 1, &[]);
    assert_eq!(vendor, 0x10c);
    assert_eq!(double_word(&space, function, 0x100), 0x10c2_0001);
    assert_eq!(double_word(&space, function, 0x10c), 0x0001_000b);
}

#[test]
fn the_extended_list_fills_to_its_last_byte() {
    let mut space = SimulatedConfigurationSpace::new();
    space.add_extended_capability(at(0, 1, 0), 0x0001, 1, &[0; 3836]);
}

#[test]
#[should_panic(expected = "the extended list ends")]
fn the_extended_list_refuses_a_byte_more() {
    SimulatedConfigurationSpace::new().add_extended_capability(at(0, 1, 0), 0x0001, 1, &[0; 3837]);
}

#[test]
fn a_simulated_space_prints_its_functions() {
    let mut space = SimulatedConfigurationSpace::new();
    space.add_function(at(0, 1, 0), 1, 2);
    assert!(format!("{space:?}").contains("SimulatedConfigurationSpace"));
}

#[test]
fn the_first_capability_keeps_the_other_bytes_of_the_pointer_double_word() {
    let mut space = SimulatedConfigurationSpace::new();
    let function = at(0, 1, 0);
    space.set_register(function, Register::new(0x34), 0xaabb_cc00, 0);
    space.add_capability(function, 0x05, &[]);
    assert_eq!(double_word(&space, function, 0x34), 0xaabb_cc40);
}

/// The two operations the README's comparison quotes, timed against this crate's own simulated
/// space and printed in nanoseconds. `cargo test` captures a passing test's output, so a reader
/// who wants to watch the figures runs `cargo test --features simulator --test simulator` and puts
/// `-- --nocapture` after it.
#[test]
fn the_two_operations_the_comparison_times_stay_under_their_ceilings() {
    let mut space = SimulatedConfigurationSpace::new();
    space
        .add_function(at(0, 1, 0), 0x1af4, 0x1042)
        .add_bridge(at(1, 1, 0), 0x1b36, 0x000c, 0, 2, 2)
        .add_function(at(2, 0, 0), 0x1af4, 0x1041);
    let function = at(0, 1, 0);
    space.add_capability(function, 0x01, &[0; 6]);
    space.add_capability(function, CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT, &[0; 6]);
    space.add_capability(
        function,
        CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT_EXTENDED,
        &[0; 6],
    );

    assert_eq!(walk(&space, SegmentGroup::ZERO, 0, 1).unwrap().count(), 1);
    assert_eq!(
        capability_entries(function, &space)
            .unwrap()
            .nth(2)
            .map(|entry| entry.id()),
        Some(CAPABILITY_ID_MESSAGE_SIGNALED_INTERRUPT_EXTENDED)
    );

    let mut reference_map: BTreeMap<u8, u32> = BTreeMap::new();
    reference_map.insert(0, 0);
    reference_map.insert(1, 1);
    reference_map.insert(2, 2);
    let reference_map = Mutex::new(reference_map);

    let mut reference = u128::MAX;
    let mut bus_0 = u128::MAX;
    let mut msix = u128::MAX;
    for _ in 0..TIMED_RUNS {
        let start = Instant::now();
        let sample = host_reference_sample(&reference_map);
        let elapsed = start.elapsed().as_nanos();
        black_box(sample);
        reference = reference.min(elapsed);

        let start = Instant::now();
        let functions = walk(&space, SegmentGroup::ZERO, 0, 1).unwrap().count();
        let elapsed = start.elapsed().as_nanos();
        black_box(functions);
        bus_0 = bus_0.min(elapsed);

        let start = Instant::now();
        let msix_entry = capability_entries(function, &space).unwrap().nth(2);
        let elapsed = start.elapsed().as_nanos();
        black_box(msix_entry);
        msix = msix.min(elapsed);
    }

    let load = reference.max(REFERENCE_QUIET_NANOSECONDS);
    let bus_0_ceiling = BUS_0_CEILING_NANOSECONDS * load / REFERENCE_QUIET_NANOSECONDS;
    let msix_ceiling = MSIX_CEILING_NANOSECONDS * load / REFERENCE_QUIET_NANOSECONDS;

    println!("host reference: {reference} ns");
    println!("bus 0's functions: {bus_0} ns");
    println!("MSI-X as the third capability: {msix} ns");

    assert!(
        bus_0 <= bus_0_ceiling,
        "bus 0's functions: {bus_0} ns against a ceiling of {bus_0_ceiling} ns"
    );
    assert!(
        msix <= msix_ceiling,
        "MSI-X capability: {msix} ns against a ceiling of {msix_ceiling} ns"
    );
}

#[test]
fn a_space_serving_another_segment_group_names_that_group() {
    // The window answers for group 1, so a walk in group 1 reaches its function and a walk in
    // group 0 is refused. Without a test that walks the group the window serves, an access whose
    // `segment_group` answered the default would pass every other test here.
    let serving = SegmentGroup::new(1);
    let mut space = SimulatedConfigurationSpace::new();
    space.set_segment_group(serving);
    let drive = BusDeviceFunction::with_segment_group(serving, 0, 0x1d, 0).unwrap();
    space.add_function(drive, 0x1b36, 0x0010);

    let found: Vec<_> = walk(&space, serving, 0, 256).unwrap().collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].bus_device_function(), drive);

    match walk(&space, SegmentGroup::ZERO, 0, 256) {
        Err(SegmentGroupError::NotServed { named, served, .. }) => {
            assert_eq!(named, SegmentGroup::ZERO);
            assert_eq!(served, serving);
        }
        other => panic!("a walk of another segment group must be refused, got {other:?}"),
    }
}

#[test]
fn a_simulated_configuration_space_shares_between_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<SimulatedConfigurationSpace>();
}

#[test]
fn the_bridge_window_and_expansion_rom_constants_land_at_their_offsets() {
    // Every constant names its offset and width, which is the whole public layout this part adds.
    assert_eq!(BRIDGE_IO_BASE_REGISTER, Register::<u8>::new(0x1c));
    assert_eq!(BRIDGE_IO_LIMIT_REGISTER, Register::<u8>::new(0x1d));
    assert_eq!(BRIDGE_MEMORY_BASE_REGISTER, Register::<u16>::new(0x20));
    assert_eq!(BRIDGE_MEMORY_LIMIT_REGISTER, Register::<u16>::new(0x22));
    assert_eq!(
        BRIDGE_PREFETCHABLE_MEMORY_BASE_REGISTER,
        Register::<u16>::new(0x24)
    );
    assert_eq!(
        BRIDGE_PREFETCHABLE_MEMORY_LIMIT_REGISTER,
        Register::<u16>::new(0x26)
    );
    assert_eq!(
        BRIDGE_PREFETCHABLE_MEMORY_BASE_UPPER_32_BITS_REGISTER,
        Register::<u32>::new(0x28)
    );
    assert_eq!(
        BRIDGE_PREFETCHABLE_MEMORY_LIMIT_UPPER_32_BITS_REGISTER,
        Register::<u32>::new(0x2c)
    );
    assert_eq!(
        BRIDGE_IO_BASE_UPPER_16_BITS_REGISTER,
        Register::<u16>::new(0x30)
    );
    assert_eq!(
        BRIDGE_IO_LIMIT_UPPER_16_BITS_REGISTER,
        Register::<u16>::new(0x32)
    );
    assert_eq!(
        ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER,
        Register::<u32>::new(0x30)
    );
    assert_eq!(
        BRIDGE_EXPANSION_ROM_BASE_ADDRESS_REGISTER,
        Register::<u32>::new(0x38)
    );

    // On a bridge, the input and output window's base and limit are the two bytes of 0x1c.
    let bridge = at(0, 1, 0);
    let mut space = SimulatedConfigurationSpace::new();
    space.add_bridge(bridge, 0x1b36, 0x000c, 0, 1, 1);
    space.set_register(bridge, Register::new(0x1c), 0xddcc_bbaa, 0);
    assert_eq!(read(bridge, &space, BRIDGE_IO_BASE_REGISTER), 0xaa);
    assert_eq!(read(bridge, &space, BRIDGE_IO_LIMIT_REGISTER), 0xbb);

    // The memory window's base and limit are the two words of 0x20.
    space.set_register(bridge, Register::new(0x20), 0x2222_1111, 0);
    assert_eq!(read(bridge, &space, BRIDGE_MEMORY_BASE_REGISTER), 0x1111);
    assert_eq!(read(bridge, &space, BRIDGE_MEMORY_LIMIT_REGISTER), 0x2222);

    // The prefetchable memory window's base and limit are the two words of 0x24, and their upper
    // halves are the dwords at 0x28 and 0x2c.
    space.set_register(bridge, Register::new(0x24), 0x4444_3333, 0);
    space.set_register(bridge, Register::new(0x28), 0x6666_5555, 0);
    space.set_register(bridge, Register::new(0x2c), 0x8888_7777, 0);
    assert_eq!(
        read(bridge, &space, BRIDGE_PREFETCHABLE_MEMORY_BASE_REGISTER),
        0x3333
    );
    assert_eq!(
        read(bridge, &space, BRIDGE_PREFETCHABLE_MEMORY_LIMIT_REGISTER),
        0x4444
    );
    assert_eq!(
        read(
            bridge,
            &space,
            BRIDGE_PREFETCHABLE_MEMORY_BASE_UPPER_32_BITS_REGISTER
        ),
        0x6666_5555
    );
    assert_eq!(
        read(
            bridge,
            &space,
            BRIDGE_PREFETCHABLE_MEMORY_LIMIT_UPPER_32_BITS_REGISTER
        ),
        0x8888_7777
    );

    // A 32-bit input and output window's upper halves share the dword at 0x30, and a bridge's
    // expansion ROM register is the dword at 0x38.
    space.set_register(bridge, Register::new(0x30), 0xaaaa_9999, 0);
    space.set_register(bridge, Register::new(0x38), 0xffff_f800, 0);
    assert_eq!(
        read(bridge, &space, BRIDGE_IO_BASE_UPPER_16_BITS_REGISTER),
        0x9999
    );
    assert_eq!(
        read(bridge, &space, BRIDGE_IO_LIMIT_UPPER_16_BITS_REGISTER),
        0xaaaa
    );
    assert_eq!(
        read(bridge, &space, BRIDGE_EXPANSION_ROM_BASE_ADDRESS_REGISTER),
        0xffff_f800
    );

    // An endpoint header's expansion ROM register sits at 0x30, the dword a bridge gives to the
    // input and output upper half.
    let endpoint = at(0, 2, 0);
    let mut endpoint_space = SimulatedConfigurationSpace::new();
    endpoint_space.add_function(endpoint, 0x1af4, 0x1042);
    endpoint_space.set_register(endpoint, Register::new(0x30), 0x0000_2000, 0);
    assert_eq!(
        read(
            endpoint,
            &endpoint_space,
            ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER
        ),
        0x0000_2000
    );
}

#[test]
fn a_simulated_bridge_decodes_both_input_output_window_forms() {
    let bridge = at(0, 1, 0);
    let mut space = SimulatedConfigurationSpace::new();
    space.add_bridge(bridge, 0x1b36, 0x000c, 0, 1, 1);

    // 16-bit: base byte 0x20 and limit byte 0x40, and no upper register.
    space.set_register(bridge, Register::new(0x1c), 0x4020, 0);
    let window: BridgeIoWindow = bridge_io_window(bridge, &space);
    assert_eq!(window.base_physical_address(), 0x2000);
    assert_eq!(window.limit_physical_address(), 0x4fff);
    assert!(!window.is_closed());
    assert!(!window.is_32_bit());

    // 32-bit: base byte 0x31 and limit byte 0x51, with upper halves 2 and 3.
    space.set_register(bridge, Register::new(0x1c), 0x5131, 0);
    space.set_register(bridge, Register::new(0x30), 0x0003_0002, 0);
    let window: BridgeIoWindow = bridge_io_window(bridge, &space);
    assert_eq!(window.base_physical_address(), 0x0002_3000);
    assert_eq!(window.limit_physical_address(), 0x0003_5fff);
    assert!(!window.is_closed());
    assert!(window.is_32_bit());
}

#[test]
fn a_simulated_bridge_decodes_an_open_and_a_closed_memory_window() {
    let bridge = at(0, 1, 0);
    let mut space = SimulatedConfigurationSpace::new();
    space.add_bridge(bridge, 0x1b36, 0x000c, 0, 1, 1);

    space.set_register(bridge, Register::new(0x20), 0x1230_1230, 0);
    let window: BridgeMemoryWindow = bridge_memory_window(bridge, &space);
    assert_eq!(window.base_physical_address(), 0x1230_0000);
    assert_eq!(window.limit_physical_address(), 0x123f_ffff);
    assert!(!window.is_closed());

    space.set_register(bridge, Register::new(0x20), 0x1230_4560, 0);
    let window: BridgeMemoryWindow = bridge_memory_window(bridge, &space);
    assert_eq!(window.base_physical_address(), 0x4560_0000);
    assert_eq!(window.limit_physical_address(), 0x123f_ffff);
    assert!(window.is_closed());
}

#[test]
fn a_simulated_bridge_decodes_both_prefetchable_memory_window_forms() {
    let bridge = at(0, 1, 0);
    let mut space = SimulatedConfigurationSpace::new();
    space.add_bridge(bridge, 0x1b36, 0x000c, 0, 1, 1);

    // 64-bit: base word 0x2341 and limit word 0x3451, with upper halves 2 and 3.
    space.set_register(bridge, Register::new(0x24), 0x3451_2341, 0);
    space.set_register(bridge, Register::new(0x28), 2, 0);
    space.set_register(bridge, Register::new(0x2c), 3, 0);
    let window: BridgePrefetchableMemoryWindow = bridge_prefetchable_memory_window(bridge, &space);
    assert_eq!(window.base_physical_address(), 0x0000_0002_2340_0000);
    assert_eq!(window.limit_physical_address(), 0x0000_0003_345f_ffff);
    assert!(!window.is_closed());
    assert!(window.is_64_bit());

    // 32-bit: base word 0x2340 and limit word 0x3450.
    space.set_register(bridge, Register::new(0x24), 0x3450_2340, 0);
    let window: BridgePrefetchableMemoryWindow = bridge_prefetchable_memory_window(bridge, &space);
    assert_eq!(window.base_physical_address(), 0x2340_0000);
    assert_eq!(window.limit_physical_address(), 0x345f_ffff);
    assert!(!window.is_closed());
    assert!(!window.is_64_bit());
}

/// **The reader sizes and restores a simulated endpoint ROM at 0x30.**
#[test]
fn the_expansion_rom_reader_sizes_and_restores_an_endpoint_rom() {
    let function = at(0, 2, 0);
    let mut space = SimulatedConfigurationSpace::new();
    space.add_function(function, 0x1af4, 0x1041);
    space.set_register(
        function,
        ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER,
        0x4000_0001,
        0xffff_f801,
    );
    let register = read_expansion_rom_base_address_register(function, &space)
        .unwrap()
        .unwrap();
    assert_eq!(register.base_physical_address(), 0x4000_0000);
    assert_eq!(register.size_bytes(), 0x800);
    assert!(register.is_enabled());
    assert_eq!(
        read(
            function,
            &space,
            ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER
        ),
        0x4000_0001
    );
}

/// **A simulated bridge selects its ROM at 0x38**, not the dword at 0x30.
#[test]
fn the_expansion_rom_reader_selects_a_bridge_rom_at_0x38() {
    let function = at(0, 1, 0);
    let mut space = SimulatedConfigurationSpace::new();
    space.add_bridge(function, 0x1b36, 0x000c, 0, 1, 1);
    space.set_register(
        function,
        ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER,
        0x1000_0001,
        0xffff_f801,
    );
    space.set_register(
        function,
        BRIDGE_EXPANSION_ROM_BASE_ADDRESS_REGISTER,
        0x4000_0001,
        0xffff_f801,
    );
    let register = read_expansion_rom_base_address_register(function, &space)
        .unwrap()
        .unwrap();
    assert_eq!(register.base_physical_address(), 0x4000_0000);
    assert_eq!(register.size_bytes(), 0x800);
    assert!(register.is_enabled());
    assert_eq!(
        read(function, &space, BRIDGE_EXPANSION_ROM_BASE_ADDRESS_REGISTER),
        0x4000_0001
    );
    assert_eq!(
        read(
            function,
            &space,
            ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER
        ),
        0x1000_0001
    );
}

/// **An empty ROM register reads `None`** and stays zero.
#[test]
fn an_empty_expansion_rom_register_reads_none_and_stays_zero() {
    let function = at(0, 2, 0);
    let mut space = SimulatedConfigurationSpace::new();
    space.add_function(function, 0x1af4, 0x1041);
    assert_eq!(
        read_expansion_rom_base_address_register(function, &space),
        Ok(None)
    );
    assert_eq!(
        read(
            function,
            &space,
            ENDPOINT_EXPANSION_ROM_BASE_ADDRESS_REGISTER
        ),
        0
    );
}
