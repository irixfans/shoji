//! envtest.exe, the Indy restart check's program: reads the boot variable `NTENVTEST` and sets it when absent, printing each step on its console.
//! A Win32 console program started from a Run value, so no native program stands in for a Microsoft file; the batch file appends the lines to a file on D:.
#![cfg_attr(not(test), no_std)]
// no_builtins keeps the compiler from turning the loops into strlen and memset calls: no C runtime is linked
#![no_builtins]

pub mod report;
#[cfg(not(test))]
mod nt;

#[cfg(test)]
mod tests;
