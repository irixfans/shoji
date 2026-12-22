"""A seeded generator whose stream is fixed by this file, so a committed seed gives the same scenarios on any Python.

The standard `random` module documents only `random()` and the seeding as stable between versions; `choice`, `randrange` and `sample`
may change. The same method names are kept so the generator reads as before.
"""

M64 = 0xFFFFFFFFFFFFFFFF


class Rng:
    def __init__(self, seed=0):
        self.s = seed & M64

    def _next(self):
        """splitmix64."""
        self.s = (self.s + 0x9E3779B97F4A7C15) & M64
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
        return z ^ (z >> 31)

    def random(self):
        return (self._next() >> 11) / 9007199254740992.0

    def getrandbits(self, k):
        out, n = 0, 0
        while n < k:
            out |= self._next() << n
            n += 64
        return out & ((1 << k) - 1)

    def _below(self, n):
        """An integer in [0, n), without modulo bias (rejection on the top of the 64-bit range)."""
        if n <= 1:
            return 0
        k = (n - 1).bit_length()
        while True:
            r = self.getrandbits(k)
            if r < n:
                return r

    def randrange(self, a, b=None, step=1):
        if b is None:
            a, b = 0, a
        n = (b - a + step - 1) // step if step > 0 else (a - b - step - 1) // -step
        if n <= 0:
            raise ValueError("empty range")
        return a + step * self._below(n)

    def choice(self, seq):
        return seq[self._below(len(seq))]

    def sample(self, seq, k):
        pool, out = list(seq), []
        for _ in range(k):
            out.append(pool.pop(self._below(len(pool))))
        return out
