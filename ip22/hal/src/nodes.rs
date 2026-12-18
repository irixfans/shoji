//! Names the Indy's ARC tree gives its nodes, shared by the stage that builds the tree (`devarc/src/ip22.rs`, by
//! `#[path]`), the HAL that finds a node by name and the manifest of `ip22/setup`, whose `[Map.Display]` line maps it.

/// The Newport display controller's identifier. Setup's loader looks it up in `[Map.Display]` of the OEM CD's
/// `TXTSETUP.SIF`, which `ip22/setup/manifest.toml` extends with the same name.
pub const NEWPORT_DISPLAY: &str = "SGI-NEWPORT";

/// The keyboard and pointer peripherals' identifiers. Setup's loader looks them up in `[Map.Keyboard]` and `[Map.Mouse]` of the OEM CD's
/// `TXTSETUP.SIF`, which `ip22/setup/manifest.toml` extends to Microsoft's own `i8042prt` entries: the IOC's keyboard port is an 8042
/// interface, so no driver of ours is involved. The pointer's carries "PS2": i8042prt attaches no mouse to a pointer peripheral
/// whose identifier lacks it.
pub const KEYBOARD_ID: &str = "SGI-IOC2-KEYB";
pub const POINTER_ID: &str = "SGI-IOC2-PS2";

/// The display controller nodes the stage adds, in key order: the real node alone.
pub const DISPLAY_NODES: [&str; 1] = [NEWPORT_DISPLAY];

/// The Indy's two Z85C30 channels in the IOC, B (the PROM console and the HAL's debug port) at the lower address: command at +0,
/// data at +4, each an 8-byte window (IOC 4.1, `crates/ioc2` `SCC_B_CMD`).
pub const SCC_PORTS: [u32; 2] = [z85c30::IOC2_B_CMD as u32, z85c30::IOC2_A_CMD as u32];
pub const SCC_LEN: u32 = 8;
/// One INT3 mappable bit serves both channels: ARC level 2, vector 5, which is mappable-0 bit 5 behind local 0 bit 7 on IP2. IRIX
/// registers vector 21 (group 2 bit 5) and no write-register-2 vector (chips devices/int2, software expectation).
const SCC_INTERRUPT: [u32; 3] = [2, 5, 0];
pub const SERIAL_NODE: &str = "scc";

/// The resource list of channel `n`'s SerialController node: the port as the tree gives every on-board register (a memory-space
/// Port descriptor) and the interrupt. No baud-clock block: stock Serial accepts only 1.8432, 3.072, 4.2336 and 8 MHz and its
/// error path for any other value dereferences NULL (STOP 0x1E), and the SCC's 3.672 MHz is sccser's own constant.
pub fn serial_resources(out: &mut [u8], n: usize) -> usize {
    arcfw::tree::resource_list(out, &[(1, [SCC_PORTS[n], 0, SCC_LEN]), (2, SCC_INTERRUPT)], &[])
}

/// Identifier of a SCSI adapter node: the miniport's service entry (`*WD33C93`) matches it.
pub const SCSI_NODE: &str = "WD33C93";

/// The resource list of SCSI channel `n`'s adapter node: the chip's window, the HPC3 channel's DMA registers, its INT3 source
/// and a block of device data (version words and the chip clock in MHz, as the Indy's node has carried since the first boot).
pub fn scsi_resources(out: &mut [u8], n: usize) -> usize {
    let l = hpc3::Layout::SCSI[n];
    let res = [(3, [hpc3::PHYS + l.wd, 0, hpc3::SCSI_CHIP_LEN]), (3, [hpc3::PHYS + l.dma, 0, hpc3::SCSI_DMA_LEN]), (2, [0, hpc3::SCSI_IRQ_BIT[n], 0])];
    arcfw::tree::resource_list(out, &res, &[0x0002_0001, 0, 20])
}

/// Words of [`serial_report`]'s list.
pub const SERIAL_REPORT_WORDS: usize = 5 + 4 * SCC_PORTS.len();

/// The CM_RESOURCE_LIST the HAL reports for both channels, one full descriptor on the Internal bus 0 with the same two port
/// ranges as the nodes, so a serial driver that claims a node's range finds the HAL's claim on it. Interface and bus are the
/// nodes' parent; whether the kernel's conflict test sees them this way is untested.
pub fn serial_report() -> [u32; SERIAL_REPORT_WORDS] {
    let mut l = [0u32; SERIAL_REPORT_WORDS];
    // list count, interface Internal, bus, partial list version 1 revision 1, descriptor count
    l[..5].copy_from_slice(&[1, 0, 0, 0x0001_0001, SCC_PORTS.len() as u32]);
    for (i, &start) in SCC_PORTS.iter().enumerate() {
        // type Port (1), share DeviceExclusive (1), flags 0 (memory space); a 64-bit start, then the length
        l[5 + 4 * i..9 + 4 * i].copy_from_slice(&[1 | 1 << 8, start, 0, SCC_LEN]);
    }
    l
}

/// What stock `Serial` compares with each node's port start to leave the debugger's port alone: channel B, which the HAL's
/// `KdPort*` routines and its fatal-error lines use.
pub const DEBUG_PORT: u32 = SCC_PORTS[0];

#[cfg(test)]
mod tests {
    use super::*;

    /// A [[driver]] table of the manifest is what the CD's map line is built from, so the two must name one string.
    #[test]
    fn the_setup_manifest_maps_the_identifier_the_tree_reports() {
        let m = include_str!("../../setup/manifest.toml");
        assert!(m.contains(&std::format!("identifier = \"{NEWPORT_DISPLAY}\"")), "manifest.toml names another identifier");
    }

    /// A stock keyboard [[driver]] makes the CD's map lines from the same strings the tree reports.
    #[test]
    fn the_setup_manifest_maps_the_keyboard_and_pointer_identifiers_onto_stock_i8042prt() {
        let m = include_str!("../../setup/manifest.toml");
        for want in ["class = \"keyboard\"", "routes = [\"text\"]", "stock = \"i8042prt\"", "pointer_key = \"ioc2ptr\""] {
            assert!(m.contains(want), "{want}");
        }
        assert!(m.contains(&std::format!("identifier = \"{KEYBOARD_ID}\"")) && m.contains(&std::format!("pointer_identifier = \"{POINTER_ID}\"")));
    }

    /// No driver, file or stand-in of ours stands behind the keyboard: Microsoft's i8042prt.sys stays as it is on the CD.
    #[test]
    fn the_keyboard_installs_nothing_of_ours() {
        let m = include_str!("../../setup/manifest.toml");
        assert!(!m.contains("I8042PRT") && !m.contains("ioc2kbd.sys") && !m.contains("build:kbd"), "a keyboard file of ours is listed");
    }

    #[test]
    fn the_identifiers_are_not_the_retail_ps2_names() {
        for id in [KEYBOARD_ID, POINTER_ID] {
            assert!(id != "PCAT_ENHANCED" && id != "PS2 MOUSE" && !id.to_ascii_uppercase().ends_with("MOUSE"), "{id} matches a retail map pattern");
        }
    }

    #[test]
    fn the_pointer_identifier_names_ps2_because_i8042prt_looks_for_it() {
        assert!(POINTER_ID.contains("PS2"));
    }

    /// Setup takes the first display controller, so a stand-in ahead of the real node would hide it from the loader's map.
    #[test]
    fn the_first_display_node_is_the_newport() {
        assert_eq!(DISPLAY_NODES, [NEWPORT_DISPLAY]);
    }

    #[test]
    fn the_hal_finds_the_node_by_the_constant() {
        let src = include_str!("exports.rs");
        assert!(src.contains("display_node_named(&mem, block, nodes::NEWPORT_DISPLAY.as_bytes()"));
    }

    #[test]
    fn the_display_is_a_driver_of_the_cd_with_no_stand_in() {
        let m = include_str!("../../setup/manifest.toml");
        assert!(!m.contains("legacy_standins =") && !m.contains("dest = \"MIPS/JAZZG364.SYS\""), "a stand-in file is back");
        for want in ["name = \"newport\"", "class = \"display\"", "routes = [\"text\"]", "sys = \"build:newport.sys\"", "dll = \"build:newport.dll\""] {
            assert!(m.contains(want), "{want}");
        }
    }

    /// Text mode makes no Device0 key by itself, and without it Win32 stops at DISPLAY_DRIVER.DLL.
    #[test]
    fn the_oem_entry_keeps_the_device0_values() {
        let t = include_str!("../../setup/txtsetup.oem");
        assert!(t.contains("value = \"Device0\", InstalledDisplayDrivers, REG_MULTI_SZ, \"newport\""));
        assert!(t.contains("value = \"Device0\", VgaCompatible, REG_DWORD, 0"));
    }

    /// opengl32 loads the DLL that OpenGLDrivers names for the running display driver.
    #[test]
    fn an_inf_registers_the_opengl_driver_for_newport() {
        let inf = include_str!("../../setup/inf/newptgl.inf");
        assert!(inf.contains("HKLM,\"SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\OpenGLDrivers\",\"newport\",0,\"newptgl\""));
        let cmd = include_str!("../../setup/cmdlines.txt");
        assert!(cmd.contains("InstallHinfSection DefaultInstall 128 .\\NEWPTGL.INF"));
        let m = include_str!("../../setup/manifest.toml");
        assert!(m.contains("dest = \"$OEM$/NEWPTGL.INF\"\nsource = \"inf/newptgl.inf\""));
        assert!(m.contains("dest = \"$OEM$/$$/SYSTEM32/NEWPTGL.DLL\"\nsource = \"build:newptgl.dll\""));
    }

    /// The Indigo2's answer set installs the same HAL, drivers and identifiers as the Indy's under the one computer id SGI_IP22, and
    /// only its names say Indigo2.
    #[test]
    fn the_indigo2_setup_is_the_indys_files_under_indigo2_names() {
        let (indy, indigo2) = (include_str!("../../setup/manifest.toml"), include_str!("../../setup-indigo2/manifest.toml"));
        assert_eq!(indy.lines().skip(1).collect::<std::vec::Vec<_>>(), indigo2.lines().skip(1).collect::<std::vec::Vec<_>>(), "manifest tables differ");
        let (oem, sif) = (include_str!("../../setup-indigo2/txtsetup.oem"), include_str!("../../setup-indigo2/winnt.sif"));
        assert!(oem.contains("computer = SGI_IP22\n") && oem.contains("SGI_IP22 = \"SGI Indigo2 (IP22)\", SGI_IP22\n") && oem.contains("[Files.computer.SGI_IP22]"));
        assert!(sif.contains("ComputerType = \"SGI Indigo2 (IP22)\", OEM"));
        assert!(sif.contains("\"SGI Newport (Indigo2)\" = OEM") && oem.contains("NEWPORT = \"SGI Newport (Indigo2)\""));
        for t in [oem, sif] {
            assert!(!t.lines().filter(|l| !l.starts_with(';')).any(|l| l.contains("Indy")), "an Indy name is left in the Indigo2's answer set");
        }
        assert_eq!(include_bytes!("../../setup/cmdlines.txt"), include_bytes!("../../setup-indigo2/cmdlines.txt"));
        assert_eq!(include_bytes!("../../setup/inf/newptgl.inf"), include_bytes!("../../setup-indigo2/inf/newptgl.inf"));
        assert_eq!(include_bytes!("../../setup/installed.toml"), include_bytes!("../../setup-indigo2/installed.toml"));
    }

    fn words(b: &[u8]) -> std::vec::Vec<u32> {
        b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
    }

    /// Channel 0's node is the bytes the Indy's tree carried before channel 1 existed; channel 1's names its own windows and the
    /// INT3 source the HAL turns into an enabled vector.
    #[test]
    fn a_scsi_node_lists_its_chip_its_dma_registers_and_its_interrupt() {
        for (n, (chip, dma, bit, vector)) in [(0x1fbc_4000u32, 0x1fb9_0000u32, 1u32, 0x21u32), (0x1fbc_8000, 0x1fb9_2000, 2, 0x22)].into_iter().enumerate() {
            let mut b = [0u8; 96];
            let len = scsi_resources(&mut b, n);
            assert_eq!(len, 8 + 3 * 16 + 16 + 12);
            let w = words(&b[..len]);
            assert_eq!(w[..2], [0x0002_0001, 4]);
            assert_eq!(w[2..6], [3 | 1 << 8, chip, 0, 0x400]);
            assert_eq!(w[6..10], [3 | 1 << 8, dma, 0, 0x2000]);
            assert_eq!(w[10..14], [2 | 1 << 8, 0, bit, 0]);
            assert_eq!(w[14..], [5 | 1 << 8, 12, 0, 0, 0x0002_0001, 0, 20]);
            assert_eq!(crate::irq::get_vector(0, 0, bit), Some((vector, 3)), "channel {n}'s source is enabled");
        }
    }

    #[test]
    fn the_ports_are_the_iocs_scc_channels() {
        assert_eq!(SCC_PORTS[0], ioc2::ioc::SCC_B_CMD);
        assert_eq!(SCC_PORTS[1], ioc2::ioc::SCC_B_CMD + 8, "channel A is 8 bytes above B");
        assert_eq!(DEBUG_PORT, ioc2::ioc::SCC_B_CMD);
        assert_eq!(ioc2::ioc::SCC_B_DATA, SCC_PORTS[0] + 4);
    }

    #[test]
    fn a_serial_node_lists_its_port_and_the_shared_interrupt_and_no_baud_clock() {
        for (n, start) in SCC_PORTS.iter().enumerate() {
            let mut b = [0u8; 64];
            let len = serial_resources(&mut b, n);
            // version 1 revision 2 and two descriptors of 16 bytes: a device-specific one would be read as a BaudClock
            assert_eq!(len, 8 + 2 * 16);
            let w = words(&b[..len]);
            assert_eq!(w[..2], [0x0002_0001, 2]);
            assert_eq!(w[2..6], [1 | 1 << 8, *start, 0, 8], "Port, memory space, 8 bytes");
            assert_eq!(w[6..10], [2 | 1 << 8, 2, 5, 0], "Interrupt level 2 vector 5");
        }
    }

    /// The tree's vector reaches the serial source the INT3 code enables: mappable-0 bit 5.
    #[test]
    fn the_nodes_interrupt_is_the_enabled_serial_source() {
        assert_eq!(crate::irq::get_vector(0, SCC_INTERRUPT[0], SCC_INTERRUPT[1]), Some((0x35, 3)));
    }

    #[test]
    fn the_hal_reports_the_ranges_the_nodes_list() {
        let l = serial_report();
        assert_eq!(l[..5], [1, 0, 0, 0x0001_0001, 2]);
        for (i, start) in SCC_PORTS.iter().enumerate() {
            let mut b = [0u8; 64];
            let len = serial_resources(&mut b, i);
            let node = words(&b[..len]);
            assert_eq!(node[2..6], [l[5 + 4 * i], l[6 + 4 * i], l[7 + 4 * i], l[8 + 4 * i]], "channel {i}");
            assert_eq!(l[6 + 4 * i], *start);
        }
    }

    /// The debugger's port is the one the HAL itself writes to, so it is the first node's port.
    #[test]
    fn the_debugger_port_is_a_node_port_and_the_hal_sets_it_on_both_boards() {
        assert!(SCC_PORTS.contains(&DEBUG_PORT));
        let src = include_str!("exports.rs");
        assert!(src.contains("mut KdComPortInUse) = nodes::DEBUG_PORT"));
        assert!(src.contains("nodes::serial_report()"));
        // the Indigo2's tree lists the same SCC channels, and its console died when stock Serial probed them
        assert!(!src.contains("ph.board == Board::Indy") && !src.contains("st().board == Board::Indy"));
    }
}
