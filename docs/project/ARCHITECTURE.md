# BloodRune architecture

Follows the locked decisions in [DECISIONS.md](DECISIONS.md). Sections marked with a later slice describe the target, not the current code. S1 to S4 implement it.

## One process, two threads

```text
Blood main thread                         bridge UI thread (Rust)
state, view, update, services             Rune event loop, window, tree, GPU
   |  open(abi, options) ------------------> start, or an explicit error
   |  submit(view batch) ------------------> validate, then apply atomically
   |  next(timeout) <----------------------- bounded event queue
   |  close() -----------------------------> orderly exit, join, drop
```

Blood owns the state and the loop. Rust owns every Rune object. Data is copied across the boundary, so neither side holds the other's pointers after a call returns. Headless sessions use the same thread layout and the same calls.

## One counter click

1. Blood opens a session, runs `view` with count zero and submits a batch. It keeps the messages for that batch, one per button in order.
2. A press runs on the UI thread and queues the button's key. No application code runs there.
3. Blood's `next` returns the event. The bridge looks the key up in the newest submitted view and returns that button's number, so quick clicks survive a view change and a press on a removed button is dropped. The SDK calls `update` once with the message, then submits the new view. Dispatch cannot nest.
4. Close stops delivery, discards queued input, quits Rune through its orderly path, joins the UI thread and invalidates the handle. Control returns to Blood.

Rune's default quit calls `_exit(0)`. The bridge must call `rune::orderly_exit()` before starting the loop, or Blood's cleanup never runs. It must also call `rune::ensure_el_hooks()`, because a static link drops the constructor that registers Rune's paint and accessibility hooks.

## Text, lists and other threads

- **Text fields.** Rune owns the text while the user types. Every edit has a number. Blood's value replaces the text only if Blood had read the newest edit when it made the view.
- **Lists.** Rows are keyed by the entry's ID, and events name their item by key. A press therefore reaches the entry the user saw, or nothing.
- **Workers.** `post` puts a message in a bounded Blood channel and wakes the window. The loop handles at most 64 of them before it looks at input again, then shows the view once. The channel closes with the window, which tells workers to stop.

## ABI

| Operation family | Contract |
|---|---|
| Version and capabilities | Check the major version before creating a thread, device or window. Unknown optional features are unavailable. |
| Open and close | Generation-checked `u64` handles. Reject stale handles before lookup. Close is idempotent from the SDK's view and joins the UI thread. |
| Submit view | Validate sizes, IDs, UTF-8 and opcodes synchronously, before applying. Keep the previous view on error. |
| Next event | Blocks up to a timeout. Integer action IDs of the newest view, bounded queue. A short buffer returns the needed size without losing the event. Coalesce replaceable progress. Preserve activation and close order. |
| Headless | Click, key, tree, audit and PNG capture on the same session handle. Requests run on the UI thread after all earlier views. Only PNG is limited to headless windows. |
| Report failure | Explicit status plus caller-sized diagnostic text. |

Use fixed-width fields, documented alignment and pointer-length pairs. Release memory in its allocating runtime. Check lengths before allocation. Keep Linux path bytes separate from display text.

**Panics and traps.** Every export contains Rust panics and returns a status, which requires unwinding panics in the bridge profile. A Blood trap in the application ends the process with status 101. It is not recoverable, and Blood `defer`s do not run.

## Repository boundaries

- `bridge/` owns Rust exports, the UI thread, the node store and Rune adapters. It builds a static archive.
- `sdk/` is the Blood package `bloodrune`: public types, the run loop and internal foreign declarations. The build recipe places the archive in its ignored `vendor/lib/`.
- `examples/` holds the standalone window, counter and archive consumers.
- `tests/interop/` checks layout, lifetime, malformed inputs and version failures.
- `bench/` measures the archive example against the same program in Rust.

A Blood `.Path` dependency must be a real folder inside the consumer's workspace, and a fetched Git package cannot contain the built archive. Outside consumers therefore clone a release into their workspace. A submodule needs a parent repository with SHA-256 objects. The README has the steps.

Keep widget styling in typed Blood tokens. A list holds only the rows on or near the screen. The bridge reports which rows it needs and Blood sends them, so the complete model never crosses the ABI. A generator becomes useful only after two manually proven components reveal repeatable mappings.

## Test strategy

Blood headless tests cover behaviour. Native tests run in a private virtual KWin session, so they never disturb the desktop, and require a visible window with a bound adapter before acting. No migrations, secrets or services apply. Rollback is reverting a pin or a commit.
