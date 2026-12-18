"""The text only a debug HAL carries (its `trace` and `tick-log` lines), read from a port's hal-debug-strings.txt and searched for in a
built image. Kept apart from check-hal.py so the host tests need no pefile."""
import json


def load(path):
    """One JSON string per line; blank lines and lines starting with # are skipped."""
    out = []
    with open(path) as f:
        for n, line in enumerate(f, 1):
            line = line.strip()
            if line and not line.startswith('#'):
                s = json.loads(line)
                if not isinstance(s, str) or not s:
                    raise ValueError('%s:%d: not a non-empty string' % (path, n))
                out.append(s)
    return out


def found_in(image, strings):
    """The strings that occur in the image's bytes."""
    return [s for s in strings if s.encode('latin-1') in image]
