"""Summarize one complete facade benchmark from its standard output."""
import re
import sys
from pathlib import Path


def summarize(output):
    panel = re.search(
        r"^PANELS variant=([abc]) n=(\d+) threads=(\d+) build_ok=(\d+) errors=(\d+)\b",
        output, re.MULTILINE,
    )
    if not panel:
        raise ValueError("missing facade build result")
    variant, panels, threads, built, errors = panel.groups()
    if int(panels) == 0 or int(built) != int(panels) or int(errors):
        raise ValueError("incomplete facade build")
    slab = "profile_hole_extrude" if variant == "c" else "extrude"
    expected = {slab, "revolve", "loft"}
    if variant == "b":
        expected.add("boolean_void")

    samples = {}
    allocators = set()
    for name, allocator, calls, elapsed in re.findall(
        r"^OPERATION (\w+) allocator=(\w+) calls=(\d+) elapsed_ns=(\d+)$",
        output, re.MULTILINE,
    ):
        if name in samples or calls != panels or int(elapsed) == 0:
            raise ValueError(f"inconsistent samples for {name}")
        samples[name] = int(elapsed) / (int(calls) * 1_000_000)
        allocators.add(allocator)
    if samples.keys() != expected:
        raise ValueError(f"expected {sorted(expected)}, observed {sorted(samples)}")
    if len(allocators) != 1:
        raise ValueError("inconsistent allocator")
    return variant, int(panels), int(threads), allocators.pop(), samples


if __name__ == "__main__":
    variant, panels, threads, allocator, samples = summarize(Path(sys.argv[1]).read_text())
    print(f"variant={variant} panels={panels} threads={threads} allocator={allocator}")
    for name, elapsed in samples.items():
        print(f"{name} {elapsed:.6f} ms/panel")
