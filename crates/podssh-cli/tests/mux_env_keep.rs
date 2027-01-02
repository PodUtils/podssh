//! The guard and its dialer inherit names from the starter's allowlist.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const KEEP: &str = "COMPAT_ENV_PROBE";
const DROP: &str = "COMPAT_ENV_UNLISTED";

#[test]
fn dial_probe() {
    let Some(mark) = std::env::var_os(KEEP) else { return };
    // Write a verdict only. The environment may contain private values.
    std::fs::write(mark, if std::env::var_os(DROP).is_none() { "filtered" } else { "inherited" }).unwrap();
}

struct Home(PathBuf);

impl Home {
    fn mux(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_podssh"));
        cmd.args(["mux", "--home"])
            .arg(self.0.join("home"))
            .env("HOME", &self.0)
            .env(KEEP, self.0.join("observed"))
            .env(DROP, "present")
            .env_remove("PODSSH_LISTEN")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        cmd
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = self.mux().args(["stop", "--all"]).status();
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn generate_key(path: &Path) {
    let code = Command::new(env!("CARGO_BIN_EXE_podssh"))
        .args(["keygen", "-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(code.success());
}

#[test]
fn start_and_add_filter_the_dialer() {
    for verb in ["add", "start"] {
        let home = Home(std::env::temp_dir().join(format!("mux-env-{:016x}", rand::random::<u64>())));
        std::fs::create_dir(&home.0).unwrap();
        let key = home.0.join("identity");
        generate_key(&key);
        let mut add = home.mux();
        add.args(["add", "unit", "--host-key"]).arg(key.with_extension("pub"));
        if verb == "add" {
            add.args(["--env-keep", KEEP]);
        }
        let exe = std::env::current_exe().unwrap();
        let way = format!("ProxyCommand=exec:\"{}\" --exact dial_probe", exe.display());
        assert!(add.args(["--", "-F", "none", "-o", &way, "unit"]).status().unwrap().success());
        let mut start = home.mux();
        start.args(["start", "--all", "--wait", "5"]);
        if verb == "start" {
            start.args(["--env-keep", KEEP]);
        }
        // The probe closes before any login. The bounded wait drives its first dial.
        let _ = start.status().unwrap();
        assert_eq!(std::fs::read_to_string(home.0.join("observed")).unwrap(), "filtered", "{verb}");
        #[cfg(target_os = "linux")]
        {
            use podssh_cli::mux::home::place::{Home as Place, Who};
            let place = Place::open(&home.0.join("home"), false).unwrap();
            for who in [Who::Guard, Who::All] {
                let pid = place.read_record(who).unwrap()["pid"].as_u64().unwrap();
                let env = std::fs::read(format!("/proc/{pid}/environ")).unwrap();
                // With the right to do so, podssh shows its environment to nobody.
                // The dialer, which got it, was looked at above.
                if env.is_empty() {
                    continue;
                }
                let has = |name: &str| {
                    env.split(|b| *b == 0).any(|pair| pair.split(|b| *b == b'=').next() == Some(name.as_bytes()))
                };
                let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
                let log = std::fs::read_to_string(home.0.join("home/mux.log")).unwrap_or_default() + &stat;
                // Names only: the values may be private.
                let names: Vec<_> =
                    env.split(|b| *b == 0).filter_map(|pair| pair.split(|b| *b == b'=').next()).collect();
                let names = String::from_utf8_lossy(&names.join(&b' ')).into_owned();
                assert!(has(KEEP) && !has(DROP), "{verb}: {who:?} has {names}\n{log}");
            }
        }
    }
}
