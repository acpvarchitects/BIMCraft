"""Exercise the one-operation contract with lightweight workers on the Linux server."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

import kernel_call


ROOT = Path(__file__).resolve().parents[1]
SOLID = "1c revolve profile touching axis"
REFUSAL = "1d revolve profile crossing axis"


class KernelCallTests(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.worker = Path(self.scratch.name, "hardcases")
        self.marker = self.worker.with_name("started")

    def install(self, source):
        self.worker.write_text(f"#!{sys.executable}\n" + source)
        self.worker.chmod(0o700)

    def call(self, case=SOLID, timeout="2", memory="96", prefix=()):
        process = subprocess.run(
            [*prefix, sys.executable, str(ROOT / "harness/run.py"), "--one", "--time-s", timeout,
             "--memory-mib", memory, str(self.worker), case],
            capture_output=True, text=True, timeout=8, cwd=self.scratch.name,
            env=dict(os.environ, BENCH_RESULTS=self.scratch.name, BENCH_LOGS=self.scratch.name),
        )
        self.assertEqual(process.returncode, 0, process.stderr)
        return json.loads(process.stdout)

    def archived(self, case):
        name = "hard__" + case.replace(" ", "_") + ".out"
        return json.loads((ROOT / "logs/server-hardcases/arris" / name).read_text())

    def test_solid_and_geometric_refusal_with_the_same_exit_code(self):
        cases = {case: self.archived(case) for case in (SOLID, REFUSAL)}
        self.install(f"import json, sys\nprint(json.dumps({cases!r}[sys.argv[1]]))\n")
        solid = self.call()
        self.assertEqual(solid["status"], "ok")
        self.assertEqual(solid["result"], cases[SOLID])
        refusal = self.call(REFUSAL)
        self.assertEqual(refusal["status"], "refused")
        self.assertEqual(refusal["reason"], cases[REFUSAL]["err"])

    def test_memory_limit_reaches_the_worker(self):
        self.install(
            "import json, mmap, resource, sys\n"
            "limit = resource.getrlimit(resource.RLIMIT_AS)\n"
            "try:\n    mapping = mmap.mmap(-1, 128 * 1024**2)\n"
            "except (OSError, MemoryError):\n"
            "    print(json.dumps(dict(case=sys.argv[1], outcome='error', err=str(limit))))\n"
        )
        refusal = self.call(memory="64")
        self.assertEqual(refusal["status"], "refused")
        self.assertEqual(refusal["reason"], str((64 << 20, 64 << 20)))

    def test_existing_lower_memory_limit_is_preserved(self):
        self.install(
            "import json, resource, sys\n"
            "print(json.dumps(dict(case=sys.argv[1], outcome='error', err=str(resource.getrlimit(resource.RLIMIT_AS)))))\n"
        )
        result = self.call(memory="128", prefix=("prlimit", f"--as={64 << 20}:{192 << 20}", "--"))
        self.assertEqual(result["reason"], str((64 << 20, 64 << 20)))

    def test_timeout_and_following_call(self):
        self.install(f"import time\nopen({str(self.marker)!r}, 'w').close()\ntime.sleep(5)\n")
        self.assertEqual(self.call(timeout="0.5")["status"], "timeout")
        self.assertTrue(self.marker.exists())
        self.install(f"import json\nprint(json.dumps({self.archived(SOLID)!r}))\n")
        self.assertEqual(self.call()["status"], "ok")

    def test_deadline_still_applies_after_both_pipes_close(self):
        self.install("import os, time\nos.close(1)\nos.close(2)\ntime.sleep(5)\n")
        self.assertEqual(self.call(timeout="0.25"), {"status": "timeout"})

    def test_wrong_types_cannot_validate_a_solid(self):
        record = self.archived(SOLID)
        for case, reply in (
            (SOLID, {**record, "valid": "false"}),
            ("6g unit box at 1e9 from the origin",
             {**record, "case": "6g unit box at 1e9 from the origin", "volume": True}),
        ):
            with self.subTest(case=case):
                self.install(f"import json\nprint(json.dumps({reply!r}))\n")
                self.assertEqual(self.call(case)["status"], "refused")

    def test_mesh_field_must_be_text_when_present(self):
        reply = self.archived(SOLID)
        for mesh in (None, False, [], {}):
            with self.subTest(mesh=mesh):
                self.install(f"import json\nprint(json.dumps({dict(reply, mesh=mesh)!r}))\n")
                result = self.call()
                self.assertEqual(result["status"], "refused")
                self.assertIn("mesh", result["reason"])

    def test_finished_worker_group_is_cleaned_before_the_leader_is_reaped(self):
        self.install(f"import json\nprint(json.dumps({self.archived(SOLID)!r}))\n")
        signal_group = os.killpg
        cleaned = []

        def observe(group, sig):
            event = os.waitid(os.P_PID, group, os.WEXITED | os.WNOHANG | os.WNOWAIT)
            self.assertIsNotNone(event)
            self.assertEqual(event.si_pid, group)
            cleaned.append(group)
            return signal_group(group, sig)

        with mock.patch.object(kernel_call.os, "killpg", side_effect=observe):
            reply = kernel_call.call(self.worker, SOLID, time_s=2, memory_mib=96)
        self.assertEqual(reply["status"], "ok")
        self.assertEqual(len(cleaned), 1)
        with self.assertRaises(ChildProcessError):
            os.waitpid(cleaned[0], os.WNOHANG)

    def test_wrong_case_bad_volume_and_incomplete_reply_are_refused(self):
        reply = self.archived(SOLID)
        for record in ({**reply, "case": REFUSAL}, {**reply, "volume": 1}, {},
                       {"case": SOLID, "outcome": "error", "err": ["broken"]}):
            with self.subTest(record=record):
                self.install(f"import json\nprint(json.dumps({record!r}))\n")
                result = self.call()
                self.assertEqual(result["status"], "refused")
                self.assertIsInstance(result["reason"], str)

    def test_start_failure_and_unsuccessful_exit_are_refused(self):
        self.assertEqual(self.call()["status"], "refused")
        self.install("import sys\nprint('operation unavailable', file=sys.stderr)\nsys.exit(2)\n")
        self.assertEqual(self.call()["status"], "refused")

    def test_oversized_stdout_or_stderr_is_refused(self):
        for stream in ("stdout", "stderr"):
            with self.subTest(stream=stream):
                self.install(f"import sys\nsys.{stream}.buffer.write(b'x' * 70000)\n")
                self.assertIn("output", self.call()["reason"])

    def test_invalid_budget_does_not_start_the_worker(self):
        self.install(f"open({str(self.marker)!r}, 'w').close()\n")
        for timeout, memory in (("0", "64"), ("nan", "64"), ("inf", "64"), ("2", "0")):
            with self.subTest(timeout=timeout, memory=memory):
                self.assertEqual(self.call(timeout=timeout, memory=memory)["status"], "refused")
        self.assertFalse(self.marker.exists())
