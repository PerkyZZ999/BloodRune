# Discovery probes

Use a disposable working directory and stop each probe at its time limit. Capture revision IDs, commands, expected and observed results. A timeout leaves the result unresolved. Review before reusing any probe code.

| Probe | Budget | Proof |
|---|---|---|
| A. Native boundary | 30 min | Build a tiny Rust library. Call it from Blood with an integer and UTF-8 bytes containing an embedded zero. Verify length and explicit error return. |
| B. Renderer | 45 min | Run the pinned stock Rune hello example on the active desktop and headlessly. Capture a nonempty PNG and inspect the tree. |
| C. Event round trip | 60 min | Join A and B. Show Count 0, activate once, observe Count 1 in Blood and Rune, close and repeat. |
| D. Failure paths | 30 min | Try a stale handle and ABI mismatch. Confirm controlled failure before rendering. Close while an event is queued. |

If A fails, isolate compiler, linker and runtime using the upstream C example. If B fails, reproduce without custom code. If C fails, compare the reverse-host design. Record go, conditional go or no-go with evidence and identify every unresolved blocker.

## Primary references

- [Blood FFI guide](https://github.com/anomalyco/blood/blob/dev/docs/guide/ffi.md) and [C example](https://github.com/anomalyco/blood/tree/dev/examples/c-library)
- [Rune integration](https://github.com/anomalyco/rune/blob/dev/crates/rune/README.md), [agent guidance](https://github.com/anomalyco/rune/blob/dev/skills/rune/SKILL.md) and [hello](https://github.com/anomalyco/rune/tree/dev/examples/hello)

Resolve moving links to exact commits before implementation. Review the actual API at those commits.

## Results, 2026-12-28

| Probe | Result | Main finding |
|---|---|---|
| A. Native boundary | Pass | Scalars, embedded NUL, invalid UTF-8, short buffers, contained Rust panics and callbacks with owned Blood state all behave |
| B. Renderer | Pass, native and headless separately | Stock hello runs on the Intel HD 4600 through Vulkan |
| C. Event round trip | Pass, native and headless separately | Blood-owned count goes 0 to 1, 100 visible remounts in one process. Click injected into the runtime, not from a physical mouse |
| D. Failure paths | Pass, headless | ABI mismatch creates no session. Stale handles, malformed input and close with a queued press fail in a controlled way |
| Extra. SDK shape | Pass, headless | A separate Blood package with no foreign code uses typed messages and services in handlers |

**Verdict: conditional go.** The reverse-host design was not needed. Details, revisions and unresolved items are in [VALIDATION.md](VALIDATION.md). Probe code stays in `.work/` and is disposable.
