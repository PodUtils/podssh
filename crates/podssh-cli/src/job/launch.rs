//! Keep the display command separate from the literal launch and its environment.
use super::JobArgs;
use crate::snippets::quote;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub script: String,
    pub split: bool,
    pub limit: String,
}

pub fn options(args: &JobArgs) -> Result<Options, String> {
    if args.argv && args.shell {
        return Err("choose --argv or --shell".into());
    }
    let limit = match &args.log_max {
        Some(n) => {
            n.parse::<u32>().ok().filter(|n| *n >= 2).ok_or("--log-max needs 2 to 4294967295 bytes")?.to_string()
        }
        None => String::new(),
    };
    let mut script = String::new();
    if let Some(dir) = &args.cwd {
        if dir.is_empty() || dir.contains('\0') {
            return Err("--cwd needs a directory without a NUL".into());
        }
        let path = if dir.starts_with('/') { dir.clone() } else { format!("./{dir}") };
        script.push_str(&format!("CDPATH= cd {} || exit 1; ", quote(&path)));
    }
    for pair in &args.env {
        let Some((name, value)) = pair.split_once('=') else { return Err("--env needs NAME=VALUE".into()) };
        if name.is_empty()
            || name.starts_with(|c: char| c.is_ascii_digit())
            || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || name == "PODSSH_JOB"
            || value.contains('\0')
        {
            return Err("--env needs a portable variable name other than PODSSH_JOB and a value without a NUL".into());
        }
        script.push_str(&format!("export {name}={} || exit 1; ", quote(value)));
    }
    if args.argv || (!args.shell && args.words.len() > 1) {
        if args.words[0].is_empty() || args.words[0].starts_with('-') {
            return Err("give a program name, using ./ for one starting with a dash".into());
        }
        script.push_str("exec ");
        script.push_str(&args.words.iter().map(|word| quote(word)).collect::<Vec<_>>().join(" "));
    } else if !script.is_empty() {
        script.push_str(&format!("exec sh -c {}", quote(&args.words.join(" "))));
    }
    // SSH command arguments use one line. printf decodes this into the private launch file.
    if script.contains('\n') {
        script = format!("escaped:{}", script.replace('\\', "\\\\").replace('\n', "\\n"));
    }
    Ok(Options { script, split: args.split, limit })
}
