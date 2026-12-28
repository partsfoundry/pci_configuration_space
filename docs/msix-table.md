# Programming an MSI-X table entry

A driver reaches a function's Message Signaled Interrupts (MSI) extended (MSI-X) vector table
through the decoded `MessageSignaledInterruptExtendedCapability`, then programs it in eight steps:

1. Enable memory space decoding: call `write_command` with
   `command(function, access) | COMMAND_MEMORY_SPACE_ENABLE`, which keeps the register's other
   bits. The function decodes its table through a base address register only while memory space
   decoding is on.
2. Call `message_signaled_interrupt_extended_capability` for the function's
   `MessageSignaledInterruptExtendedCapability`.
3. Read the `BaseAddressRegister` that `table_base_address_register_index()` names with
   `read_base_address_register`, indexing the caller's own six slots.
4. Call `message_control`, then `write_message_control` with
   `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK` set.
5. Call `program_entry` for each entry the driver uses, through the caller's
   `MessageSignaledInterruptExtendedTableAccess`, which translates bus address
   `base_address_register.base_bus_address() + table_offset()`, maps it and writes with volatile
   access.
6. Enable bus mastering: call `write_command` with
   `command(function, access) | COMMAND_BUS_MASTER_ENABLE`, which keeps the register's other bits.
   The function sends interrupt messages only while bus mastering is on; a caller that polices
   where direct memory access (DMA) goes sets this bit after its own checks are in place.
7. Call `write_message_control` with `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENABLE` set and
   `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_FUNCTION_MASK` clear.
8. Call `set_entry_masked(false)` for each entry, last.

The signatures are:

```rust
pub fn message_signaled_interrupt_extended_capability<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
) -> Result<Option<MessageSignaledInterruptExtendedCapability>, MessageSignaledInterruptExtendedCapabilityError>;

pub fn read_base_address_register<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
    slot: usize,
) -> Result<BaseAddressRegisterSlot, BaseAddressRegisterError>;

pub fn command<A: ConfigurationAccess + ?Sized>(function: BusDeviceFunction, access: &A) -> u16;

pub fn write_command<A: ConfigurationAccess + ?Sized>(
    function: BusDeviceFunction,
    access: &A,
    command: u16,
);

impl MessageSignaledInterruptExtendedCapability {
    pub fn message_control<A: ConfigurationAccess + ?Sized>(&self, function: BusDeviceFunction, access: &A) -> u16;

    pub fn write_message_control<A: ConfigurationAccess + ?Sized>(&self, function: BusDeviceFunction, access: &A, control: u16);

    pub fn program_entry<T: MessageSignaledInterruptExtendedTableAccess + ?Sized>(
        &self,
        base_address_register: &BaseAddressRegister,
        table: &mut T,
        index: u16,
        message_physical_address: u64,
        message_data: u32,
    ) -> Result<(), MessageSignaledInterruptExtendedProgrammingError>;

    pub fn set_entry_masked<T: MessageSignaledInterruptExtendedTableAccess + ?Sized>(
        &self,
        base_address_register: &BaseAddressRegister,
        table: &mut T,
        index: u16,
        masked: bool,
    ) -> Result<(), MessageSignaledInterruptExtendedProgrammingError>;
}

pub trait MessageSignaledInterruptExtendedTableAccess {
    fn write(&mut self, table_offset: u32, value: u32);
}
```

`program_entry` writes the control dword with `MESSAGE_SIGNALED_INTERRUPT_EXTENDED_ENTRY_MASKED` at
offset 12 first, then message address low, address high and data, so the entry stays masked from the
first write onward. An entry armed before the call can deliver on its old contents until that write,
so step 4's function mask stays the caller's guard. Both methods run all three refusals before their
first write: an I/O bar, an index past the table count and an entry past the bar's size each answer
a `MessageSignaledInterruptExtendedProgrammingError` and write nothing.

The rustdoc of `program_entry` holds a complete example: it reads the capability and its base
address register and writes one entry. Run `cargo doc --no-deps` and open
`target/doc/pci_configuration_space/index.html`, or read the example in `src/msix_table.rs`.
