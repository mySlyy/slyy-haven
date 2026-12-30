//! Running one of the system's own programs.

use std::ffi::{CStr, CString};

/// Start `prog` with `args`, output discarded, and return its process id.
/// posix_spawn instead of std::process::Command: Command costs ~30 KB of the
/// size budget.
pub fn spawn(prog: &CStr, args: &[&str]) -> Result<libc::pid_t, String> {
    let mut held = Vec::new();
    let mut argv = vec![prog.as_ptr() as *mut libc::c_char];
    for a in args {
        let a = CString::new(*a).map_err(|_| "argument contains NUL")?;
        argv.push(a.as_ptr() as *mut libc::c_char);
        held.push(a);
    }
    argv.push(std::ptr::null_mut());
    // launchctl and open need no environment.
    let envp: [*mut libc::c_char; 1] = [std::ptr::null_mut()];
    unsafe {
        let mut fa: libc::posix_spawn_file_actions_t = std::mem::zeroed();
        libc::posix_spawn_file_actions_init(&mut fa);
        for fd in [1, 2] {
            libc::posix_spawn_file_actions_addopen(
                &mut fa,
                fd,
                c"/dev/null".as_ptr(),
                libc::O_WRONLY,
                0,
            );
        }
        let mut pid: libc::pid_t = 0;
        let rc = libc::posix_spawn(
            &mut pid,
            prog.as_ptr(),
            &fa,
            std::ptr::null(),
            argv.as_ptr(),
            envp.as_ptr(),
        );
        libc::posix_spawn_file_actions_destroy(&mut fa);
        if rc != 0 {
            return Err(format!("cannot start a system program ({rc})"));
        }
        Ok(pid)
    }
}

/// Wait for a started program; its exit code, or -1 when a signal ended it.
pub fn wait(pid: libc::pid_t) -> Result<i32, String> {
    let mut status = 0;
    while unsafe { libc::waitpid(pid, &mut status, 0) } < 0 {
        if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            return Err("wait failed".into());
        }
    }
    Ok(if libc::WIFEXITED(status) {
        libc::WEXITSTATUS(status)
    } else {
        -1
    })
}

#[cfg(test)]
mod tests {
    use super::{spawn, wait};

    #[test]
    fn exit_codes_and_missing_programs() {
        let sh = |script| wait(spawn(c"/bin/sh", &["-c", script])?);
        assert_eq!(sh("exit 3"), Ok(3));
        assert_eq!(sh("kill -9 $$"), Ok(-1));
        assert!(spawn(c"/nonexistent", &[]).is_err());
    }
}
