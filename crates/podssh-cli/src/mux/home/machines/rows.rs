//! What a status says of each machine of this process, and of its tunnels.

use super::super::status::{MachineStatus, TunnelStatus};
use super::{Arc, Machine, Machines, Served, Warm};

impl Machines {
    pub fn rows(&self) -> Vec<MachineStatus> {
        let all: Vec<_> = self.all().values().map(|s| (s.machine.clone(), s.warm.clone(), s.restarts)).collect();
        // One disk that answers late costs its time once, for all.
        let look = |(machine, warm, restarts): (Machine, Result<Arc<Warm>, String>, u64)| {
            (machine, warm.map(|warm| (warm.look(), warm)), restarts)
        };
        let all: Vec<_> = all.into_iter().map(look).collect();
        let row = |(machine, warm, restarts): (Machine, Result<(_, Arc<Warm>), String>, u64)| match warm {
            Ok((look, warm)) => {
                let row =
                    serde_json::from_value(warm.row_with(look).into()).unwrap_or_else(|_| MachineStatus::of(&machine));
                let settings_hash = machine.settings_hash();
                MachineStatus { host_key: machine.fingerprint(), settings_hash, restarts, ..row }
            }
            Err(why) => MachineStatus::without(&machine, "refused", "config_bad", &why),
        };
        all.into_iter().map(row).collect()
    }

    pub fn tunnels(&self) -> Vec<TunnelStatus> {
        let read = |row| serde_json::from_value(row).ok();
        let rows = |served: &Served| -> Vec<TunnelStatus> {
            match &served.warm {
                Ok(warm) => warm.tunnels().rows().into_iter().filter_map(read).collect(),
                Err(why) => {
                    let of = |tunnel| TunnelStatus {
                        state: "refused".into(),
                        reason_code: Some("config_bad".into()),
                        last_error: Some(why.clone()),
                        ..TunnelStatus::of(tunnel)
                    };
                    served.tunnels.iter().map(of).collect()
                }
            }
        };
        self.all().values().flat_map(rows).collect()
    }
}
