# QEMU's round-robin vCPU loop is kicked by its RCU thread a host-time after every memory remap, which cuts a
# vCPU's slice at an arbitrary instruction. Skip those kicks (only that thread's) so slices follow the icount.
python
import gdb
class Tname(gdb.Function):
    def __init__(self):
        super().__init__("tname")
    def invoke(self):
        return gdb.selected_thread().name
Tname()
end
break rr_kick_next_cpu if $_streq($tname(), "call_rcu")
commands
silent
return
continue
end
continue
