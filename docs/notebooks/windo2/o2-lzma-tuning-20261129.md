# O2 LZMA tuning: raw tables (2026-11-29)

Output of `tools/pack/lzmatune.py` in the toolchain image, on shoji `main` `6b8c517c`, builds from `tools/build firmware` and `tools/build devarc`. Sizes are bytes of the raw LZMA1 stream of the two 393,184-byte firmware images, big-endian first, little-endian code words swapped (`dualpack.py`'s order). xz is liblzma 5.8.1 through Python, 7z is p7zip (no end marker).

Inputs, sha256:

| Input | Build | sha256 |
|---|---|---|
| firmware-be-oz | big-endian, `SHOJI_FW_OPT=z` (ship equals proof for this order, checked) | `7366ea4fc9315295...` (full `7366ea4fc93152953cd8aee8b57d1505888c11dc997405e76a373dfe614a96b2`) |
| firmware-le | little-endian proof, -Oz | `e15f6c06b1c714ddef64fa2d1196f4c5952d6d185ad9d250bdecb156476a9219` |
| firmware-le-ship | little-endian ship (boot art), no arcfw | `66d269f83efc2516e9907fe2ab1ace81a831963b7f39a9cdd09dbb54b94822f9` |
| firmware-le-dual | little-endian ship with arcfw, at the flash shift (what the dual image carries) | `708e97759321f5bf609e2d776a6e9ae0798d54a7f8a63fbaa8c5418210788ad8` |
| unpack-mips, unpack-mipsel | stage two at 1 2 2 | `4d161e6224b455d2...`, `9e8e48e7be3a54d1...` (3,788 and 4,124 bytes) |
| flash-o2prom.bin | the NT ARC layer, `devarc/build.sh o2prom` | 46,800 bytes |

**Every build in the tables down to the last section has the firmware's assets zeroed** (`SHOJI_PROM_FIRMWARE` unset), so its sizes are 11,400 to 11,600 bytes under the shipped image's. Anchor: `dualpack.py measure firmware-be-oz firmware-le` prints 175,661 for "both, one stream, code words swapped" (lc 1, lp 2, pb 2) on those builds and 187,106, design section 12.1's figure, with the stock assets; the last section has the with-assets numbers and the commands.

## Every setting, anchor (firmware-be-oz + firmware-le), xz encoder

lc 0-4, lp 0-4, pb 0-4 (xz takes only lc + lp up to 4), smallest first.

| lc lp pb | bytes | against 1 2 2 |
|---|---|---|
| 1 2 2 | 175661 | +0 |
| 0 2 2 | 175960 | +299 |
| 2 2 2 | 176116 | +455 |
| 1 2 3 | 176215 | +554 |
| 0 2 3 | 176402 | +741 |
| 2 2 3 | 176573 | +912 |
| 1 2 4 | 176844 | +1183 |
| 0 2 4 | 176979 | +1318 |
| 0 3 2 | 176983 | +1322 |
| 2 2 4 | 177045 | +1384 |
| 1 3 2 | 177269 | +1608 |
| 3 1 2 | 177398 | +1737 |
| 0 3 3 | 177595 | +1934 |
| 2 2 1 | 177606 | +1945 |
| 1 2 1 | 177628 | +1967 |
| 2 1 2 | 177641 | +1980 |
| 0 2 1 | 177749 | +2088 |
| 1 3 3 | 177783 | +2122 |
| 3 1 3 | 177801 | +2140 |
| 1 1 2 | 177889 | +2228 |
| 2 1 3 | 178059 | +2398 |
| 4 0 2 | 178159 | +2498 |
| 3 0 2 | 178174 | +2513 |
| 0 3 4 | 178203 | +2542 |
| 0 4 2 | 178206 | +2545 |
| 0 1 2 | 178268 | +2607 |
| 1 3 4 | 178350 | +2689 |
| 1 1 3 | 178378 | +2717 |
| 3 1 4 | 178404 | +2743 |
| 2 0 2 | 178489 | +2828 |
| 3 0 3 | 178594 | +2933 |
| 0 1 3 | 178604 | +2943 |
| 4 0 3 | 178660 | +2999 |
| 2 1 4 | 178709 | +3048 |
| 0 3 1 | 178768 | +3107 |
| 1 3 1 | 178788 | +3127 |
| 1 0 2 | 178866 | +3205 |
| 3 1 1 | 178919 | +3258 |
| 0 4 3 | 178944 | +3283 |
| 1 1 4 | 178954 | +3293 |
| 2 0 3 | 179024 | +3363 |
| 0 0 2 | 179056 | +3395 |
| 0 1 4 | 179259 | +3598 |
| 2 1 1 | 179313 | +3652 |
| 3 0 4 | 179327 | +3666 |
| 4 0 4 | 179345 | +3684 |
| 1 0 3 | 179389 | +3728 |
| 0 4 4 | 179437 | +3776 |
| 2 0 4 | 179598 | +3937 |
| 3 0 1 | 179607 | +3946 |
| 4 0 1 | 179632 | +3971 |
| 1 1 1 | 179665 | +4004 |
| 0 1 1 | 179689 | +4028 |
| 0 0 3 | 179709 | +4048 |
| 2 0 1 | 179982 | +4321 |
| 1 0 4 | 180053 | +4392 |
| 0 4 1 | 180099 | +4438 |
| 0 0 4 | 180258 | +4597 |
| 0 0 1 | 180588 | +4927 |
| 1 0 1 | 180668 | +5007 |
| 1 2 0 | 181729 | +6068 |
| 0 2 0 | 181833 | +6172 |
| 2 2 0 | 181934 | +6273 |
| 0 3 0 | 183075 | +7414 |
| 1 3 0 | 183369 | +7708 |
| 3 1 0 | 183516 | +7855 |
| 2 1 0 | 183630 | +7969 |
| 1 1 0 | 183982 | +8321 |
| 0 1 0 | 184179 | +8518 |
| 3 0 0 | 184198 | +8537 |
| 4 0 0 | 184277 | +8616 |
| 0 4 0 | 184347 | +8686 |
| 2 0 0 | 184551 | +8890 |
| 1 0 0 | 185060 | +9399 |
| 0 0 0 | 185186 | +9525 |

75 settings, best 175661, current 175661

## Every setting, anchor (firmware-be-oz + firmware-le), 7z encoder

lc 0-4, lp 0-4, pb 0-4 (xz takes only lc + lp up to 4), smallest first.

| lc lp pb | bytes | against 1 2 2 |
|---|---|---|
| 1 2 2 | 175662 | +0 |
| 3 2 2 | 175682 | +20 |
| 2 2 2 | 175755 | +93 |
| 0 2 2 | 175809 | +147 |
| 3 2 3 | 176051 | +389 |
| 1 2 3 | 176093 | +431 |
| 2 2 3 | 176268 | +606 |
| 0 2 3 | 176312 | +650 |
| 4 2 2 | 176394 | +732 |
| 1 2 4 | 176676 | +1014 |
| 3 2 4 | 176696 | +1034 |
| 0 2 4 | 176752 | +1090 |
| 2 2 4 | 176800 | +1138 |
| 4 2 3 | 176827 | +1165 |
| 0 3 2 | 176875 | +1213 |
| 3 1 2 | 176970 | +1308 |
| 1 3 2 | 176982 | +1320 |
| 2 3 2 | 177259 | +1597 |
| 1 2 1 | 177262 | +1600 |
| 3 2 1 | 177340 | +1678 |
| 3 3 2 | 177340 | +1678 |
| 4 1 2 | 177345 | +1683 |
| 1 3 3 | 177366 | +1704 |
| 2 1 2 | 177370 | +1708 |
| 2 2 1 | 177371 | +1709 |
| 0 3 3 | 177383 | +1721 |
| 4 2 4 | 177396 | +1734 |
| 0 2 1 | 177399 | +1737 |
| 3 1 3 | 177418 | +1756 |
| 2 3 3 | 177568 | +1906 |
| 1 1 2 | 177588 | +1926 |
| 4 1 3 | 177732 | +2070 |
| 3 0 2 | 177774 | +2112 |
| 2 1 3 | 177780 | +2118 |
| 3 3 3 | 177803 | +2141 |
| 0 3 4 | 177834 | +2172 |
| 0 1 2 | 177860 | +2198 |
| 4 0 2 | 177889 | +2227 |
| 1 3 4 | 177905 | +2243 |
| 3 1 4 | 177916 | +2254 |
| 1 1 3 | 177972 | +2310 |
| 0 4 2 | 177973 | +2311 |
| 4 2 1 | 178044 | +2382 |
| 4 3 2 | 178059 | +2397 |
| 2 3 4 | 178135 | +2473 |
| 3 0 3 | 178208 | +2546 |
| 2 0 2 | 178211 | +2549 |
| 4 1 4 | 178219 | +2557 |
| 3 3 4 | 178242 | +2580 |
| 0 1 3 | 178266 | +2604 |
| 1 4 2 | 178289 | +2627 |
| 2 1 4 | 178294 | +2632 |
| 4 0 3 | 178336 | +2674 |
| 0 4 3 | 178368 | +2706 |
| 4 3 3 | 178466 | +2804 |
| 1 1 4 | 178471 | +2809 |
| 0 3 1 | 178487 | +2825 |
| 1 3 1 | 178593 | +2931 |
| 1 0 2 | 178604 | +2942 |
| 2 4 2 | 178634 | +2972 |
| 1 4 3 | 178672 | +3010 |
| 2 0 3 | 178695 | +3033 |
| 3 1 1 | 178699 | +3037 |
| 3 0 4 | 178729 | +3067 |
| 0 1 4 | 178774 | +3112 |
| 0 0 2 | 178803 | +3141 |
| 2 3 1 | 178814 | +3152 |
| 4 0 4 | 178834 | +3172 |
| 3 3 1 | 178909 | +3247 |
| 3 4 2 | 178950 | +3288 |
| 2 4 3 | 178975 | +3313 |
| 0 4 4 | 178995 | +3333 |
| 2 1 1 | 178996 | +3334 |
| 1 0 3 | 179018 | +3356 |
| 4 3 4 | 179063 | +3401 |
| 4 1 1 | 179073 | +3411 |
| 1 1 1 | 179140 | +3478 |
| 2 0 4 | 179157 | +3495 |
| 0 0 3 | 179207 | +3545 |
| 1 4 4 | 179240 | +3578 |
| 3 4 3 | 179374 | +3712 |
| 3 0 1 | 179386 | +3724 |
| 0 1 1 | 179412 | +3750 |
| 4 0 1 | 179493 | +3831 |
| 1 0 4 | 179531 | +3869 |
| 2 4 4 | 179561 | +3899 |
| 0 4 1 | 179587 | +3925 |
| 4 4 2 | 179669 | +4007 |
| 4 3 1 | 179725 | +4063 |
| 0 0 4 | 179763 | +4101 |
| 2 0 1 | 179828 | +4166 |
| 1 4 1 | 179930 | +4268 |
| 3 4 4 | 179940 | +4278 |
| 4 4 3 | 180093 | +4431 |
| 2 4 1 | 180168 | +4506 |
| 1 0 1 | 180203 | +4541 |
| 0 0 1 | 180321 | +4659 |
| 4 4 4 | 180582 | +4920 |
| 3 4 1 | 180589 | +4927 |
| 4 4 1 | 181298 | +5636 |
| 1 2 0 | 181762 | +6100 |
| 0 2 0 | 181869 | +6207 |
| 3 2 0 | 181904 | +6242 |
| 2 2 0 | 181965 | +6303 |
| 4 2 0 | 182539 | +6877 |
| 0 3 0 | 182981 | +7319 |
| 1 3 0 | 183056 | +7394 |
| 3 1 0 | 183253 | +7591 |
| 2 3 0 | 183372 | +7710 |
| 4 1 0 | 183474 | +7812 |
| 2 1 0 | 183493 | +7831 |
| 1 1 0 | 183624 | +7962 |
| 3 3 0 | 183658 | +7996 |
| 0 1 0 | 183911 | +8249 |
| 3 0 0 | 184071 | +8409 |
| 0 4 0 | 184165 | +8503 |
| 4 0 0 | 184212 | +8550 |
| 4 3 0 | 184351 | +8689 |
| 2 0 0 | 184443 | +8781 |
| 1 4 0 | 184490 | +8828 |
| 1 0 0 | 184829 | +9167 |
| 2 4 0 | 184889 | +9227 |
| 0 0 0 | 184994 | +9332 |
| 3 4 0 | 185248 | +9586 |
| 4 4 0 | 185981 | +10319 |

125 settings, best 175662, current 175662

## Every setting, ship, no arcfw (firmware-be-oz + firmware-le-ship), xz encoder

lc 0-4, lp 0-4, pb 0-4 (xz takes only lc + lp up to 4), smallest first.

| lc lp pb | bytes | against 1 2 2 |
|---|---|---|
| 1 2 2 | 178881 | +0 |
| 0 2 2 | 179192 | +311 |
| 2 2 2 | 179255 | +374 |
| 1 2 3 | 179353 | +472 |
| 2 2 3 | 179626 | +745 |
| 0 2 3 | 179648 | +767 |
| 1 2 4 | 180013 | +1132 |
| 0 2 4 | 180247 | +1366 |
| 2 2 4 | 180277 | +1396 |
| 1 3 2 | 180349 | +1468 |
| 0 3 2 | 180357 | +1476 |
| 1 2 1 | 180450 | +1569 |
| 3 1 2 | 180618 | +1737 |
| 2 2 1 | 180730 | +1849 |
| 0 3 3 | 180749 | +1868 |
| 2 1 2 | 180851 | +1970 |
| 1 3 3 | 180872 | +1991 |
| 0 2 1 | 180942 | +2061 |
| 3 1 3 | 180998 | +2117 |
| 1 1 2 | 180999 | +2118 |
| 2 1 3 | 181292 | +2411 |
| 4 0 2 | 181415 | +2534 |
| 0 3 4 | 181481 | +2600 |
| 0 4 2 | 181487 | +2606 |
| 3 0 2 | 181496 | +2615 |
| 1 3 4 | 181542 | +2661 |
| 1 1 3 | 181547 | +2666 |
| 0 1 2 | 181601 | +2720 |
| 2 0 2 | 181701 | +2820 |
| 3 1 4 | 181721 | +2840 |
| 3 0 3 | 181840 | +2959 |
| 0 3 1 | 181883 | +3002 |
| 4 0 3 | 181894 | +3013 |
| 0 1 3 | 181905 | +3024 |
| 2 1 4 | 181978 | +3097 |
| 1 3 1 | 181984 | +3103 |
| 1 0 2 | 181998 | +3117 |
| 0 4 3 | 182016 | +3135 |
| 3 1 1 | 182140 | +3259 |
| 1 1 4 | 182177 | +3296 |
| 2 0 3 | 182239 | +3358 |
| 0 0 2 | 182367 | +3486 |
| 2 1 1 | 182477 | +3596 |
| 0 1 4 | 182517 | +3636 |
| 4 0 4 | 182573 | +3692 |
| 1 0 3 | 182615 | +3734 |
| 0 4 4 | 182695 | +3814 |
| 3 0 4 | 182698 | +3817 |
| 3 0 1 | 182787 | +3906 |
| 2 0 4 | 182848 | +3967 |
| 1 1 1 | 182880 | +3999 |
| 0 0 3 | 182937 | +4056 |
| 0 1 1 | 182959 | +4078 |
| 4 0 1 | 183015 | +4134 |
| 2 0 1 | 183149 | +4268 |
| 1 0 4 | 183272 | +4391 |
| 0 4 1 | 183339 | +4458 |
| 0 0 4 | 183564 | +4683 |
| 1 0 1 | 183654 | +4773 |
| 0 0 1 | 183867 | +4986 |
| 1 2 0 | 184997 | +6116 |
| 0 2 0 | 185244 | +6363 |
| 2 2 0 | 185358 | +6477 |
| 0 3 0 | 186473 | +7592 |
| 1 3 0 | 186667 | +7786 |
| 3 1 0 | 186830 | +7949 |
| 2 1 0 | 186939 | +8058 |
| 1 1 0 | 187364 | +8483 |
| 0 1 0 | 187550 | +8669 |
| 3 0 0 | 187571 | +8690 |
| 0 4 0 | 187670 | +8789 |
| 4 0 0 | 187683 | +8802 |
| 2 0 0 | 187961 | +9080 |
| 1 0 0 | 188369 | +9488 |
| 0 0 0 | 188484 | +9603 |

75 settings, best 178881, current 178881

## Every setting, ship, no arcfw (firmware-be-oz + firmware-le-ship), 7z encoder

lc 0-4, lp 0-4, pb 0-4 (xz takes only lc + lp up to 4), smallest first.

| lc lp pb | bytes | against 1 2 2 |
|---|---|---|
| 1 2 2 | 178879 | +0 |
| 3 2 2 | 178905 | +26 |
| 2 2 2 | 178990 | +111 |
| 0 2 2 | 179069 | +190 |
| 1 2 3 | 179199 | +320 |
| 3 2 3 | 179366 | +487 |
| 2 2 3 | 179416 | +537 |
| 0 2 3 | 179464 | +585 |
| 4 2 2 | 179647 | +768 |
| 1 2 4 | 179768 | +889 |
| 3 2 4 | 179858 | +979 |
| 2 2 4 | 179913 | +1034 |
| 0 2 4 | 180054 | +1175 |
| 4 2 3 | 180084 | +1205 |
| 0 3 2 | 180085 | +1206 |
| 1 3 2 | 180165 | +1286 |
| 3 1 2 | 180256 | +1377 |
| 2 3 2 | 180415 | +1536 |
| 1 2 1 | 180510 | +1631 |
| 0 3 3 | 180511 | +1632 |
| 1 3 3 | 180547 | +1668 |
| 2 2 1 | 180551 | +1672 |
| 2 1 2 | 180562 | +1683 |
| 3 2 1 | 180578 | +1699 |
| 4 2 4 | 180581 | +1702 |
| 4 1 2 | 180588 | +1709 |
| 3 3 2 | 180590 | +1711 |
| 0 2 1 | 180657 | +1778 |
| 3 1 3 | 180696 | +1817 |
| 2 3 3 | 180728 | +1849 |
| 1 1 2 | 180757 | +1878 |
| 4 1 3 | 180936 | +2057 |
| 2 1 3 | 180972 | +2093 |
| 3 3 3 | 181017 | +2138 |
| 1 3 4 | 181037 | +2158 |
| 3 0 2 | 181037 | +2158 |
| 0 1 2 | 181068 | +2189 |
| 0 3 4 | 181072 | +2193 |
| 3 1 4 | 181127 | +2248 |
| 1 1 3 | 181147 | +2268 |
| 4 0 2 | 181170 | +2291 |
| 0 4 2 | 181229 | +2350 |
| 4 2 1 | 181247 | +2368 |
| 2 3 4 | 181321 | +2442 |
| 4 3 2 | 181348 | +2469 |
| 2 0 2 | 181428 | +2549 |
| 1 4 2 | 181447 | +2568 |
| 0 1 3 | 181467 | +2588 |
| 4 1 4 | 181503 | +2624 |
| 3 0 3 | 181511 | +2632 |
| 4 0 3 | 181524 | +2645 |
| 2 1 4 | 181549 | +2670 |
| 3 3 4 | 181603 | +2724 |
| 0 4 3 | 181614 | +2735 |
| 1 3 1 | 181687 | +2808 |
| 0 3 1 | 181709 | +2830 |
| 1 1 4 | 181725 | +2846 |
| 4 3 3 | 181738 | +2859 |
| 2 4 2 | 181787 | +2908 |
| 1 0 2 | 181812 | +2933 |
| 1 4 3 | 181834 | +2955 |
| 3 1 1 | 181854 | +2975 |
| 2 0 3 | 181857 | +2978 |
| 2 3 1 | 181964 | +3085 |
| 0 1 4 | 182018 | +3139 |
| 3 0 4 | 182028 | +3149 |
| 0 0 2 | 182063 | +3184 |
| 4 0 4 | 182106 | +3227 |
| 2 4 3 | 182178 | +3299 |
| 4 1 1 | 182196 | +3317 |
| 3 3 1 | 182204 | +3325 |
| 0 4 4 | 182230 | +3351 |
| 1 0 3 | 182232 | +3353 |
| 2 1 1 | 182273 | +3394 |
| 3 4 2 | 182281 | +3402 |
| 4 3 4 | 182341 | +3462 |
| 1 1 1 | 182359 | +3480 |
| 1 4 4 | 182405 | +3526 |
| 2 0 4 | 182433 | +3554 |
| 0 0 3 | 182481 | +3602 |
| 0 1 1 | 182607 | +3728 |
| 3 4 3 | 182642 | +3763 |
| 3 0 1 | 182646 | +3767 |
| 4 0 1 | 182713 | +3834 |
| 2 4 4 | 182722 | +3843 |
| 1 0 4 | 182773 | +3894 |
| 0 4 1 | 182832 | +3953 |
| 2 0 1 | 182870 | +3991 |
| 4 4 2 | 182918 | +4039 |
| 4 3 1 | 182936 | +4057 |
| 0 0 4 | 182965 | +4086 |
| 1 4 1 | 183102 | +4223 |
| 3 4 4 | 183186 | +4307 |
| 1 0 1 | 183261 | +4382 |
| 4 4 3 | 183402 | +4523 |
| 2 4 1 | 183457 | +4578 |
| 0 0 1 | 183582 | +4703 |
| 4 4 4 | 183813 | +4934 |
| 3 4 1 | 183914 | +5035 |
| 4 4 1 | 184604 | +5725 |
| 1 2 0 | 185122 | +6243 |
| 3 2 0 | 185241 | +6362 |
| 2 2 0 | 185302 | +6423 |
| 0 2 0 | 185311 | +6432 |
| 4 2 0 | 185950 | +7071 |
| 1 3 0 | 186411 | +7532 |
| 0 3 0 | 186419 | +7540 |
| 3 1 0 | 186576 | +7697 |
| 2 3 0 | 186697 | +7818 |
| 2 1 0 | 186778 | +7899 |
| 4 1 0 | 186885 | +8006 |
| 1 1 0 | 186984 | +8105 |
| 3 3 0 | 187060 | +8181 |
| 0 1 0 | 187299 | +8420 |
| 3 0 0 | 187478 | +8599 |
| 0 4 0 | 187600 | +8721 |
| 4 0 0 | 187637 | +8758 |
| 2 0 0 | 187736 | +8857 |
| 4 3 0 | 187835 | +8956 |
| 1 4 0 | 187853 | +8974 |
| 1 0 0 | 188109 | +9230 |
| 2 4 0 | 188209 | +9330 |
| 0 0 0 | 188465 | +9586 |
| 3 4 0 | 188604 | +9725 |
| 4 4 0 | 189372 | +10493 |

125 settings, best 178879, current 178879

## Every setting, ship with arcfw (firmware-be-oz + firmware-le-dual), xz encoder

lc 0-4, lp 0-4, pb 0-4 (xz takes only lc + lp up to 4), smallest first.

| lc lp pb | bytes | against 1 2 2 |
|---|---|---|
| 1 2 2 | 181919 | +0 |
| 0 2 2 | 182397 | +478 |
| 2 2 2 | 182433 | +514 |
| 1 2 3 | 182532 | +613 |
| 2 2 3 | 182683 | +764 |
| 0 2 3 | 182792 | +873 |
| 1 2 4 | 183122 | +1203 |
| 0 2 4 | 183393 | +1474 |
| 2 2 4 | 183415 | +1496 |
| 1 3 2 | 183483 | +1564 |
| 0 3 2 | 183510 | +1591 |
| 1 2 1 | 183638 | +1719 |
| 2 2 1 | 183685 | +1766 |
| 3 1 2 | 183724 | +1805 |
| 0 3 3 | 183895 | +1976 |
| 0 2 1 | 183919 | +2000 |
| 2 1 2 | 183987 | +2068 |
| 1 3 3 | 184050 | +2131 |
| 3 1 3 | 184177 | +2258 |
| 1 1 2 | 184200 | +2281 |
| 2 1 3 | 184501 | +2582 |
| 0 4 2 | 184590 | +2671 |
| 3 0 2 | 184591 | +2672 |
| 0 3 4 | 184602 | +2683 |
| 1 3 4 | 184667 | +2748 |
| 4 0 2 | 184676 | +2757 |
| 1 1 3 | 184684 | +2765 |
| 0 1 2 | 184735 | +2816 |
| 3 1 4 | 184815 | +2896 |
| 2 0 2 | 184821 | +2902 |
| 0 3 1 | 184934 | +3015 |
| 4 0 3 | 185038 | +3119 |
| 3 0 3 | 185060 | +3141 |
| 2 1 4 | 185096 | +3177 |
| 1 3 1 | 185144 | +3225 |
| 0 1 3 | 185158 | +3239 |
| 0 4 3 | 185175 | +3256 |
| 3 1 1 | 185278 | +3359 |
| 1 0 2 | 185291 | +3372 |
| 1 1 4 | 185335 | +3416 |
| 2 0 3 | 185353 | +3434 |
| 0 0 2 | 185561 | +3642 |
| 2 1 1 | 185644 | +3725 |
| 0 1 4 | 185707 | +3788 |
| 1 0 3 | 185759 | +3840 |
| 4 0 4 | 185778 | +3859 |
| 3 0 4 | 185851 | +3932 |
| 0 4 4 | 185892 | +3973 |
| 3 0 1 | 185986 | +4067 |
| 4 0 1 | 185998 | +4079 |
| 2 0 4 | 186047 | +4128 |
| 0 1 1 | 186082 | +4163 |
| 1 1 1 | 186189 | +4270 |
| 0 0 3 | 186235 | +4316 |
| 0 4 1 | 186337 | +4418 |
| 2 0 1 | 186353 | +4434 |
| 1 0 4 | 186506 | +4587 |
| 0 0 4 | 186738 | +4819 |
| 1 0 1 | 186753 | +4834 |
| 0 0 1 | 187024 | +5105 |
| 1 2 0 | 188229 | +6310 |
| 0 2 0 | 188537 | +6618 |
| 2 2 0 | 188547 | +6628 |
| 1 3 0 | 189795 | +7876 |
| 0 3 0 | 189828 | +7909 |
| 3 1 0 | 190056 | +8137 |
| 2 1 0 | 190238 | +8319 |
| 1 1 0 | 190516 | +8597 |
| 0 1 0 | 190782 | +8863 |
| 3 0 0 | 190814 | +8895 |
| 4 0 0 | 190929 | +9010 |
| 0 4 0 | 191000 | +9081 |
| 2 0 0 | 191110 | +9191 |
| 1 0 0 | 191606 | +9687 |
| 0 0 0 | 191915 | +9996 |

75 settings, best 181919, current 181919

## Every setting, ship with arcfw (firmware-be-oz + firmware-le-dual), 7z encoder

lc 0-4, lp 0-4, pb 0-4 (xz takes only lc + lp up to 4), smallest first.

| lc lp pb | bytes | against 1 2 2 |
|---|---|---|
| 1 2 2 | 181941 | +0 |
| 3 2 2 | 182021 | +80 |
| 2 2 2 | 182122 | +181 |
| 0 2 2 | 182187 | +246 |
| 1 2 3 | 182409 | +468 |
| 3 2 3 | 182467 | +526 |
| 2 2 3 | 182547 | +606 |
| 0 2 3 | 182691 | +750 |
| 4 2 2 | 182727 | +786 |
| 1 2 4 | 182986 | +1045 |
| 3 2 4 | 183050 | +1109 |
| 2 2 4 | 183120 | +1179 |
| 0 2 4 | 183185 | +1244 |
| 1 3 2 | 183246 | +1305 |
| 4 2 3 | 183248 | +1307 |
| 0 3 2 | 183282 | +1341 |
| 3 1 2 | 183365 | +1424 |
| 2 3 2 | 183571 | +1630 |
| 1 2 1 | 183573 | +1632 |
| 2 1 2 | 183668 | +1727 |
| 1 3 3 | 183674 | +1733 |
| 3 2 1 | 183700 | +1759 |
| 4 1 2 | 183706 | +1765 |
| 0 3 3 | 183723 | +1782 |
| 4 2 4 | 183759 | +1818 |
| 3 3 2 | 183764 | +1823 |
| 2 2 1 | 183798 | +1857 |
| 0 2 1 | 183823 | +1882 |
| 3 1 3 | 183844 | +1903 |
| 2 3 3 | 183955 | +2014 |
| 1 1 2 | 183980 | +2039 |
| 3 3 3 | 184163 | +2222 |
| 4 1 3 | 184173 | +2232 |
| 2 1 3 | 184175 | +2234 |
| 1 3 4 | 184211 | +2270 |
| 3 0 2 | 184211 | +2270 |
| 4 0 2 | 184314 | +2373 |
| 0 1 2 | 184320 | +2379 |
| 0 3 4 | 184337 | +2396 |
| 1 1 3 | 184339 | +2398 |
| 3 1 4 | 184390 | +2449 |
| 0 4 2 | 184392 | +2451 |
| 4 2 1 | 184407 | +2466 |
| 4 3 2 | 184463 | +2522 |
| 2 3 4 | 184580 | +2639 |
| 1 4 2 | 184600 | +2659 |
| 2 0 2 | 184608 | +2667 |
| 4 1 4 | 184682 | +2741 |
| 3 0 3 | 184716 | +2775 |
| 0 1 3 | 184721 | +2780 |
| 2 1 4 | 184732 | +2791 |
| 3 3 4 | 184736 | +2795 |
| 4 0 3 | 184828 | +2887 |
| 0 4 3 | 184851 | +2910 |
| 1 3 1 | 184859 | +2918 |
| 1 1 4 | 184865 | +2924 |
| 0 3 1 | 184874 | +2933 |
| 2 4 2 | 184927 | +2986 |
| 4 3 3 | 184983 | +3042 |
| 1 0 2 | 184993 | +3052 |
| 1 4 3 | 185024 | +3083 |
| 3 1 1 | 185053 | +3112 |
| 2 0 3 | 185061 | +3120 |
| 2 3 1 | 185083 | +3142 |
| 3 0 4 | 185222 | +3281 |
| 3 3 1 | 185258 | +3317 |
| 0 0 2 | 185292 | +3351 |
| 2 1 1 | 185324 | +3383 |
| 0 1 4 | 185333 | +3392 |
| 4 0 4 | 185344 | +3403 |
| 2 4 3 | 185351 | +3410 |
| 3 4 2 | 185375 | +3434 |
| 0 4 4 | 185387 | +3446 |
| 1 0 3 | 185433 | +3492 |
| 4 1 1 | 185439 | +3498 |
| 4 3 4 | 185498 | +3557 |
| 1 1 1 | 185511 | +3570 |
| 1 4 4 | 185563 | +3622 |
| 2 0 4 | 185625 | +3684 |
| 0 0 3 | 185662 | +3721 |
| 3 0 1 | 185761 | +3820 |
| 3 4 3 | 185761 | +3820 |
| 0 1 1 | 185841 | +3900 |
| 4 0 1 | 185876 | +3935 |
| 2 4 4 | 185923 | +3982 |
| 1 0 4 | 185938 | +3997 |
| 4 3 1 | 186029 | +4088 |
| 2 0 1 | 186059 | +4118 |
| 4 4 2 | 186067 | +4126 |
| 0 4 1 | 186137 | +4196 |
| 1 4 1 | 186216 | +4275 |
| 0 0 4 | 186236 | +4295 |
| 3 4 4 | 186347 | +4406 |
| 4 4 3 | 186497 | +4556 |
| 1 0 1 | 186517 | +4576 |
| 2 4 1 | 186551 | +4610 |
| 0 0 1 | 186832 | +4891 |
| 3 4 1 | 186874 | +4933 |
| 4 4 4 | 187006 | +5065 |
| 4 4 1 | 187721 | +5780 |
| 1 2 0 | 188306 | +6365 |
| 3 2 0 | 188439 | +6498 |
| 0 2 0 | 188514 | +6573 |
| 2 2 0 | 188521 | +6580 |
| 4 2 0 | 189106 | +7165 |
| 1 3 0 | 189613 | +7672 |
| 0 3 0 | 189639 | +7698 |
| 3 1 0 | 189891 | +7950 |
| 2 3 0 | 189931 | +7990 |
| 2 1 0 | 190084 | +8143 |
| 4 1 0 | 190133 | +8192 |
| 1 1 0 | 190245 | +8304 |
| 3 3 0 | 190257 | +8316 |
| 0 1 0 | 190632 | +8691 |
| 3 0 0 | 190738 | +8797 |
| 0 4 0 | 190817 | +8876 |
| 4 0 0 | 190863 | +8922 |
| 4 3 0 | 190952 | +9011 |
| 1 4 0 | 191023 | +9082 |
| 2 0 0 | 191058 | +9117 |
| 1 0 0 | 191398 | +9457 |
| 2 4 0 | 191417 | +9476 |
| 0 0 0 | 191666 | +9725 |
| 3 4 0 | 191867 | +9926 |
| 4 4 0 | 192592 | +10651 |

125 settings, best 181941, current 181941

## Encoder options at lc 1, lp 2, pb 2, anchor

| encoder | bytes |
|---|---|
| xz -9e (dualpack.py): bt4, nice 273, depth 512 | 175661 |
| xz bt4, nice 273, depth 0 | 175633 |
| xz bt4, nice 273, depth 4096 | 175661 |
| xz bt4, nice 273, depth 65536 | 175661 |
| xz bt4, nice 273, depth 1048576 | 175661 |
| xz bt3, nice 273, depth 512 | 175565 |
| xz hc4, nice 273, depth 512 | 176382 |
| xz bt4, nice 128, depth 512 | 175583 |
| 7z bt4, fb 273, mc None | 175662 |
| 7z bt4, fb 273, mc 1000 | 175680 |
| 7z bt4, fb 273, mc 100000 | 175680 |
| 7z bt4, fb 273, mc 10000000 | 175680 |
| 7z bt4, fb 273, fast parse (a=0) | 192463 |
| 7z bt3, fb 273 | 175543 |
| 7z hc4, fb 273 | 177104 |

## Encoder options at lc 1, lp 2, pb 2, shiparc

| encoder | bytes |
|---|---|
| xz -9e (dualpack.py): bt4, nice 273, depth 512 | 181919 |
| xz bt4, nice 273, depth 0 | 181923 |
| xz bt4, nice 273, depth 4096 | 181919 |
| xz bt4, nice 273, depth 65536 | 181919 |
| xz bt4, nice 273, depth 1048576 | 181919 |
| xz bt3, nice 273, depth 512 | 181844 |
| xz hc4, nice 273, depth 512 | 182501 |
| xz bt4, nice 128, depth 512 | 181883 |
| 7z bt4, fb 273, mc None | 181941 |
| 7z bt4, fb 273, mc 1000 | 181930 |
| 7z bt4, fb 273, mc 100000 | 181930 |
| 7z bt4, fb 273, mc 10000000 | 181930 |
| 7z bt4, fb 273, fast parse (a=0) | 199252 |
| 7z bt3, fb 273 | 181798 |
| 7z hc4, fb 273 | 183292 |

## Stream orders at lc 1, lp 2, pb 2, ship with arcfw

The last two columns are Unicorn instruction counts of the big-endian prefix decoded by the little-endian unpacker (the real big-endian count for the shipped order is 32,415,903, within 0.3 percent).

| order | bytes | bytes a big-endian CPU decodes | times the image | big-endian instructions | per byte |
|---|---|---|---|---|---|
| big-endian, then little-endian (shipped) | 181919 | 393184 | 1.00 | 32.5 million | 82.59 |
| little-endian, then big-endian | 182110 | 786368 | 2.00 | 53.9 million | 68.56 |
| code of both, then data of both | 181812 | 691792 | 1.76 | 51.7 million | 74.71 |
| code interleaved in 4 KiB blocks, then data of both | 182911 | 691792 | 1.76 | 51.7 million | 74.76 |
| code interleaved in 16 KiB blocks, then data of both | 181981 | 691792 | 1.76 | 51.6 million | 74.65 |
| code interleaved in 64 KiB blocks, then data of both | 181717 | 691792 | 1.76 | 51.6 million | 74.60 |

## Decode cost per setting, ship with arcfw

One line per setting: unpacker sizes (big-endian, little-endian), then Unicorn instructions from the thunk to the firmware entry (`dualcount.py`'s count) for each order. The unpackers are the shipped source with the `decode` call's three constants edited; 1 2 2 is byte for byte the shipped build.

```
1 2 2  BE 3788 LE 4124  big-endian 32415903 instructions, 82.44 per output byte; little-endian 55585595, 70.69 per output byte
0 2 2  BE 3760 LE 4092  big-endian 32058378 instructions, 81.54 per output byte; little-endian 54939208, 69.86 per output byte
2 2 2  BE 3792 LE 4128  big-endian 32316667 instructions, 82.19 per output byte; little-endian 55558906, 70.65 per output byte
3 2 2  BE 3792 LE 4128  big-endian 32201714 instructions, 81.90 per output byte; little-endian 55421769, 70.48 per output byte
1 2 3  BE 3796 LE 4132  big-endian 32536460 instructions, 82.75 per output byte; little-endian 55751617, 70.90 per output byte
3 0 2  BE 3788 LE 4124  big-endian 32102377 instructions, 81.65 per output byte; little-endian 55232388, 70.24 per output byte
0 0 0  BE 3712 LE 4036  big-endian 30984444 instructions, 78.80 per output byte; little-endian 53485875, 68.02 per output byte
```

## The packed NT ARC layer (46,800 bytes), xz and 7z at every setting

The layer decodes with `lzma::decode::<_, 1, 2, 2>` (`ip32/prom/firmware/src/arcfw.rs`). `dualpack.py`'s stream is 20,561 bytes. Best xz: 0 2 2 at 20,522, then 0 2 1 at 20,558, then 1 2 2. Best 7z: 0 2 2 at 20,435, then 1 2 2 at 20,502. Encoder options at 1 2 2: xz depth 0 to 1,048,576 20,561, bt3 20,554, nice 128 20,498; 7z mc any 20,502, bt3 20,493, hc4 20,525, no optimal parse 21,580. Best lp 0 setting: 0 0 2 at 20,873.

## Field split on the ship pair (existing `tools/pack/elite/mipsplit.py`, not rebuilt)

Text chunk (298,608 bytes) of firmware-be-oz and of firmware-le-dual with its words swapped, code runs cut by `code_runs`, each field stream and the raw rest compressed at its best of lc 0-3, lp 0-2, pb 0 or 2, plus the run tables. Plain is lc 1, lp 2, pb 2 on the chunk.

| Plan | Big-endian code alone | Both orders in one stream |
|---|---|---|
| plain LZMA | 92,918 | 157,894 |
| slots | 113,233 (+21.9%) | 196,131 (+24.2%) |
| head | 100,019 (+7.6%) | 168,869 (+7.0%) |
| head, merge all 16-bit fields | 101,932 (+9.7%) | 170,709 (+8.1%) |
| head, merge alu and lui | 100,833 (+8.5%) | 169,850 (+7.6%) |

## With the stock firmware's assets (the sizes the flash carries)

Shoji `main` `8db02707` plus the `lzmatune.py` commit, builds in the toolchain image. `firmware.bin` sha256 prefixes: stock segment `9cfc303d` (393,212 bytes, `promkit unpack` of the 4.18 image); with assets: big-endian -Oz `2dceae32`, little-endian proof `9647b67f`, big-endian -Os `aa31eda6`, little-endian ship `0d402655`, ship with arcfw `fafabcf6`, ship with arcfw at the flash shift `51a5b00d`; without assets: big-endian -Oz `7366ea4f` and little-endian proof `e15f6c06`, the hashes of the tables above. The code half is the same in both pairs, *r* 0.599 (59,235 bytes), and the little-endian data alone is 29,891 bytes with assets against 18,419 without. The stream falls by the zeroed assets: zeros compress to almost nothing, so the guess that they explain 187,106 against 175,661 holds.

One script from the worktree root reproduces every with-assets figure here and in design section 12.1 (`UNPACK` is a `promkit unpack` of the 4.18 PROM image; the unpackers, loaders and layer are what `tools/bootcheck/boot` builds for `PROM_DUAL=1`):

```sh
S=$(<run-tool> scratch new lzma-12-1); cp UNPACK/segments/firmware.bin $S/stock.bin
export BOOTSLOT_DIR=${XDG_RUNTIME_DIR}/shoji-buildslots BOOTSLOTS=8
B="tools/bootslot/bootslot sh ip32/toolchain/build.sh"; A=SHOJI_PROM_FIRMWARE=$S/stock.bin; X=$(python3 tools/pack/dualpack.py shift)
for a in with without; do                                  # the pair: big-endian -Oz, little-endian proof
  [ $a = with ] && P=$A || P=SHOJI_PROM_FIRMWARE=
  env $P SHOJI_FW_OPT=z $B firmware mips-r5000-none $S/be-$a; env $P $B firmware mipsel-r5000-none $S/le-$a
  python3 tools/pack/dualpack.py measure $S/be-$a/firmware.bin $S/le-$a/firmware.bin > $S/measure-$a.txt
done
env $A $B firmware mips-r5000-none $S/be-os                # -Os, section 12.1's "same level" row
env $A SHOJI_VARIANT=ship $B firmware mipsel-r5000-none $S/le-ship                       # badge
env $A SHOJI_VARIANT=ship $B firmware mipsel-r5000-none $S/le-ship-arcfw arcfw           # hook and badge
env $A SHOJI_VARIANT=ship SHOJI_FLASH_SHIFT=$X $B firmware mipsel-r5000-none $S/le-dual arcfw   # what the image carries
for p in "be-os le-with" "be-with le-ship" "be-with le-ship-arcfw" "be-with le-dual"; do set -- $p
  python3 tools/pack/dualpack.py measure $S/$1/firmware.bin $S/$2/firmware.bin | sed -n 1,4p; done
for c in sloader post1; do env $A SHOJI_VARIANT=ship SHOJI_FLASH_SHIFT=$X $B $c mipsel-r5000-none $S/$c-le
                           env $A SHOJI_VARIANT=ship $B $c mips-r5000-none $S/$c-be; done
for t in mips mipsel; do env $A SHOJI_VARIANT=ship $B unpack $t-r5000-none $S/unpack-$t; done
tools/bootslot/bootslot sh devarc/build.sh o2prom $S/devarc
# then tools/bootcheck/boot's `dualpack.py image` line, with --be-fw $S/be-with --le-fw $S/le-dual; the image is 524,288 bytes
```

`dualpack.py measure`, with assets (lc 1, lp 2, pb 2, bytes):

| Pair | Big-endian alone | Little-endian alone | Two streams | One stream, swapped | One stream, not swapped | lc 3, lp 0 |
|---|---|---|---|---|---|---|
| -Oz and proof, with assets | 122,754 | 128,886 | 251,640 | **187,106** | 226,066 | 189,450 |
| -Oz and proof, without assets | 111,255 | 117,300 | 228,555 | **175,661** | 214,806 | 178,174 |
| -Os and proof, with assets | 128,061 | 128,886 | 256,947 | 212,213 | | |
| -Oz and ship, with assets | 122,754 | 129,877 | 252,631 | 190,495 | | |
| -Oz and ship with arcfw, with assets | 122,754 | 132,275 | 255,029 | 193,487 | | |
| -Oz and ship with arcfw at the flash shift, with assets | 122,754 | 132,344 | 255,098 | 193,474 | | |

*r* with assets: code 0.599 (59,235 of 98,885), data 0.162 (4,850 of 29,891), whole image 0.499 (64,352 of 128,886). Without: data 0.264 (4,868 of 18,419 alone), whole image 0.549.

The dual image, with assets: stream 193,474 bytes; the `firmware` segment 206,812; `sloader` 16,384 and `post1` 19,780 in each order; `env` 1,008; `version` 904; the packed layer (`pack_layer` of the 46,800-byte `flash-o2prom.bin`: 20,569) as an appended segment, 20,640. Segments sum to 301,692 bytes, so 524,288 - 301,692 = **222,596 free**.

The tuning questions again on the with-assets ship pair with arcfw at the flash shift (`lzmatune.py settings`, `orders` with the unpackers and `encoders`, liblzma 5.8.1 and p7zip, in the toolchain image):

| Question | Result |
|---|---|
| Settings, 75 liblzma ones | 1 2 2 first at 193,474; 0 2 2 +94, 2 2 2 +299, 1 2 3 +530 |
| Best encoder | liblzma bt3 193,117 (-357, 0.18 percent); 7z bt3 193,223; 7z mc 1000 193,334 |
| Best order | code interleaved in 64 KiB blocks, then data: 193,109 (-365, 0.19 percent); a big-endian CPU decodes 54.5 million instructions against 35.4 million for the shipped order |
| Code of both, then data of both | 193,151 (-323), 54.5 million |

The stream stays at lc 1, lp 2, pb 2, big-endian then little-endian, liblzma at `xz -9e`'s mode. The gain of the best alternative is 0.19 percent of the stream for a 54 percent longer big-endian decode.
