"""Faults of parts and connections."""

from __future__ import annotations

import json
import math

import pytest

from rustscape import Error, Fault, FaultChange, FaultParameter, Project, Stop

# `tau*der(x) == -x`, which can take longer.
FADE = """component fade
  outputs
    level = {0, 'mV'};
  end
  parameters
    tau = {2, 's'};
  end
  variables
    x = {value = {1, 'V'}, priority = priority.high};
  end
  equations
    level == x;
    law : tau*der(x) == -x;
  end
  faults
    fault slow % It takes longer
      parameters
        factor = 2; % How many times
      end
      changes
        tau = tau*(1 + (factor - 1)*severity);
      end
    end
    fault wrong
      equations
        law : tau*der(x) == {1, 'V'}*sqrt(-1 - x/{1, 'V'}*0);
      end
    end
  end
end
"""


@pytest.fixture
def fade() -> Project:
    return Project.from_text("fade.scape", FADE)


def test_faults_are_listed_and_called(fade: Project) -> None:
    model = fade.model(faults=["slow(from = call, factor = 4)"])
    slow, wrong = model.stated_faults
    parameters = [FaultParameter("factor", "2", "How many times")]
    assert slow == Fault("slow", "It takes longer", True, parameters)
    assert (wrong.name, wrong.description, wrong.grows) == ("wrong", "", False)
    run = model.compile().simulate(stop=3, rtol=1e-9, atol=1e-12)
    run.advance_to(1)
    run.start_fault("slow")
    run.advance_to(2)
    run.end_fault("slow")
    run.run()
    assert run.value("x") == pytest.approx(math.exp(-0.5 - 0.125 - 0.5), abs=1e-8)
    assert run.fault_changes == [FaultChange("slow", 1.0, True), FaultChange("slow", 2.0, False)]
    with pytest.raises(Error, match="wrong"):
        run.start_fault("wrong")


def test_mistakes_name_what_there_is(fade: Project) -> None:
    with pytest.raises(Error, match="did you mean `slow`"):
        fade.model(faults=["slo"])
    with pytest.raises(TypeError):
        fade.model(faults="slow")
    with pytest.raises(Error, match="`fast`"):
        fade.fault_study(cases=["fast"])


def test_studies(fade: Project) -> None:
    seen: list[tuple[int, int]] = []
    cases = ["slow(from = 1 s)", "wrong(from = 1 s)"]

    def progress(done: int, total: int) -> None:
        # The project can be used in the meantime.
        fade.add_text(f"other{done}.scape", FADE.replace("fade", f"other{done}"))
        seen.append((done, total))

    table = fade.fault_study(
        "fade", {"tau": "1 s"}, cases=cases, outputs=["x", "min(level)"], stop=2, rtol=1e-9,
        atol=1e-12, keep=True, progress=progress,
    )
    assert seen == [(1, 3), (2, 3), (3, 3)]
    assert [own.unit for own in table.outputs] == ["V", "mV"]
    healthy, slow, wrong = table.cases
    assert (healthy.faults, healthy.status, healthy.began, len(table)) == ("", "done", None, 3)
    assert healthy.values and healthy.values["x"] == pytest.approx(math.exp(-2), abs=1e-8)
    assert slow.values and slow.values["min(level)"] == pytest.approx(math.exp(-1.5), abs=1e-8)
    assert slow.began == pytest.approx(1, abs=1e-9) and slow.ended is None
    assert slow.results is not None and slow.results.times[-1] == 2
    assert wrong.status == "failed" and wrong.values is None
    assert isinstance(wrong.error, Error) and "fault `wrong`" in str(wrong.error)
    assert table.to_csv().startswith("fault,began [s],ended [s],status,x [V],min(level) [mV]")
    own = json.loads(table.to_json("si"))
    assert own["cases"][1]["values"] == list(slow.values.values())
    assert "(none)" in str(table) and str(table) == table.to_text()


def test_studies_stop(fade: Project) -> None:
    stop = Stop()
    stop.stop()
    table = fade.fault_study(canceller=stop)
    assert {own.status for own in table.cases} == {"cancelled"}

    def progress(done: int, total: int) -> None:
        raise KeyError(done)

    with pytest.raises(KeyError):
        fade.fault_study(progress=progress)
