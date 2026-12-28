# BloodRune brief

Write native Rune applications in Blood while keeping Rust integration inside a reusable SDK.

## Who needs it

Blood developers and coding agents need a predictable way to use Rune components without managing Rust lifetimes or GPU resources. Today they could build a Rust frontend, use Blood’s built-in UI, or maintain a private bridge per app.

Blood’s own `ui` package is a real alternative. It is a retained GPU toolkit with a similar application shape. On Linux it needs `wgpu-native` in `/usr/local` and several development packages. BloodRune is worthwhile only where Rune’s renderer, layout, components, accessibility and headless tooling matter to the consumer. The project direction treats that as chosen.

## First success

A developer follows the quickstart on Linux, edits only Blood to change a counter, then runs a searchable list of synthetic archive entries. The same application logic runs under automated input. No per-application Rust edits are required.

## Scope

Deliver the window, interaction, inspection and list features required by the first consumer. Defer an exhaustive Rune mirror, general code generator, custom renderer, Windows/macOS packaging and Zypit implementation.

## Discovery risks and constraints

Assume one local developer machine, no paid services and no fixed release date. The probe work area uses about 13 GB, with 95 GB free on 2026-12-28. Use synthetic fixtures. Do not commit machine logs or private screenshots. Verify upstream and redistribution licenses before packaging.

| Unknown | Deciding experiment | Result, 2026-12-28 |
|---|---|---|
| Blood and Rust can link cleanly | Run the scalar, buffer and error probes in SPIKE.md | Yes, dynamically and statically |
| Rune can render on the laptop | Compare upstream native and headless examples before touching the bridge | Yes, both, on the Intel HD 4600 |
| State can outlive individual events safely | Exercise close, stale callbacks and repeated mount cycles | Yes in the probe. Requires Rune’s orderly exit |
| UI updates fit the frame budget | Compare identical Rust and Blood list workloads | Not measured. Deferred to S4 and S5 |
| Upstream churn is manageable | Pin a working pair and run clean consumer builds on every revision change | Pair pinned. Churn is very high |

## Top risks

| Risk | Likelihood / impact | Response |
|---|---|---|
| Breaking upstream churn in Blood and Rune | High / high | One pinned pair (D-004), bumps as separate changes with the full interop suite |
| Rune features regress unnoticed upstream | Seen / medium | Depend only on the public `rune` crate (D-002), keep our own headless tests |
| Rune ends the host process on quit | Seen / high | Bridge always selects orderly exit. Regression test asserts Blood code runs after close |
| Haswell Vulkan is incomplete according to Mesa | Seen as a warning / medium | Works in the probes. Record the adapter in every measurement |
| Bridge build is slow and large on the laptop | Seen / medium | One shared target directory. Consumers relink in seconds |

Security and privacy: no network, telemetry or credentials. The ABI treats all lengths, UTF-8 and handles as untrusted. Accessibility comes from Rune’s tree, so the SDK must require names on controls.

**Discovery verdict: conditional go.** Conditions are D-001 to D-004 and a measured frame budget before S4 is accepted.
