//! SGI's IP27 CPU PROM rebuilt in Rust, a function at a time.
//!
//! Each rebuilt function carries the section `.text.fn_<offset>` (`.text.k1.fn_<offset>` when it
//! must be linked at the reset-vector alias) and the export name `fn_<offset>`; `build.rs` places the
//! section at SGI's address for that function, so every code pointer the PROM stores and every jump
//! into it still lands. Functions not yet rebuilt stay SGI's bytes in the user's image and are called
//! through the symbols `fn_<offset>` that `build.rs` defines.
#![no_std]
#![feature(asm_experimental_arch)]

pub mod hw;
// Subsystem modules (router so far) and, until each moves, one module per work package (see README.md).
pub mod pk_a;
pub mod pk_b;
pub mod pk_c;
pub mod pk_c2;
pub mod pk_d;
pub mod pk_e;
pub mod pk_f;
pub mod pk_g;
pub mod pk_h;
pub mod pk_i;
pub mod pk_j;
pub mod pk_k;
pub mod pk_o;
pub mod pk_p;
pub mod pk_q;
pub mod pk_r;
pub mod pk_s;
pub mod pk_t;
pub mod pk_u;
pub mod pk_v;
pub mod pk_w;
pub mod pk_x;
pub mod pk_y;
pub mod pk_z;
pub mod pk_aa;
pub mod pk_ab;
pub mod pk_ac;
pub mod pk_ad;
pub mod pk_ae;
pub mod pk_af;
pub mod pk_ag;
pub mod pk_ah;
pub mod router;
pub mod pk_aj;
pub mod pk_ak;
pub mod pk_al;
pub mod pk_am;
pub mod pk_an;
pub mod pk_ao;
pub mod pk_ap;
pub mod pk_aq;
pub mod pk_ar;
pub mod pk_as;
pub mod pk_at;
pub mod pk_au;
pub mod pk_av;
pub mod pk_aw;
pub mod pk_ax;
pub mod pk_ay;
pub mod pk_az;
pub mod pk_ba;
pub mod pk_bb;
pub mod pk_bc;
pub mod pk_bd;
pub mod pk_be;
pub mod pk_bf;
pub mod pk_bg;
pub mod pk_nw01;
pub mod pk_nw02;
pub mod pk_nw04;
pub mod pk_nw06;
pub mod pk_l;
pub mod pk_l2;
pub mod pk_m;
pub mod pk_n;
pub mod pk_nw05;
pub mod pk_main;
pub mod pk_nw03;
