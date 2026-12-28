"""Runs both archive programs in turn and writes the report. Called by run.sh."""

import json
import os
import pathlib
import re
import statistics
import subprocess
import sys
import time

work, runs = pathlib.Path(sys.argv[1]), int(sys.argv[2])
TICK = os.sysconf("SC_CLK_TCK")
# Scroll 60 notches down, search for "map", choose a row.
INPUT = ["wheel:500,400,1"] * 60 + ["sleep:0.3", "click:500,75", "key:50", "key:30", "key:25",
                                    "sleep:0.5", "click:500,400", "sleep:0.3"]


def close_window(number):
    script = pathlib.Path(os.environ["XDG_RUNTIME_DIR"], f"close-{number}.js")
    script.write_text('for (const w of workspace.windowList()) if (w.caption == "BloodRune archive") w.closeWindow();')
    call = ["busctl", "--user", "call", "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting"]
    subprocess.run([*call, "loadScript", "s", script], check=True, stdout=subprocess.DEVNULL)
    subprocess.run([*call, "start"], check=True, stdout=subprocess.DEVNULL)


def percentile(values, share):
    return sorted(values)[min(len(values) - 1, int(len(values) * share))]


def measure(name, number):
    log, output = work / f"{name}-{number}.jsonl", work / f"{name}-{number}.log"
    with open(output, "w") as out:
        started = time.monotonic_ns()
        process = subprocess.Popen([work / name], stdout=out, stderr=out, env=os.environ | {"RUNE_FRAME_LOG": str(log)})
        proc = pathlib.Path(f"/proc/{process.pid}")
        cpu = lambda: sum(map(int, (proc / "stat").read_text().rsplit(")")[-1].split()[11:13])) / TICK
        time.sleep(1.5)
        before, driving = cpu(), time.monotonic_ns()
        subprocess.run(["/usr/bin/python3", "tests/interop/input.py", *INPUT], check=True)
        used = cpu() - before
        peak = int(re.search(r"VmHWM:\s+(\d+)", (proc / "status").read_text())[1]) / 1024
        close_window(f"{name}-{number}")
        closing = time.monotonic_ns()
        status = process.wait(timeout=20)
        teardown = (time.monotonic_ns() - closing) / 1e6
    assert status == 0, f"{name} exited with {status}, see {output}"
    frames = [json.loads(line) for line in log.read_text().splitlines()]
    # The bridge may draw an empty page before Blood's first view arrives.
    first = next(f for f in frames if f["nodes"] >= 40)
    driven = [(f["total"] - f["acquire"]) / 1e6 for f in frames if f["t"] >= driving]
    assert len(driven) >= 60, f"{name} drew only {len(driven)} frames, so the input did not arrive"
    return {
        "Startup to first full frame (ms)": (first["t"] + first["total"] - started) / 1e6,
        "Frame time, median (ms)": statistics.median(driven),
        "Frame time, p95 (ms)": percentile(driven, 0.95),
        "Frames drawn during input": len(driven),
        "CPU time during input (s)": used,
        "Peak memory (MB)": peak,
        "Close to process exit (ms)": teardown,
    }, re.search(r'GPU "([^"]+)"', output.read_text())[1]


results = {"rune": [], "bloodrune": []}
# Run 0 only fills the disk and shader caches. The order changes every time, which spreads anything
# else the machine is doing over both.
for number in range(runs + 1):
    for name in list(results)[:: 1 if number % 2 else -1]:
        figures, adapter = measure(name, number)
        if number:
            results[name].append(figures)

lines = [f"Adapter: {adapter}. {runs} runs each after a warm-up, in alternating order. Median, with the lowest and highest run.", "",
         "| Measure | Rune in Rust | BloodRune |", "|---|---|---|"]
for measure_name in results["rune"][0]:
    cells = []
    for name in results:
        values = [figures[measure_name] for figures in results[name]]
        cells.append(f"{statistics.median(values):.4g} ({min(values):.4g} to {max(values):.4g})")
    lines.append(f"| {measure_name} | {' | '.join(cells)} |")
report = "\n".join(lines)
(work / "report.md").write_text(report + "\n")
print(report)
