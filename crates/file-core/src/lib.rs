//! Data files the graphics heads read: the SDB video-format container, a SHA-256, and the
//! firmware blob list with its hash check. No board knowledge and no SGI file lives here.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod blob;
pub mod sdb;
pub mod sha256;

#[cfg(test)]
mod tests;
