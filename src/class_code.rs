//! The class code table: what a function is, in the specification's own words.
//!
//! [`ClassCode`] has a variant for every class and subclass in the table that the PCI Code and ID
//! Assignment Specification publishes, and [`ClassCode::base_class`] answers the base class in one
//! comparison, so a driver asks whether a function is storage with
//! `class.base_class() == BaseClass::MassStorageController` rather than by shifting the code and
//! matching every variant itself. The programming interface byte is not part of the table: a
//! class and subclass name a kind of function, and the interface byte says which way it is
//! programmed.

//! # Where the table comes from
//!
//! The words in this file are the specification's, vendored from `pci.ids` in `class_codes.tsv`
//! at the repository root: version 2026.12.14, dated 2026-12-14, read on 2026-12-16 UTC. That
//! file's header gives the source, the revision of the PCI Code and ID Assignment Specification
//! it reproduces, and the one transcription slip it carries. [`ClassCode::specification_name`]
//! returns the vendored string, so a caller can compare against a captured `lspci` line;
//! `src/tests/class_codes.rs` compares this table with the file in both directions and names the
//! entry when they differ.

//! # The expansions this file uses
//!
//! The entries keep the source's abbreviated words, expanded here once: Peripheral Component
//! Interconnect (PCI), Video Graphics Array (VGA), Small Computer System Interface (SCSI),
//! Integrated Drive Electronics (IDE), Inter-Processor Interrupt (IPI), Redundant Array of
//! Independent Disks (RAID), Advanced Technology Attachment (ATA), Serial Advanced Technology
//! Attachment (SATA), Universal Serial Bus (USB), Fiber Distributed Data Interface (FDDI),
//! Asynchronous Transfer Mode (ATM), Integrated Services Digital Network (ISDN), Personal
//! Computer Memory Card International Association (PCMCIA), General Purpose Interface Bus (GPIB),
//! Real-Time Clock (RTC), Random Access Memory (RAM), Industry Standard Architecture (ISA),
//! Extended Industry Standard Architecture (EISA), Input-Output Memory Management Unit (IOMMU),
//! Secure Digital (SD), Institute of Electrical and Electronics Engineers (IEEE), Serial Storage
//! Architecture (SSA), System Management Bus (`SMBus`), Intelligent Platform Management Interface
//! (IPMI), Controller Area Network Bus (CANBUS), Mobile Industry Processor Interface (MIPI),
//! Radio Frequency (RF), Personal Computer (PC), Million Instructions Per Second (MIPS), Storage
//! Networking Industry Association (SNIA), Direct Memory Access (DMA), Programmable Interrupt
//! Controller (PIC) and Non-Volatile Memory Express (NVMe).
//!
//! A few of the source's words are ones a reader says as letters and does not write out, so they
//! stand in code font where an entry names them: `PICMG`, `SERCOS`, `DPIO`, `ACCESS`, `SDXI`,
//! `XGA`, `CXL`, `FLASH`, `IR`, `IRDA`, `GHz` and `TV`.

use core::fmt;

/// The base class byte: the first level of the specification's table, and the one comparison a
/// driver makes.
///
/// [`ClassCode::base_class`] answers it, so a driver asks `class.base_class() ==
/// BaseClass::MassStorageController` rather than matching every storage subclass.
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum BaseClass {
    /// **Unclassified device** (class 00h).
    /// Name: ratified 2026-12-16 (UTC).
    UnclassifiedDevice = 0x00,
    /// **Mass storage controller** (class 01h).
    /// Name: ratified 2026-12-16 (UTC).
    MassStorageController = 0x01,
    /// **Network controller** (class 02h).
    /// Name: ratified 2026-12-16 (UTC).
    NetworkController = 0x02,
    /// **Display controller** (class 03h).
    /// Name: ratified 2026-12-16 (UTC).
    DisplayController = 0x03,
    /// **Multimedia controller** (class 04h).
    /// Name: ratified 2026-12-16 (UTC).
    MultimediaController = 0x04,
    /// **Memory controller** (class 05h).
    /// Name: ratified 2026-12-16 (UTC).
    MemoryController = 0x05,
    /// **Bridge** (class 06h).
    /// Name: ratified 2026-12-16 (UTC).
    Bridge = 0x06,
    /// **Communication controller** (class 07h).
    /// Name: ratified 2026-12-16 (UTC).
    CommunicationController = 0x07,
    /// **Generic system peripheral** (class 08h).
    /// Name: ratified 2026-12-16 (UTC).
    GenericSystemPeripheral = 0x08,
    /// **Input device controller** (class 09h).
    /// Name: ratified 2026-12-16 (UTC).
    InputDeviceController = 0x09,
    /// **Docking station** (class 0ah).
    /// Name: ratified 2026-12-16 (UTC).
    DockingStation = 0x0a,
    /// **Processor** (class 0bh).
    /// Name: ratified 2026-12-16 (UTC).
    Processor = 0x0b,
    /// **Serial bus controller** (class 0ch).
    /// Name: ratified 2026-12-16 (UTC).
    SerialBusController = 0x0c,
    /// **Wireless controller** (class 0dh).
    /// Name: ratified 2026-12-16 (UTC).
    WirelessController = 0x0d,
    /// **Intelligent controller** (class 0eh).
    /// Name: ratified 2026-12-16 (UTC).
    IntelligentController = 0x0e,
    /// **Satellite communications controller** (class 0fh).
    /// Name: ratified 2026-12-16 (UTC).
    SatelliteCommunicationsController = 0x0f,
    /// **Encryption controller** (class 10h).
    /// Name: ratified 2026-12-16 (UTC).
    EncryptionController = 0x10,
    /// **Signal processing controller** (class 11h).
    /// Name: ratified 2026-12-16 (UTC).
    SignalProcessingController = 0x11,
    /// **Processing accelerators** (class 12h).
    /// Name: ratified 2026-12-16 (UTC).
    ProcessingAccelerators = 0x12,
    /// **Non-Essential Instrumentation** (class 13h).
    /// Name: ratified 2026-12-16 (UTC).
    NonEssentialInstrumentation = 0x13,
    /// **Coprocessor** (class 40h).
    /// Name: ratified 2026-12-16 (UTC).
    Coprocessor = 0x40,
    /// **Unassigned class** (class ffh).
    /// Name: ratified 2026-12-16 (UTC).
    UnassignedClass = 0xff,
}

impl BaseClass {
    /// The class's byte: the top byte of a class code.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// The base class a byte names, or `None` for a byte the specification leaves unassigned.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn from_code(code: u8) -> Option<BaseClass> {
        match code {
            0x00 => Some(BaseClass::UnclassifiedDevice),
            0x01 => Some(BaseClass::MassStorageController),
            0x02 => Some(BaseClass::NetworkController),
            0x03 => Some(BaseClass::DisplayController),
            0x04 => Some(BaseClass::MultimediaController),
            0x05 => Some(BaseClass::MemoryController),
            0x06 => Some(BaseClass::Bridge),
            0x07 => Some(BaseClass::CommunicationController),
            0x08 => Some(BaseClass::GenericSystemPeripheral),
            0x09 => Some(BaseClass::InputDeviceController),
            0x0a => Some(BaseClass::DockingStation),
            0x0b => Some(BaseClass::Processor),
            0x0c => Some(BaseClass::SerialBusController),
            0x0d => Some(BaseClass::WirelessController),
            0x0e => Some(BaseClass::IntelligentController),
            0x0f => Some(BaseClass::SatelliteCommunicationsController),
            0x10 => Some(BaseClass::EncryptionController),
            0x11 => Some(BaseClass::SignalProcessingController),
            0x12 => Some(BaseClass::ProcessingAccelerators),
            0x13 => Some(BaseClass::NonEssentialInstrumentation),
            0x40 => Some(BaseClass::Coprocessor),
            0xff => Some(BaseClass::UnassignedClass),
            _ => None,
        }
    }
}

impl fmt::Display for BaseClass {
    /// The specification's words for the class, as its table prints them.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            BaseClass::UnclassifiedDevice => "Unclassified device",
            BaseClass::MassStorageController => "Mass storage controller",
            BaseClass::NetworkController => "Network controller",
            BaseClass::DisplayController => "Display controller",
            BaseClass::MultimediaController => "Multimedia controller",
            BaseClass::MemoryController => "Memory controller",
            BaseClass::Bridge => "Bridge",
            BaseClass::CommunicationController => "Communication controller",
            BaseClass::GenericSystemPeripheral => "Generic system peripheral",
            BaseClass::InputDeviceController => "Input device controller",
            BaseClass::DockingStation => "Docking station",
            BaseClass::Processor => "Processor",
            BaseClass::SerialBusController => "Serial bus controller",
            BaseClass::WirelessController => "Wireless controller",
            BaseClass::IntelligentController => "Intelligent controller",
            BaseClass::SatelliteCommunicationsController => "Satellite communications controller",
            BaseClass::EncryptionController => "Encryption controller",
            BaseClass::SignalProcessingController => "Signal processing controller",
            BaseClass::ProcessingAccelerators => "Processing accelerators",
            BaseClass::NonEssentialInstrumentation => "Non-Essential Instrumentation",
            BaseClass::Coprocessor => "Coprocessor",
            BaseClass::UnassignedClass => "Unassigned class",
        })
    }
}
/// **A class and subclass the specification's table names**, in the specification's words.
///
/// The discriminant is the class byte over the subclass byte, so
/// `ClassCode::NonVolatileMemoryController as u16 == 0x0108`. The programming interface byte below
/// the subclass is not part of the value: [`from_code`](ClassCode::from_code) reads a function's
/// 24-bit class code and ignores it, so an Non-Volatile Memory Express (NVMe) controller with
/// interface 2 and an administrative one with interface 3 are the same variant.
///
/// A caller rarely matches the 121 variants. [`base_class`](ClassCode::base_class) answers the
/// class, and [`specification_name`](ClassCode::specification_name) prints the words a `lspci`
/// line carries.
/// Name: ratified 2026-12-16 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u16)]
pub enum ClassCode {
    /// **Non-VGA unclassified device** (`NonVgaUnclassifiedDevice`, PCI Code and ID Assignment
    /// Specification, class 00h subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "non-VGA unclassified device")]
    NonVgaUnclassifiedDevice = 0x0000,
    /// **VGA compatible unclassified device** (`VideoGraphicsArrayCompatibleUnclassifiedDevice`, PCI Code and ID
    /// Assignment Specification, class 00h subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "VGA compatible unclassified device")]
    VideoGraphicsArrayCompatibleUnclassifiedDevice = 0x0001,
    /// **Image coprocessor** (`ImageCoprocessor`, PCI Code and ID Assignment Specification, class
    /// 00h subclass 05h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "image coprocessor")]
    ImageCoprocessor = 0x0005,
    /// **SCSI storage controller** (`SmallComputerSystemInterfaceStorageController`, PCI Code and ID Assignment
    /// Specification, class 01h subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "SCSI storage controller")]
    #[doc(alias = "small computer system interface storage controller")]
    SmallComputerSystemInterfaceStorageController = 0x0100,
    /// **IDE interface** (`IntegratedDriveElectronicsInterface`, PCI Code and ID Assignment Specification, class 01h
    /// subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "IDE interface")]
    #[doc(alias = "integrated drive electronics interface")]
    IntegratedDriveElectronicsInterface = 0x0101,
    /// **Floppy disk controller** (`FloppyDiskController`, PCI Code and ID Assignment
    /// Specification, class 01h subclass 02h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "floppy disk controller")]
    FloppyDiskController = 0x0102,
    /// **IPI bus controller** (`IntelligentPeripheralInterfaceBusController`, PCI Code and ID
    /// Assignment Specification, class 01h subclass 03h).
    ///
    /// Neither pci.ids nor the PCI Code and ID Assignment Specification expands IPI: it is the
    /// Intelligent Peripheral Interface of the American National Standards Institute (ANSI) X3.130,
    /// the parallel storage interface this class means, not an inter-processor interrupt.
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "IPI bus controller")]
    IntelligentPeripheralInterfaceBusController = 0x0103,
    /// **RAID bus controller** (`RedundantArrayOfIndependentDisksBusController`, PCI Code and ID Assignment Specification,
    /// class 01h subclass 04h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "RAID bus controller")]
    #[doc(alias = "redundant array of independent disks bus controller")]
    RedundantArrayOfIndependentDisksBusController = 0x0104,
    /// **ATA controller** (`AdvancedTechnologyAttachmentController`, PCI Code and ID Assignment Specification, class 01h
    /// subclass 05h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "ATA controller")]
    #[doc(alias = "advanced technology attachment controller")]
    AdvancedTechnologyAttachmentController = 0x0105,
    /// **SATA controller** (`SerialAdvancedTechnologyAttachmentController`, PCI Code and ID Assignment Specification, class 01h
    /// subclass 06h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "SATA controller")]
    #[doc(alias = "serial advanced technology attachment controller")]
    SerialAdvancedTechnologyAttachmentController = 0x0106,
    /// **Serial Attached SCSI controller** (`SerialAttachedSmallComputerSystemInterfaceController`, PCI Code and ID
    /// Assignment Specification, class 01h subclass 07h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "Serial Attached SCSI controller")]
    #[doc(alias = "serial attached small computer system interface controller")]
    SerialAttachedSmallComputerSystemInterfaceController = 0x0107,
    /// **Non-Volatile memory controller** (`NonVolatileMemoryController`, PCI Code and ID
    /// Assignment Specification, class 01h subclass 08h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "non-volatile memory controller")]
    NonVolatileMemoryController = 0x0108,
    /// **Universal Flash Storage controller** (`UniversalFlashStorageController`, PCI Code and ID
    /// Assignment Specification, class 01h subclass 09h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "universal flash storage controller")]
    UniversalFlashStorageController = 0x0109,
    /// **Mass storage controller** (`MassStorageController`, PCI Code and ID Assignment
    /// Specification, class 01h subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "mass storage controller")]
    MassStorageController = 0x0180,
    /// **Ethernet controller** (`EthernetController`, PCI Code and ID Assignment Specification,
    /// class 02h subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "ethernet controller")]
    EthernetController = 0x0200,
    /// **Token ring network controller** (`TokenRingNetworkController`, PCI Code and ID Assignment
    /// Specification, class 02h subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "token ring network controller")]
    TokenRingNetworkController = 0x0201,
    /// **FDDI network controller** (`FiberDistributedDataInterfaceNetworkController`, PCI Code and ID Assignment
    /// Specification, class 02h subclass 02h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "FDDI network controller")]
    #[doc(alias = "fiber distributed data interface network controller")]
    FiberDistributedDataInterfaceNetworkController = 0x0202,
    /// **ATM network controller** (`AsynchronousTransferModeNetworkController`, PCI Code and ID Assignment
    /// Specification, class 02h subclass 03h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "ATM network controller")]
    #[doc(alias = "asynchronous transfer mode network controller")]
    AsynchronousTransferModeNetworkController = 0x0203,
    /// **ISDN controller** (`IntegratedServicesDigitalNetworkController`, PCI Code and ID Assignment Specification, class 02h
    /// subclass 04h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "ISDN controller")]
    #[doc(alias = "integrated services digital network controller")]
    IntegratedServicesDigitalNetworkController = 0x0204,
    /// **`WorldFip` controller** (`WorldFipController`, PCI Code and ID Assignment Specification,
    /// class 02h subclass 05h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "worldfip controller")]
    WorldFipController = 0x0205,
    /// **`PICMG` controller** (`PicmgController`, PCI Code and ID Assignment Specification, class
    /// 02h subclass 06h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "PCI industrial computer manufacturers group controller")]
    PicmgController = 0x0206,
    /// **Infiniband controller** (`InfiniBandController`, PCI Code and ID Assignment Specification,
    /// class 02h subclass 07h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "infiniband controller")]
    InfiniBandController = 0x0207,
    /// **Fabric controller** (`FabricController`, PCI Code and ID Assignment Specification, class
    /// 02h subclass 08h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "fabric controller")]
    FabricController = 0x0208,
    /// **Network controller** (`NetworkController`, PCI Code and ID Assignment Specification, class
    /// 02h subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "network controller")]
    NetworkController = 0x0280,
    /// **VGA compatible controller** (`VideoGraphicsArrayCompatibleController`, PCI Code and ID Assignment
    /// Specification, class 03h subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "VGA compatible controller")]
    #[doc(alias = "video graphics array compatible controller")]
    VideoGraphicsArrayCompatibleController = 0x0300,
    /// **`XGA` compatible controller** (`ExtendedGraphicsArrayCompatibleController`, PCI Code and ID Assignment
    /// Specification, class 03h subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "XGA compatible controller")]
    #[doc(alias = "extended graphics array compatible controller")]
    ExtendedGraphicsArrayCompatibleController = 0x0301,
    /// **3D controller** (`ThreeDController`, PCI Code and ID Assignment Specification, class 03h
    /// subclass 02h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "3d controller")]
    ThreeDController = 0x0302,
    /// **Display controller** (`DisplayController`, PCI Code and ID Assignment Specification, class
    /// 03h subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "display controller")]
    DisplayController = 0x0380,
    /// **Multimedia video controller** (`MultimediaVideoController`, PCI Code and ID Assignment
    /// Specification, class 04h subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "multimedia video controller")]
    MultimediaVideoController = 0x0400,
    /// **Multimedia audio controller** (`MultimediaAudioController`, PCI Code and ID Assignment
    /// Specification, class 04h subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "multimedia audio controller")]
    MultimediaAudioController = 0x0401,
    /// **Computer telephony device** (`ComputerTelephonyDevice`, PCI Code and ID Assignment
    /// Specification, class 04h subclass 02h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "computer telephony device")]
    ComputerTelephonyDevice = 0x0402,
    /// **Audio device** (`AudioDevice`, PCI Code and ID Assignment Specification, class 04h
    /// subclass 03h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "audio device")]
    AudioDevice = 0x0403,
    /// **Multimedia controller** (`MultimediaController`, PCI Code and ID Assignment Specification,
    /// class 04h subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "multimedia controller")]
    MultimediaController = 0x0480,
    /// **RAM memory** (`RandomAccessMemory`, PCI Code and ID Assignment Specification, class 05h subclass
    /// 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "RAM memory")]
    #[doc(alias = "random access memory")]
    RandomAccessMemory = 0x0500,
    /// **`FLASH` memory** (`FlashMemory`, PCI Code and ID Assignment Specification, class 05h
    /// subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "flash memory")]
    FlashMemory = 0x0501,
    /// **Compute Express Link (`CXL`)** (`ComputeExpressLink`, PCI Code and ID Assignment Specification, class 05h
    /// subclass 02h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "Compute Express Link (CXL)")]
    #[doc(alias = "compute express link")]
    ComputeExpressLink = 0x0502,
    /// **Memory controller** (`MemoryController`, PCI Code and ID Assignment Specification, class
    /// 05h subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "memory controller")]
    MemoryController = 0x0580,
    /// **Host bridge** (`HostBridge`, PCI Code and ID Assignment Specification, class 06h subclass
    /// 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "host bridge")]
    HostBridge = 0x0600,
    /// **ISA bridge** (`IndustryStandardArchitectureBridge`, PCI Code and ID Assignment Specification, class 06h subclass
    /// 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "ISA bridge")]
    #[doc(alias = "industry standard architecture bridge")]
    IndustryStandardArchitectureBridge = 0x0601,
    /// **EISA bridge** (`ExtendedIndustryStandardArchitectureBridge`, PCI Code and ID Assignment Specification, class 06h subclass
    /// 02h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "EISA bridge")]
    #[doc(alias = "extended industry standard architecture bridge")]
    ExtendedIndustryStandardArchitectureBridge = 0x0602,
    /// **`MicroChannel` bridge** (`MicroChannelBridge`, PCI Code and ID Assignment Specification,
    /// class 06h subclass 03h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "microchannel bridge")]
    MicroChannelBridge = 0x0603,
    /// **PCI bridge** (`PciBridge`, PCI Code and ID Assignment Specification, class 06h subclass
    /// 04h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "pci bridge")]
    PciBridge = 0x0604,
    /// **PCMCIA bridge** (`PersonalComputerMemoryCardInternationalAssociationBridge`, PCI Code and ID Assignment Specification, class 06h
    /// subclass 05h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "PCMCIA bridge")]
    #[doc(alias = "personal computer memory card international association bridge")]
    PersonalComputerMemoryCardInternationalAssociationBridge = 0x0605,
    /// **`NuBus` bridge** (`NuBusBridge`, PCI Code and ID Assignment Specification, class 06h
    /// subclass 06h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "nubus bridge")]
    NuBusBridge = 0x0606,
    /// **CardBus bridge** (`CardBusBridge`, PCI Code and ID Assignment Specification, class 06h
    /// subclass 07h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "cardbus bridge")]
    CardBusBridge = 0x0607,
    /// **`RACEway` bridge** (`RacewayBridge`, PCI Code and ID Assignment Specification, class 06h
    /// subclass 08h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "raceway bridge")]
    RacewayBridge = 0x0608,
    /// **Semi-transparent PCI-to-PCI bridge** (`SemiTransparentPciToPciBridge`, PCI Code and ID
    /// Assignment Specification, class 06h subclass 09h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "semi-transparent pci-to-pci bridge")]
    SemiTransparentPciToPciBridge = 0x0609,
    /// **InfiniBand to PCI host bridge** (`InfiniBandToPciHostBridge`, PCI Code and ID Assignment
    /// Specification, class 06h subclass 0ah).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "infiniband to pci host bridge")]
    InfiniBandToPciHostBridge = 0x060a,
    /// **Bridge** (`Bridge`, PCI Code and ID Assignment Specification, class 06h subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "bridge")]
    Bridge = 0x0680,
    /// **Serial controller** (`SerialController`, PCI Code and ID Assignment Specification, class
    /// 07h subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "serial controller")]
    SerialController = 0x0700,
    /// **Parallel controller** (`ParallelController`, PCI Code and ID Assignment Specification,
    /// class 07h subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "parallel controller")]
    ParallelController = 0x0701,
    /// **Multiport serial controller** (`MultiportSerialController`, PCI Code and ID Assignment
    /// Specification, class 07h subclass 02h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "multiport serial controller")]
    MultiportSerialController = 0x0702,
    /// **Modem** (`Modem`, PCI Code and ID Assignment Specification, class 07h subclass 03h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "modem")]
    Modem = 0x0703,
    /// **GPIB controller** (`GeneralPurposeInterfaceBusController`, PCI Code and ID Assignment Specification, class 07h
    /// subclass 04h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "GPIB controller")]
    #[doc(alias = "general purpose interface bus controller")]
    GeneralPurposeInterfaceBusController = 0x0704,
    /// **Smard Card controller** (`SmartCardController`, PCI Code and ID Assignment Specification,
    /// class 07h subclass 05h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "smart card controller")]
    SmartCardController = 0x0705,
    /// **Communication controller** (`CommunicationController`, PCI Code and ID Assignment
    /// Specification, class 07h subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "communication controller")]
    CommunicationController = 0x0780,
    /// **PIC** (`ProgrammableInterruptController`, PCI Code and ID Assignment Specification, class 08h subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "PIC")]
    #[doc(alias = "programmable interrupt controller")]
    ProgrammableInterruptController = 0x0800,
    /// **DMA controller** (`DirectMemoryAccessController`, PCI Code and ID Assignment Specification, class 08h
    /// subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "DMA controller")]
    #[doc(alias = "direct memory access controller")]
    DirectMemoryAccessController = 0x0801,
    /// **Timer** (`Timer`, PCI Code and ID Assignment Specification, class 08h subclass 02h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "timer")]
    Timer = 0x0802,
    /// **RTC** (`RealTimeClock`, PCI Code and ID Assignment Specification, class 08h subclass 03h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "RTC")]
    #[doc(alias = "real-time clock")]
    RealTimeClock = 0x0803,
    /// **PCI Hot-plug controller** (`PciHotPlugController`, PCI Code and ID Assignment
    /// Specification, class 08h subclass 04h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "pci hot-plug controller")]
    PciHotPlugController = 0x0804,
    /// **SD Host controller** (`SdHostController`, PCI Code and ID Assignment Specification, class
    /// 08h subclass 05h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "secure digital host controller")]
    SdHostController = 0x0805,
    /// **IOMMU** (`IoMemoryManagementUnit`, PCI Code and ID Assignment Specification, class 08h subclass 06h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "IOMMU")]
    #[doc(alias = "input-output memory management unit")]
    IoMemoryManagementUnit = 0x0806,
    /// **Root Complex Event Collector** (`RootComplexEventCollector`, PCI Code and ID Assignment
    /// Specification, class 08h subclass 07h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "root complex event collector")]
    RootComplexEventCollector = 0x0807,
    /// **System peripheral** (`SystemPeripheral`, PCI Code and ID Assignment Specification, class
    /// 08h subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "system peripheral")]
    SystemPeripheral = 0x0880,
    /// **Timing Card** (`TimingCard`, PCI Code and ID Assignment Specification, class 08h subclass
    /// 99h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "timing card")]
    TimingCard = 0x0899,
    /// **Keyboard controller** (`KeyboardController`, PCI Code and ID Assignment Specification,
    /// class 09h subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "keyboard controller")]
    KeyboardController = 0x0900,
    /// **Digitizer Pen** (`DigitizerPen`, PCI Code and ID Assignment Specification, class 09h
    /// subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "digitizer pen")]
    DigitizerPen = 0x0901,
    /// **Mouse controller** (`MouseController`, PCI Code and ID Assignment Specification, class 09h
    /// subclass 02h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "mouse controller")]
    MouseController = 0x0902,
    /// **Scanner controller** (`ScannerController`, PCI Code and ID Assignment Specification, class
    /// 09h subclass 03h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "scanner controller")]
    ScannerController = 0x0903,
    /// **Gameport controller** (`GameportController`, PCI Code and ID Assignment Specification,
    /// class 09h subclass 04h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "gameport controller")]
    GameportController = 0x0904,
    /// **Input device controller** (`InputDeviceController`, PCI Code and ID Assignment
    /// Specification, class 09h subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "input device controller")]
    InputDeviceController = 0x0980,
    /// **Generic Docking Station** (`GenericDockingStation`, PCI Code and ID Assignment
    /// Specification, class 0ah subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "generic docking station")]
    GenericDockingStation = 0x0a00,
    /// **Docking Station** (`DockingStation`, PCI Code and ID Assignment Specification, class 0ah
    /// subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "docking station")]
    DockingStation = 0x0a80,
    /// **386** (`I386`, PCI Code and ID Assignment Specification, class 0bh subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "386")]
    I386 = 0x0b00,
    /// **486** (`I486`, PCI Code and ID Assignment Specification, class 0bh subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "486")]
    I486 = 0x0b01,
    /// **Pentium** (`Pentium`, PCI Code and ID Assignment Specification, class 0bh subclass 02h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "pentium")]
    Pentium = 0x0b02,
    /// **Alpha** (`Alpha`, PCI Code and ID Assignment Specification, class 0bh subclass 10h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "alpha")]
    Alpha = 0x0b10,
    /// **Power PC** (`PowerPc`, PCI Code and ID Assignment Specification, class 0bh subclass 20h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "power PC")]
    PowerPc = 0x0b20,
    /// **MIPS** (`Mips`, PCI Code and ID Assignment Specification, class 0bh subclass 30h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "microprocessor without interlocked pipeline stages")]
    Mips = 0x0b30,
    /// **Co-processor** (`CoProcessor`, PCI Code and ID Assignment Specification, class 0bh
    /// subclass 40h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "co-processor")]
    CoProcessor = 0x0b40,
    /// **`FireWire` (IEEE 1394)** (`FireWireController`, PCI Code and ID Assignment Specification,
    /// class 0ch subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "firewire IEEE 1394 controller")]
    FireWireController = 0x0c00,
    /// **`ACCESS` Bus** (`AccessBusController`, PCI Code and ID Assignment Specification, class 0ch
    /// subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "access bus")]
    AccessBusController = 0x0c01,
    /// **SSA** (`SerialStorageArchitectureController`, PCI Code and ID Assignment Specification, class 0ch subclass 02h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "SSA")]
    #[doc(alias = "serial storage architecture controller")]
    SerialStorageArchitectureController = 0x0c02,
    /// **USB controller** (`UsbController`, PCI Code and ID Assignment Specification, class 0ch
    /// subclass 03h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "universal serial bus controller")]
    UsbController = 0x0c03,
    /// **Fibre Channel** (`FibreChannelController`, PCI Code and ID Assignment Specification, class
    /// 0ch subclass 04h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "fibre channel controller")]
    FibreChannelController = 0x0c04,
    /// **`SMBus`** (`SystemManagementBusController`, PCI Code and ID Assignment Specification, class 0ch subclass
    /// 05h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "SMBus")]
    #[doc(alias = "system management bus controller")]
    SystemManagementBusController = 0x0c05,
    /// **InfiniBand** (`InfiniBand`, PCI Code and ID Assignment Specification, class 0ch subclass
    /// 06h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "infiniband")]
    InfiniBand = 0x0c06,
    /// **IPMI Interface** (`IntelligentPlatformManagementInterface`, PCI Code and ID Assignment Specification, class 0ch
    /// subclass 07h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "IPMI Interface")]
    #[doc(alias = "intelligent platform management interface")]
    IntelligentPlatformManagementInterface = 0x0c07,
    /// **`SERCOS` interface** (`SerialRealTimeCommunicationSystemInterface`, PCI Code and ID Assignment Specification, class
    /// 0ch subclass 08h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "SERCOS interface")]
    #[doc(alias = "serial real-time communication system interface")]
    SerialRealTimeCommunicationSystemInterface = 0x0c08,
    /// **CANBUS** (`ControllerAreaNetworkBusController`, PCI Code and ID Assignment Specification, class 0ch subclass
    /// 09h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "CANBUS")]
    #[doc(alias = "controller area network bus controller")]
    ControllerAreaNetworkBusController = 0x0c09,
    /// **MIPI I3C** (`MipiImprovedInterIntegratedCircuitController`, PCI Code and ID Assignment Specification, class 0ch
    /// subclass 0ah).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "MIPI I3C")]
    #[doc(
        alias = "mobile industry processor interface improved inter integrated circuit controller"
    )]
    MipiImprovedInterIntegratedCircuitController = 0x0c0a,
    /// **Serial bus controller** (`SerialBusController`, PCI Code and ID Assignment Specification,
    /// class 0ch subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "serial bus controller")]
    SerialBusController = 0x0c80,
    /// **`IRDA` controller** (`IrdaController`, PCI Code and ID Assignment Specification, class 0dh
    /// subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "infrared data association controller")]
    IrdaController = 0x0d00,
    /// **Consumer `IR` controller** (`ConsumerInfraredController`, PCI Code and ID Assignment
    /// Specification, class 0dh subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "Consumer IR controller")]
    #[doc(alias = "consumer infrared controller")]
    ConsumerInfraredController = 0x0d01,
    /// **RF controller** (`RadioFrequencyController`, PCI Code and ID Assignment Specification, class 0dh
    /// subclass 10h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "RF controller")]
    #[doc(alias = "radio frequency controller")]
    RadioFrequencyController = 0x0d10,
    /// **Bluetooth** (`Bluetooth`, PCI Code and ID Assignment Specification, class 0dh subclass
    /// 11h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "bluetooth")]
    Bluetooth = 0x0d11,
    /// **Broadband** (`Broadband`, PCI Code and ID Assignment Specification, class 0dh subclass
    /// 12h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "broadband")]
    Broadband = 0x0d12,
    /// **802.11a 5 `GHz` controller** (`Ieee80211aController`, PCI Code and ID Assignment
    /// Specification, class 0dh subclass 20h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "IEEE 802.11a 5 GHz controller")]
    Ieee80211aController = 0x0d20,
    /// **802.11b 2.4 `GHz` controller** (`Ieee80211bController`, PCI Code and ID Assignment
    /// Specification, class 0dh subclass 21h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "IEEE 802.11b 2.4 GHz controller")]
    Ieee80211bController = 0x0d21,
    /// **Cellular controller/modem** (`CellularControllerModem`, PCI Code and ID Assignment
    /// Specification, class 0dh subclass 40h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "cellular controller/modem")]
    CellularControllerModem = 0x0d40,
    /// **Cellular controller/modem plus Ethernet (802.11)** (`CellularControllerModemPlusEthernet`,
    /// PCI Code and ID Assignment Specification, class 0dh subclass 41h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "cellular controller/modem plus ethernet (802.11)")]
    CellularControllerModemPlusEthernet = 0x0d41,
    /// **Wireless controller** (`WirelessController`, PCI Code and ID Assignment Specification,
    /// class 0dh subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "wireless controller")]
    WirelessController = 0x0d80,
    /// **I2O** (`IntelligentIo`, PCI Code and ID Assignment Specification, class 0eh subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "I2O")]
    #[doc(alias = "intelligent input output")]
    IntelligentIo = 0x0e00,
    /// **Satellite `TV` controller** (`SatelliteTelevisionController`, PCI Code and ID Assignment
    /// Specification, class 0fh subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "Satellite TV controller")]
    #[doc(alias = "satellite television controller")]
    SatelliteTelevisionController = 0x0f01,
    /// **Satellite audio communication controller** (`SatelliteAudioCommunicationController`, PCI
    /// Code and ID Assignment Specification, class 0fh subclass 02h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "satellite audio communication controller")]
    SatelliteAudioCommunicationController = 0x0f02,
    /// **Satellite voice communication controller** (`SatelliteVoiceCommunicationController`, PCI
    /// Code and ID Assignment Specification, class 0fh subclass 03h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "satellite voice communication controller")]
    SatelliteVoiceCommunicationController = 0x0f03,
    /// **Satellite data communication controller** (`SatelliteDataCommunicationController`, PCI
    /// Code and ID Assignment Specification, class 0fh subclass 04h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "satellite data communication controller")]
    SatelliteDataCommunicationController = 0x0f04,
    /// **Network and computing encryption device** (`NetworkAndComputingEncryptionDevice`, PCI Code
    /// and ID Assignment Specification, class 10h subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "network and computing encryption device")]
    NetworkAndComputingEncryptionDevice = 0x1000,
    /// **Entertainment encryption device** (`EntertainmentEncryptionDevice`, PCI Code and ID
    /// Assignment Specification, class 10h subclass 10h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "entertainment encryption device")]
    EntertainmentEncryptionDevice = 0x1010,
    /// **Encryption controller** (`EncryptionController`, PCI Code and ID Assignment Specification,
    /// class 10h subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "encryption controller")]
    EncryptionController = 0x1080,
    /// **`DPIO` module** (`DpioModule`, PCI Code and ID Assignment Specification, class 11h
    /// subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "display parallel input output module")]
    DpioModule = 0x1100,
    /// **Performance counters** (`PerformanceCounters`, PCI Code and ID Assignment Specification,
    /// class 11h subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "performance counters")]
    PerformanceCounters = 0x1101,
    /// **Communication synchronizer** (`CommunicationSynchronizer`, PCI Code and ID Assignment
    /// Specification, class 11h subclass 10h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "communication synchronizer")]
    CommunicationSynchronizer = 0x1110,
    /// **Signal processing management** (`SignalProcessingManagement`, PCI Code and ID Assignment
    /// Specification, class 11h subclass 20h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "signal processing management")]
    SignalProcessingManagement = 0x1120,
    /// **Signal processing controller** (`SignalProcessingController`, PCI Code and ID Assignment
    /// Specification, class 11h subclass 80h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "signal processing controller")]
    SignalProcessingController = 0x1180,
    /// **Processing accelerators** (`ProcessingAccelerators`, PCI Code and ID Assignment
    /// Specification, class 12h subclass 00h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "processing accelerators")]
    ProcessingAccelerators = 0x1200,
    /// **SNIA Smart Data Accelerator Interface (`SDXI`) controller** (`SmartDataAcceleratorInterfaceController`, PCI Code
    /// and ID Assignment Specification, class 12h subclass 01h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "SNIA Smart Data Accelerator Interface (SDXI) controller")]
    #[doc(
        alias = "storage networking industry association smart data accelerator interface controller"
    )]
    SmartDataAcceleratorInterfaceController = 0x1201,
    /// **Non-Essential Instrumentation** (`NonEssentialInstrumentation`, PCI Code and ID Assignment
    /// Specification, class 13h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "non-essential instrumentation")]
    NonEssentialInstrumentation = 0x1300,
    /// **Coprocessor** (`Coprocessor`, PCI Code and ID Assignment Specification, class 40h).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "coprocessor")]
    Coprocessor = 0x4000,
    /// **Unassigned class** (`UnassignedClass`, PCI Code and ID Assignment Specification, class
    /// ffh).
    /// Name: ratified 2026-12-16 (UTC).
    #[doc(alias = "unassigned class")]
    UnassignedClass = 0xff00,
}

/// Every variant with the specification's words, in code order.
const NAMES: [(ClassCode, &str); 121] = [
    (
        ClassCode::NonVgaUnclassifiedDevice,
        "Non-VGA unclassified device",
    ),
    (
        ClassCode::VideoGraphicsArrayCompatibleUnclassifiedDevice,
        "VGA compatible unclassified device",
    ),
    (ClassCode::ImageCoprocessor, "Image coprocessor"),
    (
        ClassCode::SmallComputerSystemInterfaceStorageController,
        "SCSI storage controller",
    ),
    (
        ClassCode::IntegratedDriveElectronicsInterface,
        "IDE interface",
    ),
    (ClassCode::FloppyDiskController, "Floppy disk controller"),
    (
        ClassCode::IntelligentPeripheralInterfaceBusController,
        "IPI bus controller",
    ),
    (
        ClassCode::RedundantArrayOfIndependentDisksBusController,
        "RAID bus controller",
    ),
    (
        ClassCode::AdvancedTechnologyAttachmentController,
        "ATA controller",
    ),
    (
        ClassCode::SerialAdvancedTechnologyAttachmentController,
        "SATA controller",
    ),
    (
        ClassCode::SerialAttachedSmallComputerSystemInterfaceController,
        "Serial Attached SCSI controller",
    ),
    (
        ClassCode::NonVolatileMemoryController,
        "Non-Volatile memory controller",
    ),
    (
        ClassCode::UniversalFlashStorageController,
        "Universal Flash Storage controller",
    ),
    (ClassCode::MassStorageController, "Mass storage controller"),
    (ClassCode::EthernetController, "Ethernet controller"),
    (
        ClassCode::TokenRingNetworkController,
        "Token ring network controller",
    ),
    (
        ClassCode::FiberDistributedDataInterfaceNetworkController,
        "FDDI network controller",
    ),
    (
        ClassCode::AsynchronousTransferModeNetworkController,
        "ATM network controller",
    ),
    (
        ClassCode::IntegratedServicesDigitalNetworkController,
        "ISDN controller",
    ),
    (ClassCode::WorldFipController, "WorldFip controller"),
    (ClassCode::PicmgController, "PICMG controller"),
    (ClassCode::InfiniBandController, "Infiniband controller"),
    (ClassCode::FabricController, "Fabric controller"),
    (ClassCode::NetworkController, "Network controller"),
    (
        ClassCode::VideoGraphicsArrayCompatibleController,
        "VGA compatible controller",
    ),
    (
        ClassCode::ExtendedGraphicsArrayCompatibleController,
        "XGA compatible controller",
    ),
    (ClassCode::ThreeDController, "3D controller"),
    (ClassCode::DisplayController, "Display controller"),
    (
        ClassCode::MultimediaVideoController,
        "Multimedia video controller",
    ),
    (
        ClassCode::MultimediaAudioController,
        "Multimedia audio controller",
    ),
    (
        ClassCode::ComputerTelephonyDevice,
        "Computer telephony device",
    ),
    (ClassCode::AudioDevice, "Audio device"),
    (ClassCode::MultimediaController, "Multimedia controller"),
    (ClassCode::RandomAccessMemory, "RAM memory"),
    (ClassCode::FlashMemory, "FLASH memory"),
    (ClassCode::ComputeExpressLink, "CXL"),
    (ClassCode::MemoryController, "Memory controller"),
    (ClassCode::HostBridge, "Host bridge"),
    (ClassCode::IndustryStandardArchitectureBridge, "ISA bridge"),
    (
        ClassCode::ExtendedIndustryStandardArchitectureBridge,
        "EISA bridge",
    ),
    (ClassCode::MicroChannelBridge, "MicroChannel bridge"),
    (ClassCode::PciBridge, "PCI bridge"),
    (
        ClassCode::PersonalComputerMemoryCardInternationalAssociationBridge,
        "PCMCIA bridge",
    ),
    (ClassCode::NuBusBridge, "NuBus bridge"),
    (ClassCode::CardBusBridge, "CardBus bridge"),
    (ClassCode::RacewayBridge, "RACEway bridge"),
    (
        ClassCode::SemiTransparentPciToPciBridge,
        "Semi-transparent PCI-to-PCI bridge",
    ),
    (
        ClassCode::InfiniBandToPciHostBridge,
        "InfiniBand to PCI host bridge",
    ),
    (ClassCode::Bridge, "Bridge"),
    (ClassCode::SerialController, "Serial controller"),
    (ClassCode::ParallelController, "Parallel controller"),
    (
        ClassCode::MultiportSerialController,
        "Multiport serial controller",
    ),
    (ClassCode::Modem, "Modem"),
    (
        ClassCode::GeneralPurposeInterfaceBusController,
        "GPIB controller",
    ),
    (ClassCode::SmartCardController, "Smard Card controller"),
    (
        ClassCode::CommunicationController,
        "Communication controller",
    ),
    (ClassCode::ProgrammableInterruptController, "PIC"),
    (ClassCode::DirectMemoryAccessController, "DMA controller"),
    (ClassCode::Timer, "Timer"),
    (ClassCode::RealTimeClock, "RTC"),
    (ClassCode::PciHotPlugController, "PCI Hot-plug controller"),
    (ClassCode::SdHostController, "SD Host controller"),
    (ClassCode::IoMemoryManagementUnit, "IOMMU"),
    (
        ClassCode::RootComplexEventCollector,
        "Root Complex Event Collector",
    ),
    (ClassCode::SystemPeripheral, "System peripheral"),
    (ClassCode::TimingCard, "Timing Card"),
    (ClassCode::KeyboardController, "Keyboard controller"),
    (ClassCode::DigitizerPen, "Digitizer Pen"),
    (ClassCode::MouseController, "Mouse controller"),
    (ClassCode::ScannerController, "Scanner controller"),
    (ClassCode::GameportController, "Gameport controller"),
    (ClassCode::InputDeviceController, "Input device controller"),
    (ClassCode::GenericDockingStation, "Generic Docking Station"),
    (ClassCode::DockingStation, "Docking Station"),
    (ClassCode::I386, "386"),
    (ClassCode::I486, "486"),
    (ClassCode::Pentium, "Pentium"),
    (ClassCode::Alpha, "Alpha"),
    (ClassCode::PowerPc, "Power PC"),
    (ClassCode::Mips, "MIPS"),
    (ClassCode::CoProcessor, "Co-processor"),
    (ClassCode::FireWireController, "FireWire (IEEE 1394)"),
    (ClassCode::AccessBusController, "ACCESS Bus"),
    (ClassCode::SerialStorageArchitectureController, "SSA"),
    (ClassCode::UsbController, "USB controller"),
    (ClassCode::FibreChannelController, "Fibre Channel"),
    (ClassCode::SystemManagementBusController, "SMBus"),
    (ClassCode::InfiniBand, "InfiniBand"),
    (
        ClassCode::IntelligentPlatformManagementInterface,
        "IPMI Interface",
    ),
    (
        ClassCode::SerialRealTimeCommunicationSystemInterface,
        "SERCOS interface",
    ),
    (ClassCode::ControllerAreaNetworkBusController, "CANBUS"),
    (
        ClassCode::MipiImprovedInterIntegratedCircuitController,
        "MIPI I3C",
    ),
    (ClassCode::SerialBusController, "Serial bus controller"),
    (ClassCode::IrdaController, "IRDA controller"),
    (
        ClassCode::ConsumerInfraredController,
        "Consumer IR controller",
    ),
    (ClassCode::RadioFrequencyController, "RF controller"),
    (ClassCode::Bluetooth, "Bluetooth"),
    (ClassCode::Broadband, "Broadband"),
    (ClassCode::Ieee80211aController, "802.11a 5 GHz controller"),
    (
        ClassCode::Ieee80211bController,
        "802.11b 2.4 GHz controller",
    ),
    (
        ClassCode::CellularControllerModem,
        "Cellular controller/modem",
    ),
    (
        ClassCode::CellularControllerModemPlusEthernet,
        "Cellular controller/modem plus Ethernet (802.11)",
    ),
    (ClassCode::WirelessController, "Wireless controller"),
    (ClassCode::IntelligentIo, "I2O"),
    (
        ClassCode::SatelliteTelevisionController,
        "Satellite TV controller",
    ),
    (
        ClassCode::SatelliteAudioCommunicationController,
        "Satellite audio communication controller",
    ),
    (
        ClassCode::SatelliteVoiceCommunicationController,
        "Satellite voice communication controller",
    ),
    (
        ClassCode::SatelliteDataCommunicationController,
        "Satellite data communication controller",
    ),
    (
        ClassCode::NetworkAndComputingEncryptionDevice,
        "Network and computing encryption device",
    ),
    (
        ClassCode::EntertainmentEncryptionDevice,
        "Entertainment encryption device",
    ),
    (ClassCode::EncryptionController, "Encryption controller"),
    (ClassCode::DpioModule, "DPIO module"),
    (ClassCode::PerformanceCounters, "Performance counters"),
    (
        ClassCode::CommunicationSynchronizer,
        "Communication synchronizer",
    ),
    (
        ClassCode::SignalProcessingManagement,
        "Signal processing management",
    ),
    (
        ClassCode::SignalProcessingController,
        "Signal processing controller",
    ),
    (ClassCode::ProcessingAccelerators, "Processing accelerators"),
    (
        ClassCode::SmartDataAcceleratorInterfaceController,
        "SNIA Smart Data Accelerator Interface (SDXI) controller",
    ),
    (
        ClassCode::NonEssentialInstrumentation,
        "Non-Essential Instrumentation",
    ),
    (ClassCode::Coprocessor, "Coprocessor"),
    (ClassCode::UnassignedClass, "Unassigned class"),
];

impl ClassCode {
    /// The class and subclass bytes, as a function's class code carries them: the programming
    /// interface byte and the revision are zero.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn code(self) -> u32 {
        (self as u32) << 8
    }

    /// The class a 24-bit class code names, with its programming interface byte ignored.
    ///
    /// `None` for a class and subclass the table does not name, which is how a device that
    /// answers with arbitrary bytes is reported rather than guessed at.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn from_code(class: u32) -> Option<ClassCode> {
        let pair = ((class >> 8) & 0xffff) as u16;
        // Walked from the end down, so the counter can only reach zero and the walk always
        // finishes.
        let mut index = NAMES.len();
        while index > 0 {
            index -= 1;
            if NAMES[index].0 as u16 == pair {
                return Some(NAMES[index].0);
            }
        }
        None
    }

    /// The class and subclass the value names, as the specification's own words.
    ///
    /// The string is the vendored source's, verbatim, so it compares equal to the text a
    /// `pci.ids`-driven tool prints: class 07h subclass 05h answers `"Smard Card controller"`,
    /// the source's spelling of a smart card controller.
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub fn specification_name(self) -> &'static str {
        let (_, name) = NAMES
            .iter()
            .find(|(code, _)| *code == self)
            .expect("every class code has a name in NAMES");
        name
    }

    /// The base class the variant belongs to: the top byte of [`code`](ClassCode::code).
    /// Name: ratified 2026-12-16 (UTC).
    #[must_use]
    pub const fn base_class(self) -> BaseClass {
        match BaseClass::from_code((self as u16 >> 8) as u8) {
            Some(base) => base,
            // No variant has a class byte outside the table.
            None => BaseClass::UnassignedClass,
        }
    }
}

impl fmt::Display for ClassCode {
    /// The specification's words for the class and subclass, as its table prints them.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.specification_name())
    }
}
