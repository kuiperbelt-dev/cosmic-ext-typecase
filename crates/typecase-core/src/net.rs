//! Getting things from the network, behind a trait so that tests need none.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetError {
    /// No answer: no connection, or the server is not there.
    Offline,
    /// The server answered with this number.
    Status(u16),
    /// More than was allowed.
    TooLarge,
    /// The answer is not what it should be.
    Unreadable,
}

pub trait Fetch: Send + Sync {
    /// What is at `url`, at most `most` bytes.
    fn get(&self, url: &str, most: u64) -> Result<Vec<u8>, NetError>;
}

/// The real network. A computer can have an IPv6 address that leads nowhere, and each request then waits a second or
/// more for it. So IPv4 is asked first, and the family that worked last is kept.
pub struct Web {
    v4: ureq::Agent,
    v6: ureq::Agent,
    six: AtomicBool,
}

impl Default for Web {
    fn default() -> Web {
        let agent = |family| {
            ureq::Agent::config_builder()
                .ip_family(family)
                .https_only(true)
                .timeout_connect(Some(Duration::from_secs(8)))
                // A large font takes minutes on a slow line. What must not happen is silence.
                .timeout_per_read(Some(Duration::from_secs(20)))
                // The addresses asked for answer themselves. Another host is not to be followed to.
                .max_redirects(0)
                .user_agent(concat!("Typecase/", env!("CARGO_PKG_VERSION")))
                .max_idle_connections_per_host(8)
                .build()
                .new_agent()
        };
        Web {
            v4: agent(ureq::config::IpFamily::Ipv4Only),
            v6: agent(ureq::config::IpFamily::Ipv6Only),
            six: AtomicBool::new(false),
        }
    }
}

impl Web {
    fn ask(agent: &ureq::Agent, url: &str, most: u64) -> Result<Vec<u8>, NetError> {
        let mut answer = agent.get(url).call().map_err(why)?;
        if !answer.status().is_success() {
            return Err(NetError::Status(answer.status().as_u16()));
        }
        answer
            .body_mut()
            .with_config()
            .limit(most)
            .read_to_vec()
            .map_err(why)
    }
}

fn why(e: ureq::Error) -> NetError {
    match e {
        ureq::Error::StatusCode(n) => NetError::Status(n),
        ureq::Error::BodyExceedsLimit(_) => NetError::TooLarge,
        ureq::Error::Protocol(_) | ureq::Error::BadUri(_) => NetError::Unreadable,
        _ => NetError::Offline,
    }
}

impl Fetch for Web {
    fn get(&self, url: &str, most: u64) -> Result<Vec<u8>, NetError> {
        let six = self.six.load(Ordering::Relaxed);
        let (first, second) = if six {
            (&self.v6, &self.v4)
        } else {
            (&self.v4, &self.v6)
        };
        match Web::ask(first, url, most) {
            Err(NetError::Offline) => {
                let got = Web::ask(second, url, most);
                if got.is_ok() {
                    self.six.store(!six, Ordering::Relaxed);
                }
                got
            }
            other => other,
        }
    }
}
