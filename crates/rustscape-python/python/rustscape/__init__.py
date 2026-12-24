"""Simulation of physical systems that are described by equations.

A `Project` loads models, `Model.compile` prepares one for running,
`CompiledModel.simulate` gives a `Simulation`, and `Simulation.results` has the
recorded values as arrays. `rustscape.build` makes models without a file.

Numbers are in SI units and times in seconds unless a unit is named.
"""

from importlib.metadata import version as _version

from ._data import (
    Channel,
    EnergyAccount,
    EnergyReport,
    EquationCheck,
    Estimate,
    EventSource,
    Fit,
    FrequencyResponse,
    Measurement,
    Message,
    ModeChange,
    OperatingPoint,
    Place,
    Quantity,
    Residual,
    Sample,
    Sensitivities,
    Signature,
    StateSpace,
    Summary,
    Unknown,
)
from ._error import Error
from ._native import (
    Canceller,
    CompiledModel,
    Design,
    Distribution,
    Linear,
    Model,
    Project,
    Results,
    Simulation,
    Snapshot,
    Stop,
    fit,
    logarithmic,
    seconds,
)

__version__ = _version("rustscape")

__all__ = [
    "Canceller",
    "Channel",
    "CompiledModel",
    "Design",
    "Distribution",
    "EnergyAccount",
    "EnergyReport",
    "EquationCheck",
    "Error",
    "Estimate",
    "EventSource",
    "Fit",
    "FrequencyResponse",
    "Linear",
    "Measurement",
    "Message",
    "ModeChange",
    "Model",
    "OperatingPoint",
    "Place",
    "Project",
    "Quantity",
    "Residual",
    "Results",
    "Sample",
    "Sensitivities",
    "Signature",
    "Simulation",
    "Snapshot",
    "StateSpace",
    "Stop",
    "Summary",
    "Unknown",
    "__version__",
    "fit",
    "logarithmic",
    "seconds",
]
