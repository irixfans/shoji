#[cfg(test)]
mod tests {
    use ds1386::*;
    use crate::rec::Recorder;

    fn rtc_reg(n: u32) -> u32 {
        RTC + 4 * n
    }

    #[test]
    fn the_seconds_register_reads_alone_as_bcd() {
        let mut r = Recorder::new();
        r.set(32, rtc_reg(1), 0x59);
        assert_eq!(seconds(&mut r), Some(59));
        r.set(32, rtc_reg(1), 0x5a);
        assert_eq!(seconds(&mut r), None);
        assert_eq!(r.ops.len(), 2, "no freeze: one read each");
    }

    #[test]
    fn registers_are_32_bit_words_with_the_byte_in_the_low_lane() {
        let mut r = Recorder::new();
        // the bus may leave junk above bit 7 of a word read
        r.set(32, rtc_reg(1), 0xdead_be59);
        assert_eq!(seconds(&mut r), Some(59));
        assert!(write_time(&mut r, &Time { year: 2024, month: 2, day: 29, hour: 7, minute: 5, second: 9 }));
        assert!(r.writes32().iter().all(|&(a, v)| a >= RTC && v <= 0xff));
        assert!(r.writes8().is_empty());
    }

    #[test]
    fn the_year_is_written_from_1940_and_only_where_it_reads_back() {
        assert_eq!(encode_year(1985), Some(0x45));
        assert_eq!(encode_year(1999), Some(0x59));
        assert_eq!(encode_year(2024), Some(0x84));
        assert_eq!(encode_year(2039), Some(0x99));
        assert_eq!(encode_year(2040), None);
        // 1984 would write 44 and read back as 2014
        assert_eq!(encode_year(1984), None);
        assert_eq!(encode_year(1939), None);
        assert_eq!(decode_year(0x9a), None);
    }

    #[test]
    fn a_year_byte_below_45_counts_from_1970_as_irix_reads_it() {
        assert_eq!(decode_year(0x84), Some(2024));
        assert_eq!(decode_year(0x45), Some(1985));
        assert_eq!(decode_year(0x44), Some(2014));
        assert_eq!(decode_year(0x00), Some(1970));
        for y in 1985..2040 {
            assert_eq!(decode_year(encode_year(y).unwrap()), Some(y));
        }
    }

    fn set_clock(r: &mut Recorder, regs: [(u32, u8); 6]) {
        for (n, v) in regs {
            r.set(32, rtc_reg(n), v as u32);
        }
    }

    #[test]
    fn the_clock_is_read_by_word_with_the_user_copies_frozen() {
        let mut r = Recorder::new();
        set_clock(&mut r, [(1, 0x59), (2, 0x30), (4, 0x23), (8, 0x31), (9, 0x12), (10, 0x84)]);
        r.set(32, rtc_reg(11), 0x01);
        let t = read_time(&mut r).unwrap();
        assert_eq!(t, Time { year: 2024, month: 12, day: 31, hour: 23, minute: 30, second: 59 });
        assert_eq!(r.writes32(), [(rtc_reg(11), 0x81), (rtc_reg(11), 0x01)]);
    }

    #[test]
    fn twelve_hour_mode_and_garbage_are_handled() {
        let mut r = Recorder::new();
        set_clock(&mut r, [(1, 0), (2, 0), (4, 0x40 | 0x20 | 0x12), (8, 1), (9, 1), (10, 0x00)]);
        assert_eq!(read_time(&mut r).unwrap().hour, 12);
        r.set(32, rtc_reg(4), 0x40 | 0x12);
        assert_eq!(read_time(&mut r).unwrap().hour, 0);
        r.set(32, rtc_reg(2), 0xff);
        assert!(read_time(&mut r).is_none());
    }

    #[test]
    fn setting_the_clock_writes_24_hour_bcd_and_refuses_an_unrepresentable_year() {
        let mut r = Recorder::new();
        let t = Time { year: 2024, month: 2, day: 29, hour: 7, minute: 5, second: 9 };
        assert!(write_time(&mut r, &t));
        let w = r.writes32();
        assert!(w.contains(&(rtc_reg(1), 0x09)) && w.contains(&(rtc_reg(4), 0x07)) && w.contains(&(rtc_reg(10), 0x84)));
        // 29 Feb 2024 was a Thursday: day register 5 with Sunday as 1
        assert!(w.contains(&(rtc_reg(6), 5)));
        let mut r = Recorder::new();
        assert!(!write_time(&mut r, &Time { year: 2040, ..t }));
        assert!(r.ops.is_empty());
    }
}
