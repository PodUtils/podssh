Proposed job entries for this area. The lead assigns permanent numbers.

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

Check runner birth on Linux and report uncertainty on stop. The runner marks each command and stop rescans for marked processes, including those in other sessions. Clearing the environment defeats the mark. Full containment requires a delegated cgroup or a native supervisor which adopts orphans before starting the command.

## Prove

Exercise a stale runner record and keep stop results conservative. In job_machine, check that status, activity and stop see an orphan after a second fork and setsid, and that stop observes its exit.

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

T-1306 covers JSON replies. Activity across jobs and safe machine release also need evidence of what survived.

## Approach

Include measured sizes, child identity and end time. Report unknown when release safety cannot be established.

## Prove

Read old and new job records, including a command with tabs.

# T-NEW-JOB-5: Reserve start requests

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

Atomically reserve caller IDs and retain receipts when a job is removed. Include the layout, launch options and limit in the request comparison. T-1306 covers the versioned replies.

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

Bound each page with --limit. Rotate two parts per stream with --log-max and report the gap at an expired cursor. Keep deployment and lease policy in the caller. The report records parity and remaining gaps.

## Prove

Read a page inside a stream, then resume at its next offset.
