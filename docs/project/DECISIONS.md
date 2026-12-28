# Decisions

Chosen direction (from the kickoff): Blood-facing SDK, Rune renderer, Rust internals, Linux first, separate repository. Zypit follows the reusable bindings.

D-001 to D-006 are **locked**. Owner for all: PerkyZZ999. Proposed and confirmed by the owner on 2026-12-28 ("Approve all, use MIT"). Change one only through the change-impact loop, when a reopen condition is met. Evidence IDs refer to [VALIDATION.md](VALIDATION.md).

## D-001 Blood owns the process and pulls events

- **Status:** locked
- **Decision:** A Blood executable owns `main`, application state and the update loop. Rune runs on one dedicated UI thread inside the bridge. Blood blocks on "next event", updates, then submits a view. No Blood function pointer ever crosses the ABI.
- **Rationale:** C callbacks cannot carry Blood services, and need state parked behind opaque handles. A pull loop keeps state as an ordinary Blood value, lets handlers use services, and removes nested dispatch and callback lifetimes. Blood's own `ui.app.Runner.next` has the same shape.
- **Evidence:** V-04, V-05, V-08.
- **Consequences:** Each interaction costs a thread hop. State changes are asynchronous to the frame. Rune's Linux backend has no main-thread check, but its macOS and Windows backends do, so another platform needs a different host arrangement behind the same Blood API.
- **Alternatives:** Blood callbacks (work, V-02, but poorer API); a Rust host calling Blood exports (not needed, untested).
- **Reopen when:** Rune enforces a main thread on Linux, measured hop latency threatens the frame budget, or macOS/Windows enters scope.

## D-002 The bridge builds on `rune` directly, not on `rune-embed`

- **Status:** locked
- **Decision:** Write a small retained node store and view adapter in the bridge against the public `rune` crate. Borrow the design ideas of `rune-embed` (atomic batches, numeric node IDs, input sequence fencing, limits) without depending on it.
- **Rationale:** `rune-embed` is purpose-built for this and carried the probes, but at the pinned commit 4 of its 30 tests fail because memoisation replaces the element keys it uses for click, focus and scroll. It is excluded from Rune's default workspace members. It also exposes no virtual rows, scroll events, images, icons, key handlers or motion, and R-006 needs virtual rows.
- **Evidence:** V-06, V-07.
- **Consequences:** More bridge code to own, with full access to Rune's features.
- **Alternatives:** Depend on `rune-embed` with a key workaround (fastest first window, blocked at S4); fork it (inherits both costs).
- **Reopen when:** upstream fixes the regression and adds virtual lists and scroll events.

## D-003 Link the bridge statically

- **Status:** locked. Replaces the draft "Rust shared library loaded by Blood".
- **Decision:** Build the bridge as a Rust `staticlib` installed by a local build recipe into the SDK package's `vendor/lib`. Consumers get one self-contained executable.
- **Rationale:** Blood 0.0.25 refuses `$ORIGIN` and relative rpaths, so a shared library needs `LD_LIBRARY_PATH` or a system directory. Static linking worked unchanged and took about 3 s in a debug build.
- **Evidence:** V-03, V-08.
- **Consequences:** With the release bridge, the archive is 230 MB and a small program 45 MB (V-10). Startup constructors that nothing references are dropped from static archives, so the bridge calls `rune::ensure_el_hooks()` itself. Without it windows open blank (V-12). Every Rune bump must recheck this, and the interop suite looks at real pixels for that reason. The archive must be a regular file inside the package and is never committed. ABI negotiation stays, because the archive and the Blood sources can still drift apart.
- **Alternatives:** shared library with `LD_LIBRARY_PATH`; a C `dlopen` shim (possible, more code).
- **Reopen when:** Blood permits `$ORIGIN`, or release link time or size is unacceptable.

## D-004 Pin one upstream pair

- **Status:** locked
- **Decision:** Support exactly Blood 0.0.25 (`427981f4d5a53da52eaa1f70b75170bd23c2de46`) and Rune `7aa7e21baf3abe8b09524253974e731733eda5f4`. Move either pin only in a dedicated change that reruns the full interop suite. Rust 1.99 or newer.
- **Rationale:** Both are pre-release with no compatibility promise. Local history shows 1,211 Rune and 5,354 Blood commits in the seven days before 2026-12-28.
- **Evidence:** V-01 to V-09 ran on this pair, with system Rust 1.101. Rune itself pins 1.99.1.
- **Reopen when:** a needed fix lands upstream, or at each planned bump.

## D-005 Blood API shape

- **Status:** locked as a direction. Names stay unstable before 1.0.
- **Decision:** `run(title, w, h, state, view, update)` with typed messages: `view` borrows state and fills a `View<Msg>`, `update` receives `mut` state and an owned `Msg`. `run` borrows the state, so the program still has it after the window closes. Mirror the conventions of Blood's `ui.app.run`. Consumers never write `extern`, numeric IDs or JSON.
- **Evidence:** V-08.
- **Reopen when:** S4 virtual rows or background jobs cannot be expressed cleanly.

## D-006 License

- **Status:** locked
- **Decision:** MIT, matching both upstreams. Text in `LICENSE`.
- **Reopen when:** a redistributed dependency proves incompatible.
- **Note:** Rune's third-party notices must ship with redistributed binaries. This is not legal clearance.

## Assumptions (reversible, not for sign-off)

| Assumption | Check |
|---|---|
| View batches use a compact bounded binary encoding, not the JSON used in the probes | Settled in S2: about 1.6 times faster than JSON for a large view (V-22) |
| One active native application per process; sequential remounts are supported | V-05; Rune's quit state is process-global |
| Handwritten ABI, no generator | Revisit after two components show repeatable mappings |
| Source plus local build recipe is the only distribution | Revisit at S5 |
