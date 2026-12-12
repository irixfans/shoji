//! Generates bindings for the NT 4.0 DDK subsets that are enabled as features.
//!
//! Input: `NT_DDK_FARM`, a directory of lower-case header trees made by
//! `farm.sh` from the DDK kit. Output: `$OUT_DIR/<subset>.rs`, and an import
//! definition file `<subset>.def` in `NT_DDK_DEF_DIR` (default `$OUT_DIR`) that
//! the image build feeds to LIB32 to make an import library. Nothing is written
//! into the source tree.
use std::{env, fs, path::PathBuf};

struct Subset {
    name: &'static str,
    /// Header, relative to this crate's `subsets/`.
    header: &'static str,
    /// Farm directories to search, in order.
    include: &'static [&'static str],
    /// Regexes of the items to generate (their dependencies come along).
    allow: &'static [&'static str],
    /// Image the functions are imported from, for the `.def` file.
    image: &'static str,
}

const SUBSETS: &[Subset] = &[
    Subset {
        name: "scsiport",
        header: "scsiport.h",
        include: &["inc", "storage", "crt"],
        allow: &[
            "ScsiPort.*", "SCSI_.*", "SRB_.*", "SP_.*", "SCSISTAT_.*", "SCSIOP_.*",
            "PORT_CONFIGURATION_INFORMATION", "ACCESS_RANGE", "HW_.*", "PHW_.*",
            "CDB", "INQUIRYDATA", "SENSE_DATA", "SCSI_REQUEST_BLOCK", "INTERFACE_TYPE",
            "BUS_DATA_TYPE", "DMA_.*", "SCSI_PHYSICAL_ADDRESS", "SCSI_NOTIFICATION_TYPE",
            "REQUEST_COMPLETE", "NEXT_.*", "RESET_.*", "SCSI_ADAPTER_.*", "SCSI_WMI.*",
        ],
        image: "scsiport.sys",
    },
    Subset {
        name: "ndis",
        header: "ndis.h",
        include: &["inc", "network", "crt"],
        allow: &[
            "Ndis.*", "NDIS_.*", "PNDIS_.*", "NDIS30_.*", "W_.*", "Eth.*", "OID_.*", "MDL",
            "PMDL", "CM_.*", "CmResourceType.*", "NdisMedium.*", "NdisHardware.*",
            "NdisInterface.*", "NdisInterrupt.*", "K_NDIS_.*", "MDL_.*", "ETH_.*",
        ],
        image: "ndis.sys",
    },
    Subset {
        name: "videoport",
        header: "videoport.h",
        include: &["inc", "video", "crt"],
        allow: &[
            "VideoPort.*", "VIDEO_.*", "PVIDEO_.*", "VP_.*", "PVP_STATUS", "STATUS_BLOCK",
            "PSTATUS_BLOCK", "MINIPORT_.*", "PMINIPORT_.*", "K_IOCTL_VIDEO_.*", "ERROR_.*",
            "NO_ERROR", "INTERFACE_TYPE", "PHYSICAL_ADDRESS", "VIDEO_DEVICE_DATA_TYPE",
        ],
        image: "videoprt.sys",
    },
    Subset {
        name: "kernel",
        header: "kernel.h",
        include: &["inc", "crt"],
        allow: &[
            "DbgPrint", "NTSTATUS", "STATUS_.*", "DRIVER_OBJECT", "DEVICE_OBJECT", "IRP",
            "UNICODE_STRING", "PHYSICAL_ADDRESS", "LARGE_INTEGER", "KeStallExecutionProcessor",
            "Ke(Query|Flush).*", "Rtl(Init|Write|Query|Zero|Move|Fill).*", "Io(Create|Delete|AllocateMdl|FreeMdl).*",
            "Mm(Get|Map|Unmap|AllocateContiguousMemory|FreeContiguousMemory|BuildMdlForNonPagedPool).*", "ExAllocatePool.*", "ExFreePool", "POOL_TYPE",
            "KeInitializeDpc", "KeInsertQueueDpc", "KeInitializeSpinLock", "KeInitializeTimerEx", "KeSetTimerEx",
            "KeCancelTimer", "KeAcquireSpinLock.*", "KeReleaseSpinLock.*", "KDPC", "KTIMER",
            "KSPIN_LOCK", "KIRQL", "TIMER_TYPE", "CM_.*", "CmResourceType.*",
            // File reads from \SystemRoot (microcode loaders); InitializeObjectAttributes is a
            // macro, so lib.rs has a function for it.
            "Zw(CreateFile|ReadFile|Close|QueryInformationFile)", "OBJECT_ATTRIBUTES",
            "IO_STATUS_BLOCK", "FILE_STANDARD_INFORMATION", "FILE_INFORMATION_CLASS",
            "OBJ_(INHERIT|PERMANENT|EXCLUSIVE|CASE_INSENSITIVE|OPENIF)",
            "FILE_(READ_DATA|READ_ATTRIBUTES|SHARE_READ|OPEN|NON_DIRECTORY_FILE|SYNCHRONOUS_IO_NONALERT|ATTRIBUTE_NORMAL)",
            "SYNCHRONIZE",
        ],
        image: "ntoskrnl.exe",
    },
    Subset {
        name: "hal",
        header: "hal.h",
        include: &["inc", "crt"],
        // The structures a HAL reads and fills, and the kernel functions the DDK declares that it
        // imports. The HAL's own exports (Hal*, Io*Adapter*) are defined by the HAL, not imported;
        // KeBugCheckEx is in hal-common.
        allow: &[
            "_?KPCR", "_?KPRCB", "_?MDL", "_?TIME_FIELDS", "_?LARGE_INTEGER", "_?LOADER_PARAMETER_BLOCK",
            "_?CONFIGURATION_COMPONENT_DATA", "_?CONFIGURATION_COMPONENT", "_?KINTERRUPT",
            "_?KTRAP_FRAME", "_?DRIVE_LAYOUT_INFORMATION", "_?DEVICE_DESCRIPTION", "_?INTERFACE_TYPE",
            "_?BUS_DATA_TYPE", "_?CM_RESOURCE_LIST", "_?PCI_COMMON_CONFIG", "_?HAL_DISPATCH",
            "KeRegisterBugCheckCallback", "MmMapIoSpace", "ExAllocatePool", "ExFreePool",
            "MmGetPhysicalAddress", "IoGetConfigurationInformation", "_?IO_CONFIGURATION_INFORMATION",
        ],
        image: "ntoskrnl.exe",
    },
    Subset {
        name: "winddi",
        header: "winddi.h",
        include: &["inc", "video", "crt"],
        allow: &[
            "Eng.*", "DRVENABLEDATA", "PDRVENABLEDATA", "DRVFN", "PDRVFN", "INDEX_Drv.*", "HOOK_.*", "SURFOBJ", "CLIPOBJ", "BRUSHOBJ", "XLATEOBJ",
            "FONTOBJ", "STROBJ", "PALOBJ", "PATHOBJ", "LINEATTRS", "XFORMOBJ", "GDIINFO", "DEVINFO", "DEVMODEW",
            "POINTL", "RECTL", "SIZEL", "BMF_.*", "PAL_.*", "GCAPS_.*", "TC_.*", "DT_.*", "DM_.*", "SO_.*",
            "CLIPOBJ_.*", "PALOBJ_.*", "SPS_.*", "VIDEO_.*", "PVIDEO_.*", "K_IOCTL_VIDEO_.*", "DHPDEV", "HDEV",
            "HSURF", "MIX", "ROP4", "FLONG", "PALETTEENTRY", "HT_.*", "GDI_DRIVER_VERSION", "DDI_DRIVER_VERSION",
            "PRIMARY_ORDER_.*", "OPENGL_.*", "DC_.*", "DDI_.*", "FL_.*", "PFN", "DS_.*", "RGNDATA", "DCR_.*",
            "TYPE_.*", "STYPE_.*", "WNDOBJ.*", "SS_.*", "FO_.*", "GLYPHPOS", "GLYPHDATA", "ERROR_.*", "NO_ERROR",
            "RGBQUAD", "BITMAPINFO.*", "XFORML", "FIX", "GDI.*", "PATHOBJ_.*", "RECTFX", "PRECTFX", "FLOAT.*", "STROBJ_.*",
        ],
        image: "win32k.sys",
    },
];

// rerun-if-changed is judged by mtime, which is no use in a cargo target shared by clones. Including the headers makes them
// inputs of this script's own compile, which cargo checks by content (tools/toolchain/shared-target.sh).
const TRACKED: &[&str] = &[
    include_str!("subsets/hal.h"),
    include_str!("subsets/kernel.h"),
    include_str!("subsets/ndis.h"),
    include_str!("subsets/scsiport.h"),
    include_str!("subsets/videoport.h"),
    include_str!("subsets/winddi.h"),
    include_str!("subsets/stubs/ddraw.h"),
];

fn main() {
    let _ = TRACKED;
    println!("cargo:rerun-if-env-changed=NT_DDK_FARM");
    println!("cargo:rerun-if-env-changed=NT_DDK_DEF_DIR");
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let def_dir = env::var("NT_DDK_DEF_DIR").map(PathBuf::from).unwrap_or_else(|_| out.clone());

    for s in SUBSETS {
        if env::var_os(format!("CARGO_FEATURE_{}", s.name.to_uppercase())).is_none() {
            continue;
        }
        let farm = PathBuf::from(env::var("NT_DDK_FARM").unwrap_or_else(|_| {
            panic!("feature `{}` needs NT_DDK_FARM: run nt/ddk/farm.sh on the DDK kit", s.name)
        }));
        let header = manifest.join("subsets").join(s.header);
        println!("cargo:rerun-if-changed={}", header.display());

        let mut b = bindgen::Builder::default()
            .header(header.to_str().unwrap())
            .formatter(bindgen::Formatter::Prettyplease)
            .use_core()
            .ctypes_prefix("crate::ctypes")
            .layout_tests(false)
            .wrap_unsafe_ops(false)
            .derive_default(true)
            .generate_comments(false)
            .default_enum_style(bindgen::EnumVariation::Consts)
            .clang_args([
                // Parse as MIPS o32 little-endian; the DDK's own switches follow.
                "-target", "mipsel-unknown-linux-gnu", "-mcpu=mips3", "-fms-extensions",
                "-fms-compatibility", "-fshort-wchar", "-Wno-everything", "-D_MIPS_=1",
                "-D_M_MRX000=4000", "-DWIN32", "-D_WIN32", "-D__unaligned=", "-DSTRICT",
                "-D_InterlockedIncrement=ddk_II", "-D_InterlockedDecrement=ddk_ID",
                "-D_InterlockedExchange=ddk_IX", "-D_InterlockedExchangeAdd=ddk_IXA",
                "-D_InterlockedCompareExchange=ddk_ICX",
            ]);
        for d in s.include {
            b = b.clang_arg(format!("-I{}", farm.join(d).display()));
        }
        // our own placeholders for headers the kits do not carry (DirectDraw)
        b = b.clang_arg(format!("-I{}", manifest.join("subsets/stubs").display()));
        for a in s.allow {
            b = b.allowlist_function(a).allowlist_type(a).allowlist_var(a);
        }
        let bindings = b.generate().unwrap_or_else(|_| panic!("bindgen failed for {}", s.name));
        let rs = out.join(format!("{}.rs", s.name));
        bindings.write_to_file(&rs).unwrap();
        let text = fs::read_to_string(&rs).unwrap();

        // The linker needs an import library for the functions. Take their
        // names from the generated extern block.
        let mut def = format!("NAME {}\nEXPORTS\n", s.image);
        let mut in_extern = false;
        let mut names: Vec<&str> = Vec::new();
        for l in text.lines() {
            if l.ends_with("extern \"C\" {") && !l.starts_with(' ') {
                in_extern = true;
            } else if l == "}" {
                in_extern = false;
            } else if in_extern {
                if let Some(n) = l.trim().strip_prefix("pub fn ").and_then(|l| l.split('(').next()) {
                    names.push(n);
                }
            }
        }
        names.sort();
        names.dedup();
        for n in names {
            def.push_str(n);
            def.push('\n');
        }
        fs::create_dir_all(&def_dir).unwrap();
        fs::write(def_dir.join(format!("{}.def", s.name)), def).unwrap();
    }
}
