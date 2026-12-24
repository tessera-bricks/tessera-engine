//! The ground worked out elsewhere than in the frame: on a thread, or in a worker of the browser. A
//! setting dragged with the pointer rebuilds the ground at every move; done in line, each costs
//! the frame. Here the ground in place stays on screen until the new one is back.

/// Something that works jobs (see [`super::encode_job`]) out aside, one at a time.
pub trait GroundBuilder {
    /// Starts a job. Only called when the one before has given its answer.
    fn start(&mut self, job: Vec<u8>);
    /// The answer to the job started, once it is there (see [`super::run_job`]).
    fn poll(&mut self) -> Option<Vec<u8>>;
    /// False when it cannot work (a worker that did not load): the ground is then built in line.
    fn usable(&self) -> bool {
        true
    }
}

#[derive(Default)]
pub struct GroundWork {
    pub(crate) builder: Option<Box<dyn GroundBuilder>>,
    /// The job being worked on.
    pub(crate) in_flight: Option<u64>,
    /// The latest job asked while another was being worked on: the ones between are dropped.
    pub(crate) queued: Option<(Vec<u8>, u64)>,
    /// The number of the latest job asked: an answer to an older one is of no use.
    pub(crate) wanted: u64,
}

impl GroundWork {
    /// Asks for a job; it starts now, or when the one in flight is back.
    pub(crate) fn ask(&mut self, job: Vec<u8>) {
        self.wanted += 1;
        let Some(b) = self.builder.as_mut() else { return };
        if self.in_flight.is_none() {
            b.start(job);
            self.in_flight = Some(self.wanted);
        } else {
            self.queued = Some((job, self.wanted));
        }
    }

    pub fn pending(&self) -> bool {
        self.in_flight.is_some() || self.queued.is_some()
    }
}

/// Works the jobs out on a thread of its own.
#[cfg(not(target_arch = "wasm32"))]
pub struct ThreadBuilder {
    jobs: std::sync::mpsc::Sender<Vec<u8>>,
    answers: std::sync::mpsc::Receiver<Vec<u8>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ThreadBuilder {
    pub fn new() -> ThreadBuilder {
        let (jobs, job_rx) = std::sync::mpsc::channel::<Vec<u8>>();
        let (answer_tx, answers) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("tessera ground".into())
            .spawn(move || {
                while let Ok(job) = job_rx.recv() {
                    match super::run_job(&job) {
                        Ok(plan) => {
                            if answer_tx.send(plan).is_err() {
                                break;
                            }
                        }
                        Err(e) => eprintln!("tessera: ground job: {e}"),
                    }
                }
            })
            .ok();
        ThreadBuilder { jobs, answers }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl GroundBuilder for ThreadBuilder {
    fn start(&mut self, job: Vec<u8>) {
        let _ = self.jobs.send(job);
    }
    fn poll(&mut self) -> Option<Vec<u8>> {
        self.answers.try_recv().ok()
    }
}
