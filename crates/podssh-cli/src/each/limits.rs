//! The whole budget starts before the shared relay token. A host gets its
//! own budget only when it leaves the queue.
use super::EachArgs;
use std::time::Duration;
use tokio::time::Instant;

pub(super) fn seconds(name: &str, value: &str) -> Result<Duration, String> {
    value
        .parse::<f64>()
        .ok()
        .filter(|s| *s > 0.0 && *s <= 31536000.0)
        .and_then(|s| Duration::try_from_secs_f64(s).ok())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| format!("--{name}: give positive seconds up to one year"))
}

#[derive(Clone, Copy, Default)]
pub(super) struct Limits {
    pub whole: Option<Instant>,
    pub host: Option<Duration>,
}
impl Limits {
    pub fn read(args: &EachArgs) -> Result<Self, String> {
        let host = args.host_timeout.as_deref().map(|s| seconds("host-timeout", s)).transpose()?;
        let whole = args.timeout.as_deref().map(|s| seconds("timeout", s)).transpose()?.map(|d| Instant::now() + d);
        Ok(Self { host, whole })
    }
    pub fn next(self) -> Option<(Instant, &'static str)> {
        self.whole
            .map(|d| (d, "timeout"))
            .into_iter()
            .chain(self.host.map(|d| (Instant::now() + d, "host-timeout")))
            .min_by_key(|t| t.0)
    }
}
