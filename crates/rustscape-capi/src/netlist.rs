//! Analyses of SPICE netlists.
//!
//! A netlist says itself what to compute. `docs/spice.md` describes what is read
//! and the names of voltages and currents. To use subcircuits as parts of models,
//! add the file to a project instead.

use std::ffi::CString;

use rustscape::Diagnostic;
use rustscape::session::{
    Computed, Netlist, NetlistAnalysis, NetlistOptions, Outcome, Table, dialect,
};

use crate::foreign::{Give, In, Made, Out, OutNumbers, OutText, RecordIn, RecordOut, Text, Texts};
use crate::list::{entry, rustscape_names};
use crate::message::{Messages, rustscape_messages};
use crate::model::{Built, rustscape_model};
use crate::object::Opaque;
use crate::options::{options as run_options, rustscape_options};
use crate::simulation::{Run, rustscape_simulation};
use crate::status::{c_text, call, rustscape_status};

/// A circuit that was read from a netlist. It never changes.
pub struct rustscape_netlist {
    _private: [u8; 0],
}

/// A netlist with its title for C.
#[derive(Debug)]
pub struct Read {
    own: Netlist,
    title: CString,
}

impl Read {
    fn new(own: Netlist) -> Self {
        Self { title: c_text(own.title()), own }
    }

    fn analysis(&self, index: usize) -> Outcome<&NetlistAnalysis> {
        entry(self.own.analyses(), index, "analysis")
    }
}

impl Opaque for rustscape_netlist {
    type Value = Read;
    const NAME: &'static str = "netlist";
}

/// How a netlist is read.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_netlist_options {
    /// The size of this struct.
    pub size: usize,
    /// The program that it was written for: `ngspice`, the default, `ltspice` or
    /// `pspice`.
    pub dialect: Text,
    /// Directories from which files may be included, besides that of the netlist.
    pub libraries: Texts,
    /// How many there are.
    pub library_count: usize,
    /// Parameters of the circuit that get other values. `temp` is the temperature
    /// in degrees Celsius.
    pub parameter_names: Texts,
    /// Their values, as in a netlist.
    pub parameter_values: Texts,
    /// How many there are.
    pub parameter_count: usize,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_netlist_options_init(
    options: RecordOut<rustscape_netlist_options>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_netlist_options {
        size,
        dialect: Text::NONE,
        libraries: Texts::NONE,
        library_count: 0,
        parameter_names: Texts::NONE,
        parameter_values: Texts::NONE,
        parameter_count: 0,
    };
    call(|| options.begin(&defaults, size, "options"))
}

fn options(given: RecordIn<rustscape_netlist_options>) -> Outcome<NetlistOptions> {
    let Some(own) = given.optional("options")? else { return Ok(NetlistOptions::default()) };
    let count = own.parameter_count;
    let names = own.parameter_names.get(count, "parameter_names")?;
    let values = own.parameter_values.get(count, "parameter_values")?;
    let owned = |(name, value): (&str, &str)| (name.to_owned(), value.to_owned());
    Ok(NetlistOptions {
        dialect: own.dialect.optional("dialect")?.map(dialect).transpose()?.unwrap_or_default(),
        libraries: own
            .libraries
            .get(own.library_count, "libraries")?
            .iter()
            .map(Into::into)
            .collect(),
        parameters: names.into_iter().zip(values).map(owned).collect(),
    })
}

/// Reads a netlist from a file. `options` can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_netlist_open(
    path: Text,
    options: RecordIn<rustscape_netlist_options>,
    netlist: Made<rustscape_netlist>,
) -> rustscape_status {
    call(|| {
        netlist.clear("netlist")?;
        netlist.put(Read::new(Netlist::open(path.get("path")?, &self::options(options)?)?));
        Ok(())
    })
}

/// Reads a netlist from a text. `name` stands for its path in messages. `options`
/// can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_netlist_from_text(
    name: Text,
    text: Text,
    options: RecordIn<rustscape_netlist_options>,
    netlist: Made<rustscape_netlist>,
) -> rustscape_status {
    call(|| {
        netlist.clear("netlist")?;
        let options = self::options(options)?;
        let own = Netlist::from_text(name.get("name")?, text.get("text")?, &options)?;
        netlist.put(Read::new(own));
        Ok(())
    })
}

/// Gives the title, which is the first line. It belongs to the netlist.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_netlist_title(
    netlist: In<rustscape_netlist>,
    title: OutText,
) -> rustscape_status {
    call(|| title.put(&netlist.get()?.title, "title"))
}

/// Gives what was ignored or is probably wrong.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_netlist_warnings(
    netlist: In<rustscape_netlist>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&netlist.get()?.own.warnings()));
        Ok(())
    })
}

/// Gives what the netlist asks to compute, in its order: `op`, `dc`, `ac` or
/// `tran` for each analysis. Other functions take the position in this list.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_netlist_analyses(
    netlist: In<rustscape_netlist>,
    names: Made<rustscape_names>,
) -> rustscape_status {
    call(|| {
        names.clear("names")?;
        let own = netlist.get()?;
        names.put(own.own.analyses().iter().map(|analysis| c_text(analysis.name())).collect());
        Ok(())
    })
}

/// Gives the circuit as a model for other uses. The waveforms of its sources count
/// if the analysis is `tran`, otherwise their constant values.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_netlist_model(
    netlist: In<rustscape_netlist>,
    analysis: usize,
    model: Made<rustscape_model>,
) -> rustscape_status {
    call(|| {
        model.clear("model")?;
        let own = netlist.get()?;
        model.put(Built::new(own.own.model(own.analysis(analysis)?)?));
        Ok(())
    })
}

/// Computes an analysis `op`, `dc` or `ac`.
///
/// Of the options, only the tolerances and the selections count. Those with the
/// defaults of `rustscape_options_init` are replaced by what the netlist asks for;
/// null does this for all.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_netlist_run(
    netlist: In<rustscape_netlist>,
    analysis: usize,
    options: RecordIn<rustscape_options>,
    table: Made<rustscape_table>,
) -> rustscape_status {
    call(|| {
        table.clear("table")?;
        let own = netlist.get()?;
        let analysis = own.analysis(analysis)?;
        if matches!(analysis, NetlistAnalysis::Transient { .. }) {
            let error = Diagnostic::error("invalid-request", "`.tran` is a run over time");
            return Err(error.help("use `rustscape_netlist_simulate` for it").into());
        }
        let options = own.own.completed(analysis, run_options(options)?);
        if let Computed::Table(own) = own.own.run(analysis, &options)? {
            table.put(Columns::new(own));
        }
        Ok(())
    })
}

/// Prepares the run of an analysis `tran`, which `rustscape_simulation_run`
/// completes. It stands where its results begin.
///
/// Options with the defaults of `rustscape_options_init` are replaced by what the
/// netlist asks for; null does this for all. `stop` always comes from the netlist.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_netlist_simulate(
    netlist: In<rustscape_netlist>,
    analysis: usize,
    options: RecordIn<rustscape_options>,
    simulation: Made<rustscape_simulation>,
) -> rustscape_status {
    call(|| {
        simulation.clear("simulation")?;
        let own = netlist.get()?;
        let analysis = own.analysis(analysis)?;
        let options = own.own.completed(analysis, run_options(options)?);
        simulation.put(Run::new(own.own.simulate(analysis, &options)?));
        Ok(())
    })
}

/// Releases a netlist. What was made from it stays.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_netlist_release(netlist: Give<rustscape_netlist>) -> rustscape_status {
    call(|| netlist.release())
}

/// The result of an analysis, in columns of the same length.
pub struct rustscape_table {
    _private: [u8; 0],
}

/// A table with its texts for C.
#[derive(Debug)]
pub struct Columns {
    own: Table,
    heads: Vec<(CString, CString)>,
}

impl Columns {
    fn new(own: Table) -> Self {
        let heads = own.columns.iter().map(|own| (c_text(&own.name), c_text(&own.unit)));
        Self { heads: heads.collect(), own }
    }
}

impl Opaque for rustscape_table {
    type Value = Columns;
    const NAME: &'static str = "table";
}

/// Gives the number of columns and of values in each.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_table_size(
    table: In<rustscape_table>,
    columns: Out<usize>,
    rows: Out<usize>,
) -> rustscape_status {
    call(|| {
        let own = table.get()?;
        columns.offer(own.own.columns.len());
        rows.offer(own.own.len());
        Ok(())
    })
}

/// Gives the name and unit of a column. The first have what was swept: the name
/// of a source, or `frequency`. A complex value of `ac` has the columns `out.v.re`
/// and `out.v.im`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_table_head(
    table: In<rustscape_table>,
    index: usize,
    name: OutText,
    unit: OutText,
) -> rustscape_status {
    call(|| {
        let own = table.get()?;
        let head = entry(&own.heads, index, "column")?;
        name.put(&head.0, "name")?;
        unit.put(&head.1, "unit")
    })
}

/// Gives the values of a column by its name. They belong to the table.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_table_column(
    table: In<rustscape_table>,
    name: Text,
    values: OutNumbers,
    count: Out<usize>,
) -> rustscape_status {
    call(|| values.put(table.get()?.own.column(name.get("name")?)?, &count, "values"))
}

/// Gives what looked suspicious during the analysis.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_table_warnings(
    table: In<rustscape_table>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&table.get()?.own.warnings));
        Ok(())
    })
}

/// Writes a table to a file, whose name ends in `.csv`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_table_save(table: In<rustscape_table>, path: Text) -> rustscape_status {
    call(|| table.get()?.own.save(path.get("path")?))
}

/// Releases a table.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_table_release(table: Give<rustscape_table>) -> rustscape_status {
    call(|| table.release())
}
