//! Build status goes to stderr. The spinner owns its line only during the pipeline.
use crate::terminal as ui;
use std::{
    io::{self, Write},
    sync::Mutex,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

pub(crate) fn timed(rebuild: bool, work: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    if !ui::err() {
        return timed_to(io::stderr(), rebuild, work);
    }
    if !rebuild {
        eprintln!("{}\n", ui::heading());
    }
    let start = Instant::now();
    let result = work();
    let elapsed = start.elapsed();
    let action = if rebuild { "Rebuild" } else { "Build" };
    if result.is_ok() {
        eprintln!(
            "  {} {action} complete in {elapsed:.2?}\n",
            ui::paint("32", "✓")
        );
    } else {
        eprintln!(
            "  {} {action} failed after {elapsed:.2?}",
            ui::paint("31", "✗")
        );
    }
    result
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

/// `GLINT_BUILD_TIMING=1` reports how long the pipeline spent in each phase.
fn phase_timing_enabled() -> bool {
    std::env::var_os("GLINT_BUILD_TIMING").as_deref() == Some(std::ffi::OsStr::new("1"))
}

pub(crate) fn phases<T>(work: impl FnOnce(&dyn Fn(&'static str)) -> T) -> T {
    let timing = phase_timing_enabled();
    let interactive = ui::err();
    if !interactive && !timing {
        return work(&|_| {});
    }

    let started = Instant::now();
    let marks = Mutex::new(Vec::<(&'static str, Instant)>::new());
    let record = |phase: &'static str| {
        if timing {
            marks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((phase, Instant::now()));
        }
    };
    let result = if interactive {
        thread::scope(|scope| {
            let (tx, rx) = mpsc::channel::<&'static str>();
            scope.spawn(move || {
                let mut phase = "Loading configuration";
                let mut stderr = io::stderr();
                for frame in ['|', '/', '-', '\\'].into_iter().cycle() {
                    let _ = write!(stderr, "\r\x1b[2K  {frame} {phase}");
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
                record(phase);
                let _ = tx.send(phase);
            })
        })
    } else {
        work(&record)
    };
    if timing {
        let marks = marks.into_inner().unwrap_or_else(|e| e.into_inner());
        let finished = Instant::now();
        let mut out = io::stderr().lock();
        let wall = finished.saturating_duration_since(started);
        let _ = writeln!(out, "GLINT_BUILD_TIMING wall={:.3}ms", ms(wall));
        for (i, (phase, at)) in marks.iter().enumerate() {
            let end = marks.get(i + 1).map_or(finished, |(_, next)| *next);
            let _ = writeln!(
                out,
                "GLINT_BUILD_TIMING {phase}={:.3}ms",
                ms(end.saturating_duration_since(*at))
            );
        }
    }
    result
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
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
