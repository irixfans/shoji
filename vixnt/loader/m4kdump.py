# gdb -nx -batch -x m4kdump.py   (env: OUT run directory, PORT gdbstub port, KENTRY kernel entry address)
# Attach to a running guest, stop at the kernel's first instruction, tell the host (file OUT/hit) and wait for OUT/done.
# The host dumps registers and memory through its own QMP connection while the guest is stopped.
import gdb, os, time

OUT, PORT, KENTRY = os.environ["OUT"], os.environ.get("PORT", "47811"), int(os.environ["KENTRY"], 0)
gdb.execute("set pagination off")
gdb.execute("set architecture i386")
gdb.execute(f"target remote 127.0.0.1:{PORT}")
gdb.Breakpoint(f"*{KENTRY:#x}", gdb.BP_HARDWARE_BREAKPOINT, internal=True)
open(f"{OUT}/armed", "w").write("1")
gdb.execute("continue")
open(f"{OUT}/hit", "w").write("1")
while not os.path.exists(f"{OUT}/done"):
    time.sleep(0.2)
