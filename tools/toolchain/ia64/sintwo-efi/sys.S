// rustc has no IA-64 inline assembly, so each privileged operation is a routine here; arguments arrive in r32 up.
// mask_timer(): masks the interval timer interrupt and drops any tick already pending, with interrupts off.
	.global mask_timer
	.proc mask_timer
mask_timer:
	mov r2 = psr
	;;
	rsm 0x4000
	;;
	srlz.d
	mov r3 = cr.itv
	movl r14 = 0x10000
	;;
	or r3 = r3, r14
	mov r15 = 8
	;;
	mov cr.itv = r3
	;;
	srlz.d
1:	mov r16 = cr.ivr
	;;
	srlz.d
	cmp.eq p6, p7 = 15, r16
	;;
(p7)	mov cr.eoi = r0
	;;
(p7)	srlz.d
	adds r15 = -1, r15
	;;
	cmp.eq p8, p0 = 0, r15
	;;
(p6)	br.cond.sptk.few 2f
(p8)	br.cond.sptk.few 2f
	br.cond.sptk.few 1b
2:	mov psr.l = r2
	;;
	srlz.i
	;;
	br.ret.sptk.many b0
	.endp mask_timer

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
