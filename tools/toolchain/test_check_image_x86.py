#!/usr/bin/env python3
"""Positive-hit proof for check-image-x86.py: builds the fixtures with clang and lld-link, and the checker must
pass the good driver and DLL and fail each broken variant with its own message. Run: python3 -I test_check_image_x86.py"""
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
CHECK = os.path.join(HERE, 'check-image-x86.py')
SRC = os.path.join(HERE, 'x86-fixture', 'fixture.c')
KE = 'ntoskrnl.exe:KeInitializeSpinLock@4'
FLAGS = '/nologo /machine:x86 /nodefaultlib /release /dynamicbase:no /nxcompat:no /tsaware:no /safeseh:no'.split()
SYS = FLAGS + '/driver /subsystem:native,4.00 /entry:DriverEntry@8 /base:0x10000 /align:0x1000'.split()
DLL = FLAGS + '/dll /subsystem:windows,4.00 /entry:DllEntryPoint@12 /export:FixAdd=_FixAdd@8'.split()
# the first bad driver variant: what it adds, the imports it needs and the checker's message
BAD = {
    'BAD_DLL': ([KE, 'kernel32.dll:GetTickCount@0'], 'imports only from the allow lists', 'kernel32.dll!GetTickCount'),
    'BAD_NAME': ([KE, 'ntoskrnl.exe:KeAcquireSpinLockRaiseToDpc@4'], 'imports only from the allow lists',
                 'KeAcquireSpinLockRaiseToDpc'),
    'BAD_SSE': ([KE], 'no SSE or x87 in the driver', None),
    'BAD_BSS': ([KE], 'no .bss', '.bss'),
}


def run(*cmd):
    return subprocess.run(cmd, capture_output=True, text=True)


def build(work, name, kind, defs, imports):
    lib = os.path.join(work, name + '-lib')
    r = run(sys.executable, '-I', os.path.join(HERE, 'mkimplib-x86.py'), lib, *imports)
    assert r.returncode == 0, r.stderr
    obj = os.path.join(work, name + '.obj')
    cflags = ['-target', 'i586-pc-windows-msvc', '-O1', '-ffreestanding', '-fno-stack-protector', '-mno-sse', '-mno-mmx']
    if 'BAD_SSE' in defs:
        cflags = ['-target', 'i586-pc-windows-msvc', '-O1', '-ffreestanding', '-msse2', '-mfpmath=sse']
    r = run('clang', *cflags, *['-D' + d for d in defs], '-c', SRC, '-o', obj)
    assert r.returncode == 0, r.stderr
    out = os.path.join(work, name + '.' + kind)
    libs = [os.path.join(lib, f) for f in sorted(os.listdir(lib))]
    r = run('lld-link', *(SYS if kind == 'sys' else DLL), '/out:' + out, obj, *libs)
    assert r.returncode == 0, r.stderr
    return out


def check(path, *args):
    r = run(sys.executable, '-I', CHECK, path, *args)
    return r.returncode, r.stdout


class CheckImageX86(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.work = cls.tmp.name

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_good_sys_passes(self):
        p = build(self.work, 'good', 'sys', [], [KE])
        rc, out = check(p, '--sys', '--allow', KE.split('@')[0], '--require', 'KeInitializeSpinLock')
        self.assertEqual(rc, 0, out)
        self.assertNotIn('FAIL', out)

    def test_good_dll_passes(self):
        p = build(self.work, 'good', 'dll', ['DLL'], ['kernel32.dll:GetTickCount@0'])
        rc, out = check(p, '--dll', '--export', 'FixAdd', '--require', 'GetTickCount')
        self.assertEqual(rc, 0, out)
        self.assertNotIn('FAIL', out)

    def bad(self, key):
        imports, msg, detail = BAD[key]
        p = build(self.work, key, 'sys', [key], imports)
        rc, out = check(p, '--sys', '--allow', 'ntoskrnl.exe:KeInitializeSpinLock')
        self.assertEqual(rc, 1, out)
        failed = [l for l in out.splitlines() if l.startswith('FAIL') and msg in l]
        self.assertEqual(len(failed), 1, out)
        self.assertTrue(all(msg in l or 'ddk40x' in l for l in out.splitlines() if l.startswith('FAIL')), out)
        if detail:
            self.assertIn(detail, failed[0])

    def test_wrong_dll(self):
        self.bad('BAD_DLL')

    def test_xp_only_name(self):
        self.bad('BAD_NAME')

    def test_sse(self):
        self.bad('BAD_SSE')

    def test_bss(self):
        self.bad('BAD_BSS')

    def test_missing_export_and_import_fail(self):
        p = build(self.work, 'good2', 'dll', ['DLL'], ['kernel32.dll:GetTickCount@0'])
        rc, out = check(p, '--dll', '--export', 'Nope', '--require', 'Nope2')
        self.assertEqual(rc, 1, out)
        self.assertEqual(len([l for l in out.splitlines() if l.startswith('FAIL')]), 2, out)

    def fake_kit(self):
        """A kit whose NTOSKRNL.LIB knows only KeInitializeSpinLock, so the name check is tested without the real kit."""
        kit = os.path.join(self.work, 'kit')
        d = os.path.join(kit, 'ddk40x', 'ddk', 'lib', 'i386', 'free')
        os.makedirs(d, exist_ok=True)
        r = run(sys.executable, '-I', os.path.join(HERE, 'mkimplib-x86.py'), d, KE)
        assert r.returncode == 0, r.stderr
        os.replace(os.path.join(d, 'ntoskrnl.lib'), os.path.join(d, 'NTOSKRNL.LIB'))
        return kit

    def test_kit_names(self):
        kit = self.fake_kit()
        p = build(self.work, 'kit', 'sys', ['BAD_NAME'], BAD['BAD_NAME'][0])
        rc, out = check(p, '--sys', '--kits', kit)
        self.assertEqual(rc, 1, out)
        self.assertIn('FAIL every import is in the ddk40x import libraries  not in the kit: ntoskrnl.exe!KeAcquireSpinLockRaiseToDpc', out)
        ok = build(self.work, 'kitok', 'sys', [], [KE])
        rc, out = check(ok, '--sys', '--kits', kit)
        self.assertEqual(rc, 0, out)
        self.assertIn('ok   every import is in the ddk40x import libraries', out)

    def test_real_kit_names(self):
        p = build(self.work, 'realkit', 'sys', ['BAD_NAME'], BAD['BAD_NAME'][0])
        rc, out = check(p, '--sys')
        if 'skipped: kits missing' in out:
            self.skipTest('ddk40x kit not present')
        self.assertEqual(rc, 1, out)
        self.assertIn('not in the kit: ntoskrnl.exe!KeAcquireSpinLockRaiseToDpc', out)
        ok = build(self.work, 'realkitok', 'sys', [], [KE])
        rc, out = check(ok, '--sys')
        self.assertEqual(rc, 0, out)


if __name__ == '__main__':
    unittest.main()
