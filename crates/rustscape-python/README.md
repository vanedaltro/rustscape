# rustscape

Simulation of physical systems that are described by equations: electrical, mechanical, thermal, fluid and mixed networks, and your own equations.

```python
import rustscape

OVEN = """component oven
  inputs
    wanted = {180, 'degC'};
  end
  parameters
    tau = {200, 's'};
  end
  variables
    T = {value = {20, 'degC'}, priority = priority.high};
  end
  equations
    tau*der(T) == wanted - T;
  end
end
"""
model = rustscape.Project.from_text("oven.scape", OVEN).model(overrides={"tau": "300 s"})
simulation = model.compile().simulate(stop=600)
simulation.run()
results = simulation.results
print(f"{results.values('T', 'degC')[-1]:.1f} degC")
times, temperatures = results.times, results["T"]  # NumPy arrays in SI units
```

```text
158.3 degC
```

**The package is not at PyPI yet**, so build it from the repository. Wheels work with CPython 3.11 and later. `pip install rustscape[pandas]` adds what `Results.to_pandas` needs, and `rustscape[notebook]` the view of a run while it goes on in a notebook. The [guide](https://github.com/vanedaltro/rustscape/blob/main/docs/bindings/python.md) describes the package.
