# Breaking changes since the last release

Each line names one change as `cargo xtask api` prints it, with a reason and
what to do instead. A release empties the list and moves it into its notes. The
rules are in [api-stability.md](../api-stability.md).

- `- impl core::panic::unwind_safe::RefUnwindSafe for rustscape_solve::tape::Tape`: a tape can hold native code of any accelerator. Wrap it in `AssertUnwindSafe` to use it after a caught panic.
- `- impl core::panic::unwind_safe::UnwindSafe for rustscape_solve::tape::Tape`: the same.
- `+ pub rustscape_compile::EventPlan::messages: alloc::vec::Vec<rustscape_ir::message::Message>`: what programs in Verilog-A ask of events, integrals, ramps and the solver. Let the compiler make these plans, or give the default: `false`, `None` or an empty list.
- `+ pub rustscape_compile::EventPlan::stop: core::option::Option<rustscape_ir::model::Stop>`: what programs in Verilog-A ask of events, integrals, ramps and the solver. Let the compiler make these plans, or give the default: `false`, `None` or an empty list.
- `+ pub rustscape_compile::EventPlan::then: bool`: what programs in Verilog-A ask of events, integrals, ramps and the solver. Let the compiler make these plans, or give the default: `false`, `None` or an empty list.
- `+ pub rustscape_compile::IntegralPlan::anchored: bool`: what programs in Verilog-A ask of events, integrals, ramps and the solver. Let the compiler make these plans, or give the default: `false`, `None` or an empty list.
- `+ pub rustscape_compile::IntegralPlan::restart: core::option::Option<rustscape_ir::graph::ExprId>`: what programs in Verilog-A ask of events, integrals, ramps and the solver. Let the compiler make these plans, or give the default: `false`, `None` or an empty list.
- `+ pub rustscape_compile::RampPlan::proportional: bool`: what programs in Verilog-A ask of events, integrals, ramps and the solver. Let the compiler make these plans, or give the default: `false`, `None` or an empty list.
- `+ pub rustscape_compile::Runtime::limits: alloc::vec::Vec<rustscape_compile::LimitPlan>`: what programs in Verilog-A ask of events, integrals, ramps and the solver. Let the compiler make these plans, or give the default: `false`, `None` or an empty list.
- `+ pub rustscape_compile::Runtime::noises: alloc::vec::Vec<rustscape_compile::NoisePlan>`: what programs in Verilog-A ask of events, integrals, ramps and the solver. Let the compiler make these plans, or give the default: `false`, `None` or an empty list.
- `+ pub rustscape_compile::Runtime::phases: alloc::vec::Vec<rustscape_compile::SymbolId>`: what programs in Verilog-A ask of events, integrals, ramps and the solver. Let the compiler make these plans, or give the default: `false`, `None` or an empty list.
- `+ pub rustscape_compile::Runtime::samplers: alloc::vec::Vec<rustscape_compile::SamplerPlan>`: what programs in Verilog-A ask of events, integrals, ramps and the solver. Let the compiler make these plans, or give the default: `false`, `None` or an empty list.
- `+ pub rustscape_compile::Runtime::step_bounds: alloc::vec::Vec<(rustscape_ir::graph::ExprId, rustscape_ir::diagnostic::Origin)>`: what programs in Verilog-A ask of events, integrals, ramps and the solver. Let the compiler make these plans, or give the default: `false`, `None` or an empty list.
- `+ pub rustscape_compile::Runtime::stimuli: alloc::vec::Vec<rustscape_compile::StimulusPlan>`: what programs in Verilog-A ask of events, integrals, ramps and the solver. Let the compiler make these plans, or give the default: `false`, `None` or an empty list.
- `+ pub rustscape_ir::Component::analog: rustscape_ir::Analog`: what programs in Verilog-A ask for. Use the builders, or give the default: `false`, `None`, an empty list or `Analog::default()`.
- `+ pub rustscape_ir::Event::messages: alloc::vec::Vec<rustscape_ir::Message>`: what programs in Verilog-A ask for. Use the builders, or give the default: `false`, `None`, an empty list or `Analog::default()`.
- `+ pub rustscape_ir::Event::stop: core::option::Option<rustscape_ir::Stop>`: what programs in Verilog-A ask for. Use the builders, or give the default: `false`, `None`, an empty list or `Analog::default()`.
- `+ pub rustscape_ir::Event::then: bool`: what programs in Verilog-A ask for. Use the builders, or give the default: `false`, `None`, an empty list or `Analog::default()`.
- `+ pub rustscape_ir::ExprKind::Draw(rustscape_ir::Draw, alloc::vec::Vec<rustscape_ir::Expr>)`: random numbers, and what front ends need to build expressions in steps. Add a case for it, or `_`; models in Scape never have it.
- `+ pub rustscape_ir::ExprKind::Kept(rustscape_ir::ExprId, rustscape_units::unit::Unit, bool)`: random numbers, and what front ends need to build expressions in steps. Add a case for it, or `_`; models in Scape never have it.
- `+ pub rustscape_ir::ExprKind::Partial(rustscape_ir::Expr, rustscape_ir::Expr)`: random numbers, and what front ends need to build expressions in steps. Add a case for it, or `_`; models in Scape never have it.
- `+ pub rustscape_ir::Layout::Isolines([rustscape_ir::Line; 4])`: tables whose lines have breakpoints of their own, as `$table_model` reads. Add a case for it, or `_`.
- `+ pub rustscape_ir::Model::analog: rustscape_ir::Analog`: what programs in Verilog-A ask for. Use the builders, or give the default: `false`, `None`, an empty list or `Analog::default()`.
- `+ pub rustscape_ir::Op::Draw(rustscape_ir::Draw, alloc::vec::Vec<rustscape_ir::ExprId>)`: random numbers, and what front ends need to build expressions in steps. Add a case for it, or `_`; models in Scape never have it.
- `+ pub rustscape_ir::Trigger::Crosses(alloc::boxed::Box<rustscape_ir::Crossing<E>>)`: a cause of events in Verilog-A. Add a case for it, or `_`; models in Scape never have it.
- `+ pub rustscape_ir::Trigger::End`: a cause of events in Verilog-A. Add a case for it, or `_`; models in Scape never have it.
- `+ pub rustscape_ir::Trigger::Point`: a cause of events in Verilog-A. Add a case for it, or `_`; models in Scape never have it.
- `+ pub rustscape_ir::Trigger::Timer(E, core::option::Option<E>)`: a cause of events in Verilog-A. Add a case for it, or `_`; models in Scape never have it.
- `+ pub rustscape_solve::Progress::Finished`: a program in Verilog-A can stop its run with `$finish` or `$stop`. Add a case for it; runs of models in Scape never end this way.
- `+ pub rustscape_solve::Progress::Paused`: a program in Verilog-A can stop its run with `$finish` or `$stop`. Add a case for it; runs of models in Scape never end this way.
- `+ pub rustscape_ir::Component::data_sources: alloc::vec::Vec<rustscape_ir::DataSource>`: data that a fluid brings to its network, and what stores it. Use the builders, or give the default: `None` or an empty list.
- `+ pub rustscape_ir::Domain::data: alloc::vec::Vec<rustscape_ir::DomainData>`: data that a fluid brings to its network, and what stores it. Use the builders, or give the default: `None` or an empty list.
- `+ pub rustscape_ir::Domain::storage: core::option::Option<rustscape_ir::Storage>`: data that a fluid brings to its network, and what stores it. Use the builders, or give the default: `None` or an empty list.
- `+ pub rustscape_ir::ExprKind::DomainData(rustscape_ir::NodeRef, u32)`: tables whose data belong to the network of a fluid. Add a case for it, or `_`; no compiled model has it.
- `+ pub rustscape_ir::ExprKind::NetworkLookup(rustscape_ir::NetworkLookup)`: tables whose data belong to the network of a fluid. Add a case for it, or `_`; no compiled model has it.
- `+ pub rustscape_ir::Op::DomainData(rustscape_ir::NodeRef, u32)`: tables whose data belong to the network of a fluid. Add a case for it, or `_`; no compiled model has it.
- `+ pub rustscape_ir::Op::NetworkLookup(rustscape_ir::Interpolation, rustscape_ir::Extrapolation, alloc::vec::Vec<rustscape_ir::ExprId>, alloc::vec::Vec<rustscape_ir::ExprId>)`: tables whose data belong to the network of a fluid. Add a case for it, or `_`; no compiled model has it.
- `+ pub rustscape_analysis::Experiment::prepare: core::option::Option<rustscape_analysis::Prepare>`: simulation units need a companion in every run of a study. Make an experiment with `Experiment::new`, or add `prepare: None`.
- `+ pub rustscape_compile::Runtime::energies: alloc::vec::Vec<rustscape_compile::EnergyPlan>`: what a component says about its energy. Let the compiler make these plans, or give an empty list.
- `+ pub rustscape_ir::Component::energies: alloc::vec::Vec<rustscape_ir::EnergyTerm>`: what a component says about its energy. Use `stores` and `loses` of the builder, or give an empty list.
- `+ pub rustscape_ir::Model::energies: alloc::vec::Vec<rustscape_ir::EnergyTerm>`: what a component says about its energy. Use `stores` and `loses` of the builder, or give an empty list.
- `+ pub rustscape_lang::syntax::ast::Enumeration::description: alloc::vec::Vec<rustscape_lang::syntax::ast::Comment>`: comments that describe a definition. The parser fills them in; give an empty list otherwise.
- `+ pub rustscape_lang::syntax::ast::Function::description: alloc::vec::Vec<rustscape_lang::syntax::ast::Comment>`: comments that describe a definition. The parser fills them in; give an empty list otherwise.
- `+ pub rustscape_ir::DomainVariable::energy: core::option::Option<rustscape_ir::FlowEnergy>`: what a domain says about the energy that its flows carry. Use `carries` of the builder, or give `None`.
- `+ pub rustscape_ir::Model::stated_flows: alloc::vec::Vec<rustscape_ir::StatedFlow>`: what a domain says about the energy that its flows carry. Flattening fills it in; give an empty list otherwise.
- `+ pub rustscape_ir::ReferenceFlow::component: alloc::string::String`: energy that leaves a model at a reference has an account of its own. Give the path of the component that is the reference.
- `+ pub rustscape_results::EnergyAccount::heat: f64`: heat that left through thermal ports. It is no longer a part of `dissipated`: add both for all that a component turned into heat. Give 0 for a component without thermal ports.
- `+ pub rustscape_results::EnergyAccount::thermal: bool`: whether a component has thermal ports, so that reports show their heat. Give `false` for one without them.
- `+ pub rustscape_results::LeftOut::is_energy: bool`: whether the rate of a flow that was left out may carry energy. Give `false`, or ignore it with `..`.
- `+ pub rustscape_lang::syntax::ast::Component::mechanism: bool`: a definition can describe a mechanism. The parser fills it in; give `false` otherwise.
- `+ pub rustscape_lang::syntax::ast::Section::Mechanism(rustscape_lang::syntax::ast::MechanismSection)`: a definition can describe a mechanism. Add a case for it, or `_`; only mechanisms have it.
- `+ pub rustscape_ir::Component::scenes: alloc::vec::Vec<rustscape_ir::Scene>`: how a mechanism in the component can be drawn. Use `draw_with` of the builder, or give an empty list.
- `+ pub rustscape_ir::Model::scenes: alloc::vec::Vec<rustscape_ir::Scene>`: how the mechanisms in the model can be drawn. `Library::flatten` fills it in; give an empty list otherwise.
