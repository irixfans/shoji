#!/bin/sh
# gdbrun.sh NAME LOGFILE  (runs inside a container with /work mounted); env EXTRA_BPS, ARM_ALL passed through
echo $$ > /work/gdb-$1.pid
export ARCLOG=/work/logs/$2
cat > /work/gdb-$1.init <<EOG
set pagination off
set confirm off
set endian little
set architecture mips:isa64
set mips abi n64
target remote /work/$1.gdb
source /work/arctrace.py
detach
quit
EOG
exec gdb-multiarch -nx -batch -x /work/gdb-$1.init > /work/logs/gdb-$1.out 2>/dev/null
