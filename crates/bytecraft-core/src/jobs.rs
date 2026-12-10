use crate::tools::ToolId;
use std::collections::{HashMap, VecDeque};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
pub struct JobId(u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRequest {
    pub tool: ToolId,
    pub inputs: Vec<PathBuf>,
    pub output: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    Queued,
    Running,
    Cancelling,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobStage {
    Preparing,
    Processing,
    Validating,
    Publishing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub stage: JobStage,
    pub percent: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobSnapshot {
    pub id: JobId,
    pub request: JobRequest,
    pub state: JobState,
    pub progress: Option<Progress>,
    pub queued_at: SystemTime,
    pub started_at: Option<SystemTime>,
    pub finished_at: Option<SystemTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobOutcome {
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueError {
    PendingLimitReached,
    IdsExhausted,
    UnknownJob,
    InvalidProgress,
}

#[derive(Debug)]
pub enum CancelResult {
    /// The job was removed before any worker claimed it.
    Cancelled(JobSnapshot),
    /// The worker was asked to stop. It still holds its slot until it finishes.
    Requested,
}

#[derive(Debug, Clone)]
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    pub fn is_requested(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Debug)]
pub struct StartedJob {
    pub id: JobId,
    pub request: JobRequest,
    pub cancellation: Cancellation,
}

#[derive(Debug)]
struct RunningJob {
    snapshot: JobSnapshot,
    cancellation: Cancellation,
}

/// A FIFO queue for one coordinating owner. Workers can observe cancellation
/// independently and report progress and completion back to the owner.
/// Terminal snapshots are returned to the caller, which owns any history.
#[derive(Debug)]
pub struct JobQueue {
    max_running: NonZeroUsize,
    max_pending: NonZeroUsize,
    last_id: u64,
    pending: VecDeque<JobSnapshot>,
    running: HashMap<JobId, RunningJob>,
}

impl JobQueue {
    pub fn new(max_running: NonZeroUsize, max_pending: NonZeroUsize) -> Self {
        Self {
            max_running,
            max_pending,
            last_id: 0,
            pending: VecDeque::new(),
            running: HashMap::new(),
        }
    }

    /// The caller validates input paths, tool options, and capabilities before enqueueing.
    pub fn enqueue(&mut self, request: JobRequest) -> Result<JobId, QueueError> {
        if self.pending.len() >= self.max_pending.get() {
            return Err(QueueError::PendingLimitReached);
        }

        self.last_id = self
            .last_id
            .checked_add(1)
            .ok_or(QueueError::IdsExhausted)?;
        let id = JobId(self.last_id);
        self.pending.push_back(JobSnapshot {
            id,
            request,
            state: JobState::Queued,
            progress: None,
            queued_at: SystemTime::now(),
            started_at: None,
            finished_at: None,
        });
        Ok(id)
    }

    pub fn start_next(&mut self) -> Option<StartedJob> {
        if self.running.len() >= self.max_running.get() {
            return None;
        }

        let mut snapshot = self.pending.pop_front()?;
        snapshot.state = JobState::Running;
        snapshot.started_at = Some(SystemTime::now());
        let cancellation = Cancellation(Arc::new(AtomicBool::new(false)));
        let started = StartedJob {
            id: snapshot.id,
            request: snapshot.request.clone(),
            cancellation: cancellation.clone(),
        };
        self.running.insert(
            started.id,
            RunningJob {
                snapshot,
                cancellation,
            },
        );
        Some(started)
    }

    pub fn snapshot(&self, id: JobId) -> Option<&JobSnapshot> {
        self.running
            .get(&id)
            .map(|job| &job.snapshot)
            .or_else(|| self.pending.iter().find(|job| job.id == id))
    }

    pub fn update_progress(&mut self, id: JobId, progress: Progress) -> Result<(), QueueError> {
        if progress.percent.is_some_and(|percent| percent > 100) {
            return Err(QueueError::InvalidProgress);
        }

        let job = self.running.get_mut(&id).ok_or(QueueError::UnknownJob)?;
        job.snapshot.progress = Some(progress);
        Ok(())
    }

    pub fn cancel(&mut self, id: JobId) -> Result<CancelResult, QueueError> {
        if let Some(job) = self.running.get_mut(&id) {
            job.cancellation.0.store(true, Ordering::Relaxed);
            job.snapshot.state = JobState::Cancelling;
            return Ok(CancelResult::Requested);
        }

        let index = self
            .pending
            .iter()
            .position(|job| job.id == id)
            .ok_or(QueueError::UnknownJob)?;
        let mut snapshot = self.pending.remove(index).ok_or(QueueError::UnknownJob)?;
        snapshot.state = JobState::Cancelled;
        snapshot.finished_at = Some(SystemTime::now());
        Ok(CancelResult::Cancelled(snapshot))
    }

    /// Record the worker's actual outcome. A late cancellation request can race
    /// with successful output publication, so a request alone cannot decide it.
    pub fn finish(&mut self, id: JobId, outcome: JobOutcome) -> Result<JobSnapshot, QueueError> {
        let mut snapshot = self
            .running
            .remove(&id)
            .ok_or(QueueError::UnknownJob)?
            .snapshot;
        snapshot.state = match outcome {
            JobOutcome::Succeeded => JobState::Succeeded,
            JobOutcome::Failed => JobState::Failed,
            JobOutcome::Cancelled => JobState::Cancelled,
        };
        snapshot.finished_at = Some(SystemTime::now());
        Ok(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools;

    fn request() -> JobRequest {
        JobRequest {
            tool: tools::find("pdf.compress").unwrap().id,
            inputs: vec![PathBuf::from("input.pdf")],
            output: PathBuf::from("output.pdf"),
        }
    }

    fn queue() -> JobQueue {
        JobQueue::new(NonZeroUsize::new(1).unwrap(), NonZeroUsize::new(2).unwrap())
    }

    #[test]
    fn enforces_both_limits_and_starts_jobs_in_fifo_order() {
        let mut queue = queue();
        let first = queue.enqueue(request()).unwrap();
        let second = queue.enqueue(request()).unwrap();
        assert_eq!(
            queue.enqueue(request()),
            Err(QueueError::PendingLimitReached)
        );
        assert_eq!(queue.start_next().unwrap().id, first);
        let third = queue.enqueue(request()).unwrap();
        assert_ne!(first, third);
        assert!(queue.start_next().is_none());
        assert_eq!(
            queue.finish(first, JobOutcome::Succeeded).unwrap().state,
            JobState::Succeeded
        );
        assert_eq!(queue.start_next().unwrap().id, second);
    }

    #[test]
    fn queued_cancellation_releases_pending_capacity_without_starting_the_job() {
        let mut queue = queue();
        let cancelled = queue.enqueue(request()).unwrap();
        let waiting = queue.enqueue(request()).unwrap();
        let CancelResult::Cancelled(snapshot) = queue.cancel(cancelled).unwrap() else {
            panic!("queued job should be cancelled immediately");
        };
        assert_eq!(snapshot.state, JobState::Cancelled);
        assert!(snapshot.started_at.is_none());
        assert!(snapshot.finished_at.is_some());
        assert!(queue.snapshot(cancelled).is_none());
        assert!(queue.enqueue(request()).is_ok());
        assert_eq!(queue.start_next().unwrap().id, waiting);
    }

    #[test]
    fn running_cancellation_keeps_its_slot_until_the_worker_finishes() {
        let mut queue = queue();
        let running = queue.enqueue(request()).unwrap();
        let waiting = queue.enqueue(request()).unwrap();
        let worker = queue.start_next().unwrap();
        assert!(!worker.cancellation.is_requested());
        assert!(matches!(queue.cancel(running), Ok(CancelResult::Requested)));
        assert!(worker.cancellation.is_requested());
        assert_eq!(queue.snapshot(running).unwrap().state, JobState::Cancelling);
        assert!(queue.start_next().is_none());
        assert_eq!(
            queue.finish(running, JobOutcome::Cancelled).unwrap().state,
            JobState::Cancelled
        );
        assert_eq!(queue.start_next().unwrap().id, waiting);
    }

    #[test]
    fn tracks_progress_and_records_the_actual_outcome_after_late_cancellation() {
        let mut queue = queue();
        let job = queue.enqueue(request()).unwrap();
        let progress = Progress {
            stage: JobStage::Publishing,
            percent: None,
        };
        assert_eq!(
            queue.update_progress(job, progress),
            Err(QueueError::UnknownJob)
        );
        queue.start_next().unwrap();
        queue.update_progress(job, progress).unwrap();
        assert_eq!(
            queue.update_progress(
                job,
                Progress {
                    percent: Some(101),
                    ..progress
                }
            ),
            Err(QueueError::InvalidProgress),
        );
        queue.cancel(job).unwrap();
        let finished = queue.finish(job, JobOutcome::Succeeded).unwrap();
        assert_eq!(finished.state, JobState::Succeeded);
        assert_eq!(finished.progress, Some(progress));
        assert!(finished.started_at.is_some());
        assert!(finished.finished_at.is_some());
        assert_eq!(
            queue.finish(job, JobOutcome::Failed),
            Err(QueueError::UnknownJob)
        );
    }
}
