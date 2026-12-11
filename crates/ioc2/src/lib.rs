//! The IOC2 (IOC specification) and, inside it on the Indy, the INT3 interrupt controller.
#![no_std]

pub mod beeper;
pub mod eisa;
pub mod int3;
pub mod ioc;

pub use ioc::{INT2, INT3, IOC};
