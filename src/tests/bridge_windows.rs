//! The type-1 bridge windows, decoded: each base, inclusive limit, closed flag and width flag.

use super::*;

use std::cell::RefCell;

/// A configuration space that answers one dword by offset, zero for any offset it does not hold,
/// and records every read and every write.
struct Recording {
    words: &'static [(u32, u32)],
    reads: RefCell<Vec<u32>>,
    writes: RefCell<Vec<u32>>,
}

impl Recording {
    /// The access answering `words`, with an empty read log and an empty write log.
    fn new(words: &'static [(u32, u32)]) -> Self {
        Recording {
            words,
            reads: RefCell::new(Vec::new()),
            writes: RefCell::new(Vec::new()),
        }
    }

    /// Whether a dword at `offset` was read.
    fn has_read(&self, offset: u32) -> bool {
        self.reads.borrow().contains(&offset)
    }
}

impl ConfigurationAccess for Recording {
    fn read_u32(&self, _: BusDeviceFunction, register: Register<u32>) -> u32 {
        let offset = register.offset();
        self.reads.borrow_mut().push(offset);
        self.words
            .iter()
            .find(|(at, _)| *at == offset)
            .map_or(0, |(_, word)| *word)
    }

    fn write_u32(&self, _: BusDeviceFunction, register: Register<u32>, _: u32) {
        self.writes.borrow_mut().push(register.offset());
    }
}

/// **A 16-bit I/O window decodes its two bytes**, and the limit takes the bits its register leaves
/// out as all ones. The 16-bit form reads no upper register, and the decoder writes nothing.
#[test]
fn a_sixteen_bit_input_output_window_decodes_its_bytes_and_inclusive_limit() {
    let recording = Recording::new(&[(0x1c, 0x4020)]);
    let window = bridge_io_window(at(0, 1, 0), &recording);
    assert_eq!(window.base_physical_address(), 0x2000);
    assert_eq!(window.limit_physical_address(), 0x4fff);
    assert!(!window.is_closed());
    assert!(!window.is_32_bit());
    assert!(
        !recording.has_read(0x30),
        "the 16-bit form read an upper half"
    );
    assert!(recording.writes.borrow().is_empty(), "a decoder wrote");
}

/// **A 32-bit I/O window combines both upper halves**; a base above its limit closes the window,
/// and a reserved width code reads no upper register and answers the 16-bit form alone.
#[test]
fn a_thirty_two_bit_input_output_window_combines_its_upper_halves() {
    let recording = Recording::new(&[(0x1c, 0x5131), (0x30, 0x0003_0002)]);
    let window = bridge_io_window(at(0, 1, 0), &recording);
    assert_eq!(window.base_physical_address(), 0x0002_3000);
    assert_eq!(window.limit_physical_address(), 0x0003_5fff);
    assert!(!window.is_closed());
    assert!(window.is_32_bit());
    assert!(
        recording.has_read(0x30),
        "the 32-bit form read no upper half"
    );

    let closed = Recording::new(&[(0x1c, 0x2131), (0x30, 0)]);
    let window = bridge_io_window(at(0, 1, 0), &closed);
    assert_eq!(window.base_physical_address(), 0x3000);
    assert_eq!(window.limit_physical_address(), 0x2fff);
    assert!(window.is_closed());

    let reserved = Recording::new(&[(0x1c, 0x4323)]);
    let window = bridge_io_window(at(0, 1, 0), &reserved);
    assert!(!window.is_32_bit());
    assert_eq!(window.base_physical_address(), 0x2000);
    assert_eq!(window.limit_physical_address(), 0x4fff);
    assert!(
        !reserved.has_read(0x30),
        "a reserved width code read an upper half"
    );
}

/// **A memory window decodes bits 31:20 of each register** into a base on a 1 MiB boundary and an
/// inclusive limit. The read-only low nibble changes neither, a block that repeats the base leaves
/// the window open, and a base block above the limit block closes it.
#[test]
fn a_memory_window_decodes_its_blocks_and_inclusive_limit() {
    let recording = Recording::new(&[(0x20, 0x456f_1237)]);
    let window = bridge_memory_window(at(0, 1, 0), &recording);
    assert_eq!(window.base_physical_address(), 0x1230_0000);
    assert_eq!(window.limit_physical_address(), 0x456f_ffff);
    assert_eq!(
        window.base_physical_address() & 0x000f_ffff,
        0,
        "the base is not on a 1 MiB boundary"
    );
    assert_eq!(
        window.limit_physical_address() & 0x000f_ffff,
        0x000f_ffff,
        "the limit is not inclusive"
    );
    assert!(!window.is_closed());
    assert!(recording.writes.borrow().is_empty(), "a decoder wrote");

    let equal = Recording::new(&[(0x20, 0x1230_1230)]);
    let window = bridge_memory_window(at(0, 1, 0), &equal);
    assert_eq!(window.base_physical_address(), 0x1230_0000);
    assert_eq!(window.limit_physical_address(), 0x123f_ffff);
    assert!(!window.is_closed());

    let closed = Recording::new(&[(0x20, 0x1230_4560)]);
    let window = bridge_memory_window(at(0, 1, 0), &closed);
    assert_eq!(window.base_physical_address(), 0x4560_0000);
    assert_eq!(window.limit_physical_address(), 0x123f_ffff);
    assert!(window.is_closed());
}

/// **A 32-bit prefetchable memory window decodes its two words** and reads neither upper register.
/// A base block above the limit block closes it.
#[test]
fn a_thirty_two_bit_prefetchable_memory_window_decodes_its_blocks() {
    let recording = Recording::new(&[(0x24, 0x3450_2340)]);
    let window = bridge_prefetchable_memory_window(at(0, 1, 0), &recording);
    assert_eq!(window.base_physical_address(), 0x2340_0000);
    assert_eq!(window.limit_physical_address(), 0x345f_ffff);
    assert!(!window.is_64_bit());
    assert!(!window.is_closed());
    assert!(
        !recording.has_read(0x28),
        "the 32-bit form read an upper half"
    );
    assert!(
        !recording.has_read(0x2c),
        "the 32-bit form read an upper half"
    );

    let closed = Recording::new(&[(0x24, 0x1000_5000)]);
    let window = bridge_prefetchable_memory_window(at(0, 1, 0), &closed);
    assert_eq!(window.base_physical_address(), 0x5000_0000);
    assert_eq!(window.limit_physical_address(), 0x100f_ffff);
    assert!(window.is_closed());
}

/// **A 64-bit prefetchable memory window combines both upper halves**, reads them both, and the
/// full 64-bit values decide the closed flag. A reserved width code reads neither and answers the
/// 32-bit form alone.
#[test]
fn a_sixty_four_bit_prefetchable_memory_window_combines_its_upper_halves() {
    let recording = Recording::new(&[(0x24, 0x3451_2341), (0x28, 2), (0x2c, 3)]);
    let window = bridge_prefetchable_memory_window(at(0, 1, 0), &recording);
    assert_eq!(window.base_physical_address(), 0x0000_0002_2340_0000);
    assert_eq!(window.limit_physical_address(), 0x0000_0003_345f_ffff);
    assert!(!window.is_closed());
    assert!(window.is_64_bit());
    assert!(
        recording.has_read(0x28),
        "the 64-bit form read no upper half"
    );

    let upper = Recording::new(&[(0x24, 0x9001_1001), (0x28, 5), (0x2c, 4)]);
    let window = bridge_prefetchable_memory_window(at(0, 1, 0), &upper);
    assert_eq!(window.base_physical_address(), 0x0000_0005_1000_0000);
    assert_eq!(window.limit_physical_address(), 0x0000_0004_900f_ffff);
    assert!(
        window.is_closed(),
        "the upper halves decide the closed flag"
    );

    let reserved = Recording::new(&[(0x24, 0x3453_2343)]);
    let window = bridge_prefetchable_memory_window(at(0, 1, 0), &reserved);
    assert!(!window.is_64_bit());
    assert_eq!(window.base_physical_address(), 0x2340_0000);
    assert_eq!(window.limit_physical_address(), 0x345f_ffff);
    assert!(
        !reserved.has_read(0x28),
        "a reserved width code read an upper half"
    );
    assert!(
        !reserved.has_read(0x2c),
        "a reserved width code read an upper half"
    );
}

/// **A bridge that lacks an optional window reads zeros**, which the read-only decoders answer as
/// an open window at 0: limit `0xfff` for I/O and `0xf_ffff` for prefetchable memory.
#[test]
fn a_missing_optional_window_reads_as_an_open_window_at_zero() {
    let missing = Recording::new(&[]);
    let input_output = bridge_io_window(at(0, 1, 0), &missing);
    assert_eq!(input_output.base_physical_address(), 0);
    assert_eq!(input_output.limit_physical_address(), 0xfff);
    assert!(!input_output.is_closed());
    assert!(!input_output.is_32_bit());

    let prefetchable = bridge_prefetchable_memory_window(at(0, 1, 0), &missing);
    assert_eq!(prefetchable.base_physical_address(), 0);
    assert_eq!(prefetchable.limit_physical_address(), 0x000f_ffff);
    assert!(!prefetchable.is_closed());
    assert!(!prefetchable.is_64_bit());
}

/// **All three window decoders read and none writes.**
#[test]
fn no_window_decoder_writes() {
    let recording = Recording::new(&[
        (0x1c, 0x5131),
        (0x30, 0x0003_0002),
        (0x20, 0x456f_1237),
        (0x24, 0x3451_2341),
        (0x28, 2),
        (0x2c, 3),
    ]);
    let _ = bridge_io_window(at(0, 1, 0), &recording);
    let _ = bridge_memory_window(at(0, 1, 0), &recording);
    let _ = bridge_prefetchable_memory_window(at(0, 1, 0), &recording);
    assert!(
        recording.writes.borrow().is_empty(),
        "a window decoder wrote"
    );
}
