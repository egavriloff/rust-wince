"""Validate and compare exported wince-test JSONL journals (Python 3 stdlib)."""

import argparse
import collections
import json
import re
import sys
from pathlib import Path

OUTCOMES = {"pass", "fail", "panic", "crash", "timeout", "skip",
            "abnormal_exit", "infrastructure_error"}
ERRORS = {"spawn", "thread_close", "wait", "kill", "reap", "exit", "close", "result", "case"}
KEY = ("id", "module", "attempt", "expected", "fixture", "timeout_ms")
ID = re.compile(r"[a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+\.v[1-9][0-9]*")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def unique(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f"duplicate field {key!r}")
        result[key] = value
    return result


def uint(value):
    return type(value) is int and 0 <= value <= 0xffffffff


def check_finish(row):
    outcome = row["outcome"]
    require(outcome in OUTCOMES, "invalid outcome")
    require(row["cleanup"] in ("confirmed", "unconfirmed", "not_started"), "invalid cleanup")
    for field in ("matched", "ready", "timed_out", "terminated"):
        require(type(row[field]) is bool, f"invalid {field}")
    require(uint(row["elapsed_ms"]), "invalid duration")
    require(isinstance(row["diagnostic"], str), "invalid diagnostic")
    errors = row["errors"]
    require(isinstance(errors, dict) and set(errors) == ERRORS, "invalid error fields")
    code = row["exit_u32"]
    require(all(v is None or uint(v) for v in [code, row["pid"], *errors.values()]),
            "invalid DWORD")
    record = row["record"]
    require(record in {"missing", "malformed", "pass", "fail", "skip", "panic",
                       "crash", "infrastructure_error"}, "invalid child record")
    if outcome != "infrastructure_error":
        require(row["pid"] is not None and code is not None, "missing process evidence")
        require(row["timed_out"] == (outcome == "timeout"), "timeout mismatch")
        require(all(errors[k] is None for k in ERRORS - {"case", "kill"}),
                "unreported infrastructure failure")
    if outcome in {"pass", "fail", "panic", "crash", "skip"}:
        expected = {"pass": 0, "fail": 1, "panic": 101, "crash": errors["case"], "skip": 77}
        require(row["ready"] and record == outcome and code == expected[outcome],
                f"unsupported {outcome} claim")
        require(not row["terminated"] and errors["kill"] is None, "terminated child")
        if outcome == "pass":
            require(row["cleanup"] == "confirmed" and errors["case"] is None, "unsafe pass")
        if outcome in {"panic", "crash", "skip"}:
            require(row["diagnostic"], "missing diagnostic")
    matched = outcome == row["expected"] and row["cleanup"] == "confirmed"
    fixtures = {
        "runner.hang.v1": row["ready"] and row["terminated"] and code == 124,
        "runner.unknown.v1": not row["ready"] and record == "missing" and code == 64,
        "runner.nonzero.v1": row["ready"] and record == "missing" and code == 42,
        "runner.wrong_exit.v1": row["ready"] and record == "pass" and code == 42,
        "runner.missing.v1": row["ready"] and record == "missing" and code == 0,
        "runner.malformed.v1": row["ready"] and record == "malformed" and code == 0,
    }
    require(row["matched"] == (matched and fixtures.get(row["id"], True)),
            "inconsistent expected result")


class Report:
    def __init__(self):
        self.header = None
        self.pending = None
        self.results = {}
        self.ended = False
        self.problems = []
        self.stop = False

    def totals(self):
        counts = dict(finished=len(self.results), passed=0, fixtures=0, failures=0, skipped=0)
        for row in self.results.values():
            if row["outcome"] == "skip" and not row["fixture"]:
                counts["skipped"] += 1
            elif not row["matched"]:
                counts["failures"] += 1
            else:
                counts["fixtures" if row["fixture"] else "passed"] += 1
        return counts

    def add(self, row, seq):
        require(isinstance(row, dict), "expected object")
        require(uint(row["v"]) and row["v"] == 1, "unsupported schema")
        require(uint(row["seq"]) and row["seq"] == seq, "sequence gap or duplicate")
        require(not self.ended and not self.stop, "event after stop")
        kind = row["event"]
        if not self.header:
            require(seq == 1 and kind == "run_start", "missing run_start")
            for key in ("run", "revision", "build", "rust", "image", "platform",
                        "module", "profile", "arch"):
                require(isinstance(row[key], str) and row[key], f"invalid {key}")
            require(re.fullmatch("[0-9a-f]{8}", row["run"]), "bad run token")
            require(row["platform_error"] is None or uint(row["platform_error"]), "bad platform error")
            plan = row["plan"]
            require(isinstance(plan, list) and plan and len(set(plan)) == len(plan)
                    and all(ID.fullmatch(i) and row["module"] in ("*", i.split(".")[0])
                            for i in plan), "invalid plan")
            self.header = row
            return
        require(row["run"] == self.header["run"], "wrong run")
        plan = self.header["plan"]
        n = len(self.results)
        if kind == "run_end":
            require(not self.pending and n == len(plan), "incomplete plan")
            for key, count in self.totals().items():
                require(uint(row[key]) and row[key] == count, f"incorrect {key} total")
            self.ended = True
            return
        require(n < len(plan) and row["id"] == plan[n], "unplanned, duplicate or out of order")
        require(uint(row["attempt"]) and row["attempt"] == n + 1, "wrong attempt")
        require(row["module"] == row["id"].split(".")[0], "wrong module")
        require(row["fixture"] is (row["module"] == "runner"), "wrong fixture class")
        require(row["expected"] in OUTCOMES and (row["fixture"] or row["expected"] == "pass"),
                "unexpected expectation")
        require(uint(row["timeout_ms"]) and 0 < row["timeout_ms"] <= 3600000, "invalid timeout")
        if kind == "start":
            require(not self.pending, "already started")
            self.pending = row
            return
        require(kind == "finish" and self.pending and
                all(row[k] == self.pending[k] for k in KEY), "unmatched finish")
        check_finish(row)
        self.results[row["id"]] = row
        self.stop = row["cleanup"] == "unconfirmed" or row["errors"]["result"] is not None
        self.pending = None

    @classmethod
    def read(cls, stream):
        report = cls()
        for seq, raw in enumerate(stream, 1):
            try:
                require(raw.endswith(b"\n"), "torn tail")
                require(len(raw) <= 65536, "oversize record")
                row = json.loads(raw.decode("utf-8"), object_pairs_hook=unique,
                                 parse_constant=lambda value: require(False, value))
                report.add(row, seq)
            except (ValueError, KeyError, TypeError, RecursionError) as error:
                report.problems.append(f"line {seq}: {error}")
                # Keep the verified prefix. Never resynchronize across a gap.
                break
        if not report.ended:
            report.problems.append("interrupted run (no valid run_end)")
        if report.pending:
            report.problems.append("unfinished: " + report.pending["id"])
        if report.header:
            missing = report.header["plan"][len(report.results):]
            if missing:
                report.problems.append("missing results: " + ", ".join(missing))
        return report

    def compare(self, old):
        require(not old.problems and old.ended, "invalid or interrupted baseline")
        require(self.header and all(self.header[k] == old.header[k]
                                    for k in ("platform", "profile", "arch", "module")),
                "different platform, profile or selection")
        changes = []
        for name, previous in old.results.items():
            current = self.results.get(name)
            if not current:
                changes.append(f"{name} missing")
            elif ((previous["matched"] and not current["matched"])
                  or (previous["outcome"] != "timeout" and current["outcome"] == "timeout")
                  or (previous["cleanup"] == "confirmed" and current["cleanup"] != "confirmed")):
                changes.append(f"{name} {previous['outcome']} -> {current['outcome']}"
                               f" cleanup={current['cleanup']}")
        return changes

    def show(self):
        if self.header:
            print(" ".join(f"{key}={self.header[key]}" for key in
                           ("run", "revision", "build", "platform", "profile", "module")))
        print(" ".join(f"{key}={n}" for key, n in self.totals().items()))
        for fixture in (False, True):
            rows = [r for r in self.results.values() if r["fixture"] == fixture]
            if rows:
                print("Self-checks" if fixture else "SDK",
                      dict(collections.Counter(r["outcome"] for r in rows)))
        for row in self.results.values():
            if not row["matched"]:
                errors = {k: v for k, v in row["errors"].items() if v is not None}
                print(f"{row['id']} {row['outcome']} expected={row['expected']} "
                      f"{row['elapsed_ms']}ms exit={row['exit_u32']} ready={row['ready']} "
                      f"record={row['record']} cleanup={row['cleanup']} errors={errors} "
                      f"{row['diagnostic']!r}")
        for problem in self.problems:
            print("ERROR", problem, file=sys.stderr)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--baseline", type=Path)
    args = parser.parse_args()
    regressions = []
    try:
        with args.report.open("rb") as stream:
            report = Report.read(stream)
        report.show()
        if args.baseline:
            if report.header and report.header["profile"] == "unspecified":
                print("Verify matching device and ROM before interpreting changes.", file=sys.stderr)
            with args.baseline.open("rb") as stream:
                regressions = report.compare(Report.read(stream))
            for change in regressions:
                print("REGRESSION", change)
    except (OSError, ValueError) as error:
        print("ERROR", error, file=sys.stderr)
        return 2
    if report.problems:
        return 2
    return int(bool(regressions or report.totals()["failures"]))


if __name__ == "__main__":
    sys.exit(main())
