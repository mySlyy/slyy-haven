#!/usr/bin/env python3
"""The small app in use, on a real Mac: paired with a typed code, an app asks for
permission, gets answers, stops one, and lives through trouble with the network,
the server and Haven itself. The steps of scripts/journey_check.py, for this window.

Real: the app as signed, its window, the Keychain, TLS, and the code with which
Mailr talks to Haven (scripts/mailr_client). Simulated: the server and its answers
(scripts/stand_in_slyyd.py, on this computer), and the window of Mailr.

Only on GitHub's throwaway runners; needs the Accessibility permission.
usage: scripts/small_journey_check.py "<Slyy Haven.app>" <MailrClient> <Team ID> <pictures folder>"""
import os, pathlib, shutil, subprocess, sys, tempfile, threading

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import tls_server as tls  # noqa: E402
from journey_check import APP, CONTRACT, HERE, HOME, Failed, Mailr, Server, Window  # noqa: E402
from small_mac_check import typed_code  # noqa: E402

AGENT = HOME / 'Library/LaunchAgents/ai.slyy.havend.plist'
DATA = HOME / 'Library/Application Support/Slyy Haven'
LOG = HOME / 'Library/Logs/Slyy Haven/havend.log'


def journey(window, client, server, own, other):
    def step(what):
        print(f'--- {what}', flush=True)

    def code(key=own):
        return typed_code('127.0.0.1', server.port, os.urandom(7), key.fingerprint)

    def pair(text):
        window.paste(text)
        window.press_return()

    def count(what, wanted, seen):
        if seen != wanted:
            raise Failed(f'{what}: expected {wanted}, got {seen}')

    server.show(own, own.certificate())
    step('install, open, type one code')
    subprocess.run(['ditto', sys.argv[1], APP], check=True)
    subprocess.run(['open', APP], check=True)
    window.see('Connect to your Slyy server', 'connect')
    window.paste('AZR0-000J')
    window.press_return()
    window.see('This pairing code is not complete', 'typing-error')
    count('sent for a typing error', 0, server.spoken)
    first = code()
    pair(first)
    window.see('No apps yet', 'connected')
    count('pairings', 1, server.seen('paired'))

    step('Mailr asks; the user does not allow it')
    mailr = client()
    try:
        mailr.shows('status ready')
        mailr.type('ask when does the offer end?')
        mailr.shows('Waiting for your OK')
        window.see('to use your Slyy server?', 'permission')
        window.click('Don')
        mailr.shows('error grantDenied')
        window.see('Not allowed', 'not-allowed')

        step('the user lets it ask again and allows it')
        window.click('Let ')
        window.see('No apps yet')
        mailr.type('ask when does the offer end?')
        mailr.shows('Waiting for your OK')
        window.see('to use your Slyy server?')
        window.click('Allow')
        shown = mailr.shows('text Looking.', 'text', 'draft Dear Anna', 'done')
        if not any('valid until May' in line for line in shown):
            raise Failed(f'no answer in {shown}')
        window.see('Allowed', 'allowed')

        step('stop an answer')
        mailr.type('stop wait for me')
        mailr.shows('text Looking.', 'stopped')
        tls.until(lambda: server.seen('cancelled') == 1, 'the server does not hear that the user stopped')

        step('the network fails and comes back')
        server.cut()
        mailr.shows('status slyyNotConnected')
        window.see('Not connected', 'no-network')
        server.is_cut = False
        mailr.shows('status ready', seconds=90)
        window.see('Connected')
        mailr.type('ask the offer again')
        mailr.shows('done')

        step('the server restarts, with a new certificate for the same key')
        server.show(own, own.certificate())
        mailr.shows('status slyyNotConnected', 'status ready', seconds=90)

        step('Haven restarts, as after a crash')
        subprocess.run(['pkill', '-9', '-x', 'havend'], check=True)
        mailr.shows('status ready', seconds=90)
        mailr.type('ask the offer again')
        mailr.shows('done')
        count('pairings', 1, server.seen('paired'))

        step('the user takes the permission away')
        window.click('Remove')
        window.see('No apps yet', 'permission-removed')
        mailr.type('ask the offer again')
        mailr.shows('Waiting for your OK')
        window.see('to use your Slyy server?')
        window.click('Allow')
        mailr.shows('done')

        step('another server answers at the address')
        spoken = server.spoken
        server.show(other, other.certificate())
        window.see('Connect this Mac again', 'other-server')
        count('sent to another server', spoken, server.spoken)
        server.show(own, own.certificate())

        step('a used code does not help, a new one does')
        pair(first)
        window.see('The server did not accept this code', 'used-code')
        pair(code())
        mailr.shows('status ready', seconds=90)
        count('pairings', 2, server.seen('paired'))

        step('the server removes this Mac')
        server.remove_devices()
        window.see('This Mac is no longer connected', 'removed')
        pair(code())
        mailr.shows('status ready', seconds=90)
        mailr.type('ask the offer again')
        mailr.shows('done')
        window.see('Allowed', 'connected-again')
    finally:
        mailr.process.kill()
    if any(secret in LOG.read_text(errors='replace') for secret in ('ppt1.', 'pdt1.', first, CONTRACT)):
        raise Failed('the log contains a credential or a mail')


def main():
    _, _, program, team, pictures = sys.argv
    if os.environ.get('RUNNER_ENVIRONMENT') != 'github-hosted':
        raise SystemExit('only on a GitHub-hosted runner')
    if APP.exists() or AGENT.exists():
        raise SystemExit('Haven is already installed here')
    pathlib.Path(pictures).mkdir(parents=True, exist_ok=True)
    folder = pathlib.Path(tempfile.mkdtemp())
    server = Server(folder)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    subprocess.run(['swiftc', HERE / 'window.swift', '-o', folder / 'window'], check=True)
    window = Window(folder / 'window', pathlib.Path(pictures))
    try:
        journey(window, lambda: Mailr(program, team), server, tls.Key(folder, 'own'), tls.Key(folder, 'other'))
    except Failed as failure:
        window.picture('failed')
        print('\n'.join(LOG.read_text(errors='replace').splitlines()[-20:]) if LOG.exists() else 'no log', file=sys.stderr)
        raise SystemExit(f'::error::small journey: {failure}')
    finally:
        subprocess.run([APP / 'Contents/MacOS/havend', 'call', 'link/unpair'], input='{}', capture_output=True, text=True)
        subprocess.run(['osascript', '-e', 'quit app id "ai.slyy.haven"'], capture_output=True)
        subprocess.run(['launchctl', 'bootout', f'gui/{os.getuid()}/ai.slyy.havend'], capture_output=True)
        AGENT.unlink(missing_ok=True)
        shutil.rmtree(DATA, ignore_errors=True)
        shutil.rmtree(APP, ignore_errors=True)
        server.shutdown()
    print('small journey: all steps passed')


if __name__ == '__main__':
    main()
