"""Models that several tests use."""

from __future__ import annotations

import pytest

import rustscape

# `tau*der(x) == u - x`, so x = u + (x0 - u) exp(-t/tau).
LAG = """component lag
  inputs
    u = {1, 'V'};
  end
  parameters
    tau = {2, 's'};
  end
  variables
    x = {value = {0, 'V'}, priority = priority.high};
  end
  equations
    tau*der(x) == u - x;
  end
end
"""

# Twenty masses on springs in a row, which keeps a processor busy for a while.
CHAIN = """component chain
  variables
{variables}
  end
  equations
{equations}
  end
end
"""


@pytest.fixture(scope="session")
def lag() -> rustscape.CompiledModel:
    """A first-order lag with the input `u`, and `tau` adjustable."""
    return rustscape.Project.from_text("lag.scape", LAG).model().compile(adjustable=["tau"])


@pytest.fixture(scope="session")
def chain() -> rustscape.CompiledModel:
    """A model whose runs take long."""
    count = 20
    variables = [f"    x{k} = {{{k % 3}, 'm'}};\n    v{k} = {{0, 'm/s'}};" for k in range(count)]
    equations = []
    for k in range(count):
        left = f"x{k - 1}" if k else "{0, 'm'}"
        right = f"x{k + 1}" if k + 1 < count else "{0, 'm'}"
        equations.append(f"    der(x{k}) == v{k};")
        equations.append(f"    der(v{k}) == ({left} - 2*x{k} + {right})*{{100, '1/s^2'}};")
    text = CHAIN.format(variables="\n".join(variables), equations="\n".join(equations))
    return rustscape.Project.from_text("chain.scape", text).model().compile()
