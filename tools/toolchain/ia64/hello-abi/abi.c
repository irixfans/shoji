/* The C half of the IA-64 ABI test: the same types and functions as src/lib.rs, compiled by GCC.
   Each type T has mk (fill field i with seed+i), sum (weighted field sum), mix (scalars around two
   Ts) and many (more arguments than the eight register slots). */
typedef long i64;

void abi_check(int id, int ok);

#define DECL(n, t) t n;
#define INIT(n, t) r.n = (t)(seed + i); i++;
#define SUM(n, t) acc += (i + 1) * (i64)v.n; i++;
#define COUNT(n, t) + 1

#define TYPES(X) \
  X(S1, , F_S1) X(S3, , F_S3) X(S12, , F_S12) X(S16, , F_S16) X(S24, , F_S24) X(S32, , F_S32) \
  X(S40, , F_S40) X(A16, __attribute__((aligned(16))), F_A16) X(A32, __attribute__((aligned(16))), F_A32) \
  X(MX, , F_MX) X(IF, , F_IF) X(CD, , F_CD) X(F1, , F_F1) X(F2, , F_F2) X(F3, , F_F3) X(F8, , F_F8) \
  X(F9, , F_F9) X(D1, , F_D1) X(D2, , F_D2) X(D4, , F_D4) X(D8, , F_D8) X(D9, , F_D9)

#define F_S1(X) X(a, signed char)
#define F_S3(X) X(a, signed char) X(b, signed char) X(c, signed char)
#define F_S12(X) X(a, int) X(b, int) X(c, int)
#define F_S16(X) X(a, i64) X(b, i64)
#define F_S24(X) X(a, i64) X(b, i64) X(c, i64)
#define F_S32(X) X(a, i64) X(b, i64) X(c, i64) X(d, i64)
#define F_S40(X) X(a, i64) X(b, i64) X(c, i64) X(d, i64) X(e, i64)
#define F_A16(X) X(a, i64)
#define F_A32(X) X(a, i64) X(b, i64) X(c, i64)
#define F_MX(X) X(a, float) X(b, double)
#define F_IF(X) X(a, int) X(b, float)
#define F_CD(X) X(a, signed char) X(b, double)
#define F_F1(X) X(a, float)
#define F_F2(X) X(a, float) X(b, float)
#define F_F3(X) X(a, float) X(b, float) X(c, float)
#define F_F8(X) X(a, float) X(b, float) X(c, float) X(d, float) X(e, float) X(f, float) X(g, float) X(h, float)
#define F_F9(X) F_F8(X) X(i, float)
#define F_D1(X) X(a, double)
#define F_D2(X) X(a, double) X(b, double)
#define F_D4(X) X(a, double) X(b, double) X(c, double) X(d, double)
#define F_D8(X) F_D4(X) X(e, double) X(f, double) X(g, double) X(h, double)
#define F_D9(X) F_D8(X) X(i, double)

#define DEF(T, ATTR, FIELDS) \
  struct T { FIELDS(DECL) } ATTR; \
  struct T c_mk_##T(i64 seed) { struct T r; i64 i = 0; FIELDS(INIT) return r; } \
  i64 c_sum_##T(struct T v) { i64 acc = 0, i = 0; FIELDS(SUM) return acc; } \
  i64 c_mix_##T(i64 a, signed char b, struct T v, double d, short s, struct T w, float f) { \
    return a + b + 3 * c_sum_##T(v) + (i64)d + s + 5 * c_sum_##T(w) + (i64)f; } \
  i64 c_many_##T(i64 a1, i64 a2, i64 a3, i64 a4, i64 a5, i64 a6, struct T x, struct T y, i64 a7) { \
    return a1 + 2 * a2 + 3 * a3 + 4 * a4 + 5 * a5 + 6 * a6 + 7 * c_sum_##T(x) + 11 * c_sum_##T(y) + 13 * a7; }
TYPES(DEF)

/* The same functions, defined in Rust */
#define DECLR(T, ATTR, FIELDS) \
  struct T r_mk_##T(i64 seed); i64 r_sum_##T(struct T v); \
  i64 r_mix_##T(i64 a, signed char b, struct T v, double d, short s, struct T w, float f); \
  i64 r_many_##T(i64 a1, i64 a2, i64 a3, i64 a4, i64 a5, i64 a6, struct T x, struct T y, i64 a7);
TYPES(DECLR)

i64 c_va_sum(int n, ...) {
  __builtin_va_list ap;
  i64 acc = 0;
  __builtin_va_start(ap, n);
  for (int k = 0; k < n; k++) {
    acc += __builtin_va_arg(ap, i64) * (k + 1);
    acc += (i64)__builtin_va_arg(ap, double) * (k + 2);
    acc += __builtin_va_arg(ap, int) * (k + 3);
  }
  __builtin_va_end(ap);
  return acc;
}

/* Expected sum of a type with n fields filled from seed: the sum over i of (i + 1) * (seed + i) */
static i64 expect(i64 n, i64 seed) { i64 acc = 0; for (i64 i = 0; i < n; i++) acc += (i + 1) * (seed + i); return acc; }

/* Each type gets ids 4*index+0..3, and C calling Rust is offset by 200 */
#define RUN(T, ATTR, FIELDS) \
  { const i64 n = 0 FIELDS(COUNT); const int id = 200 + 4 * idx++; \
    struct T v = r_mk_##T(7), w = c_mk_##T(5); \
    i64 want = expect(n, 7), want5 = expect(n, 5); \
    abi_check(id, c_sum_##T(v) == want); \
    abi_check(id + 1, r_sum_##T(w) == want5); \
    abi_check(id + 2, r_mix_##T(3, -4, v, 9.0, -6, w, 11.0f) == 3 - 4 + 3 * want + 9 - 6 + 5 * want5 + 11); \
    abi_check(id + 3, r_many_##T(1, 2, 3, 4, 5, 6, v, w, 8) == 1 + 4 + 9 + 16 + 25 + 36 + 7 * want + 11 * want5 + 13 * 8); }

void c_run(void) {
  int idx = 0;
  TYPES(RUN)
}
