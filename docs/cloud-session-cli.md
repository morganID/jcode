# Cloud session CLI

These commands operate on sessions migrated with `lupus cloud move` or `/cloud`.
They use the session's recorded cloud host rather than silently starting a new
local copy. Sign in to the same Lupus account on the CLI and mobile app.

## Before your first move

`/cloud` with no host targets the Lupus Cloud machine that comes with a paid
Lupus plan, so it needs a Lupus account:

1. Sign in or create an account: `/login jcode` in the TUI, or
   `lupus account login` in a shell. Both open a browser approval page.
2. Choose a plan that includes Lupus Cloud at <https://jcode.sh/pricing>.
3. Run `/cloud`.

Signed out, `/cloud` shows these steps and queues nothing. An expired sign-in
or an account without a paid plan gets the matching step instead of a generic
failure. To use your own machine, pass an SSH alias (`/cloud <ssh-alias>`,
`--host`, or `JCODE_CLOUD_HOST`): that path needs no Lupus account.

```bash
# Keep the original conversation local and migrate a separate child.
lupus cloud fork --session <local-session> --prompt "Continue this task"

# Start a detached turn on a session that already lives on cloud.
lupus cloud send --session <cloud-session> "Run the tests and fix failures"

# Inspect progress or wait for the detached turn to finish.
lupus cloud status --session <cloud-session> --json
lupus cloud wait --session <cloud-session> --timeout 300 --json
lupus cloud logs --session <cloud-session> --lines 100

# Diagnose the cloud path and review recent handoff failures.
lupus cloud doctor --json
lupus cloud problems --limit 5 --json
```

`wait` exits with code 2 when its timeout expires. A timeout does not cancel the
remote turn. Transport and inspection errors are failures, not a successful idle
result. A failed remote turn also makes `wait` exit unsuccessfully. Detached
turns require an inactive session: an already-active daemon agent is rejected
rather than allowing two processes to write the same conversation. The active
owner must release the session before a detached turn can start. Detached
execution requires a Unix cloud host. `doctor` is read-only: it must not
provision or wake a sleeping managed
machine merely to inspect its health. Skipped checks are reported explicitly.

In the TUI, `/mobile` migrates the session and its swarm to the managed Lupus
Cloud host, then requests a push notification targeting that session. If the
session is already on cloud, it requests only the notification. Tap the push in
the mobile app to open the conversation. A push failure does not undo a completed
migration, and `/mobile cancel` only cancels a queued handoff.

The hidden `inspect` and `run-detached` subcommands are the remote protocol used
by the public lifecycle commands. They are not a bypass for migration ownership
or session concurrency checks.
