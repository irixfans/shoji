use super::*;
use odsy::timing::Modes;

fn w(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_be_bytes());
}

fn xstr(v: &mut Vec<u8>, s: &str) {
    w(v, s.len() as u32);
    v.extend_from_slice(s.as_bytes());
    v.resize(v.len().div_ceil(4) * 4, 0);
}

#[derive(Clone)]
enum V {
    Int(i32),
    Bool(bool),
    Double(f64),
    Str(&'static str),
    UShorts(Vec<u16>),
}

type Syms = Vec<(&'static str, V)>;

/// A container laid out as the kudzu format page has it (the same shape `file-core`'s own tests build).
fn build(syms: &Syms) -> Vec<u8> {
    let mut f = Vec::new();
    w(&mut f, 4);
    f.extend_from_slice(b"sdb ");
    for x in [0, 1, 1, 1] {
        w(&mut f, x);
    }
    xstr(&mut f, "test producer");
    f.resize(24 + 4 + 100, 0);
    for x in [syms.len() as u32, 0, 0, 0] {
        w(&mut f, x);
    }
    let mut entries = Vec::new();
    for (name, v) in syms {
        let at = f.len() as u32;
        let (ty, count) = match v {
            V::Int(x) => (2, { w(&mut f, *x as u32); 0 }),
            V::Bool(x) => (10, { w(&mut f, *x as u32); 0 }),
            V::Double(x) => (17, { f.extend_from_slice(&x.to_be_bytes()); 0 }),
            V::Str(s) => (15, { xstr(&mut f, s); 0 }),
            V::UShorts(xs) => (7, {
                w(&mut f, xs.len() as u32);
                xs.iter().for_each(|x| w(&mut f, *x as u32));
                xs.len() as u32
            }),
        };
        entries.push((*name, ty, count, at));
    }
    let dir = f.len() as u32;
    f[136..140].copy_from_slice(&dir.to_be_bytes());
    w(&mut f, entries.len() as u32);
    for (name, ty, count, at) in entries {
        xstr(&mut f, name);
        for x in [ty, count, at] {
            w(&mut f, x);
        }
    }
    f
}

/// Every symbol the conversion reads, each with a value of its own so a word that lands in the wrong place shows.
fn base() -> Syms {
    let mut s: Syms = vec![
        ("ODY_VTG_Control", V::Int(0x1f0)),
        ("ODY_VTG_InitState", V::Int(0x11)),
        ("ODY_VTG_ChanEn", V::Int(0x3f_ffff)),
        ("ODY_GEN_lPFD", V::Int(0xf000_0001u32 as i32)),
        ("ODY_GEN_hPFD", V::Int(0x102)),
        ("ODY_GEN_lPFD_HI", V::Int(0x103)),
        ("ODY_GEN_hPFD_HI", V::Int(0x104)),
        ("ODY_GEN_lPFD_LO", V::Int(0x105)),
        ("ODY_GEN_hPFD_LO", V::Int(0x106)),
        ("ODY_GEN_lPSD", V::Int(0x107)),
        ("ODY_GEN_hPSD", V::Int(0x108)),
        ("ODY_GEN_lHMASK", V::Int(0x109)),
        ("ODY_GEN_hHMASK", V::Int(0x10a)),
        ("ODY_GEN_BP_CLAMP", V::Int(0x10b)),
        ("ODY_GENLOCK", V::Int(0x10c)),
        ("ODY_GEN_CONTROL", V::Int(0x300)),
        ("GEN_Control_mask", V::Int(0x40)),
        ("ODY_DAC_Cntrl", V::Int(0x201)),
        ("ODY_DP_Cntrl", V::Int(0x202)),
        ("ODY_SM_Cntrl", V::Int(0x203)),
        ("ActivePixelsPerLine", V::Int(1024)),
        ("FrameBufferHeight", V::Int(768)),
        ("AchievedFrequency", V::Double(64.956)),
        ("FramesPerSecond", V::Double(59.963)),
        ("FormatInfo_Interlaced", V::Bool(false)),
        ("FormatInfo_Stereo", V::Bool(false)),
        ("FormatInfo_FullScreenStereo", V::Bool(false)),
        ("FormatInfo_DualHead", V::Int(0)),
        ("FormatInfo_FieldSequential", V::Bool(false)),
        ("ODY_DCBClockSpeed", V::Int(2)),
        ("ODY_DDCClockSpeed", V::Int(5)),
        ("ODY_I2CClockSpeed", V::Int(3)),
        ("GEN_AMI_REG1", V::Int(0x301)),
        ("GEN_AMI_REG2", V::Int(0x302)),
        ("GEN_AMI_REG5", V::Int(0x305)),
        ("GEN_AMI_REG6", V::Int(0x306)),
        ("TTL_Sync", V::Int(1)),
        ("DCDHorizontalFrontPorch", V::Int(24)),
        ("DCDHorizontalSync", V::Int(136)),
        ("DCDHorizontalBackPorch", V::Int(160)),
        ("DCDTotalPixelsPerLine", V::Int(0x0541)),
        ("FormatName", V::Str("1024 x 768 test")),
        ("FrameTab", V::UShorts(vec![0, 1, 9, 5, 0, 0])),
        ("LineSeqTab", V::UShorts(vec![0x8001, 0x40f0, 3])),
    ];
    for (i, n) in ["ODY_PLL_DPAControl", "ODY_PLL_DPAOffset", "ODY_PLL_FdBkDiv0", "ODY_PLL_FdBkDiv1", "ODY_PLL_InputControl", "ODY_PLL_LoopControl", "ODY_PLL_Osc_Div", "ODY_PLL_OutputEnables"].into_iter().enumerate() {
        s.push((n, V::Int(0x400 + i as i32)));
    }
    for (i, n) in ["ODY_AMI_PLL_0x0", "ODY_AMI_PLL_0x1", "ODY_AMI_PLL_0x2", "ODY_AMI_PLL_0x3", "ODY_AMI_PLL_0x4", "ODY_AMI_PLL_0x5", "ODY_AMI_PLL_0x6", "ODY_AMI_PLL_0x7"].into_iter().enumerate() {
        s.push((n, V::Int(0x500 + i as i32)));
    }
    s
}

fn with(name: &'static str, v: V) -> Syms {
    let mut s = base();
    s.iter_mut().find(|e| e.0 == name).unwrap().1 = v;
    s
}

fn convert_syms(s: &Syms) -> Result<Mode, Error> {
    convert(&build(s))
}

fn words(m: &Mode) -> Vec<(usize, u32)> {
    (0..RECORD_LEN / 4).map(|i| (4 * i, word(&m.record, 4 * i))).filter(|w| w.1 != 0).collect()
}

#[test]
fn every_symbol_lands_in_the_word_the_builder_table_names() {
    let m = convert_syms(&base()).unwrap();
    let mut want: Vec<(usize, u32)> = vec![(8, 6), (24, 3), (28, 0x1f0), (32, 0x11), (36, 0x3f_ffff), (40, 0xf000_0001)];
    want.extend((1..12).map(|i| (40 + 4 * i, 0x101 + i as u32)));
    // 80 and 84 are the clamp and the lock word, 88 the control with the mask ORed in
    want.extend([(88, 0x340)]);
    want.extend((0..8).map(|i| (96 + 4 * i, 0x400 + i as u32)));
    want.extend((0..8).map(|i| (128 + 4 * i, 0x500 + i as u32)));
    want.extend([(160, 0x201), (164, 0x202), (168, 0x203), (176, 1024), (180, 768), (208, 2), (212, 5), (216, 3)]);
    want.extend([(236, 0x301), (240, 0x302), (244, 0x305), (248, 0x306)]);
    // digital output: no TTL sync 3, so 264 is 0; the porches and width halved; total in two fields; the two constants
    want.extend([(268, 12), (272, 68), (276, 80), (280, 512), (288, 64), (296, 0x41), (300, 5), (308, 142)]);
    // 64.956 MHz: no divider at 1 fits, the second (x2 = 129.9) does; the product is in 80 to 140
    want.extend([(260, 255), (292, 1), (304, 19)]);
    want.extend([(192, 64.956f64.to_bits().to_be_bytes()[..4].iter().fold(0u32, |a, b| a << 8 | *b as u32)), (196, 64.956f64.to_bits() as u32)]);
    want.sort();
    // the achieved clock's high word has the exponent; compare the sorted lists
    assert_eq!(words(&m), want);
    assert_eq!((m.width(), m.height(), m.hz, m.name.as_str()), (1024, 768, 60, "1024 x 768 test"));
    assert_eq!((m.frame, m.line), (vec![0, 1, 9, 5, 0, 0], vec![0x8001, 0x40f0, 3]));
}

#[test]
fn the_words_the_builder_never_stores_stay_zero() {
    let m = convert_syms(&base()).unwrap();
    for off in [172, 184, 252, 220, 224, 92, 188, 204, 228, 232, 256, 284, 312, 316] {
        assert_eq!(word(&m.record, off), 0, "word at {off}");
    }
}

#[test]
fn the_clock_words_follow_the_achieved_frequency() {
    let m = convert_syms(&with("AchievedFrequency", V::Double(180.0))).unwrap();
    assert_eq!((word(&m.record, 260), word(&m.record, 292), word(&m.record, 304)), (187, 0, 3));
    let m = convert_syms(&with("AchievedFrequency", V::Double(25.175))).unwrap();
    assert_eq!((word(&m.record, 260), word(&m.record, 292), word(&m.record, 304)), (255, 2, 19));
}

#[test]
fn ttl_sync_3_sets_word_264() {
    let m = convert_syms(&with("TTL_Sync", V::Int(3))).unwrap();
    assert_eq!(word(&m.record, 264), 240);
}

#[test]
fn the_format_flags_pick_their_bits_and_the_unsupported_ones_are_refused() {
    let m = convert_syms(&with("FormatInfo_Interlaced", V::Bool(true))).unwrap();
    assert_eq!(word(&m.record, 200), 1);
    let m = convert_syms(&with("FormatInfo_FieldSequential", V::Int(1))).unwrap();
    assert_eq!(word(&m.record, 200), 0x20);
    let m = convert_syms(&with("FormatInfo_Stereo", V::Bool(true))).unwrap();
    assert_eq!(word(&m.record, 200), 4);
    assert_eq!(convert_syms(&with("FormatInfo_FullScreenStereo", V::Bool(true))), Err(Error::Refused(Refusal::FullScreenStereo)));
    assert_eq!(convert_syms(&with("FormatInfo_DualHead", V::Int(1))), Err(Error::Refused(Refusal::Flags(16))));
}

#[test]
fn a_missing_symbol_and_a_wrong_type_name_the_symbol() {
    for name in ["ODY_PLL_Osc_Div", "FrameTab", "DCDTotalPixelsPerLine", "AchievedFrequency"] {
        let mut s = base();
        s.retain(|e| e.0 != name);
        let want: &'static str = base().iter().find(|e| e.0 == name).unwrap().0;
        assert_eq!(convert_syms(&s), Err(Error::Missing(want)));
    }
    assert_eq!(convert_syms(&with("ODY_VTG_Control", V::Double(1.0))), Err(Error::Type("ODY_VTG_Control")));
    assert_eq!(convert_syms(&with("FrameTab", V::Int(3))), Err(Error::Type("FrameTab")));
    assert!(matches!(convert(b"not a container at all, but long enough to pass the length check.........................................................................................."), Err(Error::Sdb(_))));
}

#[test]
fn modes_the_miniport_refuses_are_refused_here() {
    let big = with("ActivePixelsPerLine", V::Int(1920));
    assert_eq!(convert_syms(&big), Err(Error::Refused(Refusal::Size)));
    // a frame table that does not end in (0, 0)
    assert_eq!(convert_syms(&with("FrameTab", V::UShorts(vec![0, 1, 0, 1]))), Err(Error::Refused(Refusal::Table)));
    assert_eq!(convert_syms(&with("LineSeqTab", V::UShorts(vec![0; 2049]))), Err(Error::Refused(Refusal::Table)));
}

#[test]
fn the_value_round_trips_through_the_miniports_reader() {
    let a = convert_syms(&base()).unwrap();
    let mut s = base();
    s.iter_mut().find(|e| e.0 == "FramesPerSecond").unwrap().1 = V::Double(72.2);
    s.iter_mut().find(|e| e.0 == "LineSeqTab").unwrap().1 = V::UShorts(vec![0x8001, 2, 3, 4]);
    let b = convert_syms(&s).unwrap();
    let v = blob(&[a.clone(), b.clone()]).unwrap();
    let modes = Modes::parse(&v).unwrap();
    assert_eq!(modes.len(), 2);
    for (i, m) in [a, b].iter().enumerate() {
        let e = modes.get(i).unwrap();
        assert_eq!((e.hz, e.width(), e.height()), (m.hz, m.width(), m.height()));
        assert_eq!(e.check(), Ok(()));
        assert!((0..RECORD_LEN / 4).all(|k| e.word(4 * k) == word(&m.record, 4 * k)));
        assert_eq!((0..e.frame_entries()).map(|k| e.frame_entry(k)).collect::<Vec<_>>(), m.frame);
        assert_eq!((0..e.line_entries()).map(|k| e.line_entry(k)).collect::<Vec<_>>(), m.line);
    }
    assert_eq!(modes.get(1).unwrap().hz, 72);
}

#[test]
fn more_than_the_cap_is_an_error_and_a_run_reports_each_file() {
    let m = convert_syms(&base()).unwrap();
    assert_eq!(blob(&vec![m; MAX_MODES + 1]), Err(Error::TooMany));

    let good = build(&base());
    let bad = build(&with("FormatInfo_DualHead", V::Int(1)));
    let o = run(&[("a.vfo".into(), good.clone()), ("b.vfo".into(), bad), ("c.vfo".into(), good)]);
    assert!(!o.all_ok);
    assert_eq!(Modes::parse(&o.value.unwrap()).unwrap().len(), 2);
    assert_eq!(o.report.len(), 3);
    assert!(o.report[0].starts_with("ok      a.vfo: 1024 x 768 at 60 Hz"));
    assert!(o.report[1].starts_with("refused b.vfo: format flags 0x10"), "{}", o.report[1]);

    let o = run(&[("b.vfo".into(), build(&with("FormatInfo_DualHead", V::Int(1))))]);
    assert!(o.value.is_none() && !o.all_ok);
}

#[test]
fn the_inf_sets_the_modes_value_as_binary_under_the_miniports_key_in_short_lines() {
    let value: Vec<u8> = (0..70u8).collect();
    let t = inf(&value);
    assert!(t.contains("HKLM,\"SYSTEM\\CurrentControlSet\\Services\\odsy\\Device0\",OdsyModes,0x00000001,\\\n"), "{t}");
    assert!(t.contains("[DefaultInstall]\nAddReg = OdsyModes.AddReg"));
    // every byte appears once, in order, 32 to a line
    let hex: Vec<&str> = t.lines().filter(|l| l.starts_with("  ")).collect();
    assert_eq!(hex.len(), 3);
    let flat: Vec<u8> = hex.iter().flat_map(|l| l.trim().trim_end_matches(',').trim_end_matches('\\').trim_end_matches(',').split(',').map(|b| u8::from_str_radix(b, 16).unwrap())).collect();
    assert_eq!(flat, value);
    assert!(hex.iter().all(|l| l.len() < 120));
}
