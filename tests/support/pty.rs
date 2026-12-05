#![cfg(unix)]

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{FromRawFd, RawFd};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// How long a single PTY interaction (awaiting text, or waiting for exit) may
/// take before the test gives up and fails.
///
/// The budget only guards against real hangs; the tests assert behavior (step
/// text order, exit codes), never wall-clock time. A healthy run needs well
/// under a second idle and a few seconds while the whole suite runs in
/// parallel, so the budget is deliberately generous: scheduling and fork/exec
/// storms on a busy machine must not turn into a flaky failure, while an
/// actual hang still fails well within a minute (#49).
const STEP_BUDGET: Duration = Duration::from_secs(30);

/// How long the reader thread may take to observe EOF once the child is gone.
const READER_DRAIN_BUDGET: Duration = Duration::from_secs(5);

pub struct PtyStep {
    pub await_text: &'static str,
    pub send: &'static str,
}

pub struct PtyOutput {
    pub status: Option<ExitStatus>,
    pub output: String,
}

/// Kills and reaps the child on every exit path, including the `wait_for`
/// panic path, so a failing PTY test can never leak an orphaned `tcamp` or
/// harness process still holding the PTY slave side (#49). Killing the child
/// also closes the slave descriptors, which is what lets the reader thread see
/// EOF and finish instead of spinning forever on the master.
struct ChildGuard(std::process::Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn run_pty(mut command: Command, steps: &[PtyStep]) -> PtyOutput {
    let (master, slave) = open_pty();
    let slave = unsafe { File::from_raw_fd(slave) };
    command
        .stdin(Stdio::from(slave.try_clone().expect("clone pty slave")))
        .stdout(Stdio::from(slave.try_clone().expect("clone pty slave")))
        .stderr(Stdio::from(slave));

    let mut child = ChildGuard(command.spawn().expect("spawn command on a pty"));
    drop(command);
    let mut reader = unsafe { File::from_raw_fd(master) };
    let writer_fd = unsafe { libc::dup(master) };
    assert!(writer_fd >= 0, "dup pty master");
    let mut writer = unsafe { File::from_raw_fd(writer_fd) };

    let buffer = Arc::new(Mutex::new(Vec::new()));
    let reader_buffer = Arc::clone(&buffer);
    let reader_thread = thread::spawn(move || {
        let mut chunk = [0u8; 1024];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => reader_buffer
                    .lock()
                    .expect("pty buffer lock")
                    .extend_from_slice(&chunk[..read]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    });

    let mut cursor = 0;
    for step in steps {
        cursor = wait_for(&buffer, step.await_text, cursor, STEP_BUDGET);
        writer
            .write_all(step.send.as_bytes())
            .expect("write pty input");
        writer.flush().expect("flush pty input");
    }

    let status = wait_for_exit(&mut child.0, STEP_BUDGET);
    drop(writer);
    join_reader(reader_thread, &buffer);
    let output = String::from_utf8_lossy(&buffer.lock().expect("pty buffer lock")).into_owned();

    PtyOutput { status, output }
}

fn wait_for(buffer: &Arc<Mutex<Vec<u8>>>, needle: &str, start: usize, timeout: Duration) -> usize {
    let deadline = Instant::now() + timeout;
    loop {
        let snapshot = buffer.lock().expect("pty buffer lock").clone();
        let text = String::from_utf8_lossy(&snapshot);
        if let Some(index) = text[start..].find(needle) {
            return start + index + needle.len();
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for {needle:?}; output so far: {text:?}");
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn wait_for_exit(child: &mut std::process::Child, timeout: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().expect("poll pty child") {
            return Some(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// Joins the reader thread within `READER_DRAIN_BUDGET`. The child is dead by
/// the time this runs (reaped or killed), so the PTY slave side is closed and
/// the reader normally hits EOF immediately. If it has not, some process
/// outside this test still holds a slave descriptor — fail loudly (bounded,
/// with the transcript so far) rather than hang the suite or silently return
/// truncated output (#49).
fn join_reader(handle: JoinHandle<()>, buffer: &Arc<Mutex<Vec<u8>>>) {
    let deadline = Instant::now() + READER_DRAIN_BUDGET;
    while !handle.is_finished() {
        if Instant::now() >= deadline {
            let snapshot = buffer.lock().expect("pty buffer lock");
            let text = String::from_utf8_lossy(&snapshot);
            panic!(
                "pty reader did not observe EOF within {READER_DRAIN_BUDGET:?}; \
                 a stray process may still hold the pty; output so far: {text:?}"
            );
        }
        thread::sleep(Duration::from_millis(5));
    }
    handle.join().expect("join pty reader");
}

fn open_pty() -> (RawFd, RawFd) {
    let mut master: RawFd = -1;
    let mut slave: RawFd = -1;
    let mut window = libc::winsize {
        ws_row: 24,
        ws_col: 80,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let result = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::addr_of_mut!(window),
        )
    };
    assert_eq!(result, 0, "openpty failed: {}", io::Error::last_os_error());
    (master, slave)
}
