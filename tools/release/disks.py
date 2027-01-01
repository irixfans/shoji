"""The installed disks of a release: `release disk` makes one by the unattended install, `release check-disk` boots it as the guide does."""
import importlib.machinery
import importlib.util
import os
import pathlib
import select
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent.parent
CHDMAN_IMAGE = "localhost/shoji-chdman"


def iris_port():
    """A port nothing listens on, chosen as run-iris.py chooses it."""
    return module(REPO / "devarc/run-iris.py", "run_iris").monitor_port()


def disk_name(version, machine):
    return f"shoji-{version}-nt4-{machine}.chd"


def find_disk(cfg, machine):
    for d in cfg["disk"]:
        if d["id"] == machine:
            return d
    raise SystemExit(f"release: no disk for {machine}; the machines are {', '.join(d['id'] for d in cfg['disk'])}")


def outside_repo(path, what):
    path = pathlib.Path(path).resolve()
    if path == REPO or REPO in path.parents:
        raise SystemExit(f"release: {what} {path} is in the repository; a disk holds Microsoft's files")
    return path


def setup_env(disk, work, nt_cd, build, base):
    """The environment `boot MACHINE-iso-setup` needs to leave a user's disk rather than a check's."""
    return {**base, "WORK": str(work), "BUILD": str(build), "NT_CD_ISO": str(nt_cd), "RELEASE_DISK": "1",
            "SETUP_DISKS": f"{work}/setup-disks", **disk.get("build_env", {})}


def chdman(mounts, *args):
    engine = os.environ.get("CONTAINER_ENGINE", str(REPO / "tools/toolchain/engine"))
    if subprocess.run([engine, "image", "exists", CHDMAN_IMAGE]).returncode:
        subprocess.run([engine, "build", "-t", CHDMAN_IMAGE, "-f", str(HERE / "Containerfile.chdman"), str(HERE)], check=True)
    cmd = [engine, "run", "--rm", "--userns=keep-id"]
    for host, guest in mounts:
        cmd += ["-v", f"{host}:{guest}"]
    subprocess.run([*cmd, CHDMAN_IMAGE, "chdman", *args], check=True)


def sha256_line(path):
    out = subprocess.run(["sha256sum", path.name], cwd=path.parent, check=True, capture_output=True, text=True).stdout
    return out


def make_disk(cfg, a):
    disk = find_disk(cfg, a.machine)
    nt_cd = pathlib.Path(a.nt_cd).resolve()
    if not nt_cd.is_file():
        raise SystemExit(f"release: {a.nt_cd} is not a file; --nt-cd names your NT 4.0 MIPS CD image")
    out, work = outside_repo(a.out, "--out"), outside_repo(a.work, "--work")
    work.mkdir(parents=True, exist_ok=True)
    out.mkdir(parents=True, exist_ok=True)
    build = pathlib.Path(a.build_dir).resolve() if a.build_dir else work / "build"
    if not a.build_dir:
        (work / "stage").mkdir(exist_ok=True)
        subprocess.run([str(REPO / "tools/bootcheck/stage-build"), str(work / "stage"), str(build)], check=True)
    check = f"{disk.get('setup', disk['id'])}-iso-setup"
    env = setup_env(disk, work, nt_cd, build, os.environ)
    env.setdefault("SECS", "7200")
    r = subprocess.run([str(REPO / "tools/bootcheck/boot"), check], env=env)
    if r.returncode:
        raise SystemExit(f"release: {check} failed with status {r.returncode}; its logs are in {work}/boot/{check}")
    media = work / "boot" / check / "media"
    name = disk_name(a.version, disk["id"])
    part = out / f"{name}.part"
    part.unlink(missing_ok=True)
    chdman([(media, "/in:ro"), (out, "/out")], "createhd", "-i", "/in/disk.raw", "-o", f"/out/{part.name}")
    chdman([(out, "/out")], "verify", "-i", f"/out/{part.name}")
    part.rename(out / name)
    line = sha256_line(out / name)
    (out / f"{name}.sha256").write_text(line)
    print(f"release: {out / name}\n{line}", end="")
    return 0


# ---- booting a disk as the guide says

def module(path, name):
    loader = importlib.machinery.SourceFileLoader(name, str(path))
    mod = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(mod)
    return mod


class Qemu:
    """QEMU's monitor, on its stdin as the guide runs it, or on a socket beside a guide command that uses stdin for the console."""
    ext = "ppm"

    def __init__(self, proc, sock=None):
        self.proc, self.sock = proc, None
        if sock:
            for _ in range(300):
                if os.path.exists(sock):
                    break
                time.sleep(0.1)
            self.sock = socket.socket(socket.AF_UNIX)
            self.sock.connect(sock)
            self.reply()

    def reply(self, secs=60):
        fd = self.sock.fileno() if self.sock else self.proc.stdout.fileno()
        got, end = b"", time.time() + secs
        while b"(qemu) " not in got and time.time() < end:
            if select.select([fd], [], [], 1)[0]:
                chunk = os.read(fd, 65536)
                if not chunk:
                    raise OSError("QEMU closed its monitor")
                got += chunk
        return got.decode(errors="replace")

    def cmd(self, line):
        data = line.encode() + b"\n"
        if self.sock:
            self.sock.sendall(data)
        else:
            self.proc.stdin.write(data)
            self.proc.stdin.flush()
        return self.reply()

    def screen(self, path):
        self.cmd(f"screendump {os.path.abspath(path)}")

    def key(self, name):
        self.cmd(f"sendkey {name}")


def desktop_steps(bc, check, out, ext):
    """Begin Logon, Ctrl+Alt+Delete, the blank password, the desktop: the check file's own crops."""
    def gate(spec):
        return "+".join(str(n) for n in spec["crop"]) + "+" + spec["sha256"]
    screens = {s["shot"]: s for s in check["screen"]}
    return "|".join([f"gate {gate(check['begin_logon'])} 1500", "key ctrl-alt-delete", f"gate {gate(screens['logon-dialog'])} 300",
                     f"shot {out}/logon-dialog.{ext}", "key ret", f"gate {gate(screens['desktop'])} 900", f"shot {out}/desktop.{ext}"])


def guide_folder(cfg, release, disk, a, folder):
    """The folder the guide has the user make: the family's firmware and the disk copied in, iris beside it for the Indy."""
    family = next(f for f in cfg["family"] if f["id"] == disk["family"])
    release.firmware_parts(family, pathlib.Path(a.firmware_dir), folder)
    name = disk_name(a.version, disk["id"])
    subprocess.run(["cp", "--sparse=always", str(a.chd), str(folder / name)], check=True)
    if disk["command"].startswith("./iris"):
        if not a.iris_dir:
            raise SystemExit("release: the Indy needs --iris-dir, what build-iris wrote")
        shutil.copy(pathlib.Path(a.iris_dir) / "iris", folder / "iris")
    return name


def check_disk(cfg, release, a):
    disk = find_disk(cfg, a.machine)
    a.chd = pathlib.Path(a.chd).resolve()
    if not a.chd.is_file():
        raise SystemExit(f"release: {a.chd} is not a file")
    out = outside_repo(a.out, "--out")
    shutil.rmtree(out, ignore_errors=True)
    folder = out / "folder"
    folder.mkdir(parents=True)
    name = guide_folder(cfg, release, disk, a, folder)
    env = dict(os.environ)
    if a.qemu:
        q = pathlib.Path(a.qemu).resolve()
        env["PATH"] = f"{q}:{q}/tools/sgi:{env['PATH']}"
    for line in disk.get("prep", []):
        subprocess.run(["bash", "-c", line], cwd=folder, env=env, check=True)
    command = disk["command"].format(chd=name).replace("\\\n", " ")
    argv = shlex.split(command)
    check_name = f"{disk['id']}-chd"
    bc = module(REPO / "tools/bootcheck/bootcheck", "bootcheck")
    check_file = REPO / f"tools/release/checks/{check_name}.toml"
    check = release.tomllib.loads(check_file.read_text())
    serial = out / "serial.log"
    d = tempfile.mkdtemp(prefix="cd-")
    iris = argv[0] == "./iris"
    ext = "png" if iris else "ppm"
    # added only to watch the run: none of these changes what the guest sees
    if iris:
        port = iris_port()
        with open(folder / "iris.toml", "a") as f:
            f.write(f'ci = true\nci_socket = "{d}/ci"\nserial_log = "{serial}"\n')
        watch = ["--monitor-port", str(port)]
    else:
        watch = ["-display", "none"]
        if "-serial" not in argv:
            logs = [out / "l1.log", serial] if "-bios flash.bin" in command else [serial]
            for log in logs:
                watch += ["-serial", f"file:{log}"]
        if "-monitor" not in argv:
            watch += ["-monitor", f"unix:{d}/mon,server=on,wait=off"]
    full = [*argv, *watch]
    (out / "command.txt").write_text(f"guide: {command}\nrun: {shlex.join(full)}\nprep: {disk.get('prep', [])}\nmonitor: {disk.get('monitor', [])}\n")
    stdout = open(serial if "-serial" in argv else out / "emulator.log", "wb") if "-monitor" not in argv else subprocess.PIPE
    p = subprocess.Popen(full, cwd=folder, env=env, stdin=subprocess.PIPE, stdout=stdout, stderr=open(out / "stderr.log", "wb"))
    ok = False
    try:
        if iris:
            run_iris = module(REPO / "devarc/run-iris.py", "run_iris")
            for _ in range(300):
                if os.path.exists(f"{d}/ci"):
                    break
                time.sleep(0.1)
            run_iris.ci_call(f"{d}/ci", {"cmd": "start"})
            drv = run_iris.Console(run_iris.connect_monitor(p, port), d)
        else:
            drv = Qemu(p, None if "-monitor" in argv else f"{d}/mon")
            if "-monitor" in argv:
                drv.reply()
            for line in disk.get("monitor", []):
                (out / "monitor.log").open("a").write(drv.cmd(line))
        steps = desktop_steps(bc, check, out, ext)
        ok = bc.run_script(steps, drv, time.time() + a.secs, str(out / f"failed.{ext}"))
        if not iris:
            drv.cmd("info status")
    finally:
        if not iris and p.poll() is None:
            try:
                drv.proc.stdin.write(b"quit\n") if "-monitor" in argv else drv.sock.sendall(b"quit\n")
                drv.proc.stdin.flush()
                p.wait(600)  # QEMU folds its diff back into the CHD here
            except (OSError, subprocess.TimeoutExpired, NameError):
                pass
        if p.poll() is None:
            p.kill()
            p.wait()
        shutil.rmtree(d, ignore_errors=True)
    if not ok:
        raise SystemExit(f"release: {check_name}: the desktop never showed; see {out}")
    serial.touch()
    r = subprocess.run([sys.executable, "-I", str(REPO / "tools/bootcheck/bootcheck"), "verify", str(check_file), "--log", str(serial),
                        "--shot", f"logon-dialog={out}/logon-dialog.{ext}", "--shot", f"desktop={out}/desktop.{ext}"])
    return r.returncode
