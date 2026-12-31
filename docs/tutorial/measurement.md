# Tutorial: parameters from a measurement

How well does a battery cell get rid of its heat? This page finds it from a public measurement, and shows how to see what a measurement does not tell. It takes about 15 minutes. Work in a copy of the folder [`measurement`](measurement), which has all the files.

The cells are of the type LG M50. After a discharge with 5 A they were between 42 and 46 degrees Celsius warm, and then rested in a chamber for two hours. `measurement/cell-2.csv`, `measurement/cell-3.csv` and `measurement/cell-4.csv` have the temperatures of three of them. The data are from C.-H. Chen et al., J. Electrochem. Soc. 167, 080534 (2020), [published](https://doi.org/10.5281/zenodo.4032561) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); only some rows and columns were kept.

## 1. Look at the table

A table does not say how it was written, so look first at how it is understood:

```console
$ rustscape fit --preview --data measurement/cell-2.csv
measurement/cell-2.csv: 3 columns and 26 rows in UTF-8
  separator: `,`
  decimals begin with: `.`
  names: line 6
  first row: line 7
     column        unit   values
  1  time_s        s?     from 0.01002 to 7200
  2  surface_degC  degC?  from 26.8 to 43.7
  3  chamber_degC  degC?  from 26.7 to 27.6
```

Units with a question mark are only a proposal, because `s` in `time_s` could also be a part of the name. The question has to confirm them.

## 2. A model

The simplest model has one temperature for the whole cell. This is `measurement/cooling.scape`:

```scape
component cooling
% A cell that cools in a chamber
  inputs
    chamber = {27, 'degC'};
  end
  parameters
    R = {5, 'K/W'};         % between the cell and the air
    C = {60, 'J/K'};        % heat capacity of the cell
    start = {43, 'degC'};   % temperature at the beginning
  end
  variables
    surface = {value = start, priority = priority.high};
  end
  equations
    R*C*der(surface) == chamber - surface;
  end
end
```

The chamber is an input, because its temperature was measured too. It follows straight lines between the measured values.

## 3. What the measurement does not tell

Let the command find everything at once:

```console
$ rustscape fit measurement/cooling.scape --data measurement/cell-2.csv --column "time = time_s in s" --column "surface = surface_degC in degC" --column "chamber = chamber_degC in degC" --vary "R = 1 .. 100 K/W" --vary "C = 10 .. 500 J/K" --vary "start = 30 .. 50 degC"
Parameters:
  R = 9.16118 K/W, not determined
  C = 109.934 J/K, not determined
  start = 43.8478 degC, between 43.7294 and 43.9661 degC
  R and C hide each other

Measurements:
  measurement/cell-2.csv
    surface: 26 values fitted, error 0.19 K, at most 0.448 K

How it was found:
  the search ended at a minimum after 5 computations of all runs
  each interval has the true value in 95 % of all cases
warning[not-determined]: the measurements determine only a combination of `R`, `C`, not each of them
  help: fix one of them, or measure something else
```

The curve is followed to a fraction of a degree, and yet `R` and `C` are not known: a cell with twice the resistance and half the heat capacity cools in the same way. Only their product, a time of about 1000 s, was measured. The values that are shown are one of many pairs, and have no interval for this reason.

One of the two has to come from elsewhere. A weighed cell in a calorimeter gives `C`. Here we assume 60 J/K, about what 70 g have if each gram takes 0.9 J/K. The resistance below is as uncertain as this assumption: if `C` is 10 % larger, `R` is 10 % smaller.

## 4. Check it with other cells

A fit always looks good where it was made. So this question, `measurement/rest.json`, uses one cell for the fit and the two others only to check it. Each begins at its own first temperature:

```json
{
  "vary": ["R = 1 .. 100 K/W"],
  "trials": [
    {
      "file": "cell-2.csv",
      "use": "fit",
      "columns": [
        "time = time_s in s",
        "surface = surface_degC in degC",
        "chamber = chamber_degC in degC"
      ],
      "set": ["start = 43.6 degC"]
    },
    {
      "file": "cell-3.csv",
      "use": "check",
      "columns": [
        "time = time_s in s",
        "surface = surface_degC in degC",
        "chamber = chamber_degC in degC"
      ],
      "set": ["start = 41.9 degC"]
    },
    {
      "file": "cell-4.csv",
      "use": "check",
      "columns": [
        "time = time_s in s",
        "surface = surface_degC in degC",
        "chamber = chamber_degC in degC"
      ],
      "set": ["start = 45.6 degC"]
    }
  ]
}
```

```console
$ rustscape fit measurement/cooling.scape --problem measurement/rest.json
Parameters:
  R = 17.1965 K/W, between 16.4922 and 17.9009 K/W

Measurements:
  cell-2.csv
    surface: 26 values fitted, error 0.249 K, at most 0.666 K
  cell-3.csv
    surface: 27 values for checking, error 0.518 K, at most 1.11 K
  cell-4.csv
    surface: 26 values for checking, error 0.346 K, at most 0.745 K

How it was found:
  the search ended at a minimum after 5 computations of all runs
  each interval has the true value in 95 % of all cases
warning[not-random]: what is left of `surface` in `cell-2.csv` is not random
  help: the model does not follow the measurement, or its errors depend on each other; the intervals are too narrow
```

The error for cell 3 is twice as large, and that for cell 4 is a little larger. The command warns about such an error only if it is more than twice as large, and too large for chance. But it warns that the model does not follow even the cell that it was fitted to.

## The same in the model editor

The [model editor](../model-editor.md#fit-to-measurements) does all of this without a command. Open `cooling.scape` there, then `rest.json` together with the three tables, and choose **Fit**. The numbers and the warning are the same. The curves show at once what the next part finds in a file: what is left for cell 2 is a curve and not noise. **Take the values into the text** writes the new `R` into the model.

To begin with only a table instead, open `cell-2.csv`. The editor shows how it was understood, and proposes what its columns are; press **time?**, **surface?** and **chamber?**, and then the proposals for their units.

## What the model does not explain

`--curves curves.csv` writes the measured and the computed values side by side. They show what is left:

- In the first half minute the surface becomes a little warmer, although no current flows. Heat still comes from the warmer middle of the cell. A model with one temperature begins to cool at once, and is up to 0.7 K too cold in the first minutes.
- Cell 3 cools faster than the model, which is up to 1.1 K too warm there after 20 minutes. One value of `R` does not hold for each cell and its place in the chamber.
- At the end, the sensors of cells 3 and 4 show 0.3 K less than the chamber. No resistance leads to that; the sensors do not agree that well.
- Some heat probably leaves through the holder and the cables. It is in `R` too, so the value belongs to this test and not to the cell alone.

The interval of `R` says nothing about any of this. It holds only for errors that are random and a model that is right, and the warning says that this is not so here: the true uncertainty is larger. The warning did not come in step 3, where the fit could choose the first temperature and so hide a part of the difference. No warning does not mean that a model is right, so look at the curves.

Two temperatures, for the middle and the surface, would follow the first minutes. They need two more parameters, and with them a measurement that determines these.

## What next

- [Parameters from measurements](../command-line.md#parameters-from-measurements) describes the tables, the question and the answer.
- [Batteries](../../packs/battery/docs/start.md) has models of cells, and compares one with the discharges of the same measurement.
