use clap::ArgMatches;

use crate::ssh::args::SshArgs;

/// `cp`'s or `mv`'s command line as parsed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CpArgs {
    /// SRC... DST, as typed.
    pub paths: Vec<String>,
    /// The connection flags, read as `ssh` reads them: `cp`'s rows share
    /// their ids. The destination comes from the operands.
    pub ssh: SshArgs,
    /// `mv`: each source goes once its copy is verified.
    pub moving: bool,
    /// The verb that the user typed, for messages: `cp`, `mv` or `scp`.
    pub verb: &'static str,
    /// scp's `-X NAME=VALUE`, for its SFTP requests (T-140).
    pub sftp_options: Vec<String>,
    /// `--parallel K` of `cp` and `mv`: the files at once and the tasks of
    /// one file (T-141, T-297); with none, [`FILES_AT_ONCE`] files (T-474).
    pub parallel: Option<String>,
    /// `--connections K` and `--retry-for DURATION` (T-1309).
    pub connections: Option<String>,
    pub retry_for: Option<String>,
    /// `--delta` of `cp` and `mv`: only the blocks that changed (T-142).
    pub delta: bool,
    /// `-r`, each `--exclude`, `--exclude-from` and `--dry-run` (T-143).
    pub recursive: bool,
    pub excludes: Vec<String>,
    pub exclude_from: Option<String>,
    pub dry_run: bool,
    /// `--delete` (T-144).
    pub delete: bool,
    /// `-l KBITS`: the bandwidth (T-145).
    pub limit: Option<String>,
    /// `-p`, `--owner` and `--sparse` (T-146).
    pub preserve: bool,
    pub owner: bool,
    pub sparse: bool,
    /// `--inplace` (T-147).
    pub inplace: bool,
    /// `-n`, `-u`, `-b` and `--suffix SUFFIX` (T-473).
    pub no_clobber: bool,
    pub update: bool,
    pub backup: bool,
    pub suffix: Option<String>,
    /// `--inbox`, `--session`, `--stdin-name`, `--inbox-max` and
    /// `--inbox-total` (T-1172).
    pub inbox: bool,
    pub session: Option<String>,
    pub stdin_name: Option<String>,
    pub inbox_max: Option<String>,
    pub inbox_total: Option<String>,
}

impl CpArgs {
    /// Read the values out of the matches of `verb`: `cp`, `mv` or `scp`.
    pub fn from_matches(m: &ArgMatches, verb: &'static str) -> Self {
        let paths = if m.try_contains_id("paths").unwrap_or(false) {
            m.get_many::<String>("paths").map(|v| v.cloned().collect()).unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut ssh = SshArgs::from_matches(m);
        // scp's -B is OpenSSH's BatchMode.
        if m.try_get_one::<bool>("batch-mode").ok().flatten().copied().unwrap_or(false) {
            ssh.options.push("BatchMode=yes".into());
        }
        let sftp_options = if m.try_contains_id("sftp-option").unwrap_or(false) {
            m.get_many::<String>("sftp-option").map(|v| v.cloned().collect()).unwrap_or_default()
        } else {
            Vec::new()
        };
        let parallel = if m.try_contains_id("parallel").unwrap_or(false) {
            m.get_one::<String>("parallel").cloned()
        } else {
            None
        };
        let flag = |id: &str| m.try_get_one::<bool>(id).ok().flatten().copied().unwrap_or(false);
        let many = |id: &str| -> Vec<String> {
            if m.try_contains_id(id).unwrap_or(false) {
                m.get_many::<String>(id).map(|v| v.cloned().collect()).unwrap_or_default()
            } else {
                Vec::new()
            }
        };
        let exclude_from = many("exclude-from").pop();
        CpArgs {
            paths,
            ssh,
            moving: verb == "mv",
            verb,
            sftp_options,
            parallel,
            connections: many("connections").pop(),
            retry_for: many("retry-for").pop(),
            delta: flag("delta"),
            recursive: flag("recursive"),
            excludes: many("exclude"),
            exclude_from,
            dry_run: flag("dry-run"),
            delete: flag("delete"),
            limit: many("limit").pop(),
            preserve: flag("preserve"),
            owner: flag("owner"),
            sparse: flag("sparse"),
            inplace: flag("inplace"),
            no_clobber: flag("no-clobber"),
            update: flag("update"),
            backup: flag("backup"),
            suffix: many("suffix").pop(),
            inbox: flag("inbox"),
            session: many("session").pop(),
            stdin_name: many("stdin-name").pop(),
            inbox_max: many("inbox-max").pop(),
            inbox_total: many("inbox-total").pop(),
        }
    }
}
