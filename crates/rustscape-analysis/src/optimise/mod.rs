//! The best design: values of parameters that make a goal as good as possible
//! while limits hold.
//!
//! `problem` and `answer` are plain data. `models` turns designs into runs,
//! `search` decides which designs are computed, with `descent` and `quadratic` for
//! searches with derivatives and `population` for those without, and `solve`
//! explains what was found. `steps` lets a search pause.

mod answer;
mod descent;
mod models;
mod population;
mod problem;
mod quadratic;
mod search;
mod solve;
mod steps;

pub use answer::{
    Coverage, Ending, FailedDesign, FoundDesign, FoundGoal, FoundLimit, FoundParameter,
    MOST_FAILURES, MOST_NEIGHBOURS, Neighbour, Optimum, RangeEnd,
};
pub use models::Workshop;
pub use problem::{
    DesignCase, DesignParameter, DesignProblem, DesignValues, Goal, Limit, OptimiseOptions, Over,
    Part, SearchProgress, SearchReport,
};
pub use solve::optimise;
pub use steps::{SearchStep, SearchSteps};
