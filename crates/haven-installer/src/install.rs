//! What has to be done so that this user has a running Haven that is at least
//! as new as the one in this app.
//!
//! Every step can be the last one (the Mac is switched off, the app is quit):
//! the next app that starts looks at what is there and goes on from it.

use crate::{agent, os, version::compare};
use haven_core::{json, json::Value, rpc};
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{BufReader, Read, Seek, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::{io::AsRawFd, net::UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

const APP: &str = "Slyy Haven.app";
/// Of this program and of the Haven it carries: both come from one build.
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// How long a started Haven may take to answer. The first start waits for
/// macOS to make the folder of the socket.
const START: Duration = Duration::from_secs(20);
/// A version that did not start here is tried again after this time.
const PAUSE: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    /// Haven runs and is at least as new as the one in this app.
    Ready,
    /// An older Haven runs and could not be replaced.
    Older,
    /// The user has turned Haven off in System Settings, Login Items.
    TurnedOff,
    Failed,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Ready => "ready",
            State::Older => "older",
            State::TurnedOff => "off",
            State::Failed => "failed",
        }
    }
}

pub struct Mac {
    home: PathBuf,
    applications: PathBuf,
    socket: PathBuf,
}

/// Haven's app and its version, with a valid signature.
struct Installed {
    app: PathBuf,
    version: String,
}

impl Mac {
    pub fn this() -> Result<Mac, String> {
        let home = os::home().ok_or("this user has no home folder")?;
        let team = os::team()
            .ok_or("a build without a Team ID cannot check signatures and installs nothing")?;
        Ok(Mac {
            socket: home.join(format!(
                "Library/Group Containers/{team}.ai.slyy/haven.sock"
            )),
            applications: os::applications(),
            home,
        })
    }

    pub fn ensure(&self) -> Result<State, String> {
        // One at a time: the installer of another app waits here, and then
        // finds the work done.
        let mut lock = self.lock()?;
        let program = fs::read_to_string(self.agent())
            .ok()
            .and_then(|p| agent::program(&p));
        let running = self.running_version();
        if let (Some(p), Some(v)) = (&program, &running) {
            // Installed without the app (docs/install_macos.md).
            if app_of(p).is_none() && compare(v, VERSION).is_ge() {
                return Ok(State::Ready);
            }
        }

        let found = self.find(program.as_deref());
        let mut state = State::Ready;
        let haven = match found {
            Some(h) if compare(&h.version, VERSION).is_ge() => h,
            Some(h) if gave_up(&mut lock) => {
                state = State::Older;
                h
            }
            older => match self.put(older.as_ref()) {
                Ok(app) => Installed {
                    app,
                    version: VERSION.into(),
                },
                Err(e) => {
                    let Some(h) = older else { return Err(e) };
                    os::log(&format!("keeping {}: {e}", h.version));
                    state = State::Older;
                    h
                }
            },
        };

        // The work folder is there from a replacement until its first start: what
        // runs until then is the copy that was replaced.
        let replaced = work_folder(&haven.app).exists();
        if !replaced && program == Some(haven.program()) && running.as_ref() == Some(&haven.version)
        {
            return Ok(state);
        }
        if os::turned_off(&self.agent()) {
            self.clean(&haven.app);
            return Ok(State::TurnedOff);
        }
        let result = match self.start(&haven) {
            Ok(()) => Ok(state),
            Err(_) if os::turned_off(&self.agent()) => Ok(State::TurnedOff),
            Err(e) => self.go_back(&haven, &mut lock, &e).map(|()| State::Older),
        };
        self.clean(&haven.app);
        result
    }

    fn agent(&self) -> PathBuf {
        self.home
            .join(format!("Library/LaunchAgents/{}.plist", agent::LABEL))
    }

    fn data(&self) -> PathBuf {
        self.home.join("Library/Application Support/Slyy Haven")
    }

    /// Held until the file is closed, also when this process dies. The file
    /// names the version that did not start here, if any.
    fn lock(&self) -> Result<File, String> {
        make_folder(&self.data())?;
        let path = self.data().join("installer.lock");
        let mut options = OpenOptions::new();
        options
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600);
        let file = options.open(&path).map_err(|e| at(&path, e))?;
        while unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() != std::io::ErrorKind::Interrupted {
                return Err(at(&path, e));
            }
        }
        Ok(file)
    }

    /// The newest Haven on this Mac: where the agent starts it, for all users
    /// or for this one.
    fn find(&self, program: Option<&Path>) -> Option<Installed> {
        let places = [
            program.and_then(app_of),
            Some(self.shared()),
            Some(self.own()),
        ];
        let mut best: Option<Installed> = None;
        for app in places.into_iter().flatten() {
            let Some(version) = os::signed_version(&app) else {
                continue;
            };
            if best
                .as_ref()
                .is_none_or(|b| compare(&version, &b.version).is_gt())
            {
                best = Some(Installed { app, version });
            }
        }
        best
    }

    fn shared(&self) -> PathBuf {
        self.applications.join(APP)
    }

    fn own(&self) -> PathBuf {
        self.home.join("Applications").join(APP)
    }

    /// Puts the Haven of this app in the place of `older`, or else in the
    /// Applications folder: this user's own if they may not write to the other.
    fn put(&self, older: Option<&Installed>) -> Result<PathBuf, String> {
        if let Some(older) = older {
            return self.put_at(&older.app);
        }
        self.put_at(&self.shared()).or_else(|e| {
            os::log(&e);
            self.put_at(&self.own())
        })
    }

    fn put_at(&self, app: &Path) -> Result<PathBuf, String> {
        let work = work_folder(app);
        remove(&work)?;
        make_folder(work.parent().ok_or("no folder")?)?;
        // Only this user can look or write into it.
        DirBuilder::new()
            .mode(0o700)
            .create(&work)
            .map_err(|e| at(&work, e))?;
        self.move_in(&work, app).inspect_err(|_| self.clean(app))?;
        os::register(app);
        os::log(&format!("installed {VERSION} at {}", app.display()));
        Ok(app.into())
    }

    fn move_in(&self, work: &Path, app: &Path) -> Result<(), String> {
        let new = work.join(APP);
        // With the modes of the archive, whatever this user's umask is: others
        // use the app too. macOS has checked the app this one came in, and the
        // signature below is a stricter check than for a download.
        run(
            os::TAR,
            &[
                "-xpf".as_ref(),
                os::packed()?.as_ref(),
                "-C".as_ref(),
                work.as_ref(),
            ],
        )?;
        match os::signed_version(&new) {
            Some(v) if v == VERSION => {}
            _ => return Err("the Haven in this app is damaged or not signed by Slyy".into()),
        }
        // In one step: there is never a moment without a complete Haven. The one
        // that was there stays in the work folder until the new one runs.
        let moved = if app.symlink_metadata().is_ok() {
            os::swap(&new, app)
        } else {
            fs::rename(&new, app)
        };
        moved.map_err(|e| at(app, e))
    }

    /// Writes the agent, loads it and waits until this very version answers.
    fn start(&self, haven: &Installed) -> Result<(), String> {
        let log = self.home.join("Library/Logs/Slyy Haven/havend.log");
        for file in [&self.agent(), &log, &self.socket] {
            make_folder(file.parent().ok_or("no folder")?)?;
        }
        let text = agent::plist(&haven.program(), &haven.version, &self.socket, &log);
        write(&self.agent(), text.as_bytes())?;
        self.link_program(haven)?;

        let domain = format!("gui/{}", unsafe { libc::getuid() });
        let _ = run(
            os::LAUNCHCTL,
            &[
                "bootout".as_ref(),
                format!("{domain}/{}", agent::LABEL).as_ref(),
            ],
        );
        let end = Instant::now() + START;
        let mut loaded = Err(String::new());
        while Instant::now() < end {
            // Until the old one is gone, loading fails.
            if loaded.is_err() {
                loaded = run(
                    os::LAUNCHCTL,
                    &["bootstrap".as_ref(), domain.as_ref(), self.agent().as_ref()],
                );
            }
            if loaded.is_ok() && self.running_version().as_ref() == Some(&haven.version) {
                return Ok(());
            }
            sleep(Duration::from_millis(200));
        }
        loaded.and(Err(format!(
            "{} does not answer; see {}",
            haven.version,
            log.display()
        )))
    }

    /// Where an install without the app keeps its program. People use it as a
    /// command, so it leads to the one in the app from now on.
    fn link_program(&self, haven: &Installed) -> Result<(), String> {
        let path = self.data().join("bin/havend");
        if path.symlink_metadata().is_err() {
            return Ok(());
        }
        let new = path.with_extension("new");
        let _ = fs::remove_file(&new);
        std::os::unix::fs::symlink(haven.program(), &new)
            .and_then(|()| fs::rename(&new, &path))
            .map_err(|e| at(&path, e))
    }

    /// `haven` does not start: takes back the version that was there before.
    fn go_back(&self, haven: &Installed, lock: &mut File, why: &str) -> Result<(), String> {
        let before = work_folder(&haven.app).join(APP);
        let version = match os::signed_version(&before) {
            Some(v) if haven.version == VERSION && compare(&v, VERSION).is_lt() => v,
            _ => return Err(why.into()),
        };
        os::log(&format!("going back to {version}: {why}"));
        os::swap(&before, &haven.app).map_err(|e| at(&haven.app, e))?;
        os::register(&haven.app);
        let _ = lock
            .set_len(0)
            .and_then(|()| lock.rewind())
            .and_then(|()| lock.write_all(VERSION.as_bytes()));
        self.start(&Installed {
            app: haven.app.clone(),
            version,
        })
    }

    fn clean(&self, app: &Path) {
        if let Err(e) = remove(&work_folder(app)) {
            os::log(&e);
        }
    }

    /// The version of the Haven that answers on the socket. launchd starts it
    /// for this question if it does not run.
    fn running_version(&self) -> Option<String> {
        let mut socket = UnixStream::connect(&self.socket).ok()?;
        socket.set_read_timeout(Some(START / 2)).ok()?;
        let hello = Value::obj([
            ("protocol", Value::str(rpc::PROTOCOL)),
            (
                "app",
                Value::obj([("name", Value::str("Slyy Haven Installer"))]),
            ),
        ]);
        rpc::write_message(&mut socket, &rpc::request(1, "haven/initialize", hello)).ok()?;
        let answer = rpc::read_message(&mut BufReader::new(socket), &mut Vec::new()).ok()??;
        let answer = json::parse(&answer).ok()?;
        Some(
            answer
                .get("result")?
                .get("server")?
                .get("version")?
                .as_str()?
                .to_string(),
        )
    }
}

impl Installed {
    fn program(&self) -> PathBuf {
        self.app.join("Contents/MacOS/havend")
    }
}

/// The app a program is in; `None` for an install without the app.
fn app_of(program: &Path) -> Option<PathBuf> {
    program
        .ends_with("Contents/MacOS/havend")
        .then(|| program.ancestors().nth(3).map(Into::into))?
}

/// Next to the app, so that moving it is one step. Named after the user:
/// another one's leftovers cannot be removed.
fn work_folder(app: &Path) -> PathBuf {
    app.with_file_name(format!(".Slyy Haven.{}", unsafe { libc::getuid() }))
}

/// This version did not start here a short time ago.
fn gave_up(lock: &mut File) -> bool {
    let mut version = String::new();
    let age = lock
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok());
    lock.read_to_string(&mut version).is_ok()
        && version == VERSION
        && age.is_some_and(|a| a < PAUSE)
}

fn run(program: &str, arguments: &[&std::ffi::OsStr]) -> Result<(), String> {
    match Command::new(program).args(arguments).output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!(
            "{program}: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        Err(e) => Err(format!("{program}: {e}")),
    }
}

fn make_folder(path: &Path) -> Result<(), String> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
        .map_err(|e| at(path, e))
}

/// All of it or nothing.
fn write(path: &Path, data: &[u8]) -> Result<(), String> {
    let new = path.with_extension("new");
    let _ = fs::remove_file(&new);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&new)
        .and_then(|mut f| f.write_all(data).and_then(|()| f.sync_all()))
        .and_then(|()| fs::rename(&new, path))
        .map_err(|e| at(path, e))
}

fn remove(path: &Path) -> Result<(), String> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(at(path, e)),
        _ => Ok(()),
    }
}

fn at(path: &Path, e: std::io::Error) -> String {
    format!("{}: {e}", path.display())
}
