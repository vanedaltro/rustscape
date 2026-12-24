"""Results are arrays without a copy that cannot be written to."""

from __future__ import annotations

import gc
import math
from pathlib import Path
from typing import Any

import numpy as np
import pytest
from numpy.typing import NDArray

from rustscape import CompiledModel, Error, Results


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
