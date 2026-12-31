//! How much a plan may try. It is counted in steps and never in time, so that the same list gets the same plan on every
//! computer and with every load.

/// So many things that take so many steps each.
pub fn spent_on(count: u64, steps: u64) -> u64 {
    count.saturating_mul(steps)
}

/// Divides the steps among those who ask for them: who asks for little gets it, the others share the rest evenly.
pub fn share(asked: &[u64], steps: u64) -> Vec<u64> {
    let mut order: Vec<(u64, usize)> = asked.iter().copied().zip(0..).collect();
    order.sort_unstable();
    let mut open = steps;
    let mut shares = vec![0; asked.len()];
    for (done, (own, at)) in order.iter().enumerate() {
        let part = open / (asked.len() - done) as u64;
        let part = part.min(*own);
        open -= part;
        if let Some(share) = shares.get_mut(*at) {
            *share = part;
        }
    }
    shares
}

/// What the function makes of each of these, in their order. Every one is made on its own, so the number of threads
/// changes nothing in the result.
pub fn each<S: Sync, T: Send>(all: &[S], one: &(impl Fn(&S) -> T + Sync)) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, |count| count.get().min(8));
    std::thread::scope(|scope| {
        let workers = (0..threads.min(all.len())).map(|from| {
            let own = all.iter().skip(from).step_by(threads);
            let work = move || own.map(one).collect::<Vec<T>>();
            // Without a thread the work is done here.
            std::thread::Builder::new()
                .spawn_scoped(scope, work.clone())
                .map_err(|_| work)
        });
        let workers: Vec<_> = workers.collect();
        let mut made: Vec<std::vec::IntoIter<T>> = Vec::new();
        for worker in workers {
            let own = match worker {
                Ok(worker) => worker.join().unwrap_or_default(),
                Err(work) => work(),
            };
            made.push(own.into_iter());
        }
        // Back in the order that they came in.
        let rows = (0..all.len().div_ceil(threads)).flat_map(|_| {
            let row = made.iter_mut().filter_map(Iterator::next);
            row.collect::<Vec<_>>()
        });
        rows.collect()
    })
}
