# Tutorial: a crane in a notebook

[`crane.ipynb`](crane.ipynb) is a tutorial that you can compute, change and play with. It takes about 15 minutes, and you should know a little Python. Its outputs are saved with it, so you can also read it without computing anything.

A trolley carries a load on a rope. The notebook

1. builds the model from bodies, joints and parts of the library, and shows its diagram,
2. runs it, with curves and the crane in motion,
3. lets you move the crane yourself with sliders while it runs,
4. fits the drag and the brake to angles that were measured, and
5. searches for the controller that brings the load to its place soonest, without letting it swing by more than 8 degrees.

## Compute it

[Build the package](../bindings/python.md#build-it) first. Then install what the live view needs, and JupyterLab, into the same environment:

```sh
pip install --find-links dist 'rustscape[notebook]' jupyterlab
jupyter lab docs/tutorial/crane.ipynb
```

Jupyter Notebook and VS Code work as well. [Which notebooks show it](../bindings/python.md#which-notebooks-show-it) says what was tried.

## What next

- [In a notebook](../bindings/python.md#in-a-notebook) describes the pictures, their size and what is safe.
- [The search for a design](../bindings/python.md#the-best-design) and [the fit](../bindings.md#analyses) have more choices than the notebook uses.
- [The robot arm](robot-arm.md) explains the answer of a search in depth.
