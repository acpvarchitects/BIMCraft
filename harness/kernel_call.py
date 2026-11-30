"""Run one hardcases operation with a wall deadline and a Linux address-space cap."""
import argparse
import json
import math
import os
from pathlib import Path
import resource
import selectors
import signal
import subprocess
import time

from hardcases import SPEC, classify


# These workers report a single JSON object. Bound both streams while the child runs.
MAX_STREAM_BYTES = 64 * 1024


def refused(reason):
    return {"status": "refused", "reason": reason}


def geometry_result(raw, case):
    try:
        result = json.loads(raw)
        if not isinstance(result, dict) or result.get("case") != case:
            return refused("worker did not identify the requested case")
        if result.get("outcome") not in ("solid", "empty", "error", "no_op", "panic"):
            return refused("unknown worker outcome")
        if "err" in result and not isinstance(result["err"], str):
            return refused("invalid worker diagnostic")
        if "mesh" in result and not isinstance(result["mesh"], str):
            return refused("invalid worker mesh diagnostic")
        if result.get("valid") is not None and not isinstance(result["valid"], bool):
            return refused("invalid solid validity flag")
        for field in ("volume", "ref"):
            if result.get(field) is not None and type(result[field]) not in (int, float):
                return refused(f"invalid {field}")
        canonical = json.dumps(result, allow_nan=False)
        status, note = classify({"status": "ok", "name": case, "stdout": canonical})
    except (ValueError, TypeError, KeyError, OverflowError, ZeroDivisionError, RecursionError):
        return refused("invalid worker result")
    if status == "ok":
        return {"status": "ok", "result": result}
    return refused(note or status)


def call(binary, case, *, time_s, memory_mib):
    if not math.isfinite(time_s) or time_s <= 0 or memory_mib <= 0:
        return refused("time and memory budgets must be positive and finite")
    if case not in SPEC:
        return refused("unknown hard case")
    limit = memory_mib * 1024**2
    for inherited in resource.getrlimit(resource.RLIMIT_AS):
        if inherited != resource.RLIM_INFINITY:
            limit = min(limit, inherited)
    # Apply the soft and hard address-space limits before loading the kernel.
    command = ["prlimit", f"--as={limit}:{limit}", "--", str(Path(binary).absolute()), case]
    deadline = time.monotonic() + time_s
    try:
        process = subprocess.Popen(command, start_new_session=True, stdin=subprocess.DEVNULL,
                                   stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    except OSError as error:
        return refused(str(error))

    with process, selectors.DefaultSelector() as streams:
        out, err = bytearray(), bytearray()
        try:
            streams.register(process.stdout, selectors.EVENT_READ, out)
            streams.register(process.stderr, selectors.EVENT_READ, err)
            while streams.get_map():
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    return {"status": "timeout"}
                for key, _ in streams.select(min(remaining, 86400)):
                    chunk = os.read(key.fd, 8192)
                    if not chunk:
                        streams.unregister(key.fileobj)
                    elif len(key.data) + len(chunk) > MAX_STREAM_BYTES:
                        return refused("worker output exceeded 64 KiB on one stream")
                    else:
                        key.data.extend(chunk)
            # A worker may close both streams before it finishes. Observe its exit
            # without reaping it, so its PID still identifies our process group.
            while os.waitid(os.P_PID, process.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT) is None:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    return {"status": "timeout"}
                time.sleep(min(remaining, 0.001))
        finally:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            rc = process.wait()
    if rc:
        detail = err[-300:].decode(errors="replace").strip()
        return refused(f"worker exit {rc}" + (f": {detail}" if detail else ""))
    return geometry_result(out, case)


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--time-s", type=float, default=90)
    parser.add_argument("--memory-mib", type=int, default=96 * 1024)
    parser.add_argument("binary", type=Path)
    parser.add_argument("case")
    args = parser.parse_args(argv)
    print(json.dumps(call(args.binary, args.case, time_s=args.time_s, memory_mib=args.memory_mib)))
