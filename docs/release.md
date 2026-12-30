# Releasing Slyy Haven for macOS

What ships is `slyy-haven-<version>-mac-apple-silicon.dmg`: one signed, notarized `Slyy Haven.app` with `havend` inside. The `macos` CI job builds, tests, signs, notarizes and staples it; a release publishes that very file. The same app, packed in an installer, goes into the other Slyy apps ([desktop_apps.md](desktop_apps.md)).

## Checklist

1. Version in `Cargo.toml` (the app takes it from there), `cargo update --workspace` in the root and in `fuzz/`, commit `release: <version>`. Every build that leaves the CI for somebody’s Mac needs a version of its own: the app replaces the running service only when the version differs, so an update with the same number leaves the old service running. The number must also be higher than that of every build before: the other Slyy apps replace only an older Haven.
2. The CI run of that commit is green, including **Lifecycle check**, **Installer check**, **Window check** and **Journey check** (they run only on GitHub-hosted runners, so not while `SLYY_MACOS_RUNNER` points at the self-hosted Mac).
3. Look at the artifacts `slyy-haven-screens` (every screen, English and German, light and dark, plain and Retina) and `slyy-haven-window` (setup, pairing, permissions and trouble in the running app).
4. Try the artifact `slyy-haven-mac-apple-silicon` on a real Mac that has never had Haven, with a standard (not admin) account if possible. Transfer it so that macOS treats it as a download (browser, AirDrop):
   - [ ] opens without a Gatekeeper warning beyond "downloaded from the internet"
   - [ ] opened from the disk image, it asks to be moved to Applications
   - [ ] Set Up Haven works; Login Items lists it as "Slyy Haven"
   - [ ] pairing with the DART works; the local network question, if any, names Slyy Haven
   - [ ] Mailr's request opens the window; Allow, Remove and Don’t Allow take effect in Mailr
   - [ ] an expired code, a used code and a DART that is off give the right advice
   - [ ] network off and on, sleep, restart of the Mac and of the DART: connected again without a click
   - [ ] removed at the DART: "This Mac is no longer connected", and a new code repairs it
   - [ ] switched off in Login Items: "Haven is turned off"
   - [ ] VoiceOver and keyboard alone get through setup and a permission request
   - [ ] uninstall removes agent, support folder and app
   - [ ] a Slyy app with the installer in it, started on a Mac with the previous Haven: Haven is updated, and macOS asks nothing
5. On a Mac with the previous release and a pairing: replace the app, open it once. Pairing and permissions are still there, and no Keychain question appears.
6. Publish on a GitHub release at that commit: the DMG and its `.sha256`, the same DMG as `SlyyHaven.dmg` (stable link `releases/latest/download/SlyyHaven.dmg`), `havend-<version>-macos-arm64.zip` with its `.sha256` from the artifact `havend-macos-arm64`, and `slyy-haven-installer-<version>.zip` with its `.sha256` from `slyy-haven-mac-apple-silicon`. A candidate is a pre-release tagged `v<version>-rc.<n>`.
7. Set `HAVEN_VERSION` and `HAVEN_SHA256` in `build.yml` of the other Slyy apps. Their next release brings this Haven along. They take only releases, no candidates.

## Rollback

With other Slyy apps on the Mac, an older Haven stays only until one of them starts. For everybody, publish the old code under a higher version. On one Mac without them: replace the app with the previous version and open it once: it installs the `havend` it contains. For a version before the app (0.2.0 and older) run its `./havend install`, which takes over from the app's copy; then move the app to the Trash. `config.json`, `grants.json` and the Keychain entry have the same format in all of these versions.

Never delete a published release. Mark a bad one as pre-release, so that `latest` points at the one before.

## What the DART needs

Haven trusts a server only if macOS trusts its certificate for that host name and, when the pairing code carries pins, if the key matches (hub ADR 0005). There is no switch to skip this, and the app does not install certificates.

- **Production.** A certificate from a public certificate authority for the DART's own DNS name. Nothing has to be done on the Mac. A DART that cannot be reached from the internet can get one through the DNS-01 challenge.
- **Company certificate authority.** The company's device management installs its root certificate on the Macs. Users do nothing.
- **Internal test**, while the DART has neither of these. For named test Macs only and never part of instructions to users:
  1. Make an authority for this test on a computer that is not the DART, valid for as long as the test takes, and issue the DART's certificate with it. The authority's key stays there; the DART gets only its own key and certificate.
  2. An administrator installs the authority's certificate on each test Mac after comparing its SHA-256 fingerprint with the original. The Mac then trusts it for this one name and for TLS only:

     ```sh
     sudo security add-trusted-cert -d -r trustRoot -p ssl -s dart.example.com -k /Library/Keychains/System.keychain haven-test.pem
     ```

  3. After the test, run `sudo security remove-trusted-cert -d haven-test.pem`, delete the certificate from the System keychain and destroy the authority's key.
