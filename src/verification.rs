//! Machine-checked proofs, run with `cargo kani`.
//!
//! A hostile or broken PCI function can return any bytes through the configuration access, and
//! the decode runs in the kernel, so the properties proved are the hostile-input ones: the walks
//! are total and a cycle in a capability list terminates. [`BusQueue`], which [`walk`] indexes by
//! what a device said, is proved for every sequence firmware could write, which no fixture can
//! show. The scan loops are bounded by literals and not proved: a bounded model checker does not
//! finish unrolling 256 buses of 32 devices, and the queue's bound settles the only part a device
//! controls. A harness of [`walk`] itself on a two-bus machine was tried and stopped after more
//! than twelve CPU-minutes without a result, so it is not kept.

use core::cell::{Cell, RefCell};

use super::*;

/// A device that answers every read with arbitrary bytes and ignores every write.
struct AnyDevice;

impl ConfigurationAccess for AnyDevice {
    fn read_u32(&self, _: BusDeviceFunction, _: Register<u32>) -> u32 {
        kani::any()
    }
    fn write_u32(&self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
}

/// Any function the type admits.
fn any_function() -> BusDeviceFunction {
    let made = BusDeviceFunction::new(kani::any(), kani::any(), kani::any());
    kani::assume(made.is_ok());
    made.unwrap()
}

/// Falsification: replayable `falsifications/verification.enhanced_configuration_access_mechanism_offset_stays_inside_the_window.patch`
/// **ECAM addressing stays inside the window, and every value the constructor accepts names
/// its own page.** Any bus, device and function the constructor accepts has its config page
/// below the 256-bus window size (`0x1000_0000`), so `ecam_base + enhanced_configuration_access_mechanism_offset() + off` for
/// off < 4096 cannot escape a correctly-sized mapping; and two different functions never share
/// a page. This is the arithmetic the kernel's volatile accessors trust.
#[kani::proof]
fn enhanced_configuration_access_mechanism_offset_stays_inside_the_window() {
    let (bus, device, function) = (kani::any(), kani::any(), kani::any());
    match BusDeviceFunction::new(bus, device, function) {
        Ok(made) => {
            assert!(device < 32 && function < 8);
            assert!(made.enhanced_configuration_access_mechanism_offset() + 0xfff < 0x1000_0000);
            let other = any_function();
            assert!(
                (made.enhanced_configuration_access_mechanism_offset()
                    == other.enhanced_configuration_access_mechanism_offset())
                    == (made == other)
            );
            assert!((made.requester_id() == other.requester_id()) == (made == other));
        }
        Err(_) => assert!(device >= 32 || function >= 8),
    }
}

/// Falsification: replayable `falsifications/verification.the_constructor_admits_exactly_the_numbers_that_fit.patch`
/// **The constructor admits exactly the numbers that fit their fields**, and hands them back
/// unchanged. A device number above 31 or a function number above 7 is refused with the
/// variant that names it, so no value of the type is a second name for another function.
#[kani::proof]
fn the_constructor_admits_exactly_the_numbers_that_fit() {
    let (bus, device, function) = (kani::any(), kani::any(), kani::any());
    match BusDeviceFunction::new(bus, device, function) {
        Ok(made) => {
            assert!(device < 32 && function < 8);
            assert!((made.bus(), made.device(), made.function()) == (bus, device, function));
        }
        Err(BusDeviceFunctionError::DeviceOutOfRange { device: refused }) => {
            assert!(device >= 32 && refused == device);
        }
        Err(BusDeviceFunctionError::FunctionOutOfRange { function: refused }) => {
            assert!(device < 32 && function >= 8 && refused == function);
        }
    }
}

/// A window into one segment group that counts the reads it answers.
struct WindowToOneSegment {
    serves: SegmentGroup,
    reads: Cell<u32>,
}

impl ConfigurationAccess for WindowToOneSegment {
    fn segment_group(&self) -> SegmentGroup {
        self.serves
    }
    fn read_u32(&self, _: BusDeviceFunction, _: Register<u32>) -> u32 {
        self.reads.set(self.reads.get() + 1);
        kani::any()
    }
    fn write_u32(&self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
}

/// Falsification: replayable `falsifications/verification.a_walk_of_another_segment_group_is_refused.patch`
/// **A walk of a segment group its access does not serve is refused, names both segment groups,
/// and answers no read**, where a walk of the one it serves is accepted and still reads nothing
/// until it is iterated. That comparison is the whole guard: without it the walk addresses the
/// wrong window, which answers some other function rather than faulting, so nothing downstream can
/// tell the two machines apart.
#[kani::proof]
fn a_walk_of_another_segment_group_is_refused() {
    let serves = SegmentGroup::new(kani::any());
    let walked = SegmentGroup::new(kani::any());
    let (root_bus, ceiling) = (kani::any(), kani::any());
    let window = WindowToOneSegment {
        serves,
        reads: Cell::new(0),
    };
    match walk(&window, walked, root_bus, ceiling) {
        Ok(_) => assert!(walked == serves && window.reads.get() == 0),
        Err(SegmentGroupError::NotServed { named, served }) => {
            assert!(walked != serves && named == walked && served == serves);
            assert!(window.reads.get() == 0);
        }
    }
}

/// Falsification: replayable `falsifications/verification.the_interrupt_pin_register_is_read_as_a_pin_or_refused.patch`
/// **The Interrupt Pin register reads as the pin it encodes, none, or a refusal**, for any
/// value at all: 0 is no pin, 1 to 4 are the pin whose discriminant is that value, and every
/// value above 4 is refused as reserved and carries the value read.
#[kani::proof]
fn the_interrupt_pin_register_is_read_as_a_pin_or_refused() {
    let register: u32 = kani::any();
    let value = (register >> 8) as u8;
    match interrupt_pin(any_function(), &Reads(register)) {
        Ok(None) => assert!(value == 0),
        Ok(Some(pin)) => assert!(pin as u8 == value),
        Err(InterruptPinError::Reserved { value: refused }) => {
            assert!(value > 4 && refused == value);
        }
    }
}

/// A device that answers every read with the same dword.
struct Reads(u32);

impl ConfigurationAccess for Reads {
    fn read_u32(&self, _: BusDeviceFunction, _: Register<u32>) -> u32 {
        self.0
    }
    fn write_u32(&self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
}

/// Falsification: replayable `falsifications/verification.the_swizzle_is_a_rotation_of_the_four_pins.patch`
/// **The swizzle is a rotation of the four pins.** For any function, the four pins land on
/// four different pins, so no two pins of one device share a line, and the rotation is by the
/// device number modulo 4: pin A of device `d` lands `d % 4` pins on.
#[kani::proof]
#[doc(alias = "irq")]
fn the_swizzle_is_a_rotation_of_the_four_pins() {
    let function = any_function();
    let pins = [
        InterruptPin::A,
        InterruptPin::B,
        InterruptPin::C,
        InterruptPin::D,
    ];
    let i: usize = kani::any();
    let j: usize = kani::any();
    kani::assume(i < 4 && j < 4 && i != j);
    assert!(pins[i].swizzle(function) != pins[j].swizzle(function));
    assert!(InterruptPin::A.swizzle(function) as u8 == function.device() % 4 + 1);
}

/// The proof harness `read_base_address_registers_is_total_for_any_device` (`read_base_address_registers_is_total_for_any_device`, PCI Local Bus Specification 3.0, section 6.2.5.1).
///
/// Falsification: replayable `falsifications/verification.read_base_address_registers_is_total_for_any_device.patch`
/// **`read_base_address_registers` is total for any device responses, yields at most six slots, and every BAR
/// it returns can be used.**
/// The access returns arbitrary values on every call, standing in for a device that answers
/// the size probe with garbage; the decode must never panic, and each BAR it keeps has a
/// power-of-two size and an end that does not overflow, which is what the kernel's placement
/// and bounds arithmetic rely on.
#[kani::proof]
#[kani::unwind(8)]
#[doc(alias = "read_bars_is_total_for_any_device")]
fn read_base_address_registers_is_total_for_any_device() {
    let mut slots = 0;
    for answer in read_base_address_registers(any_function(), &AnyDevice).unwrap() {
        slots += 1;
        assert!(slots <= 6);
        let Ok(BaseAddressRegisterSlot::Sized(base_address_register)) = answer else {
            continue;
        };
        let least = match base_address_register.space {
            BaseAddressRegisterSpace::Memory => 16,
            BaseAddressRegisterSpace::Io => 4,
        };
        assert!(
            base_address_register.size_bytes.is_power_of_two()
                && base_address_register.size_bytes >= least
        );
        assert!(
            base_address_register
                .base_physical_address
                .checked_add(base_address_register.size_bytes)
                .is_some()
        );
    }
}

/// A function's first 64 bytes as sixteen registers of any value, each with any mask the
/// all-ones probe reads back. Unlike [`AnyDevice`] it answers the same read the same way every
/// time, so two readers of it can be compared.
#[derive(Clone)]
struct AnyHeader {
    values: [u32; 16],
    masks: [u32; 16],
    probing: RefCell<[bool; 16]>,
}

impl ConfigurationAccess for AnyHeader {
    fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
        let offset = register.offset();
        let i = (offset / 4) as usize;
        if i >= 16 {
            0
        } else if self.probing.borrow()[i] {
            self.masks[i]
        } else {
            self.values[i]
        }
    }
    fn write_u32(&self, _: BusDeviceFunction, register: Register<u32>, value: u32) {
        let offset = register.offset();
        let i = (offset / 4) as usize;
        if i < 16 {
            self.probing.borrow_mut()[i] = value == u32::MAX;
        }
    }
}

/// Falsification: replayable `falsifications/verification.one_slot_reads_as_the_iterator_reads_it.patch`
/// **[`read_base_address_register`] answers each slot as [`read_base_address_registers`] answers it**, for any header. The
/// iterator learns that a slot is an upper half from the slot it just probed; the one-slot
/// read learns it from the registers before the slot, and a register that is itself an upper
/// half can hold any bits, a 64-bit type included. A slot the header lacks is refused by the
/// one and never reached by the other.
#[kani::proof]
#[kani::unwind(8)]
fn one_slot_reads_as_the_iterator_reads_it() {
    let header = AnyHeader {
        values: kani::any(),
        masks: kani::any(),
        probing: RefCell::new([false; 16]),
    };
    let function = any_function();
    let slot: usize = kani::any();
    kani::assume(slot <= 6);
    let one = read_base_address_register(function, &header.clone(), slot);
    let all = read_base_address_registers(function, &header.clone())
        .unwrap()
        .nth(slot);
    match one {
        Err(BaseAddressRegisterError::SlotOutOfRange { slot: refused }) => {
            assert!(refused == slot && all.is_none());
        }
        answer => assert!(all == Some(answer)),
    }
}

/// The proof harness `a_base_address_register_size_is_where_the_writable_bits_begin` (`a_base_address_register_size_is_where_the_writable_bits_begin`, PCI Local Bus Specification 3.0, section 6.2.5.1).
///
/// Falsification: replayable `falsifications/verification.a_base_address_register_size_is_where_the_writable_bits_begin.patch`
/// **A BAR size is the boundary between the bits a device ignores and the bits it decodes.**
/// For any mask of any width: when a size comes back, every address bit at or above it is
/// writable and every one below it is not, so the size is exactly the region the mask
/// describes. And every mask that does describe a region, the width's address bits from some
/// power of two up, gets that size back rather than a refusal.
#[kani::proof]
#[doc(alias = "a_bar_size_is_where_the_writable_bits_begin")]
fn a_base_address_register_size_is_where_the_writable_bits_begin() {
    let decode_bits = match kani::any::<u8>() % 4 {
        0 => BASE_ADDRESS_REGISTER_DECODE_BITS_64,
        1 => BASE_ADDRESS_REGISTER_DECODE_BITS_32,
        2 => BASE_ADDRESS_REGISTER_DECODE_BITS_INPUT_OUTPUT,
        _ => BASE_ADDRESS_REGISTER_DECODE_BITS_INPUT_OUTPUT_16,
    };
    let mask = kani::any::<u64>() & decode_bits;
    if let Ok(size) = size_from_mask(mask, decode_bits) {
        let bit: u32 = kani::any();
        kani::assume(bit < 64 && decode_bits & (1 << bit) != 0);
        assert_eq!(mask & (1 << bit) != 0, (1u64 << bit) >= size);
    }

    let shift: u32 = kani::any();
    kani::assume((2..64).contains(&shift) && decode_bits & (1 << shift) != 0);
    let region = 1u64 << shift;
    assert_eq!(
        size_from_mask(decode_bits & !(region - 1), decode_bits),
        Ok(region)
    );
}

/// Falsification: replayable `falsifications/verification.the_capability_walk_terminates_on_any_device.patch`
/// **The capability walk terminates and never panics, even on a cyclic list.** The
/// access returns arbitrary values, standing in for a device whose capability pointers
/// form any graph at all; the walk visits at most 64 entries and the iterator yields at
/// most that many. This is the bounded-walk discipline proved rather than argued.
#[kani::proof]
#[kani::unwind(66)]
fn the_capability_walk_terminates_on_any_device() {
    let mut entries = 0u32;
    for _ in capability_entries(any_function(), &AnyDevice).unwrap() {
        entries += 1;
    }
    assert!(entries <= 64);
}

/// Falsification: replayable `falsifications/verification.one_extended_capability_step_keeps_the_walk_inside_its_space.patch`
/// **One step of the extended capability walk keeps it inside the extended space and spends one
/// of its 480 hops.** From any state the walk can reach (the next entry at zero, or at a
/// dword-aligned offset from `0x100` to `0xffc`, after fewer than 481 hops) and over a device that
/// answers with arbitrary bytes, a step yields an entry at that offset or ends the walk, leaves the
/// walk in such a state again, and raises the hop count by one when it yields. A hop count that
/// rises every step and stops at 480 ends any list, a cycle included; proving the step instead of
/// unrolling 480 of them is what fits the model checker's memory.
#[kani::proof]
fn one_extended_capability_step_keeps_the_walk_inside_its_space() {
    let at: u32 = kani::any();
    let hops: usize = kani::any();
    kani::assume(at == 0 || ((0x100..=0xffc).contains(&at) && at.is_multiple_of(4)));
    kani::assume(hops <= 480);
    let mut walk = crate::extended::walk_in_state(any_function(), &AnyDevice, at, hops);
    let entry = walk.next();
    let (after_at, after_hops) = walk.state();
    let after_at = after_at.unwrap();
    assert!(after_at == 0 || ((0x100..=0xffc).contains(&after_at) && after_at.is_multiple_of(4)));
    match entry {
        Some(entry) => {
            assert!(entry.offset() == at && at != 0);
            assert!(after_hops == hops + 1 && after_hops <= 480);
        }
        None => assert!(after_at == 0 && after_hops <= 480),
    }
}

/// Falsification: replayable `falsifications/verification.the_message_signaled_interrupt_extended_walk_terminates_and_bounds_its_table_size.patch`
/// **The MSI-X capability walk terminates and its decoded capability is in range**, on any
/// device response at all. The size field is eleven bits plus one, so the result is
/// `1..=2048` and the `+ 1` cannot overflow a `u16`. A device that answers every config read with garbage must still leave the
/// kernel with a bounded, non-panicking answer, because this walk runs during enumeration of
/// hardware nobody has vetted.
#[kani::proof]
#[kani::unwind(66)]
fn the_message_signaled_interrupt_extended_walk_terminates_and_bounds_its_table_size() {
    if let Ok(Some(capability)) =
        message_signaled_interrupt_extended_capability(any_function(), &AnyDevice)
    {
        assert!(capability.table_entry_count >= 1 && capability.table_entry_count <= 2048);
        assert!(capability.table_offset % 8 == 0);
    }
}

/// The proof harness `a_decoded_message_signaled_interrupt_extended_capability_names_one_of_the_six_base_address_registers` (`a_decoded_message_signaled_interrupt_extended_capability_names_one_of_the_six_base_address_registers`, PCI Local Bus Specification 3.0, section 6.8.2.1).
///
/// Falsification: replayable `falsifications/verification.a_decoded_message_signaled_interrupt_extended_capability_names_one_of_the_six_base_address_registers.patch`
/// **An MSI-X capability the walk returns names two of the six base address registers.** The
/// BAR index fields are three bits wide, so a function can state 6 or 7; a caller indexes its
/// six BAR slots with what comes back, and an index past them panics or maps the wrong register.
/// Every capability that comes back has both indexes below 6, and a refusal names the index
/// that was out of range.
#[kani::proof]
#[kani::unwind(66)]
#[doc(alias = "a_decoded_msix_capability_names_one_of_the_six_bars")]
fn a_decoded_message_signaled_interrupt_extended_capability_names_one_of_the_six_base_address_registers()
 {
    match message_signaled_interrupt_extended_capability(any_function(), &AnyDevice) {
        Ok(Some(capability)) => {
            assert!(capability.table_base_address_register_index < 6 && capability.pending_bit_array_base_address_register_index < 6);
        }
        Ok(None) => {}
        Err(MessageSignaledInterruptExtendedCapabilityError::TableBaseAddressRegisterOutOfRange { index, .. }) => assert!(index >= 6),
        Err(MessageSignaledInterruptExtendedCapabilityError::PendingBitArrayBaseAddressRegisterOutOfRange { index, .. }) => {
            assert!(index >= 6);
        }
        // The harness's address and its access are both segment group 0, so no other refusal
        // reaches here. If one ever does, the proof stops rather than passing on a vacuous arm.
        Err(MessageSignaledInterruptExtendedCapabilityError::NotServed { .. }) => {
            unreachable!("the harness's address and access are both segment group 0")
        }
    }
}

/// A device that answers every read with arbitrary bytes and counts the reads.
struct CountingDevice {
    reads: Cell<u32>,
}

impl ConfigurationAccess for CountingDevice {
    fn read_u32(&self, _: BusDeviceFunction, _: Register<u32>) -> u32 {
        self.reads.set(self.reads.get() + 1);
        kani::any()
    }
    fn write_u32(&self, _: BusDeviceFunction, _: Register<u32>, _: u32) {}
}

/// Falsification: replayable `falsifications/verification.the_message_signaled_interrupt_walk_terminates_on_any_device.patch`
/// **The MSI capability walk terminates and never panics**, on any device response at all,
/// like the capability entry walk and the MSI-X walk. It reads the
/// status and the list pointer once and one head per hop, at most 64 hops, so 66 reads; and a
/// capability it finds sits at a nonzero offset that is a multiple of four.
#[kani::proof]
#[kani::unwind(66)]
fn the_message_signaled_interrupt_walk_terminates_on_any_device() {
    let device = CountingDevice {
        reads: Cell::new(0),
    };
    let found = message_signaled_interrupt_capability(any_function(), &device).unwrap();
    assert!(device.reads.get() <= 66);
    if let Some(capability) = found {
        assert!(capability.capability_offset != 0 && capability.capability_offset % 4 == 0);
    }
}

/// Falsification: replayable `falsifications/verification.the_bus_queue_stays_inside_its_array_on_any_firmware.patch`
/// **The bus queue never runs off the end of its array, whatever firmware wrote in the
/// bridges.** The bound is not local: `enqueue` writes `queue[tail]` and nothing there checks
/// `tail` against 256.
///
/// Proved as the invariant `tail == the number of set bits in seen`, which bounds `tail` at
/// 256: [`BusQueue::starting_at`] and [`BusQueue::empty`] establish it and this proves `enqueue` preserves it from
/// any reachable state. A harness pushing 256 times needed an unwind past three hundred and
/// did not finish in twenty minutes.
#[kani::proof]
fn the_bus_queue_stays_inside_its_array_on_any_firmware() {
    fn queued(seen: &[u64; 4]) -> usize {
        seen.iter().map(|w| w.count_ones() as usize).sum()
    }

    // Any state the invariant admits, not merely the ones a walk happens to reach.
    let mut q = BusQueue::empty();
    q.seen = kani::any();
    q.head = kani::any();
    q.tail = queued(&q.seen);
    kani::assume(q.head <= q.tail);

    let before = q.tail;
    q.enqueue(kani::any());

    assert!(
        q.tail == queued(&q.seen),
        "the count and the bitmap disagree, so nothing bounds the index"
    );
    assert!(q.tail <= 256, "the queue pushed past the last bus number");
    assert!(q.tail <= before + 1, "one enqueue queued more than one bus");
}

/// Falsification: replayable `falsifications/verification.a_fresh_bus_queue_holds_the_root_and_nothing_else.patch`
/// **And the initial state satisfies the invariant the proof above preserves.** Written
/// separately because an induction with no base case proves nothing, and the base case here is
/// exactly the kind of one-line fact that gets changed by someone adjusting
/// [`BusQueue::starting_at`] without reading the harness next to it. Any root bus, since a
/// walk may start at any, and the empty queue of a walk whose root is above its ceiling.
#[kani::proof]
fn a_fresh_bus_queue_holds_the_root_and_nothing_else() {
    fn queued(seen: &[u64; 4]) -> usize {
        seen.iter().map(|w| w.count_ones() as usize).sum()
    }
    let root: u8 = kani::any();
    let q = BusQueue::starting_at(root);
    assert!(q.tail == queued(&q.seen) && q.tail == 1);
    assert!(q.head == 0 && q.queue[0] == root);
    assert!(q.seen[root as usize >> 6] & (1 << (root & 63)) != 0);
    let e = BusQueue::empty();
    assert!(e.tail == queued(&e.seen) && e.tail == 0 && e.head == 0);
}

/// A function whose configuration space is the one dword at `at`. Every access must land on it,
/// so a derived narrow access that reaches for any other dword fails the proof.
struct OneDoubleWord {
    at: u32,
    value: Cell<u32>,
}

impl ConfigurationAccess for OneDoubleWord {
    fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
        assert!(
            register.offset() == self.at,
            "a narrow access read another dword"
        );
        self.value.get()
    }
    fn write_u32(&self, _: BusDeviceFunction, register: Register<u32>, value: u32) {
        assert!(
            register.offset() == self.at,
            "a narrow access wrote another dword"
        );
        self.value.set(value);
    }
}

/// Falsification: replayable `falsifications/verification.a_narrow_read_is_its_bytes_of_the_double_word.patch`
/// **A byte or word read derived from dword access is the register's own bytes of the dword
/// that holds it**, for every aligned offset in the 4 KiB and every value the dword holds. The
/// read touches that dword alone, and the bytes come out in the little-endian order the PCI
/// specifications number them in, so byte 0x3d is bits 15:8 of the dword at 0x3c.
#[kani::proof]
fn a_narrow_read_is_its_bytes_of_the_double_word() {
    let offset: u32 = kani::any();
    kani::assume(offset < 4096);
    let value: u32 = kani::any();
    let shift = (offset % 4) * 8;
    let device = OneDoubleWord {
        at: offset & !3,
        value: Cell::new(value),
    };
    let function = any_function();
    let byte = Register::<u8>::try_new(offset).unwrap();
    assert!(read(function, &device, byte) == (value >> shift) as u8);
    if offset.is_multiple_of(2) {
        let word = Register::<u16>::try_new(offset).unwrap();
        assert!(read(function, &device, word) == (value >> shift) as u16);
    }
}

/// Falsification: replayable `falsifications/verification.a_narrow_write_changes_its_own_bytes_alone.patch`
/// **A byte or word write derived from dword access changes the register's own bytes to the
/// value written and leaves every other byte of the dword as it was read**, for every aligned
/// offset and every value before and after. That is the whole of the read-modify-write: the
/// hazard it carries, a write-one-to-clear neighbor that reads one, is the hardware's and the
/// documentation names it.
#[kani::proof]
fn a_narrow_write_changes_its_own_bytes_alone() {
    let offset: u32 = kani::any();
    kani::assume(offset < 4096);
    let before: u32 = kani::any();
    let value: u16 = kani::any();
    let shift = (offset % 4) * 8;
    let function = any_function();
    let at = offset & !3;

    let device = OneDoubleWord {
        at,
        value: Cell::new(before),
    };
    let byte = Register::<u8>::try_new(offset).unwrap();
    write(function, &device, byte, value as u8);
    let mask = 0xffu32 << shift;
    assert!(device.value.get() & !mask == before & !mask);
    assert!((device.value.get() >> shift) as u8 == value as u8);

    let device = OneDoubleWord {
        at,
        value: Cell::new(before),
    };
    if offset.is_multiple_of(2) {
        let word = Register::<u16>::try_new(offset).unwrap();
        write(function, &device, word, value);
        let mask = 0xffffu32 << shift;
        assert!(device.value.get() & !mask == before & !mask);
        assert!((device.value.get() >> shift) as u16 == value);
    }
}

/// Every answer [`Register::try_new`] can give for `offset` at width `T`, checked against the
/// rule: aligned to the width, and ending inside the 4 KiB.
fn check_the_constructor<T: RegisterWidth>(offset: u32, width: u32) {
    let aligned = offset.is_multiple_of(width);
    let inside = offset <= 4096 - width;
    match Register::<T>::try_new(offset) {
        Ok(register) => assert!(aligned && inside && register.offset() == offset),
        Err(RegisterError::Misaligned {
            offset: refused,
            width_bytes,
        }) => assert!(!aligned && refused == offset && u32::from(width_bytes) == width),
        Err(RegisterError::OutOfRange { offset: refused }) => {
            assert!(aligned && !inside && refused == offset);
        }
    }
}

/// Falsification: replayable `falsifications/verification.the_register_constructor_admits_exactly_the_aligned_offsets_inside_the_space.patch`
/// **The run-time register constructor admits exactly the offsets aligned to the width whose
/// register ends inside the 4 KiB**, at each of the three widths, and hands the offset back
/// unchanged. A misaligned offset is refused as misaligned with the width it missed, and an
/// aligned one past the space as out of range, each naming the offset given. The constant
/// constructor is this one with a panic for the refusal, so it admits the same offsets.
#[kani::proof]
fn the_register_constructor_admits_exactly_the_aligned_offsets_inside_the_space() {
    let offset: u32 = kani::any();
    check_the_constructor::<u8>(offset, 1);
    check_the_constructor::<u16>(offset, 2);
    check_the_constructor::<u32>(offset, 4);
}

/// Falsification: replayable `falsifications/verification.a_route_is_the_composed_swizzles_below_the_root_bus.patch`
/// **The route to the host bridge is the one-bridge swizzle composed at every step below the
/// root bus**, for any pin and any chain of up to four functions. The answer's function is the
/// chain's last, the root-bus function, whose device number turns nothing, and the pin is the
/// one OpenBSD's sum gives: the pin turned by the sum of the device numbers below the root bus.
/// An empty chain has no answer.
#[kani::proof]
#[kani::unwind(6)]
fn a_route_is_the_composed_swizzles_below_the_root_bus() {
    let pins = [
        InterruptPin::A,
        InterruptPin::B,
        InterruptPin::C,
        InterruptPin::D,
    ];
    let pin = pins[kani::any::<usize>() % 4];
    let chain = [
        any_function(),
        any_function(),
        any_function(),
        any_function(),
    ];
    let length: usize = kani::any();
    kani::assume(length <= 4);
    let path = &chain[..length];

    let answer = pin.route_to_host_bridge(path.iter().copied());
    if length == 0 {
        assert!(answer.is_none());
        return;
    }
    let mut composed = pin;
    let mut turns = 0u32;
    for step in &path[..length - 1] {
        composed = composed.swizzle(*step);
        turns += u32::from(step.device());
    }
    assert!(answer == Some((composed, path[length - 1])));
    assert!(u32::from(composed as u8) == (u32::from(pin as u8) - 1 + turns) % 4 + 1);
}

/// A table that expects four writes in a fixed order, at fixed offsets and values, and records
/// the control dword it last wrote.
struct FourWrites {
    expected: [(u32, u32); 4],
    count: usize,
    entry_control: u32,
}

impl MessageSignaledInterruptExtendedTableAccess for FourWrites {
    fn write(&mut self, table_offset: u32, value: u32) {
        assert!(self.count < 4, "more than four writes to one table entry");
        let (expected_offset, expected_value) = self.expected[self.count];
        assert!(
            table_offset == expected_offset,
            "a write at the wrong table offset"
        );
        assert!(value == expected_value, "a write of the wrong value");
        if table_offset % (MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES as u32) == 12 {
            self.entry_control = value;
        }
        self.count += 1;
    }
}

/// A table whose write is a failure: a refused call must reach it never.
struct PanicTable;

impl MessageSignaledInterruptExtendedTableAccess for PanicTable {
    fn write(&mut self, _: u32, _: u32) {
        panic!("a refused call wrote to the table");
    }
}

/// A table that accepts writes without checking them, for the accepted arm of a refusal harness.
struct SinkTable;

impl MessageSignaledInterruptExtendedTableAccess for SinkTable {
    fn write(&mut self, _: u32, _: u32) {}
}

/// The refusal the three checks must answer, in their documented order, or `Ok` for an accepted
/// call. This is the independent model the harnesses compare the implementation against.
fn expected_refusal(
    capability: &MessageSignaledInterruptExtendedCapability,
    base_address_register: &BaseAddressRegister,
    index: u16,
) -> Result<(), MessageSignaledInterruptExtendedProgrammingError> {
    if base_address_register.space() != BaseAddressRegisterSpace::Memory {
        return Err(
            MessageSignaledInterruptExtendedProgrammingError::TableBaseAddressRegisterIsNotMemory {
                offset: capability.capability_offset,
                base_address_register_index: capability.table_base_address_register_index,
            },
        );
    }
    if index >= capability.table_entry_count {
        return Err(
            MessageSignaledInterruptExtendedProgrammingError::EntryOutOfRange {
                offset: capability.capability_offset,
                table_entry_count: capability.table_entry_count,
                index,
            },
        );
    }
    let base_address_register_offset_bytes = u64::from(capability.table_offset)
        + u64::from(index) * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES
        + MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES;
    if base_address_register_offset_bytes > base_address_register.size_bytes() {
        return Err(
            MessageSignaledInterruptExtendedProgrammingError::EntryDoesNotFitBaseAddressRegister {
                offset: capability.capability_offset,
                base_address_register_index: capability.table_base_address_register_index,
                index,
                base_address_register_offset_bytes,
                size_bytes: base_address_register.size_bytes(),
            },
        );
    }
    Ok(())
}

/// A capability with a valid entry count and table offset, and a BAR the harness chooses.
fn any_capability(
    entries: u16,
    table_offset: u32,
    table_base_address_register: u8,
) -> MessageSignaledInterruptExtendedCapability {
    MessageSignaledInterruptExtendedCapability {
        capability_offset: 0x40,
        table_entry_count: entries,
        table_base_address_register_index: table_base_address_register,
        table_offset,
        pending_bit_array_base_address_register_index: 0,
        pending_bit_array_offset: 0,
    }
}

/// A `BaseAddressRegister` with any space, size and flags.
fn any_base_address_register(space: BaseAddressRegisterSpace) -> BaseAddressRegister {
    BaseAddressRegister {
        base_physical_address: kani::any(),
        size_bytes: kani::any(),
        space,
        is_64_bit: kani::any(),
        is_prefetchable: kani::any(),
    }
}

/// Falsification: replayable `falsifications/verification.programming_one_table_entry_writes_four_dwords_and_leaves_it_masked.patch`
/// **Programming one accepted table entry writes four dwords in order and leaves it masked.** For
/// any capability of one to 2048 entries, any table offset that is a multiple of eight, any
/// accepted index, any address and data, and a register at the tight boundary that holds the entry,
/// the four writes land at `index * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES + 12`, `+ 0`, `+ 4` and `+ 8`, in that order,
/// with the mask first and the address low, address high and data after it; the entry's control
/// dword is masked on return.
#[kani::proof]
fn programming_one_table_entry_writes_four_dwords_and_leaves_it_masked() {
    let entries: u16 = kani::any();
    kani::assume((1..=2048).contains(&entries));
    let table_offset: u32 = kani::any();
    kani::assume(table_offset.is_multiple_of(8));
    let index: u16 = kani::any();
    kani::assume(index < entries);
    let capability = any_capability(entries, table_offset, kani::any());
    let message_physical_address: u64 = kani::any();
    let message_data: u32 = kani::any();
    let size_bytes = u64::from(table_offset)
        + u64::from(index) * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES
        + MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES;
    let base_address_register = BaseAddressRegister {
        base_physical_address: kani::any(),
        size_bytes,
        space: BaseAddressRegisterSpace::Memory,
        is_64_bit: kani::any(),
        is_prefetchable: kani::any(),
    };
    let entry_offset = u32::from(index) * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES as u32;
    let mut table = FourWrites {
        expected: [
            (
                entry_offset + 12,
                MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED,
            ),
            (entry_offset, message_physical_address as u32),
            (entry_offset + 4, (message_physical_address >> 32) as u32),
            (entry_offset + 8, message_data),
        ],
        count: 0,
        entry_control: 0,
    };
    let answer = capability.program_entry(
        &base_address_register,
        &mut table,
        index,
        message_physical_address,
        message_data,
    );
    assert!(answer.is_ok());
    assert!(table.count == 4);
    assert!(table.entry_control & MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED != 0);
}

/// Falsification: replayable `falsifications/verification.a_refused_table_entry_writes_nothing.patch`
/// **A refused table entry writes nothing, through either entry point.** For either `program_entry`
/// or `set_entry_masked` and any inputs, the answer is the refusal the three checks give in their
/// order: I/O space first, then the index against the entries, then the entry's end against the
/// register's size, with the variant naming the values the caller gave. On every refused input no
/// write reaches the table, whose `write` panics. The refused side of the fit boundary is one
/// byte under the entry's end, and an index at or above the entry count is refused.
#[kani::proof]
fn a_refused_table_entry_writes_nothing() {
    let entries: u16 = kani::any();
    kani::assume((1..=2048).contains(&entries));
    let table_offset: u32 = kani::any();
    let index: u16 = kani::any();
    let capability = any_capability(entries, table_offset, kani::any());
    let space = if kani::any() {
        BaseAddressRegisterSpace::Memory
    } else {
        BaseAddressRegisterSpace::Io
    };
    let base_address_register = any_base_address_register(space);
    let expected = expected_refusal(&capability, &base_address_register, index);
    let mask_only: bool = kani::any();
    let masked: bool = kani::any();
    let message_physical_address: u64 = kani::any();
    let message_data: u32 = kani::any();
    let answer = if expected.is_err() {
        let mut table = PanicTable;
        if mask_only {
            capability.set_entry_masked(&base_address_register, &mut table, index, masked)
        } else {
            capability.program_entry(
                &base_address_register,
                &mut table,
                index,
                message_physical_address,
                message_data,
            )
        }
    } else {
        let mut table = SinkTable;
        if mask_only {
            capability.set_entry_masked(&base_address_register, &mut table, index, masked)
        } else {
            capability.program_entry(
                &base_address_register,
                &mut table,
                index,
                message_physical_address,
                message_data,
            )
        }
    };
    assert!(answer == expected);
}

/// A table that expects exactly one write, at one offset and value.
struct OneWrite {
    expected_offset: u32,
    expected_value: u32,
    count: usize,
}

impl MessageSignaledInterruptExtendedTableAccess for OneWrite {
    fn write(&mut self, table_offset: u32, value: u32) {
        assert!(self.count == 0, "the mask call wrote more than once");
        assert!(
            table_offset == self.expected_offset,
            "the mask call wrote at the wrong table offset"
        );
        assert!(
            value == self.expected_value,
            "the mask call wrote the wrong value"
        );
        self.count += 1;
    }
}

/// Falsification: replayable `falsifications/verification.masking_one_table_entry_writes_only_its_control_double_word.patch`
/// **Masking one table entry writes only its control dword.** For any accepted index and either
/// value of `masked`, exactly one write reaches the table, at
/// `index * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES + 12`, with `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED` for true and `0` for false. An
/// I/O-space, out-of-range or over-size refusal answers its variant and writes nothing.
#[kani::proof]
fn masking_one_table_entry_writes_only_its_control_double_word() {
    let entries: u16 = kani::any();
    kani::assume((1..=2048).contains(&entries));
    let table_offset: u32 = kani::any();
    let index: u16 = kani::any();
    let masked: bool = kani::any();
    let capability = any_capability(entries, table_offset, kani::any());
    let space = if kani::any() {
        BaseAddressRegisterSpace::Memory
    } else {
        BaseAddressRegisterSpace::Io
    };
    let base_address_register = any_base_address_register(space);
    let expected = expected_refusal(&capability, &base_address_register, index);
    if expected.is_err() {
        let mut table = PanicTable;
        let answer = capability.set_entry_masked(&base_address_register, &mut table, index, masked);
        assert!(answer == expected);
    } else {
        let expected_offset =
            u32::from(index) * MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_BYTES as u32 + 12;
        let expected_value = if masked {
            MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED
        } else {
            0
        };
        let mut table = OneWrite {
            expected_offset,
            expected_value,
            count: 0,
        };
        let answer = capability.set_entry_masked(&base_address_register, &mut table, index, masked);
        assert!(answer.is_ok());
        assert!(table.count == 1);
    }
}
