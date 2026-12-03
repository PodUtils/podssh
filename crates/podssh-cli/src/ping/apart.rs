//! `podssh ping --under-load --load-apart` (T-666): the download on a second
//! SSH connection to the same host, beside the keys' connection. To a node
//! over the iroh road, the second connection takes a lease of the iroh
//! connection that the first one made (`pod_iroh::share`): the keys and the
//! download then go on two QUIC streams of one connection, the download's
//! below the keys'. Without the flag both are channels of one SSH stream, so
//! the two runs side by side show what a stream of its own gives a terminal.
//! On another road the second connection is one of its own, and says so.

use std::sync::Arc;
use std::time::{Duration, Instant};

use podssh_ssh::handler::Client;
use podssh_ssh::russh::client::Handle;
use podssh_ssh::Log;
use serde_json::{json, Value};

use super::far::Failed;
use super::feel::{self, Plan};
use super::load::{self, UnderLoad};
use super::stats;
use crate::ssh::iroh::Lane;
use crate::ssh::resolve::Resolved;

/// What the download's own connection was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Apart {
    /// Its login, timed from the start of its own connection.
    pub login: Duration,
    /// Whether it took a new stream of an iroh connection that the keys'
    /// connection made, in place of a connection of its own.
    pub shared: bool,
}

impl Apart {
    /// The line of the measure.
    pub fn line(&self) -> String {
        let login = self.login.as_secs_f64() * 1000.0;
        let way = if self.shared {
            "its own stream of the keys' iroh connection, below theirs"
        } else {
            "a connection of its own"
        };
        format!("download apart: a second SSH connection (login {login:.0} ms), on {way}")
    }

    /// The measure in the JSON of `--json`.
    pub fn json(&self) -> Value {
        json!({ "login_ms": stats::ms(self.login), "shares_iroh": self.shared })
    }
}

/// The keys idle, then beside the download: on the connection of `handle`
/// alone, or with `--load-apart` the download on a second connection, which
/// takes a copy's lane while the keys' connection took a terminal's.
pub async fn under_load(
    handle: &Handle<Client>,
    resolved: &Resolved,
    plan: Plan,
    log: &Arc<Log>,
) -> Result<UnderLoad, Failed> {
    if !plan.load_apart {
        return load::measure(handle, handle).await;
    }
    let broke = |why: String| Failed::Broke(format!("the download's own connection: {why}"));
    // A lease that joins the keys' iroh connection is counted once, as it
    // is taken: more after the reach than before is a shared connection.
    let joined = crate::ssh::iroh::joined();
    let started = Instant::now();
    let reached = feel::reach_as(resolved, Lane::Bulk, log).await.map_err(|not| broke(super::unreached(&not).1))?;
    let shared = crate::ssh::iroh::joined() > joined;
    let opts = feel::options(resolved, &reached);
    let handles = match podssh_ssh::run::connect_hops(reached.stream, &opts, log).await {
        Ok(handles) => handles,
        Err(e) => {
            // The layer's task still ends with its `CLOSE`, as on success.
            crate::ssh::transport::settle(reached.layer).await;
            return Err(broke(podssh_ws::text::said(&e)));
        }
    };
    let apart = Apart { login: started.elapsed(), shared };
    let measured = match handles.last() {
        Some(second) => load::measure(handle, second).await,
        None => Err(broke("no hop logged in".to_string())),
    };
    podssh_ssh::run::disconnect_all(&handles).await;
    drop(handles);
    crate::ssh::transport::settle(reached.layer).await;
    let mut under = measured?;
    under.apart = Some(apart);
    Ok(under)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line and the JSON say whether the download shared the keys'
    /// iroh connection, with its login time.
    #[test]
    fn each_form_of_the_second_connection_is_said() {
        let login = Duration::from_millis(412);
        let shared = Apart { login, shared: true };
        assert!(shared.line().contains("login 412 ms"), "{}", shared.line());
        assert!(shared.line().contains("own stream of the keys' iroh connection"), "{}", shared.line());
        assert_eq!(shared.json(), json!({ "login_ms": 412.0, "shares_iroh": true }));
        let own = Apart { login, shared: false };
        assert!(own.line().ends_with("on a connection of its own"), "{}", own.line());
        assert_eq!(own.json()["shares_iroh"], false);
    }
}
