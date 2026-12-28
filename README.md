# BloodRune

Write native Rune applications in Blood while keeping Rust integration inside a reusable SDK.

**Status: early development, Linux only.** A Blood program can open a native Rune window with text, buttons, text fields, long lists and progress bars, and react to input and to worker threads. Tests can drive the same program without a display. Names and signatures will change. See the [validation log](docs/project/VALIDATION.md) for what was and was not tested.

```blood
fn view(c: Counter, mut v: bloodrune.View<Msg>) {
    v.label("count", "Count: ${c.count}")
    v.row() { mut v =>
        v.button("add", "Add one", Msg.Add)
        v.button("reset", "Reset", Msg.Reset)
    }
}

bloodrune.run("BloodRune counter", 360.0, 200.0, mut state, view, update)?
```

The whole program is [examples/counter/main.blood](examples/counter/main.blood). [examples/window/main.blood](examples/window/main.blood) is the smallest one, and [examples/archive](examples/archive/main.blood) searches 100,000 entries and runs a cancellable background job.

## Build and run

You need x86-64 Linux with a Vulkan driver, `curl`, Clang 16+, and Cargo with Rust 1.99+. The first setup downloads the pinned Blood compiler and compiles Rune, which takes several minutes. Everything stays in this folder and Cargo's cache.

```bash
scripts/setup.sh
```

```bash
.work/toolchain/blood-0.0.25/blood run counter.main
```

```bash
.work/toolchain/blood-0.0.25/blood run archive.main
```

Test your own program the way the [counter tests](examples/counter/main_tests.blood) do, with no display server:

```blood
let w: bloodrune.Window<Msg> = bloodrune.Window.headless(360.0, 200.0)?
defer bloodrune.Window.close(move w)
w.pump(mut state, view, update)?
w.click("add")?
w.pump(mut state, view, update)?
assert w.tree()?.contains("Count: 1")
```

`w.press`, `w.type_text`, `w.png` and `w.audit` work the same way.

This repository's tests:

```bash
.work/toolchain/blood-0.0.25/blood test
```

```bash
CARGO_TARGET_DIR=.work/target cargo test --locked --release --lib --manifest-path bridge/Cargo.toml
```

```bash
tests/consumer.sh
```

```bash
tests/interop/run.sh
```

The last one opens real windows in a private virtual KWin session. It also needs `kwin_wayland`, `dbus-run-session`, `busctl`, `spectacle`, ImageMagick, `libei` and PyGObject for `/usr/bin/python3`.

Measure the archive example against the same program written in Rust. The first run compiles Rune once more, and the report ends up in `.work/bench/report.md`:

```bash
bench/run.sh
```

On a Ryzen 7 5800XT with an Arc B580 both start in under 0.1 s, draw frames in about 1 ms and use about 95 MB. See [the figures and what they mean](docs/project/VALIDATION.md#slice-s5-evidence-2026-12-28).

## Use it from your own project

Blood requires path packages to be real folders inside your workspace, not symlinks. Clone a release into your project, build it, and tell Git to ignore it:

```bash
git clone --branch v0.1.0-rc.1 https://github.com/PerkyZZ999/BloodRune.git bloodrune
```

```bash
bloodrune/scripts/setup.sh
```

```bash
echo /bloodrune/ >> .gitignore
```

A Git submodule works only if your own repository also uses SHA-256 objects, which is not Git's default. The setup puts the matching compiler in `bloodrune/.work/toolchain/blood-0.0.25/blood`.

Then list the SDK in your `workspace.blood`:

```blood
Workspace { members: ["myapp", "bloodrune/sdk"], toolchain: "0.0.25" }
```

and depend on it in `myapp/package.blood`:

```blood
deps: [Dep { name: "bloodrune", source: .Path { path: "../bloodrune/sdk" }, allow_ffi: true }]
```

A Git dependency does not work, because the compiled bridge is not committed.

## Project documents

1. Read [the brief](docs/project/BRIEF.md) and [current state](docs/project/STATE.md).
2. Review [requirements](docs/project/REQUIREMENTS.md) and [locked decisions](docs/project/DECISIONS.md).
3. Check [architecture](docs/project/ARCHITECTURE.md), [roadmap](docs/project/ROADMAP.md) and [work items](docs/project/WORK_ITEMS.md).
4. Record actual results in [validation](docs/project/VALIDATION.md).

Use [greenfield-project-workflow](https://github.com/PerkyZZ999/greenfield-project-workflow). Plans are drafts until recorded as confirmed in the decision log.

Launch with [the kickoff prompt](BloodRune_Kickoff.md). On the HP ZBook, read [its guide](docs/project/ZBOOK.md) before compiling. On a new machine, follow [resuming on another machine](docs/project/STATE.md#resuming-on-another-machine).

## License

[MIT](LICENSE). Binaries you distribute also contain Rune and its dependencies, whose notices must be included.
