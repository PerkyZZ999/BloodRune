# MVP requirements

Acceptance criteria. The owner confirmed this MVP boundary on 2026-12-28. Each row describes a check the agent must demonstrate on production code. Discovery probes do not satisfy them. R-009 to R-011 were added from discovery evidence.

## S1 Run a native Blood window

- **R-001** A documented build from a clean checkout shows a Blood-defined title and label on Linux.
- **R-002** An incompatible bridge fails with a readable error before creating the window.

## S2 Interact with a counter

- **R-003** One click and one keyboard activation advance the count from zero to two.
- **R-004** Closing during input never delivers an event to destroyed state across 100 mount cycles.

- **R-009** After the user or the app closes the window, control returns to Blood, cleanup code runs and `main` chooses the exit status.
- **R-010** A trap in a Blood handler ends the process promptly with a nonzero status and a Blood source location. It never hangs on the UI thread.

## S3 Inspect an application headlessly

- **R-005** A script captures the tree and PNG before and after activation and asserts the changed label.

- **R-011** Every interactive control in the examples has a role and a nonempty accessible name in the captured tree.

## S4 Browse a synthetic archive

- **R-006** Search 100,000 synthetic entries and retain selection by stable ID across resorting. Mounted rows remain bounded by viewport and overscan.
- **R-007** A synthetic background job updates progress and cancels without blocking input or updating closed views.

## S5 Verify the consumer handoff

- **R-008** Publish local setup steps and paired measurements for startup, frame times, peak RSS and teardown on the same host.

## Validation method

| Requirements | Method |
|---|---|
| R-001, R-008 | Clean-checkout script plus recorded measurements |
| R-002, R-004, R-009, R-010 | Automated interop tests, including visible windows in a private virtual compositor |
| R-003, R-005, R-011 | Blood headless tests, plus one manual native check with a physical mouse and keyboard |
| R-006, R-007 | Blood headless tests with a mounted-row bound and fault injection |

## Not in the MVP

An exhaustive Rune mirror, `rune-kit` coverage, a code generator, a custom renderer, hot reload, multiple windows, Windows, macOS, web, packaged binaries and any Zypit code.
