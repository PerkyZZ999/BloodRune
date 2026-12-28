# BloodRune state

- **Profile:** product (reusable public SDK; ABI and API shapes are costly to reverse)
- **Phase:** 6, implementation. S1 and S2 complete, S3 next.
- **Goal:** Write native Rune applications in Blood while keeping Rust integration inside a reusable SDK.
- **Decisions:** D-001 to D-006 locked by the owner on 2026-12-28, license MIT.
- **Working now:** a Blood program shows labels, buttons, rows and columns, and gets typed messages from clicks and the keyboard. Its state survives the window. No headless API yet.
- **Repository:** `main` on GitHub (PerkyZZ999/BloodRune, public), SHA-256 object format. Pushes need the owner's request.
- **Local work area:** `.work/` (Git-ignored) holds the Blood toolchain, upstream checkouts, disposable probes, logs and the Cargo target directory.

- **Machine:** the owner's main PC (CachyOS, x86-64, Arc B580) since 2026-12-28. S1 passes there too (V-14 to V-17). Earlier results come from the HP ZBook 15.

## Resuming on another machine

1. Clone with Git 2.45 or newer (this repository uses SHA-256 objects), then run `scripts/setup.sh`. `JOBS` sets the Cargo job count, default 4.
2. Run every test command in README.md, and look at the example window on the real desktop.
3. Record the CPU, GPU, driver, session type and the adapter Rune picks in VALIDATION.md, as a separate platform from the ZBook. ZBOOK.md applies only to the laptop, but its inventory commands work anywhere.

`.work/` is not in Git. The setup script recreates the compiler and bridge. Clone the upstream sources at the pins in DECISIONS.md when they are needed for reading. The disposable probes stay on the laptop; SPIKE.md holds their findings.

Owner permissions so far: necessary downloads for this project need no separate approval and stay project-local. Work is committed at the end of each slice without asking (2026-12-28, see AGENTS.md). System-wide or driver changes, pushes and upstream issues each need the owner's request or approval.

## Open loops

- W-023: the owner still has to try the counter with a physical mouse and keyboard.
- Rune prints "still quitting" every 3 s in a process that outlives its first window (VALIDATION.md, Found in S2).
- Upstream: that warning, the `rune-embed` regression and the static-link constructor problem are not reported. Filing issues needs the owner's approval.

## Next action

Once the owner approves S3, start W-009: headless input and capture for the counter.
