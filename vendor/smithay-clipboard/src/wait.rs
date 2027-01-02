//! How long a load waits for the program that owns the selection.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// How often a waiting load looks whether more has come.
const LOOK: Duration = Duration::from_millis(50);

/// The answer of a load, given up on when nothing of it has come for `idle`. `received` counts its bytes so far.
pub fn while_it_comes<T>(
    reply: &Receiver<T>,
    received: &AtomicUsize,
    idle: Duration,
) -> Result<T, RecvTimeoutError> {
    let mut seen = 0;
    let mut since = Instant::now();
    loop {
        match reply.recv_timeout(LOOK.min(idle)) {
            Err(RecvTimeoutError::Timeout) => {}
            answered => return answered,
        }
        let now = received.load(Ordering::Relaxed);
        if now != seen {
            seen = now;
            since = Instant::now();
        } else if since.elapsed() >= idle {
            return Err(RecvTimeoutError::Timeout);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::thread;

    const IDLE: Duration = Duration::from_millis(400);

    /// An owner that hands over a byte every `gap`, `count` of them, and then answers.
    fn owner(gap: Duration, count: usize) -> (Receiver<usize>, Arc<AtomicUsize>) {
        let (send, reply) = mpsc::channel();
        let received = Arc::new(AtomicUsize::new(0));
        let counted = received.clone();
        thread::spawn(move || {
            for _ in 0..count {
                thread::sleep(gap);
                counted.fetch_add(1, Ordering::Relaxed);
            }
            let _ = send.send(count);
            // Holds the channel open, as an owner that says no more does.
            thread::sleep(Duration::from_secs(5));
        });
        (reply, received)
    }

    #[test]
    fn what_keeps_coming_is_waited_for_far_past_the_idle_limit() {
        let (reply, received) = owner(Duration::from_millis(100), 12);
        assert_eq!(while_it_comes(&reply, &received, IDLE), Ok(12));
    }

    #[test]
    fn a_pause_as_long_as_the_limit_ends_the_wait() {
        let (reply, received) = owner(Duration::from_millis(1500), 1);
        let asked = Instant::now();
        assert_eq!(
            while_it_comes(&reply, &received, IDLE),
            Err(RecvTimeoutError::Timeout)
        );
        assert!(asked.elapsed() >= IDLE);
        assert!(asked.elapsed() < Duration::from_millis(1400));
    }
}
