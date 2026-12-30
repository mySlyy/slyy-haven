#!/usr/bin/env python3
"""Haven as it comes with another Slyy app, on a real Mac.

Two small sandboxed apps (scripts/installer_host.swift) carry the installer as
Mailr and Writer do. Real: Apple's signature check, XPC, the sandbox, launchd, the
folders and Haven itself. Not shown here: what macOS asks a person, because a
runner may do more than a user's Mac allows (docs/desktop_apps.md).

It installs Haven for the current user and changes /Applications, so it runs only
on GitHub's throwaway runners.
usage: scripts/installer_check.py prepare <SlyyHavenInstaller.xpc> "<Slyy Haven.app>" <folder> <Team ID> <keychain>
       scripts/installer_check.py run <that folder> <Team ID> <havend 0.1.0>"""
import os
import pathlib
import plistlib
import shutil
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).parent
HOME = pathlib.Path.home()
NAME = "Slyy Haven.app"
SHARED, OWN = pathlib.Path("/Applications") / NAME, HOME / "Applications" / NAME
AGENT = HOME / "Library/LaunchAgents/ai.slyy.havend.plist"
DATA = HOME / "Library/Application Support/Slyy Haven"
LABEL = f"gui/{os.getuid()}/ai.slyy.havend"
OLDER = "0.0.9"


def sh(*command, **more) -> str:
    done = subprocess.run([str(c) for c in command], capture_output=True, text=True, **more)
    if done.returncode:
        raise RuntimeError(f"{command[0]}: {done.stdout}{done.stderr}")
    return done.stdout.strip()


# ---- Before the signing certificate is removed ----

def prepare(service, haven, folder, team, keychain):
    folder = pathlib.Path(folder)
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)

    def sign(what, groups=False, sandbox=False):
        rights = folder / "rights.plist"
        rights.write_bytes(plistlib.dumps({
            **({"com.apple.security.application-groups": [f"{team}.ai.slyy"]} if groups else {}),
            **({"com.apple.security.app-sandbox": True} if sandbox else {})}))
        sh("codesign", "--force", "--options", "runtime", "--timestamp", "--sign", "Developer ID Application",
           "--keychain", keychain, "--entitlements", rights, what)

    program = folder / "host"
    sh("swiftc", "-O", HERE / "installer_host.swift", "-o", program)

    def host(name, service):
        contents = folder / f"{name}.app/Contents"
        (contents / "MacOS").mkdir(parents=True)
        shutil.copy(program, contents / "MacOS/host")
        (contents / "Info.plist").write_bytes(plistlib.dumps({
            "CFBundleExecutable": "host", "CFBundleIdentifier": f"ai.slyy.haven.check.{name.lower()}",
            "CFBundlePackageType": "APPL", "CFBundleShortVersionString": "1", "LSUIElement": True}))
        sh("ditto", service, contents / "XPCServices/SlyyHavenInstaller.xpc")
        sign(contents.parent, groups=True, sandbox=True)

    host("First", service)
    host("Second", service)

    older = folder / "older" / NAME
    sh("ditto", haven, older)
    info = plistlib.loads((older / "Contents/Info.plist").read_bytes())
    info["CFBundleShortVersionString"] = OLDER
    (older / "Contents/Info.plist").write_bytes(plistlib.dumps(info))
    (older / "Contents/CodeResources").unlink(missing_ok=True)  # the ticket of the real one
    sign(older)

    # Same name, identifier and version, but nobody's signature.
    foreign = folder / "foreign" / NAME
    sh("ditto", haven, foreign)
    sh("codesign", "--force", "--sign", "-", foreign)
    wrong = folder / "wrong.xpc"
    sh("ditto", service, wrong)
    sh("tar", "-cJf", wrong / "Contents/Resources/Slyy Haven.tar.xz", "-C", foreign.parent, NAME,
       env={**os.environ, "COPYFILE_DISABLE": "1"})
    sign(wrong, groups=True)
    host("Wrong", wrong)
    shutil.copytree(haven, folder / "haven" / NAME, symlinks=True)


# ---- On a Mac without Haven ----

class Check:
    def __init__(self, folder, team, bare):
        self.folder, self.team, self.bare = pathlib.Path(folder), team, bare
        self.version = self.version_of(self.folder / "haven" / NAME)

    def start(self, app="First"):
        return subprocess.Popen([self.folder / f"{app}.app/Contents/MacOS/host", self.team], stdout=subprocess.PIPE, text=True)

    def expect(self, want, app="First"):
        got = self.start(app).communicate(timeout=120)[0].strip()
        if got != want:
            raise AssertionError(f"{app}: '{got}', not '{want}'")

    def version_of(self, app):
        file = app / "Contents/Info.plist"
        return plistlib.loads(file.read_bytes())["CFBundleShortVersionString"] if file.exists() else None

    def pid(self):
        lines = subprocess.run(["launchctl", "print", LABEL], capture_output=True, text=True).stdout.splitlines()
        return next((line.split()[-1] for line in lines if line.strip().startswith("pid = ")), None)

    def good(self, app=SHARED):
        """An app started, and this very Haven runs, once, unchanged."""
        self.expect(f"ready sandboxed {self.version}")
        sh("codesign", "--verify", "--strict", "--deep", app)
        sh("spctl", "--assess", "--type", "execute", app)
        sh("diff", "-r", self.folder / "haven" / NAME, app)
        program = plistlib.loads(AGENT.read_bytes())["ProgramArguments"][0]
        assert program == str(app / "Contents/MacOS/havend"), program
        assert len(sh("pgrep", "-x", "havend").split()) == 1, "more than one havend"
        assert "com.apple.quarantine" not in sh("xattr", "-r", app), "marked as a download"
        rest = [p for p in app.parent.iterdir() if p.name.startswith(".Slyy")]
        assert not rest, rest

    def put(self, which, app=SHARED):
        shutil.rmtree(app, ignore_errors=True)
        sh("ditto", self.folder / which / NAME, app)

    def remove(self):
        subprocess.run(["launchctl", "bootout", LABEL], capture_output=True)
        for path in (SHARED, OWN, DATA, HOME / "Library/Logs/Slyy Haven"):
            shutil.rmtree(path, ignore_errors=True)
        AGENT.unlink(missing_ok=True)

    # ---- What happens on a user's Mac ----

    def two_apps_start_at_once_without_haven(self):
        apps = [self.start("First"), self.start("Second"), self.start("First"), self.start("Second")]
        said = {p.communicate(timeout=120)[0].strip() for p in apps}
        assert said == {f"ready sandboxed {self.version}"}, said
        self.good()

    def the_next_start_changes_nothing(self):
        before = (self.pid(), SHARED.stat().st_ino)
        self.good()
        assert (self.pid(), SHARED.stat().st_ino) == before

    def older_one_is_updated_and_keeps_its_data(self):
        self.put("older")
        sh(SHARED / "Contents/MacOS/havend", "config", "slyyd", "127.0.0.1:9")
        before, kept = self.pid(), (DATA / "config.json").read_bytes()
        self.good()
        assert self.pid() != before and (DATA / "config.json").read_bytes() == kept

    def damaged_one_is_repaired(self):
        with open(SHARED / "Contents/MacOS/SlyyHaven", "ab") as f:
            f.write(b"x")
        self.good()

    def one_without_our_signature_is_replaced(self):
        self.put("foreign")
        self.good()

    def wrong_payload_is_refused(self):
        self.remove()
        said = self.start("Wrong").communicate(timeout=120)[0]
        assert said.startswith("failed sandboxed errno-"), said
        assert not SHARED.exists() and not OWN.exists() and not AGENT.exists()

    def the_first_haven_is_taken_over(self):
        self.remove()
        sh(self.bare, "install")
        self.good()
        assert os.readlink(DATA / "bin/havend") == str(SHARED / "Contents/MacOS/havend")

    def stopped_one_is_started(self):
        sh("launchctl", "bootout", LABEL)
        self.good()

    def interrupted_at_any_time(self):
        for i in range(10):
            self.put("older")
            app = self.start()
            time.sleep(0.05 + i * 0.12)
            subprocess.run(["pkill", "-9", "-x", "SlyyHavenInstaller"], check=False)
            app.communicate(timeout=60)
            assert self.version_of(SHARED) in (OLDER, self.version)
            sh("codesign", "--verify", "--strict", "--deep", SHARED)
            self.good()

    def user_without_rights_gets_an_own_copy(self):
        self.remove()
        sh("sudo", "chmod", "go-w", "/Applications")
        try:
            assert not os.access("/Applications", os.W_OK), "this user may still write there"
            self.good(OWN)
        finally:
            sh("sudo", "chmod", "g+w", "/Applications")

    def an_app_is_removed_and_then_haven(self):
        self.remove()
        self.good()
        shutil.move(self.folder / "Second.app", tempfile.mkdtemp())
        self.good()
        sh(SHARED / "Contents/MacOS/havend", "uninstall")
        shutil.rmtree(SHARED)
        self.good()

    def run(self):
        assert os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted", "only on a GitHub-hosted runner"
        steps = [self.two_apps_start_at_once_without_haven, self.the_next_start_changes_nothing,
                 self.older_one_is_updated_and_keeps_its_data, self.damaged_one_is_repaired,
                 self.one_without_our_signature_is_replaced, self.wrong_payload_is_refused,
                 self.the_first_haven_is_taken_over, self.stopped_one_is_started, self.interrupted_at_any_time,
                 self.user_without_rights_gets_an_own_copy, self.an_app_is_removed_and_then_haven]
        failed = 0
        self.remove()
        for step in steps:
            since = time.monotonic()
            try:
                step()
                print(f"ok   {step.__name__} ({time.monotonic() - since:.1f} s)", flush=True)
            except Exception as e:  # one run should show everything
                failed += 1
                print(f"::error::{step.__name__}: {type(e).__name__} {e}", flush=True)
                print(subprocess.run(["log", "show", "--last", "1m", "--style", "compact", "--predicate",
                                      'process == "SlyyHavenInstaller"'], capture_output=True, text=True).stdout[-3000:])
        self.remove()
        print(f"installer: {len(steps) - failed} of {len(steps)}")
        return failed > 0


if __name__ == "__main__":
    if sys.argv[1] == "prepare":
        prepare(*sys.argv[2:])
    else:
        sys.exit(Check(*sys.argv[2:]).run())
