#!/usr/bin/env python3
"""usage: hive-start.py SYSTEM_HIVE SERVICE START...   Sets the Start value of each service in
ControlSet001 of an NT SYSTEM hive, leaving its other values alone (hivexsh's setval replaces
them all). Needs python3-hivex."""
import struct
import sys

import hivex

h = hivex.Hivex(sys.argv[1], write=True)
node = h.root()
for name in ('ControlSet001', 'Services'):
    node = h.node_get_child(node, name)
for spec in sys.argv[2:]:
    svc, start = spec.split('=')
    k = h.node_get_child(node, svc)
    if k is None:
        sys.exit('no service %s' % svc)
    h.node_set_value(k, {'key': 'Start', 't': 4, 'value': struct.pack('<I', int(start))})
h.commit(None)
