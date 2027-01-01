//! A time limit for a codec call that can wait forever.
//!
//! When memory runs out, Microsoft's HEVC decoder can lose one of its threads
//! and never hand the picture over, and the encoder can then wait forever too.
//! A blocked call cannot be stopped from outside, so it runs on a thread of its
//! own: the caller stops waiting, and that thread keeps everything it uses until
//! the call returns, if it ever does. Nothing is killed and nothing is released
//! while still in use.
//!
//! Calls nobody waits for any more are counted. From [`MAX_ABANDONED`] on,
//! new calls are refused, so what stays held is bounded: at most that many,
//! plus the callers that were already waiting.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{Duration, Instant};

use crate::Error;

/// Abandoned calls still blocked before new ones are refused.
pub(crate) const MAX_ABANDONED: usize = 4;

/// How often a waiting caller looks at its cancel flag.
const TICK: Duration = Duration::from_millis(50);

/// Time a decode may go without progress: two minutes, and five seconds more
/// for every megapixel of the picture. It fits a slow computer that is paging;
/// a healthy decode reports progress many times a second.
pub(crate) fn stall_limit(pixels: u64) -> Duration {
    Duration::from_secs(120 + 5 * pixels.div_ceil(1_000_000).min(100_000))
}

/// Time an encode may take. The encoder reports no progress, so this is the
/// whole call: five minutes, and fifteen seconds more for every megapixel. A
/// hardware encoder needs well under a second for each ten megapixels.
pub(crate) fn encode_limit(pixels: u64) -> Duration {
    Duration::from_secs(300 + 15 * pixels.div_ceil(1_000_000).min(100_000))
}

enum Message<T> {
    Progress,
    Done(Result<T, Error>),
}

/// Counts the call as abandoned from the moment its caller leaves until it
/// returns. Caller and call each flip `done` once; the second one to do so
/// knows both have, and takes the count back.
struct Departure {
    done: Arc<AtomicBool>,
    abandoned: &'static AtomicUsize,
}

impl Drop for Departure {
    fn drop(&mut self) {
        if self.done.swap(true, Ordering::SeqCst) {
            self.abandoned.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// Run `call` on its own thread and give up when it makes no progress for
/// `stall`, or as soon as `cancelled` answers true.
///
/// `call` reports each finished step through the function it is given, which
/// restarts the clock. That function answers false once nobody is waiting, so
/// a call that is merely slow can stop early.
pub(crate) fn bounded<T: Send + 'static>(
    abandoned: &'static AtomicUsize,
    stall: Duration,
    cancelled: &dyn Fn() -> bool,
    call: impl FnOnce(&dyn Fn() -> bool) -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    if cancelled() {
        return Err(Error::Cancelled);
    }
    if abandoned.load(Ordering::SeqCst) >= MAX_ABANDONED {
        return Err(Error::Stalled(format!(
            "the system codec stopped answering {MAX_ABANDONED} times and is not tried again \
             until the program restarts"
        )));
    }
    let (sender, receiver) = mpsc::channel();
    let done = Arc::new(AtomicBool::new(false));
    let departure = Departure {
        done: done.clone(),
        abandoned,
    };
    std::thread::Builder::new()
        .name("system-codec".into())
        .spawn(move || {
            // Dropped when the call returns, also by unwinding.
            let _departure = departure;
            let result = call(&|| sender.send(Message::Progress).is_ok());
            // Nobody is listening once the caller has left.
            let _ = sender.send(Message::Done(result));
        })
        .map_err(|error| Error::Codec(format!("cannot start the system codec: {error}")))?;

    let mut deadline = Instant::now() + stall;
    let gave_up = loop {
        let wait = deadline.saturating_duration_since(Instant::now()).min(TICK);
        match receiver.recv_timeout(wait) {
            Ok(Message::Done(result)) => return result,
            Ok(Message::Progress) => deadline = Instant::now() + stall,
            Err(RecvTimeoutError::Disconnected) => {
                return Err(Error::Codec(
                    "the system codec ended without an answer".into(),
                ));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if cancelled() {
            break Error::Cancelled;
        }
        if Instant::now() >= deadline {
            break Error::Stalled(format!(
                "the system codec gave no answer for {} seconds, which can happen when \
                 memory is short",
                stall.as_secs()
            ));
        }
    };
    abandoned.fetch_add(1, Ordering::SeqCst);
    drop(Departure { done, abandoned });
    Err(gave_up)
}

/// The cached answer of `probe`. A stall or a cancel says nothing about the
/// codec, so neither is remembered. Waiting for another caller's probe also
/// ends when `cancelled` answers true.
pub(crate) fn remembered(
    status: &Mutex<Option<Result<(), Error>>>,
    cancelled: &dyn Fn() -> bool,
    probe: impl FnOnce() -> Result<(), Error>,
) -> Result<(), Error> {
    let mut status = loop {
        match status.try_lock() {
            Ok(guard) => break guard,
            Err(TryLockError::Poisoned(poisoned)) => break poisoned.into_inner(),
            Err(TryLockError::WouldBlock) if cancelled() => return Err(Error::Cancelled),
            Err(TryLockError::WouldBlock) => std::thread::sleep(TICK),
        }
    };
    if let Some(known) = status.as_ref() {
        return known.clone();
    }
    let result = probe();
    if !matches!(result, Err(Error::Stalled(_) | Error::Cancelled)) {
        *status = Some(result.clone());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_millis(200);
    const LONG: Duration = Duration::from_secs(60);

    fn never() -> bool {
        false
    }

    /// A decoder that answers only when `release` is sent to or dropped.
    fn silent(
        abandoned: &'static AtomicUsize,
        stall: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> (Result<u32, Error>, mpsc::Sender<()>) {
        let (release, blocked) = mpsc::channel::<()>();
        let result = bounded(abandoned, stall, cancelled, move |_| {
            let _ = blocked.recv();
            Ok(1)
        });
        (result, release)
    }

    fn wait_for(abandoned: &AtomicUsize, count: usize) {
        let until = Instant::now() + LONG;
        while abandoned.load(Ordering::SeqCst) != count {
            assert!(Instant::now() < until, "abandoned count stayed wrong");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn an_answer_is_passed_on() {
        static ABANDONED: AtomicUsize = AtomicUsize::new(0);
        let answer = bounded(&ABANDONED, LONG, &never, |_| Ok(7));
        assert!(matches!(answer, Ok(7)));
        let failure = bounded::<u32>(&ABANDONED, LONG, &never, |_| {
            Err(Error::Codec("broken".into()))
        });
        assert!(matches!(failure, Err(Error::Codec(message)) if message == "broken"));
        assert_eq!(ABANDONED.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_decoder_that_never_answers_is_given_up_on() {
        static ABANDONED: AtomicUsize = AtomicUsize::new(0);
        let started = Instant::now();
        let (result, release) = silent(&ABANDONED, SHORT, &never);
        assert!(matches!(result, Err(Error::Stalled(_))), "{result:?}");
        assert!(started.elapsed() >= SHORT);
        assert_eq!(ABANDONED.load(Ordering::SeqCst), 1);
        // A late answer takes the count back.
        drop(release);
        wait_for(&ABANDONED, 0);
    }

    #[test]
    fn cancel_ends_the_wait() {
        static ABANDONED: AtomicUsize = AtomicUsize::new(0);
        let started = Instant::now();
        let soon = move || started.elapsed() >= SHORT;
        let (result, release) = silent(&ABANDONED, LONG, &soon);
        assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
        assert!(started.elapsed() < LONG);
        drop(release);
        wait_for(&ABANDONED, 0);
        let refused = bounded(&ABANDONED, LONG, &|| true, |_| Ok(()));
        assert!(matches!(refused, Err(Error::Cancelled)));
    }

    #[test]
    fn progress_restarts_the_clock() {
        static ABANDONED: AtomicUsize = AtomicUsize::new(0);
        let stall = Duration::from_millis(500);
        let started = Instant::now();
        let result = bounded(&ABANDONED, stall, &never, |progress| {
            for _ in 0..8 {
                std::thread::sleep(Duration::from_millis(100));
                assert!(progress());
            }
            Ok(())
        });
        assert!(result.is_ok(), "{result:?}");
        assert!(started.elapsed() > stall);
    }

    #[test]
    fn a_slow_call_learns_that_nobody_waits() {
        static ABANDONED: AtomicUsize = AtomicUsize::new(0);
        let (noticed, notice) = mpsc::channel();
        let result = bounded::<()>(&ABANDONED, SHORT, &never, move |progress| {
            std::thread::sleep(SHORT * 3);
            let _ = noticed.send(progress());
            Err(Error::Cancelled)
        });
        assert!(matches!(result, Err(Error::Stalled(_))), "{result:?}");
        assert_eq!(notice.recv_timeout(LONG), Ok(false));
        wait_for(&ABANDONED, 0);
    }

    #[test]
    fn blocked_calls_are_bounded() {
        static ABANDONED: AtomicUsize = AtomicUsize::new(0);
        let releases: Vec<_> = (0..MAX_ABANDONED)
            .map(|_| silent(&ABANDONED, SHORT, &never).1)
            .collect();
        assert_eq!(ABANDONED.load(Ordering::SeqCst), MAX_ABANDONED);
        let started = Instant::now();
        let refused = bounded(&ABANDONED, LONG, &never, |_| Ok(()));
        assert!(matches!(refused, Err(Error::Stalled(_))), "{refused:?}");
        assert!(started.elapsed() < LONG);
        drop(releases);
        wait_for(&ABANDONED, 0);
        assert!(bounded(&ABANDONED, LONG, &never, |_| Ok(())).is_ok());
    }

    #[test]
    fn the_limit_grows_with_the_picture() {
        assert_eq!(stall_limit(64 * 64).as_secs(), 125);
        assert_eq!(stall_limit(12_000_000).as_secs(), 180);
        assert_eq!(stall_limit(48_000_000).as_secs(), 360);
        assert!(stall_limit(u64::MAX).as_secs() > 360);
        assert_eq!(encode_limit(512 * 512).as_secs(), 315);
        assert_eq!(encode_limit(108_000_000).as_secs(), 1920);
        assert!(encode_limit(u64::MAX) > encode_limit(108_000_000));
    }

    #[test]
    fn a_stalled_or_cancelled_probe_is_asked_again() {
        let status = Mutex::new(None);
        for error in [Error::Stalled("stuck".into()), Error::Cancelled] {
            assert!(remembered(&status, &never, || Err(error)).is_err());
        }
        let missing = remembered(&status, &never, || Err(Error::Codec("absent".into())));
        assert!(matches!(missing, Err(Error::Codec(_))));
        let known = remembered(&status, &never, || unreachable!("remembered"));
        assert!(matches!(known, Err(Error::Codec(_))));
    }

    #[test]
    fn cancel_ends_the_wait_for_another_probe() {
        let status = Mutex::new(None);
        let held = status.lock().expect("unused lock");
        let waiting = remembered(&status, &|| true, || Ok(()));
        assert!(matches!(waiting, Err(Error::Cancelled)));
        drop(held);
        assert!(remembered(&status, &never, || Ok(())).is_ok());
    }

    #[test]
    fn a_panic_is_an_error_and_leaves_no_count() {
        static ABANDONED: AtomicUsize = AtomicUsize::new(0);
        let result = bounded::<()>(&ABANDONED, LONG, &never, |_| panic!("decoder bug"));
        assert!(matches!(result, Err(Error::Codec(_))), "{result:?}");
        assert_eq!(ABANDONED.load(Ordering::SeqCst), 0);
    }
}
