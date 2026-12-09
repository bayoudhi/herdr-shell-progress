mod args;
mod command;
mod config;
mod label;
mod lock;
mod osc;
mod osc_watch;
mod proto;
mod socket;
mod state;
mod watch;

/// Closes every descriptor above stderr that the shell handed down.
///
/// The hook starts the watcher in the background with only fds 1 and 2
/// redirected. If it fires while bash has a pipeline's pipe open, the watcher
/// inherits both ends. It outlives the pipeline's first command, so the reader
/// never sees EOF, and the prompt that would signal the watcher to exit cannot
/// return until the reader does: `ls | grep x` hangs for good.
///
/// Nothing the watcher needs is inherited; it opens its own sockets later.
fn close_inherited_fds() {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        // Linux 5.9+. Older kernels return ENOSYS and fall through.
        let done = unsafe { libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0u32) };
        if done == 0 {
            return;
        }
    }
    let limit = unsafe { libc::sysconf(libc::_SC_OPEN_MAX) };
    let limit = if limit < 0 { 1024 } else { limit.min(65536) } as libc::c_int;
    for fd in 3..limit {
        unsafe { libc::close(fd) };
    }
}

fn main() {
    // This process inherits the pane's tty. Anything written to stdout or stderr
    // lands in the middle of the user's shell session, so a bad invocation exits
    // silently rather than printing usage.
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let code = match args::invocation(&argv) {
        Some(args::Invocation::Watch(a)) => {
            close_inherited_fds();
            watch::run(a)
        }
        Some(args::Invocation::Finish(f)) => watch::finish(f),
        None => 0,
    };
    std::process::exit(code);
}
