//! Build status goes to stderr. The spinner owns its line only during the pipeline.
use std::{
    io::{self, IsTerminal, Write},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

pub(crate) fn timed(rebuild: bool, work: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    timed_to(io::stderr(), rebuild, work)
}

fn timed_to(
    mut log: impl Write,
    rebuild: bool,
    work: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let start = Instant::now();
    let (action, done) = if rebuild {
        ("Rebuilding", "Rebuilt")
    } else {
        ("Building", "Done")
    };
    let _ = writeln!(log, "{action}...");
    let result = work();
    let elapsed = start.elapsed();
    match &result {
        Ok(()) => {
            let _ = writeln!(log, "{done} in {elapsed:.2?}");
        }
        Err(err) => {
            let label = if rebuild { "Rebuild" } else { "Build" };
            let _ = writeln!(log, "{label} failed after {elapsed:.2?} ({:?})", err.kind());
        }
    }
    result
}

pub(crate) fn phases<T>(work: impl FnOnce(&dyn Fn(&'static str)) -> T) -> T {
    if !io::stderr().is_terminal() {
        return work(&|_| {});
    }
    thread::scope(|scope| {
        let (tx, rx) = mpsc::channel::<&'static str>();
        scope.spawn(move || {
            let mut phase = "Loading configuration";
            let mut stderr = io::stderr();
            for frame in ['|', '/', '-', '\\'].into_iter().cycle() {
                let _ = write!(stderr, "\r\x1b[2K{frame} {phase}");
                match rx.recv_timeout(Duration::from_millis(100)) {
                    Ok(next) => phase = next,
                    Err(RecvTimeoutError::Timeout) => (),
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
            let _ = write!(stderr, "\r\x1b[2K");
        });
        // Dropping the sender wakes the worker even on error or unwind.
        work(&|phase| {
            let _ = tx.send(phase);
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_status_distinguishes_build_and_rebuild() {
        for (rebuild, start, done) in [
            (false, "Building...", "Done in "),
            (true, "Rebuilding...", "Rebuilt in "),
        ] {
            let mut log = Vec::new();
            let mut calls = 0;
            timed_to(&mut log, rebuild, || {
                calls += 1;
                Ok(())
            })
            .unwrap();
            assert_eq!(calls, 1);
            let text = String::from_utf8(log).unwrap();
            assert!(!text.contains(['\r', '\x1b']));
            let mut lines = text.lines();
            assert_eq!(lines.next(), Some(start));
            let duration = lines.next().unwrap().strip_prefix(done).unwrap();
            assert!(duration.ends_with('s'));
            assert_eq!(lines.next(), None);
        }
    }

    #[test]
    fn failed_rebuild_returns_error_without_logging_details() {
        let mut log = Vec::new();
        let err =
            timed_to(&mut log, true, || Err(io::Error::other("sensitive detail"))).unwrap_err();
        assert_eq!(err.to_string(), "sensitive detail");
        let text = String::from_utf8(log).unwrap();
        assert!(text.starts_with("Rebuilding...\nRebuild failed after "));
        assert!(!text.contains("sensitive detail") && !text.contains("Rebuilt in"));
    }
}
