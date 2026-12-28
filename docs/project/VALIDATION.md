# Validation log

Host for V-01 to V-13: HP ZBook 15, i7-4700MQ, 30 GiB RAM, CachyOS, KDE Plasma on Wayland, Mesa 26.3.3. Rune selected the Intel HD Graphics 4600 over Vulkan. Blood 0.0.25 (`427981f4`), Rune `7aa7e21b`, rustc 1.101.0, Clang 23.1.7. Builds are debug builds up to V-09, and use the release bridge from V-10. Raw logs stay in `.work/`. Paths below are relative to the repository.

## Gates

| Date | Gate | Result |
|---|---|---|
| 2026-12-28 | Intake | Pass. Repository was empty apart from the kit, no `AGENTS.md`, remote empty and SHA-256. State, profile and next action recorded |
| 2026-12-28 | Idea | Pass. Owner approved the brief ("Approve all, use MIT") |
| 2026-12-28 | Discovery | Pass, conditional go |
| 2026-12-28 | Spec, decision lock | Pass. Owner approved the MVP boundary and D-001 to D-006, with MIT |
| 2026-12-28 | Architecture | Pass. [ARCHITECTURE.md](ARCHITECTURE.md) follows the locks, slices are in the roadmap |
| 2026-12-28 | Slice S1 | Pass for R-001, R-002, R-009 and R-010, on the evidence below |
| 2026-12-28 | Slice S2 | Pass for R-004 and R-003, including the owner's manual check |
| 2026-12-28 | Slice S3 | Pass for R-005 and R-011, on the evidence below |
| 2026-12-28 | Slice S4 | Pass for R-006 and R-007, on the evidence below |
| 2026-12-28 | Slice S5 | Pass for R-008, on the evidence below. Nothing is tagged or published |

## Discovery evidence, 2026-12-28

| ID | Check | Observed |
|---|---|---|
| V-01 | Stock Rune: `cargo build --locked -p hello` with 2 jobs, then `hello --snap off.png --tree off.json --settle` without display variables, then `hello` on the desktop | Built in 4 min 54 s. Headless: 640x400 PNG and tree. Native: window seen and captured. The 320x200 request opened noticeably larger, because Rune defaults to a 420x400 minimum size |
| V-02 | Probe A: `blood test` against a small Rust library | 1 test passed: scalars, bytes with NUL, invalid UTF-8, short buffer, contained panic, callback state in `std.hot` |
| V-03 | Linking | Absolute, relative and `$ORIGIN` rpaths are not usable for a project-local library. Shared needs `LD_LIBRARY_PATH`. Static works: 114 MB debug executable, about 3 s, runs from another directory |
| V-04 | Probe C headless: `blood test` | 2 tests passed: click 0 to 1, keyboard 1 to 2, tree and PNG before and after, plus the failure paths of probe D |
| V-05 | Probe C native, private virtual KWin, each cycle waits for a visible window and bound adapter | 100 open, click, close cycles, exit 0. RSS 181.6 MB at cycle 1, 190.4 MB at cycle 100. Compositor close request reached Blood, which exited cleanly. Also run once on the real desktop and captured |
| V-06 | Upstream `cargo test --profile dev -p rune-embed --lib` | **26 passed, 4 failed.** `memo_with_hash` replaces key `embed:N` with `embed:m:N`, so click, focus and rect lookups miss. The probe looks nodes up by the replaced key |
| V-07 | `rune-embed` source review | No virtual rows, scroll events, images, icons, key handlers or motion |
| V-08 | Separate SDK and consumer packages, `blood check` and run | Consumer has no foreign declarations. Three clicks gave count 3, with a service used in the handler |
| V-09 | Trap inside a handler | Exit 101 with Blood file and line, no hang |

### Failures found and resolved

- The first native run exited 0 without Blood's teardown message. Rune's default quit calls `_exit(0)`. Fixed in the probe with `rune::orderly_exit()`.
- The first native cycles clicked before the window was visible. The check now requires visibility and an adapter.

### Unresolved

- No physical mouse or keyboard input was exercised on the native window.
- After the first quit, Rune's process-global watchdog prints "still quitting" every 3 s while later sessions run. Harmless in the probe, but it would confuse users who remount.
- RSS grew about 9 MB over 100 cycles. Not yet known whether it is bounded.
- Not measured: release builds, frame times, submit cost, X11, NVIDIA, other compositors.

## Slice S1 evidence, 2026-12-28

Production code. "Virtual KWin" means a real Wayland window in a private compositor, not the desktop.

| ID | Check | Observed |
|---|---|---|
| V-10 | Clean copy of the sources in an empty folder: `scripts/setup.sh`, then `blood test`, then `tests/interop/run.sh` | Passed in 8 min 31 s with 6 jobs, including the compiler download. Cargo already had the crates cached |
| V-11 | `cargo test --release --lib`, `cargo clippy`, `cargo fmt --check`; `blood check`, `blood test`, `blood lint` | 9 Rust and 3 Blood tests passed, no findings |
| V-12 | `tests/interop/run.sh`, virtual KWin, about 8 s | Passed. Title reaches the compositor, label pixels are drawn, app and user close both return to Blood and `main` picks status 7, closing immediately after opening works, a trap in a view exits 101 with its source file, a wrong ABI makes no Wayland connection, no display gives a readable error and status 1 |
| V-13 | Consumer outside this repository, `blood check` only | A real copy inside the workspace works. A symlink and a path outside the workspace are refused by Blood |

### Failures found and resolved in S1

- **Blank windows.** Every test passed while the label was missing on screen. A static link drops the constructor that registers Rune's paint and accessibility hooks. The same archive in a plain C program was blank too, and a pure Rust program was not. Fixed with `rune::ensure_el_hooks()`. The pixel check was confirmed to fail on the broken bridge (7% peak brightness) before the fix.
- The first clean setup failed, because the Blood archive has no top-level folder. The script now unpacks into a versioned one.
- The interop suite started desktop helpers that outlived it. Its private bus can no longer start services.

### Not covered by S1

- Physical mouse and keyboard input, X11, NVIDIA and other compositors.
- Labels with the light theme are not checked on screen.

## S1 repeated on the main PC, 2026-12-28

A separate platform from the ZBook: Ryzen 7 5800XT (8 cores, 16 threads), 39 GiB RAM, Intel Arc B580 with Mesa 26.3.3, CachyOS with kernel 6.18.68, KDE Plasma 6.8.4 on Wayland. The only active display was a Sunshine virtual output at scale 1. rustc 1.100.1, Clang 23.1.7, same Blood and Rune pins, commit `1437366`.

| ID | Check | Observed |
|---|---|---|
| V-14 | Fresh clone, `JOBS=12 scripts/setup.sh` | Passed in 2 min 47 s, including the compiler and Rune downloads |
| V-15 | All Rust and Blood checks from README.md, plus `cargo clippy` and `cargo fmt --check` | 9 Rust and 3 Blood tests passed, no findings |
| V-16 | `tests/interop/run.sh`, virtual KWin | All passed |
| V-17 | `window.main` on the real desktop | Title and label visible in a capture. Rune picked the Arc B580 over Vulkan, the compositor's GPU. Closed through KWin as the title bar button would, exit 0. 71 MB RSS after 3 s |

## Slice S2 evidence, 2026-12-28

Main PC. The owner was playing a game during most of this, so times are rough. "Compositor input" is sent through KWin's libei interface and reaches the window like a physical device's events.

| ID | Check | Observed |
|---|---|---|
| V-18 | `cargo test`, `cargo clippy`, `cargo fmt --check`, `blood check`, `blood test`, `blood lint` | 12 Rust and 5 Blood tests passed, no findings. After 20 renders a click, Enter and Space each press a button exactly once (W-006) |
| V-19 | Counter example in `tests/interop/run.sh`, virtual KWin, compositor input | No input 0. One click 1. Click then Enter 2. Tab, Enter, Space 2. Five fast clicks 5. Two clicks, Reset, click 1 |
| V-20 | 100 windows, each with a bound GPU, closed with a press still unread (same suite, Rust test) | Passed in about 4 s. The press reached neither the closed handle nor the next window, and old handles stay stale. With cancellation removed the test fails in cycle 1 |
| V-21 | Memory over 600 of those cycles | 73 MB at cycle 1, 109 MB at cycle 100, 102 to 109 MB from there to cycle 600. Bounded |
| V-22 | View encodings, 3,000 buttons, best of 2,000 or more runs, equal validation | Binary 25 us to encode in Blood and 450 to 530 us to decode in Rust, 95 kB. JSON 119 us and about 750 to 790 us, 158 kB. A 4-item view is below 1 us either way. Binary stays |
| V-23 | Owner used the counter on the real desktop, Arc B580 | "It worked perfectly fine". Exit 0 (W-023) |

### Found in S2

- Rune presses a focused button with Space only, the macOS habit. The bridge turns on Enter as well.
- The quit warning comes from one reporter thread that Rune starts at the first quit in a process and never stops. It prints "still quitting" to stderr every 3 s for as long as the process lives after its first window closed. Nothing hangs. Rune offers no public switch, so this needs an upstream fix.

### Not covered by S2

- Touch, X11, NVIDIA and other compositors.
- Clicking and pressing keys from a Blood test, which needs the headless API of S3.

## Slice S3 evidence, 2026-12-28

Main PC, headless on the Arc B580 unless noted. ABI 3.

| ID | Check | Observed |
|---|---|---|
| V-24 | `examples/counter/main_tests.blood` through `blood test` | A click and Enter count from 0 to 2 in the tree and in Blood's state. The same script reports failure when `update` ignores the messages (W-010). Pictures differ between 0 and 1 |
| V-25 | The same tests without `DISPLAY` and `WAYLAND_DISPLAY` | Passed. No display server is needed |
| V-26 | Accessibility audit | Empty for the counter. Reports a pressable element without a name (W-022). The bridge already refuses a button without a label |
| V-27 | Regression: 13 Rust and 9 Blood tests, lints, `tests/interop/run.sh` on virtual KWin | All passed |

### Not covered by S3

- A machine without any GPU. Headless pictures need a Vulkan adapter, a software one included.
- Byte-identical pictures across different GPUs or drivers. Compare trees there instead.

## Slice S4 evidence, 2026-12-28

Main PC, ABI 4. The archive example holds 100,000 made-up entries.

| ID | Check | Observed |
|---|---|---|
| V-28 | Headless archive tests through `blood test` | At most 48 rows exist at five scroll positions, and the last entry can be reached and chosen. The selection stays on its entry through sorting, searching, and a search that hides it |
| V-29 | Recycled rows (W-012) | A click that is still waiting while a search or a scroll puts other entries in its row chooses the clicked entry or nothing |
| V-30 | Late progress (W-014) | Progress and completion queued behind a cancellation, or left over from an earlier run, change nothing. The test fails when the run ID check is removed. A real worker thread was cancelled while posting |
| V-31 | Text fields | An answer to an older edit does not undo newer typing, tested in Rust |
| V-32 | `tests/interop/run.sh`, virtual KWin, compositor input | Typing "map", 20 wheel notches and a click choose a "map" entry. An import is cancelled while it runs. Closing during an import stops the worker, exit 0 |
| V-33 | Regression: 17 Rust and 16 Blood tests, lints, 100 close cycles | All passed |

### Decided in S4

- The bridge lays out only the rows Blood sends, at fixed heights, and asks for more. Rune's own `virtual_rows` calls back for every row's key on each change, which would need the whole model on the Rust side.

### Not covered by S4

- Rows of different heights, and lists taller than 16,777,216 points (about 600,000 rows of 28 points), which are refused.
- Keyboard focus on a row is lost once it scrolls out of the rows that exist.
- A quick jump shows empty rows until Blood answers, normally for a frame or two. Not measured yet.

## Slice S5 evidence, 2026-12-28

Main PC. `bench/run.sh 5` compares `examples/archive` with the same program in Rust, `bench/native`: same 100,000 entries, controls, look and Rune build, driven by the same compositor input (60 wheel notches, a search, a click) in a virtual KWin session at 60 Hz. The desktop was in use, but the runs agree closely.

| ID | Check | Observed |
|---|---|---|
| V-34 | Paired measurement, Arc B580, 5 runs each after a warm-up, alternating. Median (lowest to highest) | See the table below |
| V-35 | `tests/consumer.sh` | Both examples check, pass their tests and build in a new outside workspace, with no foreign code and no direct bridge call |
| V-36 | Fresh local clone of the S5 commit, `JOBS=6 scripts/setup.sh`, then every test in README.md | Set up in 2 min 31 s with Cargo's downloads cached. 17 Rust and 16 Blood tests, `tests/consumer.sh` and `tests/interop/run.sh` passed |

| Measure | Rune in Rust | BloodRune |
|---|---|---|
| Startup to first full frame (ms) | 60.6 (57.6 to 65.8) | 68.8 (67.3 to 76.3) |
| Frame time without waiting for the GPU, median (ms) | 0.77 (0.74 to 0.79) | 0.39 (0.38 to 0.41) |
| The same, p95 (ms) | 1.18 (1.12 to 1.20) | 1.31 (1.30 to 1.34) |
| CPU time of the whole process during input (s) | 0.26 (0.25 to 0.27) | 0.21 (0.20 to 0.22) |
| Peak memory (MB) | 94.9 (93.9 to 96.3) | 91.4 (91.2 to 92.3) |
| Close request to process exit (ms) | 15.4 (15.4 to 15.4) | 31.4 (15.4 to 31.5) |

How to read it:

- BloodRune's cheaper median frame does not mean Blood is faster than Rust. The Rust program uses Rune's own `virtual_rows`, which looks at the key of all 100,000 rows whenever the list scrolls to new ones. The bridge only moves rows it already has.
- Both stay far below the 16.7 ms a 60 Hz frame allows. That settles the frame budget condition in BRIEF.md for this host.
- An earlier run without a warm-up showed 457 ms for the Rust program, which ran first with cold caches. First starts after a build or a driver update are slower for both.

### Not covered by S5

- The ZBook and any other GPU. Run `bench/run.sh` there and compare only figures from the same host.
- Input latency, and how long rows stay empty after a jump.

## Release candidate v0.1.0-rc.1, 2026-12-28

| ID | Check | Observed |
|---|---|---|
| V-37 | New project outside this repository, BloodRune cloned from GitHub and ignored by Git | Checks, passes its tests and builds |
| V-38 | The same as a Git submodule | Works in a SHA-256 repository. Git refuses it in a SHA-1 one: "cannot add a submodule of a different hash algorithm". The README recommended submodules before this and now recommends a clone |

The owner asked for the tag. It is a Git tag only, with no packaged download. The owner has not tried the archive example by hand.
