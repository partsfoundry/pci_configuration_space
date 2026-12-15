use super::*;

/// The byte offsets of the header dwords the fixtures fill, as plain numbers a fixture can match
/// on and store at.
const VENDOR_ID_DWORD: u32 = VENDOR_ID_REGISTER.offset();
const COMMAND_DWORD: u32 = COMMAND_REGISTER.offset();
const CLASS_REVISION_DWORD: u32 = CLASS_REVISION_REGISTER.offset();
const HEADER_TYPE_DWORD: u32 = HEADER_TYPE_REGISTER.offset() & !3;
const BAR0_DWORD: u32 = BAR0_REGISTER.offset();
const BUS_NUMBERS_DWORD: u32 = BUS_NUMBERS_REGISTER.offset();
const CAPABILITIES_POINTER_DWORD: u32 = CAPABILITIES_POINTER_REGISTER.offset();
const INTERRUPT_DWORD: u32 = INTERRUPT_PIN_REGISTER.offset() & !3;

/// The virtio vendor id and the modern device ids the fixtures use (virtio 1.2, section 4.1.2):
/// `0x1040` plus the device type.
const VIRTUAL_IO_VENDOR: u16 = 0x1af4;
const VIRTUAL_IO_NETWORK: u16 = 0x1041;
const VIRTUAL_IO_BLOCK: u16 = 0x1042;
const VIRTUAL_IO_ENTROPY: u16 = 0x1044;
const VIRTUAL_IO_GPU: u16 = 0x1050;
/// Mass storage, non-volatile memory subclass, Non-Volatile Memory Express (NVMe) interface: the
/// class of an NVMe controller.
const CLASS_NON_VOLATILE_MEMORY_EXPRESS: u32 = 0x01_08_02;

/// The function at `bus`, `device` and `function`, which every test here names in range.
fn at(bus: u8, device: u8, function: u8) -> BusDeviceFunction {
    BusDeviceFunction::new(bus, device, function).unwrap()
}

/// The function at `bus`, `device` and `function` in segment group `segment`, which this file
/// names in range.
fn at_segment(segment: u16, bus: u8, device: u8, function: u8) -> BusDeviceFunction {
    BusDeviceFunction::in_segment(SegmentGroup::new(segment), bus, device, function).unwrap()
}

/// A memory BAR that is not prefetchable.
fn memory_bar(base_physical_address: u64, size_bytes: u64, is_64_bit: bool) -> Bar {
    Bar {
        base_physical_address,
        size_bytes,
        space: BarSpace::Memory,
        is_64_bit,
        is_prefetchable: false,
    }
}

/// Run [`read_bars`] over a function, returning each slot's sized BAR (`None` for an upper half,
/// an unimplemented slot, a refused slot or a slot the header lacks) and every refusal by slot.
fn sized<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
) -> ([Option<Bar>; 6], Vec<(usize, BarError)>) {
    let mut bars = [None; 6];
    let mut refusals = Vec::new();
    for (slot, answer) in read_bars(function, access).unwrap().enumerate() {
        match answer {
            Ok(BarSlot::Bar(bar)) => bars[slot] = Some(bar),
            Ok(_) => {}
            Err(reason) => refusals.push((slot, reason)),
        }
    }
    (bars, refusals)
}

/// [`sized`], for a function none of whose slots may be refused.
fn sized_without_refusal<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &mut A,
) -> [Option<Bar>; 6] {
    let (bars, refusals) = sized(function, access);
    assert!(refusals.is_empty(), "refused: {refusals:?}");
    bars
}

/// The byte offset of BAR slot `slot`.
const fn bar_offset(slot: u32) -> u32 {
    BAR0_DWORD + 4 * slot
}

/// A device whose reads are a closure and whose writes go nowhere.
struct Reads<F>(F);

impl<F: FnMut(BusDeviceFunction, u32) -> u32> ConfigurationAccess for Reads<F> {
    fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
        let offset = register.offset();
        (self.0)(function, offset)
    }
    fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
}

/// Another access, watched: how many reads it answered, the highest offset read or written, and
/// every bus read. A high-water mark rather than a log of every access: the mutants that make a
/// walk run forever are caught by a timeout, and a growing log would turn that into running out
/// of memory.
struct Watched<A> {
    inner: A,
    reads: usize,
    highest: u32,
    read_past_bus_0: bool,
    read_bus_0: Option<u32>,
}

impl<A> Watched<A> {
    fn new(inner: A) -> Self {
        Watched {
            inner,
            reads: 0,
            highest: 0,
            read_past_bus_0: false,
            read_bus_0: None,
        }
    }
}

impl<A: ConfigurationAccess> ConfigurationAccess for Watched<A> {
    fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
        let offset = register.offset();
        self.reads += 1;
        self.highest = self.highest.max(offset);
        self.read_past_bus_0 |= function.bus() != 0;
        if function.bus() == 0 {
            self.read_bus_0.get_or_insert(offset);
        }
        self.inner.read32(function, register)
    }
    fn write32(&mut self, function: BusDeviceFunction, register: Register<u32>, value: u32) {
        let offset = register.offset();
        self.highest = self.highest.max(offset);
        self.inner.write32(function, register, value);
    }
}

/// A fake config space: a virtio-blk at 00:01.0 with two BAR registers and a capability list, a
/// multifunction device at 00:02, a device whose first BAR is 64-bit at 00:03, and empty
/// slots everywhere else. Offsets are byte addresses into per-function 4 kilobyte pages.
struct FakeCfg {
    space: std::collections::HashMap<(u8, u8, u8, u32), u32>,
}

impl FakeCfg {
    fn new() -> Self {
        let mut s = std::collections::HashMap::new();
        let f = (0u8, 1u8, 0u8);
        // vendor 0x1af4, device 0x1042 (modern virtio-blk)
        s.insert((f.0, f.1, f.2, 0x00), 0x1042_1af4u32);
        // command 0, status: capability list present
        s.insert((f.0, f.1, f.2, 0x04), (0x0010u32) << 16);
        // header type 0, single-function
        s.insert((f.0, f.1, f.2, 0x0c), 0);
        // BAR0_DWORD: 32-bit memory at 0x4000_0000 (assigned), size 0x1000
        s.insert((f.0, f.1, f.2, 0x10), 0x4000_0000);
        // BAR4: 64-bit memory, unassigned (base 0), size 0x4000
        s.insert((f.0, f.1, f.2, 0x20), 0b100);
        s.insert((f.0, f.1, f.2, 0x24), 0);
        // BAR1 to BAR3 are unimplemented: wired to zero, so the probe reads zero back.
        for slot in 1..4 {
            s.insert((f.0, f.1, f.2, bar_offset(slot)), 0);
        }
        // capability list: 0x40 -> vendor cap (common, bar 4, off 0x0, len 0x1000)
        //                  0x50 -> vendor cap (notify, bar 4, off 0x3000, len 0x1000, mult 4;
        //                          the notify cap is 20 bytes, so its multiplier sits at 0x60)
        //                  0x70 -> MSI-X cap (id 0x11), to prove non-vendor caps are skipped
        s.insert((f.0, f.1, f.2, 0x34), 0x40);
        s.insert(
            (f.0, f.1, f.2, 0x40),
            u32::from_le_bytes([0x09, 0x50, 16, 1]),
        );
        s.insert((f.0, f.1, f.2, 0x44), 4); // bar 4
        s.insert((f.0, f.1, f.2, 0x48), 0x0); // offset
        s.insert((f.0, f.1, f.2, 0x4c), 0x1000); // length
        s.insert(
            (f.0, f.1, f.2, 0x50),
            u32::from_le_bytes([0x09, 0x70, 20, 2]),
        );
        s.insert((f.0, f.1, f.2, 0x54), 4);
        s.insert((f.0, f.1, f.2, 0x58), 0x3000);
        s.insert((f.0, f.1, f.2, 0x5c), 0x1000);
        s.insert((f.0, f.1, f.2, 0x60), 4); // notify_offset_multiplier
        // 0x70 -> MSI-X (id 0x11), end of list. Message Control 0x0002, which is a table of
        // THREE entries: the field holds the count minus one. Table BIR 1, offset 0x2000.
        s.insert(
            (f.0, f.1, f.2, 0x70),
            u32::from_le_bytes([0x11, 0x00, 0x02, 0x00]),
        );
        s.insert((f.0, f.1, f.2, 0x74), 0x2000 | 1);
        s.insert((f.0, f.1, f.2, 0x78), 0x2800 | 1); // the pending-bit array, same BAR

        // 00:01.1 answers, and must never be enumerated: the header at 00:01.0 says
        // single-function. A device that aliases its config space across all eight functions
        // is why that bit is checked instead of probing all eight and believing the answers.
        s.insert((0, 1, 1, 0x00), 0x1042_1af4);

        // 00:02.0, multifunction (header type bit 7 set): virtio-net at function 0 and
        // virtio-rng at function 1, functions 2..8 empty so the per-function "nobody home"
        // check has something to reject.
        s.insert((0, 2, 0, 0x00), 0x1041_1af4);
        s.insert((0, 2, 0, 0x0c), 0x0080_0000); // header type is byte 0x0e of this dword
        s.insert((0, 2, 1, 0x00), 0x1044_1af4);

        // 00:03.0, a virtio-gpu whose FIRST BAR is 64-bit and assigned. The blk device's
        // 64-bit BAR is the last pair and unassigned, so nothing there shows the walk
        // resuming two slots on, or a base whose high half is nonzero.
        s.insert((0, 3, 0, 0x00), 0x1050_1af4);
        s.insert((0, 3, 0, 0x0c), 0);
        s.insert((0, 3, 0, 0x10), 0xc000_0004); // 64-bit memory BAR, base 0x1_c000_0000
        s.insert((0, 3, 0, 0x14), 0x0000_0001);
        for slot in 2..6 {
            s.insert((0, 3, 0, bar_offset(slot)), 0);
        }

        FakeCfg { space: s }
    }

    fn key(function: BusDeviceFunction, offset: u32) -> (u8, u8, u8, u32) {
        (
            function.bus(),
            function.device(),
            function.function(),
            offset & !3,
        )
    }
}

impl ConfigurationAccess for FakeCfg {
    fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
        let offset = register.offset();
        // Empty slots float high: all-ones, the hardware's "nobody home".
        *self
            .space
            .get(&Self::key(function, offset))
            .unwrap_or(&u32::MAX)
    }

    /// BAR writes emulate the size probe: all-ones writes read back as the size mask.
    fn write32(&mut self, function: BusDeviceFunction, register: Register<u32>, v: u32) {
        let offset = register.offset();
        let key = Self::key(function, offset);
        if !self.space.contains_key(&key) {
            return;
        }
        // Keyed on the device too: 00:01 and 00:03 both have a BAR at 0x10 and they are
        // different sizes.
        let v = match (function.device(), offset & !3) {
            (1, 0x10) if v == u32::MAX => !(0x1000u32 - 1), // BAR0_DWORD: size 0x1000
            (1, 0x20) if v == u32::MAX => (!(0x4000u32 - 1)) | 0b100, // BAR4 low: size 0x4000, keep type bits
            (1, 0x24) if v == u32::MAX => u32::MAX, // BAR4 high: all bits writable
            (3, 0x10) if v == u32::MAX => (!(0x2000u32 - 1)) | 0b100, // BAR0_DWORD low: size 0x2000
            (3, 0x14) if v == u32::MAX => u32::MAX, // BAR0_DWORD high
            // Every other BAR is unimplemented: wired to zero, it ignores the probe.
            (_, 0x10..=0x24) if v == u32::MAX => 0,
            _ => v,
        };
        self.space.insert(key, v);
    }
}

/// ECAM addressing is a pure shift-and-or, and these three points pin the layout: function
/// stride 4 kilobytes, device stride 32 kilobytes, bus stride 1 megabyte.
#[test]
fn ecam_offsets_have_the_specified_strides() {
    assert_eq!(at(0, 0, 1).ecam_offset(), 0x1000);
    assert_eq!(at(0, 1, 0).ecam_offset(), 0x8000);
    assert_eq!(at(1, 0, 0).ecam_offset(), 0x10_0000);
    assert_eq!(at(255, 31, 7).ecam_offset() + 0xfff, 0x0fff_ffff);
}

/// The requester id is `bus:8 | device:5 | fn:3`, the id the IOMMU keys per-device tables on
/// (PCI Express Base Specification, "Requester ID"). A different packing than `ecam_offset`, so it
/// gets its own witness.
#[test]
fn requester_id_packs_bus_dev_fn() {
    assert_eq!(at(0, 0, 0).requester_id(), 0);
    assert_eq!(at(0, 1, 0).requester_id(), 0x08);
    assert_eq!(at(0, 0, 1).requester_id(), 0x01);
    assert_eq!(at(0, 2, 3).requester_id(), 0x13);
    assert_eq!(at(1, 0, 0).requester_id(), 0x100);
    assert_eq!(at(255, 31, 7).requester_id(), u16::MAX);
}

/// **A device or function number past its field is refused, not masked.** Masking made device 37
/// quietly name device 5, another function's page; the constructor now says which number is out
/// of range, and the largest numbers that fit are accepted.
#[test]
fn a_device_or_function_past_its_field_is_refused() {
    assert_eq!(
        BusDeviceFunction::new(3, 32, 2),
        Err(BusDeviceFunctionError::DeviceOutOfRange { device: 32 })
    );
    assert_eq!(
        BusDeviceFunction::new(3, 5, 8),
        Err(BusDeviceFunctionError::FunctionOutOfRange { function: 8 })
    );
    let largest = BusDeviceFunction::new(255, 31, 7).unwrap();
    assert_eq!(
        (largest.bus(), largest.device(), largest.function()),
        (255, 31, 7)
    );
    assert_eq!(
        BusDeviceFunctionError::DeviceOutOfRange { device: 32 }.to_string(),
        "device number 32 is above 31"
    );
    assert_eq!(
        BusDeviceFunctionError::FunctionOutOfRange { function: 8 }.to_string(),
        "function number 8 is above 7"
    );
}

/// **A segment group is part of the address.** Two functions that agree on bus, device and
/// function and sit in different segment groups are different values: each has the same ECAM
/// offset inside its own window, and the print of the second one leads with the segment group, as
/// `lspci -D` prints the domain. A read through the wrong window answers the other function, which
/// is what the refusal below exists for.
#[test]
fn a_segment_group_is_part_of_the_address() {
    let first = at(0, 1, 0);
    let second = at_segment(1, 0, 1, 0);
    assert_eq!(first.segment(), SegmentGroup::ZERO);
    assert_eq!(second.segment(), SegmentGroup::new(1));
    assert_ne!(first, second, "a segment group is part of the address");
    assert_eq!(
        first.ecam_offset(),
        second.ecam_offset(),
        "each offset is inside its own window"
    );
    assert_eq!(first.to_string(), "00:01.0");
    assert_eq!(second.to_string(), "0001:00:01.0");
    assert!(first < second, "segment group 0 orders first");
    assert_eq!(
        BusDeviceFunction::in_segment(SegmentGroup::new(1), 3, 32, 2),
        Err(BusDeviceFunctionError::DeviceOutOfRange { device: 32 }),
        "the segment group changes no bound on the other fields"
    );
}

/// **A bus walk of a segment group its access does not serve is refused before it reads**, and the
/// refusal names both segment groups. Nothing is read: a multi-segment machine hands out windows
/// that look alike, so a read through the wrong one answers another function rather than failing.
#[test]
fn a_bus_walk_of_another_segment_group_is_refused() {
    let mut cfg = Watched::new(FakeCfg::new());
    let refusal = walk(&mut cfg, SegmentGroup::new(1), 0, 256).unwrap_err();
    assert_eq!(
        refusal,
        SegmentGroupError::NotServed {
            address: SegmentGroup::new(1),
            served: SegmentGroup::ZERO,
        }
    );
    assert_eq!(cfg.reads, 0, "the walk read before it refused");
    assert_eq!(
        refusal.to_string(),
        "segment group 1 is not the one this access serves, segment group 0"
    );
}

/// **A base address register walk of a segment group its access does not serve is refused**, by
/// the one-slot read and by the iterator alike, and no register is probed or written.
#[test]
fn a_base_address_register_walk_of_another_segment_group_is_refused() {
    let mut cfg = Watched::new(FakeCfg::new());
    let refused = at_segment(1, 0, 1, 0);
    let not_served = BarError::NotServed {
        address: SegmentGroup::new(1),
        served: SegmentGroup::ZERO,
    };
    assert_eq!(read_bar(refused, &mut cfg, 0), Err(not_served));
    let Err(refusal) = read_bars(refused, &mut cfg) else {
        panic!("the iterator walked a foreign segment group");
    };
    assert_eq!(refusal, not_served);
    assert_eq!(cfg.reads, 0, "a register was read for a foreign address");
    assert_eq!(
        cfg.highest, 0,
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
    let mut cfg = Watched::new(FakeCfg::new());
    let refused = at_segment(1, 0, 1, 0);
    let not_served = SegmentGroupError::NotServed {
        address: SegmentGroup::new(1),
        served: SegmentGroup::ZERO,
    };
    assert_eq!(
        capability_entries(refused, &mut cfg).err(),
        Some(not_served)
    );
    assert_eq!(
        extended_capability_entries(refused, &mut cfg).err(),
        Some(not_served)
    );
    assert_eq!(msi_capability(refused, &mut cfg).err(), Some(not_served));
    assert_eq!(
        msix_capability(refused, &mut cfg).err(),
        Some(MsixCapabilityError::NotServed {
            address: SegmentGroup::new(1),
            served: SegmentGroup::ZERO,
        })
    );
    assert_eq!(cfg.reads, 0, "a capability walk read a foreign address");
}

/// A machine with two ECAM windows, seen through the access for the second: the fixture's own
/// functions, with every address the walk builds in segment group 1.
struct SecondWindow {
    inner: FakeCfg,
}

impl ConfigurationAccess for SecondWindow {
    fn segment_group(&self) -> SegmentGroup {
        SegmentGroup::new(1)
    }

    fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
        self.inner.read32(function, register)
    }

    fn write32(&mut self, function: BusDeviceFunction, register: Register<u32>, value: u32) {
        self.inner.write32(function, register, value);
    }
}

/// **The window into segment group 1 walks segment group 1**, so the refusal above is not a
/// blanket one: every address the walk yields carries the segment group the caller named, and
/// segment group 0 through the same window is the refusal.
#[test]
fn a_walk_of_the_segment_group_its_access_serves_reads_it() {
    let mut window = SecondWindow {
        inner: FakeCfg::new(),
    };
    let found: Vec<_> = walk(&mut window, SegmentGroup::new(1), 0, 256)
        .unwrap()
        .map(|f| f.bus_device_function())
        .collect();
    assert_eq!(found.len(), 4, "the window's own four functions");
    assert!(
        found.iter().all(|f| f.segment() == SegmentGroup::new(1)),
        "an address left the segment group the walk named: {found:?}"
    );
    assert_eq!(found[0].to_string(), "0001:00:01.0");
    assert!(
        walk(&mut window, SegmentGroup::ZERO, 0, 256).is_err(),
        "the same window serves no other segment group"
    );
}

/// Enumeration reports every function that answers and nothing else. The three properties
/// come as one walk because they only exist together: empty slots (vendor 0xffff) are
/// skipped, the multifunction device's function 1 is found, and the single-function device's
/// function 1 is never probed even though this fixture would answer for it.
#[test]
fn enumeration_follows_the_multifunction_bit_and_skips_what_does_not_answer() {
    let mut found = Vec::new();
    found.extend(
        walk(&mut FakeCfg::new(), SegmentGroup::ZERO, 0, 256)
            .unwrap()
            .map(|f| (f.bus_device_function(), f.vendor_id(), f.device_id())),
    );
    assert_eq!(
        found,
        vec![
            (at(0, 1, 0), VIRTUAL_IO_VENDOR, VIRTUAL_IO_BLOCK),
            (at(0, 2, 0), VIRTUAL_IO_VENDOR, VIRTUAL_IO_NETWORK),
            (at(0, 2, 1), VIRTUAL_IO_VENDOR, VIRTUAL_IO_ENTROPY),
            (at(0, 3, 0), VIRTUAL_IO_VENDOR, VIRTUAL_IO_GPU),
        ],
    );
}

/// The header type is read with the multifunction bit masked off, and the bit is its own answer:
/// a multifunction bridge is still a bridge.
#[test]
fn the_header_type_and_the_multifunction_bit_are_read_apart() {
    let mut cfg = FakeCfg::new();
    assert_eq!(header_type(at(0, 2, 0), &mut cfg), 0);
    assert!(is_multifunction(at(0, 2, 0), &mut cfg));
    assert!(!is_multifunction(at(0, 1, 0), &mut cfg));
    cfg.space.insert((0, 2, 0, HEADER_TYPE_DWORD), 0x0081_0000);
    assert_eq!(header_type(at(0, 2, 0), &mut cfg), HEADER_TYPE_BRIDGE);
    assert!(is_multifunction(at(0, 2, 0), &mut cfg));
}

/// **A machine shaped like xenon**: a host bridge and a PCIe root port on bus 0, and the NVMe
/// controller behind the root port on bus 1. This is the topology a bridge walk exists for, and
/// it is the one QEMU's `q35` does not have by default, so it is built here.
///
/// The ids are the real ones off `bench/xenon-2026-09-17/`: an Intel Kaby Lake host bridge, an
/// Intel 200-series root port, and a Micron 2450 in the M.2 slot. Nothing depends on them being
/// those ids; they are here so a reader meets the machine rather than a fixture.
struct BridgedCfg {
    space: std::collections::HashMap<(u8, u8, u8, u32), u32>,
}

impl BridgedCfg {
    /// `class` is the 24-bit class triple; `header` the raw header-type byte (bit 7 sets
    /// multifunction).
    fn function(&mut self, function: (u8, u8, u8), ids: u32, class: u32, header: u32) {
        let (bus, device, function) = function;
        self.space
            .insert((bus, device, function, VENDOR_ID_DWORD), ids);
        self.space
            .insert((bus, device, function, CLASS_REVISION_DWORD), class << 8);
        self.space
            .insert((bus, device, function, HEADER_TYPE_DWORD), header << 16);
    }

    fn new() -> Self {
        let mut cfg = BridgedCfg {
            space: std::collections::HashMap::new(),
        };
        cfg.function((0, 0, 0), 0x591f_8086, 0x06_00_00, 0x00);
        cfg.function((0, 0x1d, 0), 0xa334_8086, 0x06_04_00, 0x01);
        // primary 0, secondary 1, subordinate 2: the subtree is buses 1 and 2, and only bus 1
        // has anything on it, which is the ordinary shape (firmware leaves headroom).
        cfg.space
            .insert((0, 0x1d, 0, BUS_NUMBERS_DWORD), 0x00_02_01_00);
        cfg.function(
            (1, 0, 0),
            0x51b2_1344,
            CLASS_NON_VOLATILE_MEMORY_EXPRESS,
            0x00,
        );
        cfg
    }
}

impl ConfigurationAccess for BridgedCfg {
    fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
        let offset = register.offset();
        *self
            .space
            .get(&(
                function.bus(),
                function.device(),
                function.function(),
                offset & !3,
            ))
            .unwrap_or(&u32::MAX)
    }
    fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
}

/// **The walk follows a root port onto the bus behind it and finds the controller there.**
/// This is the bridge walk's whole claim in one test: without it, enumeration scans bus 0 and
/// reports the machine as having no NVMe at all.
#[test]
fn the_walk_follows_a_root_port_onto_the_bus_behind_it() {
    let mut found = Vec::new();
    found.extend(walk(&mut BridgedCfg::new(), SegmentGroup::ZERO, 0, 256).unwrap());

    let buses: Vec<u8> = found
        .iter()
        .map(|f| f.bus_device_function().bus())
        .collect();
    assert_eq!(buses, vec![0, 0, 1], "bus 1 was reached through the bridge");

    let port = found[1];
    assert_eq!(port.header_type(), HEADER_TYPE_BRIDGE);
    let behind = port.bridge().unwrap();
    assert_eq!(
        (behind.primary(), behind.secondary(), behind.subordinate()),
        (0, 1, 2)
    );

    let non_volatile_memory_express = found[2];
    assert_eq!(
        non_volatile_memory_express.class(),
        CLASS_NON_VOLATILE_MEMORY_EXPRESS,
        "the controller is on bus 1"
    );
    assert_eq!(
        (
            non_volatile_memory_express.vendor_id(),
            non_volatile_memory_express.device_id()
        ),
        (0x1344, 0x51b2)
    );
    assert_eq!(
        non_volatile_memory_express.bus_device_function(),
        at(1, 0, 0)
    );
    assert!(!non_volatile_memory_express.is_multifunction());
    assert_eq!(
        non_volatile_memory_express.bridge(),
        None,
        "an endpoint states no buses behind it"
    );
}

/// **The ceiling stops the descent without hiding the bridge.** A kernel that has mapped only
/// bus 0 of configuration space must not read bus 1, and must still be able to *say* that there
/// is a subtree it cannot see: the bridge's own `Function` carries the bus numbers either way,
/// which is what lets a caller print the gap rather than enumerate silently short.
#[test]
fn a_bus_above_the_ceiling_is_reported_but_never_read() {
    let mut cfg = Watched::new(BridgedCfg::new());
    let mut found = Vec::new();
    found.extend(walk(&mut cfg, SegmentGroup::ZERO, 0, 1).unwrap());

    assert!(
        !cfg.read_past_bus_0,
        "the walk read a bus outside the ceiling"
    );
    assert_eq!(found.len(), 2, "the two functions on bus 0");
    assert_eq!(
        found[1].bridge().unwrap().secondary(),
        1,
        "the bridge still says where its subtree is"
    );
}

/// **Bus numbers come from firmware and can name anything, including a loop.** A bridge on bus
/// 1 that claims bus 1 is behind it, and one on bus 1 claiming bus 0, are both firmware bugs
/// this kernel cannot fix and must not hang on. The visited set is what makes each bus scanned
/// once; without it this recurses until the stack ends.
#[test]
fn a_cycle_in_the_bus_numbering_terminates() {
    let mut cfg = BridgedCfg::new();
    // 01:01.0: a bridge whose secondary bus is 1, the bus it is itself on.
    cfg.function((1, 1, 0), 0xdead_beef, 0x06_04_00, 0x01);
    cfg.space
        .insert((1, 1, 0, BUS_NUMBERS_DWORD), 0x00_01_01_00);
    // 01:02.0: a bridge pointing back at bus 0, the root.
    cfg.function((1, 2, 0), 0xdead_beee, 0x06_04_00, 0x01);
    cfg.space
        .insert((1, 2, 0, BUS_NUMBERS_DWORD), 0x00_02_00_01);

    let mut n = 0usize;
    n += walk(&mut cfg, SegmentGroup::ZERO, 0, 256).unwrap().count();
    assert_eq!(n, 5, "each bus scanned once: 2 on bus 0, 3 on bus 1");
}

/// **A bridge firmware never configured reads zeros, and zero is not a route to the root.**
/// An unconfigured bridge states secondary 0; treating that as a subtree would report bus 0's
/// functions a second time if the visited set ever changed, and reports a subtree that does not
/// exist either way. It is an endpoint-shaped answer to a bridge-shaped question, so the walk
/// reports the bridge and descends nowhere.
#[test]
fn an_unconfigured_bridge_states_no_subtree() {
    let mut cfg = BridgedCfg::new();
    cfg.space.insert((0, 0x1d, 0, BUS_NUMBERS_DWORD), 0);
    let mut found = Vec::new();
    found.extend(walk(&mut cfg, SegmentGroup::ZERO, 0, 256).unwrap());
    assert_eq!(found.len(), 2, "nothing behind an unconfigured bridge");
    assert_eq!(found[1].bridge().unwrap().secondary(), 0);
}

/// An empty slot costs exactly one config read, which is the entire job of the vendor-id
/// check on function 0. Without it every empty slot on the bus also pays a header-type read
/// and eight per-function reads, and the walk still returns the right answer, so read count
/// is the only thing that can see the guard.
#[test]
fn an_empty_slot_costs_one_configuration_read() {
    let mut cfg = Watched::new(FakeCfg::new());
    walk(&mut cfg, SegmentGroup::ZERO, 0, 1)
        .unwrap()
        .for_each(drop);
    // 29 empty slots at one read each, and then the three devices that answer. A device costs
    // two reads before its functions (the function-0 vendor id, then the header type that says
    // whether functions 1..8 exist), and a function that answers costs three (vendor id, header
    // type, class); a function that does not answer costs only its vendor id.
    //
    // So: blk 2 + 3, the multifunction device 2 + 3 + 3 for its two functions and 6 for the six
    // empty ones, gpu 2 + 3.
    assert_eq!(cfg.reads, 29 + (2 + 3) + (2 + 3 + 3 + 6) + (2 + 3));
}

/// The BAR probe decodes an assigned 32-bit BAR and an unassigned 64-bit BAR (base 0), sizes
/// both by the write-ones dance, marks widths, and restores the original values (the probe
/// must not leave the device reprogrammed).
#[test]
fn bars_are_sized_and_restored() {
    let mut cfg = FakeCfg::new();
    let function = at(0, 1, 0);
    let bars = sized_without_refusal(function, &mut cfg);

    assert_eq!(bars[0], Some(memory_bar(0x4000_0000, 0x1000, false)));
    assert_eq!(bars[4], Some(memory_bar(0, 0x4000, true)));
    assert_eq!(bars[1], None);
    assert_eq!(
        bars[5], None,
        "the upper half of a 64-bit BAR is not its own BAR"
    );
    let bar = bars[0].unwrap();
    assert_eq!(
        (
            bar.base_physical_address(),
            bar.size_bytes(),
            bar.space(),
            bar.is_64_bit(),
            bar.is_prefetchable()
        ),
        (0x4000_0000, 0x1000, BarSpace::Memory, false, false)
    );

    // Restored: originals read back, not the probe's all-ones.
    assert_eq!(cfg.read32(function, Register::new(0x10)), 0x4000_0000);
    assert_eq!(cfg.read32(function, Register::new(0x20)), 0b100);
}

/// A 64-bit BAR in the *first* slot: the base is assembled from both halves, the upper half
/// is not a BAR of its own, and the walk stops after six slots. None of the three is visible
/// on the blk device, whose 64-bit BAR is unassigned and sits in the last pair, so a base
/// that ignored its high half and a walk that ran one slot long both read as correct there.
#[test]
fn a_64_bit_bar_in_the_first_slot_keeps_its_high_half() {
    let mut cfg = Watched::new(FakeCfg::new());
    let bars = sized_without_refusal(at(0, 3, 0), &mut cfg);

    assert_eq!(bars[0], Some(memory_bar(0x1_c000_0000, 0x2000, true)));
    assert_eq!(
        bars[1], None,
        "the upper half of a 64-bit BAR is not its own BAR"
    );

    // A type-0 header has six BAR slots, 0x10 through 0x24. 0x28 is the Cardbus CIS pointer,
    // and a walk that ran one slot long would size that pointer as if it were a BAR.
    assert_eq!(
        cfg.highest,
        bar_offset(5),
        "the probe touched a register outside the six BAR slots"
    );
}

/// A device answering the BAR probe from a table: `BAR0_DWORD + 4 * slot` holds `(value, mask)`, and an
/// all-ones write to a slot reads back its mask until the next write restores a value. The header
/// type dword reads `header_type << 16`, and any other register reads zero.
struct ProbeTable {
    header_type: u8,
    slots: [(u32, u32); 6],
    probing: [bool; 6],
    highest: u32,
    writes: usize,
}

impl ProbeTable {
    fn new(slots: [(u32, u32); 6]) -> Self {
        ProbeTable {
            header_type: 0,
            slots,
            probing: [false; 6],
            highest: 0,
            writes: 0,
        }
    }

    fn slot(offset: u32) -> Option<usize> {
        (BAR0_DWORD..bar_offset(6))
            .contains(&offset)
            .then(|| ((offset - BAR0_DWORD) / 4) as usize)
    }

    /// Run `read_bars` over this table, returning the BAR registers and every refusal it reported.
    fn read_all(&mut self) -> ([Option<Bar>; 6], Vec<(usize, BarError)>) {
        sized(at(0, 0, 0), self)
    }
}

impl ConfigurationAccess for ProbeTable {
    fn read32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
        let offset = register.offset();
        self.highest = self.highest.max(offset);
        if offset == HEADER_TYPE_DWORD {
            return u32::from(self.header_type) << 16;
        }
        match Self::slot(offset) {
            Some(i) if self.probing[i] => self.slots[i].1,
            Some(i) => self.slots[i].0,
            None => 0,
        }
    }

    fn write32(&mut self, _: BusDeviceFunction, register: Register<u32>, v: u32) {
        let offset = register.offset();
        self.highest = self.highest.max(offset);
        self.writes += 1;
        if let Some(i) = Self::slot(offset) {
            self.probing[i] = v == u32::MAX;
        }
    }
}

/// A 32-bit BAR whose writable bits have a hole above the lowest one describes no size. The
/// complement of the mask would have called this one `0x1001_0000` bytes, which is not a power of
/// two and so cannot be aligned.
#[test]
fn a_bar_mask_with_a_hole_is_refused() {
    let mut slots = [(0, 0); 6];
    slots[0] = (0, 0xefff_0000);
    let (bars, refusals) = ProbeTable::new(slots).read_all();
    assert_eq!(bars, [None; 6]);
    assert_eq!(
        refusals,
        vec![(
            0,
            BarError::MaskNotContiguous {
                offset: bar_offset(0)
            }
        )]
    );
}

/// A 64-bit BAR whose upper half reads back zero cannot be placed above 4 GiB, and the complement
/// of its mask is a size near `u64::MAX`. It is refused, not sized from its lower half.
#[test]
fn a_64_bit_bar_whose_upper_half_reads_zero_is_refused() {
    let mut slots = [(0, 0); 6];
    slots[0] = (0b100, 0xffff_c004);
    slots[1] = (0, 0);
    let (bars, refusals) = ProbeTable::new(slots).read_all();
    assert_eq!(bars, [None; 6]);
    assert_eq!(
        refusals,
        vec![(
            0,
            BarError::MaskNotContiguous {
                offset: bar_offset(0)
            }
        )]
    );
}

/// A memory BAR that says it is implemented (its type bits are set) but has no writable address
/// bit is refused. A slot that reads zero before and after the probe is unimplemented, which is
/// ordinary, and is neither kept nor reported. Each refusal names its own register.
#[test]
fn a_bar_with_no_writable_bits_is_refused() {
    let mut slots = [(0, 0); 6];
    slots[0] = (0b100, 0b100);
    slots[1] = (0, 0);
    slots[2] = (0b1000, 0b1000); // prefetchable 32-bit, nothing writable
    let (bars, refusals) = ProbeTable::new(slots).read_all();
    assert_eq!(bars, [None; 6]);
    assert_eq!(
        refusals,
        vec![
            (
                0,
                BarError::NoWritableBits {
                    offset: bar_offset(0)
                }
            ),
            (
                2,
                BarError::NoWritableBits {
                    offset: bar_offset(2)
                }
            ),
        ],
    );
}

/// A 64-bit BAR assigned so high that its base plus its size passes the top of the address space
/// is refused, because every caller adds the two.
#[test]
fn a_bar_whose_end_overflows_is_refused() {
    let mut slots = [(0, 0); 6];
    slots[0] = (0xffff_f004, 0xffff_e004); // a 0x2000-byte BAR, low half of the base 0xffff_f000
    slots[1] = (u32::MAX, u32::MAX);
    let (bars, refusals) = ProbeTable::new(slots).read_all();
    assert_eq!(bars, [None; 6]);
    assert_eq!(
        refusals,
        vec![(
            0,
            BarError::EndOverflows {
                offset: bar_offset(0)
            }
        )]
    );
}

/// A 64-bit BAR in slot 5 would take 0x28, the `CardBus` CIS pointer, as its upper half. It is
/// refused before the probe, so nothing past the six slots is read or written.
#[test]
fn a_64_bit_bar_in_the_last_slot_is_refused_without_probing_past_it() {
    let mut slots = [(0, 0); 6];
    slots[5] = (0b100, 0xffff_f004);
    let mut device = ProbeTable::new(slots);
    let (bars, refusals) = device.read_all();
    assert_eq!(bars, [None; 6]);
    assert_eq!(
        refusals,
        vec![(
            5,
            BarError::SixtyFourBitInLastSlot {
                offset: bar_offset(5)
            }
        )]
    );
    assert_eq!(
        device.highest,
        bar_offset(5),
        "the probe touched a register past the BAR registers"
    );
}

/// A bridge header has two BAR slots, and where an endpoint's BAR2 sits it carries the bus
/// numbers. Those are never probed, and a 64-bit BAR in a bridge's second slot is refused for
/// the same reason as one in an endpoint's sixth.
#[test]
fn a_bridge_has_two_bar_slots() {
    let mut slots = [(0, 0); 6];
    slots[0] = (0x4000_0000, 0xffff_f000);
    slots[1] = (0b100, 0xffff_f004);
    slots[2] = (0x0001_0100, 0xffff_ffff); // what the bus numbers would read back as
    let mut device = ProbeTable::new(slots);
    device.header_type = HEADER_TYPE_BRIDGE;
    let (bars, refusals) = device.read_all();
    assert_eq!(bars[0], Some(memory_bar(0x4000_0000, 0x1000, false)));
    assert_eq!(&bars[1..], &[None; 5]);
    assert_eq!(
        refusals,
        vec![(
            1,
            BarError::SixtyFourBitInLastSlot {
                offset: bar_offset(1)
            }
        )]
    );
    assert_eq!(
        device.highest,
        bar_offset(1),
        "the probe touched the bus numbers"
    );
}

/// A header layout this crate does not know (2, `CardBus`) has no BAR registers it will probe.
#[test]
fn an_unknown_header_layout_has_no_bars() {
    let mut slots = [(0, 0); 6];
    slots[0] = (0x4000_0000, 0xffff_f000);
    let mut device = ProbeTable::new(slots);
    device.header_type = 2;
    let (bars, refusals) = device.read_all();
    assert_eq!(bars, [None; 6]);
    assert!(refusals.is_empty());
    assert_eq!(device.highest, HEADER_TYPE_DWORD);
}

/// The largest regions both widths can describe are sized, not refused: a 32-bit BAR of 2 GiB and
/// a 64-bit BAR of 2^63 bytes, the masks whose complement the old arithmetic got right only by
/// extending the 32-bit one by hand.
#[test]
fn the_largest_regions_are_sized() {
    let mut slots = [(0, 0); 6];
    slots[0] = (0, 0x8000_0000);
    slots[1] = (0b100, 0b100);
    slots[2] = (0, 0x8000_0000);
    let (bars, refusals) = ProbeTable::new(slots).read_all();
    assert!(refusals.is_empty(), "{refusals:?}");
    assert_eq!(bars[0].map(|b| b.size_bytes()), Some(0x8000_0000));
    assert_eq!(bars[1].map(|b| b.size_bytes()), Some(1 << 63));
}

/// **An I/O BAR is decoded as I/O, and sized over the bits it has.** Bit 0 says I/O; bit 1 is
/// reserved and the address starts at bit 2, so the smallest I/O region is four bytes. A BAR whose
/// upper half reads zero after the probe decodes 16 bits of port address, as the specification
/// lets it, and is sized over those rather than refused for a hole at bit 16. An I/O BAR is never
/// 64-bit and never prefetchable, whatever its bits 2 and 3 say.
#[test]
fn an_input_output_bar_is_decoded_and_sized() {
    let mut slots = [(0, 0); 6];
    slots[0] = (0x0000_c001, 0xffff_ffe1); // 32 ports at 0xc000, 32 decode bits
    slots[1] = (0x0000_d00d, 0x0000_fffd); // 4 ports at 0xd00c, 16 decode bits, bits 2 and 3 set
    slots[2] = (0x0000_e001, 0x0000_ff01); // 256 ports at 0xe000, 16 decode bits
    slots[3] = (0x0000_0001, 0x0001_fff1); // a hole between bit 16 and the top
    let (bars, refusals) = ProbeTable::new(slots).read_all();
    let input_output = |base, size| Bar {
        base_physical_address: base,
        size_bytes: size,
        space: BarSpace::InputOutput,
        is_64_bit: false,
        is_prefetchable: false,
    };
    assert_eq!(bars[0], Some(input_output(0xc000, 32)));
    assert_eq!(bars[1], Some(input_output(0xd00c, 4)));
    assert_eq!(bars[2], Some(input_output(0xe000, 256)));
    assert_eq!(bars[3], None);
    assert_eq!(
        refusals,
        vec![(
            3,
            BarError::MaskNotContiguous {
                offset: bar_offset(3)
            }
        )]
    );
}

/// **A prefetchable memory BAR says so**: bit 3, read whatever the width.
#[test]
fn a_prefetchable_bar_says_so() {
    let mut slots = [(0, 0); 6];
    slots[0] = (0x4000_0008, 0xffff_f008); // 32-bit, prefetchable
    slots[1] = (0x0000_000c, 0xffff_c00c); // 64-bit, prefetchable
    slots[2] = (0, u32::MAX);
    let (bars, refusals) = ProbeTable::new(slots).read_all();
    assert!(refusals.is_empty(), "{refusals:?}");
    assert!(bars[0].unwrap().is_prefetchable() && !bars[0].unwrap().is_64_bit());
    assert!(bars[1].unwrap().is_prefetchable() && bars[1].unwrap().is_64_bit());
}

/// Each BAR refusal prints the register it is about.
#[test]
fn a_bar_refusal_prints_its_register() {
    assert_eq!(
        BarError::MaskNotContiguous { offset: 0x14 }.to_string(),
        "base address register at 0x14 has writable address bits that are not contiguous"
    );
    assert_eq!(
        BarError::SixtyFourBitInLastSlot { offset: 0x24 }.to_string(),
        "base address register at 0x24 is 64-bit in the header's last slot"
    );
}

/// A function whose status register does not advertise a capability list is not walked. The
/// capability pointer at 0x34 is undefined on such a function, so following it decodes
/// whatever bytes happen to sit there as a capability chain. This fixture keeps its real
/// chain in place and only clears the status bit, which is the case that tells the two
/// apart.
#[test]
fn a_function_without_a_capability_list_is_not_walked() {
    let mut cfg = FakeCfg::new();
    cfg.space.insert((0, 1, 0, COMMAND_DWORD), 0);
    assert!(
        capability_entries(at(0, 1, 0), &mut cfg)
            .unwrap()
            .next()
            .is_none(),
        "walked a list the device does not claim"
    );
}

/// A capability list that loops must terminate, not hang: hostile or broken hardware gets a
/// bounded walk, the same discipline as the virtqueue chain walk.
#[test]
fn a_cyclic_capability_list_terminates() {
    let mut cfg = FakeCfg::new();
    // Point the second cap's `next` back at the first.
    cfg.space
        .insert((0, 1, 0, 0x50), u32::from_le_bytes([0x09, 0x40, 20, 2]));
    let n = capability_entries(at(0, 1, 0), &mut cfg)
        .unwrap()
        .take(100)
        .count();
    assert!(n <= 64, "the walk did not terminate promptly on a cycle");
}

/// The legacy interrupt pin swizzle, pinned: the four pins rotate by device. Device 1 pin A
/// lands on pin B; device 4 wraps back to pin A; pin B advances the rotation too.
#[test]
fn the_swizzle_rotates_by_device() {
    assert_eq!(InterruptPin::A.swizzle(at(0, 1, 0)), InterruptPin::B);
    assert_eq!(InterruptPin::A.swizzle(at(0, 2, 0)), InterruptPin::C);
    assert_eq!(InterruptPin::A.swizzle(at(0, 4, 0)), InterruptPin::A);
    assert_eq!(
        InterruptPin::B.swizzle(at(0, 1, 0)),
        InterruptPin::C,
        "pin B advances the rotation too"
    );
    assert_eq!(InterruptPin::D.swizzle(at(7, 31, 7)), InterruptPin::C);
}

/// The swizzle against the routing table of QEMU's `virt` machine, restated here as numbers so the
/// test reads no file. Each row is a device (0 to 3) and each column a legacy pin (pin A to pin D);
/// the entry is the interrupt input the machine's `interrupt-map` names for that pair. Both tables
/// are the sixteen entries of the `interrupt-map` property of the `pci-host-ecam-generic` node in
/// QEMU's generated device tree: the RISC-V board's first and second cells of each row give inputs
/// 32 to 35 of the platform-level interrupt controller (base 32), and the Arm board's give
/// shared peripheral interrupts 3 to 6 of the generic interrupt controller. Each board's map is
/// its base plus the swizzled pin, so the swizzle and the base are the whole map.
#[test]
fn the_swizzle_matches_the_routing_tables_of_the_virt_machines() {
    const RISCV64_INPUTS: [[u32; 4]; 4] = [
        [32, 33, 34, 35],
        [33, 34, 35, 32],
        [34, 35, 32, 33],
        [35, 32, 33, 34],
    ];
    const ARM_SHARED_PERIPHERAL_INTERRUPTS: [[u32; 4]; 4] =
        [[3, 4, 5, 6], [4, 5, 6, 3], [5, 6, 3, 4], [6, 3, 4, 5]];
    let pins = [
        InterruptPin::A,
        InterruptPin::B,
        InterruptPin::C,
        InterruptPin::D,
    ];
    for device in 0..4u8 {
        for (column, pin) in pins.into_iter().enumerate() {
            let row = device as usize;
            let swizzled = u32::from(pin.swizzle(at(0, device, 0)) as u8) - 1;
            assert_eq!(32 + swizzled, RISCV64_INPUTS[row][column]);
            assert_eq!(3 + swizzled, ARM_SHARED_PERIPHERAL_INTERRUPTS[row][column]);
        }
    }
}

/// **The interrupt pin register reads as a pin, none, or a refusal.** 0 is no pin, 1 to 4 are
/// pins A to D, and above 4 is reserved by the specification. The interrupt line byte below it
/// and the two bytes above it are not part of the answer.
#[test]
fn the_interrupt_pin_register_reads_as_a_pin() {
    let pin = |register: u8| {
        interrupt_pin(
            at(0, 1, 0),
            &mut Reads(|_, offset| {
                if offset == INTERRUPT_DWORD {
                    0xffff_00ff | u32::from(register) << 8
                } else {
                    0
                }
            }),
        )
    };
    assert_eq!(pin(0), Ok(None));
    assert_eq!(pin(1), Ok(Some(InterruptPin::A)));
    assert_eq!(pin(4), Ok(Some(InterruptPin::D)));
    assert_eq!(pin(5), Err(InterruptPinError::Reserved { value: 5 }));
    assert_eq!(pin(0xff), Err(InterruptPinError::Reserved { value: 0xff }));
    assert_eq!(
        InterruptPinError::Reserved { value: 5 }.to_string(),
        "interrupt pin register reads 5, a reserved value"
    );
    assert_eq!(InterruptPin::C as u8, 3);
}

/// The two command-register bits, pinned to their spec positions.
#[test]
fn the_command_bits_are_the_specified_positions() {
    assert_eq!(COMMAND_MEMORY_SPACE_ENABLE, 0x0002);
    assert_eq!(COMMAND_BUS_MASTER_ENABLE, 0x0004);
}

/// **The command register is the low half of its dword, and a write to it leaves the status
/// half alone.** The status error bits clear when a one is written to them, so writing back the
/// dword as read would clear every error the function had flagged.
#[test]
fn a_command_write_carries_zeros_in_the_status_half() {
    let mut cfg = FakeCfg::new();
    let function = at(0, 1, 0);
    cfg.space.insert((0, 1, 0, COMMAND_DWORD), 0xf910_0002);
    assert_eq!(command(function, &mut cfg), COMMAND_MEMORY_SPACE_ENABLE);
    write_command(
        function,
        &mut cfg,
        COMMAND_MEMORY_SPACE_ENABLE | COMMAND_BUS_MASTER_ENABLE,
    );
    assert_eq!(
        cfg.read32(function, Register::new(COMMAND_DWORD)),
        0x0000_0006
    );
}

/// **The MSI-X capability decodes, and the table size is the field plus one.** The fake's
/// function declares Message Control 0x0002, which is three entries; a decoder that read the
/// field as the count would say two, and would say zero for the very common one-entry table,
/// which reads exactly like a device with no MSI-X at all.
#[test]
fn the_msix_capability_decodes_with_its_table_size_off_by_one_corrected() {
    let capability = msix_capability(at(0, 1, 0), &mut FakeCfg::new())
        .unwrap()
        .expect("the fake declares MSI-X");
    assert_eq!(
        capability,
        MsixCapability {
            capability_offset: 0x70,
            table_entries: 3,
            table_bar: 1,
            table_offset: 0x2000,
            pending_bit_array_bar: 1,
            pending_bit_array_offset: 0x2800,
        }
    );
    assert_eq!(
        (
            capability.capability_offset(),
            capability.table_entries(),
            capability.table_bar(),
            capability.table_offset(),
            capability.pending_bit_array_bar(),
            capability.pending_bit_array_offset()
        ),
        (0x70, 3, 1, 0x2000, 1, 0x2800)
    );
}

/// **An MSI-X capability whose table or pending bit array names a BAR above 5 is refused.**
/// A function has six base address registers, so index 6 or 7 names nothing; a caller that
/// indexed its six BAR slots with it would panic or map the wrong one. The table is checked first.
#[test]
fn an_msix_bar_index_above_five_is_refused() {
    let capability = |table: u32, pending: u32| {
        msix_capability(
            at(0, 1, 0),
            &mut Reads(move |_, offset| match offset {
                COMMAND_DWORD => u32::from(STATUS_CAPABILITIES_LIST) << 16,
                CAPABILITIES_POINTER_DWORD => 0x40,
                0x40 => u32::from(CAPABILITY_ID_MSIX),
                0x44 => 0x2000 | table,
                0x48 => 0x2800 | pending,
                _ => 0,
            }),
        )
    };
    assert!(matches!(capability(5, 5), Ok(Some(_))));
    assert_eq!(
        capability(6, 1),
        Err(MsixCapabilityError::TableBarOutOfRange {
            offset: 0x40,
            bar: 6
        })
    );
    assert_eq!(
        capability(1, 7),
        Err(MsixCapabilityError::PendingBitArrayBarOutOfRange {
            offset: 0x40,
            bar: 7
        })
    );
    assert_eq!(
        capability(7, 7),
        Err(MsixCapabilityError::TableBarOutOfRange {
            offset: 0x40,
            bar: 7
        })
    );
    assert_eq!(
        MsixCapabilityError::TableBarOutOfRange {
            offset: 0x40,
            bar: 6
        }
        .to_string(),
        "MSI-X capability at 0x40 puts its table in base address register 6, which does not exist"
    );
}

/// **An MSI-only function, the shape of an Intel Platform Controller Hub (PCH) xHCI** (a function with
/// MSI and no MSI-X): a power-management capability, then MSI with a 64-bit address, and no MSI-X. The
/// data register moves with the address width, and writing the address's high half into the
/// data register is the bug a 32-bit assumption would make.
#[test]
fn an_msi_only_function_decodes_and_places_its_data_by_width() {
    let function = at(0, 20, 0);
    let mut read = Reads(|_: BusDeviceFunction, o: u32| match o {
        COMMAND_DWORD => u32::from(STATUS_CAPABILITIES_LIST) << 16,
        CAPABILITIES_POINTER_DWORD => 0x70,
        0x70 => 0x01 | 0x80 << 8, // power management, next 0x80
        0x80 => u32::from(CAPABILITY_ID_MSI) | u32::from(MSI_64_BIT | 0x6) << 16, // 64-bit, eight vectors
        _ => 0,
    });
    let msi = msi_capability(function, &mut read)
        .unwrap()
        .expect("the function declares MSI");
    assert_eq!(
        msi,
        MsiCapability {
            capability_offset: 0x80,
            is_64_bit: true
        }
    );
    assert_eq!((msi.capability_offset(), msi.is_64_bit()), (0x80, true));
    assert_eq!(
        (
            msi.message_address_low().offset(),
            msi.message_data_register().offset()
        ),
        (0x84, 0x8c)
    );
    assert_eq!(
        msi.message_address_high().map(Register::offset),
        Some(0x88),
        "a 64-bit capability has the upper address between the low address and the data"
    );
    assert_eq!(msix_capability(function, &mut read), Ok(None));
    let narrow = MsiCapability {
        capability_offset: 0x50,
        is_64_bit: false,
    };
    assert_eq!(narrow.message_data_register().offset(), 0x58);
    assert_eq!(
        narrow.message_address_high(),
        None,
        "a 32-bit capability has no upper address register"
    );
    // A 32-bit MSI capability says so, and a function whose status has no capability list
    // is not walked even when its pointer byte happens to lead to one.
    let mut read32 = Reads(|_: BusDeviceFunction, o: u32| match o {
        COMMAND_DWORD => u32::from(STATUS_CAPABILITIES_LIST) << 16,
        CAPABILITIES_POINTER_DWORD => 0x50,
        0x50 => u32::from(CAPABILITY_ID_MSI),
        _ => 0,
    });
    assert_eq!(msi_capability(function, &mut read32).unwrap(), Some(narrow));
    let mut unlisted = Reads(|_: BusDeviceFunction, o: u32| match o {
        CAPABILITIES_POINTER_DWORD => 0x50,
        0x50 => u32::from(CAPABILITY_ID_MSI),
        _ => 0,
    });
    assert_eq!(msi_capability(function, &mut unlisted).unwrap(), None);
}

/// **The Message Control word is the upper half of the capability's first dword**, for MSI and
/// MSI-X alike. A write keeps the id and next-pointer bytes as they read, so the list stays
/// linked.
#[test]
fn the_message_control_word_is_read_and_written_in_place() {
    let mut cfg = FakeCfg::new();
    let function = at(0, 1, 0);
    let msix = msix_capability(function, &mut cfg).unwrap().unwrap();
    assert_eq!(msix.message_control(function, &mut cfg), 0x0002);
    msix.write_message_control(function, &mut cfg, MSIX_ENABLE | 0x0002);
    assert_eq!(cfg.read32(function, Register::new(0x70)), 0x8002_0011);
    assert_eq!(
        msix.message_control(function, &mut cfg),
        MSIX_ENABLE | 0x0002
    );

    cfg.space.insert(
        (0, 1, 0, 0x70),
        u32::from_le_bytes([CAPABILITY_ID_MSI, 0x00, 0x80, 0x00]),
    );
    let msi = msi_capability(function, &mut cfg).unwrap().unwrap();
    assert!(msi.is_64_bit());
    msi.write_message_control(function, &mut cfg, MSI_64_BIT | MSI_ENABLE);
    assert_eq!(cfg.read32(function, Register::new(0x70)), 0x0081_0005);
    assert_eq!(
        msi.message_control(function, &mut cfg),
        MSI_64_BIT | MSI_ENABLE
    );
}

/// A function with no capability list at all answers `None` rather than walking from a
/// floating-high capability pointer. 00:02.1 (the fake's virtio-rng) has no status bit set.
#[test]
fn a_function_without_a_capability_list_declares_no_msix() {
    assert_eq!(msix_capability(at(0, 2, 1), &mut FakeCfg::new()), Ok(None));
}

/// **A capability list that points at itself terminates.** The walk is a device-supplied
/// linked list read by the kernel during enumeration, so a broken or hostile function must
/// not be able to hang the machine that is bringing it up.
#[test]
fn a_cyclic_capability_list_terminates_instead_of_hanging() {
    let mut device = Watched::new(Reads(|_, off| match off {
        COMMAND_DWORD => 0x0010 << 16,      // capability list present
        CAPABILITIES_POINTER_DWORD => 0x40, // first entry at 0x40
        0x40 => 0x0000_4009,                // a vendor cap whose `next` points back at 0x40
        _ => 0,
    }));
    assert_eq!(msix_capability(at(0, 4, 0), &mut device), Ok(None));
    assert!(device.reads < 128, "the walk did not terminate in 64 hops");
}

/// A function whose status says "no capability list" has none, even with a pointer and a
/// capability sitting where the list would be, and even with other status bits set.
#[test]
fn a_status_without_the_list_bit_hides_a_capability_that_is_there() {
    let read = |present: bool| {
        Reads(move |_: BusDeviceFunction, off: u32| -> u32 {
            match off {
                // Status bit 3 (an interrupt is pending) is set; bit 4 is the list.
                COMMAND_DWORD => (if present { 0x0018u32 } else { 0x0008 }) << 16,
                CAPABILITIES_POINTER_DWORD => 0x40,
                0x40 => 0x0001_0011, // MSI-X, control 1, no next
                _ => 0,
            }
        })
    };
    assert!(matches!(
        msix_capability(at(0, 5, 0), &mut read(true)),
        Ok(Some(_))
    ));
    assert_eq!(msix_capability(at(0, 5, 0), &mut read(false)), Ok(None));
}

/// The two MSI-X control bits are bits 15 and 14 of the Message Control word, as the
/// specification numbers them.
#[test]
fn the_msix_control_bits_are_the_specifications() {
    assert_eq!(MSIX_ENABLE, 0x8000);
    assert_eq!(MSIX_FUNCTION_MASK, 0x4000);
}

/// Every bus number is queued once and handed out once, in order of arrival, whatever the
/// order and however often it is named: the bit for a bus is its own, in the word for its
/// range of 64.
#[test]
fn every_bus_number_is_its_own_bit_in_the_seen_set() {
    let mut q = BusQueue::starting_at(0);
    for bus in (0..=255u8).rev() {
        q.enqueue(bus);
        q.enqueue(bus);
    }
    let mut out = std::vec::Vec::new();
    while let Some(b) = q.next_bus() {
        out.push(b);
        // Bounded, so a queue that stops advancing fails here instead of hanging the suite.
        assert!(
            out.len() <= 256,
            "the queue handed out more buses than exist"
        );
    }
    let mut expect: std::vec::Vec<u8> = vec![0];
    expect.extend((1..=255u8).rev());
    assert_eq!(out, expect);
}

/// **A root other than bus 0 is marked seen as well**, so a bridge naming it cannot queue it a
/// second time.
#[test]
fn a_root_bus_is_queued_once() {
    for root in [5u8, 70, 200] {
        let mut q = BusQueue::starting_at(root);
        q.enqueue(root);
        assert_eq!(q.next_bus(), Some(root));
        assert_eq!(q.next_bus(), None, "root {root} was queued twice");
    }
}

/// One function at 00:05.0 and nothing else, counting reads; past a bound it panics, so a walk
/// that stopped advancing over empty slots fails at once instead of hanging the suite.
struct FifthSlotOnly {
    reads: usize,
}

impl ConfigurationAccess for FifthSlotOnly {
    fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
        let offset = register.offset();
        self.reads += 1;
        assert!(
            self.reads < 1000,
            "the walk is reading the same slots again"
        );
        match (function == at(0, 5, 0), offset) {
            (true, VENDOR_ID_DWORD) => 0x1042_1af4,
            (false, VENDOR_ID_DWORD) => 0xffff_ffff,
            _ => 0,
        }
    }
    fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
}

/// **An empty slot costs one read and the walk moves past it**: five empty devices before the
/// one present, and the walk finds that one.
#[test]
fn the_walk_moves_past_empty_slots() {
    let mut access = FifthSlotOnly { reads: 0 };
    let found: Vec<_> = walk(&mut access, SegmentGroup::ZERO, 0, 1)
        .unwrap()
        .collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].bus_device_function(), at(0, 5, 0));
}

/// **Both iterators describe their position in `Debug`**, which is what a caller sees when it
/// prints one mid-walk.
#[test]
fn the_iterators_describe_themselves() {
    let mut access = FifthSlotOnly { reads: 0 };
    let walking = format!("{:?}", walk(&mut access, SegmentGroup::ZERO, 0, 1).unwrap());
    assert!(
        walking.starts_with("Walk {") && walking.contains("ceiling: 1"),
        "{walking}"
    );
    let mut access = FifthSlotOnly { reads: 0 };
    let bars = format!("{:?}", read_bars(at(0, 5, 0), &mut access).unwrap());
    assert!(
        bars.starts_with("Bars {") && bars.contains("slot: 0"),
        "{bars}"
    );
}

/// **The MSI walk ends on a cycle and on a list that never names MSI**, in at most 64 hops, the
/// same discipline as the other two walks.
#[test]
fn the_message_signaled_interrupt_walk_ends_on_a_cyclic_list() {
    let mut cyclic = Watched::new(Reads(|_: BusDeviceFunction, o: u32| match o {
        COMMAND_DWORD => u32::from(STATUS_CAPABILITIES_LIST) << 16,
        CAPABILITIES_POINTER_DWORD => 0x50,
        0x50 => 0x01 | 0x50 << 8, // power management whose next is itself
        _ => 0,
    }));
    assert_eq!(msi_capability(at(0, 1, 0), &mut cyclic).unwrap(), None);
    assert_eq!(cyclic.reads, 2 + 64);
}

/// **Each accessor answers its own field.** The other tests read fields whose values happen to
/// equal a constant (a bridge on bus 0, a table in BAR 1, a 64-bit MSI), so these values are
/// chosen to differ from every constant an accessor could be replaced by.
#[test]
fn each_accessor_answers_its_own_field() {
    let buses = BridgeBuses {
        primary: 3,
        secondary: 4,
        subordinate: 9,
    };
    assert_eq!(
        (buses.primary(), buses.secondary(), buses.subordinate()),
        (3, 4, 9)
    );

    let mut found = Vec::new();
    found.extend(walk(&mut FakeCfg::new(), SegmentGroup::ZERO, 0, 256).unwrap());
    let multifunction = found
        .iter()
        .find(|f| f.bus_device_function() == at(0, 2, 0))
        .expect("the fixture's multifunction device is found");
    assert_eq!(multifunction.header_type(), 0);
    assert!(multifunction.is_multifunction());

    let msix = MsixCapability {
        capability_offset: 0x70,
        table_entries: 3,
        table_bar: 4,
        table_offset: 0x2000,
        pending_bit_array_bar: 5,
        pending_bit_array_offset: 0x2800,
    };
    assert_eq!((msix.table_bar(), msix.pending_bit_array_bar()), (4, 5));

    let narrow = MsiCapability {
        capability_offset: 0x50,
        is_64_bit: false,
    };
    assert!(!narrow.is_64_bit());
}

/// **A caller that stops the walk stops the reads.** Taking the first function reads the empty
/// slot before it and that one function, and not the rest of bus 0, which the callback the walk
/// used to take could not do.
#[test]
fn the_walk_reads_nothing_past_where_the_caller_stops() {
    let mut cfg = Watched::new(FakeCfg::new());
    let first = walk(&mut cfg, SegmentGroup::ZERO, 0, 256)
        .unwrap()
        .next()
        .map(|f| f.bus_device_function());
    assert_eq!(first, Some(at(0, 1, 0)));
    // The empty slot 0 costs one read, and device 1 costs the two reads before its functions and
    // the three of function 0, as `an_empty_slot_costs_one_configuration_read` counts them.
    assert_eq!(cfg.reads, 1 + 2 + 3);
}

/// **A walk starts at the root bus it is given**, and descends only to buses above it: from bus 1
/// of the bridged fixture it finds the controller there and never reads bus 0.
#[test]
fn a_walk_from_another_root_bus_reads_only_behind_it() {
    let mut cfg = Watched::new(BridgedCfg::new());
    let found: Vec<_> = walk(&mut cfg, SegmentGroup::ZERO, 1, 256)
        .unwrap()
        .map(|f| f.bus_device_function())
        .collect();
    assert_eq!(found, vec![at(1, 0, 0)]);
    assert!(cfg.read_bus_0.is_none(), "the walk read bus 0");
}

/// **A bridge naming a bus below its own is reported but not entered**: bus numbers grow away
/// from the root, so a walk from bus 5 never reaches bus 3, even when a bridge on bus 5 names it
/// and the ceiling would let the walk read it.
#[test]
fn a_bridge_naming_a_lower_bus_is_not_entered() {
    let mut cfg = BridgedCfg::new();
    cfg.function((3, 0, 0), 0x1234_8086, 0x01_08_02, 0x00);
    cfg.function((5, 0, 0), 0xa334_8086, 0x06_04_00, 0x01);
    // primary 5, secondary 3, subordinate 3.
    cfg.space
        .insert((5, 0, 0, BUS_NUMBERS_DWORD), 0x00_03_03_05);
    let found: Vec<_> = walk(&mut cfg, SegmentGroup::ZERO, 5, 6).unwrap().collect();
    assert_eq!(found.len(), 1, "only the bridge on bus 5: {found:?}");
    assert_eq!(found[0].bridge().unwrap().secondary(), 3);
}

/// **Both iterators keep the standard contract**: `Bars` gives a bound before its first step and
/// an exact count after it, and each iterator answers `None` again once it has ended.
#[test]
fn the_iterators_keep_the_standard_contract() {
    let mut cfg = ProbeTable::new([(0x4000_0000, 0xffff_f000); 6]);
    let mut bars = read_bars(at(0, 0, 0), &mut cfg).unwrap();
    assert_eq!(bars.size_hint(), (0, Some(6)));
    bars.next();
    assert_eq!(bars.size_hint(), (5, Some(5)));
    assert_eq!(bars.by_ref().count(), 5);
    assert!(bars.next().is_none() && bars.next().is_none());

    let mut cfg = BridgedCfg::new();
    let mut functions = walk(&mut cfg, SegmentGroup::ZERO, 0, 256).unwrap();
    assert_eq!(functions.by_ref().count(), 3);
    assert!(functions.next().is_none() && functions.next().is_none());
}

/// **A caller that stops at a 64-bit BAR has had its two registers probed and no more.**
#[test]
fn a_caller_stopping_at_a_64_bit_bar_probes_its_pair_alone() {
    let mut slots = [(0, 0); 6];
    // A 64-bit memory BAR of 8 KiB at 0x1_c000_0000 in slots 0 and 1, then a 32-bit one.
    slots[0] = (0xc000_0004, 0xffff_e004);
    slots[1] = (0x1, 0xffff_ffff);
    slots[2] = (0x5000_0000, 0xffff_f000);
    let mut device = ProbeTable::new(slots);
    let first = read_bars(at(0, 0, 0), &mut device).unwrap().next();
    assert_eq!(
        first,
        Some(Ok(BarSlot::Bar(memory_bar(0x1_c000_0000, 0x2000, true))))
    );
    assert_eq!(device.highest, bar_offset(1));
}

/// **A root bus at or above the ceiling is not mapped, so the walk reads nothing at all.**
#[test]
fn a_root_bus_at_the_ceiling_reads_nothing() {
    let mut cfg = Watched::new(BridgedCfg::new());
    assert_eq!(walk(&mut cfg, SegmentGroup::ZERO, 1, 1).unwrap().count(), 0);
    assert_eq!(walk(&mut cfg, SegmentGroup::ZERO, 0, 0).unwrap().count(), 0);
    assert_eq!(cfg.reads, 0);
}

/// **The one-slot read answers every slot as the iterator does**, on the fixtures with a 64-bit
/// BAR in the first slot and in the last pair, on a bridge, and on a header layout this crate
/// does not know; and refuses the slot past the header's last.
#[test]
fn read_bar_agrees_with_read_bars_on_every_slot() {
    let bridge = {
        let mut slots = [(0, 0); 6];
        slots[0] = (0x4000_0000, 0xffff_f000);
        slots[1] = (0b100, 0xffff_f004);
        let mut device = ProbeTable::new(slots);
        device.header_type = HEADER_TYPE_BRIDGE;
        device
    };
    let unknown = {
        let mut device = ProbeTable::new([(0x4000_0000, 0xffff_f000); 6]);
        device.header_type = 2;
        device
    };
    let mut fake = FakeCfg::new();
    for (function, slots) in [(at(0, 1, 0), 6), (at(0, 3, 0), 6)] {
        let all: Vec<_> = read_bars(function, &mut fake).unwrap().collect();
        assert_eq!(all.len(), slots);
        for (slot, answer) in all.into_iter().enumerate() {
            assert_eq!(read_bar(function, &mut fake, slot), answer, "slot {slot}");
        }
        assert_eq!(
            read_bar(function, &mut fake, slots),
            Err(BarError::SlotOutOfRange { slot: slots })
        );
    }
    for (mut device, slots) in [(bridge, 2), (unknown, 0)] {
        let all: Vec<_> = read_bars(at(0, 0, 0), &mut device).unwrap().collect();
        assert_eq!(all.len(), slots);
        for (slot, answer) in all.into_iter().enumerate() {
            assert_eq!(read_bar(at(0, 0, 0), &mut device, slot), answer);
        }
        assert_eq!(
            read_bar(at(0, 0, 0), &mut device, slots),
            Err(BarError::SlotOutOfRange { slot: slots })
        );
    }
}

/// **Each slot answers what it is**: a sized BAR, the upper half of the BAR before it, or an
/// unimplemented register. An upper half whose own bits read as a 64-bit type is still an upper
/// half, and the slot after it is a BAR of its own.
#[test]
fn each_slot_says_what_it_holds() {
    let mut slots = [(0, 0); 6];
    slots[0] = (0x4000_0004, 0xffff_f004);
    slots[1] = (0b100, 0xffff_ffff); // an upper half whose bits read as a 64-bit type
    slots[2] = (0x5000_0000, 0xffff_f000);
    let mut device = ProbeTable::new(slots);
    let all: Vec<_> = read_bars(at(0, 0, 0), &mut device).unwrap().collect();
    assert_eq!(
        all,
        vec![
            Ok(BarSlot::Bar(memory_bar(0x4_4000_0000, 0x1000, true))),
            Ok(BarSlot::UpperHalf),
            Ok(BarSlot::Bar(memory_bar(0x5000_0000, 0x1000, false))),
            Ok(BarSlot::Unimplemented),
            Ok(BarSlot::Unimplemented),
            Ok(BarSlot::Unimplemented),
        ]
    );
    assert_eq!(
        read_bar(at(0, 0, 0), &mut device, 2),
        Ok(BarSlot::Bar(memory_bar(0x5000_0000, 0x1000, false)))
    );
}

/// **A refused 64-bit BAR still owns its upper half**, so the register after it is not sized as a
/// BAR of its own: the refusal is in the BAR's slot and the next slot is its upper half.
#[test]
fn a_refused_64_bit_bar_keeps_its_upper_half() {
    let mut slots = [(0, 0); 6];
    slots[0] = (0b100, 0xefff_0004); // a hole in the writable bits
    slots[1] = (0, 0xffff_ffff);
    let mut device = ProbeTable::new(slots);
    let all: Vec<_> = read_bars(at(0, 0, 0), &mut device)
        .unwrap()
        .take(2)
        .collect();
    assert_eq!(
        all,
        vec![
            Err(BarError::MaskNotContiguous {
                offset: bar_offset(0)
            }),
            Ok(BarSlot::UpperHalf),
        ]
    );
    assert_eq!(
        read_bar(at(0, 0, 0), &mut device, 1),
        Ok(BarSlot::UpperHalf)
    );
}

/// **Finding an upper half costs reads and no probe**: the one-slot read of slot 1 reads the
/// header type and slot 0, and writes nothing.
#[test]
fn an_upper_half_is_found_without_a_probe() {
    let mut slots = [(0, 0); 6];
    slots[0] = (0x4000_0004, 0xffff_f004);
    let mut device = ProbeTable::new(slots);
    assert_eq!(
        read_bar(at(0, 0, 0), &mut device, 1),
        Ok(BarSlot::UpperHalf)
    );
    assert_eq!(device.highest, bar_offset(0));
    assert_eq!(device.writes, 0);
}

/// **A caller that stops the iterator stops the probes**: the first slot probes slot 0 and no
/// register after it.
#[test]
fn the_bar_iterator_probes_nothing_past_where_the_caller_stops() {
    let mut slots = [(0x4000_0000, 0xffff_f000); 6];
    slots[1] = (0x5000_0000, 0xffff_f000);
    let mut device = ProbeTable::new(slots);
    let first = read_bars(at(0, 0, 0), &mut device).unwrap().next();
    assert_eq!(
        first,
        Some(Ok(BarSlot::Bar(memory_bar(0x4000_0000, 0x1000, false))))
    );
    assert_eq!(device.highest, bar_offset(0));
}

/// A bridge of [`answers_every_device_number`]: its bus, its secondary bus and its capability.
type Port = (u8, u8, Option<(u32, u32)>);

/// A machine in which every device behind a port answers to every device number on its bus, as it
/// does when the port forwards them all. `ports` are bridges, each at device 0 of its bus, and bus
/// `leaf` holds one endpoint. A port's capability is the first dword and the Device Control 2 dword
/// of its PCI Express capability, or `None` for a conventional bridge.
fn answers_every_device_number(ports: &'static [Port], leaf: u8) -> impl ConfigurationAccess {
    Reads(move |function: BusDeviceFunction, offset: u32| {
        if function.function() != 0 {
            return u32::MAX;
        }
        if function.bus() == leaf {
            return match offset {
                VENDOR_ID_DWORD => 0x5009_15b7,
                CLASS_REVISION_DWORD => CLASS_NON_VOLATILE_MEMORY_EXPRESS << 8,
                _ => 0,
            };
        }
        let Some((bus, secondary, capability)) = ports.iter().find(|port| port.0 == function.bus())
        else {
            return u32::MAX;
        };
        if function.device() != 0 {
            return u32::MAX;
        }
        match (offset, capability) {
            (VENDOR_ID_DWORD, _) => 0x1111_1556,
            (CLASS_REVISION_DWORD, _) => 0x06_04_00 << 8,
            (HEADER_TYPE_DWORD, _) => u32::from(HEADER_TYPE_BRIDGE) << 16,
            (BUS_NUMBERS_DWORD, _) => u32::from(*secondary) << 8 | u32::from(*bus),
            (COMMAND_DWORD, Some(_)) => 0x0010_0000,
            // The power management capability comes first, so the list is walked, not peeked at.
            (CAPABILITIES_POINTER_DWORD, Some(_)) => 0x40,
            (0x40, Some(_)) => 0x5001,
            (0x50, Some((head, _))) => *head,
            (0x78, Some((_, control))) => *control,
            _ => 0,
        }
    })
}

/// How many functions of bus `leaf` a walk finds.
fn found_on(ports: &'static [Port], leaf: u8) -> usize {
    walk(
        &mut answers_every_device_number(ports, leaf),
        SegmentGroup::ZERO,
        0,
        256,
    )
    .unwrap()
    .filter(|found| found.bus_device_function().bus() == leaf)
    .count()
}

/// **One device behind a PCI Express port is found once**, whatever its link answers: a root port
/// (4), a switch's downstream port (6) and a PCI-to-PCI-Express bridge (8) each lead to device 0
/// alone.
#[test]
fn a_device_behind_a_downstream_port_is_found_once() {
    assert_eq!(found_on(&[(0, 1, Some((0x0042_0010, 0)))], 1), 1);
    assert_eq!(found_on(&[(0, 1, Some((0x0062_0010, 0)))], 1), 1);
    assert_eq!(found_on(&[(0, 1, Some((0x0082_0010, 0)))], 1), 1);
}

/// **A bus that may hold 32 devices is scanned for 32**: the bus inside a switch, behind its
/// upstream port (5); the conventional bus behind a PCI Express to PCI bridge (7); and the bus
/// behind a bridge with no PCI Express capability at all.
#[test]
fn a_bus_that_is_not_a_link_is_scanned_in_full() {
    assert_eq!(found_on(&[(0, 1, Some((0x0052_0010, 0)))], 1), 32);
    assert_eq!(found_on(&[(0, 1, Some((0x0072_0010, 0)))], 1), 32);
    assert_eq!(found_on(&[(0, 1, None)], 1), 32);
}

/// The rule is each bus's own: a root port, the switch's upstream port behind it, and then a bus of
/// that switch which may hold 32 downstream ports.
#[test]
fn a_switch_behind_a_root_port_has_its_bus_scanned_in_full() {
    const ROOT_PORT: Option<(u32, u32)> = Some((0x0042_0010, 0));
    const UPSTREAM: Option<(u32, u32)> = Some((0x0052_0010, 0));
    assert_eq!(found_on(&[(0, 64, ROOT_PORT), (64, 65, UPSTREAM)], 65), 32);
    assert_eq!(found_on(&[(0, 64, UPSTREAM), (64, 130, ROOT_PORT)], 130), 1);
}

/// A port that forwards Alternative Routing-ID Interpretation function numbers is scanned in
/// full, because the device number is the top of a function number there. Only Device Control 2 bit
/// 5 says so, and a version 1 capability has no such register.
#[test]
fn a_port_that_forwards_ari_functions_is_scanned_in_full() {
    assert_eq!(found_on(&[(0, 1, Some((0x0042_0010, 1 << 5)))], 1), 32);
    assert_eq!(found_on(&[(0, 1, Some((0x0042_0010, !(1 << 5))))], 1), 1);
    assert_eq!(found_on(&[(0, 1, Some((0x0041_0010, 1 << 5)))], 1), 1);
}

/// Two bridges that name one bus are a firmware error; the first one's scan of it stands, so a later
/// root port cannot hide the devices of a conventional bus.
#[test]
fn a_second_bridge_cannot_narrow_a_bus_already_queued() {
    struct Two;
    impl ConfigurationAccess for Two {
        fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
            let offset = register.offset();
            match (
                function.bus(),
                function.device(),
                function.function(),
                offset,
            ) {
                (0, 0 | 1, 0, VENDOR_ID_DWORD) | (1, _, 0, VENDOR_ID_DWORD) => 0x1111_1556,
                (0, 0 | 1, 0, HEADER_TYPE_DWORD) => u32::from(HEADER_TYPE_BRIDGE) << 16,
                (0, 0 | 1, 0, BUS_NUMBERS_DWORD) => 0x0001_0100,
                (0, 1, 0, COMMAND_DWORD) => 0x0010_0000,
                (0, 1, 0, CAPABILITIES_POINTER_DWORD) => 0x40,
                (0, 1, 0, 0x40) => 0x0042_0010,
                (0, 0 | 1, 0, _) | (1, _, 0, _) => 0,
                _ => u32::MAX,
            }
        }
        fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
    }
    assert_eq!(
        walk(&mut Two, SegmentGroup::ZERO, 0, 256).unwrap().count(),
        2 + 32
    );
}

/// A function that firmware left with decoding enabled keeps it off while a register holds all
/// ones, and has it back when the probe ends.
#[test]
fn sizing_a_register_clears_decoding_for_the_probe_and_restores_it() {
    struct Recorder {
        inner: FakeCfg,
        command_writes: Vec<u32>,
        decoding_during_all_ones: Vec<bool>,
    }
    impl ConfigurationAccess for Recorder {
        fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
            self.inner.read32(function, register)
        }
        fn write32(&mut self, function: BusDeviceFunction, register: Register<u32>, value: u32) {
            let offset = register.offset();
            if offset == COMMAND_DWORD {
                self.command_writes.push(value);
            }
            if value == u32::MAX && (BAR0_DWORD..BAR0_DWORD + 24).contains(&offset) {
                let command = self.inner.read32(function, Register::new(COMMAND_DWORD)) as u16;
                self.decoding_during_all_ones.push(
                    command & (COMMAND_MEMORY_SPACE_ENABLE | COMMAND_INPUT_OUTPUT_SPACE_ENABLE)
                        != 0,
                );
            }
            self.inner.write32(function, register, value);
        }
    }
    let function = at(0, 1, 0);
    let mut inner = FakeCfg::new();
    // Memory and I/O decoding on, bus mastering on, capability list in the status half.
    inner.space.insert((0, 1, 0, 0x04), (0x0010 << 16) | 0b111);
    let mut access = Recorder {
        inner,
        command_writes: Vec::new(),
        decoding_during_all_ones: Vec::new(),
    };
    let slot = read_bar(function, &mut access, 0).unwrap();
    assert!(matches!(slot, BarSlot::Bar(_)));
    assert_eq!(access.command_writes, [0b100, 0b111]);
    assert_eq!(access.decoding_during_all_ones, [false]);
    assert_eq!(command(function, &mut access.inner), 0b111);
}

/// A function with decoding already off sees no command write at all.
#[test]
fn sizing_a_register_leaves_the_command_alone_when_decoding_is_off() {
    struct Counter(FakeCfg, usize);
    impl ConfigurationAccess for Counter {
        fn read32(&mut self, function: BusDeviceFunction, register: Register<u32>) -> u32 {
            self.0.read32(function, register)
        }
        fn write32(&mut self, function: BusDeviceFunction, register: Register<u32>, value: u32) {
            let offset = register.offset();
            self.1 += usize::from(offset == COMMAND_DWORD);
            self.0.write32(function, register, value);
        }
    }
    let mut access = Counter(FakeCfg::new(), 0);
    let _ = read_bars(at(0, 1, 0), &mut access).unwrap().count();
    assert_eq!(access.1, 0);
}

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
    assert_eq!(entries[0].first_dword() & 0xff, 0x09);
}

#[test]
fn capability_entries_end_on_a_list_that_points_at_itself() {
    struct Loop;
    impl ConfigurationAccess for Loop {
        fn read32(&mut self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
            let offset = register.offset();
            match offset {
                0x04 => 1 << 20,
                0x34 => 0x40,
                _ => 0x4000 | 0x05, // identifier 5, next entry 0x40
            }
        }
        fn write32(&mut self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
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
