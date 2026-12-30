#!/usr/bin/env python3
"""What the installer does in every situation it can find, on Linux.

Real: the installer's own decisions, files, locks, exchanges and restarts, and the
program that answers as Haven, in a process of its own. Stand-ins: signatures and
launchd (crates/haven-installer/src/os/stand_in.rs). What only a Mac can show is
in scripts/installer_check.py.
usage: scripts/installer_test.py <SlyyHavenInstaller, built for this computer> [name of a test]"""
import json
import os
import pathlib
import plistlib
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

INSTALLER = pathlib.Path(sys.argv[1]).resolve()
OWN = re.search(r'^version = "(.*)"', (pathlib.Path(__file__).parent.parent / 'Cargo.toml').read_text(), re.M)[1]
AGENT = 'Library/LaunchAgents/ai.slyy.havend.plist'

# Haven, as far as the installer sees it: `serve` answers haven/initialize.
HAVEND = '''#!/usr/bin/env python3
import json, os, socket, sys
version = %r
root = os.environ['INSTALLER_TEST']
if os.path.exists(root + '/nothing-starts') or version == %r and os.path.exists(root + '/does-not-start'):
    sys.exit(1)
listener = socket.socket(fileno=int(os.environ['LISTENER']))
while True:
    s, _ = listener.accept()
    f = s.makefile('rw')
    for line in f:
        ask = json.loads(line)
        assert ask['method'] == 'haven/initialize' and ask['params']['protocol'] == 'haven.v1'
        print(json.dumps({'jsonrpc': '2.0', 'id': ask['id'], 'result': {'protocol': 'haven.v1',
              'server': {'name': 'havend', 'version': version}}}), file=f, flush=True)
'''

# launchd, as far as Haven uses it: owns the socket, runs one process per user.
LAUNCHCTL = '''#!/usr/bin/env python3
import os, pathlib, plistlib, signal, socket, subprocess, sys, time
root = pathlib.Path(os.environ['INSTALLER_TEST'])
loaded, (verb, domain, *rest) = root / 'loaded', sys.argv[1:]
with open(root / 'launchctl.log', 'a') as f:
    print(verb, file=f)
if (root / 'hangs').exists():
    time.sleep(30)
if verb == 'bootout':
    assert domain == f'gui/{os.getuid()}/ai.slyy.havend'
    if not loaded.exists():
        sys.exit(3)
    try:
        os.killpg(int(loaded.read_text()), signal.SIGKILL)
    except ProcessLookupError:
        pass
    loaded.unlink()
elif (root / 'turned-off').exists():
    sys.exit('Bootstrap failed: 5: Input/output error')
else:
    assert verb == 'bootstrap' and domain == f'gui/{os.getuid()}'
    if loaded.exists():
        sys.exit('Bootstrap failed: 37: Operation already in progress')
    file = pathlib.Path(rest[0])
    assert file.stat().st_mode & 0o077 == 0
    agent = plistlib.loads(file.read_bytes())
    path = agent['Sockets']['Listeners']['SockPathName']
    pathlib.Path(path).unlink(missing_ok=True)
    listener = socket.socket(socket.AF_UNIX)
    listener.bind(path)
    os.chmod(path, agent['Sockets']['Listeners']['SockPathMode'])
    listener.listen()
    os.set_inheritable(listener.fileno(), True)
    p = subprocess.Popen(agent['ProgramArguments'], close_fds=False, start_new_session=True, stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL, stderr=open(agent['StandardErrorPath'], 'a'),
        env={**os.environ, **agent['EnvironmentVariables'], 'LISTENER': str(listener.fileno())})
    loaded.write_text(str(p.pid))
'''


class Mac:
    """One Mac with one user, in a folder."""

    def __init__(self):
        self.root = pathlib.Path(tempfile.mkdtemp(prefix='i'))
        self.home, self.shared = self.root / 'home', self.root / 'Applications/Slyy Haven.app'
        self.own = self.home / 'Applications/Slyy Haven.app'
        (self.root / 'bin').mkdir()
        self.home.mkdir()
        self.shared.parent.mkdir()
        self.program(self.root / 'bin/launchctl', LAUNCHCTL)
        self.app(self.root / 'packed/Slyy Haven.app', OWN)
        self.pack()

    def program(self, path, text):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        path.chmod(0o755)

    def app(self, path, version):
        self.program(path / 'Contents/MacOS/havend', HAVEND % (version, OWN))
        length = (path / 'Contents/MacOS/havend').stat().st_size
        (path / 'Contents/signature').write_text(f'{version} {length}')

    def pack(self):
        subprocess.run(['tar', '-cJf', self.root / 'Slyy Haven.tar.xz', '-C', self.root / 'packed', 'Slyy Haven.app'], check=True)

    def env(self, **more):
        return {**os.environ, 'INSTALLER_TEST': str(self.root), 'PATH': f'{self.root}/bin:{os.environ["PATH"]}', **more}

    def start(self, **more):
        return subprocess.Popen([INSTALLER, 'install'], env=self.env(**more), stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, text=True)

    def install(self, **more):
        out, self.said = (p := self.start(**more)).communicate(timeout=90)
        return out.strip() or p.returncode

    def load(self, program):
        """The agent of an installed Haven, as its own `havend install` leaves it."""
        for folder in (AGENT, 'Library/Logs/Slyy Haven/x', 'Library/Group Containers/TESTTEAM01.ai.slyy/x'):
            (self.home / folder).parent.mkdir(parents=True, exist_ok=True)
        (self.home / AGENT).write_bytes(plistlib.dumps({
            'Label': 'ai.slyy.havend', 'ProgramArguments': [str(program), 'serve'], 'EnvironmentVariables': {},
            'StandardErrorPath': str(self.home / 'Library/Logs/Slyy Haven/havend.log'), 'Sockets': {'Listeners': {
                'SockPathName': str(self.socket), 'SockPathMode': 0o600}}}))
        (self.home / AGENT).chmod(0o600)
        subprocess.run([self.root / 'bin/launchctl', 'bootstrap', f'gui/{os.getuid()}', self.home / AGENT],
                       env=self.env(), check=True)

    @property
    def socket(self):
        return self.home / 'Library/Group Containers/TESTTEAM01.ai.slyy/haven.sock'

    def answers(self):
        """The version of the Haven that runs."""
        s = socket.socket(socket.AF_UNIX)
        s.settimeout(3)
        try:
            s.connect(str(self.socket))
            s.sendall(b'{"jsonrpc":"2.0","id":1,"method":"haven/initialize","params":{"protocol":"haven.v1"}}\n')
            return json.loads(s.makefile().readline())['result']['server']['version']
        except (OSError, ValueError):
            return None

    def version(self, app):
        file = app / 'Contents/signature'
        return file.read_text().split()[0] if file.exists() else None

    def starts(self):
        """How often launchctl was used."""
        log = self.root / 'launchctl.log'
        return log.read_text().split().count('bootstrap') if log.exists() else 0

    def pid(self):
        return int((self.root / 'loaded').read_text())

    def left(self):
        """What must not stay: work folders and files that are half written."""
        return [p for p in self.root.rglob('*') if p.name.startswith('.Slyy') or p.suffix == '.new']

    def close(self):
        if (self.root / 'loaded').exists():
            try:
                os.killpg(self.pid(), signal.SIGKILL)
            except ProcessLookupError:
                pass
        subprocess.run(['chmod', '-R', 'u+rwx', self.root])
        shutil.rmtree(self.root)


def same(what, got, want):
    if got != want:
        raise AssertionError(f'{what}: {got!r}, not {want!r}')


def runs(mac, version, app):
    """Haven runs in this version, from this place, and nothing is left over."""
    same('running version', mac.answers(), version)
    same('installed version', mac.version(app), version)
    agent = plistlib.loads((mac.home / AGENT).read_bytes())
    same('program', agent['ProgramArguments'], [str(app / 'Contents/MacOS/havend'), 'serve'])
    same('left over', mac.left(), [])


# ---- The situations ----

def nothing_installed(mac):
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)
    same('copy for this user', mac.own.exists(), False)


def same_version_is_left_alone(mac):
    mac.install()
    pid, inode, starts = mac.pid(), mac.shared.stat().st_ino, mac.starts()
    for _ in range(3):
        same('state', mac.install(), 'ready')
    same('process, folder and starts', (mac.pid(), mac.shared.stat().st_ino, mac.starts()), (pid, inode, starts))


def older_is_replaced_and_data_stays(mac):
    mac.app(mac.shared, '0.3.1')
    mac.load(mac.shared / 'Contents/MacOS/havend')
    data = mac.home / 'Library/Application Support/Slyy Haven'
    data.mkdir(parents=True)
    files = {'config.json': '{"paired":1}', 'grants.json': '{"apps":{}}', 'audit.log': 'x'}
    for name, text in files.items():
        (data / name).write_text(text)
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)
    same('data', {n: (data / n).read_text() for n in files}, files)


def newer_is_kept(mac):
    mac.app(mac.shared, '9.0.0')
    mac.load(mac.shared / 'Contents/MacOS/havend')
    agent, pid = (mac.home / AGENT).read_bytes(), mac.pid()
    same('state', mac.install(), 'ready')
    runs(mac, '9.0.0', mac.shared)
    same('agent and process', ((mac.home / AGENT).read_bytes(), mac.pid()), (agent, pid))


def newer_that_does_not_run_is_started(mac):
    mac.app(mac.shared, '9.0.0')
    same('state', mac.install(), 'ready')
    runs(mac, '9.0.0', mac.shared)


def test_version_gives_way_to_the_release(mac):
    mac.app(mac.shared, OWN + '-ip.2')
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)


def stopped_service_is_started(mac):
    mac.install()
    os.killpg(mac.pid(), signal.SIGKILL)
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)


def missing_agent_is_written(mac):
    mac.install()
    (mac.home / AGENT).unlink()
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)


def replaced_by_hand_is_restarted(mac):
    mac.app(mac.shared, '0.3.1')
    mac.load(mac.shared / 'Contents/MacOS/havend')
    shutil.rmtree(mac.shared)
    mac.app(mac.shared, '9.0.0')
    same('state', mac.install(), 'ready')
    runs(mac, '9.0.0', mac.shared)


def damaged_is_repaired(mac):
    mac.install()
    pid = mac.pid()
    with open(mac.shared / 'Contents/MacOS/havend', 'a') as f:
        f.write('#')
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)
    # The same version, but not the process of the damaged copy.
    assert mac.pid() != pid, 'the damaged copy still runs'


def interrupted_repair(mac):
    mac.install()
    pid = mac.pid()
    with open(mac.shared / 'Contents/MacOS/havend', 'a') as f:
        f.write('#')
    mac.install(INSTALLER_DIES='after swap')
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)
    assert mac.pid() != pid, 'the damaged copy still runs'


def half_deleted_is_repaired(mac):
    mac.install()
    shutil.rmtree(mac.shared / 'Contents/MacOS')
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)


def unsigned_payload_is_refused(mac):
    with open(mac.root / 'packed/Slyy Haven.app/Contents/MacOS/havend', 'a') as f:
        f.write('#')
    mac.pack()
    same('state', mac.install(), 'failed')
    same('installed', (mac.shared.exists(), mac.own.exists(), (mac.home / AGENT).exists(), mac.left()), (False, False, False, []))
    mac.app(mac.shared, '0.3.1')
    same('state', mac.install(), 'older')
    runs(mac, '0.3.1', mac.shared)


def payload_of_another_version_is_refused(mac):
    mac.app(mac.root / 'packed/Slyy Haven.app', '0.1.0')
    mac.pack()
    same('state', mac.install(), 'failed')
    same('installed', mac.shared.exists(), False)


def broken_archive_is_refused(mac):
    (mac.root / 'Slyy Haven.tar.xz').write_bytes(b'x' * 5000)
    same('state', mac.install(), 'failed')
    same('left over', (mac.shared.exists(), mac.left()), (False, []))


def user_without_rights_gets_an_own_copy(mac):
    mac.shared.parent.chmod(0o555)
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.own)
    same('state', mac.install(), 'ready')
    same('starts', mac.starts(), 1)


def user_without_rights_uses_the_shared_one(mac):
    mac.app(mac.shared, OWN)
    mac.shared.parent.chmod(0o555)
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)
    same('copy for this user', mac.own.exists(), False)


def user_without_rights_keeps_the_older_one(mac):
    mac.app(mac.shared, '0.3.1')
    mac.shared.parent.chmod(0o555)
    for _ in range(2):
        same('state', mac.install(), 'older')
        runs(mac, '0.3.1', mac.shared)
    same('copy for this user', mac.own.exists(), False)
    same('starts', mac.starts(), 1)


def no_rights_anywhere(mac):
    mac.shared.parent.chmod(0o555)
    (mac.home / 'Applications').mkdir(mode=0o555)
    same('state', mac.install(), 'failed')
    same('agent', (mac.home / AGENT).exists(), False)


def own_copy_is_updated_where_it_is(mac):
    mac.app(mac.own, '0.3.1')
    mac.load(mac.own / 'Contents/MacOS/havend')
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.own)
    same('second copy', mac.shared.exists(), False)


def another_folder_is_respected(mac):
    app = mac.shared.parent / 'Slyy/Slyy Haven.app'
    mac.app(app, '0.3.1')
    mac.load(app / 'Contents/MacOS/havend')
    same('state', mac.install(), 'ready')
    runs(mac, OWN, app)
    same('second copy', mac.shared.exists(), False)


def older_install_without_the_app_is_taken_over(mac):
    program = mac.home / 'Library/Application Support/Slyy Haven/bin/havend'
    mac.program(program, HAVEND % ('0.1.0', OWN))
    mac.load(program)
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)
    same('command', os.readlink(program), str(mac.shared / 'Contents/MacOS/havend'))


def newer_install_without_the_app_is_kept(mac):
    program = mac.home / 'Library/Application Support/Slyy Haven/bin/havend'
    mac.program(program, HAVEND % ('9.0.0', OWN))
    mac.load(program)
    same('state', mac.install(), 'ready')
    same('app and version', (mac.shared.exists(), mac.answers(), program.is_symlink()), (False, '9.0.0', False))


def turned_off_stays_off(mac):
    mac.install()
    subprocess.run([mac.root / 'bin/launchctl', 'bootout', f'gui/{os.getuid()}/ai.slyy.havend'], env=mac.env(), check=True)
    (mac.root / 'turned-off').touch()
    starts = mac.starts()
    same('state', mac.install(), 'off')
    same('starts', mac.starts(), starts)
    (mac.root / 'turned-off').unlink()
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)


def new_version_that_does_not_start_is_taken_back(mac):
    mac.app(mac.shared, '0.3.1')
    mac.load(mac.shared / 'Contents/MacOS/havend')
    (mac.root / 'does-not-start').touch()
    same('state', mac.install(), 'older')
    runs(mac, '0.3.1', mac.shared)
    # Not again with every start of an app, but the next day.
    starts = mac.starts()
    same('state', mac.install(), 'older')
    same('starts', mac.starts(), starts)
    (mac.root / 'does-not-start').unlink()
    lock = mac.home / 'Library/Application Support/Slyy Haven/installer.lock'
    os.utime(lock, (time.time() - 90000,) * 2)
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)


def first_version_that_does_not_start(mac):
    (mac.root / 'does-not-start').touch()
    same('state', mac.install(), 'failed')
    same('left over', mac.left(), [])
    (mac.root / 'does-not-start').unlink()
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)


def no_version_starts(mac):
    mac.app(mac.shared, '0.3.1')
    mac.load(mac.shared / 'Contents/MacOS/havend')
    (mac.root / 'nothing-starts').touch()
    same('state', mac.install(), 'failed')
    same('version and left over', (mac.version(mac.shared), mac.left()), ('0.3.1', []))
    (mac.root / 'nothing-starts').unlink()
    same('state', mac.install(), 'older')
    runs(mac, '0.3.1', mac.shared)


def system_that_hangs(mac):
    """The installer gives up by itself: the app waits for its answer, and other apps for the lock."""
    mac.app(mac.shared, '0.3.1')
    (mac.root / 'hangs').touch()
    same('ended by', mac.install(INSTALLER_LIMIT='2'), -signal.SIGALRM)
    (mac.root / 'hangs').unlink()
    same('state', mac.install(), 'ready')
    runs(mac, OWN, mac.shared)


def interrupted(step, before):
    def situation(mac):
        if before:
            mac.app(mac.shared, before)
            mac.load(mac.shared / 'Contents/MacOS/havend')
        same('ended by', mac.install(INSTALLER_DIES=step), -signal.SIGKILL)
        # Whatever was reached: a complete Haven is there, or none.
        if before:
            same('answers meanwhile', mac.answers(), before)
        assert mac.version(mac.shared) in (before, OWN)
        same('state', mac.install(), 'ready')
        runs(mac, OWN, mac.shared)
    situation.__name__ = f'interrupted_{step}_{"update" if before else "first"}'.replace(' ', '_')
    return situation


def interrupted_and_then_does_not_start(mac):
    mac.app(mac.shared, '0.3.1')
    mac.load(mac.shared / 'Contents/MacOS/havend')
    mac.install(INSTALLER_DIES='after swap')
    (mac.root / 'does-not-start').touch()
    same('state', mac.install(), 'older')
    runs(mac, '0.3.1', mac.shared)


def killed_at_any_time(mac):
    for i in range(25):
        shutil.rmtree(mac.shared, ignore_errors=True)
        mac.app(mac.shared, '0.3.1')
        p = mac.start()
        time.sleep(i * 0.012)
        p.kill()
        p.communicate()
        assert mac.version(mac.shared) in ('0.3.1', OWN)
        same('state', mac.install(), 'ready')
        runs(mac, OWN, mac.shared)


def many_apps_at_once(mac):
    for before in (None, '0.3.1'):
        if before:
            mac.app(mac.shared, before)
        starts = mac.starts()
        all_of_them = [mac.start() for _ in range(8)]
        same('states', {p.communicate(timeout=90)[0].strip() for p in all_of_them}, {'ready'})
        same('starts', mac.starts() - starts, 1)
        runs(mac, OWN, mac.shared)
        shutil.rmtree(mac.shared)


def two_apps_with_different_versions(mac):
    """An app with an older Haven never undoes the work of one with a newer."""
    mac.app(mac.shared, '9.0.0')
    mac.install()
    pid = mac.pid()
    same('states', {p.communicate(timeout=90)[0].strip() for p in [mac.start() for _ in range(4)]}, {'ready'})
    same('version and process', (mac.answers(), mac.pid()), ('9.0.0', pid))


SITUATIONS = [
    nothing_installed, same_version_is_left_alone, older_is_replaced_and_data_stays, newer_is_kept,
    newer_that_does_not_run_is_started, test_version_gives_way_to_the_release, stopped_service_is_started,
    missing_agent_is_written, replaced_by_hand_is_restarted, damaged_is_repaired, interrupted_repair, half_deleted_is_repaired,
    unsigned_payload_is_refused, payload_of_another_version_is_refused, broken_archive_is_refused,
    user_without_rights_gets_an_own_copy, user_without_rights_uses_the_shared_one,
    user_without_rights_keeps_the_older_one, no_rights_anywhere, own_copy_is_updated_where_it_is,
    another_folder_is_respected, older_install_without_the_app_is_taken_over, newer_install_without_the_app_is_kept,
    turned_off_stays_off, new_version_that_does_not_start_is_taken_back, first_version_that_does_not_start,
    no_version_starts, system_that_hangs,
    *[interrupted(s, v) for s in ('before unpack', 'after unpack', 'before start') for v in (None, '0.3.1')],
    *[interrupted(s, '0.3.1') for s in ('before swap', 'after swap')],
    interrupted_and_then_does_not_start, killed_at_any_time, many_apps_at_once, two_apps_with_different_versions,
]


def main():
    if os.getuid() == 0:
        raise SystemExit('not as root: missing rights would not show')
    wanted = [s for s in SITUATIONS if len(sys.argv) < 3 or sys.argv[2] in s.__name__]
    with ThreadPoolExecutor(4) as pool:
        good = sum(pool.map(passes, wanted))
    print(f'{good} of {len(wanted)}')
    return good < len(wanted)


def passes(situation):
    mac, since = Mac(), time.monotonic()
    try:
        situation(mac)
        print(f'ok   {situation.__name__} ({time.monotonic() - since:.1f} s)', flush=True)
        return True
    except Exception as e:
        print(f'FAIL {situation.__name__}: {type(e).__name__} {e}\n     {getattr(mac, "said", "").strip()}', flush=True)
        return False
    finally:
        mac.close()


if __name__ == '__main__':
    sys.exit(main())
