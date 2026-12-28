# Work items

S1 and S2 are complete, with evidence in [VALIDATION.md](VALIDATION.md). The one S2 check left needs the owner's hands (W-023). S3 is next.

## S1 Run a native Blood window

- [x] W-001 Pin toolchains, and build the static bridge with its UI thread and the minimal Blood window consumer. (R-001)
- [x] W-002 Document the exact clean build and launch commands. (R-001)
- [x] W-003 Add ABI negotiation and explicit shutdown to the window adapter. (R-002)
- [x] W-004 Test: incompatible ABI creates no native window. (R-002)
- [x] W-018 Test: Blood code after close runs, and a handler trap exits nonzero without hanging. (R-009, R-010)
- [x] W-019 Bring the private virtual compositor harness into `tests/interop/`. (R-001, R-009)

## S2 Interact with a counter

- [x] W-005 Implement keyed labels, buttons, layout and action dispatch. (R-003)
- [x] W-006 Test: repeated render does not duplicate activation handlers. (R-003)
- [x] W-007 Track handle generations and cancel pending events on close. (R-004)
- [x] W-008 Test: stale handles cannot address replacement windows. (R-004)
- [x] W-020 Benchmark binary against JSON view batches, then settle the encoding. (R-003)
- [x] W-021 Investigate RSS growth and the quit watchdog across remounts. (R-004)
- [ ] W-023 Owner: click and use the keyboard on the counter with a physical mouse and keyboard. (R-003)

## S3 Inspect an application headlessly

- [ ] W-009 Expose Rune headless input and capture for the counter. (R-005)
- [ ] W-010 Test: a disconnected action fails the scripted state assertion. (R-005)
- [ ] W-022 Test: unnamed interactive controls fail the tree check. (R-011)

## S4 Browse a synthetic archive

- [ ] W-011 Implement virtual rows, search input, stable selection and theme tokens. (R-006)
- [ ] W-012 Test: filtering and scrolling cannot activate a recycled row’s previous item. (R-006)
- [ ] W-013 Add bounded progress delivery and cancellation to the example. (R-007)
- [ ] W-014 Test: queued progress never overwrites a terminal cancellation. (R-007)

## S5 Verify the consumer handoff

- [ ] W-015 Build paired Rune and BloodRune scenarios with identical fixtures and rendering settings. (R-008)
- [ ] W-016 Record five runs, median startup, p95 frame time, peak RSS and adapter in the local report. (R-008)
- [ ] W-017 Test: the standalone Blood consumer builds without private bridge imports. (R-008)
