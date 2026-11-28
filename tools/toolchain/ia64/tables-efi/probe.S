// The probe's privileged operations: writes to the region, key and control registers, purges and translation
// register inserts, and a spin with data translation on. Arguments arrive in r32 up; callers run at EFI time.
	.text
	.psr abi64
	.psr lsb
	.lsb


// set_rr(addr, value) and set_pkr(index, value)
	.global set_rr
	.proc set_rr
set_rr:
	mov rr[r32] = r33
	;;
	srlz.d
	;;
	br.ret.sptk.many b0
	.endp set_rr

	.global set_pkr
	.proc set_pkr
set_pkr:
	mov pkr[r32] = r33
	;;
	srlz.d
	;;
	br.ret.sptk.many b0
	.endp set_pkr

	.global set_dcr
	.proc set_dcr
set_dcr:
	mov cr.dcr = r32
	;;
	srlz.d
	;;
	br.ret.sptk.many b0
	.endp set_dcr

// ptr_d(addr, ps) and ptr_i(addr, ps): purge translation registers and caches over 2^ps bytes
	.global ptr_d
	.proc ptr_d
ptr_d:
	shl r2 = r33, 2
	;;
	ptr.d r32, r2
	;;
	srlz.d
	;;
	br.ret.sptk.many b0
	.endp ptr_d

	.global ptr_i
	.proc ptr_i
ptr_i:
	shl r2 = r33, 2
	;;
	ptr.i r32, r2
	;;
	srlz.i
	;;
	br.ret.sptk.many b0
	.endp ptr_i

// itr_d(slot, pte, ifa, itir) and itr_i(...): insert a translation register with interruption collection off
	.global itr_d
	.proc itr_d
itr_d:
	mov r2 = psr
	;;
	rsm 0x6000
	;;
	srlz.i
	;;
	mov cr.itir = r35
	mov cr.ifa = r34
	;;
	srlz.d
	;;
	itr.d dtr[r32] = r33
	;;
	srlz.d
	mov psr.l = r2
	;;
	srlz.i
	;;
	br.ret.sptk.many b0
	.endp itr_d

	.global itr_i
	.proc itr_i
itr_i:
	mov r2 = psr
	;;
	rsm 0x6000
	;;
	srlz.i
	;;
	mov cr.itir = r35
	mov cr.ifa = r34
	;;
	srlz.d
	;;
	itr.i itr[r32] = r33
	;;
	srlz.i
	mov psr.l = r2
	;;
	srlz.i
	;;
	br.ret.sptk.many b0
	.endp itr_i

	.global get_itc
	.proc get_itc
get_itc:
	mov r8 = ar.itc
	br.ret.sptk.many b0
	.endp get_itc

// spin_dt(ticks, addr, irq): with data translation on, loads from addr until ar.itc has advanced by ticks;
// interrupts stay on when irq is nonzero. Returns the number of loads.
	.global spin_dt
	.proc spin_dt
spin_dt:
	mov r2 = psr
	mov r14 = ar.itc
	movl r3 = 0x8020000
	cmp.ne p6, p7 = 0, r34
	mov r8 = 0
	;;
	rsm 0x4000
	;;
	srlz.d
	or r3 = r3, r2
	;;
(p7)	movl r9 = 0xffffffffffffbfff
	;;
(p7)	and r3 = r3, r9
(p6)	movl r9 = 0x4000
	;;
(p6)	or r3 = r3, r9
	;;
	mov psr.l = r3
	;;
	srlz.d
	;;
1:	ld8 r16 = [r33]
	adds r8 = 1, r8
	mov r15 = ar.itc
	;;
	sub r15 = r15, r14
	;;
	cmp.ltu p8, p0 = r15, r32
	;;
(p8)	br.cond.sptk.few 1b
	rsm 0x4000
	;;
	srlz.d
	mov psr.l = r2
	;;
	srlz.d
	;;
	br.ret.sptk.many b0
	.endp spin_dt

	.section .note.GNU-stack,"",%progbits
