import io
import json
import os
import re
import unittest
from pathlib import Path

from report import ID, Report

ROOT = Path(__file__).parent


class InventoryTests(unittest.TestCase):
    def test_registration(self):
        registry = (ROOT / "wince-test/src/cases.rs").read_text()
        ids = re.findall(r'case!\(\s*"([^"]+)"', registry)
        self.assertTrue(ids)
        self.assertTrue(all(ID.fullmatch(i) and len(i) <= 80 for i in ids))
        self.assertEqual(len(ids), len(set(ids)))
        families = json.loads((ROOT / "inventory.json").read_text())["families"]
        self.assertEqual(len({f["family"] for f in families}), len(families))
        linked = set()
        for family in families:
            self.assertIn("verification", family)
            if family["implementation"] in {"implemented", "partially_implemented", "ce_extension"}:
                self.assertTrue(family["tests"], family["family"])
            linked.update(family["tests"])
        self.assertFalse(linked - set(ids))
        self.assertFalse({i for i in ids if not i.startswith("runner.")} - linked)


class JournalTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        # Exports from the actual supervisor running on a simulated OS.
        cls.sample = Path(os.environ.get("WINCE_SAMPLE", "target/wince/host-fixture.jsonl")).read_bytes()

    def setUp(self):
        self.rows = [json.loads(line) for line in self.sample.splitlines()]

    def read(self):
        raw = b"".join(json.dumps(r).encode() + b"\n" for r in self.rows)
        return Report.read(io.BytesIO(raw))

    def test_rust_writer_and_expected_failures(self):
        result = Report.read(io.BytesIO(self.sample))
        self.assertFalse(result.problems)
        self.assertEqual(result.totals(), dict(finished=3, passed=2, fixtures=1, failures=0, skipped=0))
        self.assertIn("😀", result.results["runner.assert.v1"]["diagnostic"])

    def test_torn_tail_and_interruption(self):
        for size in range(1, len(self.rows)):
            raw = b"".join(self.sample.splitlines(keepends=True)[:size])
            result = Report.read(io.BytesIO(raw + b'{"v":'))
            self.assertIn("torn tail", result.problems[0])
            self.assertFalse(result.ended)
            self.assertEqual(len(result.results), (size - 1) // 2)
        self.rows = self.rows[:4]
        report = self.read()
        self.assertEqual(report.pending["id"], "io.copy.v1")
        self.assertIn("io.lines.v1", report.problems[-1])

    def test_duplicate_keys_and_invalid_utf8(self):
        for bad in (b'{"v":1,"v":1}\n', b"\xff\n", b"{}\n", b"NaN\n"):
            self.assertTrue(Report.read(io.BytesIO(bad)).problems)

    def test_rejects_mismatches(self):
        for index, key, wrong in [
            (0, "plan", ["a.x.v1", "a.x.v1"]), (1, "attempt", True), (2, "seq", 7),
            (2, "run", "ffffffff"), (3, "id", "io.lines.v1"), (4, "exit_u32", 1),
            (4, "ready", False), (4, "record", "malformed"), (4, "cleanup", "unconfirmed"),
            (4, "outcome", "panic"), (4, "outcome", "crash"), (4, "matched", False),
            (7, "finished", 2),
        ]:
            with self.subTest(key=key):
                old = self.rows[index][key]
                self.rows[index][key] = wrong
                self.assertTrue(self.read().problems)
                self.rows[index][key] = old

    def test_duplicate_finish_and_extra_events(self):
        self.rows.append(self.rows[-1] | {"seq": 9})
        self.assertTrue(self.read().problems)
        self.rows.pop()
        self.rows[3] = self.rows[2] | {"seq": 4}
        self.assertTrue(self.read().problems)

    def test_regression(self):
        previous = self.read()
        self.rows[4].update(outcome="timeout", timed_out=True, terminated=True,
                            record="missing", matched=False, exit_u32=124)
        self.rows[-1].update(passed=1, failures=1)
        result = self.read()
        self.assertFalse(result.problems)
        self.assertIn("pass -> timeout", result.compare(previous)[0])
        self.rows[0]["profile"] = "other"
        with self.assertRaises(ValueError):
            self.read().compare(previous)

    def test_skip_and_missing_case(self):
        previous = self.read()
        self.rows[4].update(outcome="skip", record="skip", matched=False,
                            exit_u32=77, diagnostic="not available")
        self.rows[-1].update(passed=1, skipped=1)
        result = self.read()
        self.assertFalse(result.problems)
        self.assertIn("pass -> skip", result.compare(previous)[0])
        self.rows = self.rows[:5]
        self.assertIn("io.lines.v1 missing", self.read().compare(previous))


if __name__ == "__main__":
    unittest.main()
