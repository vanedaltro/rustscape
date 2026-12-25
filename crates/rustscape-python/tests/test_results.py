"""Results are arrays without a copy that cannot be written to."""

from __future__ import annotations

import gc
import math
from pathlib import Path
from typing import Any

import numpy as np
import pytest
from numpy.typing import NDArray

from rustscape import CompiledModel, Error, Project, Results, hertz


def address(array: NDArray[np.float64]) -> int:
    return int(array.__array_interface__["data"][0])


@pytest.fixture
def results(lag: CompiledModel) -> Results:
    simulation = lag.simulate(stop=4)
    simulation.run()
    return simulation.results


def test_arrays_are_views_of_the_results(results: Results) -> None:
    first, second = results["x"], results.column("x")
    assert address(first) == address(second) != address(results.times)
    assert address(results.times) == address(results.times)
    assert not first.flags.owndata
    # Another handle to the same data, not even made from the first one.
    assert first.dtype == np.float64 and first.shape == results.times.shape == (len(results),)
    # A copy has a place of its own.
    assert address(results.values("x")) != address(first)


def test_arrays_have_the_values_of_the_run(results: Results) -> None:
    assert len(results) > 10 and results.times[0] == 0 and results.times[-1] == 4
    exact = 1 - np.exp(-results.times / 2)
    assert np.max(np.abs(results["x"] - exact)) < 1e-5


def test_arrays_cannot_be_written_to(results: Results) -> None:
    array = results["x"]
    with pytest.raises(ValueError, match="read-only"):
        array[0] = 1
    with pytest.raises(ValueError, match="WRITEABLE"):
        array.flags.writeable = True
    own: Any = array
    with pytest.raises((TypeError, BufferError)):
        memoryview(own).cast("B")[0] = 1


def test_arrays_outlive_everything_else(lag: CompiledModel) -> None:
    simulation = lag.simulate(stop=4)
    simulation.advance_to(1)
    array, times = simulation.results["x"], simulation.results.times
    before, place = array.copy(), address(array)
    simulation.run()
    assert len(simulation.results) > len(array)
    del simulation
    gc.collect()
    # Fill memory that would have been given back.
    rubbish = [np.full(len(before), 7.0) for _ in range(1000)]
    assert address(array) == place and np.array_equal(array, before)
    assert times[-1] == 1 and len(rubbish) == 1000


def test_values_are_copies_in_a_unit(results: Results) -> None:
    values = results.values("x", "mV")
    assert values[-1] == pytest.approx(1000 * (1 - math.exp(-2)), rel=1e-5)
    values[0] = 5
    assert results["x"][0] == 0
    assert results.values("time", "ms")[-1] == 4000
    with pytest.raises(Error) as caught:
        results.values("x", "kg")
    assert caught.value.code == "unit-mismatch"


def test_results_are_like_a_mapping(results: Results) -> None:
    assert list(results) == ["x", "der(x)"] or set(results) >= {"x"}
    assert "x" in results and "y" not in results
    assert [(own.name, own.unit) for own in results.columns if own.name == "x"] == [("x", "V")]
    with pytest.raises(Error) as caught:
        results["y"]
    assert "y" in caught.value.message
    assert results.model == "lag"
    assert repr(results).startswith("<rustscape.Results of lag: ")


def test_a_run_that_did_not_start_has_no_rows(lag: CompiledModel) -> None:
    results = lag.simulate().results
    assert len(results) == 0 and results.times.shape == (0,)
    assert not results.times.flags.writeable


def test_pandas_gets_the_same_memory(results: Results) -> None:
    pd = pytest.importorskip("pandas")
    frame = results.to_pandas()
    assert isinstance(frame, pd.DataFrame)
    assert frame.index.name == "time" and list(frame.columns) == list(results)
    assert np.shares_memory(frame["x"].to_numpy(), results["x"])
    assert np.shares_memory(frame.index.to_numpy(), results.times)
    assert frame.attrs["units"]["x"] == "V"
    declared = results.to_pandas(units="declared")
    assert np.array_equal(declared["x"].to_numpy(), results["x"])


def test_results_beyond_the_memory_limit_can_be_copied(lag: CompiledModel) -> None:
    whole, limited = lag.simulate(stop=4), lag.simulate(stop=4, memory_limit=256)
    whole.run()
    limited.run()
    expected, results = whole.results, limited.results
    with pytest.raises(Error):
        results.times
    assert np.array_equal(results.values("x"), expected["x"])
    pytest.importorskip("pandas")
    frame = results.to_pandas()
    assert np.array_equal(frame.index.to_numpy(), expected.times)
    assert np.array_equal(frame["x"].to_numpy(), expected["x"])


def test_files_have_the_values(results: Results, tmp_path: Path) -> None:
    results.save(tmp_path / "run.csv")
    lines = (tmp_path / "run.csv").read_text().splitlines()
    assert float(lines[-1].split(",")[0]) == 4
    for name in ["run.parquet", "run.arrow"]:
        results.save(str(tmp_path / name), units="si")
        assert (tmp_path / name).stat().st_size > 0
    with pytest.raises(Error) as caught:
        results.save(tmp_path / "run.csv", units="metric")  # type: ignore[arg-type]
    assert caught.value.code == "invalid-argument"


COIL = """component coil
  parameters
    L = {10, 'mH'};
  end
  variables
    i = {value = {0, 'A'}, priority = priority.high};
    theta = {value = {0, 'rad'}, priority = priority.high};
    P = {0, 'W'};
  end
  equations
    der(theta) == {100*pi, 'rad/s'};
    {100, 'V'}*sin(theta) == L*der(i) + {2, 'Ohm'}*i;
    P == {2, 'Ohm'}*i^2;
  end
end
"""


def test_amplitudes_at_one_frequency(lag: CompiledModel) -> None:
    model = Project.from_text("coil.scape", COIL).model()
    run = model.compile(phasor="50 Hz", rotating=["theta"]).simulate(
        stop=0.2, rtol=1e-9, atol=1e-12
    )
    run.run()
    results = run.results
    assert results.phasor_frequency == 50
    # 100 V over 2 Ohm and 10 mH, whose current is behind.
    size, angle = 100 / math.hypot(2, math.pi), -math.atan2(math.pi, 2)
    sizes = results.amplitude("i", "mA")
    assert sizes.shape == results.times.shape and sizes[-1] == pytest.approx(1000 * size, rel=1e-7)
    assert results.phase("i")[-1] == pytest.approx(angle, abs=1e-7)
    times = np.linspace(0.15, 0.2, 101)
    waves = results.waveform("i", times)
    assert np.max(np.abs(waves - size * np.sin(100 * math.pi * times + angle))) < 1e-5
    assert results.waveform("i", [], "mA").shape == (0,)
    with pytest.raises(Error) as caught:
        results.amplitude("i", "V")
    assert caught.value.code == "unit-mismatch"

    simulation = lag.simulate()
    simulation.start()
    assert simulation.results.phasor_frequency is None
    with pytest.raises(Error):
        simulation.results.amplitude("x")


def test_wrong_frequencies_are_refused() -> None:
    model = Project.from_text("coil.scape", COIL).model()
    assert hertz("0.4 kHz") == pytest.approx(400)
    model.compile(phasor=50, rotating=["theta"])
    for code, options in [
        ("invalid-value", {"phasor": "50 V"}),
        ("invalid-setting", {"phasor": 0.0}),
        ("invalid-setting", {"phasor": math.nan}),
        ("invalid-setting", {"rotating": ["theta"]}),
        ("phasor-angle", {"phasor": 50.0, "rotating": ["i"]}),
    ]:
        choices: Any = options
        with pytest.raises(Error) as caught:
            model.compile(**choices)
        assert caught.value.code == code
    wrong: Any = [50]
    with pytest.raises(TypeError):
        model.compile(phasor=wrong)
