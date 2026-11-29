/* Context-mixing coder for MIPS code (lpaq family), see README.md. One integer model serves encoder and decoder.
   Host: cm enc IN... OUT | cm dec STREAM LENGTH OUT | cm size IN...   Decoder only: -DCM_DECODER, entry cm_decode.
   -DPRESET=0 is lean, 1 is full; -DTBITS and -DMBITS size the tables. */
#include <stdint.h>
typedef uint8_t u8;
typedef uint16_t u16;
typedef uint32_t u32;
typedef int32_t i32;

#ifndef PRESET
#define PRESET 1
#endif
#ifndef TBITS
#define TBITS 20 /* log2 of slots per context table, two bytes each */
#endif
#ifndef MBITS
#define MBITS 18 /* log2 of entries of each match model's hash table, four bytes each */
#endif
#define LIMIT 255
#ifndef MISSLEN
#define MISSLEN(l) (((l) * 3) >> 2)
#endif
#ifndef ML0
#define ML0 4
#endif
#ifndef ML1
#define ML1 9
#endif
#ifndef MAXMISS
#define MAXMISS 16
#endif
#define LR 10
#define LR2 4
#define APR 7
#define ABITS 10
#define NM 2

#if PRESET == 0
#define NH 6   /* hashed contexts */
#define NSEL 1 /* first-layer mixers */
#else
#define NH 9
#define NSEL 3
#endif
#define MB NH
#define NI (NH + 2 * NM + 1) /* inputs: contexts, then per match model a probability and the expected bit, then a bias */
#define SELN 1024

struct match {
    u32 mm[1 << MBITS];
    u32 msm[32];
    u32 ptr, len, miss, msidx, mslen;
    i32 pexp, ebit;
};

struct model {
    u16 *t[NH];
    u32 sm[NH][512];
    u16 *slot[NH];
    u8 nxt[2][256];
    struct match mt[NM];
    i32 w[NSEL][SELN][NI];
    i32 wf[4][3];
#if PRESET != 0
    u16 apm1[(1 << ABITS) * 33];
    u16 apm2[(1 << ABITS) * 33];
#endif
    i32 stretch[4096];
    i32 dt[1024];
    u8 *buf;
    u32 base[NH];
    u32 idx[NH];
    i32 st[NI];
    i32 sel[3];
    i32 selix[3];
    i32 pr[3];
    i32 st2[3];
    i32 pmix;
    u32 c0, nb, n, pos, w1, cw;
    u32 a1i, a2i;
    u32 x1, x2, x, inpos;
};

static const u16 SQ[33] = {1, 2, 3, 6, 10, 16, 27, 45, 73, 120, 194, 310, 488, 747, 1101, 1546, 2047, 2549, 2994, 3348, 3607,
                           3785, 3901, 3975, 4022, 4050, 4068, 4079, 4085, 4089, 4092, 4093, 4094};

static i32 squash(i32 d) {
    if (d > 2047) return 4095;
    if (d < -2047) return 0;
    i32 w = d & 127, i = (d >> 7) + 16;
    return (SQ[i] * (128 - w) + SQ[i + 1] * w + 64) >> 7;
}

static u32 hs(u32 v, u32 x) {
    v = (v + x + 1) * 0x9E3779B1u;
    return v ^ (v >> 15);
}

u32 cm_arena_size(void) { return sizeof(struct model) + NH * (2u << TBITS); }

/* a probability (22 bits) and a count (10 bits) in one word, moving by 1/(count + 1.5) until the count reaches LIMIT */
static void counter(u32 *s, u32 y, const i32 *dt) {
    u32 slot = *s, n = slot & 1023;
    i32 p = slot >> 10;
    slot = n < LIMIT ? slot + 1 : (slot & 0xFFFFFC00u) | LIMIT;
    *s = slot + ((u32)((((i32)(y << 22) - p) >> 3) * dt[n]) & 0xFFFFFC00u);
}

#if PRESET != 0
static i32 apm(const u16 *t, u32 cx, i32 pr, const i32 *stretch, u32 *idx) {
    i32 s = stretch[pr] + 2048, lo = s >> 7, w = s & 127;
    u32 i = cx * 33 + lo;
    *idx = i + (w >> 6);
    return (t[i] * (128 - w) + t[i + 1] * w) >> 11;
}

static void apm_update(u16 *t, u32 i, u32 y) {
    i32 g = ((i32)(y << 16) + (i32)(y << APR)) - (i32)y - (i32)y;
    t[i] += (g - t[i]) >> APR;
}
#endif

/* a byte is complete: set up the contexts of the next one */
static void byte_done(struct model *m) {
    const u8 *b = m->buf;
    u32 n = m->n, pos = n & 3;
    u32 g1 = n >= 1 ? b[n - 1] : 0;
    u32 ws = n - pos, cw = 0, w1 = 0, w2 = 0;
    for (u32 i = 0; i < pos; i++) cw = cw << 8 | b[ws + i];
    if (ws >= 4) w1 = (u32)b[ws - 4] << 24 | (u32)b[ws - 3] << 16 | (u32)b[ws - 2] << 8 | b[ws - 1];
    if (ws >= 8) w2 = (u32)b[ws - 8] << 24 | (u32)b[ws - 7] << 16 | (u32)b[ws - 6] << 8 | b[ws - 5];
    m->w1 = w1;
    m->cw = cw;
    m->pos = pos;
    u32 cp = cw | pos << 24;
    u32 lbs[NM], exs[NM];
    for (u32 k = 0; k < NM; k++) {
        struct match *t = &m->mt[k];
        u32 ml = k ? ML1 : ML0;
        if (t->ptr) {
            if (b[t->ptr] == b[n - 1]) {
                if (t->len < 255) t->len++;
                if (t->len >= 16) t->miss = 0;
            } else {
                t->len = MISSLEN(t->len);
                t->miss++;
            }
            t->ptr++;
            if (t->miss > MAXMISS) t->ptr = t->len = t->miss = 0;
        }
        if (n >= ml) {
            u32 h = 0;
            for (u32 i = 1; i <= ml; i++) h = hs(h, b[n - i]);
            h >>= 32 - MBITS;
            if (t->len < ml) {
                u32 p = t->mm[h];
                if (p) {
                    u32 q = 0;
                    while (q < 32 && p > q && b[p - 1 - q] == b[n - 1 - q]) q++;
                    if (q >= ml) {
                        t->ptr = p;
                        t->len = q;
                        t->miss = 0;
                    }
                }
            }
            t->mm[h] = n;
        }
        t->pexp = t->ptr ? b[t->ptr] : -1;
        lbs[k] = t->len > 15 ? 15 : t->len;
        exs[k] = (u32)(t->pexp + 1);
        t->mslen = lbs[k];
    }
    u32 o1 = w1 >> 26, o2 = w2 >> 26;
    u32 dst1 = o1 == 0 ? (w1 >> 11) & 31 : (w1 >> 16) & 31;
    u32 dst2 = o2 == 0 ? (w2 >> 11) & 31 : (w2 >> 16) & 31;
    m->base[0] = hs(hs(2, pos), g1);                               /* order 1 */
    m->base[1] = hs(hs(hs(11, exs[0]), lbs[0]), pos);              /* the short match's expected byte */
    m->base[2] = hs(hs(hs(hs(20, exs[1]), lbs[1]), pos), exs[0]);  /* the long match's, with the short one's */
    m->base[3] = hs(1, cp);                                        /* the word so far */
    m->base[4] = hs(hs(hs(19, cp), dst1), dst2);                   /* destination registers of the last two words */
    m->base[5] = hs(hs(hs(5, cp), o1), o2);                        /* opcodes of the last two words */
#if NH > 6
    u32 g2 = n >= 2 ? b[n - 2] : 0, g3 = n >= 3 ? b[n - 3] : 0;
    m->base[6] = hs(hs(hs(hs(9, pos), g1), g2), g3);               /* order 3 */
    m->base[7] = hs(hs(12, cp), n >= 4 ? b[n - 4] : 0u);
    u32 o3 = ws >= 12 ? (u32)b[ws - 12] >> 2 : 0;
    m->base[8] = hs(hs(hs(hs(13, cp), o1), o2), o3);               /* opcodes of the last three words */
#endif
    m->c0 = 1;
    m->nb = 0;
    u32 ml1 = m->mt[NM - 1].len, mp1 = m->mt[NM - 1].ptr;
    u32 ms = mp1 ? (ml1 < 8 ? 1 : ml1 < 24 ? 2 : 3) : 0;
    m->sel[0] = (i32)((ms * 4 + pos) * 8);
    m->sel[2] = (i32)((o1 * 4 + pos) * 4);
}

static i32 predict(struct model *m) {
    u32 c0 = m->c0, nb = m->nb;
    i32 *st = m->st;
    for (u32 i = 0; i < NH; i++) {
        u32 h = (m->base[i] + c0 * 0x3D4D51CBu) * 0x2545F491u;
        u32 j = h >> (32 - TBITS), chk = ((m->base[i] >> 24) ^ (c0 * 37)) & 127;
        u16 *sl = &m->t[i][j];
        if ((*sl >> 9) != chk) *sl = (u16)(chk << 9);
        m->slot[i] = sl;
        m->idx[i] = *sl & 511;
        st[i] = m->stretch[m->sm[i][m->idx[i]] >> 20];
    }
    for (u32 k = 0; k < NM; k++) {
        struct match *t = &m->mt[k];
        i32 e = t->pexp;
        t->ebit = -1;
        st[MB + 2 * k] = st[MB + 2 * k + 1] = 0;
        if (e >= 0 && (((u32)e | 256) >> (8 - nb)) == c0) {
            i32 eb = (e >> (7 - nb)) & 1;
            t->ebit = eb;
            t->msidx = t->mslen * 2 + (u32)eb;
            st[MB + 2 * k] = m->stretch[t->msm[t->msidx] >> 20];
            st[MB + 2 * k + 1] = eb ? 256 : -256;
        }
    }
    st[MB + 2 * NM] = 256;
    m->selix[0] = m->sel[0] + (i32)nb;
    m->selix[1] = (i32)c0;
    m->selix[2] = m->sel[2] + (nb > 3 ? 3 : (i32)nb);
    for (u32 k = 0; k < NSEL; k++) {
        const i32 *w = m->w[k][m->selix[k]];
        u32 dot = 0;
        for (u32 i = 0; i < NI; i++) dot += (u32)(st[i] * (w[i] >> 4));
        i32 d = (i32)dot >> 12;
        if (d > 2047) d = 2047;
        if (d < -2047) d = -2047;
        m->st2[k] = d;
        m->pr[k] = squash(d);
    }
#if NSEL == 1
    i32 p = m->pmix = m->pr[0];
#else
    {
        const i32 *wf = m->wf[m->pos];
        u32 dot = 0;
        for (u32 k = 0; k < NSEL; k++) dot += (u32)(m->st2[k] * (wf[k] >> 4));
        i32 d = (i32)dot >> 12;
        if (d > 2047) d = 2047;
        if (d < -2047) d = -2047;
        m->pmix = squash(d);
    }
    i32 p = m->pmix;
    i32 a1 = apm(m->apm1, c0 | m->pos << 8, p, m->stretch, &m->a1i);
    i32 a2 = apm(m->apm2, ((hs(m->w1 >> 26, m->cw) >> 16) ^ c0 * 0x101u) & ((1u << ABITS) - 1), p, m->stretch, &m->a2i);
    p = (p * 2 + a1 + a2 + 2) >> 2;
#endif
    if (p < 1) p = 1;
    if (p > 4095) p = 4095;
    return p;
}

static void update(struct model *m, u32 y) {
    const i32 *st = m->st;
    for (u32 i = 0; i < NH; i++) {
        counter(&m->sm[i][m->idx[i]], y, m->dt);
        u16 v = *m->slot[i];
        *m->slot[i] = (u16)((v & 0xFE00) | y << 8 | m->nxt[y][v & 255]);
    }
    for (u32 k = 0; k < NM; k++)
        if (m->mt[k].ebit >= 0) counter(&m->mt[k].msm[m->mt[k].msidx], y, m->dt);
    for (u32 k = 0; k < NSEL; k++) {
        i32 err = ((i32)(y << 12) - m->pr[k]) * LR;
        i32 *w = m->w[k][m->selix[k]];
        for (u32 i = 0; i < NI; i++) w[i] += (st[i] * err + 0x8000) >> 14;
    }
#if NSEL > 1
    i32 err = ((i32)(y << 12) - m->pmix) * LR2;
    i32 *wf = m->wf[m->pos];
    for (u32 k = 0; k < NSEL; k++) wf[k] += (m->st2[k] * err + 0x8000) >> 14;
    apm_update(m->apm1, m->a1i, y);
    apm_update(m->apm2, m->a2i, y);
#endif
}

static void init(struct model *m, u8 *buf) {
    u8 *tp = (u8 *)m + sizeof(struct model);
    for (u32 i = 0; i < NH; i++) {
        m->t[i] = (u16 *)(tp + (u32)i * (2u << TBITS));
        for (u32 j = 0; j < (1u << TBITS) / 2; j++) ((u32 *)m->t[i])[j] = 0;
        for (u32 j = 0; j < 512; j++) {
            u32 n0 = (j >> 4) & 15, n1 = j & 15;
            m->sm[i][j] = (u32)((n1 * 2 + 1) * 4194304 / (n0 * 2 + n1 * 2 + 2)) << 10;
        }
    }
    for (u32 s = 0; s < 256; s++)
        for (u32 y = 0; y < 2; y++) {
            u32 n[2] = {s >> 4, s & 15};
            n[y] = n[y] < 15 ? n[y] + 1 : 15;
            if (n[1 - y] > 2) n[1 - y] = (n[1 - y] + 3) >> 1;
            m->nxt[y][s] = (u8)(n[0] << 4 | n[1]);
        }
    for (u32 k = 0; k < NM; k++) {
        for (u32 i = 0; i < (1u << MBITS); i++) m->mt[k].mm[i] = 0;
        for (u32 i = 0; i < 32; i++) m->mt[k].msm[i] = 1u << 31;
        m->mt[k].ptr = m->mt[k].len = m->mt[k].miss = 0;
    }
    for (u32 k = 0; k < NSEL; k++)
        for (u32 s = 0; s < SELN; s++)
            for (u32 i = 0; i < NI; i++) m->w[k][s][i] = (1 << 16) * 3 / 10;
    for (u32 s = 0; s < 4; s++)
        for (u32 k = 0; k < 3; k++) m->wf[s][k] = (1 << 16) / NSEL;
#if PRESET != 0
    for (u32 j = 0; j < (1u << ABITS); j++)
        for (u32 i = 0; i < 33; i++) m->apm1[j * 33 + i] = m->apm2[j * 33 + i] = (u16)(squash(((i32)i - 16) * 128) * 16);
#endif
    i32 pi = 0;
    for (i32 x = -2047; x <= 2047; x++) {
        i32 v = squash(x);
        for (i32 i = pi; i <= v; i++) m->stretch[i] = x;
        pi = v + 1;
    }
    for (i32 i = 0; i < 1024; i++) m->dt[i] = 16384 / (i + i + 3);
    m->buf = buf;
    m->n = 0;
    byte_done(m);
}

/* Decodes n bytes of `in` (read as zeros past its end) into out, whose bytes before the current one are the history.
   The arena is cm_arena_size() zeroed bytes aligned to 4. */
void cm_decode(const u8 *in, u8 *out, u32 n, void *arena) {
    struct model *m = arena;
    init(m, out);
    m->x1 = 0;
    m->x2 = 0xFFFFFFFFu;
    m->x = 0;
    m->inpos = 0;
    for (u32 i = 0; i < 4; i++) m->x = m->x << 8 | in[m->inpos++];
    for (u32 k = 0; k < n; k++) {
        for (u32 b = 0; b < 8; b++) {
            i32 p = predict(m);
            u32 xmid = m->x1 + ((m->x2 - m->x1) >> 12) * (u32)p;
            u32 y = m->x <= xmid;
            if (y) m->x2 = xmid; else m->x1 = xmid + 1;
            update(m, y);
            m->c0 = m->c0 << 1 | y;
            m->nb++;
            while (((m->x1 ^ m->x2) & 0xFF000000u) == 0) {
                m->x1 <<= 8;
                m->x2 = m->x2 << 8 | 255;
                m->x = m->x << 8 | in[m->inpos++];
            }
        }
        out[m->n++] = (u8)m->c0;
        byte_done(m);
    }
}

#ifndef CM_DECODER
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static u8 *obuf;
static size_t ocap, olen;
static double cost_pos[4];

static void put(u8 c) {
    if (olen == ocap) obuf = realloc(obuf, ocap = ocap ? ocap * 2 : 1 << 20);
    obuf[olen++] = c;
}

static u8 *readf(const char *p, size_t *n) {
    FILE *f = fopen(p, "rb");
    if (!f) { perror(p); exit(1); }
    fseek(f, 0, SEEK_END);
    *n = (size_t)ftell(f);
    fseek(f, 0, SEEK_SET);
    u8 *d = malloc(*n + 8);
    if (fread(d, 1, *n, f) != *n) exit(1);
    memset(d + *n, 0, 8);
    fclose(f);
    return d;
}

static size_t encode(const u8 *data, size_t n) {
    struct model *m = calloc(1, cm_arena_size());
    u8 *buf = calloc(1, n + 8);
    init(m, buf);
    m->x1 = 0;
    m->x2 = 0xFFFFFFFFu;
    olen = 0;
    for (size_t k = 0; k < n; k++) {
        u32 c = data[k];
        for (int b = 7; b >= 0; b--) {
            u32 y = (c >> b) & 1;
            i32 p = predict(m);
            cost_pos[m->n & 3] -= log2((y ? p : 4096 - p) / 4096.0);
            u32 xmid = m->x1 + ((m->x2 - m->x1) >> 12) * (u32)p;
            if (y) m->x2 = xmid; else m->x1 = xmid + 1;
            update(m, y);
            m->c0 = m->c0 << 1 | y;
            m->nb++;
            while (((m->x1 ^ m->x2) & 0xFF000000u) == 0) {
                put((u8)(m->x2 >> 24));
                m->x1 <<= 8;
                m->x2 = m->x2 << 8 | 255;
            }
        }
        buf[m->n++] = (u8)c;
        byte_done(m);
    }
    /* the shortest tail that a decoder reading zeros past the end still decodes */
    for (int k = 1; k <= 4; k++) {
        uint64_t mask = 0xFFFFFFFFull >> (8 * k);
        uint64_t v = ((uint64_t)m->x1 + mask) & ~mask;
        if (v <= m->x2) {
            for (int i = 0; i < k; i++) put((u8)(v >> (24 - 8 * i)));
            break;
        }
    }
    free(m);
    free(buf);
    return olen;
}

int main(int argc, char **argv) {
    if (argc >= 3 && (!strcmp(argv[1], "enc") || !strcmp(argv[1], "size"))) {
        int enc = !strcmp(argv[1], "enc"), last = enc ? argc - 1 : argc;
        size_t tot = 0;
        u8 *all = NULL;
        for (int i = 2; i < last; i++) {
            size_t n;
            u8 *d = readf(argv[i], &n);
            all = realloc(all, tot + n + 8);
            memcpy(all + tot, d, n);
            tot += n;
            free(d);
        }
        size_t o = encode(all, tot);
        if (enc) {
            FILE *f = fopen(argv[last], "wb");
            fwrite(obuf, 1, o, f);
            fclose(f);
        }
        printf("%zu -> %zu\n", tot, o);
        if (getenv("CM_STATS"))
            printf("bytes by place in the word: %.0f %.0f %.0f %.0f\n", cost_pos[0] / 8, cost_pos[1] / 8, cost_pos[2] / 8, cost_pos[3] / 8);
        return 0;
    }
    if (argc == 5 && !strcmp(argv[1], "dec")) {
        size_t n, len = strtoul(argv[3], 0, 0);
        u8 *in = readf(argv[2], &n);
        u8 *out = calloc(1, len + 8);
        void *arena = calloc(1, cm_arena_size());
        cm_decode(in, out, (u32)len, arena);
        FILE *f = fopen(argv[4], "wb");
        fwrite(out, 1, len, f);
        fclose(f);
        return 0;
    }
    fprintf(stderr, "usage: cm enc IN... OUT | cm dec STREAM LENGTH OUT | cm size IN...\n");
    return 2;
}
#endif
