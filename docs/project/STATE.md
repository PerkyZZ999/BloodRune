# BloodRune state

- **Profile:** product (reusable public SDK; ABI and API shapes are costly to reverse)
- **Phase:** 6 complete, S1 to S5 done. Phase 7, release readiness, is next and needs the owner.
- **Goal:** Write native Rune applications in Blood while keeping Rust integration inside a reusable SDK.
- **Decisions:** D-001 to D-006 locked by the owner on 2026-12-28, license MIT.
- **Working now:** a Blood program shows labels, buttons, rows and columns, and gets typed messages from clicks and the keyboard. Lists of 100,000 entries, text fields, themes, progress and messages from worker threads work too. Tests drive the same program headlessly with clicks and keys, and read its tree, picture and accessibility audit.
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

- Rune prints "still quitting" every 3 s in a process that outlives its first window (VALIDATION.md, Found in S2).
- Upstream: that warning, the `rune-embed` regression and the static-link constructor problem are not reported. Filing issues needs the owner's approval.

## Next action

Release gate, for the owner to decide: push and merge `s2-counter` to `main`, whether to tag a first release candidate, and whether to report the upstream problems. Nothing is pushed, tagged or published yet.
