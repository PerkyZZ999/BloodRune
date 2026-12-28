# BloodRune state

- **Profile:** product (reusable public SDK; ABI and API shapes are costly to reverse)
- **Phase:** 6, implementation. S1 complete, S2 next.
- **Goal:** Write native Rune applications in Blood while keeping Rust integration inside a reusable SDK.
- **Decisions:** D-001 to D-006 locked by the owner on 2026-12-28, license MIT.
- **Working now:** a Blood program opens a native Rune window with a title and text, and regains control when it closes. No input or headless API yet.
- **Repository:** `main` on GitHub (PerkyZZ999/BloodRune, public), SHA-256 object format. Pushes need the owner's request.
- **Local work area:** `.work/` (Git-ignored) holds the Blood toolchain, upstream checkouts, disposable probes, logs and the Cargo target directory.

- **Machine:** development moves from the HP ZBook 15 to the owner's main PC (CachyOS, x86-64) from 2026-12-28. All results in VALIDATION.md so far come from the ZBook. Nothing has run on the PC yet.

## Resuming on another machine

1. Clone with Git 2.45 or newer (this repository uses SHA-256 objects), then run `scripts/setup.sh`. `JOBS` sets the Cargo job count, default 4.
2. Run every test command in README.md, and look at the example window on the real desktop.
3. Record the CPU, GPU, driver, session type and the adapter Rune picks in VALIDATION.md, as a separate platform from the ZBook. ZBOOK.md applies only to the laptop, but its inventory commands work anywhere.

`.work/` is not in Git. The setup script recreates the compiler and bridge. Clone the upstream sources at the pins in DECISIONS.md when they are needed for reading. The disposable probes stay on the laptop; SPIKE.md holds their findings.

Owner permissions so far: necessary downloads for this project need no separate approval and stay project-local. System-wide or driver changes, commits, pushes and upstream issues each need the owner's request or approval.

## Open loops

- Physical mouse and keyboard input has not been exercised (S2).
- Memory growth and the false quit warning across remounts (W-021).
- Upstream: the `rune-embed` regression and the static-link constructor problem are not reported. Filing issues needs the owner's approval.

## Next action

On the main PC, repeat the S1 checks as described above. Then, once the owner approves S2, start W-005: buttons, layout and typed messages for the counter.
