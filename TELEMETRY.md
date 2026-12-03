# Lupus Telemetry

**Lupus collects no telemetry.**

All telemetry was removed from this codebase. There is no event collection, no
usage reporting, no crash reporting, no onboarding funnel tracking, no provider
account reporting, and no transcript sharing.

## What was removed

- The telemetry client crate's entire implementation: event builders, HTTP
  delivery, background send queue, usage outbox, transcript upload, OAuth
  account email tracking, discovery reporting, onboarding traces, and
  concurrency leases.
- The `telemetry.jcode.sh` endpoints (`/v1/event`, `/v2/usage`, `/v1/transcript`,
  `/v1/oauth-account`) and the Cloudflare Worker that served them.
- The install-funnel `curl` calls in `scripts/install.sh`, along with the
  `JCODE_INSTALL_CONVERSION_ID` persistence that fed them.
- The `telemetry` command and `/telemetry` settings now report the feature as
  permanently disabled and cannot enable it.

## What remains

`crates/jcode-telemetry-core` is an inert API shim. It preserves the public
function names callers already use, but every function is a no-op and every
query reports `disabled`. The crate has no HTTP client, no endpoint, no queue,
no installation ID, and no filesystem state.

Some older documents under `docs/` still describe the previous telemetry
policy. Those passages are historical; this file is authoritative.

## Verifying

```bash
lupus telemetry status          # Usage telemetry: disabled
strings "$(command -v lupus)" | grep telemetry.jcode.sh   # no matches
```
