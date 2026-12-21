"""Every Origin 200/2000/Onyx2 answer set installs the IOC3 Ethernet from $OEM$\\NET and TCP/IP at the bench's fixed address, and never sets a station address."""
import pathlib
import re
import tomllib
import unittest

SETS = sorted(p for p in pathlib.Path(__file__).resolve().parent.parent.glob("setup*") if (p / "winnt.sif").is_file())
REPO = pathlib.Path(__file__).resolve().parents[2]


def sections(text):
    out, cur = {}, None
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith(";"):
            continue
        if line.startswith("["):
            cur = out.setdefault(line.strip("[]").lower(), {})
        else:
            k, _, v = line.partition("=")
            cur[k.strip().lower()] = v.strip()
    return out


class NetworkInstall(unittest.TestCase):
    def test_there_are_sixteen_answer_sets(self):
        self.assertEqual(len(SETS), 16, [p.name for p in SETS])

    def test_the_adapter_comes_from_the_oem_net_folder(self):
        for d in SETS:
            s = sections((d / "winnt.sif").read_text())
            adapters = s[s["network"]["installadapters"].lower()]
            self.assertEqual(adapters, {"ioc3net": "IOC3NetParams, \\$OEM$\\NET\\IOC3NET"}, d.name)
            self.assertIn("ioc3netparams", s, d.name)

    def test_tcpip_is_installed_at_the_fixed_bench_address(self):
        for d in SETS:
            s = sections((d / "winnt.sif").read_text())
            self.assertEqual(s[s["network"]["installprotocols"].lower()], {"tc": "TCParameters"}, d.name)
            self.assertEqual(s["tcparameters"], {"dhcp": "no", "ipaddress": "198.51.100.2", "subnet": "255.255.255.0", "gateway": "198.51.100.1"}, d.name)

    def test_the_addresses_pass_tcpcfg_dll_unattended_check(self):
        # tcpcfg.dll rejects an IPAddress or Gateway with a zero octet ("The IPAddress key has an invalid IP address", seen on the Origin 2000 run
        # of 2026-12-11) and a first octet outside 1..223; the subnet mask is not checked
        for d in SETS:
            t = sections((d / "winnt.sif").read_text())["tcparameters"]
            for key in ("ipaddress", "gateway"):
                octets = [int(o) for o in t[key].split(".")]
                self.assertEqual(len(octets), 4, (d.name, key))
                self.assertTrue(1 <= octets[0] < 224 and all(1 <= o < 256 for o in octets[1:]), (d.name, key, t[key]))

    def test_no_station_address_is_written(self):
        for d in SETS:
            keys = [l for l in (d / "winnt.sif").read_text().splitlines() if not l.lstrip().startswith(";")]
            self.assertNotRegex("\n".join(keys), r"(?i)NetworkAddress|NET_MAC", d.name)

    def test_the_manifest_puts_the_inf_and_the_driver_under_oem_net_and_checks_the_installed_driver(self):
        for d in SETS:
            files = {f["dest"]: f for f in tomllib.loads((d / "manifest.toml").read_text())["file"]}
            self.assertEqual(files["$OEM$/NET/IOC3NET/OEMSETUP.INF"]["source"], "drv:ioc3net/oemsetup.inf", d.name)
            sys_ = files["$OEM$/NET/IOC3NET/IOC3NET.SYS"]
            self.assertEqual(sys_["source"], "build:ioc3net.sys", d.name)
            self.assertEqual(sys_["installed"], ["D:/WINNT/system32/drivers/ioc3net.sys"], d.name)
            self.assertFalse([k for k in files if k.endswith("/IOC3NET.SYS") and "NET/" not in k], d.name)

    def test_the_answer_files_option_is_one_the_adapter_inf_offers(self):
        inf = REPO / "drivers/ioc3net/oemsetup.inf"
        if not inf.is_file():
            self.skipTest("drivers/ioc3net/oemsetup.inf is not on this branch")
        options = re.search(r"(?ims)^\[Options\]\s*\n(.*?)^\[", inf.read_text()).group(1).split()
        for d in SETS:
            s = sections((d / "winnt.sif").read_text())
            self.assertTrue(set(s[s["network"]["installadapters"].lower()]) <= set(options), d.name)


if __name__ == "__main__":
    unittest.main()
