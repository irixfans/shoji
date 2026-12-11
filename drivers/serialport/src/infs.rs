//! The install files of the drivers built on this core: each makes a system-start service in group Base for its own
//! file, and leaves stock Serial alone unless the optional section is run.
extern crate std;

const INFS: [(&str, &str); 4] = [
    ("ioc3ser", include_str!("../../ioc3ser/oemsetup.inf")),
    ("ioc4ser", include_str!("../../ioc4ser/oemsetup.inf")),
    ("maceser", include_str!("../../maceser/oemsetup.inf")),
    ("sccser", include_str!("../../sccser/oemsetup.inf")),
];

fn has(inf: &str, line: &str) -> bool {
    inf.lines().any(|l| l.trim() == line)
}

#[test]
fn each_install_file_makes_a_system_start_service_in_group_base_for_its_own_file() {
    for (n, inf) in INFS {
        for line in [
            "Signature = \"$Windows NT$\"".into(),
            std::format!("{n}.sys = 1"),
            std::format!("ServiceBinary  = %12%\\{n}.sys"),
            "ServiceType    = 1".into(),
            "StartType      = 1".into(),
            "ErrorControl   = 1".into(),
            "LoadOrderGroup = Base".into(),
        ] {
            assert!(has(inf, &line), "{n}: missing {line:?}");
        }
        let add = inf.lines().find(|l| l.trim_start().starts_with("AddService")).unwrap();
        assert!(add.starts_with(&std::format!("AddService = {n},")), "{n}: {add}");
        assert!(has(inf, "[DefaultInstall]") && inf.lines().any(|l| l.trim().ends_with(".Files = 12")), "{n}: no copy to the drivers directory");
    }
}

#[test]
fn each_install_file_names_the_one_driver_disk_of_the_family() {
    for (n, inf) in INFS {
        assert!(has(inf, "1 = \"SGI Windows NT Drivers\",,0"), "{n}: the OEM disk label");
    }
}

#[test]
fn no_install_file_names_another_drivers_file_or_service() {
    for (n, inf) in INFS {
        for (other, _) in INFS.iter().filter(|(o, _)| *o != n) {
            assert!(!inf.contains(other), "{n} names {other}");
        }
        assert!(!inf.contains("serial.sys") && (n == "sccser" || !inf.contains("sccser")), "{n} names a stock or other file");
    }
}

#[test]
fn stock_serial_is_left_alone_unless_the_named_section_is_run() {
    for (n, inf) in INFS {
        let (default, optional) = inf.split_once("[DisableStockSerial]").expect(n);
        assert!(!default.contains("Services\\Serial"), "{n}: the default install touches Serial");
        assert!(optional.contains("Services\\Serial\",Start,0x00010001,4"), "{n}: the optional section does not disable Serial");
    }
}
