//! The watcher must not hold on to descriptors it inherits from the shell.
//!
//! A shell hook starts the watcher in the background while bash has a
//! pipeline's pipe open. The hook's `>/dev/null 2>&1` closes only fds 1 and 2,
//! so a watcher that keeps the rest holds the pipe's write end until the prompt
//! returns, and the prompt cannot return until the reader sees EOF. `ls | grep`
//! then hangs forever, whatever `timeout` is wrapped around `ls`.

use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

/// Descriptor number the pipe's write end is handed to the watcher on.
const INHERITED_FD: libc::c_int = 9;

#[test]
fn watcher_releases_inherited_pipe_write_end() {
    let dir = tempfile::tempdir().unwrap();

    let mut fds = [0 as libc::c_int; 2];
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    let (read_end, write_end) = (fds[0], fds[1]);

    let mut child = unsafe {
        Command::new(env!("CARGO_BIN_EXE_herdr-shell-progress"))
            .args(["watch", "--pane", "w0:p0", "--shell-pid"])
            .arg(std::process::id().to_string())
            .args(["--start-now", "--state-dir"])
            .arg(dir.path())
            .env("HERDR_SOCKET_PATH", dir.path().join("no.sock"))
            .env("HERDR_PLUGIN_CONFIG_DIR", dir.path())
            .env("HSP_KEYLOCK_BIN", dir.path().join("no-keylock"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .pre_exec(move || {
                // dup2 clears close-on-exec on the new descriptor, so this is
                // an fd the watcher inherits exactly as it would from bash.
                if libc::dup2(write_end, INHERITED_FD) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            })
            .spawn()
            .unwrap()
    };

    // Drop the test's own copy of the write end; only the watcher may hold it.
    unsafe { libc::close(write_end) };

    let mut pfd = libc::pollfd {
        fd: read_end,
        events: libc::POLLIN,
        revents: 0,
    };
    let timeout = Duration::from_secs(5).as_millis() as libc::c_int;
    let ready = unsafe { libc::poll(&mut pfd, 1, timeout) };

    // EOF only proves the watcher let go if the watcher is still running.
    let still_running = child.try_wait().unwrap().is_none();
    child.kill().ok();
    child.wait().ok();
    unsafe { libc::close(read_end) };

    assert!(
        still_running,
        "watcher exited before the check could mean anything"
    );
    assert_eq!(
        ready, 1,
        "watcher is still holding the inherited pipe write end after 5s"
    );
}
