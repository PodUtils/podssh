//! `PODSSH_TS_TRACE` (T-1146): the fork's own tracing on stderr, for a run
//! whose node registers and then says nothing. The value is a filter of
//! `tracing-subscriber`, as `ts_runtime=debug,ts_netcheck=trace`; with none
//! set, nothing is installed and the fork's events go nowhere, as before.

/// Install the filter of `value` for this process, its events on stderr with
/// no colour; `Err` with why where the value is no filter. Once a process.
pub fn install(value: &str) -> Result<(), String> {
    let filter = tracing_subscriber::EnvFilter::try_new(value.trim()).map_err(|e| e.to_string())?;
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init()
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_value_that_is_no_filter_is_refused() {
        assert!(super::install("ts_runtime=loud[").is_err());
    }
}
