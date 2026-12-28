"""Tests that stand beside models."""

from __future__ import annotations

import json
import math
import re
import xml.etree.ElementTree as ElementTree
from pathlib import Path
from typing import Any

import pytest

from rustscape import Error, Stop, TestReport, run_tests

SCENARIO = Path(__file__).resolve().parents[3] / "bindings" / "scenario" / "tests"

RAMP = """component ramp
  parameters
    rate = {2, 'V/s'};
  end
  variables
    y = {value = {0, 'V'}, priority = priority.high};
  end
  equations
    der(y) == rate;
  end
end
"""

TESTS = """stop = "1 s"

[[test]]
name = "rise"
cases = ["slow: rate = 1 V/s", "fast: rate = 3 V/s"]
limits = ["max(y) <= 2 V"]
curves = ["y within 1 mV in slow"]
"""


@pytest.fixture
def folder(tmp_path: Path) -> Path:
    (tmp_path / "ramp.scape").write_text(RAMP, encoding="utf-8")
    (tmp_path / "ramp.test.toml").write_text(TESTS, encoding="utf-8")
    return tmp_path


def assert_same(own: Any, wanted: Any, place: str = "report") -> None:
    """Compares values of JSON. The last digits differ between computers."""
    if isinstance(own, float) or isinstance(wanted, float):
        assert math.isclose(own, wanted, rel_tol=1e-6), place
    elif isinstance(own, dict):
        assert own.keys() == wanted.keys(), place
        for name, value in own.items():
            assert_same(value, wanted[name], f"{place}.{name}")
    elif isinstance(own, list):
        assert len(own) == len(wanted), place
        for k, value in enumerate(own):
            assert_same(value, wanted[k], f"{place}[{k}]")
    else:
        assert own == wanted, place


def test_the_report_is_that_of_the_command(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.chdir(SCENARIO)
    report = run_tests()
    wanted = json.loads((SCENARIO / "report.json").read_text(encoding="utf-8"))
    assert_same(json.loads(report.to_json()), wanted)
    assert report.to_json() == run_tests([".", "ramp.test.toml"], threads=1).to_json()
    assert (report.status, report.passed, report.stopped) == ("failed", False, False)


def test_a_failure_has_numbers(folder: Path) -> None:
    report = run_tests(folder, update=True)
    [file] = report.files
    slow, fast = file.runs
    assert (file.path, file.messages, file.unused) == (folder / "ramp.test.toml", [], [])
    assert (slow.test, slow.case, slow.status, slow.line) == ("rise", "slow", "passed", 4)
    assert [check.updated for check in slow.checks] == [False, True]
    [check] = fast.checks
    assert (check.kind, check.status, check.variable, check.unit) == ("limit", "failed", "y", "V")
    assert (check.lower, check.upper, check.time, check.line) == (None, 2.0, 1.0, 6)
    assert check.value == pytest.approx(3)
    assert "wanted at most 2 V, but got 3 V at 1 s" in str(report)

    text = RAMP.replace("rate = {2", "offset = {0, 'V'};\n    rate = {2").replace(
        "der(y) == rate", "der(y) == 1.1*rate"
    )
    (folder / "ramp.scape").write_text(text, encoding="utf-8")
    [slow] = run_tests([folder], names=["/ slow"]).files[0].runs
    curve = slow.checks[1]
    assert curve.first is not None and curve.largest is not None
    assert curve.first.time == curve.time == pytest.approx(0.015)
    assert curve.largest.difference == pytest.approx(0.1, rel=1e-6)
    assert (curve.ends, curve.status, slow.seconds > 0) == (None, "failed", True)


def test_a_test_that_cannot_run_has_messages(folder: Path) -> None:
    path = folder / "ramp.test.toml"
    path.write_text(TESTS.replace("max(y)", "max(yy)"), encoding="utf-8")
    report = run_tests(path)
    message = report.files[0].runs[0].messages[0]
    assert (report.status, message.code, message.help) == (
        "broken",
        "unknown-name",
        "similar names: `y`",
    )
    assert (message.places[0].file, message.places[0].line) == (str(path), 6)
    path.write_text("stop = ", encoding="utf-8")
    [file] = run_tests(folder).files
    assert (file.runs, file.messages[0].code) == ([], "invalid-toml")


def test_services_can_read_the_report(folder: Path) -> None:
    root = ElementTree.fromstring(run_tests(folder, update=True).to_junit())
    assert (root.tag, root.get("tests"), root.get("failures")) == ("testsuites", "2", "1")
    failure = root.find("testsuite/testcase/failure")
    assert failure is not None and re.search("got 3 V at 1 s", failure.get("message", ""))


def test_mistakes_and_stops(folder: Path) -> None:
    with pytest.raises(Error) as caught:
        run_tests(folder, names=["none"])
    assert caught.value.code == "no-tests"
    with pytest.raises(TypeError):
        run_tests(3)  # type: ignore[arg-type]
    stop = Stop()
    stop.stop()
    report = run_tests(folder, canceller=stop)
    assert isinstance(report, TestReport)
    assert (report.stopped, report.passed, report.files[0].runs) == (True, False, [])

    calls: list[tuple[int, int]] = []
    run_tests(folder, progress=lambda done, total: calls.append((done, total)))
    assert calls == [(1, 2), (2, 2)]

    def fail(_done: int, _total: int) -> None:
        raise ValueError("enough")

    with pytest.raises(ValueError, match="enough"):
        run_tests(folder, progress=fail)
