use std::sync::mpsc::{channel, Sender};

// A queue whose jobs run one after another on a thread of its own. Pushing never blocks, so a
// caller that must answer at once (a window procedure) can hand work that may have to wait for a
// lock to somebody who is allowed to wait. Every pushed job runs, in order; dropping the queue
// lets the thread finish what is still queued and end.
pub(crate) struct WorkQueue<T> {
    tx: Sender<T>,
}

impl<T: Send + 'static> WorkQueue<T> {
    pub(crate) fn spawn(name: &str, mut handler: impl FnMut(T) + Send + 'static) -> std::io::Result<Self> {
        let (tx, rx) = channel::<T>();
        std::thread::Builder::new().name(name.to_string()).spawn(move || {
            for job in rx {
                // One failing job must not end the worker and strand the ones behind it.
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler(job)));
            }
        })?;
        Ok(Self { tx })
    }

    // Hands the job back when the worker is gone.
    pub(crate) fn push(&self, job: T) -> Result<(), T> {
        self.tx.send(job).map_err(|e| e.0)
    }
}
