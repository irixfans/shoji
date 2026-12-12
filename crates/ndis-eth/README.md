# ndis-eth

What an NDIS 3.0 Ethernet miniport answers to query and set requests, independent of the adapter.
`query` answers an `Oid` from the adapter's counters, MAC, profile and fixed constants.
`Settings::set` keeps the packet filter, the lookahead and a multicast list of up to 32 addresses. It
reports whether the filter changed, so the receiver can follow it. The driver maps the DDK's OID
numbers and enum values in, so this crate holds none of them.

`addr` picks the station address: the registry `NetworkAddress` override if the key has one, else the
machine's own address, else a refusal with a loggable reason. It rejects zero, broadcast and
multicast addresses, and parses the PROM's `xx:xx:xx:xx:xx:xx` text. A registry value that is present
but unusable is refused, not replaced by the machine's address. One limit is NT's: `NdisReadNetworkAddress` has a
single failure status for a missing value and for one NDIS cannot parse (not hex, or the wrong length), so a miniport
cannot tell them apart and falls back to the machine's address for both; only a value NDIS parsed and returned (say, five
bytes) is refused here. `pick` is that order over a driver's
machine sources; `ioc3net`, `macenet` and `seeq8003` follow it, `bcm570x` reads the chip after its reset.

## Hardware

- IOC3 Ethernet on the Origin boards: [`crates/ioc3-eth`](../ioc3-eth) and the `ioc3net` driver.
- Seeq 8003 Ethernet on the Indy: [`crates/seeq8003`](../seeq8003) and the `seeq8003` driver.

## Sources

The packet filter bits and the OID set are NDIS 3.0, as the crate names them. The crate's comment
says the driver asserts the filter bits against the DDK's values. That check is in the driver, not
here. The IOC3 driver's sources are in the [origint notebook](../../docs/notebooks/origint.md).

`addr::first_machine` asks a driver's machine sources in order and stops at the first valid address, and
`addr::from_resource_list` reads a 6-byte device-specific block from a partial resource list, and `addr::from_registry_value` from a node's "Configuration Data" value (the list behind an interface type and bus number).

## Build and test

`tools/build host-tests`. `tests.rs` covers the counters, the address and vendor answers, the short
buffer reply, the supported list and the set requests for the filter, lookahead and multicast list.

Unsure: the vendor string, link speed and buffer sizes are per-adapter values the driver supplies.
The crate tests only the fixed values it was given.
