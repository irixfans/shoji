//! Debug trace: one line on UART 1 per traced HAL call (feature `trace`).
use crate::kd;
use core::fmt::Write;
use o2hw::mmio::Mmio;

struct Uart;

impl Write for Uart {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let mut b = Mmio;
        for &c in s.as_bytes() {
            kd::put_byte(&mut b, c);
        }
        Ok(())
    }
}

pub fn line(args: core::fmt::Arguments) {
    let _ = Uart.write_fmt(args);
    let _ = Uart.write_str("\r\n");
}

#[macro_export]
macro_rules! trace {
    ($($t:tt)*) => {
        #[cfg(feature = "trace")]
        $crate::trace::line(format_args!($($t)*));
    };
}
