#!/bin/sh
# usage: stamps.sh RUN   run from an origami checkout
# Looks for the probe HAL's and driver's TimeDateStamps (0x12345678, 0x23456789, set with pets.py)
# in the text-mode kernel's memory, 6 MiB to 9 MiB into KSEG0. One hit each means the image is resident.
tools/launcher gdb "$1" --batch -ex 'set endian little' -ex 'set architecture mips:isa64' \
 -ex 'echo HAL-stamp\n' -ex 'find /w 0xffffffff80600000, 0xffffffff80900000, 0x12345678' \
 -ex 'echo DRIVER-stamp\n' -ex 'find /w 0xffffffff80600000, 0xffffffff80900000, 0x23456789' 2>&1 |
  grep -E -i "stamp|^0xffff|pattern"
