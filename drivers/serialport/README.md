# serialport

The NT serial port driver core behind [`ioc3ser.sys`](../ioc3ser) and [`ioc4ser.sys`](../ioc4ser): one polled 16550 as COM1, installed as `serial.sys`. It holds what does not depend on the chip: the device and symbolic link, the receive ring, reads under NT's timeouts, writes, the IOCTL set of `serial.sys` that Win32's `mode` and `copy` use, and the load-time loopback test. A [`Chip`](src/lib.rs) supplies its name, how it is found and mapped, and its register functions (the `ioc3::uart` and `ioc4::uart` modules, host-tested).

Design, behaviour and sources are as [`ioc3ser`](../ioc3ser/README.md) states them; the core was that driver's body, moved here unchanged apart from the chip calls. Nothing is built from this crate alone: each chip crate's `build.sh` links it into its `.sys`.

The receive ring has one producer, `drain`, which reads the UART and pushes under a spin lock: a reader thread takes it at DISPATCH_LEVEL, the timer DPC at DPC level. Host tests (`sh drivers/test.sh`, a mock 16550 with the DPC fired between the register reads and the push) cover that.
