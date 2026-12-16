use std::{
    io,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

// Each index belongs to one worker. The slot moves ownership without cloning inputs.
pub(super) fn map<T: Send, U: Send, S>(
    items: Vec<T>,
    jobs: usize,
    init: impl Fn() -> S + Sync,
    work: impl Fn(&mut S, usize, T) -> io::Result<U> + Sync,
) -> io::Result<Vec<U>> {
    let workers = jobs.min(items.len());
    if workers <= 1 {
        let mut state = init();
        return items
            .into_iter()
            .enumerate()
            .map(|(i, t)| work(&mut state, i, t))
            .collect();
    }
    let slots: Vec<_> = items
        .into_iter()
        .map(|item| Mutex::new((Some(item), None)))
        .collect();
    let next = AtomicUsize::new(0);
    thread::scope(|scope| -> io::Result<()> {
        for _ in 0..workers {
            thread::Builder::new()
                .stack_size(8 * 1024 * 1024)
                .spawn_scoped(scope, || {
                    let mut state = init();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(slot) = slots.get(i) else { break };
                        let mut slot = slot.lock().unwrap();
                        let result = work(&mut state, i, slot.0.take().unwrap());
                        slot.1 = Some(result);
                    }
                })?;
        }
        Ok(())
    })?;
    slots
        .into_iter()
        .map(|slot| slot.into_inner().unwrap().1.unwrap())
        .collect()
}
