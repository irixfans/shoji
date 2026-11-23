"""Run the stock gui-toolkit routines and the rebuilt ones side by side under Unicorn and compare
the device calls they make and the window records they leave. In the sgi-retools container, with
DIR holding firmware.bin (the user's unpacked 4.18 firmware segment) and firmware.elf (a build that
keeps every gui_toolkit function, from gui_keep_build.sh):
    re-run --workspace DIR python3 /work/gui_compare.py [scenario ... | fixtures]
"""
import re
import struct
import sys

from unicorn import Uc, UC_ARCH_MIPS, UC_MODE_MIPS64, UC_MODE_BIG_ENDIAN, UC_HOOK_CODE
import unicorn.mips_const as mc

RAM = 0x02000000
SENT = 0x80700000
STACK = 0x80900000
DEV = 0x80a00000
OPS = 0x80a00100
STUBS = 0x80a00200
SCRATCH = 0x80a01000
FONTS = 0x80b00000      # font table, then the stock font data copied to the same offsets
FONT_TABLE = 0x80b00000
FONT_DATA = 0x80b00100
HEAP = 0x80c00000
ENVSTR = 0x80a00800
W = '/work/'      # the container's view of the workspace

def se(a):
    a &= 0xFFFFFFFF
    return a | 0xFFFFFFFF00000000 if a & 0x80000000 else a

def phys(a):
    return a & 0x1FFFFFFF

def load_stock(path):
    """The stock segment at run-time addresses: its three chunks sit 0, 8 and 0x10 bytes later in the file."""
    seg = open(path, 'rb').read()
    flat = bytearray(0x60000)
    for lo, hi, shift in ((0x81000000, 0x81048e70, 0), (0x81048e70, 0x81054100, 8), (0x81054100, 0x8105ffe0, 0x10)):
        flat[lo - 0x81000000:hi - 0x81000000] = seg[lo - 0x81000000 + shift:hi - 0x81000000 + shift]
    return bytes(flat)

FW = load_stock(W + 'firmware.bin')

# font data copied into scratch memory, pointers into it rebased
FONT_SRC_LO = 0x8105b970
FONT_SRC_HI = 0x8105ed04
LOGO_SRC = 0x8105ed04
LOGO_LEN = 1095

def fw_bytes(a, n):
    return FW[a - 0x81000000:a - 0x81000000 + n]

def fw_word(a):
    return struct.unpack('>I', fw_bytes(a, 4))[0]

def elf_symbols(path):
    d = open(path, 'rb').read()
    shoff, = struct.unpack('>I', d[0x20:0x24])
    shentsize, shnum, shstrndx = struct.unpack('>HHH', d[0x2e:0x34])
    secs = []
    for i in range(shnum):
        o = shoff + i * shentsize
        name, typ, flags, addr, off, size, link, info, align, entsize = struct.unpack('>IIIIIIIIII', d[o:o + 40])
        secs.append(dict(name=name, typ=typ, flags=flags, addr=addr, off=off, size=size, link=link, entsize=entsize))
    syms = {}
    for s in secs:
        if s['typ'] == 2:
            strtab = secs[s['link']]
            for i in range(s['size'] // 16):
                o = s['off'] + i * 16
                nm, val, sz, info, other, shndx = struct.unpack('>IIIBBH', d[o:o + 16])
                e = strtab['off'] + nm
                name = d[e:d.index(b'\0', e)].decode()
                syms[name] = val
    return d, secs, syms

def demangle(sym):
    """The identifiers of a v0 path, without the crate hash; None for generic instances."""
    if not sym.startswith('_RNv'):
        return None
    m = re.search(r'C[0-9A-Za-z]*_', sym)
    rest = sym[m.end():] if m else sym
    out = []
    while rest:
        m = re.match(r'(\d+)', rest)
        if not m:
            break
        n = int(m.group(1))
        s = rest[m.end():m.end() + n]
        if len(s) != n:
            break
        out.append(s)
        rest = rest[m.end() + n:]
        if rest.startswith('C') or rest.startswith('N') or rest.startswith('B'):
            rest = re.sub(r'^[A-Za-z]+[0-9A-Za-z]*_', '', rest, count=1) if rest[0] != 'N' else rest[1:]
    return out

class Hook:
    pass

class Mach:
    def __init__(self, kind, elf=None):
        self.kind = kind
        self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        self.mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
        self.mu.mem_map(0, RAM)
        self.log = []
        self.heap = HEAP
        self.byname = {}
        self.statics = {}
        self.hooked = {}
        self.env = {}
        self.keys = []
        self.reads = []
        self.ioctls = []
        if kind == 'stock':
            self.mu.mem_write(phys(0x81000000), FW)
            self.statics = dict(list=0x81072140, dev=0x81072148, ops=0x8107214c, handle=0x81072150, labx=0x81072154, laby=0x81072158,
                                flags=0x8107215c, running=0x81054260)
            self.addr = lambda stock, name=None: stock
        else:
            d, secs, syms = elf
            for s in secs:
                if s['flags'] & 2 and s['typ'] in (1,) and s['addr'] >= 0x81000000 and s['addr'] < 0x81070000:
                    self.mu.mem_write(phys(s['addr']), d[s['off']:s['off'] + s['size']])
            self.syms = {}
            for n, v in syms.items():
                p = demangle(n)
                if p and p[0] == 'firmware':
                    self.syms['::'.join(p[1:])] = v
                    self.syms.setdefault(p[-1], v)
            S = self.syms
            self.statics = dict(list=S['gui_toolkit::widgets::LIST'], dev=S['console_open::CONSOLE_DISPLAY'] if 'console_open::CONSOLE_DISPLAY' in S else S['CONSOLE_DISPLAY'],
                                ops=S['gui_toolkit::device::target::OPS'], handle=S['gui_toolkit::device::target::HANDLE'],
                                labx=S['gui_toolkit::text::target::LABEL_X'], laby=S['gui_toolkit::text::target::LABEL_Y'],
                                flags=S['menu_loop::CONSOLE_MENU_MODE'], running=S.get('start::RUNNING'))
        self.mu.mem_write(phys(SENT), bytes(8))
        # device record, ops table with stubs, fonts, logo
        self.setup_device()
        self.install_hooks()

    # -- memory helpers
    def w32(self, a, v):
        self.mu.mem_write(phys(a), struct.pack('>I', v & 0xFFFFFFFF))

    def r32(self, a):
        return struct.unpack('>I', bytes(self.mu.mem_read(phys(a), 4)))[0]

    def rs32(self, a):
        v = self.r32(a)
        return v - (1 << 32) if v & 0x80000000 else v

    def r16(self, a):
        return struct.unpack('>H', bytes(self.mu.mem_read(phys(a), 2)))[0]

    def r8(self, a):
        return bytes(self.mu.mem_read(phys(a), 1))[0]

    def wb(self, a, b):
        self.mu.mem_write(phys(a), bytes(b))

    def rb(self, a, n):
        return bytes(self.mu.mem_read(phys(a), n))

    def cstr(self, s):
        a = self.heap_alloc_raw(len(s) + 1)
        self.wb(a, s + b'\0')
        return a

    scratch_next = SCRATCH + 0x10000

    def heap_alloc_raw(self, n):
        a = Mach.scratch_next
        Mach.scratch_next = (a + n + 7) & ~7
        return a

    def setup_device(self):
        fonts = []
        # font table: 4 records {bitmaps, entries, height, descent}; stock values from the stock table builder
        recs = [(0x8105b970, 0x8105ca0c, 17, 4), (0x8105cffc, 0x8105d054, 20, 4), (0x8105d08c, 0x8105dfec, 23, 5), (0x8105e2e4, 0x8105ea08, 14, 3)]
        self.wb(FONT_DATA, fw_bytes(FONT_SRC_LO, FONT_SRC_HI - FONT_SRC_LO))
        def rb(a):
            return a - FONT_SRC_LO + FONT_DATA
        for i, (bm, ent, h, dsc) in enumerate(recs):
            self.w32(FONT_TABLE + 12 * i, rb(bm))
            self.w32(FONT_TABLE + 12 * i + 4, rb(ent))
            self.wb(FONT_TABLE + 12 * i + 8, struct.pack('>HH', h, dsc))
        logo = FONT_DATA + (FONT_SRC_HI - FONT_SRC_LO)
        self.wb(logo, fw_bytes(LOGO_SRC, LOGO_LEN))
        self.logo = logo
        self.w32(DEV + 0, OPS)
        self.w32(DEV + 4, 0x4242)
        self.w32(DEV + 8, FONT_TABLE)
        self.w32(DEV + 0x1c, 494)
        self.w32(DEV + 0x20, 237)
        self.w32(DEV + 0x24, logo)
        self.w32(DEV + 0x28, 1280)
        self.w32(DEV + 0x2c, 1024)
        self.wb(DEV + 0x58, bytes([3]))
        for i in range(10):
            self.w32(OPS + 4 * i, STUBS + 16 * i)
            self.wb(STUBS + 16 * i, struct.pack('>II', 0x03e00008, 0))

    # -- hooks
    def install_hooks(self):
        names = ['op0', 'colour', 'cmap', 'fill', 'op4', 'move', 'blit', 'op7', 'op8', 'cursor']
        for i, n in enumerate(names):
            self.hook(STUBS + 16 * i, lambda m, n=n: self.on_op(n))
        def patch(a):
            self.wb(a, struct.pack('>II', 0x03e00008, 0))
        table = {
            'malloc': (0x8103b1e4, 'malloc_heap::alloc'),
            'free': (0x8103b484, 'malloc_heap::free'),
            'getenv': (0x81040850, 'env_core::getenv'),
            'ioctl': (0x81016ebc, 'arcs_io::device_ioctl'),
            'status': (0x8100f3d0, 'arcs_io::GetReadStatus'),
            'getchar': (0x81043720, 'arcs_io::read'),
            'printf': (0x8104584c, 'libc_stdio::console::printf_with_newline_handling'),
            'cen_on': (0x810458f0, 'libc_stdio::console::set_center_mode_on'),
            'cen_off': (0x81045900, 'libc_stdio::console::set_center_mode_off'),
            'gmenu': (0x810463b0, 'menu_loop::graphical_menu_enabled'),
            'panic': (0x8103a76c, 'panic_libsc_misc::panic'),
        }
        for n, (sa, mn) in table.items():
            a = sa if self.kind == 'stock' else self.syms.get(mn)
            if a is None:
                continue
            a = se(a) & 0xFFFFFFFF
            patch(a)
            self.hook(a, lambda m, n=n: self.on_call(n))

    def hook(self, addr, fn):
        self.mu.hook_add(UC_HOOK_CODE, lambda uc, a, sz, ud: fn(self), begin=se(addr), end=se(addr))

    def arg(self, i):
        regs = [mc.UC_MIPS_REG_4, mc.UC_MIPS_REG_5, mc.UC_MIPS_REG_6, mc.UC_MIPS_REG_7]
        if i < 4:
            return self.mu.reg_read(regs[i]) & 0xFFFFFFFF
        sp = self.mu.reg_read(mc.UC_MIPS_REG_29) & 0xFFFFFFFF
        return self.r32(sp + 16 + 4 * (i - 4))

    def setv0(self, v):
        self.mu.reg_write(mc.UC_MIPS_REG_2, se(v & 0xFFFFFFFF))

    def on_op(self, name):
        a = [self.arg(i) for i in range(5)]
        if name == 'colour':
            self.log.append(('colour', a[1]))
        elif name == 'fill':
            self.log.append(('fill', a[1], a[2], a[3], a[4]))
        elif name == 'move':
            self.log.append(('move', a[1], a[2]))
        elif name == 'cursor':
            self.log.append(('cursor', a[1], a[2]))
        elif name == 'blit':
            p = a[1]
            data, w, h, x, y, adv, res, stride = struct.unpack('>IHHhhHHH', self.rb(p, 16 + 2))
            body = self.rb(data, stride * 2 * h) if stride * h < 4096 else b'?'
            self.log.append(('blit', w, h, x, y, adv, res, stride, body.hex()))
        else:
            self.log.append((name,) + tuple(a))

    def on_call(self, name):
        a = [self.arg(i) for i in range(5)]
        if name == 'malloc':
            n = a[0]
            p = (self.heap + 15) & ~15
            self.heap = p + max(n, 1)
            self.log.append(('malloc', n))
            self.setv0(p)
        elif name == 'free':
            self.log.append(('free', a[0]))
        elif name == 'getenv':
            nm = self.cstr_at(a[0])
            v = self.env.get(nm)
            self.log.append(('getenv', nm))
            self.setv0(0 if v is None else self.cstr(v))
        elif name == 'ioctl':
            self.log.append(('ioctl', a[0], a[1], a[2]))
            self.setv0(0)
        elif name == 'status':
            self.log.append(('status', a[0]))
            self.setv0(0 if self.reads else 3)
        elif name == 'getchar':
            c = self.reads.pop(0) if self.reads else 0x1b
            self.log.append(('getchar', c))
            if self.kind == 'stock':
                self.setv0(c)
            else:
                self.wb(a[1], bytes([c]))
                self.w32(a[3], 1)
                self.setv0(0)
        elif name == 'printf':
            self.log.append(('printf', self.cstr_at(a[0])))
        elif name in ('cen_on', 'cen_off'):
            pass
        elif name == 'gmenu':
            self.setv0(self.flag_gmenu)
        elif name == 'panic':
            self.log.append(('panic', self.cstr_at(a[0])))
            self.setv0(0)

    flag_gmenu = 1

    @property
    def flag_isdisp(self):
        return self.r8(DEV + 0x58) == 3

    @flag_isdisp.setter
    def flag_isdisp(self, v):
        self.wb(DEV + 0x58, bytes([3 if v else 1]))

    def cstr_at(self, a):
        out = b''
        while True:
            c = self.rb(a + len(out), 1)
            if c == b'\0':
                return out
            out += c

    # -- calling
    def sym(self, name):
        if self.kind == 'stock':
            m = re.search(r'([0-9a-f]{6})$', name)
            return 0x81000000 + int(m.group(1), 16) if m and name.startswith(('gui_toolkit_fn_', 'unlisted')) else STOCK_NAMES[name]
        return self.syms[MINE_NAMES.get(name, name)]

    def call(self, name, *args):
        addr = self.sym(name) if isinstance(name, str) else name
        regs = [mc.UC_MIPS_REG_4, mc.UC_MIPS_REG_5, mc.UC_MIPS_REG_6, mc.UC_MIPS_REG_7]
        sp = STACK - 0x200
        for i, a in enumerate(args):
            if i < 4:
                self.mu.reg_write(regs[i], se(a))
            else:
                self.w32(sp + 16 + 4 * (i - 4), a)
        self.mu.reg_write(mc.UC_MIPS_REG_29, se(sp))
        self.mu.reg_write(mc.UC_MIPS_REG_31, se(SENT))
        try:
            self.mu.emu_start(se(addr), se(SENT), count=2000000)
        except Exception as e:
            pc = self.mu.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF
            raise RuntimeError('%s in %s at pc %#x ra %#x' % (e, name, pc, self.mu.reg_read(mc.UC_MIPS_REG_31) & 0xFFFFFFFF))
        return self.mu.reg_read(mc.UC_MIPS_REG_2) & 0xFFFFFFFF

    def init_device(self):
        self.env = {b'sgilogo': b'y'}
        if self.statics['running']: self.w32(self.statics['running'], 1)
        return self.call('gui_toolkit_fn_03caa0', DEV)

    # window dump: kind/flags/rect/state of every window on the list, plus kind-specific scalars
    def windows(self):
        head = self.statics['list']
        out = []
        w = self.r32(head)
        n = 0
        while w != head and n < 64:
            kind = self.r16(w + 0xc)
            rec = dict(kind=kind, flags=self.r16(w + 0xe), rect=tuple(self.rs32(w + o) for o in (0x10, 0x14, 0x18, 0x1c)),
                       state=self.r32(w + 0x20), handler=self.r32(w + 0x24) != 0, parent=self.r32(w + 8) != 0)
            if kind == 0:
                rec['arg'] = self.r32(w + 0x2c)
                rec['colour'] = self.r32(w + 0x38)
                rec['picture'] = self.r32(w + 0x30)
                rec['caption'] = self.cstr_at(self.r32(w + 0x34)) if self.r32(w + 0x34) else None
            elif kind == 2:
                rec.update(field=self.r32(w + 0x28) != 0, btn=tuple(self.r32(w + 0x2c + 4 * i) != 0 for i in range(3)),
                           text=self.cstr_at(self.r32(w + 0x44)), dkind=self.r32(w + 0x48), dflags=self.r32(w + 0x4c),
                           result=self.r32(w + 0x50), centre=self.r32(w + 0x54), th=self.r32(w + 0x58))
            elif kind == 3:
                rec.update(buf=self.cstr_at(self.r32(w + 0x28)) if self.r32(w + 0x28) else None, size=self.r32(w + 0x2c), style=self.r32(w + 0x30),
                           caret=self.rs32(w + 0x34), length=self.r32(w + 0x38), scroll=self.rs32(w + 0x3c))
            elif kind == 1:
                rec.update(text=self.cstr_at(self.r32(w + 0x2c)), style=self.r16(w + 0x2a), colour=self.r16(w + 0x28))
            out.append(rec)
            w = self.r32(w)
            n += 1
        return out

# names of non-map functions
STOCK_NAMES = {
    'button_handler': 0x8103d510, 'draw_button': 0x8103d798, 'dialog_handler': 0x8103bbe8, 'draw_dialog': 0x8103c068,
    'dialog_button_pressed': 0x8103bd9c, 'panel_handler': 0x8103c6c0, 'label_handler': 0x8103ed94, 'draw_label': 0x8103eec4,
    'field_handler': 0x81041060, 'draw_field': 0x81041830, 'overlaps': 0x8103d040, 'segment_hits': 0x8103cf3c, 'contains': 0x8103cff0,
    'set_button_colour': 0x8103d684, 'suppress_logo': 0x8103cbb4, 'free_all_windows': 0x8103cc24, 'link_window': 0x8103cce0,
    'error': 0x8103d108, 'field_height': 0x810410c8, 'handle_pointer': 0x8103d148, 'draw_text': 0x8103efe8,
}
MINE_NAMES = {
    'gui_toolkit_fn_03efc4': 'gui_toolkit::text::target::line_height',
    'button_handler': 'gui_toolkit::widgets::button_handler', 'draw_button': 'gui_toolkit::widgets::draw_button',
    'dialog_handler': 'gui_toolkit::widgets::dialog_handler', 'draw_dialog': 'gui_toolkit::widgets::draw_dialog',
    'dialog_button_pressed': 'gui_toolkit::widgets::dialog_button_pressed', 'panel_handler': 'gui_toolkit::widgets::panel_handler',
    'label_handler': 'gui_toolkit::text::target::label_handler', 'draw_label': 'gui_toolkit::text::target::draw_label',
    'field_handler': 'gui_toolkit::field::field_handler', 'draw_field': 'gui_toolkit::field::draw_field',
    'overlaps': 'gui_toolkit::widgets::overlaps', 'segment_hits': 'gui_toolkit::widgets::segment_hits',
    'contains': 'gui_toolkit::widgets::contains', 'set_button_colour': 'gui_toolkit::widgets::set_button_colour',
    'suppress_logo': 'gui_toolkit::screen::suppress_logo', 'free_all_windows': 'gui_toolkit::widgets::free_all_windows',
    'link_window': 'gui_toolkit::widgets::link_window', 'error': 'gui_toolkit::widgets::error',
    'field_height': 'gui_toolkit::field::field_height', 'handle_pointer': 'gui_toolkit::widgets::gui_toolkit_fn_03d148',
    'draw_text': 'gui_toolkit::text::target::gui_toolkit_fn_03efe8',
}

# ---------------------------------------------------------------- scenarios
SCEN = {}

def scenario(f):
    SCEN[f.__name__] = f
    return f

def sample_strings(m):
    return {s: m.cstr(s) for s in [b'Hello', b'Run Diagnostics', b'Two\nlines\n\n\nthree', b'', b'\x01\x02 box', b'caf\xe9 \x80\xf0']}

@scenario
def init(m):
    m.init_device()
    return [m.call('gui_toolkit_fn_03cb9c'), m.call('gui_toolkit_fn_03d4e4'), m.call('gui_toolkit_fn_03d4f4')]

@scenario
def gradient(m):
    m.init_device()
    m.call('gui_toolkit_fn_0461a0', DEV, 0, 0, 1279, 1023)
    m.call('gui_toolkit_fn_0461a0', DEV, 10, 100, 200, 130)
    return []

@scenario
def glyphs(m):
    m.init_device()
    r = []
    for style in range(4):
        for c in list(range(0, 8)) + list(range(0x1f, 0x7f)) + [0x80, 0x90, 0xa0, 0xe9, 0xff]:
            r.append(m.call('gui_toolkit_fn_04629c', DEV, c, style))
    return r

@scenario
def textfns(m):
    m.init_device()
    S = sample_strings(m)
    r = []
    out = heap_scratch(m, 2)
    for s, a in S.items():
        for style in (0, 2, 3):
            r.append(m.call('gui_toolkit_fn_03ef3c', a, style))
            m.call('gui_toolkit_fn_03f0e8', a, out, out + 4, style)
            r.append((m.rs32(out), m.rs32(out + 4)))
            m.call('gui_toolkit_fn_03efe8', a, style)
            m.call('gui_toolkit_fn_03f054', a, style, 40)
            m.call('gui_toolkit_fn_03f1e8', a, 50, 400, 0, style)
            m.call('gui_toolkit_fn_03f1e8', a, 50, 400, 300, style)
    for style in range(4):
        r.append(m.call('gui_toolkit_fn_03efc4', style))
    m.call('gui_toolkit_fn_03dc90', FONT_DATA + 0x100, 14, 12)
    m.call('gui_toolkit_fn_03dc90', FONT_DATA + 0x100, 31, 5)
    return r

def heap_scratch(m, n):
    return m.heap_alloc_raw(4 * n)

@scenario
def welcome(m):
    m.init_device()
    r = []
    m.call('gui_toolkit_fn_048a10')
    m.w32(DEV + 0x1c, 700)      # large logo layouts
    m.w32(DEV + 0x20, 237 | (1 << 30))
    m.call('gui_toolkit_fn_048a10')
    m.w32(DEV + 0x20, 237 | (1 << 29))
    m.call('gui_toolkit_fn_048a10')
    m.w32(DEV + 0x20, 237)
    m.call('gui_toolkit_fn_048a10')
    m.w32(DEV + 0x1c, 494)
    m.w32(DEV + 0x28, 1024)
    m.call('gui_toolkit_fn_048a10')
    m.call('gui_toolkit_fn_0488d8')
    m.call('gui_toolkit_fn_048780', m.logo, 40, 30)
    r.append(m.call('gui_toolkit_fn_04887c', m.logo) - m.logo)
    m.call('suppress_logo')
    m.call('gui_toolkit_fn_048a10')
    return r

@scenario
def buttons(m):
    m.init_device()
    S = sample_strings(m)
    r = []
    b1 = m.call('gui_toolkit_fn_03d580', 150, 129, 50, 50)
    m.call('gui_toolkit_fn_03d67c', b1, 0x81057498)
    m.call('gui_toolkit_fn_03d78c', b1, STUBS + 16 * 8, 7)
    b2 = m.call('gui_toolkit_fn_03d580', 300, 129, 75, 28)
    m.call('gui_toolkit_fn_03d61c', b2, S[b'Hello'])
    b3 = m.call('gui_toolkit_fn_03d580', 400, 129, 75, 28)
    m.call('gui_toolkit_fn_03d61c', b3, S[b'Run Diagnostics'])
    m.call('gui_toolkit_fn_03d68c', b3, 0)
    b4 = m.call('gui_toolkit_fn_03d580', 500, 129, 75, 28)
    m.call('gui_toolkit_fn_03d61c', b4, S[b'Hello'])
    m.call('gui_toolkit_fn_03d68c', b4, 1)
    m.call('gui_toolkit_fn_03d71c', b4, 1)
    b5 = m.call('gui_toolkit_fn_03d580', 600, 129, 75, 28)
    m.call('gui_toolkit_fn_03d61c', b5, S[b'Hello'])
    m.call('gui_toolkit_fn_03d760', b5, 1)
    m.call('set_button_colour', b5, 0x30)
    m.log.append(('--draw-all',))
    m.call('gui_toolkit_fn_03d48c')
    for st in (1, 3, 2):
        m.w32(b2 + 0x20, st)
        m.call('gui_toolkit_fn_03d464', b2)
    m.call('gui_toolkit_fn_03d71c', b4, 0)
    m.call('gui_toolkit_fn_03d760', b5, 0)
    m.call('gui_toolkit_fn_03d464', b4)
    m.call('gui_toolkit_fn_03ce0c', b2, 320, 200)
    m.call('gui_toolkit_fn_03cec4', b3, b2)
    m.call('gui_toolkit_fn_03cf2c', b1)
    m.call('gui_toolkit_fn_03cd04', b1)
    m.call('gui_toolkit_fn_03cc80')
    return r

@scenario
def pointer(m):
    m.init_device()
    S = sample_strings(m)
    b1 = m.call('gui_toolkit_fn_03d580', 100, 100, 60, 30)
    b2 = m.call('gui_toolkit_fn_03d580', 200, 100, 60, 30)
    m.call('gui_toolkit_fn_03d78c', b2, STUBS + 16 * 8, 9)
    m.call('gui_toolkit_fn_03d61c', b1, S[b'Hello'])
    m.call('gui_toolkit_fn_03d61c', b2, S[b'Hello'])
    m.w32(DEV + 0xc, 0)
    m.w32(DEV + 0x10, 0)
    seq = [(120, 100, 7), (0, 0, 7), (50, -900, 6), (0, 0, 7), (0, 0, 6), (100, 0, 6), (0, 0, 7), (0, 0, 3), (-50, 0, 7), (5000, 5000, 7), (-9000, -9000, 7)]
    r = []
    for dx, dy, b in seq:
        m.call('gui_toolkit_fn_03d148', dx & 0xFFFFFFFF, dy & 0xFFFFFFFF, b)
        r.append((m.rs32(DEV + 0xc), m.rs32(DEV + 0x10), m.r32(DEV + 0x14), [w['state'] for w in m.windows()]))
    return r

@scenario
def dialogs(m):
    m.init_device()
    S = sample_strings(m)
    lst = m.heap_alloc_raw(40)
    for i, v in enumerate([4, 1000, 3, 0x3e9, 0xFFFFFFFF]):
        m.w32(lst + 4 * i, v)
    r = []
    d = m.call('gui_toolkit_fn_03b780', S[b'Run Diagnostics'], lst, 1, 0)
    r.append(len(m.windows()))
    m.call('gui_toolkit_fn_03d464', d)
    d2 = m.call('gui_toolkit_fn_03bec8', S[b'Two\nlines\n\n\nthree'], 3, 1)
    for k in (0, 1, 3):
        m.call('gui_toolkit_fn_03bde0', d2, k)
    m.call('gui_toolkit_fn_03bde0', d2, 2)
    m.call('gui_toolkit_fn_03d464', d2)
    for n in range(4):
        r.append(m.call('gui_toolkit_fn_03bc94', d2, n))
    m.call('gui_toolkit_fn_03c500', d2, 7, 5)
    m.call('gui_toolkit_fn_03c500', d2, 0xFFFFFFFB, 0xFFFFFFFD)
    f = m.call('gui_toolkit_fn_03c5fc', d, 20, 0)
    m.call('gui_toolkit_fn_03d464', d)
    p = m.call('gui_toolkit_fn_03c70c', 300, 200)
    m.call('gui_toolkit_fn_03d464', p)
    m.call('gui_toolkit_fn_03c7a8', p)
    m.call('gui_toolkit_fn_03c818', p)
    m.call('gui_toolkit_fn_03c2d0', 10, 10, 50, 40, 0)
    m.call('gui_toolkit_fn_03c2d0', 10, 10, 50, 40, 0x1a)
    m.call('gui_toolkit_fn_03cd04', p)
    m.call('gui_toolkit_fn_03cc80')
    # dialog graphical through the flags: text mode off
    m.flag_isdisp = 0
    m.flag_gmenu = 0
    r.append(m.call('gui_toolkit_fn_03b780', S[b'Hello'], lst, 1, 1))
    r.append(m.call('gui_toolkit_fn_03b780', S[b'Hello'], lst, 1, 0))
    m.reads = [0x41]
    r.append(m.call('gui_toolkit_fn_03b780', S[b'Hello'], lst, 1, 0))
    m.flag_isdisp = 1
    m.flag_gmenu = 1
    return r

@scenario
def runs(m):
    m.init_device()
    S = sample_strings(m)
    lst = m.heap_alloc_raw(40)
    for i, v in enumerate([4, 1000, 3, 0x3e9, 0xFFFFFFFF]):
        m.w32(lst + 4 * i, v)
    r = []
    m.reads = [0x1b]
    r.append(m.call('gui_toolkit_fn_03ba24', S[b'Hello'], 0, lst, 1, 0))
    m.reads = [0x41]
    par = m.call('gui_toolkit_fn_03c70c', 600, 400)
    r.append(m.call('gui_toolkit_fn_03ba24', S[b'Hello'], par, lst, 1, 0))
    m.reads = [0x41]
    r.append(m.call('gui_toolkit_fn_03bac8', S[b'Hello'], lst, 1, 0))
    buf = m.heap_alloc_raw(64)
    m.reads = [ord('a'), ord('b'), 8, ord('c'), 13]
    r.append(m.call('gui_toolkit_fn_03bb04', S[b'Hello'], par, S[b'Run Diagnostics'], buf, 20))
    r.append(m.cstr_at(buf))
    return r

@scenario
def fields(m):
    m.init_device()
    S = sample_strings(m)
    r = []
    buf = m.heap_alloc_raw(64)
    for style in (0, 1, 3):
        f = m.call('gui_toolkit_fn_04110c', 100, 100, 200, style)
        m.call('gui_toolkit_fn_0411c4', f, buf, 20)
        m.call('gui_toolkit_fn_0411e8', f, S[b'Hello'])
        m.call('gui_toolkit_fn_03d464', f)
        for c in [ord(x) for x in 'abcdefghijklmnopqrstuvwxyz'] + [8, 0x7f, 0x15, ord('Z'), 0x1, 10]:
            r.append(m.call('gui_toolkit_fn_041568', f, c))
        r.append(m.call('field_height', f))
        m.call('gui_toolkit_fn_0411e8', f, S[b'Two\nlines\n\n\nthree'])
        m.call('gui_toolkit_fn_03d464', f)
        m.call('gui_toolkit_fn_03cd04', f)
    return r

@scenario
def labels(m):
    m.init_device()
    S = sample_strings(m)
    m.call('gui_toolkit_fn_03ed80', 210, 164)
    l1 = m.call('gui_toolkit_fn_03edf0', S[b'Run Diagnostics'], 2)
    l2 = m.call('gui_toolkit_fn_03edf0', S[b'Two\nlines\n\n\nthree'], 3)
    m.call('gui_toolkit_fn_03d48c')
    m.call('gui_toolkit_fn_03cd04', l1)
    m.call('gui_toolkit_fn_03cc80')
    return []

@scenario
def hit(m):
    m.init_device()
    b = m.call('gui_toolkit_fn_03d580', 100, 100, 60, 30)
    r = []
    for args in [(100, 120, 130, 120), (50, 120, 90, 120), (50, 120, 100, 120), (140, 90, 140, 200), (200, 90, 200, 200), (100, 140, 160, 140), (110, 110, 110, 110)]:
        r.append(m.call('segment_hits', b, *args))
    for pt in [(110, 110), (99, 110), (160, 130), (161, 130), (110, 131)]:
        r.append(m.call('contains', b, *pt))
    for rc in [(90, 90, 170, 140), (0, 0, 10, 10), (110, 110, 120, 120), (50, 90, 99, 200), (159, 100, 300, 100)]:
        r.append(m.call('overlaps', b, *rc))
    return r

def norm_log(log):
    out = []
    for e in log:
        out.append(e)
    return out

def run(name):
    elf = elf_symbols(W + 'firmware.elf')
    res = []
    for kind in ('stock', 'mine'):
        Mach.scratch_next = SCRATCH + 0x10000
        m = Mach(kind, elf if kind == 'mine' else None)
        try:
            ret = SCEN[name](m)
            err = None
        except Exception as e:
            ret, err = None, repr(e)
        res.append((m, ret, err, m.windows() if err is None else None))
    (ms, rs, es, ws), (mm, rm, em, wm) = res
    ok = True
    if es or em:
        print(name, 'ERROR stock:', es, 'mine:', em)
        ok = False
    if rs != rm:
        print(name, 'RETURN differs:', rs, rm)
        ok = False
    if ws != wm:
        print(name, 'WINDOWS differ:')
        for a, b in zip(ws or [], wm or []):
            if a != b:
                print('  stock', a)
                print('  mine ', b)
        print('  counts', len(ws or []), len(wm or []))
        ok = False
    a, b = ms.log, mm.log
    if a != b:
        ok = False
        i = next((i for i in range(min(len(a), len(b))) if a[i] != b[i]), min(len(a), len(b)))
        print(name, 'LOG differs at', i, 'of', len(a), len(b))
        print('  stock', a[max(0, i - 3):i + 3])
        print('  mine ', b[max(0, i - 3):i + 3])
    if ok:
        print(name, 'OK', len(a), 'device/hook events')
    return ok

ICONS = [0x81057498, 0x810578a0, 0x81057bd4, 0x81057f70, 0x81058320, 0x81058630, 0x81057234, 0x81056520, 0x81055e54, 0x81056a54]

@scenario
def icons(m):
    m.init_device()
    for i, ic in enumerate(ICONS):
        b = m.call('gui_toolkit_fn_03d580', 100 + 100 * i, 300, 80, 80)
        m.call('gui_toolkit_fn_03d67c', b, ic)
    m.call('gui_toolkit_fn_03d48c')
    return []

@scenario
def dialog_kinds(m):
    m.init_device()
    S = sample_strings(m)
    for kind in range(5):
        for flags in (0, 1, 2, 3):
            d = m.call('gui_toolkit_fn_03bec8', S[b'Two\nlines\n\n\nthree'], kind, flags)
            m.call('gui_toolkit_fn_03bde0', d, 4)
            m.call('gui_toolkit_fn_03d464', d)
            m.call('gui_toolkit_fn_03cd04', d)
    return []

@scenario
def click(m):
    m.init_device()
    S = sample_strings(m)
    lst = m.heap_alloc_raw(40)
    for i, v in enumerate([4, 1000, 3, 0x3e9, 0xFFFFFFFF]):
        m.w32(lst + 4 * i, v)
    d = m.call('gui_toolkit_fn_03b780', S[b'Hello'], lst, 1, 0)
    m.call('gui_toolkit_fn_03d464', d)
    wins = m.windows()
    # press and release on the second button
    b = [w for w in wins if w['kind'] == 0][0]
    x = (b['rect'][0] + b['rect'][2]) // 2
    y = 1024 - (b['rect'][1] + b['rect'][3]) // 2
    m.w32(DEV + 0xc, x)
    m.w32(DEV + 0x10, y)
    m.w32(DEV + 0x14, 7)
    m.call('gui_toolkit_fn_03d148', 1, 0xFFFFFFFF, 7)
    m.call('gui_toolkit_fn_03d148', 0, 0, 3)
    m.call('gui_toolkit_fn_03d148', 0, 0, 7)
    r = [m.call('gui_toolkit_fn_03b954', d)]
    r.append(len(m.windows()))
    return r

@scenario
def initvec(m):
    # private vector entry builds the device; the hook receives pointer events
    m.env = {b'sgilogo': b'y'}
    code = 0x80a02000
    hi, lo = DEV >> 16, DEV & 0xffff
    m.wb(code, struct.pack('>IIII', 0x3c020000 | hi, 0x34420000 | lo, 0x03e00008, 0))
    tab = 0x80a02100
    m.w32(tab + 0x20, code)
    m.w32(0xa0001028, tab)
    m.call('gui_toolkit_fn_03caa0', 0)
    S = sample_strings(m)
    b = m.call('gui_toolkit_fn_03d580', 100, 100, 60, 30)
    m.call('gui_toolkit_fn_03cbd0', 12, 34)
    r = [m.r32(DEV + 0x18) != 0]
    m.w32(DEV + 0x18, STUBS + 16 * 7)
    m.call('gui_toolkit_fn_03cbd0', 12, 34)
    return r


def events(log):
    out = []
    for e in log:
        if e[0] == 'colour':
            out.append('c %d' % e[1])
        elif e[0] == 'fill':
            out.append('f %d %d %d %d' % tuple(x - (1 << 32) if x & 0x80000000 else x for x in e[1:5]))
        elif e[0] == 'move':
            out.append('m %d %d' % tuple(x - (1 << 32) if x & 0x80000000 else x for x in e[1:3]))
    return out

def fake_window(m, kind, flags, state, rect):
    w = m.heap_alloc_raw(0x60)
    m.wb(w, bytes(0x60))
    m.wb(w + 0xc, struct.pack('>HH', kind, flags))
    for i, v in enumerate(rect):
        m.w32(w + 0x10 + 4 * i, v & 0xFFFFFFFF)
    m.w32(w + 0x20, state)
    return w

def fixtures():
    """The stock routines' drawing sequences, for the host tests (tests/gui_stock.txt)."""
    Mach.scratch_next = SCRATCH + 0x10000
    m = Mach('stock')
    m.init_device()
    lines = ['# gui toolkit drawing sequences recorded from the stock routines: name args -> events']
    def rec(name, call, *args):
        m.log.clear()
        call()
        lines.append('%s %s -> %s' % (name, ' '.join(str(a) for a in args), ';'.join(events(m.log))))
    for inner in (0, 0x1a):
        rec('ring_box', lambda: m.call('gui_toolkit_fn_03c2d0', 10, 20, 50, 60, inner), 10, 20, 50, 60, inner)
    w = fake_window(m, 4, 0, 0, (100, 200, 500, 400))
    rec('dialog_frame', lambda: m.call('gui_toolkit_fn_03c818', w), 100, 200, 500, 400)
    for flags, state in ((0xc, 0), (0xc, 1), (0xc, 2), (0xc, 3), (0x4c, 1), (0x2, 0)):
        w = fake_window(m, 0, flags, state, (100, 100, 175, 128))
        rec('button_frame', lambda: m.call('draw_button', w), 100, 100, 175, 128, flags, state)
    w = fake_window(m, 3, 0, 0, (100, 100, 300, 130))
    m.w32(w + 0x28, 0)
    rec('field_well', lambda: m.call('draw_field', w), 100, 100, 300, 130)
    rec('gradient', lambda: m.call('gui_toolkit_fn_0461a0', DEV, 0, 100, 1279, 103), 1024, 0, 100, 1279, 103)
    open(W + 'gui_stock.txt', 'w').write('\n'.join(lines) + '\n')
    print('\n'.join(l[:160] for l in lines))

if __name__ == '__main__':
    if sys.argv[1:] == ['fixtures']:
        fixtures()
        sys.exit(0)
    names = sys.argv[1:] or list(SCEN)
    bad = 0
    for n in names:
        if not run(n):
            bad += 1
    sys.exit(1 if bad else 0)


