//! The extended capability list's walk, over a function built dword by dword.

use super::*;

/// A function whose conventional list holds the PCI Express capability at 0x40 when `express`, and
/// whose dword at each offset past 0xff is what `extended` answers.
fn express_function(
    express: bool,
    extended: impl Fn(u32) -> u32,
) -> Reads<impl FnMut(BusDeviceFunction, u32) -> u32> {
    Reads(move |_, offset| match offset {
        0x04 => 1 << (16 + 4),
        0x34 => 0x40,
        0x40 if express => 0x0000_0010,
        0x40 => 0x0000_0001,
        0x100..=0xffc => extended(offset),
        _ => 0,
    })
}

/// **The extended list is read only on a function with the PCI Express capability**, as OpenBSD's
/// `pci_get_ext_capability` reads it, so a conventional function whose bytes past 0xff hold
/// something yields nothing.
#[test]
fn the_extended_list_needs_the_pci_express_capability() {
    let mut conventional = express_function(false, |_| 0x0001_0001);
    assert_eq!(
        extended_capability_entries(at(0, 1, 0), &mut conventional)
            .unwrap()
            .count(),
        0
    );
    let mut express =
        express_function(true, |offset| if offset == 0x100 { 0x0001_0001 } else { 0 });
    assert_eq!(
        extended_capability_entries(at(0, 1, 0), &mut express)
            .unwrap()
            .count(),
        1
    );
}

/// **Each entry reports its offset, identifier and version**, in list order.
#[test]
fn the_extended_list_reports_each_entry_in_order() {
    let mut device = express_function(true, |offset| match offset {
        0x100 => 0x1502_0001,
        0x150 => 0x3003_000b,
        0x300 => 0x0001_0003,
        _ => 0,
    });
    let entries: Vec<_> = extended_capability_entries(at(0, 1, 0), &mut device)
        .unwrap()
        .map(|entry| (entry.offset(), entry.id(), entry.version()))
        .collect();
    assert_eq!(entries, [(0x100, 1, 2), (0x150, 0x0b, 3), (0x300, 3, 1)]);
}

/// **An empty list reads as zero or as all ones**, and ends the walk with no entry.
#[test]
fn an_empty_extended_list_reads_as_zero_or_all_ones() {
    for empty in [0, u32::MAX] {
        let mut device = express_function(true, move |_| empty);
        assert_eq!(
            extended_capability_entries(at(0, 1, 0), &mut device)
                .unwrap()
                .count(),
            0
        );
    }
}

/// **A next pointer into the conventional space ends the walk** after the entry that holds it, and
/// a list that points at itself ends after 480 entries.
#[test]
fn an_extended_list_that_points_backward_or_in_a_cycle_ends() {
    let mut backward =
        express_function(true, |offset| if offset == 0x100 { 0x0800_0001 } else { 0 });
    assert_eq!(
        extended_capability_entries(at(0, 1, 0), &mut backward)
            .unwrap()
            .count(),
        1
    );
    let mut cycle = express_function(true, |_| 0x1000_0001);
    assert_eq!(
        extended_capability_entries(at(0, 1, 0), &mut cycle)
            .unwrap()
            .count(),
        480
    );
}

/// **A register inside an extended entry is aligned and inside the 4 KiB**, or refused.
#[test]
fn an_extended_entry_makes_registers_from_its_own_offset() {
    let mut device = express_function(true, |offset| if offset == 0x100 { 0x0001_0001 } else { 0 });
    let entry = extended_capability_entries(at(0, 1, 0), &mut device)
        .unwrap()
        .next()
        .unwrap();
    assert_eq!(entry.register::<u32>(4).unwrap().offset(), 0x104);
    assert!(entry.register::<u32>(2).is_err());
    assert!(entry.register::<u32>(0xf00).is_err());
}

/// **The iterator reports its bounds and its first dword**: 480 entries to go before a step, one
/// fewer after, none once the list ends.
#[test]
fn the_extended_iterator_reports_its_size_bounds_and_first_dword() {
    let mut device = express_function(true, |offset| match offset {
        0x100 => 0x1500_0001,
        0x150 => 0x0001_000b,
        _ => 0,
    });
    let mut entries = extended_capability_entries(at(0, 1, 0), &mut device).unwrap();
    assert_eq!(entries.size_hint(), (0, Some(480)));
    assert!(format!("{entries:?}").contains("ExtendedCapabilityEntries"));
    let first = entries.next().unwrap();
    assert_eq!(first.first_dword(), 0x1500_0001);
    assert_eq!(entries.size_hint(), (0, Some(479)));
    assert!(entries.next().is_some());
    assert!(entries.next().is_none());
    assert_eq!(entries.size_hint(), (0, Some(0)));
}
