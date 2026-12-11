//! IOC and INT3 tests, over the Indy recorder, which enforces the byte-lane rules.

mod ioc {
    #[cfg(test)]
    mod tests {
        use ioc2::ioc::*;
        use crate::rec::{Op, Recorder};

        const SYSID_ADDR: u32 = 0x1fbd_9858;

        #[test]
        fn the_board_comes_from_bit_0_of_the_system_id() {
            assert_eq!(Board::from_sysid(0x20), Board::Indy);
            assert_eq!(Board::from_sysid(0x03), Board::Indigo2);
            assert_eq!(revisions(0x6a), (3, 5));
            assert_eq!(Board::Indy.int_base(), 0x1fbd_9880);
            let mut r = Recorder::new();
            r.set(8, SYSID_ADDR, 0x21);
            assert_eq!(sysid(&mut r), 0x21);
        }


        #[test]
        fn serial_output_waits_for_the_transmitter_and_writes_one_byte() {
            let mut r = Recorder::new();
            r.queue(8, SCC_B_CMD, 0);
            r.set(8, SCC_B_CMD, 4);
            scc_put(&mut r, b'x');
            assert_eq!(r.writes8(), [(SCC_B_DATA, b'x')]);
            assert_eq!(r.ops.iter().filter(|o| matches!(o, Op::Read8(..))).count(), 2);
        }

        #[test]
        fn power_off_clears_the_supply_bit_and_no_interrupt_bit() {
            let mut r = Recorder::new();
            power_off(&mut r);
            assert_eq!(r.writes8(), [(PANEL, 0)]);
        }
    }

}

mod beeper {
    use crate::rec::Recorder;
    use ioc2::beeper::*;

    #[test]
    fn the_divisor_is_the_timer_clock_over_the_pitch() {
        assert_eq!(divisor(1000), Some(1193));
        assert_eq!(divisor(440), Some(2711));
        assert_eq!(divisor(0), None);
        // IRIX caps the pitch at 12500 Hz
        assert_eq!(divisor(20_000), divisor(12_500));
        assert_eq!(divisor(37), Some(32243));
        // below 19 Hz the divisor leaves 16 bits
        assert_eq!(divisor(18), None);
        assert_eq!(divisor(19), Some(62789));
    }

    #[test]
    fn the_lane_flips_as_the_other_byte_devices_do() {
        assert_eq!(PROBE_ADDR, 0x8_0040);
        assert_eq!(port_addr(PORT_COUNTER2), 0x8_0041);
        assert_eq!(port_addr(PORT_SPEAKER), 0x8_0062);
    }

    #[test]
    fn init_selects_counter_2_and_opens_the_gate_keeping_the_other_bits() {
        let mut r = Recorder::new();
        r.set(8, port_addr(PORT_SPEAKER), 0x30);
        init(&mut r);
        assert_eq!(r.writes8(), [(port_addr(PORT_CONTROL), 0xb6), (port_addr(PORT_SPEAKER), 0x31)]);
    }

    #[test]
    fn a_tone_loads_the_divisor_low_then_high_and_turns_the_speaker_on() {
        let mut r = Recorder::new();
        r.set(8, port_addr(PORT_SPEAKER), SPEAKER_GATE as u32);
        assert!(tone(&mut r, 1000));
        assert_eq!(
            r.writes8(),
            [(port_addr(PORT_COUNTER2), 0xa9), (port_addr(PORT_COUNTER2), 0x04), (port_addr(PORT_SPEAKER), 0x03)]
        );
    }

    #[test]
    fn zero_silences_and_a_pitch_out_of_range_is_refused_untouched() {
        let mut r = Recorder::new();
        r.set(8, port_addr(PORT_SPEAKER), 0x03);
        assert!(tone(&mut r, 0));
        assert_eq!(r.writes8(), [(port_addr(PORT_SPEAKER), 0x01)]);
        let mut r = Recorder::new();
        assert!(!tone(&mut r, 5));
        assert!(r.writes8().is_empty());
    }
}

mod eisa {
    use crate::rec::Recorder;
    use ioc2::eisa::*;

    fn id_at(r: &mut Recorder, slot: u32, id: [u8; 4]) {
        for (i, b) in id.iter().enumerate() {
            r.set(8, port_addr(slot * 0x1000 + 0xc80 + i as u32), *b as u32);
        }
    }

    #[test]
    fn the_id_is_four_byte_reads_of_the_slots_own_ports_in_order() {
        let mut r = Recorder::new();
        id_at(&mut r, 2, [0x25, 0xa4, 0x01, 0x23]);
        assert_eq!(slot_id(&mut r, 2), Some(SlotId::Board([0x25, 0xa4, 0x01, 0x23])));
        let reads: std::vec::Vec<u32> = r.ops.iter().filter_map(|o| if let crate::rec::Op::Read8(a, _) = o { Some(*a) } else { None }).collect();
        assert_eq!(reads, (0..4).map(|i| port_addr(0x2c80 + i)).collect::<std::vec::Vec<_>>());
        assert_eq!(r.ops.len(), 4, "nothing but the four reads");
    }

    #[test]
    fn four_ff_bytes_are_an_empty_slot_and_one_other_byte_is_a_board() {
        let mut r = Recorder::new();
        id_at(&mut r, 1, [0xff; 4]);
        assert_eq!(slot_id(&mut r, 1), Some(SlotId::Empty));
        id_at(&mut r, 3, [0xff, 0xff, 0xff, 0xfe]);
        assert_eq!(slot_id(&mut r, 3), Some(SlotId::Board([0xff, 0xff, 0xff, 0xfe])));
    }

    #[test]
    fn a_first_byte_with_a_7_nibble_is_read_again_until_it_changes_or_the_bound() {
        let mut r = Recorder::new();
        id_at(&mut r, 4, [0x0e, 0x11, 0x22, 0x33]);
        r.queue(8, port_addr(0x4c80), 0x75);
        r.queue(8, port_addr(0x4c80), 0x7f);
        assert_eq!(slot_id(&mut r, 4), Some(SlotId::Board([0x0e, 0x11, 0x22, 0x33])));
        let mut r = Recorder::new();
        id_at(&mut r, 4, [0x75, 0, 0, 0]);
        assert_eq!(slot_id(&mut r, 4), Some(SlotId::NotReady));
    }

    #[test]
    fn slots_outside_1_to_4_are_not_read() {
        let mut r = Recorder::new();
        assert_eq!(slot_id(&mut r, 0), None);
        assert_eq!(slot_id(&mut r, 5), None);
        assert!(r.ops.is_empty());
    }

    #[test]
    fn ports_sit_in_the_io_window_on_the_byte_lane_mirror() {
        assert_eq!(port_addr(0x43), 0x0008_0040);
        assert_eq!(port_addr(0xffff), 0x0008_fffc);
        assert_eq!(EIU_PROBE, 0x0009_ffc0);
    }
}

mod int3 {
    #[cfg(test)]
    mod tests {
        use ioc2::int3::*;
        use ioc2::ioc::Board;
        use crate::map::INT3;
        use crate::rec::{Op, Recorder};

        const L0_STAT: u32 = INT3;
        const L0_MASK: u32 = INT3 + 4;
        const L1_STAT: u32 = INT3 + 8;
        const MAP_STAT: u32 = INT3 + 0x10;
        const MAP_MASK0: u32 = INT3 + 0x14;

        fn indy() -> Int3 {
            Int3::new(Board::Indy)
        }

        #[test]
        fn quiesce_masks_everything_by_byte_and_clears_both_timer_interrupts() {
            let mut r = Recorder::new();
            let e = indy().quiesce(&mut r);
            assert_eq!(e, Enables::default());
            let w = r.writes8();
            assert!(w.contains(&(L0_MASK, 0)) && w.contains(&(INT3 + 0x0c, 0)) && w.contains(&(MAP_MASK0, 0)));
            assert!(w.contains(&(INT3 + 0x20, 3)));
            // the last write is followed by a read of the same device
            assert!(matches!(r.ops.last(), Some(Op::Read8(a, _)) if *a == L0_MASK));
        }

        #[test]
        fn local0_serves_the_highest_enabled_bit_and_ignores_masked_ones() {
            let mut r = Recorder::new();
            let e = Enables { local0: 0b0000_0110, ..Default::default() };
            r.set(8, L0_STAT, 0b0001_1110);
            assert_eq!(indy().local0_vector(&mut r, &e), Some(0x22));
            // the status is read by byte: the word at that address is never touched
            assert!(r.ops.iter().all(|o| !matches!(o, Op::Read32(..))));
        }

        #[test]
        fn an_empty_local0_dispatch_counts_as_bit_0() {
            let mut r = Recorder::new();
            assert_eq!(indy().local0_vector(&mut r, &Enables::default()), Some(0x20));
        }

        #[test]
        fn local0_bit_7_leads_to_the_mappable_status() {
            let mut r = Recorder::new();
            let e = Enables { local0: 0x80, map0: 0x30, ..Default::default() };
            r.set(8, L0_STAT, 0x80);
            r.set(8, MAP_STAT, 0x10);
            assert_eq!(indy().local0_vector(&mut r, &e), Some(0x34));
            r.set(8, MAP_STAT, 0x30);
            assert_eq!(indy().local0_vector(&mut r, &e), Some(0x35));
            // a mappable summary with nothing enabled behind it serves nothing
            r.set(8, MAP_STAT, 0x40);
            assert_eq!(indy().local0_vector(&mut r, &e), None);
        }

        #[test]
        fn a_vector_is_enabled_only_in_its_own_group() {
            let e = Enables { local0: 0b10, local1: 0b0010_0000, map0: 0x10 };
            assert!([0x21, 0x2d, 0x34].iter().all(|&v| e.is_enabled(v)));
            assert!([0x20, 0x22, 0x29, 0x2c, 0x35, 0x31].iter().all(|&v| !e.is_enabled(v)));
        }

        #[test]
        fn timer_interrupts_are_read_and_cleared_by_byte() {
            let mut r = Recorder::new();
            r.set(8, MAP_STAT, 0b0011_0010);
            assert_eq!(indy().timers_pending(&mut r), 0b10);
            indy().clear_timers(&mut r, 0b10);
            assert!(r.writes8().contains(&(INT3 + 0x20, 0b10)));
            assert!(r.ops.iter().all(|o| !matches!(o, Op::Read32(..) | Op::Write32(..))));
        }

        #[test]
        fn local1_serves_panel_and_ac_fail_only_when_enabled() {
            let mut r = Recorder::new();
            r.set(8, L1_STAT, 0b0010_0010);
            let e = Enables { local1: 0b0000_0010, ..Default::default() };
            assert_eq!(indy().local1_vector(&mut r, &e), Some(0x29));
            let e = Enables { local1: 0b0010_0010, ..Default::default() };
            assert_eq!(indy().local1_vector(&mut r, &e), Some(0x2d));
            assert_eq!(indy().local1_vector(&mut r, &Enables::default()), None);
        }

        #[test]
        fn enabling_a_mappable_source_also_enables_the_local0_summary_until_the_last_is_gone() {
            let mut r = Recorder::new();
            let mut e = Enables::default();
            let i = indy();
            assert!(i.enable(&mut r, &mut e, 0x34));
            assert!(i.enable(&mut r, &mut e, 0x35));
            assert_eq!((e.map0, e.local0), (0x30, 0x80));
            i.disable(&mut r, &mut e, 0x34);
            assert_eq!((e.map0, e.local0), (0x20, 0x80));
            i.disable(&mut r, &mut e, 0x35);
            assert_eq!((e.map0, e.local0), (0, 0));
            assert_eq!(r.writes8().last(), Some(&(L0_MASK, 0)));
        }

        #[test]
        fn sources_the_hal_does_not_permit_stay_masked() {
            let mut r = Recorder::new();
            let mut e = Enables::default();
            for v in [0x20u8, 0x24, 0x27, 0x2c, 0x2f, 0x33, 0x36, 0x37, 0x40] {
                assert!(!indy().enable(&mut r, &mut e, v), "{v:#x}");
            }
            assert!(r.ops.is_empty());
        }

        #[test]
        fn arc_level_and_vector_select_the_hal_vector_and_irql() {
            assert_eq!(from_arc(0, 1), Some((0x21, 3)));
            assert_eq!(from_arc(0, 2), Some((0x22, 3)));
            assert_eq!(from_arc(1, 1), Some((0x29, 4)));
            assert_eq!(from_arc(2, 4), Some((0x34, 3)));
            assert_eq!(from_arc(2, 5), Some((0x35, 3)));
            assert_eq!(from_arc(3, 1), None);
            assert_eq!(from_arc(0, 6), None);
        }

        #[test]
        fn irqls_never_decrease_with_the_cpu_line() {
            // IP2 serves local 0 and the mappable group at 3; IP3 serves local 1 at 4
            for &(v, irql) in ENABLED.iter() {
                let line_irql = if (0x28..0x30).contains(&v) { 4 } else { 3 };
                assert_eq!(irql, line_irql, "{v:#x}");
            }
        }
    }

}
