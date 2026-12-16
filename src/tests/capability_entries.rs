use super::*;

#[test]
fn capability_entries_yield_every_entry_in_list_order() {
    let mut cfg = FakeCfg::new();
    let entries: Vec<_> = capability_entries(at(0, 1, 0), &mut cfg)
        .unwrap()
        .take(100)
        .collect();
    let offsets: Vec<u32> = entries.iter().map(|entry| entry.offset()).collect();
    assert_eq!(offsets, [0x40, 0x50, 0x70]);
    assert_eq!(entries[0].id(), 0x09);
    assert_eq!(entries[2].id(), 0x11);
    assert_eq!(entries[0].header() & 0xff, 0x09);
}

#[test]
fn capability_entries_end_on_a_list_that_points_at_itself() {
    struct Loop;
    impl ConfigurationAccess for Loop {
        fn read_u32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
            let offset = register.offset();
            match offset {
                0x04 => 1 << 20,
                0x34 => 0x40,
                _ => 0x4000 | 0x05, // identifier 5, next entry 0x40
            }
        }
        fn write_u32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
    }
    assert_eq!(
        capability_entries(at(0, 1, 0), &mut Loop)
            .unwrap()
            .take(100)
            .count(),
        64
    );
}

#[test]
fn capability_entries_are_empty_without_the_status_bit() {
    let mut cfg = FakeCfg::new();
    cfg.space.insert((0, 1, 0, 0x04), 0);
    assert_eq!(
        capability_entries(at(0, 1, 0), &mut cfg)
            .unwrap()
            .take(100)
            .count(),
        0
    );
}

#[test]
fn a_function_prints_in_the_form_lspci_uses_and_orders_by_bus_first() {
    assert_eq!(at(0, 1, 0).to_string(), "00:01.0");
    assert_eq!(at(0xab, 31, 7).to_string(), "ab:1f.7");
    assert!(at(0, 31, 7) < at(1, 0, 0));
    assert!(at(1, 2, 0) < at(1, 2, 1));
    let set: std::collections::HashSet<_> = [at(0, 1, 0), at(0, 1, 0)].into_iter().collect();
    assert_eq!(set.len(), 1);
}

#[test]
fn capability_entries_say_how_many_they_can_still_yield() {
    let mut cfg = FakeCfg::new();
    let mut entries = capability_entries(at(0, 1, 0), &mut cfg).unwrap();
    assert_eq!(entries.size_hint(), (0, Some(64)));
    assert!(entries.next().is_some());
    assert_eq!(entries.size_hint(), (0, Some(63)));
    assert_eq!(entries.by_ref().count(), 2);
    assert_eq!(entries.size_hint(), (0, Some(0)));
    assert!(entries.next().is_none());
    assert!(format!("{entries:?}").starts_with("CapabilityEntries {"));
}

#[test]
fn a_route_swizzles_at_every_step_below_the_root_bus_and_not_at_the_root() {
    assert_eq!(InterruptPin::A.route_to_host_bridge([]), None);
    let on_root = at(0, 5, 0);
    assert_eq!(
        InterruptPin::D.route_to_host_bridge([on_root]),
        Some((InterruptPin::D, on_root))
    );
    // Device 1 behind device 2 behind device 7 on the root bus: pin A turns by 1 and then by 2,
    // and the root bus's own device number 7 turns nothing.
    let route = [at(3, 1, 0), at(2, 2, 0), at(0, 7, 0)];
    assert_eq!(
        InterruptPin::A.route_to_host_bridge(route),
        Some((InterruptPin::D, at(0, 7, 0)))
    );
    assert_eq!(
        InterruptPin::A.route_to_host_bridge(route.iter().copied()),
        Some((
            InterruptPin::A.swizzle(route[0]).swizzle(route[1]),
            route[2]
        ))
    );
}
