# bench-warm: podssh, fastssh and stock ssh in one run

One command measures programs that keep an SSH connection open, on the same machine, over the same way, in turns (A B C, B C A, ...), so
that a disturbance hits all of them. It gives one JSON file with every value and one table: p50 / p95 (n), the floor, and the difference of
p50 to the floor. The floor is what no program can go below: round trips, or the size of a copy at the rate of the way.

Python 3 with its standard library, and Go for the delayed way (`netdelay`, built by the script).

## On Linux, against a stand-in

    cargo build --locked --release -p podssh-cli
    python3 scripts/bench-warm/bench.py --work DIR --podssh target/release/podssh --fastssh FASTSSH --fastssh-next FASTSSH_OTHER_BUILD
    python3 scripts/bench-warm/bench.py --work DIR ... warm killed        # only these lines

- `DIR` holds throwaway keys, the state of each program and `result.json`. Its path must be short (a Unix socket's limit is 108 bytes).
- Each program has a stock sshd of its own (this user, key only, MaxSessions 10, ClientAliveInterval 0, all else as sshd has it) and a way of
  its own. No root, and no other sshd or fastssh is touched.
- The way has 145 ms in each direction (`--delays 145,45,0`: `warm` and `stock` run at each, the other lines at the largest). It keeps order,
  charges a round trip for TCP's handshake, and has 100 Mbit/s while a line copies.
- `result.json` has `stand_in`: the delay and throughput of the way itself, measured before each run. Look at it first. It also has how busy
  the machine was before and after each line. `--quiet-wait` waits for a quieter one.
- fastssh runs with `--home DIR/fastssh` and `--command netdelay pipe ...`; podssh main has no such way yet and goes `--direct`. The memory
  of such helpers has a row of its own.

- `jump.py PODSSH JUMP_TEST [COUNT [ROUNDS]]` compares a jump over a dial program, with a carrier for each machine and with a shared one,
  with stock `ssh -W`: the start of COUNT machines, a warm command, the processes and the memory. Its head says what JUMP_TEST is.

| Line | What |
|---|---|
| `warm` | `true` with the program's own client; three repeats, and the JSON has the p50 of each |
| `stock` | `true` with stock ssh through the program |
| `first` | the first connection: `add` and a command with the program running; and with nothing running |
| `killed` | all sshd sessions are killed; the time until a command works, and the commands lost |
| `tunnel` | a standing reverse tunnel carries a word again: after a cut, after its program was killed, while the far sshd holds the port |
| `frozen` | the open connection stands still for 20 s, a new one would work: does a running command end well, and what do new ones take, one started each second (the JSON has each)? |
| `burst40`, `burst100` | so many commands at once |
| `copy`, `copyload` | 48 MB down and up with a checksum; `true` during a copy each way. The floor of the upload is sshd's window of 2 MiB for a session at each round trip |
| `keyecho` | a key on a pty until its real echo |
| `restart` | another build takes over under load |
| `many` | 40 machines: memory, processor time at rest, processes |
| `idle` | bytes at rest |
| `size` | the program's file |

"no" in the table means that the program has no such function or did not do it within the time that the note gives.

**Gaps.** `keyecho` does not see prediction: it waits for the real echo, on Linux only. What the user sees first is for the worker `predict`:
a line with a pty model that takes the shown character. `PodsshHome` in `adapters.py` (`--home`) is a
  home of machines, `PodsshEngine` (`--engine`) one process for each host.

## On Windows 11, with a fastssh that runs already and a real machine

Only `warm`, `stock`, `burst40`, `copy` and `copyload` are possible there. They call the client and nothing else: the script has no code on
this path that starts, stops, restarts or changes a program, and it refuses the other lines. On the machine they run `true`, `echo`, `yes`,
`head`, `cat` and `sha256sum`, and write no file.

`live.py` first asks for the status, which starts nothing, and ends when fastssh or the mux does not hold the machine. It takes the round
trip for the floor from fastssh. In PowerShell, from the root of the repository:

    python scripts\bench-warm\live.py MACHINE --fastssh C:\Users\YOU\fastssh\fastssh.exe --podssh C:\PATH\podssh.exe --home C:\PATH\HOME

- `--podssh` and `--home` are for a `podssh mux --home` that holds the same machine; start it yourself before. Leave them out to measure
  fastssh alone. `--podssh-machine NAME` when the machine has another name there.
- With no line named it runs `warm` and `stock`, less than two minutes. Name `burst40`, `copy` or `copyload` when nobody needs the machine: 40
  commands at once take all its sessions for some seconds, and the copies fill the line. `--mb 48` is 96 MB each way for each program;
  `copyload` copies for about 20 s for each program and direction. Begin with `--mb 5`.
- The table comes on the screen, every value goes to `result.json` (`--json FILE`). It holds no name of the machine or the user.
- A start of a process costs more on Windows and is in every number: `start_of_an_empty_program_ms` in the JSON tells how much a start of
  `python` takes there.

For another program that runs already: `bench.py --given 'LABEL=["PROGRAM", "ARG", ...]'`; the command of the line becomes one last word.
