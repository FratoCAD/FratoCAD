//! Kernel calls run on threads of our own: SolidCore recurses deeply, and Windows gives an
//! application's main thread a stack of only 1 MiB.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use solidcore_ops::cancel::{CancelToken, within};

use crate::{KernelError, Result};

/// SolidCore asks for 8 MiB. Memory is only committed as deep as the stack is really used.
const STACK: usize = 16 << 20;
const MOST_THREADS: usize = 8;

/// So often whoever waits looks whether the work is still wanted.
const LOOK: Duration = Duration::from_millis(20);

type Job = Box<dyn FnOnce() + Send>;

static QUEUE: LazyLock<Sender<Job>> = LazyLock::new(start);

/// Runs `job` on a kernel thread and waits for it. A panic in it becomes an error. A job must not
/// call this itself, or all threads could end up waiting for each other.
pub(crate) fn run<T: Send + 'static>(
    job: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    run_until(job, &AtomicBool::new(false))
}

/// The same, but the kernel stops at its next check once `stop` is set, and the answer is an error then.
pub(crate) fn run_until<T: Send + 'static>(
    job: impl FnOnce() -> Result<T> + Send + 'static,
    stop: &AtomicBool,
) -> Result<T> {
    let (answer, waiting) = channel();
    let token = CancelToken::new();
    let own = token.clone();
    let guarded = move || {
        let result = catch_unwind(AssertUnwindSafe(|| within(&own, job)))
            .unwrap_or_else(|panic| Err(KernelError::Internal(message(panic.as_ref()))));
        // Sending fails only if the caller is gone, and then nobody needs the result.
        let _ = answer.send(result);
    };
    let lost = || KernelError::Internal("no kernel thread is running".into());
    QUEUE.send(Box::new(guarded)).map_err(|_| lost())?;
    loop {
        match waiting.recv_timeout(LOOK) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Disconnected) => return Err(lost()),
            Err(RecvTimeoutError::Timeout) if stop.load(Ordering::Relaxed) => token.cancel(),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn start() -> Sender<Job> {
    let (queue, jobs) = channel::<Job>();
    let jobs = Arc::new(Mutex::new(jobs));
    let threads = thread::available_parallelism().map_or(1, |count| count.get().min(MOST_THREADS));
    for index in 0..threads {
        let jobs = Arc::clone(&jobs);
        // Without any thread the queue closes, and `run` reports that.
        let _ = thread::Builder::new()
            .name(format!("kernel-{index}"))
            .stack_size(STACK)
            .spawn(move || {
                while let Some(job) = next(&jobs) {
                    job();
                }
            });
    }
    queue
}

fn next(jobs: &Mutex<Receiver<Job>>) -> Option<Job> {
    jobs.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .recv()
        .ok()
}

fn message(panic: &(dyn Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(ToString::to_string)
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "no reason given".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_becomes_an_error_and_the_threads_live_on() {
        for _ in 0..MOST_THREADS * 2 {
            let result: Result<()> = run(|| panic!("deliberate"));
            assert_eq!(result, Err(KernelError::Internal("deliberate".into())));
        }
        assert_eq!(run(|| Ok(7)), Ok(7));
    }

    #[test]
    fn a_job_can_use_eight_mebibytes_of_stack() {
        /// Calls itself until it is that deep, and returns the depth in bytes.
        #[inline(never)]
        fn dive(start: usize) -> usize {
            let page = std::hint::black_box([0u8; 4096]);
            let depth = start.saturating_sub(page.as_ptr() as usize);
            if depth < 8 << 20 {
                dive(start).max(usize::from(page[0]))
            } else {
                depth
            }
        }
        let depth = run(|| {
            let start = 0u8;
            Ok(dive(&raw const start as usize))
        });
        assert!(depth.unwrap() >= 8 << 20);
    }

    /// Work of the kernel that would go on for ever ends once nobody wants it, and with an error.
    #[test]
    fn work_that_is_stopped_ends() {
        let stop = AtomicBool::new(false);
        let work = || {
            while !solidcore_ops::cancel::is_cancelled() {
                thread::sleep(Duration::from_millis(1));
            }
            Err::<(), _>(KernelError::Internal("cancelled".into()))
        };
        thread::scope(|scope| {
            let waiting = scope.spawn(|| run_until(work, &stop));
            stop.store(true, Ordering::Relaxed);
            assert!(waiting.join().unwrap().is_err());
        });
    }
}
