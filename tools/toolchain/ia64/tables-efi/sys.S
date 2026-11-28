// rustc has no IA-64 inline assembly, so each privileged register access and PAL call is a leaf routine here.
// Arguments arrive in r32 up; results leave in r8. Callers run at EFI time: physical mode, privilege level 0.
	.text
	.psr abi64
	.psr lsb
	.lsb

	.global get_psr
	.proc get_psr
get_psr:
	mov r8 = psr
	br.ret.sptk.many b0
	.endp get_psr

	.global get_rr
	.proc get_rr
get_rr:
	mov r8 = rr[r32]
	br.ret.sptk.many b0
	.endp get_rr

	.global get_pkr
	.proc get_pkr
get_pkr:
	mov r8 = pkr[r32]
	br.ret.sptk.many b0
	.endp get_pkr

// get_cr(n): the control register number (0 dcr, 1 itm, 8 pta, 25 iva, 72 itv)
	.global get_cr
	.proc get_cr
get_cr:
	cmp.eq p6, p0 = 0, r32
	cmp.eq p7, p0 = 8, r32
	cmp.eq p8, p0 = 25, r32
	cmp.eq p9, p10 = 1, r32
	cmp.eq p11, p0 = 72, r32
	;;
(p6)	mov r8 = cr.dcr
	;;
(p7)	mov r8 = cr.pta
	;;
(p8)	mov r8 = cr.iva
	;;
(p9)	mov r8 = cr.itm
	;;
(p11)	mov r8 = cr.itv
	;;
	br.ret.sptk.many b0
	.endp get_cr

// pal_static(entry, index, a1, a2, a3, out): the static-register convention; out[0..4] = r8..r11
	.global pal_static
	.proc pal_static
pal_static:
	alloc r38 = ar.pfs, 6, 8, 0, 0
	mov r39 = b0
	mov r40 = psr
	mov r41 = gp
	mov r42 = sp
	mov r43 = r13
	mov r28 = r33
	mov r29 = r34
	;;
	mov r30 = r35
	mov r31 = r36
	mov b6 = r32
	rsm 0x4000
	;;
	srlz.d
1:	mov r44 = ip
	;;
	adds r44 = 2f - 1b, r44
	;;
	mov b0 = r44
	br.cond.sptk.many b6
	.align 16
2:	mov gp = r41
	mov sp = r42
	mov r13 = r43
	st8 [r37] = r8, 8
	;;
	st8 [r37] = r9, 8
	;;
	st8 [r37] = r10, 8
	;;
	st8 [r37] = r11
	mov psr.l = r40
	;;
	srlz.i
	;;
	mov b0 = r39
	mov ar.pfs = r38
	br.ret.sptk.many b0
	.endp pal_static

// pal_stacked(entry, index, a1, a2, a3, out): the stacked convention, called with interruption collection off
	.global pal_stacked
	.proc pal_stacked
pal_stacked:
	alloc r38 = ar.pfs, 6, 7, 4, 0
	mov r39 = b0
	mov r40 = psr
	mov r41 = gp
	mov r42 = sp
	mov r43 = r13
	mov r28 = r33
	mov r45 = r33
	;;
	mov r46 = r34
	mov r47 = r35
	mov r48 = r36
	mov b6 = r32
	rsm 0x6000
	;;
	srlz.i
	;;
	br.call.sptk.many b0 = b6
	;;
	mov gp = r41
	mov sp = r42
	mov r13 = r43
	st8 [r37] = r8, 8
	;;
	st8 [r37] = r9, 8
	;;
	st8 [r37] = r10, 8
	;;
	st8 [r37] = r11
	mov psr.l = r40
	;;
	srlz.i
	;;
	mov b0 = r39
	mov ar.pfs = r38
	br.ret.sptk.many b0
	.endp pal_stacked



// sal_call(entry, gp, index, a1, a2, a3, out): a SAL procedure, called in physical mode with interrupts off;
// out[0..4] = r8..r11
	.global sal_call
	.proc sal_call
sal_call:
	alloc r39 = ar.pfs, 7, 7, 8, 0
	mov r40 = b0
	mov r41 = psr
	mov r42 = gp
	mov r43 = sp
	mov r44 = r13
	mov r46 = r34
	mov r47 = r35
	;;
	mov r48 = r36
	mov r49 = r37
	mov r50 = r0
	mov r51 = r0
	mov r52 = r0
	mov r53 = r0
	mov b6 = r32
	rsm 0x4000
	;;
	srlz.d
	mov gp = r33
	;;
	br.call.sptk.many b0 = b6
	;;
	mov gp = r42
	mov sp = r43
	mov r13 = r44
	st8 [r38] = r8, 8
	;;
	st8 [r38] = r9, 8
	;;
	st8 [r38] = r10, 8
	;;
	st8 [r38] = r11
	mov psr.l = r41
	;;
	srlz.i
	;;
	mov b0 = r40
	mov ar.pfs = r39
	br.ret.sptk.many b0
	.endp sal_call

	.section .note.GNU-stack,"",%progbits
