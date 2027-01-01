//! `podssh`. Everything is in the library; this is the shell around it.
//!
//! **`main` decides nothing.** The parse, the two streams and the exit
//! code are all in [`podssh_cli::dispatch`], so a test can exercise the whole
//! path with no process and no pipe — and the shell assertions still run the
//! real binary, because a unit test proves the dispatch and only the binary
//! proves the streams.
//!
//! **The run is on a thread of 16 MiB.** Windows gives the main thread 1
//! MiB, which the futures of a session nested in another road (`podssh ssh
//! --upgrade`, T-167) passed in a debug build; the stack of each thread
//! that podssh starts itself is its own. The first thread waits, and runs
//! what the command sends it, as Linux keeps capabilities for each thread
//! (`podssh_cli::first_thread`, T-629).

/// Descriptor 1 read before Rust's runtime replaces a closed one with
/// /dev/null, so that an answer to a closed stdout is said (T-1234): an
/// entry of the constructors that the loader runs before `main`.
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd"
))]
#[used]
#[unsafe(link_section = ".init_array")]
static NOTE_STDOUT: extern "C" fn() = podssh_cli::output::note_stdout_at_start;
#[cfg(target_vendor = "apple")]
#[used]
#[unsafe(link_section = "__DATA,__mod_init_func")]
static NOTE_STDOUT: extern "C" fn() = podssh_cli::output::note_stdout_at_start;

/// The stack of the thread that runs the command.
const STACK: usize = 16 << 20;

fn main() {
    podssh_cli::fault::install();
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if matches!(args.as_slice(), [verb, flag] if verb == "compat" && flag == "--json") {
        std::process::exit(podssh_cli::man::compat::write(&mut std::io::stdout().lock()));
    }
    // The way of stock `ssh` into a mux is a part of each of its commands.
    #[cfg(any(unix, windows))]
    if let Some(code) = podssh_cli::mux::connect::at_once(&args) {
        std::process::exit(code);
    }
    // A run in the background takes its starter's streams and environment first (Windows).
    let args = podssh_cli::detach::given(args);
    // A detached child releases what it inherited before any thread runs.
    podssh_cli::detach::prepare_process(&args);
    // Each verb's descriptors within the hard limit, not the shell's soft one (T-564).
    podssh_cli::nofile::start();
    // The journal, where stderr is its stream, gets each error line at its
    // priority (T-640): found once, before a thread starts.
    podssh_cli::journal::install();
    // The credentials of Cloudflare Access for the hosts that the settings
    // name, on each road (T-718).
    podssh_cli::access::install();
    let kept = args.clone();
    let first = podssh_cli::first_thread::Waiter::new();
    let run = std::thread::Builder::new().stack_size(STACK).spawn(move || {
        // Its drop, also in a panic, ends the first thread's wait.
        let _ended = podssh_cli::first_thread::Ended;
        podssh_cli::dispatch::main_with_args(args)
    });
    let code = match run {
        // A panic was said on stderr by the thread; 101 is Rust's code for it.
        Ok(thread) => first.wait(thread),
        // This thread runs the command: a job for the first thread runs here.
        Err(_) => podssh_cli::dispatch::main_with_args(kept),
    };
    // A detached run's record says how it ended; any other process has none.
    podssh_cli::detach::lock::ended(code);
    std::process::exit(code);
}
