//! An old client can still open a channel. Read the current policy and
//! hold the registry read lock until the writer has the request.
use super::{Home, Registry};
use crate::mux::engine::gate;
use pod_core::lock::{FileLock, Mode};
use podssh_ssh::warm::upstream::{Kind, Refused};
use std::sync::Arc;
use std::time::Duration;

/// How long a change of the registry may hold up the look.
const WAIT: Duration = Duration::from_millis(1500);

pub(super) fn policy(home: &Home, name: &str, revision: u64) -> gate::Retired {
    let (home, name) = (home.clone(), name.to_owned());
    Arc::new(move || {
        let lock =
            FileLock::lock_within(&home.file("registry.lock"), Mode::Shared, WAIT).map_err(|_| gate::unread())?;
        let registry = Registry::load(&home).map_err(|_| gate::refusal("current registry cannot be read"))?;
        let ended = || Refused::new("not_running", Kind::Refused, "the machine is stopped or removed");
        let machine = registry.machines.iter().find(|m| m.name == name && m.revision == revision).ok_or_else(ended)?;
        for mark in [home.stopped(), home.off(&name)] {
            if mark.try_exists().unwrap_or(true) {
                return Err(ended());
            }
        }
        Ok((machine.settings.lock_file.clone().map(Into::into), machine.settings.valid_until, Some(Box::new(lock))))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mux::home::tests::scratch;

    /// Somebody changes the registry just now: the look waits for it, and a
    /// change that takes too long is no lock of the machine.
    #[tokio::test]
    async fn a_registry_in_use_is_waited_for_and_is_no_lock() {
        let dir = scratch("retired-busy");
        let home = Home::open(&dir, true).unwrap();
        let machine = serde_json::json!({"name":"box","args":[],"host_key":""});
        Registry::change(&home, |r| {
            r.machines.push(serde_json::from_value(machine).unwrap());
            Ok(())
        })
        .unwrap();
        let role = tokio::sync::watch::channel(true).0;
        let gate = gate::Gate::for_owner(role, Some(policy(&home, "box", 0)));
        let change = || FileLock::try_lock(&home.file("registry.lock"), Mode::Exclusive).unwrap().unwrap();
        let held = change();
        let (got, ()) = tokio::join!(gate.permission(), async {
            tokio::time::sleep(Duration::from_millis(600)).await;
            drop(held);
        });
        assert!(got.is_ok(), "{:?}", got.err());
        drop(got);
        let held = change();
        let why = gate.permission().await.err().unwrap();
        assert_eq!((why.code, why.kind), ("busy_elsewhere", Kind::Retry));
        drop(held);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn retired_owner_refuses_even_without_a_file() {
        let dir = scratch("retired-policy");
        let home = Home::open(&dir, true).unwrap();
        let file = dir.join("new-lock");
        let role = tokio::sync::watch::channel(false).0;
        let gate = gate::Gate::for_owner(role.clone(), Some(policy(&home, "box", 0)));
        let machine = serde_json::json!({"name":"box","args":[],"host_key":""});
        Registry::change(&home, |r| {
            r.machines.push(serde_json::from_value(machine).unwrap());
            Ok(())
        })
        .unwrap();
        role.send_replace(true);
        let held = gate.permission().await.unwrap();
        assert!(FileLock::try_lock_existing(&home.file("registry.lock"), Mode::Exclusive).unwrap().is_none());
        drop(held);
        Registry::change(&home, |r| {
            r.machines[0].settings.lock_file = Some(file.display().to_string());
            Ok(())
        })
        .unwrap();
        std::fs::write(&file, "lease ended").unwrap();
        assert_eq!(gate.check_async().await.unwrap_err().text, gate::text("lease ended"));
        // The end of its time, and another machine by its name.
        type Change = fn(&mut crate::mux::home::registry::Machine);
        let changes: [(Change, &str); 2] =
            [(|m| m.settings.valid_until = Some(0), "expired"), (|m| m.revision = 1, "not_running")];
        for (change, code) in changes {
            Registry::change(&home, |r| {
                change(&mut r.machines[0]);
                Ok(())
            })
            .unwrap();
            assert_eq!(gate.check_async().await.unwrap_err().code, code);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
