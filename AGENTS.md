# AGENTS.md

BloodRune is an SDK for writing native [Rune](https://github.com/anomalyco/rune) applications in [Blood](https://github.com/anomalyco/blood). A Rust static library hosts Rune behind a small C ABI, and a Blood package wraps that ABI. Linux x86-64 only. Early development.

## Start here

1. Read [docs/project/STATE.md](docs/project/STATE.md) for the current slice and next action.
2. Follow the `greenfield-project-workflow` skill. Work items are in [WORK_ITEMS.md](docs/project/WORK_ITEMS.md).
3. Decisions D-001 to D-006 in [DECISIONS.md](docs/project/DECISIONS.md) are locked. Change one only when its reopen condition is met and the owner agrees.

## Commit after each slice

**Commit your work at the end of every slice (S1, S2, …). Do not start the next slice with the previous one uncommitted.** Before the commit:

1. Every check under [Test](#test) passes.
2. `VALIDATION.md` has the results, `WORK_ITEMS.md` is ticked and `STATE.md` names the next action. They belong in the same commit.
3. `git status` shows no logs, screenshots, built archives or personal data.

The subject is one imperative sentence, such as "Add the interactive counter". The owner has approved these commits in advance. Pushes, pull requests, releases and upstream issues still need a request each time.

## Layout

| Path | Contents |
|---|---|
| `bridge/` | Rust crate: C exports (`lib.rs`), UI thread and handles (`session.rs`), view decoding and elements (`view.rs`) |
| `sdk/` | Blood package `bloodrune`: public API (`window.blood`), foreign declarations (`bridge.blood`), tests (`*_tests.blood`) |
| `examples/` | Standalone Blood programs that use only the public API |
| `tests/interop/` | Tests against real windows in a private virtual KWin session |
| `tests/consumer.sh` | Builds the examples as an outside project would |
| `bench/` | `run.sh` measures the archive example against its Rust twin in `bench/native/` |
| `docs/project/` | State, requirements, decisions, architecture and validation log |
| `.work/` | Git-ignored: compiler, Cargo target directory, logs, throwaway experiments |

## Set up and run

Needs Clang 16+, Cargo with Rust 1.99+, `curl` and a Vulkan driver. Set `JOBS` to suit the CPU.

```bash
JOBS=8 scripts/setup.sh
```

```bash
.work/toolchain/blood-0.0.25/blood run counter.main
```

**Run `scripts/setup.sh` again after every change in `bridge/`.** Blood links the copied archive in `sdk/vendor/lib/`, so without this you test the old bridge.

## Test

```bash
.work/toolchain/blood-0.0.25/blood check
```

```bash
.work/toolchain/blood-0.0.25/blood test
```

```bash
.work/toolchain/blood-0.0.25/blood lint
```

```bash
CARGO_TARGET_DIR=.work/target cargo test --locked --release --lib --manifest-path bridge/Cargo.toml
```

```bash
CARGO_TARGET_DIR=.work/target cargo clippy --locked --release --all-targets --manifest-path bridge/Cargo.toml -- -D warnings
```

```bash
cargo fmt --check --manifest-path bridge/Cargo.toml
```

```bash
tests/consumer.sh
```

```bash
tests/interop/run.sh
```

The last one also needs `kwin_wayland`, `dbus-run-session`, `busctl`, `spectacle`, ImageMagick, `libei` and PyGObject for `/usr/bin/python3`. It never touches the desktop session. To run one test, use `blood test -k "part of its name"` or add a name filter to `cargo test`.

## Rules for the code

- Bump `ABI_VERSION` in both `bridge/src/lib.rs` and `sdk/bridge.blood` when an export, status value or view encoding changes.
- Treat everything that crosses the ABI as untrusted: check lengths, UTF-8, handles and opcodes before use. A refused view leaves the previous one on screen.
- Every Rust export goes through `export()`, which contains panics. Keep `panic = "unwind"`.
- No Blood function pointer crosses the ABI. Blood owns the state and pulls events.
- Applications must never need `extern`, numeric IDs or Rust.
- Blood and Rune are pinned together (D-004) and change fast. Check APIs in the pinned source and `blood guide`, not from memory.
- Rune is built as a static archive, which drops its startup constructors. Keep the `rune::ensure_el_hooks()` and `rune::orderly_exit()` calls, or windows open blank and quitting ends the process.
- Test new behaviour, and confirm that a new test can fail. An accessibility tree check does not prove that pixels are drawn.

## Boundaries

- No system-wide or driver changes. Downloads the project needs are fine and stay in this folder or Cargo's cache.
- Report native and headless results separately, and record what was not tested.
- There is no CI. The commands above are the gate.
