# gdb -nx -batch -x m5kdump.py   (env: OUT run directory, PORT gdbstub port, BUGCHECK address of the kernel's bug check routine)
# Attach to a running guest, stop at the kernel's first bug check, write its code and four parameters to OUT/bugcheck.txt and let the
# guest go on, so the stop screen is drawn. At its entry the stack holds the return address, the code and parameters 1 to 4.
import gdb, os, struct

OUT, PORT, BUGCHECK = os.environ["OUT"], os.environ.get("PORT", "47811"), int(os.environ["BUGCHECK"], 0)
gdb.execute("set pagination off")
gdb.execute("set architecture i386")
gdb.execute(f"target remote 127.0.0.1:{PORT}")
gdb.Breakpoint(f"*{BUGCHECK:#x}", gdb.BP_HARDWARE_BREAKPOINT, internal=True)
open(f"{OUT}/armed", "w").write("1")
gdb.execute("continue")
esp = int(gdb.parse_and_eval("$esp").cast(gdb.lookup_type("unsigned int")))
eip = int(gdb.parse_and_eval("$eip").cast(gdb.lookup_type("unsigned int")))
if eip != BUGCHECK:
    # the guest stopped for another reason (a triple fault, a shutdown request): there are no bug check parameters to read
    open(f"{OUT}/stopped.txt", "w").write(f"{eip:08x}\n")
    gdb.execute("detach")
    raise SystemExit
args = struct.unpack("<5I", bytes(gdb.selected_inferior().read_memory(esp + 4, 20)))
open(f"{OUT}/bugcheck.txt", "w").write(" ".join(f"{a:08x}" for a in args) + "\n")
gdb.execute("detach")
