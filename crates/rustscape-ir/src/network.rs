//! Arrays of data that belong to a network, and the tables made from them.

use std::collections::HashMap;

use rustscape_units::Unit;

use crate::diagnostic::{Diagnostic, Origin};
use crate::graph::{ExprId, Graph, Op, Shape, compact};
use crate::model::{DomainData, NumberArray};
use crate::table::{Extrapolation, Interpolation, Partial, Samples, Table};

impl NumberArray {
    pub(crate) fn check(&self, origin: &Origin) -> Result<(), Diagnostic> {
        let count = self.dims.iter().try_fold(1_usize, |count, size| count.checked_mul(*size));
        if self.dims.len() >= 2 && count == Some(self.data.len()) {
            return Ok(());
        }
        let message = format!("size {} does not fit {} numbers", self.size(), self.data.len());
        Err(Diagnostic::error("size-mismatch", message).at(origin, "this array"))
    }

    fn size(&self) -> String {
        self.dims.iter().map(ToString::to_string).collect::<Vec<_>>().join("x")
    }

    /// The rows and columns; further dimensions are ignored.
    pub(crate) fn shape(&self) -> Shape {
        let size = |index: usize| compact(self.dims.get(index).copied().unwrap_or(1));
        Shape { rows: size(0), columns: size(1) }
    }

    /// The numbers with the last of `count` dimensions changing fastest. Those
    /// after them must have size one. A single dimension can be any.
    fn last_fastest(&self, count: usize) -> Vec<f64> {
        if count == 1 {
            return self.data.clone();
        }
        let dims = &self.dims[..count.min(self.dims.len())];
        (0..self.data.len())
            .map(|mut position| {
                let mut from = 0;
                let mut stride = self.data.len();
                for size in dims.iter().rev() {
                    stride /= size;
                    from += position % size * stride;
                    position /= size;
                }
                self.data[from]
            })
            .collect()
    }
}

/// One array of one network.
#[derive(Debug)]
pub(crate) struct NetworkData<'a> {
    /// Hierarchical name.
    pub name: String,
    pub declared: &'a DomainData,
    pub value: &'a NumberArray,
    /// Where the value comes from.
    pub origin: &'a Origin,
    /// The component that sets it.
    pub source: Option<String>,
}

/// The arrays that something else than a table uses, with the shape that was
/// expected.
pub(crate) fn used_outside_tables(graph: &Graph) -> HashMap<Op, Shape> {
    let mut found = HashMap::new();
    for index in 0..graph.len() {
        let op = graph.op(ExprId::new(index));
        let operands = match op {
            Op::NetworkLookup(_, _, _, point) => point.clone(),
            op => op.operands(),
        };
        for operand in operands {
            let mut name = graph.op(operand);
            while let Op::Member(_, inner) = name {
                name = inner;
            }
            if matches!(name, Op::DomainData(..)) {
                found.insert(graph.op(operand).clone(), graph.shape(operand));
            }
        }
    }
    found
}

/// Data, interpolation and extrapolation of a table.
type Recipe = (Vec<usize>, Interpolation, Extrapolation);

/// Makes each table once.
#[derive(Default)]
pub(crate) struct Tables {
    known: HashMap<Recipe, Option<Table>>,
    pub errors: Vec<Diagnostic>,
}

impl Tables {
    /// Adds the value of a table at a point. If the data are of no use, adds
    /// an error and any value.
    pub fn look_up(
        &mut self,
        graph: &mut Graph,
        all: &[NetworkData<'_>],
        data: Vec<usize>,
        (interpolation, extrapolation): (Interpolation, Extrapolation),
        point: Vec<ExprId>,
    ) -> ExprId {
        let recipe = (data, interpolation, extrapolation);
        let table = if let Some(known) = self.known.get(&recipe) {
            known.clone()
        } else {
            let data: Vec<&NetworkData<'_>> = recipe.0.iter().map(|index| &all[*index]).collect();
            let made = make(&data, interpolation, extrapolation);
            let made = made.map_err(|error| {
                if !self.errors.contains(&error) {
                    self.errors.push(error);
                }
            });
            self.known.insert(recipe, made.clone().ok());
            made.ok()
        };
        let Some(table) = table else { return graph.constant(0.0) };
        let table = graph.add_table(&table);
        graph.lookup(table, Partial::VALUE, point)
    }

    /// Adds the numbers themselves.
    pub fn elements(&mut self, graph: &mut Graph, data: &NetworkData<'_>, shape: Shape) -> ExprId {
        let value = data.value;
        if value.shape() != shape || value.data.len() != shape.count() {
            let message = format!(
                "`{}` has size {}, but its elements are used here as if it had size {shape}",
                data.name,
                value.size()
            );
            self.errors.push(
                Diagnostic::error("size-mismatch", message)
                    .at(data.origin, "is set here")
                    .help("only `tablelookup` works with an array of any size"),
            );
            return graph.constant(0.0);
        }
        let items = value.last_fastest(2).into_iter().map(|item| graph.constant(item)).collect();
        graph.array(shape, items)
    }
}

/// Checks that arrays fit each other and makes a table from them: the
/// breakpoints of each coordinate, then the values.
fn make(
    data: &[&NetworkData<'_>],
    interpolation: Interpolation,
    extrapolation: Extrapolation,
) -> Result<Table, Diagnostic> {
    let (values, axes) = data.split_last().expect("a table has values");
    let sizes: Vec<usize> = axes.iter().map(|axis| axis.value.data.len()).collect();
    let names = || axes.iter().map(|axis| format!("`{}`", axis.name)).collect::<Vec<_>>();
    let dims = &values.value.dims;
    let fits = match sizes.as_slice() {
        [one] => values.value.data.len() == *one,
        sizes => (0..dims.len().max(sizes.len())).all(|index| {
            let size = |list: &[usize]| list.get(index).copied().unwrap_or(1);
            size(dims) == size(sizes)
        }),
    };
    if !fits {
        let wanted: Vec<String> = sizes.iter().map(ToString::to_string).collect();
        let message = format!(
            "`{}` has size {}, but {} ask for {} values",
            values.name,
            values.value.size(),
            names().join(" and "),
            wanted.join("x")
        );
        let error = Diagnostic::error("invalid-table", message).at(values.origin, "the values");
        return Err(axes.iter().fold(error, |error, axis| error.at(axis.origin, "a coordinate")));
    }
    let samples = |numbers: Vec<f64>, unit: &Unit| Samples { data: numbers, unit: unit.clone() };
    let grid = axes.iter().map(|axis| samples(axis.value.data.clone(), &axis.declared.unit));
    let numbers = samples(values.value.last_fastest(sizes.len()), &values.declared.unit);
    Table::from_samples(grid.collect(), numbers, interpolation, extrapolation).map_err(
        |(message, help)| {
            let message = format!("`{}` over {}: {message}", values.name, names().join(" and "));
            let error = Diagnostic::error("invalid-table", message).at(values.origin, "the values");
            let error =
                axes.iter().fold(error, |error, axis| error.at(axis.origin, "a coordinate"));
            if let Some(help) = help { error.help(help) } else { error }
        },
    )
}
