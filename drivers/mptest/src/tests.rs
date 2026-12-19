use crate::perf::{record, Cpu};
use crate::report::{device, phase, reference, Report};
use crate::work::{device_ok, run, share_ok, MS};

#[test]
fn the_sum_after_three_blocks_is_the_chains_own() {
    // from x = 1: x' = x * 1664525 + 1013904223 (mod 2^32), summed, 100,000 steps a block; computed apart from this code in Python
    assert_eq!(run(0), 0);
    assert_eq!(run(1), 0xd47c_e5d0);
    assert_eq!(run(3), 0x6638_2570);
}

#[test]
fn a_longer_run_extends_the_shorter_one() {
    assert_ne!(run(2), run(3));
    assert_eq!(run(5), run(5));
}

#[test]
fn a_processor_that_charged_under_half_the_window_is_low() {
    assert!(share_ok(1500 * MS, 3000 * MS));
    assert!(share_ok(2900 * MS, 3000 * MS));
    assert!(!share_ok(1499 * MS, 3000 * MS));
    assert!(!share_ok(0, 3000 * MS), "no clock tick reached the processor");
    assert!(!share_ok(5, 0), "an empty window shows nothing");
}

#[test]
fn device_interrupts_count_on_processor_1_when_it_leads_by_half_the_reads() {
    // 400 reads on processor 1: its clock ticks (~30) are on both counts, the disk's 400 only on its own
    assert!(device_ok(400, 400, [31, 436]));
    assert!(device_ok(400, 400, [30, 230]), "exactly half the reads");
    assert!(!device_ok(400, 400, [30, 229]));
    assert!(!device_ok(400, 400, [436, 31]), "the disk interrupted processor 0");
    assert!(!device_ok(400, 400, [320, 330]), "clock ticks only");
    assert!(!device_ok(399, 400, [31, 436]), "a read failed");
    assert!(!device_ok(0, 0, [0, 0]));
}

fn record_bytes(user: i64, irq: u32, stride: usize) -> Vec<u8> {
    let mut b = vec![0u8; stride];
    b[16..24].copy_from_slice(&user.to_le_bytes());
    b[40..44].copy_from_slice(&irq.to_le_bytes());
    b
}

#[test]
fn each_processors_record_is_found_by_the_stride_the_call_returned() {
    for stride in [44, 48, 64] {
        let mut buf = record_bytes(100, 7, stride);
        buf.extend(record_bytes(200, 9, stride));
        buf.resize(256, 0);
        assert_eq!(record(&buf, 2 * stride, 2, 0), Some(Cpu { user: 100, interrupts: 7 }), "stride {stride}");
        assert_eq!(record(&buf, 2 * stride, 2, 1), Some(Cpu { user: 200, interrupts: 9 }), "stride {stride}");
    }
}

#[test]
fn a_length_that_does_not_divide_or_a_short_record_is_refused() {
    let buf = [0u8; 256];
    assert_eq!(record(&buf, 97, 2, 0), None);
    assert_eq!(record(&buf, 80, 2, 0), None, "40 bytes cannot hold the count");
    assert_eq!(record(&buf, 96, 2, 2), None);
    assert_eq!(record(&buf, 96, 0, 0), None);
    assert_eq!(record(&buf[..50], 96, 2, 0), None, "the buffer is shorter than the length claimed");
}

#[test]
fn the_phase_and_reference_lines_carry_what_the_check_reads() {
    let mut r = Report::new();
    phase(&mut r, 1, true, 42, 0xdead_beef, 2950, 3010, true, [5, 301]);
    reference(&mut r, 1, 7, 7);
    reference(&mut r, 0, 7, 8);
    assert_eq!(
        core::str::from_utf8(r.bytes()).unwrap(),
        "MPTEST: cpu 1 affinity ok blocks 42 sum deadbeef user_ms 2950 span_ms 3010 share ok irq 5 301\r\n\
         MPTEST: cpu 1 reference sum 00000007 same\r\n\
         MPTEST: cpu 0 reference sum 00000007 differs\r\n"
    );
}

#[test]
fn the_disk_line_carries_what_the_check_reads() {
    let mut r = Report::new();
    device(&mut r, 400, true, [31, 436]);
    device(&mut r, 12, false, [31, 40]);
    assert_eq!(
        core::str::from_utf8(r.bytes()).unwrap(),
        "MPTEST: disk reads 400 device ok irq 31 436\r\nMPTEST: disk reads 12 device low irq 31 40\r\n"
    );
}

#[test]
fn a_report_that_outgrows_its_buffer_is_cut_not_overrun() {
    let mut r = Report::new();
    for _ in 0..200 {
        r.text(b"0123456789");
    }
    assert_eq!(r.bytes().len(), 1024);
}
