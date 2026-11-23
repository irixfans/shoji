#!/bin/sh
# Sourced by build-hal.sh in /w/b: the DDK structure bindings the HAL reads, made from the kit headers.
[ -s /w/gen/ntddk.rs ] || sh /w/b/gen-bindings.sh /w/gen/ntddk.rs
mkdir -p /w/b/hal/gen && cp /w/gen/ntddk.rs /w/b/hal/gen/
