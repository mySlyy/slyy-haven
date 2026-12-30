#!/usr/bin/env python3
"""Drives the real window with a mouse and a keyboard, on GNUstep and Xvfb, with
the real havend and a real slyyd. launchctl and the app that asks are stand-ins.
It checks what the window does, not how it looks on a Mac.

usage: window.py <window program> <havend> <slyyd> <slyyd's scripts/dart-key.sh> <pictures folder> <1 or 2>
Part 1 is setting up, pairing and permissions; part 2 is what goes wrong, and uninstalling."""
import json, os, re, shutil, socket, subprocess, sys, time

window, havend, slyyd, make_key, pictures, part = sys.argv[1:]
APP = '/Applications/SlyyHaven.app'
HOME = os.path.expanduser('~')
LOG, DO = '/tmp/window.log', '/tmp/window.do'
AGENT = HOME + '/Library/LaunchAgents/ai.slyy.havend.plist'
STATE = HOME + '/Library/Application Support/Slyy Haven'
env = {**os.environ, 'HOME': HOME, 'LANG': 'C.UTF-8', 'DISPLAY': ':7', 'HAVEN_SOCKET': '/tmp/h/haven.sock',
       'HAVEN_DATA_DIR': STATE, 'HAVEN_TEST_KEYSTORE_DIR': '/tmp/ks'}
os.environ.update(env)
address = socket.gethostbyname(socket.gethostname())
failed = 0
app = server = None


def check(what, yes, more=''):
    global failed
    failed += not yes
    print('ok  ' if yes else 'FAIL', what, more if not yes else '', flush=True)
    if not yes and 'KEEP_GOING' not in os.environ:
        subprocess.run(['import', '-window', 'root', pictures + '/failed.png'])
        raise SystemExit(1)


def until(f, seconds=10):
    end = time.time() + seconds
    while not (v := f()) and time.time() < end:
        time.sleep(0.05)
    return v


def page():
    """What the window shows now: [(text, x, y, w, h, enabled)]."""
    lines = open(LOG, encoding='utf-8').read().split('PAGE\n')[-1].splitlines()
    return [json.loads(l) for l in lines if l.endswith(']')]


def shows(*texts, seconds=10):
    def all_there():
        now = '\n'.join(i[0] for i in page())
        return all(t in now for t in texts)
    ok = until(all_there, seconds)
    check('shows: ' + ' / '.join(t[:50] for t in texts), ok, [i[0] for i in page()])
    return ok


def x(*args):
    return subprocess.run(['xdotool', *map(str, args)], capture_output=True, text=True).stdout


def windows():
    found = x('search', '--onlyvisible', '--name', '.*').split()
    places = {}
    for w in found:
        g = dict(re.findall(r'(\w+)=(-?\d+)', x('getwindowgeometry', '--shell', w)))
        if g and 100 < int(g['WIDTH']) < 1000:
            places[w] = g, x('getwindowname', w).strip()
    return places


def main_window():
    return next(((w, g) for w, (g, n) in windows().items() if n == 'Slyy Haven' and int(g['WIDTH']) == 420), (None, None))


def click(title):
    item = until(lambda: next((i for i in page() if i[0] == title and i[5]), None), 5)
    w, g = main_window()
    if not item or not w:
        return check('button ' + title, False, page())
    _, bx, by, bw, bh, _ = item
    x('mousemove', '--window', w, bx + bw // 2, by + bh // 2, 'sleep', 0.15, 'mousedown', 1, 'sleep', 0.15, 'mouseup', 1)


def tell(what):
    until(lambda: not os.path.exists(DO))
    with open(DO + '~', 'w') as f:
        f.write(what)
    os.rename(DO + '~', DO)
    until(lambda: not os.path.exists(DO))


def write(text):
    tell(text)


def picture(name):
    time.sleep(0.4)
    w, _ = main_window()
    if w:
        subprocess.run(['import', '-window', w, f'{pictures}/{name}.png'])


def menu(action, answer):
    """The menu bar is not part of the test; the question it asks is."""
    before = set(windows())
    tell(action)
    w = until(lambda: next(iter(set(windows()) - before), None))
    check(f'{action} asks first', bool(w))
    if w:
        subprocess.run(['import', '-window', w, f'{pictures}/{action.strip(":")}.png'])
        tell(answer)


def open_app():
    global app
    open(LOG, 'w').close()
    app = subprocess.Popen([APP + '/SlyyHaven'], stdout=open('/tmp/app.out', 'a'), stderr=subprocess.STDOUT)


def close_app():
    app.kill()
    app.wait()


def start_server(folder='/tmp/own'):
    global server
    server = subprocess.Popen(
        [slyyd, '--listen', address + ':8443', '--public-host', address, '--data-dir', '/tmp/slyyd', '--model-url',
         'http://127.0.0.1:9/v1', '--model-fast', 'sim-fast', '--model-smart', 'sim-smart', '--tls-cert',
         folder + '/tls.crt', '--tls-key', folder + '/tls.key'],
        env={**env, 'SLYYD_MODEL_KEY': 'sim'}, stdout=subprocess.PIPE, stderr=open('/tmp/slyyd.err', 'w'), text=True)
    server.stdout.readline()


def stop_server():
    server.kill()
    server.wait()


def code():
    r = subprocess.run([slyyd, 'pair', '--typed', '--data-dir', '/tmp/slyyd'], capture_output=True, text=True, env=env)
    return r.stdout.strip()


def call(method, params={}):
    r = subprocess.run([havend, 'call', method], input=json.dumps(params), capture_output=True, text=True, env=env)
    return json.loads(r.stdout or r.stderr)


def launchctl():
    return open('/tmp/launchctl.log').read().split('\n')[:-1]


class Asker:
    """An app that asks to use Haven, and keeps its connection."""
    def __init__(self, params):
        self.s = socket.socket(socket.AF_UNIX)
        self.s.connect(env['HAVEN_SOCKET'])
        self.f = self.s.makefile('rw')
        self.send('haven/initialize', {'protocol': 'haven.v1', 'app': {'name': 'Slyy Mailr'}})
        self.read()
        self.send('grants/request', params)
        self.pending = self.read()

    def send(self, method, params):
        self.f.write(json.dumps({'jsonrpc': '2.0', 'id': method, 'method': method, 'params': params}) + '\n')
        self.f.flush()

    def read(self):
        self.s.settimeout(10)
        return self.f.readline()


# ---- a Mac's surroundings
for d in ('/tmp/h', '/tmp/ks', '/tmp/slyyd', HOME, APP + '/Contents/MacOS', APP + '/Resources', pictures):
    os.makedirs(d, exist_ok=True)
os.chmod('/tmp/slyyd', 0o700)
shutil.copy(window, APP + '/SlyyHaven')
shutil.copy(havend, APP + '/Contents/MacOS/havend')
havend = APP + '/Contents/MacOS/havend'
with open('/tmp/launchctl', 'w') as f:
    # Starts what the launch agent says, and keeps one daemon at a time.
    f.write(f'''#!/usr/bin/env python3
import os, signal, subprocess, sys
open('/tmp/launchctl.log', 'a').write(' '.join(sys.argv[1:]) + chr(10))
pid = '/tmp/havend.pid'
if sys.argv[1] == 'bootout' and os.path.exists(pid):
    try: os.kill(int(open(pid).read()), signal.SIGTERM)
    except ProcessLookupError: pass
    os.remove(pid)
    try: os.remove('{env['HAVEN_SOCKET']}')
    except FileNotFoundError: pass
if sys.argv[1] == 'bootstrap' and not os.path.exists(pid) and not os.path.exists('/tmp/broken'):
    p = subprocess.Popen(['{havend}', 'serve'], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                         stderr=open('/tmp/havend.log', 'a'), start_new_session=True)
    open(pid, 'w').write(str(p.pid))
''')
os.chmod('/tmp/launchctl', 0o755)
open('/tmp/launchctl.log', 'w').close()
xvfb = subprocess.Popen(['Xvfb', ':7', '-screen', '0', '1000x800x24'], stderr=subprocess.DEVNULL)
until(lambda: os.path.exists('/tmp/.X11-unix/X7'))
wm = subprocess.Popen(['openbox'], stderr=subprocess.DEVNULL)
for folder in ('/tmp/own', '/tmp/other'):
    subprocess.run(['sh', make_key, folder], check=True, capture_output=True)
start_server()

def part1():
    # ---- first start
    open_app()
    shows('Connect to your Slyy server', 'Ask the person who runs your Slyy server')
    picture('1-connect')
    check('the launch agent is written and loaded', os.path.exists(AGENT) and any(l.startswith('bootstrap gui/') for l in launchctl()), launchctl())
    agent = open(AGENT).read()
    check('it starts the daemon in the app', APP + '/Contents/MacOS/havend' in agent and 'serve' in agent, agent)
    c = code()
    write(c[:-1] + ('1' if c[-1] == '0' else '0'))
    click('Connect')
    shows('This pairing code is not complete')
    check('no details to copy for a typing error', not any(i[0] == 'Copy Details' for i in page()))
    picture('2-typing-error')
    write(c.lower())
    tell('\r')
    shows('Connected', address, 'No apps yet')
    picture('3-connected')

    # ---- permission
    a = Asker({'classes': ['fast', 'vision'], 'agent': True})
    shows('to use your Slyy server?', 'Not a verified app', 'It can send what you are working on', 'search and read content')
    picture('4-request')
    tell('\r')
    time.sleep(1)
    check('Return does not allow', call('grants/list')['pending'] != [])
    click('Don’t Allow')
    check('the app is told no', '"allowed":false' in a.read())
    shows('Not allowed', 'Let It Ask Again')
    click('Let It Ask Again')
    shows('No apps yet')
    a = Asker({'classes': ['fast']})
    shows('to use your Slyy server?')
    check('no word about the assistant if the app did not ask for it', not any('search and read' in i[0] for i in page()))
    click('Allow')
    check('the app is told yes', '"allowed":true' in a.read())
    shows('Allowed', 'Remove Permission')
    picture('5-app')
    click('Remove Permission')
    shows('No apps yet')

    # ---- opened again: nothing is set up twice
    before = launchctl()
    close_app()
    open_app()
    shows('Connected', address)
    check('opening again does not restart the daemon', launchctl() == before, launchctl())
    # An update has another version in its launch agent.
    close_app()
    t = open(AGENT).read()
    open(AGENT, 'w').write(t.replace('MallocNanoZone', 'Older'))
    open_app()
    until(lambda: launchctl() != before)
    shows('Connected', address, seconds=20)
    check('a changed launch agent restarts it', any(l.startswith('bootout') for l in launchctl()[len(before):]), launchctl())
    # The daemon was stopped: the window starts it again, once.
    subprocess.run(['/tmp/launchctl', 'bootout', 'x'])
    n = len(launchctl())
    until(lambda: any(l.startswith('bootstrap') for l in launchctl()[n:]))
    check('a stopped daemon is started again', any(l.startswith('bootstrap') for l in launchctl()[n:]))
    shows('Connected', address)

    # ---- paired by name, with an earlier Haven
    close_app()
    subprocess.run(['/tmp/launchctl', 'bootout', 'x'])
    config = open(STATE + '/config.json').read()
    open(STATE + '/config.json', 'w').write(config.replace(address, 'dart.example.com'))
    open_app()
    shows('Connect this Mac again', 'by the name dart.example.com', seconds=20)

    # ---- uninstalled while the daemon does not answer
    open('/tmp/broken', 'w').close()
    subprocess.run(['/tmp/launchctl', 'bootout', 'x'])
    shows('Haven could not start', seconds=30)
    menu('uninstall:', '\r')
    shows('ASK Haven could not disconnect the Mac')


def part2():
    global APP
    open_app()
    shows('Connect to your Slyy server')
    write(code())
    click('Connect')
    shows('Connected', address)

    # ---- the server goes away and comes back
    stop_server()
    shows('Not connected', 'Haven keeps trying', seconds=25)
    picture('6-not-connected')
    start_server()
    shows('Connected', address, seconds=40)

    # ---- another server at the address
    stop_server()
    start_server('/tmp/other')
    shows('Connect this Mac again', address, seconds=40)
    check('the used code is gone', any(i[0] == '<code>' for i in page()), page())
    picture('7-other-server')
    # ---- a code for a server that has another key now
    c = code()
    stop_server()
    start_server()
    write(c)
    click('Connect')
    shows('is not the one this code was made for')
    click('Copy Details')
    # ---- used code, then a good one
    c = code()
    write(c)
    click('Connect')
    shows('Connected', address)
    menu('disconnect:', '\r')
    shows('Connect to your Slyy server')
    write(c)
    click('Connect')
    shows('The server did not accept this code')
    picture('8-used-code')
    # ---- nobody there
    c = code()
    stop_server()
    write(c)
    click('Connect')
    shows('Haven cannot reach the server', seconds=30)
    picture('9-unreachable')
    start_server()
    write(code())  # a server forgets its unused codes when it restarts
    click('Connect')
    shows('Connected', address)

    # ---- removed on the server
    devices = subprocess.run([slyyd, 'devices', '--data-dir', '/tmp/slyyd'], capture_output=True, text=True, env=env).stdout
    for i in re.findall(r'dev_[\w-]+', devices):
        subprocess.run([slyyd, 'devices', '--data-dir', '/tmp/slyyd', '--remove', i], check=True, capture_output=True, env=env)
    shows('This Mac is no longer connected', seconds=20)
    picture('a-removed')
    write(code())
    click('Connect')
    shows('Connected', address)

    # ---- the daemon does not start
    close_app()
    open('/tmp/broken', 'w').close()
    subprocess.run(['/tmp/launchctl', 'bootout', 'x'])
    open_app()
    shows('Haven could not start', seconds=30)
    picture('b-failed')
    os.remove('/tmp/broken')
    click('Try Again')
    shows('Connected', address, seconds=20)

    # ---- uninstall
    menu('uninstall:', '\r')
    check('the window closes', until(lambda: app.poll() is not None, 15) is not None)
    left = [p for p in (AGENT, STATE, HOME + '/Library/Logs/Slyy Haven', APP, '/tmp/havend.pid', '/tmp/ks/device-token') if os.path.exists(p)]
    check('nothing is left', not left, left)

    # ---- opened from the disk image
    os.makedirs('/tmp/image', exist_ok=True)
    APP = '/tmp/image/SlyyHaven.app'
    if os.path.exists('/tmp/trashed'):
        shutil.copytree('/tmp/trashed', APP)
        n = len(launchctl())
        open_app()
        shows('Move Slyy Haven to Applications')
        picture('c-misplaced')
        check('it sets nothing up there', len(launchctl()) == n)
        close_app()


try:
    part1() if part == '1' else part2()
    log = open('/tmp/app.out').read()
    check('no exception in the window', 'xception' not in log, log[-600:])
finally:
    for p in (app, server, wm, xvfb):
        if p and p.poll() is None:
            p.kill()
    if os.path.exists('/tmp/havend.pid'):
        subprocess.run(['/tmp/launchctl', 'bootout', 'x'])
print('failed:', failed)
sys.exit(bool(failed))
