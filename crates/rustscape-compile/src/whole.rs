//! The equations of all modes as one system.

use std::fmt;
use std::sync::Arc;

use rustscape_ir::{Diagnostic, Equation, ExprId, Graph};

use crate::compiled::counted;
use crate::diagnose::Problem;
use crate::fold::simplify;
use crate::scalar::{Base, Scalar, Symbol, SymbolId, Symbols};
use crate::system::simplify_equations;

/// The equations of a model for all modes, with their conditions inside.
///
/// A [`System`](crate::System) belongs to one mode, and its equations are
/// differentiated until states can be integrated one by one. Here nothing is
/// chosen and nothing is differentiated; only unknowns that equal a multiple of
/// another one in every mode are removed, and those that equal a function of
/// time or events if nothing needs their derivative. The equations are
/// `F(t, y, y', z) = 0` with as many of them as there are unknowns `y`. An
/// implicit formula with a constant step can solve them directly.
///
/// Expressions of [`Runtime`](crate::Runtime) are valid in this graph too.
pub struct Whole {
    base: Arc<Base>,
    graph: Graph,
    symbols: Symbols,
    unknowns: Vec<SymbolId>,
    equations: Vec<Scalar>,
    eliminated: Vec<(SymbolId, ExprId)>,
    notes: Vec<Diagnostic>,
}

impl fmt::Debug for Whole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Whole")
            .field("model", &self.base.model.name)
            .field("unknowns", &self.unknowns.len())
            .finish_non_exhaustive()
    }
}

impl Whole {
    pub(crate) fn new(base: &Arc<Base>, share_flows: bool) -> Result<Self, Vec<Diagnostic>> {
        let (mut graph, mut symbols) = (base.graph.clone(), base.symbols.clone());
        let roots: Vec<ExprId> = base.equations.iter().map(|e| e.residual).collect();
        let roots = graph
            .rewrite(&roots, |graph, op, _| simplify(graph, op).or_else(|| counted(graph, op)));
        let equations: Vec<Scalar> = roots
            .into_iter()
            .zip(&base.equations)
            .map(|(residual, equation)| Scalar { residual, ..*equation })
            .collect();
        let original = (graph.clone(), symbols.clone());
        let problem = Problem {
            model: &base.model,
            graph: &original.0,
            symbols: &original.1,
            equations: &equations,
        };
        let simplified =
            simplify_equations(base, &mut graph, &mut symbols, &problem, share_flows, true, false)?;
        Ok(Self {
            base: Arc::clone(base),
            graph,
            symbols,
            unknowns: simplified.bases,
            equations: simplified.reduced.equations,
            eliminated: simplified.reduced.eliminated,
            notes: simplified.notes,
        })
    }

    /// The graph that holds all expressions.
    #[must_use]
    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    /// Number of symbols. The first ones are those of the
    /// [`CompiledModel`](crate::CompiledModel), others are derivatives.
    #[must_use]
    pub fn symbol_count(&self) -> usize {
        self.symbols.list.len()
    }

    /// The symbol at a position.
    ///
    /// # Panics
    ///
    /// Panics if there is no such symbol.
    #[must_use]
    pub fn symbol_at(&self, position: usize) -> SymbolId {
        assert!(position < self.symbol_count(), "no symbol at this position");
        SymbolId::new(position)
    }

    /// What a symbol stands for.
    #[must_use]
    pub fn symbol(&self, id: SymbolId) -> Symbol {
        self.symbols.get(id)
    }

    /// The name of a symbol, such as `r.i` or `der(x)`.
    #[must_use]
    pub fn name(&self, id: SymbolId) -> String {
        self.symbols.name(&self.base.model, id)
    }

    /// The time derivative of a symbol, if anything uses it.
    #[must_use]
    pub fn derivative(&self, id: SymbolId) -> Option<SymbolId> {
        self.symbols.next(id)
    }

    /// The remaining unknowns, not differentiated; as many as equations.
    #[must_use]
    pub fn unknowns(&self) -> &[SymbolId] {
        &self.unknowns
    }

    /// Expressions that must be zero.
    #[must_use]
    pub fn equations(&self) -> Vec<ExprId> {
        self.equations.iter().map(|equation| equation.residual).collect()
    }

    /// The model equation behind one of [`Whole::equations`], or `None` if the
    /// compiler added it. For the equations of a chart it is that of the first
    /// mode.
    #[must_use]
    pub fn source(&self, equation: usize) -> Option<&Equation> {
        self.base.model.equations.get(self.equations.get(equation)?.source?)
    }

    /// Unknowns that were removed, also differentiated ones, and how to compute
    /// them from the others.
    #[must_use]
    pub fn eliminated(&self) -> &[(SymbolId, ExprId)] {
        &self.eliminated
    }

    /// Things the user should know, such as flows that were shared.
    #[must_use]
    pub fn notes(&self) -> &[Diagnostic] {
        &self.notes
    }
}
