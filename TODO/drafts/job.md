Proposed job entries for this area. The lead assigns permanent numbers.

# T-NEW-JOB-1: Keep separate job streams

**Source:** Job keeper replacement request
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

A consumer needs the original error and output streams.

## Premise

The runner redirects both streams to out.

## Approach

Drain each stream into its own file and append to the combined log.

## Prove

Read each stream and check the combined byte count and the saved exit status.

# T-NEW-JOB-2: Resume a byte stream

**Source:** Job keeper replacement request
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

A program must resume after losing its connection.

## Premise

Follow counts bytes internally. A new client cannot specify its position.

## Approach

Expose a cursor with binary-safe chunks and reject offsets beyond the file.

## Prove

Resume each stream inside a chunk, at EOF and after reconnect.

# T-NEW-JOB-3: Track ownership through stop

**Source:** Job keeper replacement request
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

A stop must account for children that escape their session.

## Premise

A reparented process may leave its session and erase every user-space marker. A shell cannot atomically signal by PID and start time.

## Approach

Check runner birth on Linux and report uncertainty on stop. Full containment requires a delegated cgroup or a native supervisor which adopts orphans before starting the command.

## Prove

Exercise a stale runner record and keep stop results conservative.

# T-NEW-JOB-4: Inspect jobs and machine activity

**Source:** Job keeper replacement request
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

A scheduler needs machine-readable facts before it releases a host.

## Premise

The list has a command, state, start and shell status.

## Approach

Include measured sizes, child identity and end time. Report unknown when release safety cannot be established.

## Prove

Read old and new job records, including a command with tabs.

# T-NEW-JOB-5: Reserve start requests and version replies

**Source:** Job keeper replacement request
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

A caller must be able to reconcile a start whose reply was lost.

## Premise

An interrupted start can leave a running command without its reply.

## Approach

Atomically reserve caller IDs and retain receipts when a job is removed.

## Prove

Repeat a request concurrently and after removal. Count executions.

# T-NEW-JOB-6: Compare keeper capabilities and bound a page

**Source:** Job keeper replacement request
**Category:** feature
**Milestone:** backlog
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

The caller needs small log pages and an account of remaining differences.

## Premise

The other keeper has bounded reads and rotating storage, setup receipts and lease management.

## Approach

Add bounded reads. Keep deployment and lease policy in the caller. The report records parity and remaining gaps.

## Prove

Read a page inside a stream, then resume at its next offset.
