//! The queue between the server threads and the application thread.
//!
//! The command host lives on the application's thread and is not `Send`. The server never touches
//! it. It puts a closure into this queue; the application runs the queued closures when it calls
//! [`Bridge::serve`], on its own thread, and the answer goes back to the waiting request.
//!
//! - A request has a time limit. If it is still waiting in the queue when the limit ends, it is
//!   withdrawn and never runs. If it already runs, the limit ends the wait only: the command
//!   finishes and its effect stays; [`BridgeError::TimedOut`] says so.
//! - A request that the client cancels is withdrawn in the same way.
//! - [`Bridge::close`] (and dropping the bridge) fails every waiting request at once, so a closing
//!   application never waits for the server and the server never waits for the application.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU8, Ordering},
    },
    time::Duration,
};

use frato_command::CommandHost;
use tokio::sync::oneshot;

/// Why a request to the host did not produce an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BridgeError {
    /// The application closed or no longer serves requests.
    #[error("the application is closing")]
    Closed,
    /// The time limit ended. `started` tells whether the host had already begun the work, in which
    /// case its effect may still happen or have happened.
    #[error("the time limit ended")]
    TimedOut { started: bool },
    /// The client withdrew the request.
    #[error("the request was cancelled")]
    Cancelled,
    /// Too many requests are waiting for the application.
    #[error("too many requests are waiting")]
    Busy,
}

const QUEUED: u8 = 0;
const RUNNING: u8 = 1;
const ABANDONED: u8 = 2;

type Work = Box<dyn FnOnce(&mut dyn CommandHost) + Send>;

struct Job {
    state: Arc<AtomicU8>,
    work: Work,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    closed: bool,
}

type Wake = Arc<dyn Fn() + Send + Sync>;

struct Shared {
    queue: Mutex<Queue>,
    arrived: Condvar,
    wake: Option<Wake>,
    capacity: usize,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Settings of a [`Bridge`].
#[derive(Clone)]
pub struct BridgeConfig {
    /// How many requests may wait at the same time. Further ones fail with [`BridgeError::Busy`].
    pub capacity: usize,
    /// Called from a server thread whenever a request arrives, to wake the application, for
    /// example by asking the window for a repaint. It must return quickly and must not call
    /// back into the bridge.
    pub wake: Option<Wake>,
}

impl Default for BridgeConfig {
    fn default() -> Self {
        Self {
            capacity: 256,
            wake: None,
        }
    }
}

impl std::fmt::Debug for BridgeConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BridgeConfig")
            .field("capacity", &self.capacity)
            .field("wake", &self.wake.is_some())
            .finish()
    }
}

/// The application's end. Keep it on the thread that owns the host.
pub struct Bridge {
    shared: Arc<Shared>,
}

impl Bridge {
    pub fn new(config: BridgeConfig) -> Self {
        Self {
            shared: Arc::new(Shared {
                queue: Mutex::new(Queue::default()),
                arrived: Condvar::new(),
                wake: config.wake,
                capacity: config.capacity.max(1),
            }),
        }
    }

    /// The server's end. Cheap to clone, usable from any thread.
    pub fn client(&self) -> HostClient {
        HostClient {
            shared: self.shared.clone(),
        }
    }

    /// Runs the requests that are waiting, at most `limit` of them, and returns how many ran.
    /// Call it once per frame, or in a loop when there is no window. It never blocks.
    pub fn serve_some(&self, host: &mut dyn CommandHost, limit: usize) -> usize {
        let mut served = 0;
        while served < limit {
            let job = self.shared.lock().jobs.pop_front();
            let Some(job) = job else { break };
            let claimed = job
                .state
                .compare_exchange(QUEUED, RUNNING, Ordering::AcqRel, Ordering::Acquire)
                .is_ok();
            if claimed {
                (job.work)(host);
                served += 1;
            }
        }
        served
    }

    /// Runs all waiting requests, but at most 64 per call so that a frame stays short.
    pub fn serve(&self, host: &mut dyn CommandHost) -> usize {
        self.serve_some(host, 64)
    }

    /// For programs without a window: waits up to `timeout` for a request, then serves what is
    /// waiting. Returns early when the bridge is closed.
    pub fn wait_and_serve(&self, host: &mut dyn CommandHost, timeout: Duration) -> usize {
        {
            let mut queue = self.shared.lock();
            if queue.jobs.is_empty() && !queue.closed {
                queue = self
                    .shared
                    .arrived
                    .wait_timeout(queue, timeout)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
            drop(queue);
        }
        self.serve(host)
    }

    /// Fails every waiting and future request with [`BridgeError::Closed`].
    pub fn close(&self) {
        self.shared.lock().closed = true;
        self.refuse();
    }

    /// Fails the waiting requests with [`BridgeError::Closed`], but not later ones: the application is about to close and
    /// may still stay.
    pub fn refuse(&self) {
        let dropped: Vec<Job> = self.shared.lock().jobs.drain(..).collect();
        self.shared.arrived.notify_all();
        // Dropping the work drops the senders of the answers; the waiting requests see `Closed`.
        drop(dropped);
    }

    pub fn is_closed(&self) -> bool {
        self.shared.lock().closed
    }

    /// How many requests are waiting (withdrawn ones do not count).
    pub fn pending(&self) -> usize {
        self.shared
            .lock()
            .jobs
            .iter()
            .filter(|job| job.state.load(Ordering::Acquire) == QUEUED)
            .count()
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.close();
    }
}

/// The server's end of the bridge.
#[derive(Clone)]
pub struct HostClient {
    shared: Arc<Shared>,
}

/// Marks the request as withdrawn when the waiting future is dropped before it finished.
struct Withdraw {
    state: Arc<AtomicU8>,
    done: bool,
}

impl Drop for Withdraw {
    fn drop(&mut self) {
        if !self.done {
            let _ =
                self.state
                    .compare_exchange(QUEUED, ABANDONED, Ordering::AcqRel, Ordering::Acquire);
        }
    }
}

impl HostClient {
    pub fn is_closed(&self) -> bool {
        self.shared.lock().closed
    }

    /// Queues `work`, waits for the application to run it and returns its result. Dropping the
    /// returned future withdraws the request if it has not started.
    pub(crate) async fn call<R, F>(&self, limit: Duration, work: F) -> Result<R, BridgeError>
    where
        R: Send + 'static,
        F: FnOnce(&mut dyn CommandHost) -> R + Send + 'static,
    {
        let (sender, receiver) = oneshot::channel();
        let state = Arc::new(AtomicU8::new(QUEUED));
        let job = Job {
            state: state.clone(),
            work: Box::new(move |host| {
                let _ = sender.send(work(host));
            }),
        };
        {
            let mut queue = self.shared.lock();
            if queue.closed {
                return Err(BridgeError::Closed);
            }
            if queue.jobs.len() >= self.shared.capacity {
                // Withdrawn requests only take room until the application looks at them.
                queue
                    .jobs
                    .retain(|job| job.state.load(Ordering::Acquire) != ABANDONED);
            }
            if queue.jobs.len() >= self.shared.capacity {
                return Err(BridgeError::Busy);
            }
            queue.jobs.push_back(job);
        }
        self.shared.arrived.notify_one();
        if let Some(wake) = &self.shared.wake {
            let wake = wake.clone();
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || wake()));
        }

        let mut guard = Withdraw {
            state: state.clone(),
            done: false,
        };
        let outcome = tokio::time::timeout(limit, receiver).await;
        guard.done = true;
        match outcome {
            Ok(Ok(value)) => Ok(value),
            Ok(Err(_)) => Err(BridgeError::Closed),
            Err(_) => {
                // The limit ended. Withdraw the job if the application has not taken it yet.
                let withdrawn = state
                    .compare_exchange(QUEUED, ABANDONED, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok();
                Err(BridgeError::TimedOut {
                    started: !withdrawn,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use frato_command::{
        CommandError, CommandSpec, DocumentState, ElementView, JointView, Outcome,
    };
    use serde_json::Value;

    /// A host that has nothing; the bridge tests only need something to hand to `serve`.
    struct DemoHost;

    impl DemoHost {
        fn new() -> Self {
            Self
        }
    }

    impl CommandHost for DemoHost {
        fn specs(&self) -> &[CommandSpec] {
            &[]
        }
        fn available(&self, id: &str) -> Result<(), CommandError> {
            Err(CommandError::Unknown(id.into()))
        }
        fn execute(&mut self, id: &str, _: &Value) -> Result<Outcome, CommandError> {
            Err(CommandError::Unknown(id.into()))
        }
        fn document(&self) -> DocumentState {
            DocumentState::default()
        }
        fn elements(&self) -> Vec<ElementView> {
            Vec::new()
        }
        fn joints(&self) -> Vec<JointView> {
            Vec::new()
        }
    }

    fn runtime() -> tokio::runtime::Runtime {
        match tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => panic!("runtime: {error}"),
        }
    }

    #[test]
    fn a_request_that_is_already_running_reports_that_it_started() {
        let bridge = Bridge::new(BridgeConfig::default());
        let client = bridge.client();
        let rt = runtime();
        let mut host = DemoHost::new();
        // On a busy computer the time can be over before the host looks, and then the request is withdrawn: once more.
        let result = (0..100).find_map(|_| {
            let (gave_up, wait) = std::sync::mpsc::channel::<()>();
            let answer = std::thread::scope(|scope| {
                let caller = scope.spawn(|| {
                    // Goes when the caller has its answer, so that the work never ends before that.
                    let _gave_up = gave_up;
                    rt.block_on(client.call(Duration::from_millis(100), move |_| {
                        let _ = wait.recv_timeout(Duration::from_secs(60));
                        1
                    }))
                });
                while bridge.serve(&mut host) == 0 && !caller.is_finished() {
                    std::thread::sleep(Duration::from_millis(2));
                }
                caller.join()
            });
            match answer {
                Ok(Err(BridgeError::TimedOut { started: false })) => None,
                other => Some(other),
            }
        });
        assert!(matches!(
            result,
            Some(Ok(Err(BridgeError::TimedOut { started: true })))
        ));
    }

    #[test]
    fn a_full_queue_says_busy_and_withdrawn_requests_free_their_room() {
        let bridge = Bridge::new(BridgeConfig {
            capacity: 1,
            wake: None,
        });
        let client = bridge.client();
        let rt = runtime();
        let first = rt.block_on(client.call(Duration::from_millis(10), |_| 1));
        assert!(first.is_err());
        // The first one was withdrawn, so its place is free again.
        let second = rt.block_on(client.call(Duration::from_millis(10), |_| 1));
        assert_eq!(second, Err(BridgeError::TimedOut { started: false }));
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| rt.block_on(client.call(Duration::from_secs(10), |_| 1)));
            while bridge.pending() == 0 {
                std::thread::sleep(Duration::from_millis(2));
            }
            let other = runtime().block_on(client.call(Duration::from_millis(10), |_| 1));
            assert_eq!(other, Err(BridgeError::Busy));
            bridge.close();
            let _ = waiting.join();
        });
    }
}
