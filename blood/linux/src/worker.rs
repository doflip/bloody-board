//! Calls to the core, away from GTK's main thread.
//!
//! The core answers a call when it is done, which takes seconds while another program holds the data
//! file's lock. So the main thread never calls it: it hands a job to one of two threads and gets the
//! answer as a future on its own loop. Each thread has its own connection to the file and does its
//! jobs in the order in which they were given. One only reads, the other one writes. Reading needs
//! no lock, so the board, the history and other projects can be opened while a save still waits.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, mpsc};
use std::thread::{Builder, JoinHandle};

use futures_channel::oneshot;

use crate::bridge::{Bridge, BridgeError, FileId, STOPPED, file_at};
use crate::lock;

/// Gets the connection, or why there is none.
type Job = Box<dyn FnOnce(Result<&Bridge, &BridgeError>) + Send>;

/// As much as the main thread has.
const STACK: usize = 8 * 1024 * 1024;

struct Worker {
    /// `None` once no more jobs are taken.
    jobs: RefCell<Option<mpsc::Sender<Job>>>,
    thread: Cell<Option<JoinHandle<()>>>,
}

impl Worker {
    /// The thread opens the file when its first job comes, and again with a later job if that failed.
    /// Jobs that have not begun when `quit` is set are dropped.
    fn start(
        name: &str,
        quit: Arc<AtomicBool>,
        open: impl Fn() -> Result<Bridge, BridgeError> + Send + 'static,
    ) -> Self {
        let (jobs, todo) = mpsc::channel::<Job>();
        let work = move || {
            let mut opened: Option<Bridge> = None;
            for job in todo {
                if quit.load(Ordering::Relaxed) {
                    break;
                }
                let bridge = match opened.take().map_or_else(&open, Ok) {
                    Ok(bridge) => bridge,
                    Err(err) => {
                        job(Err(&err));
                        continue;
                    }
                };
                job(Ok(&bridge));
                if bridge.is_lost() {
                    break;
                }
                opened = Some(bridge);
            }
        };
        let thread = Builder::new().name(name.into()).stack_size(STACK);
        // Without a thread every job is dropped, which is an answer too.
        let thread = thread.spawn(work).ok();
        Self {
            jobs: RefCell::new(Some(jobs)),
            thread: Cell::new(thread),
        }
    }

    /// Hands over `job` at once. If the thread ends before the job does, because of a trap or a bug,
    /// the answer is an error.
    fn run<T, E, J>(&self, job: J) -> impl Future<Output = Result<T, E>> + use<T, E, J>
    where
        J: FnOnce(&Bridge) -> Result<T, E> + Send + 'static,
        T: Send + 'static,
        E: From<BridgeError> + Send + 'static,
    {
        let (answer, answered) = oneshot::channel();
        let job: Job = Box::new(move |bridge| {
            let result = match bridge {
                Ok(bridge) => job(bridge),
                Err(err) => Err(err.clone().into()),
            };
            // Nobody waits for it once the window is gone.
            let _ = answer.send(result);
        });
        if let Some(jobs) = &*self.jobs.borrow() {
            // A thread that has ended drops the job, and `answer` with it.
            let _ = jobs.send(job);
        }
        async {
            let stopped = |_| Err(BridgeError::local("panic", STOPPED).into());
            answered.await.unwrap_or_else(stopped)
        }
    }

    fn finish(&self) {
        self.jobs.take();
        if let Some(thread) = self.thread.take() {
            // It has reported its panic already.
            let _ = thread.join();
        }
    }
}

/// The data file, as the main thread sees it.
pub struct Core {
    reader: Worker,
    writer: Worker,
    quit: Arc<AtomicBool>,
    writes: Cell<usize>,
}

impl Core {
    pub fn start(location: Result<String, BridgeError>) -> Self {
        let quit = Arc::new(AtomicBool::new(false));
        // The writer must not touch another file than the one that is shown.
        let file: Arc<OnceLock<Option<FileId>>> = Arc::default();
        let (place, shown, stop) = (location.clone(), Arc::clone(&file), Arc::clone(&quit));
        let reader = Worker::start("read", Arc::clone(&quit), move || {
            let mut bridge = Bridge::open(place.as_deref().map_err(Clone::clone)?)?;
            bridge.stop_with(Arc::clone(&stop));
            shown.get_or_init(|| bridge.file());
            Ok(bridge)
        });
        let writer = Worker::start("write", Arc::clone(&quit), move || {
            let place = location.as_deref().map_err(Clone::clone)?;
            if file.get().is_some_and(|file| *file != file_at(place)) {
                let message =
                    format!("The data file {place} was moved or replaced while it was open.");
                return Err(BridgeError::local("storage", message));
            }
            Bridge::open(place)
        });
        Self {
            reader,
            writer,
            quit,
            writes: Cell::new(0),
        }
    }

    /// Runs `job` after all earlier reads. It must not write.
    pub fn read<T, E, J>(&self, job: J) -> impl Future<Output = Result<T, E>> + use<T, E, J>
    where
        J: FnOnce(&Bridge) -> Result<T, E> + Send + 'static,
        T: Send + 'static,
        E: From<BridgeError> + Send + 'static,
    {
        self.reader.run(job)
    }

    /// Runs `job` after all earlier writes. It is never repeated or cut off.
    pub async fn write<T, E, J>(&self, job: J) -> Result<T, E>
    where
        J: FnOnce(&Bridge) -> Result<T, E> + Send + 'static,
        T: Send + 'static,
        E: From<BridgeError> + Send + 'static,
    {
        let job = |bridge: &Bridge| {
            let answer = job(bridge);
            if bridge.is_lost() {
                // Nothing here writes any more, but other programs have to.
                lock::free(bridge.location());
            }
            answer
        };
        let answer = self.writer.run(job).await;
        self.writes.set(self.writes.get() + 1);
        answer
    }

    /// The number of writes that were answered. What was read while it changed may be older than what
    /// was written.
    pub fn writes(&self) -> usize {
        self.writes.get()
    }

    /// Ends both threads. A job that has begun to write is waited for, a read ends with its next
    /// call, and the others do not begin.
    pub fn finish(&self) {
        self.quit.store(true, Ordering::Relaxed);
        self.reader.finish();
        self.writer.finish();
    }
}

/// Merges requests for the same work: while one round of it runs, all new requests wait for one more.
#[derive(Default)]
pub struct Rounds {
    asked: RefCell<Vec<oneshot::Sender<()>>>,
    urgent: Cell<bool>,
    running: Cell<bool>,
}

/// The requests that a round serves. They learn that it is over when this is dropped.
pub struct Round {
    pub urgent: bool,
    _asked: Vec<oneshot::Sender<()>>,
}

impl Rounds {
    /// Asks for a round that has not begun yet. The answer comes when it is over.
    pub fn ask(&self, urgent: bool) -> oneshot::Receiver<()> {
        let (over, wait) = oneshot::channel();
        self.asked.borrow_mut().push(over);
        self.urgent.set(self.urgent.get() || urgent);
        wait
    }

    /// Whether the caller has to do the rounds, because nobody does them now.
    pub fn begin(&self) -> bool {
        !self.running.replace(true)
    }

    /// The next round, or `None` when there are no more requests.
    pub fn next(&self) -> Option<Round> {
        let asked = self.asked.take();
        self.running.set(!asked.is_empty());
        (!asked.is_empty()).then(|| Round {
            urgent: self.urgent.take(),
            _asked: asked,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::Receiver;
    use std::time::{Duration, Instant};

    use gtk4::glib::MainContext;

    use crate::state::BoardState;

    struct File(std::path::PathBuf);

    impl File {
        fn new(name: &str) -> Self {
            let folder = format!("bloody-board-worker-{name}-{}", std::process::id());
            let folder = std::env::temp_dir().join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn path(&self) -> String {
            self.0.join("store.db").to_str().unwrap().to_string()
        }

        fn sql(&self, sql: &str) -> String {
            let mut sqlite = std::process::Command::new("sqlite3");
            let out = sqlite.arg(self.path()).arg(sql).output().unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        }
    }

    impl Drop for File {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn wait<T>(future: impl Future<Output = T>) -> T {
        MainContext::new().block_on(future)
    }

    fn storage(message: &str) -> BridgeError {
        BridgeError::local("storage", message)
    }

    /// Keeps the thread busy until the sender is used or dropped.
    fn block(until: Receiver<()>) -> impl FnOnce(&Bridge) -> Result<(), BridgeError> {
        move |_| {
            let _ = until.recv();
            Ok(())
        }
    }

    #[test]
    fn the_core_works_on_other_threads_and_reads_while_it_writes() {
        const TASKS: usize = 150;
        let file = File::new("threads");
        let core = Core::start(Ok(file.path()));
        let lane = |bridge: &Bridge| -> Result<_, BridgeError> {
            Ok(bridge.lanes(&bridge.projects(false)?[0].id)?[0].clone())
        };
        let main = std::thread::current().id();
        wait(async {
            core.write(move |bridge| {
                assert_ne!(std::thread::current().id(), main);
                bridge.create_project("Threads", None)
            })
            .await
            .unwrap();
            let lane = core.read(lane).await.unwrap().id;
            let write = async {
                for at in 0..TASKS {
                    let lane = lane.clone();
                    let create =
                        move |b: &Bridge| b.create_task(&lane, &format!("Task {at}"), true);
                    core.write(create).await.unwrap();
                }
                // An error of the core comes through as it is.
                let err = core.write(|b| b.create_task("nowhere", "No", true)).await;
                assert_eq!(err.unwrap_err().kind, "not_found");
            };
            let read = async {
                let (mut seen, mut versions) = (0, 0);
                while seen < TASKS {
                    let state = core.read(|bridge| BoardState::read(bridge, None)).await;
                    let state = state.unwrap().unwrap();
                    assert!(state.tasks.len() >= seen && state.data_version >= versions);
                    (seen, versions) = (state.tasks.len(), state.data_version);
                }
            };
            both(write, read).await;
        });
        core.finish();
        assert_eq!(file.sql("PRAGMA integrity_check").trim(), "ok");
        assert_eq!(file.sql("SELECT count(*) FROM task").trim(), "150");
    }

    async fn both(a: impl Future<Output = ()>, b: impl Future<Output = ()>) {
        let (mut a, mut b) = (Box::pin(a), Box::pin(b));
        let (mut a_done, mut b_done) = (false, false);
        std::future::poll_fn(|context| {
            a_done = a_done || a.as_mut().poll(context).is_ready();
            b_done = b_done || b.as_mut().poll(context).is_ready();
            if a_done && b_done {
                std::task::Poll::Ready(())
            } else {
                std::task::Poll::Pending
            }
        })
        .await;
    }

    #[test]
    fn jobs_run_in_order_and_reads_do_not_wait_for_writes() {
        let core = Core::start(Ok(String::new()));
        let (go, stop) = mpsc::channel();
        let slow = core.writer.run(block(stop));
        let (order, done) = mpsc::channel();
        let jobs: Vec<_> = (0..20)
            .map(|at| {
                let order = order.clone();
                core.writer.run(move |_| {
                    order.send(at).unwrap();
                    Ok::<_, BridgeError>(at)
                })
            })
            .collect();
        wait(core.read(|bridge| bridge.projects(false))).unwrap();
        assert!(done.try_recv().is_err());
        drop(go);
        wait(slow).unwrap();
        // The order in which the answers are asked for does not matter.
        for (at, job) in jobs.into_iter().enumerate().rev() {
            assert_eq!(wait(job).unwrap(), at);
        }
        assert_eq!(
            done.try_iter().collect::<Vec<_>>(),
            (0..20).collect::<Vec<_>>()
        );
    }

    #[test]
    fn what_was_read_before_a_write_was_answered_is_known_to_be_old() {
        let core = Core::start(Ok(String::new()));
        let (go, stop) = mpsc::channel();
        let asked_at = core.writes();
        let read = core.read(block(stop));
        // A failure counts too: the core may not know whether it has written.
        let failed = wait(core.write(|_| Err::<(), _>(storage("Failed."))));
        assert!(failed.is_err());
        drop(go);
        wait(read).unwrap();
        assert_ne!(core.writes(), asked_at);
    }

    #[test]
    fn a_file_that_does_not_open_answers_every_job_and_is_tried_again() {
        let file = File::new("later");
        std::fs::write(file.path(), "not a database").unwrap();
        let core = Core::start(Ok(file.path()));
        for _ in 0..2 {
            let err = wait(core.read(|bridge| bridge.projects(false))).unwrap_err();
            assert!(
                err.message.contains("is not a Bloody Board data file"),
                "{err}"
            );
        }
        std::fs::remove_file(file.path()).unwrap();
        assert!(wait(core.read(|bridge| bridge.projects(false))).is_ok());

        // The writer does not follow the path to another file.
        std::fs::rename(file.path(), file.0.join("away.db")).unwrap();
        let err = wait(core.write(|bridge| bridge.create_project("No", None))).unwrap_err();
        assert!(err.message.contains("moved or replaced"), "{err}");
        assert!(!std::fs::exists(file.path()).unwrap());

        let core = Core::start(Err(storage("No path.")));
        let err = wait(core.read(|bridge| bridge.projects(false))).unwrap_err();
        assert_eq!(err.message, "No path.");
    }

    #[test]
    fn a_job_that_panics_is_answered_and_so_are_the_later_ones() {
        let core = Core::start(Ok(String::new()));
        let first = core
            .writer
            .run(|_| -> Result<(), BridgeError> { panic!("on purpose") });
        let second = core.writer.run(|bridge| bridge.projects(false));
        let kind = |err: BridgeError| (err.kind, err.message);
        let stopped = ("panic".to_string(), STOPPED.to_string());
        assert_eq!(kind(wait(first).unwrap_err()), stopped);
        assert_eq!(kind(wait(second).unwrap_err()), stopped);
        assert_eq!(
            kind(wait(core.write(|b| b.projects(false))).unwrap_err()),
            stopped
        );
        // The other thread goes on.
        assert!(wait(core.read(|bridge| bridge.projects(false))).is_ok());
        core.finish();
    }

    #[test]
    fn a_trap_in_the_core_is_reported_and_frees_the_file() {
        let file = File::new("trap");
        let core = Core::start(Ok(file.path()));
        let lane = wait(core.write(|bridge| {
            let project = bridge.create_project("Trap", None)?;
            Ok::<_, BridgeError>(bridge.lanes(&project.id)?[0].id.clone())
        }));
        // The next number overflows.
        file.sql("UPDATE project SET next_number = 9223372036854775807");
        let lane = lane.unwrap();
        let create = move |bridge: &Bridge| bridge.create_task(&lane, "One too many", true);
        let err = wait(core.write(create.clone())).unwrap_err();
        assert!(
            err.message.contains("trapped") && err.message.contains(STOPPED),
            "{err}"
        );
        assert_eq!(wait(core.write(create)).unwrap_err().message, STOPPED);
        let tasks = |bridge: &Bridge| BoardState::read(bridge, None);
        assert!(wait(core.read(tasks)).unwrap().unwrap().tasks.is_empty());

        // Others can write again, and nothing of the change is left.
        file.sql("UPDATE project SET next_number = 7");
        let other = Bridge::open(&file.path()).unwrap();
        let lane = other.lanes(&other.projects(false).unwrap()[0].id).unwrap()[0].clone();
        other.create_task(&lane.id, "From elsewhere", true).unwrap();
        let shown = wait(core.read(tasks)).unwrap().unwrap().tasks;
        assert_eq!((shown.len(), shown[0].number), (1, 7));
        assert_eq!(file.sql("PRAGMA integrity_check").trim(), "ok");
        core.finish();
    }

    #[test]
    fn finishing_waits_for_the_write_that_has_begun_and_drops_the_rest() {
        let file = File::new("finish");
        let core = Core::start(Ok(file.path()));
        let (begun, has_begun) = mpsc::channel();
        drop(core.writer.run(move |bridge| {
            begun.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            bridge.create_project("Begun", None)
        }));
        drop(
            core.writer
                .run(|bridge| bridge.create_project("Waiting", None)),
        );
        has_begun.recv().unwrap();
        // This read would never end by itself.
        let endless = core.read(|bridge| -> Result<(), BridgeError> {
            loop {
                bridge.projects(false)?;
            }
        });
        let started = Instant::now();
        core.finish();
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(wait(endless).is_err());
        assert_eq!(file.sql("SELECT name FROM project").trim(), "Begun");
    }

    #[test]
    fn requests_that_come_during_a_round_share_the_next_one() {
        let rounds = Rounds::default();
        let mut first = rounds.ask(false);
        assert!(rounds.begin());
        let round = rounds.next().unwrap();
        assert!(!round.urgent);
        let mut later = [rounds.ask(false), rounds.ask(true), rounds.ask(false)];
        assert!(!rounds.begin());
        assert_eq!(first.try_recv(), Ok(None));
        drop(round);
        assert!(first.try_recv().is_err());
        assert!(later.iter_mut().all(|each| each.try_recv() == Ok(None)));
        let round = rounds.next().unwrap();
        assert!(round.urgent);
        drop(round);
        assert!(later.iter_mut().all(|each| each.try_recv().is_err()));
        assert!(rounds.next().is_none());
        assert!(rounds.begin());
    }
}
