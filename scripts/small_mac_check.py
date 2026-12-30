#!/usr/bin/env python3
"""The small app on a real Mac: installed over 0.3.2, paired with a typed code in
its window, restarted, taken back to 0.3.2, removed by the server, uninstalled.

Real: both apps as signed, launchd, the Keychain, TLS, the window (keyboard and
clipboard). Simulated: the server (scripts/stand_in_slyyd.py, on this computer).

It installs Haven for the current user, so it runs only on GitHub's throwaway
runners and refuses where a Haven is already installed. The program that runs it
needs the Accessibility permission.
usage: scripts/small_mac_check.py "<new Slyy Haven.app>" "<Slyy Haven.app 0.3.2 with trust by key>" <pictures folder>"""
import hashlib, hmac, json, os, pathlib, re, shutil, subprocess, sys, tempfile, time

sys.path.insert(0, str(pathlib.Path(__file__).parent))
from tls_server import Key, Server, code as long_code, until  # noqa: E402

ALPHABET = '0123456789ABCDEFGHJKMNPQRSTVWXYZ'


def typed_code(ip, port, secret, fingerprint):
    """As `slyyd pair --typed` makes it, for a port that is not 443."""
    host = f'{ip}:{port}'
    tag = hmac.digest(secret, f'slyy pairing 1 {host} '.encode() + fingerprint, 'sha256')
    value = 5 << 32 | int.from_bytes(bytes(map(int, ip.split('.'))), 'big')
    value = value << 16 | port
    value = value << 56 | int.from_bytes(secret, 'big')
    value = value << 60 | int.from_bytes(tag[:8], 'big') >> 4
    # 168 bits, then 12 of a check over them and zeros: 23 bytes.
    check = hashlib.sha256((value << 16).to_bytes(23, 'big')).digest()
    value = value << 12 | int.from_bytes(check[:2], 'big') >> 4
    letters = ''.join(ALPHABET[value >> 5 * i & 31] for i in reversed(range(36)))
    return '-'.join(re.findall('....', letters))


def main():
    new, old, pictures = map(pathlib.Path, sys.argv[1:])
    app = pathlib.Path('/Applications/Slyy Haven.app')
    home = pathlib.Path.home()
    agent = home / 'Library/LaunchAgents/ai.slyy.havend.plist'
    data = home / 'Library/Application Support/Slyy Haven'
    havend = app / 'Contents/MacOS/havend'
    if os.environ.get('RUNNER_ENVIRONMENT') != 'github-hosted':
        raise SystemExit('only on a GitHub-hosted runner')
    if app.exists() or agent.exists():
        raise SystemExit('Haven is already installed here')
    pictures.mkdir(parents=True, exist_ok=True)
    work = pathlib.Path(tempfile.mkdtemp())
    window = work / 'window'
    subprocess.run(['swiftc', pathlib.Path(__file__).with_name('window.swift'), '-o', window], check=True)

    def use(*args):
        subprocess.run([window, *args], check=True)

    def picture(name):
        time.sleep(1)
        subprocess.run(['screencapture', '-x', pictures / f'{name}.png'])

    def call(method, params=None):
        r = subprocess.run([havend, 'call', method], input=json.dumps(params or {}), capture_output=True, text=True)
        try:
            return json.loads(r.stdout or r.stderr)
        except ValueError:
            return {'none': r.stderr}

    def install(source):
        if app.exists():
            shutil.rmtree(app)
        subprocess.run(['ditto', source, app], check=True)

    def pid():
        r = subprocess.run(['launchctl', 'print', f'gui/{os.getuid()}/ai.slyy.havend'], capture_output=True, text=True)
        found = re.search(r'\bpid = (\d+)', r.stdout)
        return int(found[1]) if found else None

    def token():
        return subprocess.run(['security', 'find-generic-password', '-s', 'ai.slyy.haven'], capture_output=True).returncode == 0

    def step(what):
        print('ok ', what, flush=True)

    key, other = Key(work, 'dart'), Key(work, 'other')
    server = Server(work)
    server.show(key, key.certificate())
    import threading
    threading.Thread(target=server.serve_forever, daemon=True).start()
    host = f'127.0.0.1:{server.port}'
    log = lambda what: (work / 'log').read_text().split('\n').count(what)

    try:
        install(old)
        subprocess.run([havend, 'install'], check=True)
        r = subprocess.run([havend, 'pair', long_code(host, key)], capture_output=True, text=True)
        until(lambda: log('connected') >= 1, f'0.3.2 does not connect: {r.stdout}{r.stderr}')
        step('0.3.2 is installed and paired')

        before = pid()
        install(new)
        subprocess.run(['open', app], check=True)
        use('see', 'Connected')
        until(lambda: call('link/status').get('state') == 'connected', 'not connected after the upgrade')
        assert pid() != before and log('paired') == 1, 'the new daemon must run, with the old pairing'
        picture('1-upgraded')
        step('the new app took over the pairing')

        first = pid()
        os.kill(first, 9)
        until(lambda: pid() not in (None, first), 'launchd does not start it again after a crash')
        until(lambda: call('link/status').get('state') == 'connected', 'not connected after a crash')
        step('back after a crash')

        time.sleep(20)
        memory = subprocess.run(['footprint', '-p', str(pid())], capture_output=True, text=True).stdout
        print('memory, connected and idle:', re.search(r'Footprint: *(.*?)(\(|$)', memory, re.M)[1], flush=True)

        subprocess.run(['osascript', '-e', 'quit app id "ai.slyy.haven"'])
        install(old)
        subprocess.run([havend, 'install'], check=True)
        n = log('connected')
        until(lambda: log('connected') > n or '"connected"' in subprocess.run(
            [havend, 'status', '--json'], capture_output=True, text=True).stdout, '0.3.2 does not connect after the rollback')
        assert log('paired') == 1
        step('0.3.2 again, with the same pairing')

        install(new)
        subprocess.run(['open', app], check=True)
        use('see', 'Connected')
        server.remove_devices()
        use('see', 'This Mac is no longer connected')
        picture('2-removed')
        step('the removal shows')

        bad = typed_code('127.0.0.1', server.port, os.urandom(7), other.fingerprint)
        spoken = server.spoken
        assert call('link/pair', {'code': bad}).get('data', {}).get('hint') == 'KEY'
        assert server.spoken == spoken, 'the wrong server got something'
        step('a code for another key: refused, and nothing was sent')

        good = typed_code('127.0.0.1', server.port, os.urandom(7), key.fingerprint)
        subprocess.run(['pbcopy'], input=good.lower().encode(), check=True)
        use('paste', 'Pairing code')
        picture('3-typed-code')
        use('press', 'return')
        use('see', 'No apps yet')
        subprocess.run(['pbcopy'], input=b'')
        assert log('paired') == 2 and token()
        picture('4-connected')
        step('paired with a typed code in the window')

        subprocess.run([
            'osascript', '-e', 'tell application "System Events" to tell process "Slyy Haven" to click menu item '
            '"Uninstall Slyy Haven…" of menu 1 of menu bar item 2 of menu bar 1'], check=True)
        use('see', 'Uninstall Slyy Haven?')
        picture('5-uninstall')
        use('press', 'return')
        until(lambda: not app.exists(), 'the app is still there')
        assert not agent.exists() and not data.exists() and not token() and pid() is None, 'something is left'
        step('uninstalled, nothing is left')
    except BaseException:
        subprocess.run(['screencapture', '-x', pictures / 'failed.png'])
        print((work / 'log').read_text()[-800:], call('link/status'))
        raise
    finally:
        subprocess.run(['launchctl', 'bootout', f'gui/{os.getuid()}/ai.slyy.havend'], capture_output=True)


if __name__ == '__main__':
    main()
